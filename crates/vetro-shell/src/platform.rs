//! The one abstraction the shells are written against.
//!
//! Everything above this file is platform independent: the X11 and Wayland
//! backends only create surfaces, hand over input events and (where the protocol
//! allows it) describe the open windows.

use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use vetro_core::KeyPress;
use vetro_ui::Canvas;

/// Handle for a surface the backend created; the shell never sees a window id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SurfaceId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceKind {
    /// The panel itself: a dock that reserves screen space.
    Panel,
    /// A popup above the panel: start menu, calendar, task previews.
    Flyout,
    /// A normal decorated window (settings, calendar app).
    Window,
    /// A fullscreen overlay: screensaver, dim layer.
    Overlay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Bottom,
    Top,
    Center,
}

/// Sizes are logical pixels; the backend multiplies by its scale.
#[derive(Debug, Clone)]
pub struct SurfaceSpec {
    pub kind: SurfaceKind,
    pub title: String,
    pub width: f32,
    pub height: f32,
    pub anchor: Anchor,
    /// Distance from the anchored edge (bottom, or top for a top panel).
    pub margin_bottom: f32,
    /// Horizontal offset of the popup's centre from the screen's centre.
    pub offset_x: f32,
    /// Absolute left margin in logical pixels, used by the Wayland backend
    /// when `offset_x` is non-zero (it cannot centre an offset popup itself).
    pub margin_left: f32,
    /// Whether the surface needs keyboard focus (flyouts with a text field).
    pub keyboard: bool,
    /// Space reserved in the panel's exclusive zone.
    pub exclusive: f32,
}

impl SurfaceSpec {
    pub fn panel(width: f32, height: f32, anchor: Anchor, exclusive: f32) -> SurfaceSpec {
        SurfaceSpec {
            kind: SurfaceKind::Panel,
            title: "Vetro panel".into(),
            width,
            height,
            anchor,
            margin_bottom: 0.0,
            offset_x: 0.0,
            margin_left: 0.0,
            keyboard: true,
            exclusive,
        }
    }

    pub fn flyout(width: f32, height: f32, margin_bottom: f32, offset_x: f32) -> SurfaceSpec {
        SurfaceSpec::flyout_at(width, height, margin_bottom, offset_x, Anchor::Bottom)
    }

    /// A flyout attached to the panel edge: `anchor` is Bottom for a bottom
    /// panel, Top for a top panel, and `margin_bottom` is the distance from
    /// that edge.
    pub fn flyout_at(
        width: f32,
        height: f32,
        margin: f32,
        offset_x: f32,
        anchor: Anchor,
    ) -> SurfaceSpec {
        SurfaceSpec {
            kind: SurfaceKind::Flyout,
            title: "Vetro".into(),
            width,
            height,
            anchor,
            margin_bottom: margin,
            offset_x,
            margin_left: 0.0,
            keyboard: true,
            exclusive: 0.0,
        }
    }

    pub fn window(width: f32, height: f32, title: &str) -> SurfaceSpec {
        SurfaceSpec {
            kind: SurfaceKind::Window,
            title: title.into(),
            width,
            height,
            anchor: Anchor::Center,
            margin_bottom: 0.0,
            offset_x: 0.0,
            margin_left: 0.0,
            keyboard: true,
            exclusive: 0.0,
        }
    }

    pub fn overlay(width: f32, height: f32) -> SurfaceSpec {
        SurfaceSpec {
            kind: SurfaceKind::Overlay,
            title: "Vetro screen".into(),
            width,
            height,
            anchor: Anchor::Center,
            margin_bottom: 0.0,
            offset_x: 0.0,
            margin_left: 0.0,
            keyboard: true,
            exclusive: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub id: u64,
    pub title: String,
    pub app_id: String,
    pub active: bool,
    pub minimized: bool,
}

#[derive(Debug, Clone)]
pub enum PlatformEvent {
    /// The surface's real size, in logical pixels. Sent after creation and on
    /// every resize.
    Configure {
        id: SurfaceId,
        width: f32,
        height: f32,
    },
    Pointer {
        id: SurfaceId,
        x: f32,
        y: f32,
    },
    Leave {
        id: SurfaceId,
    },
    Button {
        id: SurfaceId,
        x: f32,
        y: f32,
        button: u8,
        pressed: bool,
    },
    Scroll {
        id: SurfaceId,
        x: f32,
        y: f32,
        dy: f32,
    },
    Key {
        id: SurfaceId,
        key: KeyPress,
    },
    Focus {
        id: SurfaceId,
        focused: bool,
    },
    CloseRequest {
        id: SurfaceId,
    },
    Gesture(vetro_core::GestureEvent),
    Disconnected,
}

pub trait Platform {
    fn name(&self) -> &'static str;
    fn scale(&self) -> f32;
    /// Ask the window manager to show the desktop (X11 EWMH). No-op elsewhere.
    fn show_desktop(&mut self) {}
    fn create_surface(&mut self, spec: SurfaceSpec) -> Result<SurfaceId, String>;
    fn destroy_surface(&mut self, id: SurfaceId);
    fn present(&mut self, id: SurfaceId, canvas: &Canvas) -> Result<(), String>;
    fn poll(&mut self, timeout: Duration) -> Result<Vec<PlatformEvent>, String>;
    /// Time since the last user input, when the platform can tell.
    fn idle(&mut self) -> Option<Duration>;
    fn windows(&mut self) -> Vec<WindowInfo>;
    fn active_window(&mut self) -> Option<u64>;
    fn focus_window(&mut self, window: u64);
    fn close_window(&mut self, window: u64);
    fn thumbnail(&mut self, window: u64, width: u32, height: u32) -> Option<Pixmap>;
    /// Screen size in logical pixels, when known before the first configure.
    fn screen_size(&mut self) -> Option<(f32, f32)>;
    /// Whether the platform can deliver trackpad gestures to us.
    fn gestures_available(&self) -> bool {
        false
    }
    /// True when the surface has no per-pixel alpha (X11 without a compositor),
    /// so the shell flattens each frame over an opaque background first.
    fn opaque(&self) -> bool {
        false
    }
    fn tick(&mut self) {}
}

/// Frames are cheap; animations ask for 60 Hz, idle waits for the clock.
pub const FRAME: Duration = Duration::from_millis(16);
pub const IDLE_TICK: Duration = Duration::from_millis(200);

pub fn now_ms(start: Instant) -> u64 {
    start.elapsed().as_millis() as u64
}

/// Pick a backend: Wayland when a compositor is running, X11 (also for XWayland
/// sessions) otherwise.
pub fn connect() -> Result<Box<dyn Platform>, String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        match crate::wayland::WaylandPlatform::connect() {
            Ok(platform) => return Ok(Box::new(platform)),
            Err(err) => eprintln!("vetro: wayland backend unavailable ({err}); trying x11"),
        }
    }
    crate::x11::X11Platform::connect().map(|platform| Box::new(platform) as Box<dyn Platform>)
}
