# Vendored crates

## winit

winit 0.30.13 from crates.io, used in place of the published crate through `[patch.crates-io]` in the root
`Cargo.toml`. Slint creates its windows with it.

It adds one window attribute, `WindowAttributesExtWayland::with_shadow_margin(margin, grab)`, for a window without
decorations that draws its own frame and shadow, the shadow in a transparent margin around it. Every change is marked
with an `sws:` comment.

- Wayland (`src/platform/wayland.rs`, `src/platform_impl/linux/mod.rs`, `src/platform_impl/linux/wayland/window/`):
  the window geometry given to the compositor leaves the margin out, so the compositor places, snaps, tiles and
  resizes the window by its visible edges. Sizes the compositor asks for, and the minimum and maximum sizes given to
  it, are those of the visible window. Input reaches the window only within `grab` of its visible edges while it
  floats, and at them otherwise.
- X11 (`src/platform_impl/linux/x11/`): the margin is announced with `_GTK_FRAME_EXTENTS`, as GTK does, which window
  managers such as KWin and Mutter use to place, snap and maximize by the visible edges. An input shape lets clicks on
  the shadow through; it is set again on each resize. The margin only looks empty under a compositing window manager.

Windows and macOS need no patch: winit's own `with_undecorated_shadow` (Windows) and full-size content view with a
transparent title bar (macOS) keep the system's shadow, rounded corners, snapping and resize edges.

When updating winit, copy the new version here and apply the same changes, or drop them once winit supports this.

License: Apache-2.0, see `winit/LICENSE`.
