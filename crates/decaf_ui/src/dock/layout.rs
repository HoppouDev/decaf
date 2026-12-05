//! Layout rules for a dock of panels placed freely in an area. Docked panel
//! rectangles are fractions of the area (0 to 1), so the layout scales with it.
//! Panels in one group share a rectangle and show as tabs, one at a time.
//! Each operation returns the new layout, or `None` when the result would leave
//! the area, squash a panel or overlap another group.

/// How close two coordinates must be to count as the same line.
pub const EPS: f32 = 1e-4;

/// How far into a panel, as a fraction of its size, a drop splits it rather
/// than joining its tabs.
const SPLIT_ZONE: f32 = 0.25;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
	pub x: f32,
	pub y: f32,
	pub width: f32,
	pub height: f32,
}

impl Rect {
	pub fn right(self) -> f32 {
		self.x + self.width
	}

	pub fn bottom(self) -> f32 {
		self.y + self.height
	}

	fn overlaps(self, other: Rect) -> bool {
		self.x < other.right() - EPS
			&& other.x < self.right() - EPS
			&& self.y < other.bottom() - EPS
			&& other.y < self.bottom() - EPS
	}

	fn contains(self, (x, y): (f32, f32)) -> bool {
		self.x <= x && x < self.right() && self.y <= y && y < self.bottom()
	}

	fn same(self, other: Rect) -> bool {
		[
			(self.x, other.x),
			(self.y, other.y),
			(self.width, other.width),
			(self.height, other.height),
		]
		.iter()
		.all(|(a, b)| (a - b).abs() < EPS)
	}
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tile {
	/// Where the panel is docked; a floating panel keeps its last docked place.
	pub rect: Rect,
	/// Out of this dock, in a window of its own.
	pub floating: bool,
	/// The tab group it belongs to: panels in one group share `rect`.
	pub group: u32,
	/// The tab its group shows.
	pub active: bool,
}

/// The side of a panel another one docks against when it splits it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
	Left,
	Top,
	Right,
	Bottom,
}

/// What the rules need to know about the area: the smallest docked panel, as
/// a fraction of it, and its shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
	pub min_width: f32,
	pub min_height: f32,
	/// Width over height, in pixels, to compare fractions of each fairly.
	pub aspect: f32,
}

impl Area {
	fn fits(self, r: Rect) -> bool {
		r.x >= -EPS
			&& r.y >= -EPS
			&& r.right() <= 1.0 + EPS
			&& r.bottom() <= 1.0 + EPS
			&& r.width >= self.min_width - EPS
			&& r.height >= self.min_height - EPS
	}

	pub(super) fn valid(self, tiles: Vec<Tile>) -> Option<Vec<Tile>> {
		let docked: Vec<Tile> = tiles.iter().filter(|t| !t.floating).copied().collect();
		let ok = docked.iter().enumerate().all(|(i, a)| {
			self.fits(a.rect)
				&& docked[i + 1..].iter().all(|b| {
					if a.group == b.group {
						a.rect.same(b.rect)
					} else {
						!a.rect.overlaps(b.rect)
					}
				})
		});
		ok.then_some(tiles)
	}

	/// Shows panel `index`'s tab in its group.
	pub fn activate(self, tiles: &[Tile], index: usize) -> Option<Vec<Tile>> {
		let mut next = tiles.to_vec();
		let group = next.get(index)?.group;
		for (i, t) in next.iter_mut().enumerate() {
			if t.group == group && !t.floating {
				t.active = i == index;
			}
		}
		Some(next)
	}

	/// Drops panel `index` with its top-left at `x`, `y` and the pointer at
	/// `pointer`. Over the middle of another group it joins its tabs; near one
	/// of its edges it splits it, taking the half on that side. Anywhere else
	/// it lands where it is, its edges snapping to panel or area edges within
	/// `reach`. The group it leaves shows another tab, or if it leaves none,
	/// the panels beside its old place grow into it.
	pub fn drop_tile(
		self,
		tiles: &[Tile],
		index: usize,
		(x, y): (f32, f32),
		pointer: (f32, f32),
		reach: (f32, f32),
	) -> Option<Vec<Tile>> {
		let mut next = tiles.to_vec();
		let from = *next.get(index)?;
		let fresh = next_group(&next);
		let target = (0..next.len())
			.find(|&i| i != index && !next[i].floating && next[i].rect.contains(pointer));
		match target {
			Some(target) => {
				let (rect, group) = (next[target].rect, next[target].group);
				match zone(rect, pointer) {
					// Already one of its tabs.
					None if group == from.group => return None,
					None => {
						for t in next.iter_mut().filter(|t| t.group == group) {
							t.active = false;
						}
						next[index] = Tile {
							rect,
							floating: false,
							group,
							active: true,
						};
					}
					Some(side) => {
						let (kept, taken) = split(rect, side);
						for (i, t) in next.iter_mut().enumerate() {
							if t.group == group && i != index {
								t.rect = kept;
							}
						}
						next[index] = Tile {
							rect: taken,
							floating: false,
							group: fresh,
							active: true,
						};
					}
				}
			}
			None => {
				let others: Vec<Rect> = (0..next.len())
					.filter(|&i| next[i].group != from.group && !next[i].floating)
					.map(|i| next[i].rect)
					.collect();
				let lines = |edges: fn(Rect) -> [f32; 2]| {
					[0.0, 1.0]
						.into_iter()
						.chain(others.iter().flat_map(move |&r| edges(r)))
						.collect::<Vec<_>>()
				};
				let size = from.rect;
				let x = snap_span(x, size.width, &lines(|r| [r.x, r.right()]), reach.0);
				let y = snap_span(y, size.height, &lines(|r| [r.y, r.bottom()]), reach.1);
				let rect = Rect {
					x: x.clamp(0.0, (1.0 - size.width).max(0.0)),
					y: y.clamp(0.0, (1.0 - size.height).max(0.0)),
					..size
				};
				// Moves alone, leaving its tabs (if any) where they are. A lone
				// panel's old place stays free: it was moved into free space.
				next[index] = Tile {
					rect,
					floating: false,
					group: fresh,
					active: true,
				};
				leave(&mut next, index, from);
				return self.valid(next);
			}
		}
		if let Some(freed) = leave(&mut next, index, from) {
			fill(&mut next, freed);
		}
		self.valid(next)
	}

	/// Floats panel `index`. Its group shows another tab, or if it was the
	/// group's only panel, the panels beside its place grow into it.
	pub fn undock(self, tiles: &[Tile], index: usize) -> Option<Vec<Tile>> {
		let mut next = tiles.to_vec();
		let from = *next.get(index)?;
		if from.floating {
			return Some(next);
		}
		next[index].floating = true;
		if let Some(freed) = leave(&mut next, index, from) {
			fill(&mut next, freed);
		}
		self.valid(next)
	}

	/// Docks panel `index` back at its last place if that is free (rejoining
	/// its group's tabs if they are still there), or else by splitting the
	/// largest group; into an empty area it fills it all.
	pub fn dock(self, tiles: &[Tile], index: usize) -> Option<Vec<Tile>> {
		let mut next = tiles.to_vec();
		next.get_mut(index)?.floating = false;
		if let Some(next) = self.valid(next.clone()) {
			return self.activate(&next, index);
		}
		let fresh = next_group(&next);
		next[index].group = fresh;
		next[index].active = true;
		let largest = (0..next.len())
			.filter(|&i| i != index && !next[i].floating)
			.max_by(|&a, &b| area(next[a].rect).total_cmp(&area(next[b].rect)));
		match largest {
			Some(other) => {
				let r = next[other].rect;
				let side = if r.width * self.aspect >= r.height {
					Side::Right
				} else {
					Side::Bottom
				};
				let (kept, taken) = split(r, side);
				let group = next[other].group;
				for t in next.iter_mut().filter(|t| t.group == group) {
					t.rect = kept;
				}
				next[index].rect = taken;
			}
			None => {
				next[index].rect = Rect {
					x: 0.0,
					y: 0.0,
					width: 1.0,
					height: 1.0,
				}
			}
		}
		self.valid(next)
	}
}

/// A group id no panel has.
pub(super) fn next_group(tiles: &[Tile]) -> u32 {
	tiles.iter().map(|t| t.group + 1).max().unwrap_or(0)
}

/// Panel `index` (which was `from`) has left its group: another of the
/// group's docked tabs shows if it was showing. Returns the place it freed if
/// it was the group's only docked panel.
fn leave(tiles: &mut [Tile], index: usize, from: Tile) -> Option<Rect> {
	if from.floating {
		return None;
	}
	let rest: Vec<usize> = (0..tiles.len())
		.filter(|&i| i != index && tiles[i].group == from.group && !tiles[i].floating)
		.collect();
	match rest.first() {
		None => Some(from.rect),
		Some(&first) => {
			if from.active {
				tiles[first].active = true;
			}
			None
		}
	}
}

/// Grows the panels along one side of `freed` into it, so no hole is left:
/// the side whose panels' edges cover that side exactly, preferring the
/// fewest groups. Where no side fits (panels sticking out past its corners),
/// the space stays empty.
fn fill(tiles: &mut [Tile], freed: Rect) {
	let filling = [Side::Left, Side::Top, Side::Right, Side::Bottom]
		.into_iter()
		.filter_map(|side| Some((side, covering(tiles, freed, side)?)))
		.min_by_key(|(_, (_, groups))| *groups);
	let Some((side, (members, _))) = filling else {
		return;
	};
	for i in members {
		let r = &mut tiles[i].rect;
		match side {
			Side::Left => r.width += freed.width,
			Side::Right => {
				r.x = freed.x;
				r.width += freed.width;
			}
			Side::Top => r.height += freed.height,
			Side::Bottom => {
				r.y = freed.y;
				r.height += freed.height;
			}
		}
	}
}

/// The docked panels touching `freed` on `side`, and how many groups they
/// make, if their edges cover that side exactly with none reaching past its
/// ends.
fn covering(tiles: &[Tile], freed: Rect, side: Side) -> Option<(Vec<usize>, usize)> {
	let near = |a: f32, b: f32| (a - b).abs() < EPS;
	// For each panel: whether its facing edge lies on that side, and where it
	// runs along the side.
	let facing = |r: Rect| match side {
		Side::Left => (near(r.right(), freed.x), r.y, r.bottom()),
		Side::Right => (near(r.x, freed.right()), r.y, r.bottom()),
		Side::Top => (near(r.bottom(), freed.y), r.x, r.right()),
		Side::Bottom => (near(r.y, freed.bottom()), r.x, r.right()),
	};
	let (start, end) = match side {
		Side::Left | Side::Right => (freed.y, freed.bottom()),
		Side::Top | Side::Bottom => (freed.x, freed.right()),
	};
	let mut members = Vec::new();
	let mut groups = Vec::new();
	let mut covered = 0.0;
	for (i, t) in tiles.iter().enumerate().filter(|(_, t)| !t.floating) {
		let (on_side, a, b) = facing(t.rect);
		if !on_side || b <= start + EPS || a >= end - EPS {
			continue;
		}
		if a < start - EPS || b > end + EPS {
			return None;
		}
		// Tabs share their group's edge: count it once.
		if !groups.contains(&t.group) {
			groups.push(t.group);
			covered += b - a;
		}
		members.push(i);
	}
	(!members.is_empty() && near(covered, end - start)).then_some((members, groups.len()))
}

fn area(r: Rect) -> f32 {
	r.width * r.height
}

/// The side of `r` a drop at `pointer` splits, or `None` for its middle.
fn zone(r: Rect, (x, y): (f32, f32)) -> Option<Side> {
	let (dx, dy) = ((x - r.x) / r.width, (y - r.y) / r.height);
	[
		(dx, Side::Left),
		(dy, Side::Top),
		(1.0 - dx, Side::Right),
		(1.0 - dy, Side::Bottom),
	]
	.into_iter()
	.filter(|(distance, _)| *distance < SPLIT_ZONE)
	.min_by(|a, b| a.0.total_cmp(&b.0))
	.map(|(_, side)| side)
}

/// Splits `r` in half: (the half that stays, the half on `side`).
fn split(r: Rect, side: Side) -> (Rect, Rect) {
	let (w, h) = (r.width / 2.0, r.height / 2.0);
	match side {
		Side::Left => (
			Rect {
				x: r.x + w,
				width: w,
				..r
			},
			Rect { width: w, ..r },
		),
		Side::Right => (
			Rect { width: w, ..r },
			Rect {
				x: r.x + w,
				width: w,
				..r
			},
		),
		Side::Top => (
			Rect {
				y: r.y + h,
				height: h,
				..r
			},
			Rect { height: h, ..r },
		),
		Side::Bottom => (
			Rect { height: h, ..r },
			Rect {
				y: r.y + h,
				height: h,
				..r
			},
		),
	}
}

/// Where a span starting at `start` lands: shifted so whichever of its two
/// ends is nearer a line within `reach` sits on it.
fn snap_span(start: f32, len: f32, lines: &[f32], reach: f32) -> f32 {
	lines
		.iter()
		.flat_map(|&line| [line - start, line - (start + len)])
		.filter(|shift| shift.abs() <= reach)
		.min_by(|a, b| a.abs().total_cmp(&b.abs()))
		.map_or(start, |shift| start + shift)
}

#[cfg(test)]
pub(in crate::dock) mod tests {
	use super::*;

	pub(in crate::dock) const AREA: Area = Area {
		min_width: 0.1,
		min_height: 0.1,
		aspect: 1.0,
	};

	pub(in crate::dock) fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
		Rect {
			x,
			y,
			width,
			height,
		}
	}

	/// Docked panels, each in a group of its own.
	pub(in crate::dock) fn tiles(rects: &[(f32, f32, f32, f32)]) -> Vec<Tile> {
		rects
			.iter()
			.enumerate()
			.map(|(i, &(x, y, w, h))| Tile {
				rect: rect(x, y, w, h),
				floating: false,
				group: i as u32,
				active: true,
			})
			.collect()
	}

	#[test]
	fn drop_joins_tabs_in_the_middle_and_splits_near_edges() {
		let start = tiles(&[(0.0, 0.0, 0.5, 1.0), (0.5, 0.0, 0.5, 1.0)]);
		// Into the middle of the left panel: a tab of its group, shown; the
		// left panel grows over the place it left.
		let joined = AREA
			.drop_tile(&start, 1, (0.0, 0.0), (0.25, 0.5), (0.0, 0.0))
			.unwrap();
		assert_eq!(
			(joined[1].group, joined[1].active, joined[0].active),
			(0, true, false)
		);
		assert_eq!(
			(joined[0].rect, joined[1].rect),
			(rect(0.0, 0.0, 1.0, 1.0), rect(0.0, 0.0, 1.0, 1.0))
		);
		// Dragging the hidden tab back out to the right edge splits the group.
		let split = AREA
			.drop_tile(&joined, 0, (0.0, 0.0), (0.95, 0.5), (0.0, 0.0))
			.unwrap();
		assert_eq!(
			(split[1].rect, split[0].rect),
			(rect(0.0, 0.0, 0.5, 1.0), rect(0.5, 0.0, 0.5, 1.0))
		);
		assert_ne!(split[0].group, split[1].group);
		assert!(split[0].active && split[1].active);
		// Its own group's middle is where it already is.
		assert!(
			AREA.drop_tile(&joined, 0, (0.0, 0.0), (0.5, 0.5), (0.0, 0.0))
				.is_none()
		);
	}

	#[test]
	fn drop_in_free_space_snaps() {
		let start = tiles(&[(0.0, 0.0, 0.5, 1.0), (0.5, 0.0, 0.25, 1.0)]);
		// Its right edge 0.01 from the area's: snapped onto it.
		let moved = AREA
			.drop_tile(&start, 1, (0.74, 0.0), (0.9, 0.5), (0.02, 0.02))
			.unwrap();
		assert!((moved[1].rect.right() - 1.0).abs() < EPS);
		let free = AREA
			.drop_tile(&start, 1, (0.7, 0.0), (0.9, 0.5), (0.02, 0.02))
			.unwrap();
		assert_eq!(free[1].rect.x, 0.7);
		// Partly over the left panel.
		assert!(
			AREA.drop_tile(&start, 1, (0.4, 0.0), (0.9, 0.5), (0.02, 0.02))
				.is_none()
		);
	}

	#[test]
	fn docking_returns_home_or_splits_the_largest() {
		let mut start = tiles(&[(0.0, 0.0, 1.0, 1.0), (0.0, 0.0, 0.3, 0.3)]);
		start[1].floating = true;
		// The Dock button splits the largest panel along its longer side.
		assert_eq!(
			AREA.dock(&start, 1).unwrap()[1].rect,
			rect(0.5, 0.0, 0.5, 1.0)
		);
		// In a tall area the same panel is taller than wide on screen: split across.
		let tall = Area {
			aspect: 0.5,
			..AREA
		};
		assert_eq!(
			tall.dock(&start, 1).unwrap()[1].rect,
			rect(0.0, 0.5, 1.0, 0.5)
		);
		// Its old place is free once the big panel shrinks.
		start[0].rect = rect(0.3, 0.0, 0.7, 1.0);
		assert_eq!(
			AREA.dock(&start, 1).unwrap()[1].rect,
			rect(0.0, 0.0, 0.3, 0.3)
		);
	}

	#[test]
	fn undocking_a_tab_shows_the_next_and_a_lone_panel_leaves_no_gap() {
		let mut tabs = tiles(&[(0.0, 0.0, 1.0, 1.0), (0.0, 0.0, 1.0, 1.0)]);
		tabs[1].group = 0;
		tabs[1].active = false;
		let next = AREA.undock(&tabs, 0).unwrap();
		assert!(next[0].floating && next[1].active);
		assert_eq!(next[1].rect, rect(0.0, 0.0, 1.0, 1.0));
		// Docked back, it rejoins its group as the tab shown.
		let back = AREA.dock(&next, 0).unwrap();
		assert_eq!(
			(back[0].group, back[0].active, back[1].active),
			(0, true, false)
		);

		// A left column beside two stacked panels, which grow left over it.
		let column = tiles(&[
			(0.0, 0.0, 0.2, 1.0),
			(0.2, 0.0, 0.8, 0.6),
			(0.2, 0.6, 0.8, 0.4),
		]);
		let next = AREA.undock(&column, 0).unwrap();
		assert_eq!((next[1].rect.x, next[1].rect.width), (0.0, 1.0));
		assert_eq!((next[2].rect.x, next[2].rect.width), (0.0, 1.0));
		// The fewest groups win: the bottom one alone grows up over the top one.
		let next = AREA.undock(&column, 1).unwrap();
		assert_eq!(next[2].rect, rect(0.2, 0.0, 0.8, 1.0));
		assert_eq!(next[0], column[0]);
		// A neighbour sticking out past the space's ends cannot fill it.
		let stepped = tiles(&[
			(0.0, 0.0, 0.5, 0.5),
			(0.5, 0.0, 0.5, 1.0),
			(0.0, 0.5, 0.5, 0.5),
		]);
		let next = AREA.undock(&stepped, 0).unwrap();
		assert_eq!(next[2].rect, rect(0.0, 0.0, 0.5, 1.0));
		assert_eq!(next[1], stepped[1]);
	}
}
