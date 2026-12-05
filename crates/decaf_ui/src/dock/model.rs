//! Keeps the Slint models of tiles and borders in step with the layout rules.

use std::cell::RefCell;
use std::rc::Rc;

use slint::{Model, ModelRc, VecModel};

use super::border::{Border, snap_line};
use super::layout::{Area, Rect, Tile, next_group};

/// How to make, read and write the app's tile and border structs, which Slint
/// generates in the app's own crate. `bind_dock!` fills this in.
pub struct Fields<T, B> {
	/// A row for the panel `key` titled `title`.
	pub new: fn(&str, &str) -> T,
	pub key: fn(&T) -> &str,
	pub tile: fn(&T) -> Tile,
	pub set_tile: fn(&mut T, Tile),
	pub border: fn(Border) -> B,
}

/// A border being dragged, and the layout from before the drag, which each
/// step starts again from so steps never pile up.
struct BorderDrag {
	index: usize,
	border: Border,
	/// The part of the border that moves: all of it, or a split-off stretch.
	stretch: Border,
	members: Vec<usize>,
	tiles: Vec<Tile>,
	borders: Vec<Border>,
}

pub struct DockModel<T: 'static, B: 'static> {
	/// Read on every change, since the minimum size depends on the area's size.
	area: Box<dyn Fn() -> Area>,
	model: Rc<VecModel<T>>,
	border_model: Rc<VecModel<B>>,
	borders: RefCell<Vec<Border>>,
	drag: RefCell<Option<BorderDrag>>,
	/// Whether panels not in the model yet join it when they register. A
	/// panel's own window holds only that panel.
	accepts_new: bool,
	fields: Fields<T, B>,
}

impl<T: Clone + 'static, B: Clone + 'static> DockModel<T, B> {
	pub fn new(area: impl Fn() -> Area + 'static, fields: Fields<T, B>) -> Rc<Self> {
		Self::with_rows(area, fields, Vec::new(), true)
	}

	/// The dock of a panel's own window: only `row`'s panel, filling it.
	pub fn panel_window(
		area: impl Fn() -> Area + 'static,
		fields: Fields<T, B>,
		mut row: T,
	) -> Rc<Self> {
		let rect = Rect {
			x: 0.0,
			y: 0.0,
			width: 1.0,
			height: 1.0,
		};
		let tile = Tile {
			rect,
			floating: false,
			group: 0,
			active: true,
		};
		(fields.set_tile)(&mut row, tile);
		Self::with_rows(area, fields, vec![row], false)
	}

	fn with_rows(
		area: impl Fn() -> Area + 'static,
		fields: Fields<T, B>,
		rows: Vec<T>,
		accepts_new: bool,
	) -> Rc<Self> {
		Rc::new(Self {
			area: Box::new(area),
			model: Rc::new(VecModel::from(rows)),
			border_model: Rc::new(VecModel::default()),
			borders: RefCell::default(),
			drag: RefCell::default(),
			accepts_new,
			fields,
		})
	}

	/// Panel `index`'s row, for example to open its window with.
	pub fn row(&self, index: usize) -> Option<T> {
		self.model.row_data(index)
	}

	/// The index of the panel registered as `key`.
	pub fn index(&self, key: &str) -> Option<usize> {
		self.model
			.iter()
			.position(|row| (self.fields.key)(&row) == key)
	}

	pub fn key(&self, index: usize) -> Option<String> {
		self.row(index)
			.map(|row| (self.fields.key)(&row).to_owned())
	}

	/// The tiles as a model for `Dock.tiles`.
	pub fn model(&self) -> ModelRc<T> {
		self.model.clone().into()
	}

	/// The borders as a model for `Dock.borders`.
	pub fn border_model(&self) -> ModelRc<B> {
		self.border_model.clone().into()
	}

	/// The current layout, in registration order, for example to save it.
	pub fn tiles(&self) -> Vec<Tile> {
		self.model
			.iter()
			.map(|row| (self.fields.tile)(&row))
			.collect()
	}

	/// The current borders, in the order of `border_model`.
	pub fn borders(&self) -> Vec<Border> {
		self.borders.borrow().clone()
	}

	fn refresh_borders(&self) {
		let borders = (self.area)().borders(&self.tiles());
		self.border_model.set_vec(
			borders
				.iter()
				.map(|&b| (self.fields.border)(b))
				.collect::<Vec<_>>(),
		);
		*self.borders.borrow_mut() = borders;
	}

	/// The index of the panel registered as `key`, titled `title`. A new
	/// panel docks at `rect` if it is free, else splits the largest panel. A
	/// key seen before keeps its current place, so panels that are recreated
	/// (say, on another page) find their layout again. `None` for a new panel
	/// in a dock that takes none, such as another panel's window.
	pub fn register(&self, key: &str, title: &str, rect: Rect) -> Option<usize> {
		if let Some(index) = self.index(key) {
			return Some(index);
		}
		if !self.accepts_new {
			return None;
		}
		let mut row = (self.fields.new)(key, title);
		// In a group of its own, floating until `dock` finds it a place.
		let group = next_group(&self.tiles());
		(self.fields.set_tile)(
			&mut row,
			Tile {
				rect,
				floating: true,
				group,
				active: true,
			},
		);
		self.model.push(row);
		let index = self.model.row_count() - 1;
		self.dock(index);
		Some(index)
	}

	/// Writes back the rows a layout change touched; `false` if it was refused.
	fn apply(&self, next: Option<Vec<Tile>>) -> bool {
		let Some(next) = next else { return false };
		for (index, (old, new)) in self.tiles().into_iter().zip(next).enumerate() {
			if old != new {
				self.update(index, |row| (self.fields.set_tile)(row, new));
			}
		}
		// Rebuilding the borders mid-drag would pull the dragged one out from
		// under the pointer; `end_border_drag` does it instead.
		if self.drag.borrow().is_none() {
			self.refresh_borders();
		}
		true
	}

	fn update(&self, index: usize, change: impl FnOnce(&mut T)) {
		if let Some(mut row) = self.model.row_data(index) {
			change(&mut row);
			self.model.set_row_data(index, row);
		}
	}

	/// Where panel `index` would land if dropped now (see [`Area::drop_tile`]),
	/// or `None` if it cannot.
	pub fn preview_drop(
		&self,
		index: usize,
		at: (f32, f32),
		pointer: (f32, f32),
		reach: (f32, f32),
	) -> Option<Rect> {
		let next = (self.area)().drop_tile(&self.tiles(), index, at, pointer, reach)?;
		Some(next[index].rect)
	}

	/// Drops a panel, docking it if it floats. See [`Area::drop_tile`].
	pub fn drop_tile(
		&self,
		index: usize,
		at: (f32, f32),
		pointer: (f32, f32),
		reach: (f32, f32),
	) -> bool {
		self.apply((self.area)().drop_tile(&self.tiles(), index, at, pointer, reach))
	}

	/// Shows panel `index`'s tab in its group.
	pub fn activate(&self, index: usize) -> bool {
		self.apply((self.area)().activate(&self.tiles(), index))
	}

	pub fn dock(&self, index: usize) -> bool {
		self.apply((self.area)().dock(&self.tiles(), index))
	}

	/// Takes panel `index` out of the dock, into a window of its own; the
	/// panels beside it grow into the space it leaves (see [`Area::undock`]).
	pub fn undock(&self, index: usize) -> bool {
		self.apply((self.area)().undock(&self.tiles(), index))
	}

	/// Starts dragging border `index`: all of it, or with `at` (a point along
	/// it) only the stretch there.
	pub fn begin_border_drag(&self, index: usize, at: Option<f32>) {
		let Some(&border) = self.borders.borrow().get(index) else {
			return;
		};
		let tiles = self.tiles();
		let (members, stretch) = (self.area)().border_members(&tiles, border, at);
		*self.drag.borrow_mut() = Some(BorderDrag {
			index,
			border,
			stretch,
			members,
			tiles,
			borders: self.borders(),
		});
		// Show only the part that moves.
		self.border_model
			.set_row_data(index, (self.fields.border)(stretch));
	}

	/// Drags the border to `pos`, snapping onto other borders within `reach`.
	/// A position that would squash or overlap a panel is skipped.
	pub fn drag_border(&self, pos: f32, reach: f32) {
		let Some((index, stretch, line, next)) = self.drag.borrow().as_ref().map(|d| {
			let line = snap_line(&d.borders, d.border, pos, reach);
			(
				d.index,
				d.stretch,
				line,
				(self.area)().move_border(&d.tiles, &d.members, d.border, line),
			)
		}) else {
			return;
		};
		if self.apply(next) {
			self.border_model
				.set_row_data(index, (self.fields.border)(Border { line, ..stretch }));
		}
	}

	pub fn end_border_drag(&self) {
		if self.drag.take().is_some() {
			self.refresh_borders();
		}
	}
}

#[cfg(test)]
mod tests {
	use super::super::layout::tests::AREA;
	use super::*;

	#[derive(Clone, Default)]
	struct Row {
		key: String,
		tile: Tile,
	}

	fn fields() -> Fields<Row, Border> {
		Fields {
			new: |key, _| Row {
				key: key.into(),
				..Row::default()
			},
			key: |row| &row.key,
			tile: |row| row.tile,
			set_tile: |row, tile| row.tile = tile,
			border: |b| b,
		}
	}

	fn dock() -> Rc<DockModel<Row, Border>> {
		DockModel::new(|| AREA, fields())
	}

	fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
		Rect {
			x,
			y,
			width,
			height,
		}
	}

	#[test]
	fn register_is_idempotent_and_splits_clashes_in() {
		let dock = dock();
		assert_eq!(dock.register("a", "", rect(0.0, 0.0, 1.0, 1.0)), Some(0));
		assert_eq!(dock.register("a", "", rect(0.5, 0.0, 0.5, 1.0)), Some(0));
		// Same default place: splits the first panel instead of overlapping it.
		assert_eq!(dock.register("b", "", rect(0.0, 0.0, 1.0, 1.0)), Some(1));
		let tiles = dock.tiles();
		assert_eq!(
			(tiles[0].rect, tiles[1].rect),
			(rect(0.0, 0.0, 0.5, 1.0), rect(0.5, 0.0, 0.5, 1.0))
		);
		assert!(!tiles[1].floating);
	}

	#[test]
	fn border_drag_snaps_and_merges_on_release() {
		let dock = dock();
		dock.register("a", "", rect(0.0, 0.0, 0.5, 0.5));
		dock.register("b", "", rect(0.5, 0.0, 0.5, 0.5));
		dock.register("c", "", rect(0.0, 0.5, 0.25, 0.5));
		dock.register("d", "", rect(0.25, 0.5, 0.75, 0.5));
		let top = dock
			.borders()
			.iter()
			.position(|b| b.vertical && b.line == 0.5)
			.unwrap();
		dock.begin_border_drag(top, None);
		dock.drag_border(0.27, 0.03);
		assert_eq!(dock.tiles()[0].rect.width, 0.25);
		dock.end_border_drag();
		assert!(dock.borders().contains(&Border {
			vertical: true,
			line: 0.25,
			start: 0.0,
			end: 1.0
		}));
	}

	#[test]
	fn undocking_into_a_panel_window() {
		let main = dock();
		main.register("a", "A", rect(0.0, 0.0, 0.5, 1.0));
		main.register("b", "B", rect(0.5, 0.0, 0.5, 1.0));
		assert!(main.undock(0));
		assert!(main.tiles()[0].floating);
		assert_eq!(main.tiles()[1].rect, rect(0.0, 0.0, 1.0, 1.0));
		// The panel's own window holds only it, filling the window.
		let window = DockModel::panel_window(|| AREA, fields(), main.row(0).unwrap());
		assert_eq!(window.register("a", "A", rect(0.0, 0.0, 0.5, 1.0)), Some(0));
		assert_eq!(window.register("b", "B", rect(0.5, 0.0, 0.5, 1.0)), None);
		assert_eq!(window.tiles().len(), 1);
		assert_eq!(window.tiles()[0].rect, rect(0.0, 0.0, 1.0, 1.0));
		// Back in the main window it splits the panel that took its place.
		assert!(main.dock(0));
		assert!(!main.tiles()[0].floating);
	}
}
