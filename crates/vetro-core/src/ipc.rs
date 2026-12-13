//! IPC between the panel, the settings window, the calendar and the power
//! daemon. One line of JSON per message over a Unix socket in `XDG_RUNTIME_DIR`.

use crate::config::{
    IconStyle, PanelPosition, ScreensaverStyle, StartMenuStyle, ThemeMode, ThemeStyle,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
pub enum Command {
    Ping,
    /// Open (or focus) a desktop entry by id, e.g. `firefox.desktop`.
    OpenApp { id: String },
    ToggleStart,
    CloseStart,
    ToggleCalendar,
    OpenSettings { page: String },
    OpenCalendar,
    ShowDesktop,
    TaskView,
    SwitchApp { forward: bool },
    SwitchWorkspace { forward: bool },
    Lock,
    StartScreensaver,
    StopScreensaver,
    /// Fed by an external helper that reads libinput (see README): the shell
    /// turns it into the configured Windows 11 style action.
    Gesture {
        fingers: u8,
        direction: String,
    },
    /// Ask the shell how it is doing; the reply is an `Event::Status`.
    Status,
    /// Apply a setting and persist it.
    Apply { change: SettingChange },
    /// Re-read `config.toml` from disk.
    Reload,
    /// Re-read the application catalog after an install or a removal.
    ReloadApps,
    Quit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum Event {
    Ok,
    Status {
        version: String,
        backend: String,
        session: String,
        idle_secs: u64,
        surfaces: usize,
    },
    Alarm {
        id: u64,
        title: String,
        when: String,
    },
    Error { message: String },
}

/// Every user-visible setting. Kept as one flat enum so the settings window
/// only has to send a value, and the shell only has to apply it once.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "setting", content = "value", rename_all = "kebab-case")]
pub enum SettingChange {
    Language(String),
    ThemeMode(ThemeMode),
    ThemeStyle(ThemeStyle),
    Accent(String),
    Transparency(f32),
    CornerRadius(f32),
    Animations(bool),
    AnimationSpeed(f32),
    PanelPosition(PanelPosition),
    StartMenuStyle(StartMenuStyle),
    HotCorners(bool),
    #[serde(rename_all = "kebab-case")]
    CornerAction {
        corner: String,
        action: String,
    },
    Workspaces(u8),
    ShowWorkspaces(bool),
    IconStyle(IconStyle),
    Volume(f32),
    Muted(bool),
    SystemSounds(bool),
    Mixer(String),
    DisplayScale(f32),
    DisplayMode(String),
    AssistantEnabled(bool),
    AssistantProvider(String),
    AssistantKey(String),
    AssistantModel(String),
    AssistantMaxLines(u32),
    AssistantSpeak(bool),
    StorePreferred(String),
    #[serde(rename_all = "kebab-case")]
    StoreFormat {
        format: String,
        on: bool,
    },
    StoreOnlyInstalled(bool),
    WallpaperEnabled(bool),
    WallpaperDirectory(String),
    WallpaperEvery(u64),
    WallpaperMode(String),
    WallpaperShuffle(bool),
    PanelHeight(f32),
    PanelLabels(bool),
    Clock24h(bool),
    ClockSeconds(bool),
    Thumbnails(bool),
    ThumbnailDelay(u64),
    Gestures(bool),
    GestureFingers(u8),
    GestureThreshold(f32),
    #[serde(rename_all = "kebab-case")]
    GestureBinding {
        slot: String,
        action: String,
    },
    PowerEnabled(bool),
    DimAfter(u64),
    ScreenOffAfter(u64),
    LockAfter(u64),
    SuspendAfter(u64),
    ScreensaverEnabled(bool),
    ScreensaverIdle(u64),
    ScreensaverStyle(ScreensaverStyle),
    ScreensaverLock(bool),
    CalendarWeekMonday(bool),
    CalendarReminder(u32),
    CalendarSnooze(u32),
    CalendarSound(bool),
}

/// Where the daemons listen. `$XDG_RUNTIME_DIR` when set, else `/tmp` with the
/// uid appended so two users on one box never collide.
pub fn socket_path() -> PathBuf {
    let dir = match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(dir) => PathBuf::from(dir).join("cpdesktop"),
        None => PathBuf::from(format!("/tmp/cpdesktop-{}", uid())),
    };
    dir.join("ipc.sock")
}

fn uid() -> u32 {
    // Avoid pulling in libc here: read it from /proc, fall back to 0.
    std::fs::read_to_string("/proc/self/loginuid")
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0)
}

/// Send one command to the running shell and wait for its reply.
pub fn send(command: &Command) -> Result<Event, String> {
    use std::io::{BufRead, BufReader, Write};
    let path = socket_path();
    let mut stream = std::os::unix::net::UnixStream::connect(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let line = serde_json::to_string(command).map_err(|e| e.to_string())?;
    stream
        .write_all(format!("{line}\n").as_bytes())
        .map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream);
    let mut buf = String::new();
    reader
        .read_line(&mut buf)
        .map_err(|e| e.to_string())?;
    serde_json::from_str(buf.trim()).map_err(|e| format!("bad reply: {e}"))
}

/// Fire-and-forget variant for the launcher paths (`vetro-open ...`).
pub fn send_detached(command: Command) {
    let path = socket_path();
    if let Ok(mut stream) = std::os::unix::net::UnixStream::connect(&path) {
        if let Ok(line) = serde_json::to_string(&command) {
            use std::io::Write;
            let _ = stream.write_all(format!("{line}\n").as_bytes());
        }
    }
}
