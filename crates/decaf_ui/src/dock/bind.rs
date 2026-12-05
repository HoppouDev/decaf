/// Binds the `Dock` global of an app's main window to a [`DockModel`], which
/// then handles every panel registration and layout change, and opens each
/// panel that is undocked in a window of its own: a new `$window`, which must
/// inherit `DockWindow` and hold the same panels as the main window. The
/// panel goes back into the main window from its window's Dock button, or
/// when its window is closed. Call it once, right after creating the main
/// window (and after `bind_frame!`). Returns the main window's model, to
/// inspect or save the layout.
///
/// The app's main `.slint` file must export `$window` and re-export
/// `@decaf/rust.slint`, so `slint::include_modules!()` generates them in scope
/// here.
///
/// [`DockModel`]: crate::dock::DockModel
#[macro_export]
macro_rules! bind_dock {
	($ui:expr, $window:ty) => {{
		use std::cell::RefCell;
		use std::rc::Rc;

		use $crate::dock::__slint::{ComponentHandle, Global};
		use $crate::dock::{Area, Border, DockModel, Fields, Rect, Tile};

		type Model = DockModel<DockTile, DockBorder>;

		fn fields() -> Fields<DockTile, DockBorder> {
			Fields {
				new: |key, title| DockTile {
					key: key.into(),
					title: title.into(),
					..Default::default()
				},
				key: |t| t.key.as_str(),
				tile: |t| Tile {
					rect: Rect {
						x: t.left,
						y: t.top,
						width: t.width,
						height: t.height,
					},
					floating: t.floating,
					group: t.group as u32,
					active: t.active,
				},
				set_tile: |t, tile| {
					(t.left, t.top) = (tile.rect.x, tile.rect.y);
					(t.width, t.height) = (tile.rect.width, tile.rect.height);
					t.floating = tile.floating;
					(t.group, t.active) = (tile.group as i32, tile.active);
				},
				border: |b: Border| DockBorder {
					vertical: b.vertical,
					line: b.line,
					start: b.start,
					end: b.end,
				},
			}
		}

		/// The area's shape and smallest panel, read from `ui` on each change.
		fn area<C>(ui: &C) -> impl Fn() -> Area + 'static
		where
			C: ComponentHandle + 'static,
			for<'a> Dock<'a>: Global<'a, C>,
		{
			let weak = ui.as_weak();
			move || {
				weak.upgrade().map_or(
					Area {
						min_width: 0.0,
						min_height: 0.0,
						aspect: 1.0,
					},
					|ui| {
						let api = ui.global::<Dock>();
						// An area not laid out yet has no size to take a fraction of.
						let fraction = |px: f32, of: f32| if of > 0.0 { px / of } else { 0.0 };
						let (w, h) = (api.get_span_x(), api.get_span_y());
						Area {
							min_width: fraction(api.get_min_panel_width(), w),
							min_height: fraction(api.get_min_panel_height(), h),
							aspect: if w > 0.0 && h > 0.0 { w / h } else { 1.0 },
						}
					},
				)
			}
		}

		/// Hands `ui`'s dock to `dock`, except docking and undocking, which
		/// depend on the window.
		fn bind<C>(ui: &C, dock: &Rc<Model>)
		where
			C: ComponentHandle,
			for<'a> Dock<'a>: Global<'a, C>,
		{
			let api = ui.global::<Dock>();
			api.set_tiles(dock.model());
			api.set_borders(dock.border_model());
			let d = dock.clone();
			api.on_register(move |key, title, x, y, width, height| {
				let rect = Rect {
					x,
					y,
					width,
					height,
				};
				d.register(&key, &title, rect).map_or(-1, |i| i as i32)
			});
			let d = dock.clone();
			api.on_preview_drop(move |i, x, y, px, py, rx, ry| {
				let r = d
					.preview_drop(i as usize, (x, y), (px, py), (rx, ry))
					.unwrap_or_default();
				DockRect {
					x: r.x,
					y: r.y,
					width: r.width,
					height: r.height,
				}
			});
			let d = dock.clone();
			api.on_drop_tile(move |i, x, y, px, py, rx, ry| {
				d.drop_tile(i as usize, (x, y), (px, py), (rx, ry));
			});
			let d = dock.clone();
			api.on_activate(move |i| {
				d.activate(i as usize);
			});
			let d = dock.clone();
			api.on_begin_border_drag(move |i, at, split| {
				d.begin_border_drag(i as usize, split.then_some(at));
			});
			let d = dock.clone();
			api.on_drag_border(move |pos, reach| d.drag_border(pos, reach));
			let d = dock.clone();
			api.on_end_border_drag(move || d.end_border_drag());
			// Panels created before now register as soon as they see this.
			api.set_bound(true);
		}

		/// Opens the window of panel `row`, `size` logical pixels inside its frame.
		fn open(
			main: Rc<Model>,
			windows: Rc<RefCell<Vec<(String, $window)>>>,
			row: DockTile,
			size: (f32, f32),
			palette: ThemePalette,
			density: f32,
		) {
			let key = row.key.to_string();
			let window = match <$window>::new() {
				Ok(window) => window,
				Err(_) => {
					// Not lost: back into the main window.
					if let Some(i) = main.index(&key) {
						main.dock(i);
					}
					return;
				}
			};
			$crate::bind_frame!(window);
			let theme = window.global::<Theme>();
			theme.set_palette(palette);
			theme.set_density(density);
			let frame = window.global::<Frame>();
			let margin = 2.0 * frame.get_shadow_margin();
			let title_bar = theme.get_title_bar_height();
			bind(
				&window,
				&DockModel::panel_window(area(&window), fields(), row),
			);

			// Docks the panel back into the main window and closes its own,
			// once the click that asked for it is done with the window.
			let back = Rc::new({
				let (main, windows, key) = (main.clone(), windows.clone(), key.clone());
				move || {
					if let Some(i) = main.index(&key) {
						main.dock(i);
					}
					let (windows, key) = (windows.clone(), key.clone());
					$crate::dock::__slint::Timer::single_shot(
						std::time::Duration::ZERO,
						move || {
							let mut windows = windows.borrow_mut();
							if let Some(at) = windows.iter().position(|(k, _)| *k == key) {
								let (_, window) = windows.remove(at);
								let _ = window.hide();
							}
						},
					);
				}
			});
			let b = back.clone();
			window.global::<Dock>().on_dock(move |_| b());
			let b = back.clone();
			frame.on_close(move || b());
			window.window().on_close_requested(move || {
				back();
				$crate::dock::__slint::CloseRequestResponse::KeepWindowShown
			});

			window
				.window()
				.set_size($crate::dock::__slint::LogicalSize::new(
					size.0 + margin,
					size.1 + title_bar + margin,
				));
			if window.show().is_err() {
				if let Some(i) = main.index(&key) {
					main.dock(i);
				}
				return;
			}
			windows.borrow_mut().push((key, window));
		}

		let ui = &$ui;
		let main = DockModel::new(area(ui), fields());
		bind(ui, &main);
		// Closing the main window quits, panel windows and all.
		ui.global::<Frame>().on_close(|| {
			let _ = $crate::dock::__slint::quit_event_loop();
		});
		ui.window().on_close_requested(|| {
			let _ = $crate::dock::__slint::quit_event_loop();
			$crate::dock::__slint::CloseRequestResponse::HideWindow
		});
		let windows: Rc<RefCell<Vec<(String, $window)>>> = Rc::default();
		let api = ui.global::<Dock>();
		let d = main.clone();
		api.on_dock(move |i| {
			d.dock(i as usize);
		});
		let (d, weak) = (main.clone(), ui.as_weak());
		api.on_undock(move |i| {
			let (Some(ui), Some(row)) = (weak.upgrade(), d.row(i as usize)) else {
				return;
			};
			// As large as the panel is now.
			let api = ui.global::<Dock>();
			let size = (
				row.width * api.get_span_x() - api.get_gap(),
				row.height * api.get_span_y() - api.get_gap(),
			);
			let palette = ui.global::<Theme>().get_palette();
			let density = ui.global::<Theme>().get_density();
			if !d.undock(i as usize) {
				return;
			}
			// A window opened within a callback is not mapped yet.
			let (d, windows) = (d.clone(), windows.clone());
			$crate::dock::__slint::Timer::single_shot(std::time::Duration::ZERO, move || {
				open(d, windows, row, size, palette, density);
			});
		});
		main
	}};
}
