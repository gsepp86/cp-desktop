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
        let dir = std::path::PathBuf::from(dir);
        if dir.is_absolute() {
            return dir.join("cpdesktop");
        }
    }
    home_dir().join(".config").join("cpdesktop")
}

pub fn state_dir() -> std::path::PathBuf {
    if let Some(dir) = std::env::var_os("XDG_STATE_HOME") {
        let dir = std::path::PathBuf::from(dir);
        if dir.is_absolute() {
            return dir.join("cpdesktop");
        }
    }
    home_dir().join(".local").join("state").join("cpdesktop")
}

pub fn home_dir() -> std::path::PathBuf {
    match std::env::var_os("HOME") {
        Some(home) if std::path::Path::new(&home).is_absolute() => std::path::PathBuf::from(home),
        _ => std::path::PathBuf::from("/tmp"),
    }
}

/// Write a file atomically so a crashed shell never leaves a truncated config.
///
/// The temporary file is unique per call (pid + counter), created with
/// `O_EXCL` and mode 0600 — config files can hold an API key — then fsynced,
/// renamed over the target, and the parent directory is fsynced so the rename
/// itself survives a power loss. A pre-planted symlink at a predictable tmp
/// path is therefore never followed.
pub fn write_atomic(path: &std::path::Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(parent) = parent {
        std::fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cpdesktop".to_string());
    let dir = parent
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."));

    let mut last_err = None;
    for _ in 0..16 {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = dir.join(format!(".{file_name}.tmp-{}-{n}", std::process::id()));
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)
        {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                last_err = Some(err);
                continue;
            }
            Err(err) => return Err(err),
        };
        let result = (|| -> std::io::Result<()> {
            file.write_all(contents)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&tmp, path)?;
            // Make the rename durable.
            if let Ok(dir_file) = std::fs::File::open(&dir) {
                let _ = dir_file.sync_all();
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        return result;
    }
    Err(last_err.unwrap_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "temporary file collision",
        )
    }))
}

/// Move a corrupt data file aside to `<name>.broken-<unix ts>` so defaults can
/// be written without destroying the user's original. Returns the backup path.
pub fn backup_broken_file(path: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cpdesktop".to_string());
    for attempt in 0..100 {
        let suffix = if attempt == 0 {
            format!("{name}.broken-{ts}")
        } else {
            format!("{name}.broken-{ts}-{attempt}")
        };
        let backup = path.with_file_name(suffix);
        if backup.exists() {
            continue;
        }
        std::fs::rename(path, &backup)?;
        return Ok(backup);
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "no free backup name",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn write_atomic_is_private_and_replaces() {
        let dir = std::env::temp_dir().join(format!("cpdesktop-atomic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        // No tmp litter left behind.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_broken_file_renames_original() {
        let dir = std::env::temp_dir().join(format!("cpdesktop-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("calendar.json");
        std::fs::write(&path, b"{broken").unwrap();
        let backup = backup_broken_file(&path).unwrap();
        assert!(!path.exists());
        assert_eq!(std::fs::read(&backup).unwrap(), b"{broken");
        assert!(backup
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("calendar.json.broken-"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
