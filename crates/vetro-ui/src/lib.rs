//! Immediate-mode drawing for the Vetro shell.
//!
//! Everything here is pure: a surface is a [`Canvas`], a frame is a function
//! that draws into it, and a [`Ui`] collects hit regions while drawing so the
//! platform backends can turn a click at `(x, y)` into an action.
//!
//! Coordinates are logical pixels; [`Canvas`] multiplies by the UI scale.

pub mod assistant_view;
pub mod calendar_view;
pub mod canvas;
pub mod icons;
pub mod panel;
pub mod screensaver;
pub mod settings_view;
pub mod setup_view;
pub mod startmenu;
pub mod store_view;
pub mod widgets;

pub use canvas::{Canvas, Rect};
pub use icons::Icon;
pub use widgets::{Hit, HitId, Ui};

/// Glyph style hooks, re-exported so the shell can set it once per frame.
pub use icons::set_style as set_icon_style;
