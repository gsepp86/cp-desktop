//! The Vetro shell: one process that owns the panel and its flyouts, plus the
//! small binaries that live next to it.

pub mod app;
pub mod ipc_server;
pub mod platform;
pub mod x11;

#[cfg(unix)]
pub mod wayland;

pub use app::Shell;
pub use platform::{SurfaceId, SurfaceKind, SurfaceSpec};

/// Keep the old spelling working for the binaries that import `app` directly.
pub use app as shell_app;