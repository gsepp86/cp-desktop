//! Shared building blocks for the Vetro desktop environment.
//!
//! Nothing in here talks to a display server: the platform backends live in
//! `vetro-shell`, the drawing code in `vetro-ui`. That split keeps the shell's
//! behaviour testable with plain `cargo test`.

pub mod apps;
pub mod assistant;
pub mod config;
pub mod fonts;
pub mod gesture;
pub mod i18n;
pub mod ipc;
pub mod keys;
pub mod power;
pub mod setup_catalog;
pub mod store_catalog;
pub mod theme;

pub use config::Config;
pub use gesture::{Direction, GestureAction, GestureEvent};
pub use i18n::{tr, Lang};
pub use keys::KeyPress;
pub use theme::{Rgba, Theme};

/// Directory holding CP-Desktop's config, state and runtime files.
pub fn config_dir() -> std::path::PathBuf {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME") {
        return std::path::PathBuf::from(dir).join("cpdesktop");
    }
    home_dir().join(".config").join("cpdesktop")
}

pub fn state_dir() -> std::path::PathBuf {
    if let Some(dir) = std::env::var_os("XDG_STATE_HOME") {
        return std::path::PathBuf::from(dir).join("cpdesktop");
    }
    home_dir().join(".local").join("state").join("cpdesktop")
}

pub fn home_dir() -> std::path::PathBuf {
    match std::env::var_os("HOME") {
        Some(home) => std::path::PathBuf::from(home),
        None => std::path::PathBuf::from("/tmp"),
    }
}

/// Write a file atomically so a crashed shell never leaves a truncated config.
pub fn write_atomic(path: &std::path::Path, contents: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}
