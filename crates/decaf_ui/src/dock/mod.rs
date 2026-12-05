//! A dock of panels laid out freely in an area. Panels move and resize to any
//! position, and their edges snap onto nearby edges, so neat layouts are easy
//! without a fixed grid. The edges along one line form a border, which drags
//! as one; borders snapped together merge. A panel can be undocked into a
//! window of its own, and docked back.
//!
//! The Slint side lives in `@decaf/components/dock/`. Panels are declared once,
//! each with its title, default edges (in percent) and content, in a component
//! both the main window and the panels' own windows hold:
//!
//! ```slint
//! export * from "@decaf/rust.slint";
//!
//! component Panels inherits DockArea {
//!     DockPanel { title: "Mixer"; left: 0%; top: 70%; right: 100%; bottom: 100%; Mixer {} }
//! }
//! export component PanelWindow inherits DockWindow { Panels {} }
//! export component MainWindow inherits FramedWindow { Panels {} }
//! ```
//!
//! and the Rust side binds the main window once:
//!
//! ```ignore
//! let ui = MainWindow::new()?;
//! decaf_ui::bind_frame!(ui);
//! let dock = decaf_ui::bind_dock!(ui, PanelWindow);
//! ```

mod bind;
mod border;
mod layout;
mod model;

pub use border::{Border, snap_line};
pub use layout::{Area, Rect, Tile};
pub use model::{DockModel, Fields};

#[doc(hidden)]
pub use slint as __slint;
