//! The window's own frame, in place of the system's: a title bar with the
//! window's buttons, drawn by `FramedWindow` in `@decaf/components/frame/`.
//!
//! Each platform keeps what makes a window feel native there:
//!
//! - Linux (Wayland and X11): the frame draws its own shadow in a transparent
//!   margin, which the patched winit (see `vendor/README.md`) tells the
//!   system about, so the window still snaps, tiles and maximizes by its
//!   visible edges and clicks on the shadow pass through.
//! - Windows: the system's own shadow and resize edges stay, through winit's
//!   `with_undecorated_shadow`.
//! - macOS: the system's title bar stays, transparent, with its traffic
//!   lights over the frame's title bar, and the system's shadow and corners.
//!
//! Set it up before creating any window, and bind each window once:
//!
//! ```ignore
//! let selector = decaf_ui::frame::with_frame(slint::BackendSelector::new());
//! selector.select()?;
//! let ui = MainWindow::new()?;
//! decaf_ui::bind_frame!(ui);
//! ```

/// Width of the transparent margin the shadow is drawn in, in logical pixels.
#[cfg(all(
	unix,
	not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
pub const SHADOW_MARGIN: u32 = 16;
#[cfg(not(all(
	unix,
	not(any(target_os = "macos", target_os = "ios", target_os = "android"))
)))]
pub const SHADOW_MARGIN: u32 = 0;

/// How far past the visible edges the pointer still resizes the window.
pub const RESIZE_GRAB: u32 = 6;

/// Asks for the platform's window attributes that go with the frame, on every
/// window the selector creates.
pub fn with_frame(selector: slint::BackendSelector) -> slint::BackendSelector {
	selector.with_winit_window_attributes_hook(platform_attributes)
}

#[cfg(all(
	unix,
	not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
fn platform_attributes(
	attributes: slint::winit_030::winit::window::WindowAttributes,
) -> slint::winit_030::winit::window::WindowAttributes {
	use slint::winit_030::winit::platform::wayland::WindowAttributesExtWayland;
	// shortcut: X11 without a compositor shows the margin black; detect `_NET_WM_CM_S0` if that matters.
	attributes.with_shadow_margin(SHADOW_MARGIN, RESIZE_GRAB)
}

#[cfg(target_os = "windows")]
fn platform_attributes(
	attributes: slint::winit_030::winit::window::WindowAttributes,
) -> slint::winit_030::winit::window::WindowAttributes {
	use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
	attributes.with_undecorated_shadow(true)
}

#[cfg(target_os = "macos")]
fn platform_attributes(
	attributes: slint::winit_030::winit::window::WindowAttributes,
) -> slint::winit_030::winit::window::WindowAttributes {
	use slint::winit_030::winit::platform::macos::WindowAttributesExtMacOS;
	attributes
		.with_titlebar_transparent(true)
		.with_fullsize_content_view(true)
		.with_title_hidden(true)
}

#[cfg(not(any(
	target_os = "windows",
	target_os = "macos",
	all(unix, not(any(target_os = "ios", target_os = "android")))
)))]
fn platform_attributes(
	attributes: slint::winit_030::winit::window::WindowAttributes,
) -> slint::winit_030::winit::window::WindowAttributes {
	attributes
}

#[doc(hidden)]
pub use slint as __slint;

/// Binds the `Frame` global of a window made with `FramedWindow`: its
/// minimize, maximize and close buttons, and whether the system has the
/// window maximized or fullscreen, which it can change without the buttons
/// (by snapping, or a shortcut). Closing hides the window, which ends
/// `run()` once no window is left.
///
/// The app's main `.slint` file must re-export `Frame`, so
/// `slint::include_modules!()` generates it in scope here.
#[macro_export]
macro_rules! bind_frame {
	($ui:expr) => {{
		use $crate::frame::__slint::ComponentHandle as _;
		use $crate::frame::__slint::winit_030::{EventResult, WinitWindowAccessor as _};

		let ui = &$ui;
		let api = ui.global::<Frame>();
		api.set_shadow_margin($crate::frame::SHADOW_MARGIN as f32);
		let weak = ui.as_weak();
		api.on_minimize(move || {
			if let Some(ui) = weak.upgrade() {
				ui.window().set_minimized(true);
			}
		});
		let weak = ui.as_weak();
		api.on_toggle_maximized(move || {
			if let Some(ui) = weak.upgrade() {
				let maximized = !ui.window().is_maximized();
				ui.window().set_maximized(maximized);
				ui.global::<Frame>().set_maximized(maximized);
			}
		});
		let weak = ui.as_weak();
		api.on_close(move || {
			if let Some(ui) = weak.upgrade() {
				let _ = ui.hide();
			}
		});
		let weak = ui.as_weak();
		ui.window().on_winit_window_event(move |window, _| {
			if let Some(ui) = weak.upgrade() {
				let api = ui.global::<Frame>();
				api.set_maximized(window.is_maximized());
				api.set_fullscreen(window.is_fullscreen());
			}
			EventResult::Propagate
		});
	}};
}
