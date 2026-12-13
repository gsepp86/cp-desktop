//! `config.toml` — every knob the shell exposes, with sane defaults.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// `""`/`auto` follows `$LANG`; `en` and `it` force a language.
    pub language: String,
    pub theme: ThemeSettings,
    pub panel: PanelSettings,
    pub gestures: GestureSettings,
    pub power: PowerSettings,
    pub screensaver: ScreensaverSettings,
    pub calendar: CalendarSettings,
    pub sound: SoundSettings,
    pub display: DisplaySettings,
    pub assistant: AssistantConfig,
    pub store: StoreSettings,
    pub wallpaper: WallpaperSettings,
}

/// Wallpapers that follow a schedule, from a folder the user controls.
///
/// The desktop cannot set the wallpaper itself on Wayland (the compositor owns
/// the background), so the shell asks `swaybg` — or `feh` on X11 — to do it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WallpaperSettings {
    pub enabled: bool,
    /// Folder of images; empty means `~/Pictures/Wallpapers`.
    pub directory: String,
    /// Minutes between changes; 0 keeps the current one.
    pub every_min: u64,
    /// `fill`, `fit`, `stretch` or `center`, passed to the setter.
    pub mode: String,
    /// Where to find more wallpapers, opened by the settings window.
    pub gallery: String,
    /// Pick a random file instead of the next one.
    pub shuffle: bool,
}

impl Default for WallpaperSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            directory: String::new(),
            every_min: 30,
            mode: "fill".into(),
            gallery: "https://wallhaven.cc".into(),
            shuffle: true,
        }
    }
}

/// The app store: which formats to list, and which one to prefer.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StoreSettings {
    /// `flatpak`, `snap`, `native` or `appimage`.
    pub preferred: String,
    pub show_flatpak: bool,
    pub show_snap: bool,
    pub show_native: bool,
    pub show_appimage: bool,
    /// List only what is already installed.
    pub only_installed: bool,
}

impl Default for StoreSettings {
    fn default() -> Self {
        Self {
            preferred: "flatpak".into(),
            show_flatpak: true,
            show_snap: true,
            show_native: true,
            show_appimage: true,
            only_installed: false,
        }
    }
}

/// Sound: the mixer the panel's volume button drives, and whether the shell
/// plays feedback sounds.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundSettings {
    /// 0..1, mirrored to the system mixer on change.
    pub volume: f32,
    pub muted: bool,
    /// Play the freedesktop sound theme for notifications and alarms.
    pub system_sounds: bool,
    /// `wpctl` (PipeWire), `pactl` (PulseAudio) or empty to detect.
    pub mixer: String,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            volume: 0.6,
            muted: false,
            system_sounds: true,
            mixer: String::new(),
        }
    }
}

/// Display: the shell cannot change the mode itself (that belongs to the
/// compositor), but it keeps the preference and tells the user the command.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplaySettings {
    /// UI scale; 0 = detect.
    pub scale: f32,
    /// Preferred mode, e.g. `1920x1080@60`. Empty = whatever is current.
    pub mode: String,
    pub show_on_all_monitors: bool,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            scale: 0.0,
            mode: String::new(),
            show_on_all_monitors: true,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: String::new(),
            theme: ThemeSettings::default(),
            panel: PanelSettings::default(),
            gestures: GestureSettings::default(),
            power: PowerSettings::default(),
            screensaver: ScreensaverSettings::default(),
            calendar: CalendarSettings::default(),
            sound: SoundSettings::default(),
            display: DisplaySettings::default(),
            assistant: AssistantConfig::default(),
            store: StoreSettings::default(),
            wallpaper: WallpaperSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Dark,
    Light,
    Auto,
}

/// Which design language the shell speaks. Both are fully drawn by the same
/// code; the style changes palette, radii, control shapes and typography.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeStyle {
    Windows11,
    MacOs,
}

/// The online assistant, Siri style: on-device intents first, the model only
/// for real questions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AssistantConfig {
    pub enabled: bool,
    /// `auto` prefers a local Ollama, then OpenRouter.
    pub provider: String,
    /// OpenRouter key (free tier). Never written by the shell itself.
    pub api_key: String,
    /// Empty picks the model from the question.
    pub model: String,
    /// Answers are clamped to this many lines unless the question asks to
    /// elaborate.
    pub max_lines: u32,
    /// Read answers aloud with `spd-say`/`espeak-ng`.
    pub speak: bool,
    /// Local Ollama endpoint.
    pub ollama_url: String,
}

impl Default for AssistantConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: "auto".into(),
            api_key: String::new(),
            model: String::new(),
            max_lines: 3,
            speak: false,
            ollama_url: "http://127.0.0.1:11434".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeSettings {
    pub style: ThemeStyle,
    pub mode: ThemeMode,
    /// Hex colour, e.g. `#4cc2ff`. Empty means "Windows 11 default blue".
    pub accent: String,
    /// 0.0 = fully opaque, 1.0 = fully transparent mica.
    pub transparency: f32,
    pub animations: bool,
    /// Multiplier on every animation duration.
    pub animation_speed: f32,
    pub corner_radius: f32,
    /// Font family substring, e.g. `Inter`. Empty = auto-detect.
    pub font: String,
    /// Glyph style for the panel and the menus.
    pub icons: IconStyle,
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            style: ThemeStyle::Windows11,
            mode: ThemeMode::Dark,
            accent: String::new(),
            transparency: 0.18,
            animations: true,
            animation_speed: 1.0,
            corner_radius: 8.0,
            font: String::new(),
            icons: IconStyle::Fluent,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelPosition {
    Bottom,
    Top,
}

/// How the start menu is laid out. Windows and Whisker open attached to the
/// bar; the macOS theme lifts every flyout by a small gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StartMenuStyle {
    /// Pinned grid, recommended list, search on top — the Windows 11 look.
    Windows,
    /// Two columns: categories on the left, apps on the right, favourites in a
    /// strip at the bottom. The whisker menu, made minimal.
    Whisker,
    /// The macOS Launchpad: icon pages, search on top, page dots and a trash
    /// can that uninstalls the apps you put in it.
    Launchpad,
}

impl StartMenuStyle {
    pub fn id(self) -> &'static str {
        match self {
            StartMenuStyle::Windows => "windows",
            StartMenuStyle::Whisker => "whisker",
            StartMenuStyle::Launchpad => "launchpad",
        }
    }

    /// The style the settings window shows next.
    pub fn next(self) -> StartMenuStyle {
        match self {
            StartMenuStyle::Windows => StartMenuStyle::Whisker,
            StartMenuStyle::Whisker => StartMenuStyle::Launchpad,
            StartMenuStyle::Launchpad => StartMenuStyle::Windows,
        }
    }
}

/// How the shell draws its glyphs. `Fluent` is the Windows 11 look, `Outline`
/// is thinner and lighter (cheaper on a busy compositor), `Filled` is bold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconStyle {
    Fluent,
    Outline,
    Filled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelSettings {
    pub height: f32,
    pub icon_size: f32,
    pub position: PanelPosition,
    pub start_menu: StartMenuStyle,
    /// Hot corners: pointer resting in a corner triggers an action.
    pub hot_corners: bool,
    pub corner_top_left: String,
    pub corner_top_right: String,
    pub corner_bottom_left: String,
    pub corner_bottom_right: String,
    /// How long the pointer has to rest in a corner, in milliseconds.
    pub corner_delay_ms: u64,
    /// Number of virtual desktops the panel offers a switcher for.
    pub workspaces: u8,
    /// Show the workspace strip next to the start button.
    pub show_workspaces: bool,
    pub show_labels: bool,
    pub pinned: Vec<String>,
    pub clock_24h: bool,
    pub show_seconds: bool,
    pub show_battery: bool,
    pub show_network: bool,
    pub show_volume: bool,
    /// Thumbnails on hover (Windows 11 style task previews).
    pub thumbnails: bool,
    pub thumbnail_delay_ms: u64,
    /// Height of the preview card, the width keeps the window's aspect ratio.
    pub thumbnail_height: f32,
    pub thumbnail_max_width: f32,
    /// UI scale; 0.0 = detect from the monitor's DPI.
    pub scale: f32,
    /// Pixels taken away from fullscreen windows (the panel's exclusive zone).
    pub reserve_space: bool,
}

impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            height: 48.0,
            icon_size: 24.0,
            position: PanelPosition::Bottom,
            start_menu: StartMenuStyle::Windows,
            hot_corners: false,
            corner_top_left: "task-view".into(),
            corner_top_right: "show-desktop".into(),
            corner_bottom_left: "start-menu".into(),
            corner_bottom_right: "calendar".into(),
            corner_delay_ms: 350,
            workspaces: 4,
            show_workspaces: true,
            show_labels: false,
            pinned: vec![
                "firefox.desktop".into(),
                "org.gnome.Nautilus.desktop".into(),
                "org.gnome.Terminal.desktop".into(),
                "code.desktop".into(),
            ],
            clock_24h: true,
            show_seconds: false,
            show_battery: true,
            show_network: true,
            show_volume: true,
            thumbnails: true,
            thumbnail_delay_ms: 250,
            thumbnail_height: 132.0,
            thumbnail_max_width: 260.0,
            scale: 0.0,
            reserve_space: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GestureSettings {
    pub enabled: bool,
    /// How many fingers a trackpad gesture needs before it is reported.
    pub fingers: u8,
    pub threshold_px: f32,
    /// Minimum px/ms before a swipe counts.
    pub velocity_px_ms: f32,
    pub ms_between_events: u64,
    pub swipe_up: String,
    pub swipe_down: String,
    pub swipe_left: String,
    pub swipe_right: String,
    pub four_finger_left: String,
    pub four_finger_right: String,
    pub pinch_in: String,
    pub pinch_out: String,
    pub tap_three: String,
    /// Ignore gestures that start within this many px of a screen edge.
    pub edge_guard_px: f32,
}

impl Default for GestureSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            fingers: 3,
            threshold_px: 56.0,
            velocity_px_ms: 0.12,
            ms_between_events: 700,
            swipe_up: "task-view".into(),
            swipe_down: "show-desktop".into(),
            swipe_left: "switch-app-next".into(),
            swipe_right: "switch-app-prev".into(),
            four_finger_left: "switch-desktop-next".into(),
            four_finger_right: "switch-desktop-prev".into(),
            pinch_in: "nothing".into(),
            pinch_out: "nothing".into(),
            tap_three: "search".into(),
            edge_guard_px: 8.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PowerSettings {
    pub enabled: bool,
    /// Seconds of idle before the screen dims to `dim_level`.
    pub dim_after_secs: u64,
    pub dim_level: f32,
    pub screen_off_after_secs: u64,
    pub lock_after_secs: u64,
    /// 0 disables suspend.
    pub suspend_after_secs: u64,
    /// Suspend earlier when the battery drops below this percentage (0 = off).
    pub battery_suspend_at: u8,
    /// Keep the session awake while a fullscreen window is focused.
    pub inhibit_fullscreen: bool,
}

impl Default for PowerSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            dim_after_secs: 180,
            dim_level: 0.35,
            screen_off_after_secs: 300,
            lock_after_secs: 600,
            suspend_after_secs: 0,
            battery_suspend_at: 5,
            inhibit_fullscreen: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScreensaverStyle {
    Clock,
    Blank,
    Gradient,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreensaverSettings {
    pub enabled: bool,
    pub idle_secs: u64,
    pub style: ScreensaverStyle,
    /// Also lock the session (`loginctl lock-session`) when the saver starts.
    pub lock: bool,
    pub fade_in_ms: u64,
    pub show_date: bool,
}

impl Default for ScreensaverSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            idle_secs: 240,
            style: ScreensaverStyle::Clock,
            lock: false,
            fade_in_ms: 400,
            show_date: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarSettings {
    pub week_starts_monday: bool,
    pub day_start_hour: u8,
    pub day_end_hour: u8,
    /// Default reminder lead time for new events, in minutes.
    pub default_reminder_min: u32,
    pub snooze_min: u32,
    pub alarm_sound: bool,
    pub show_week_numbers: bool,
    pub agenda_days: u8,
    /// Where events are stored; empty means the standard state directory.
    pub storage_path: String,
    pub timezone: String,
}

impl Default for CalendarSettings {
    fn default() -> Self {
        Self {
            week_starts_monday: true,
            day_start_hour: 7,
            day_end_hour: 23,
            default_reminder_min: 10,
            snooze_min: 5,
            alarm_sound: true,
            show_week_numbers: true,
            agenda_days: 14,
            storage_path: String::new(),
            timezone: String::new(),
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        crate::config_dir().join("config.toml")
    }

    /// Load the config, repairing it in place when it is missing or broken.
    /// Returns every problem that was fixed so the caller can log it.
    pub fn load() -> (Config, Vec<String>) {
        let path = Self::path();
        let mut warnings = Vec::new();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                let cfg = Config::default();
                if err.kind() != std::io::ErrorKind::NotFound {
                    warnings.push(format!("{}: {err}", path.display()));
                }
                if let Err(err) = cfg.save() {
                    warnings.push(format!("cannot write {}: {err}", path.display()));
                }
                return (cfg, warnings);
            }
        };
        match toml::from_str::<Config>(&text) {
            Ok(cfg) => (cfg, warnings),
            Err(err) => {
                warnings.push(format!("{} is invalid ({err}); using defaults", path.display()));
                let cfg = Config::default();
                let _ = cfg.save();
                (cfg, warnings)
            }
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).unwrap_or_default();
        crate::write_atomic(&Self::path(), text.as_bytes())
    }

    /// The interface language, honouring the explicit setting then `$LANG`.
    pub fn lang(&self) -> crate::i18n::Lang {
        crate::i18n::Lang::resolve(&self.language)
    }

    /// Merge values coming from the settings window.
    pub fn apply(&mut self, change: &crate::ipc::SettingChange) {
        use crate::ipc::SettingChange as S;
        match change {
            S::Language(code) => self.language = code.clone(),
            S::ThemeMode(mode) => self.theme.mode = *mode,
            S::ThemeStyle(style) => self.theme.style = *style,
            S::Accent(hex) => self.theme.accent = hex.clone(),
            S::Transparency(v) => self.theme.transparency = v.clamp(0.0, 0.9),
            S::CornerRadius(v) => self.theme.corner_radius = v.clamp(0.0, 24.0),
            S::Animations(on) => self.theme.animations = *on,
            S::AnimationSpeed(v) => self.theme.animation_speed = v.clamp(0.25, 3.0),
            S::PanelPosition(p) => self.panel.position = *p,
            S::StartMenuStyle(style) => self.panel.start_menu = *style,
            S::HotCorners(on) => self.panel.hot_corners = *on,
            S::CornerAction { corner, action } => match corner.as_str() {
                "top-left" => self.panel.corner_top_left = action.clone(),
                "top-right" => self.panel.corner_top_right = action.clone(),
                "bottom-left" => self.panel.corner_bottom_left = action.clone(),
                _ => self.panel.corner_bottom_right = action.clone(),
            },
            S::Workspaces(count) => self.panel.workspaces = (*count).clamp(1, 16),
            S::ShowWorkspaces(on) => self.panel.show_workspaces = *on,
            S::IconStyle(style) => self.theme.icons = *style,
            S::Volume(value) => self.sound.volume = value.clamp(0.0, 1.0),
            S::Muted(on) => self.sound.muted = *on,
            S::SystemSounds(on) => self.sound.system_sounds = *on,
            S::Mixer(name) => self.sound.mixer = name.clone(),
            S::DisplayScale(value) => self.display.scale = value.clamp(0.0, 4.0),
            S::DisplayMode(mode) => self.display.mode = mode.clone(),
            S::AssistantEnabled(on) => self.assistant.enabled = *on,
            S::AssistantProvider(provider) => self.assistant.provider = provider.clone(),
            S::AssistantKey(key) => self.assistant.api_key = key.clone(),
            S::AssistantModel(model) => self.assistant.model = model.clone(),
            S::AssistantMaxLines(lines) => self.assistant.max_lines = (*lines).clamp(1, 12),
            S::AssistantSpeak(on) => self.assistant.speak = *on,
            S::StorePreferred(format) => self.store.preferred = format.clone(),
            S::StoreFormat { format, on } => match format.as_str() {
                "flatpak" => self.store.show_flatpak = *on,
                "snap" => self.store.show_snap = *on,
                "native" => self.store.show_native = *on,
                _ => self.store.show_appimage = *on,
            },
            S::StoreOnlyInstalled(on) => self.store.only_installed = *on,
            S::WallpaperEnabled(on) => self.wallpaper.enabled = *on,
            S::WallpaperDirectory(dir) => self.wallpaper.directory = dir.clone(),
            S::WallpaperEvery(minutes) => self.wallpaper.every_min = *minutes,
            S::WallpaperMode(mode) => self.wallpaper.mode = mode.clone(),
            S::WallpaperShuffle(on) => self.wallpaper.shuffle = *on,
            S::PanelHeight(v) => self.panel.height = v.clamp(36.0, 96.0),
            S::PanelLabels(on) => self.panel.show_labels = *on,
            S::Clock24h(on) => self.panel.clock_24h = *on,
            S::ClockSeconds(on) => self.panel.show_seconds = *on,
            S::Thumbnails(on) => self.panel.thumbnails = *on,
            S::ThumbnailDelay(v) => self.panel.thumbnail_delay_ms = *v,
            S::Gestures(on) => self.gestures.enabled = *on,
            S::GestureFingers(n) => self.gestures.fingers = (*n).clamp(2, 5),
            S::GestureThreshold(v) => self.gestures.threshold_px = v.clamp(16.0, 400.0),
            S::GestureBinding { slot, action } => self.gestures.set_binding(slot, action),
            S::PowerEnabled(on) => self.power.enabled = *on,
            S::DimAfter(secs) => self.power.dim_after_secs = *secs,
            S::ScreenOffAfter(secs) => self.power.screen_off_after_secs = *secs,
            S::LockAfter(secs) => self.power.lock_after_secs = *secs,
            S::SuspendAfter(secs) => self.power.suspend_after_secs = *secs,
            S::ScreensaverEnabled(on) => self.screensaver.enabled = *on,
            S::ScreensaverIdle(secs) => self.screensaver.idle_secs = *secs,
            S::ScreensaverStyle(style) => self.screensaver.style = *style,
            S::ScreensaverLock(on) => self.screensaver.lock = *on,
            S::CalendarWeekMonday(on) => self.calendar.week_starts_monday = *on,
            S::CalendarReminder(min) => self.calendar.default_reminder_min = *min,
            S::CalendarSnooze(min) => self.calendar.snooze_min = (*min).clamp(1, 60),
            S::CalendarSound(on) => self.calendar.alarm_sound = *on,
        }
    }
}

impl GestureSettings {
    /// Named gesture slots, used by the settings window and the gesture engine.
    pub const SLOTS: [&'static str; 9] = [
        "swipe-up",
        "swipe-down",
        "swipe-left",
        "swipe-right",
        "four-finger-left",
        "four-finger-right",
        "pinch-in",
        "pinch-out",
        "tap-three",
    ];

    pub fn binding(&self, slot: &str) -> &str {
        match slot {
            "swipe-up" => &self.swipe_up,
            "swipe-down" => &self.swipe_down,
            "swipe-left" => &self.swipe_left,
            "swipe-right" => &self.swipe_right,
            "four-finger-left" => &self.four_finger_left,
            "four-finger-right" => &self.four_finger_right,
            "pinch-in" => &self.pinch_in,
            "pinch-out" => &self.pinch_out,
            "tap-three" => &self.tap_three,
            _ => "nothing",
        }
    }

    pub fn set_binding(&mut self, slot: &str, action: &str) {
        let action = action.to_string();
        match slot {
            "swipe-up" => self.swipe_up = action,
            "swipe-down" => self.swipe_down = action,
            "swipe-left" => self.swipe_left = action,
            "swipe-right" => self.swipe_right = action,
            "four-finger-left" => self.four_finger_left = action,
            "four-finger-right" => self.four_finger_right = action,
            "pinch-in" => self.pinch_in = action,
            "pinch-out" => self.pinch_out = action,
            "tap-three" => self.tap_three = action,
            _ => {}
        }
    }
}
