//! The settings panel: minimal and functional.
//!
//! Layout rules that keep it cheap to draw and quick to use:
//! * a 176 px nav rail, a flat content area, thin separators instead of cards;
//! * 42 px rows, so a page fits without scrolling on most screens;
//! * no shadows, no gradients, no blur — a settings window should not cost a
//!   compositor frame;
//! * everything is localized (English and Italian) through `vetro_core::i18n`.

use crate::canvas::Rect;
use crate::icons::{self, Icon};
use crate::widgets::{self, Cursor, Ui};
use vetro_core::config::{
    Config, IconStyle, PanelPosition, ScreensaverStyle, StartMenuStyle, ThemeMode, ThemeStyle,
};
use vetro_core::i18n::{tr, Lang};
use vetro_core::ipc::SettingChange;
use vetro_core::store_catalog::Format;
use vetro_core::theme::Rgba;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    System,
    Apps,
    Personalization,
    Gestures,
    Devices,
    Sound,
    Display,
    Assistant,
    Wallpaper,
    Power,
    Screensaver,
    Calendar,
    About,
}

impl SettingsPage {
    pub const ALL: [SettingsPage; 13] = [
        SettingsPage::System,
        SettingsPage::Apps,
        SettingsPage::Personalization,
        SettingsPage::Gestures,
        SettingsPage::Devices,
        SettingsPage::Sound,
        SettingsPage::Display,
        SettingsPage::Assistant,
        SettingsPage::Wallpaper,
        SettingsPage::Power,
        SettingsPage::Screensaver,
        SettingsPage::Calendar,
        SettingsPage::About,
    ];

    pub fn title_key(self) -> &'static str {
        match self {
            SettingsPage::System => "nav.system",
            SettingsPage::Apps => "nav.apps",
            SettingsPage::Personalization => "nav.personalization",
            SettingsPage::Gestures => "nav.gestures",
            SettingsPage::Devices => "nav.devices",
            SettingsPage::Sound => "nav.sound",
            SettingsPage::Display => "nav.display",
            SettingsPage::Assistant => "nav.assistant",
            SettingsPage::Wallpaper => "nav.wallpaper",
            SettingsPage::Power => "nav.power",
            SettingsPage::Screensaver => "nav.screensaver",
            SettingsPage::Calendar => "nav.calendar",
            SettingsPage::About => "nav.about",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            SettingsPage::System => Icon::Monitor,
            SettingsPage::Apps => Icon::Grid,
            SettingsPage::Personalization => Icon::Sun,
            SettingsPage::Gestures => Icon::Grid,
            SettingsPage::Devices => Icon::Bluetooth,
            SettingsPage::Sound => Icon::Volume,
            SettingsPage::Display => Icon::Monitor,
            SettingsPage::Assistant => Icon::Assistant,
            SettingsPage::Wallpaper => Icon::Monitor,
            SettingsPage::Power => Icon::Battery(0.8),
            SettingsPage::Screensaver => Icon::Clock,
            SettingsPage::Calendar => Icon::Calendar,
            SettingsPage::About => Icon::Settings,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            SettingsPage::System => "system",
            SettingsPage::Apps => "apps",
            SettingsPage::Personalization => "personalization",
            SettingsPage::Gestures => "gestures",
            SettingsPage::Devices => "devices",
            SettingsPage::Sound => "sound",
            SettingsPage::Display => "display",
            SettingsPage::Assistant => "assistant",
            SettingsPage::Wallpaper => "wallpaper",
            SettingsPage::Power => "power",
            SettingsPage::Screensaver => "screensaver",
            SettingsPage::Calendar => "calendar",
            SettingsPage::About => "about",
        }
    }

    pub fn from_id(id: &str) -> SettingsPage {
        SettingsPage::ALL
            .iter()
            .copied()
            .find(|page| page.id() == id)
            .unwrap_or(SettingsPage::System)
    }
}

/// One printer as CUPS reports it.
pub struct PrinterInfo {
    pub name: String,
    /// Idle, processing, disabled — the short CUPS state.
    pub state: String,
    pub default: bool,
}

/// Which text field is being edited, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditField {
    AssistantKey,
    WallpaperDirectory,
}

impl EditField {
    fn cap(self) -> usize {
        match self {
            EditField::AssistantKey => 512,
            EditField::WallpaperDirectory => 1024,
        }
    }
}

pub struct SettingsState {
    pub page: SettingsPage,
    pub scroll: u32,
    pub lang: Lang,
    /// Text field currently being edited (seeded from the config on click).
    editing: Option<EditField>,
    edit_text: String,
    /// Last slider value actually emitted, so a drag does not send a change
    /// (and a config save) on every frame.
    slider_emitted: Option<(SettingsPage, u64, f32)>,
    /// Slider value waiting for the drag to end before it is emitted.
    slider_pending: Option<(SettingsPage, u64, f32)>,
    /// Devices page: printers and Bluetooth devices, refreshed on demand.
    pub printers: Vec<PrinterInfo>,
    pub bluetooth_devices: Vec<String>,
    pub devices_loaded: bool,
    /// Applications page: the menu catalog, reloaded when it changes.
    pub apps: Vec<vetro_core::apps::AppEntry>,
    pub apps_loaded: bool,
    /// Result of the last uninstall, shown at the top of the page.
    pub status: String,
    /// Display page: the mode the session reports.
    pub current_mode: String,
}

impl SettingsState {
    pub fn new(page: SettingsPage, lang: Lang) -> SettingsState {
        SettingsState {
            page,
            scroll: 0,
            lang,
            editing: None,
            edit_text: String::new(),
            slider_emitted: None,
            slider_pending: None,
            printers: Vec::new(),
            bluetooth_devices: Vec::new(),
            devices_loaded: false,
            apps: Vec::new(),
            apps_loaded: false,
            status: String::new(),
            current_mode: String::new(),
        }
    }

    /// Read the application catalog the start menu also uses.
    pub fn refresh_apps(&mut self) {
        self.apps = vetro_core::apps::load_all();
        self.apps_loaded = true;
    }

    /// Ask CUPS, BlueZ and the session about the current hardware. Each lookup
    /// is a short command, run only when the page is opened or refreshed.
    pub fn refresh_devices(&mut self) {
        self.printers = list_printers();
        self.bluetooth_devices = list_bluetooth();
        self.current_mode = current_mode();
        self.devices_loaded = true;
    }

    /// True while a text field (API key, wallpaper folder) is being edited.
    /// The shell needs this to tell "Escape cancels the edit" apart from
    /// "Escape closes the window".
    pub fn is_editing(&self) -> bool {
        self.editing.is_some()
    }
}

/// Keyboard for the editable text fields. There was no key routing to the
/// settings window before: the shell must call this on every key press and
/// apply a returned event like one from [`draw`]. Escape cancels the edit
/// (returns `None`, so check [`SettingsState::is_editing`] before the call
/// if Escape would otherwise close the window); Enter commits.
pub fn handle_key(state: &mut SettingsState, key: vetro_core::KeyPress) -> Option<SettingsEvent> {
    use vetro_core::keys::sym;
    let field = state.editing?;
    if !key.pressed {
        return None;
    }
    match key.keysym {
        sym::ESCAPE => {
            state.editing = None;
            state.edit_text.clear();
            None
        }
        sym::RETURN | sym::KP_ENTER => {
            let value = state.edit_text.trim().to_string();
            state.editing = None;
            state.edit_text.clear();
            Some(SettingsEvent::Change(match field {
                EditField::AssistantKey => SettingChange::AssistantKey(value),
                EditField::WallpaperDirectory => SettingChange::WallpaperDirectory(value),
            }))
        }
        sym::BACKSPACE => {
            state.edit_text.pop();
            None
        }
        _ => {
            if key.ctrl && key.text == Some('u') {
                state.edit_text.clear();
            } else if let Some(c) = key.text {
                if !key.ctrl && !key.alt && !c.is_control() {
                    if state.edit_text.chars().count() < field.cap() {
                        state.edit_text.push(c);
                    }
                }
            }
            None
        }
    }
}

pub enum SettingsEvent {
    Change(SettingChange),
    Close,
    /// Devices page asked for a refresh; the window calls `refresh_devices`.
    RefreshDevices,
    /// Open an address in the browser (the wallpaper gallery, CUPS).
    OpenUrl(String),
    /// Applications page: uninstall the app with this desktop id.
    Uninstall(String),
}

const ACCENTS: [&str; 6] = ["#4cc2ff", "#8b5cf6", "#10b981", "#f59e0b", "#ef4444", "#ec4899"];
const ROW: f32 = 42.0;

enum RowKind {
    Section(&'static str),
    Toggle {
        label: &'static str,
        hint: &'static str,
        value: bool,
        change: SettingChange,
    },
    Slider {
        label: &'static str,
        value: f32,
        readout: String,
        change: Box<dyn Fn(f32) -> SettingChange>,
    },
    Choice {
        label: &'static str,
        hint: &'static str,
        value: String,
        change: SettingChange,
    },
    Accents(String),
    Language,
    /// An editable text field; `value` is the current config value and
    /// `placeholder` is shown when it is empty.
    Text {
        label: String,
        field: EditField,
        value: String,
        placeholder: &'static str,
        secret: bool,
    },
    /// A read-only line with a button on the right.
    Info {
        label: String,
        value: String,
        action: Option<(&'static str, u64)>,
    },
    /// A line with a button that does something in the window.
    Action {
        label: String,
        value: String,
        button: String,
        danger: bool,
        action: RowAction,
    },
    Note(String),
}

/// What an [`RowKind::Action`] button runs.
enum RowAction {
    OpenUrl(String),
    Uninstall(String),
    RefreshDevices,
}

struct RowDef {
    kind: RowKind,
}

fn toggle(
    label: &'static str,
    hint: &'static str,
    value: bool,
    change: SettingChange,
) -> RowDef {
    RowDef {
        kind: RowKind::Toggle {
            label,
            hint,
            value,
            change,
        },
    }
}

fn slider(
    label: &'static str,
    value: f32,
    readout: String,
    change: impl Fn(f32) -> SettingChange + 'static,
) -> RowDef {
    RowDef {
        kind: RowKind::Slider {
            label,
            value,
            readout,
            change: Box::new(change),
        },
    }
}

fn choice(
    label: &'static str,
    hint: &'static str,
    value: String,
    change: SettingChange,
) -> RowDef {
    RowDef {
        kind: RowKind::Choice {
            label,
            hint,
            value,
            change,
        },
    }
}

fn section(label: &'static str) -> RowDef {
    RowDef {
        kind: RowKind::Section(label),
    }
}

fn note(text: String) -> RowDef {
    RowDef {
        kind: RowKind::Note(text),
    }
}

fn info(label: String, value: String) -> RowDef {
    RowDef {
        kind: RowKind::Info {
            label,
            value,
            action: None,
        },
    }
}

/// Printers known to CUPS, with the state and the default one flagged.
fn list_printers() -> Vec<PrinterInfo> {
    let mut out: Vec<PrinterInfo> = Vec::new();
    if let Ok(output) = std::process::Command::new("lpstat").arg("-p").output() {
        if output.status.success() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                // "printer HP is idle. enabled since ..."
                let Some(rest) = line.strip_prefix("printer ") else {
                    continue;
                };
                let mut parts = rest.splitn(2, ' ');
                let name = parts.next().unwrap_or("").trim().to_string();
                if name.is_empty() {
                    continue;
                }
                let tail = parts.next().unwrap_or("").trim();
                let state = tail
                    .split_once(" is ")
                    .map(|(_, state)| state)
                    .unwrap_or(tail)
                    .split('.')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                out.push(PrinterInfo {
                    name,
                    state,
                    default: false,
                });
            }
        }
    }
    if out.is_empty() {
        // Older CUPS builds answer `-a` more reliably than `-p`.
        if let Ok(output) = std::process::Command::new("lpstat").arg("-a").output() {
            if output.status.success() {
                for line in String::from_utf8_lossy(&output.stdout).lines() {
                    let Some(name) = line.split_whitespace().next() else {
                        continue;
                    };
                    out.push(PrinterInfo {
                        name: name.to_string(),
                        state: String::new(),
                        default: false,
                    });
                }
            }
        }
    }
    if let Ok(output) = std::process::Command::new("lpstat").arg("-d").output() {
        if output.status.success() {
            // "system default destination: HP"
            let text = String::from_utf8_lossy(&output.stdout).to_string();
            if let Some((_, name)) = text.split_once(':') {
                let name = name.trim();
                for printer in &mut out {
                    printer.default = printer.name == name;
                }
            }
        }
    }
    out
}

/// Paired Bluetooth devices, with the adapter state.
fn list_bluetooth() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(output) = std::process::Command::new("bluetoothctl").arg("show").output() {
        if output.status.success() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                let line = line.trim();
                if let Some(powered) = line.strip_prefix("Powered:") {
                    out.push(format!("adapter:{}", powered.trim()));
                }
            }
        }
    }
    if let Ok(output) = std::process::Command::new("bluetoothctl")
        .args(["devices", "Paired"])
        .output()
    {
        if output.status.success() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                // "Device AA:BB:CC:DD:EE:FF Name"
                let mut parts = line.splitn(3, ' ');
                let _ = parts.next();
                let _ = parts.next();
                if let Some(name) = parts.next() {
                    out.push(name.trim().to_string());
                }
            }
        }
    }
    out
}

/// The mode the session is running at, from xrandr or wlr-randr.
fn current_mode() -> String {
    if let Ok(output) = std::process::Command::new("xrandr").arg("--current").output() {
        if output.status.success() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                if let Some((_, rest)) = line.split_once(' ') {
                    if rest.contains('*') {
                        if let Some(mode) = rest.split_whitespace().next() {
                            return mode.to_string();
                        }
                    }
                }
            }
        }
    }
    if let Ok(output) = std::process::Command::new("wlr-randr").output() {
        if output.status.success() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                let line = line.trim();
                if line.contains("current") {
                    if let Some(mode) = line.split_whitespace().next() {
                        return mode.to_string();
                    }
                }
            }
        }
    }
    String::new()
}

fn duration(lang: Lang, seconds: u64) -> String {
    if seconds == 0 {
        return tr(lang, "power.never").to_string();
    }
    if seconds < 60 {
        format!("{seconds} {}", tr(lang, "power.seconds"))
    } else if seconds < 3600 {
        format!("{} {}", seconds / 60, tr(lang, "power.minutes"))
    } else {
        format!(
            "{} {} {} {}",
            seconds / 3600,
            tr(lang, "power.hours"),
            (seconds % 3600) / 60,
            tr(lang, "power.minutes")
        )
    }
}

fn start_style_label(lang: Lang, style: StartMenuStyle) -> String {
    match style {
        StartMenuStyle::Windows => tr(lang, "menu.windows").to_string(),
        StartMenuStyle::Whisker => tr(lang, "menu.whisker").to_string(),
        StartMenuStyle::Launchpad => tr(lang, "menu.launchpad").to_string(),
    }
}

fn start_style_hint(style: StartMenuStyle) -> &'static str {
    match style {
        StartMenuStyle::Windows => "menu.windows.hint",
        StartMenuStyle::Whisker => "menu.whisker.hint",
        StartMenuStyle::Launchpad => "menu.launchpad.hint",
    }
}

/// The next format in the store preference cycle.
fn next_format(current: &str) -> Format {
    match Format::from_id(current) {
        Format::Flatpak => Format::Snap,
        Format::Snap => Format::Native,
        Format::Native => Format::AppImage,
        Format::AppImage => Format::Flatpak,
    }
}

/// The last `count` characters of a secret, for the "…abcd" hint.
fn tail(secret: &str, count: usize) -> String {
    let chars: Vec<char> = secret.chars().collect();
    let start = chars.len().saturating_sub(count);
    chars[start..].iter().collect()
}

/// The tail of `text` that fits `max_width`, prefixed with "…" when cut.
fn tail_fit(ui: &mut Ui, text: &str, px: f32, max_width: f32) -> String {
    if ui.canvas.text_width(text, px) <= max_width {
        return text.to_string();
    }
    let mut start = text.len();
    for (index, _) in text.char_indices().rev() {
        let candidate = format!("…{}", &text[index..]);
        if ui.canvas.text_width(&candidate, px) > max_width {
            break;
        }
        start = index;
    }
    format!("…{}", &text[start..])
}

/// The i18n key for a gesture action, so corners and gestures read the same.
fn action_key(action: vetro_core::GestureAction) -> &'static str {
    match action.id() {
        "task-view" => "action.task-view",
        "show-desktop" => "action.show-desktop",
        "switch-app-next" => "action.switch-app-next",
        "switch-app-prev" => "action.switch-app-prev",
        "switch-desktop-next" => "action.switch-desktop-next",
        "switch-desktop-prev" => "action.switch-desktop-prev",
        "start-menu" => "action.start-menu",
        "search" => "action.search",
        "widgets" => "action.widgets",
        "calendar" => "action.calendar",
        "settings" => "action.settings",
        "lock" => "action.lock",
        "screensaver" => "action.screensaver",
        _ => "action.nothing",
    }
}

/// Rows for a page: rebuilt every frame from the live config.
fn rows_for(
    page: SettingsPage,
    cfg: &Config,
    lang: Lang,
    state: &SettingsState,
) -> Vec<RowDef> {
    let printers = &state.printers;
    let bluetooth_devices = &state.bluetooth_devices;
    let current_mode = &state.current_mode;
    let mut rows = Vec::new();
    match page {
        SettingsPage::System => {
            rows.push(section("sys.taskbar"));
            rows.push(choice(
                "sys.position",
                "sys.position.hint",
                match cfg.panel.position {
                    PanelPosition::Bottom => tr(lang, "sys.bottom").to_string(),
                    PanelPosition::Top => tr(lang, "sys.top").to_string(),
                },
                SettingChange::PanelPosition(match cfg.panel.position {
                    PanelPosition::Bottom => PanelPosition::Top,
                    PanelPosition::Top => PanelPosition::Bottom,
                }),
            ));
            rows.push(slider(
                "sys.height",
                (cfg.panel.height - 36.0) / 60.0,
                format!("{:.0} px", cfg.panel.height),
                |v| SettingChange::PanelHeight(36.0 + v * 60.0),
            ));
            rows.push(toggle(
                "sys.labels",
                "sys.labels.hint",
                cfg.panel.show_labels,
                SettingChange::PanelLabels(!cfg.panel.show_labels),
            ));
            rows.push(toggle(
                "sys.clock24",
                "sys.clock24.hint",
                cfg.panel.clock_24h,
                SettingChange::Clock24h(!cfg.panel.clock_24h),
            ));
            rows.push(toggle(
                "sys.seconds",
                "sys.seconds.hint",
                cfg.panel.show_seconds,
                SettingChange::ClockSeconds(!cfg.panel.show_seconds),
            ));
            rows.push(section("sys.previews"));
            rows.push(toggle(
                "sys.thumbnails",
                "sys.thumbnails.hint",
                cfg.panel.thumbnails,
                SettingChange::Thumbnails(!cfg.panel.thumbnails),
            ));
            rows.push(slider(
                "sys.delay",
                cfg.panel.thumbnail_delay_ms as f32 / 1000.0,
                format!("{} ms", cfg.panel.thumbnail_delay_ms),
                |v| SettingChange::ThumbnailDelay((v * 1000.0).round() as u64),
            ));
            rows.push(toggle(
                "sys.reserve",
                "sys.reserve.hint",
                cfg.panel.reserve_space,
                SettingChange::PanelReserveSpace(!cfg.panel.reserve_space),
            ));
            rows.push(section("sys.startmenu"));
            rows.push(choice(
                "sys.startmenu",
                "sys.startmenu.hint",
                start_style_label(lang, cfg.panel.start_menu),
                SettingChange::StartMenuStyle(cfg.panel.start_menu.next()),
            ));
            rows.push(note(tr(lang, start_style_hint(cfg.panel.start_menu)).to_string()));
            rows.push(section("nav.store"));
            rows.push(choice(
                "store.preferred",
                "store.preferred.hint",
                Format::from_id(&cfg.store.preferred).label().to_string(),
                SettingChange::StorePreferred(next_format(&cfg.store.preferred).id().to_string()),
            ));
            for (format, enabled) in [
                ("flatpak", cfg.store.show_flatpak),
                ("snap", cfg.store.show_snap),
                ("native", cfg.store.show_native),
                ("appimage", cfg.store.show_appimage),
            ] {
                let label = match format {
                    "flatpak" => "Flatpak",
                    "snap" => "Snap",
                    "native" => "Native",
                    _ => "AppImage",
                };
                rows.push(RowDef {
                    kind: RowKind::Info {
                        label: label.to_string(),
                        value: if enabled { "on".into() } else { "off".into() },
                        action: None,
                    },
                });
            }
            rows.push(section("appearance.language"));
            rows.push(RowDef {
                kind: RowKind::Language,
            });
        }
        SettingsPage::Apps => {
            rows.push(section("nav.apps"));
            if !state.status.is_empty() {
                rows.push(note(state.status.clone()));
            }
            rows.push(note(tr(lang, "apps.hint").to_string()));
            if state.apps.is_empty() {
                rows.push(note(tr(lang, "apps.empty").to_string()));
            } else {
                for app in &state.apps {
                    rows.push(RowDef {
                        kind: RowKind::Action {
                            label: app.name.clone(),
                            value: app
                                .generic_name
                                .clone()
                                .unwrap_or_else(|| app.section().label().to_string()),
                            button: tr(lang, "apps.uninstall").to_string(),
                            danger: true,
                            action: RowAction::Uninstall(app.id.clone()),
                        },
                    });
                }
            }
        }
        SettingsPage::Personalization => {
            rows.push(choice(
                "appearance.style",
                "appearance.style.hint",
                match cfg.theme.style {
                    ThemeStyle::Windows11 => tr(lang, "style.windows").to_string(),
                    ThemeStyle::MacOs => tr(lang, "style.macos").to_string(),
                },
                SettingChange::ThemeStyle(match cfg.theme.style {
                    ThemeStyle::Windows11 => ThemeStyle::MacOs,
                    ThemeStyle::MacOs => ThemeStyle::Windows11,
                }),
            ));
            rows.push(section("appearance.theme"));
            rows.push(choice(
                "appearance.theme",
                "appearance.theme.hint",
                match cfg.theme.mode {
                    ThemeMode::Dark => tr(lang, "appearance.dark").to_string(),
                    ThemeMode::Light => tr(lang, "appearance.light").to_string(),
                    ThemeMode::Auto => tr(lang, "appearance.auto").to_string(),
                },
                SettingChange::ThemeMode(match cfg.theme.mode {
                    ThemeMode::Dark => ThemeMode::Light,
                    ThemeMode::Light => ThemeMode::Auto,
                    ThemeMode::Auto => ThemeMode::Dark,
                }),
            ));
            rows.push(RowDef {
                kind: RowKind::Accents(if cfg.theme.accent.is_empty() {
                    "#4cc2ff".into()
                } else {
                    cfg.theme.accent.clone()
                }),
            });
            rows.push(choice(
                "appearance.icons",
                "appearance.icons.hint",
                tr(
                    lang,
                    match cfg.theme.icons {
                        IconStyle::Fluent => "icons.fluent",
                        IconStyle::Outline => "icons.outline",
                        IconStyle::Filled => "icons.filled",
                    },
                )
                .to_string(),
                SettingChange::IconStyle(match cfg.theme.icons {
                    IconStyle::Fluent => IconStyle::Outline,
                    IconStyle::Outline => IconStyle::Filled,
                    IconStyle::Filled => IconStyle::Fluent,
                }),
            ));
            rows.push(slider(
                "appearance.transparency",
                cfg.theme.transparency / 0.9,
                format!("{:.0}%", cfg.theme.transparency * 100.0),
                |v| SettingChange::Transparency(v * 0.9),
            ));
            rows.push(slider(
                "appearance.corners",
                (cfg.theme.corner_radius - 2.0) / 18.0,
                format!("{:.0} px", cfg.theme.corner_radius),
                |v| SettingChange::CornerRadius(2.0 + v * 18.0),
            ));
            rows.push(section("appearance.animations"));
            rows.push(toggle(
                "appearance.animations",
                "appearance.animations.hint",
                cfg.theme.animations,
                SettingChange::Animations(!cfg.theme.animations),
            ));
            rows.push(slider(
                "appearance.speed",
                (cfg.theme.animation_speed - 0.25) / 2.75,
                format!("{:.2}×", cfg.theme.animation_speed),
                |v| SettingChange::AnimationSpeed(0.25 + v * 2.75),
            ));
        }
        SettingsPage::Gestures => {
            rows.push(section("nav.gestures"));            rows.push(toggle(
                "gestures.enabled",
                "gestures.enabled.hint",
                cfg.gestures.enabled,
                SettingChange::Gestures(!cfg.gestures.enabled),
            ));
            rows.push(slider(
                "gestures.fingers",
                cfg.gestures.fingers.saturating_sub(2) as f32 / 3.0,
                format!("{}", cfg.gestures.fingers),
                |v| SettingChange::GestureFingers((2.0 + v * 3.0).round() as u8),
            ));
            rows.push(slider(
                "gestures.distance",
                (cfg.gestures.threshold_px - 16.0) / 384.0,
                format!("{:.0} px", cfg.gestures.threshold_px),
                |v| SettingChange::GestureThreshold(16.0 + v * 384.0),
            ));
            rows.push(section("gestures.bindings"));
            for slot in vetro_core::config::GestureSettings::SLOTS {
                let action = vetro_core::GestureAction::from_id(cfg.gestures.binding(slot));
                let next = next_action(action);
                let label = match slot {
                    "swipe-up" => "gesture.swipe-up",
                    "swipe-down" => "gesture.swipe-down",
                    "swipe-left" => "gesture.swipe-left",
                    "swipe-right" => "gesture.swipe-right",
                    "four-finger-left" => "gesture.four-finger-left",
                    "four-finger-right" => "gesture.four-finger-right",
                    "pinch-in" => "gesture.pinch-in",
                    "pinch-out" => "gesture.pinch-out",
                    _ => "gesture.tap-three",
                };
                rows.push(choice(
                    label,
                    "gestures.bindings.hint",
                    tr(lang, match action.id() {
                        "task-view" => "action.task-view",
                        "show-desktop" => "action.show-desktop",
                        "switch-app-next" => "action.switch-app-next",
                        "switch-app-prev" => "action.switch-app-prev",
                        "switch-desktop-next" => "action.switch-desktop-next",
                        "switch-desktop-prev" => "action.switch-desktop-prev",
                        "start-menu" => "action.start-menu",
                        "search" => "action.search",
                        "widgets" => "action.widgets",
                        "calendar" => "action.calendar",
                        "settings" => "action.settings",
                        "lock" => "action.lock",
                        "screensaver" => "action.screensaver",
                        _ => "action.nothing",
                    })
                    .to_string(),
                    SettingChange::GestureBinding {
                        slot: slot.to_string(),
                        action: next.id().to_string(),
                    },
                ));
            }
            rows.push(note(tr(lang, "gestures.limits").to_string()));
            rows.push(section("corner.enabled"));
            rows.push(toggle(
                "corner.enabled",
                "corner.enabled.hint",
                cfg.panel.hot_corners,
                SettingChange::HotCorners(!cfg.panel.hot_corners),
            ));
            for (corner, label, current) in [
                ("top-left", "corner.top-left", &cfg.panel.corner_top_left),
                ("top-right", "corner.top-right", &cfg.panel.corner_top_right),
                (
                    "bottom-left",
                    "corner.bottom-left",
                    &cfg.panel.corner_bottom_left,
                ),
                (
                    "bottom-right",
                    "corner.bottom-right",
                    &cfg.panel.corner_bottom_right,
                ),
            ] {
                let action = vetro_core::GestureAction::from_id(current);
                rows.push(choice(
                    label,
                    "corner.enabled.hint",
                    tr(lang, action_key(action)).to_string(),
                    SettingChange::CornerAction {
                        corner: corner.to_string(),
                        action: next_action(action).id().to_string(),
                    },
                ));
            }
            rows.push(section("corner.workspaces"));
            rows.push(slider(
                "corner.workspaces",
                (cfg.panel.workspaces.saturating_sub(1)) as f32 / 15.0,
                format!("{}", cfg.panel.workspaces),
                |v| SettingChange::Workspaces((1.0 + v * 15.0).round() as u8),
            ));
            rows.push(toggle(
                "corner.show-workspaces",
                "corner.workspaces.hint",
                cfg.panel.show_workspaces,
                SettingChange::ShowWorkspaces(!cfg.panel.show_workspaces),
            ));
        }
        SettingsPage::Devices => {
            rows.push(section("dev.printers"));
            // CUPS answers the page; adding a printer is its own web page.
            rows.push(RowDef {
                kind: RowKind::Action {
                    label: tr(lang, "dev.add-printer").to_string(),
                    value: "localhost:631".to_string(),
                    button: tr(lang, "dev.open-tool").to_string(),
                    danger: false,
                    action: RowAction::OpenUrl("http://localhost:631/printers".to_string()),
                },
            });
            rows.push(RowDef {
                kind: RowKind::Action {
                    label: tr(lang, "dev.printers").to_string(),
                    value: state.printers.len().to_string(),
                    button: tr(lang, "dev.refresh").to_string(),
                    danger: false,
                    action: RowAction::RefreshDevices,
                },
            });
            if printers.is_empty() {
                rows.push(note(tr(lang, "dev.no-printers").to_string()));
            } else {
                for printer in printers.iter().take(6) {
                    let mut value = printer.state.clone();
                    if printer.default {
                        value = if value.is_empty() {
                            tr(lang, "dev.default").to_string()
                        } else {
                            format!("{} · {}", tr(lang, "dev.default"), value)
                        };
                    }
                    rows.push(info(printer.name.clone(), value));
                }
            }
            rows.push(section("dev.bluetooth"));
            if bluetooth_devices.is_empty() {
                rows.push(note(tr(lang, "dev.bluetooth-off").to_string()));
            } else {
                for device in bluetooth_devices.iter().take(8) {
                    rows.push(info(device.clone(), String::new()));
                }
            }
            rows.push(note(tr(lang, "dev.printers.hint").to_string()));
        }
        SettingsPage::Sound => {
            rows.push(section("nav.sound"));
            rows.push(slider(
                "sound.volume",
                cfg.sound.volume,
                format!("{:.0}%", cfg.sound.volume * 100.0),
                |v| SettingChange::Volume(v),
            ));
            rows.push(toggle(
                "sound.muted",
                "sound.muted.hint",
                cfg.sound.muted,
                SettingChange::Muted(!cfg.sound.muted),
            ));
            rows.push(toggle(
                "sound.system",
                "sound.system.hint",
                cfg.sound.system_sounds,
                SettingChange::SystemSounds(!cfg.sound.system_sounds),
            ));
            rows.push(choice(
                "sound.mixer",
                "sound.mixer.hint",
                if cfg.sound.mixer.is_empty() {
                    tr(lang, "sound.auto").to_string()
                } else {
                    cfg.sound.mixer.clone()
                },
                SettingChange::Mixer(match cfg.sound.mixer.as_str() {
                    "" => "wpctl".into(),
                    "wpctl" => "pactl".into(),
                    _ => String::new(),
                }),
            ));
        }
        SettingsPage::Display => {
            rows.push(section("nav.display"));
            rows.push(info(
                tr(lang, "display.current").to_string(),
                if current_mode.is_empty() {
                    "—".to_string()
                } else {
                    current_mode.to_string()
                },
            ));
            rows.push(choice(
                "display.scale",
                "display.scale.hint",
                if cfg.display.scale <= 0.0 {
                    tr(lang, "sound.auto").to_string()
                } else {
                    format!("{:.2}×", cfg.display.scale)
                },
                SettingChange::DisplayScale(match cfg.display.scale {
                    s if s <= 0.0 => 1.0,
                    s if s < 1.5 => 1.5,
                    s if s < 2.0 => 2.0,
                    _ => 0.0,
                }),
            ));
            rows.push(toggle(
                "display.all",
                "display.all.hint",
                cfg.display.show_on_all_monitors,
                SettingChange::DisplayMode(if cfg.display.show_on_all_monitors {
                    "primary".into()
                } else {
                    "all".into()
                }),
            ));
            rows.push(note(format!(
                "{}: {}",
                tr(lang, "display.resolution"),
                tr(lang, "display.resolution.hint")
            )));
        }
        SettingsPage::Assistant => {
            rows.push(section("nav.assistant"));
            rows.push(toggle(
                "ai.enabled",
                "ai.enabled.hint",
                cfg.assistant.enabled,
                SettingChange::AssistantEnabled(!cfg.assistant.enabled),
            ));
            rows.push(choice(
                "ai.provider",
                "ai.provider.hint",
                if cfg.assistant.provider.is_empty() {
                    tr(lang, "ai.auto").to_string()
                } else {
                    cfg.assistant.provider.clone()
                },
                SettingChange::AssistantProvider(match cfg.assistant.provider.as_str() {
                    "" => "ollama".into(),
                    "ollama" => "openrouter".into(),
                    _ => String::new(),
                }),
            ));
            rows.push(RowDef {
                kind: RowKind::Text {
                    label: tr(lang, "ai.key").to_string(),
                    field: EditField::AssistantKey,
                    value: cfg.assistant.api_key.clone(),
                    placeholder: "sk-…",
                    secret: true,
                },
            });
            rows.push(choice(
                "ai.model",
                "ai.model.hint",
                if cfg.assistant.model.is_empty() {
                    tr(lang, "ai.auto").to_string()
                } else {
                    cfg.assistant.model.clone()
                },
                SettingChange::AssistantModel(match cfg.assistant.model.as_str() {
                    "" => "meta-llama/llama-3.1-8b-instruct:free".into(),
                    "meta-llama/llama-3.1-8b-instruct:free" => {
                        "deepseek/deepseek-r1:free".into()
                    }
                    "deepseek/deepseek-r1:free" => {
                        "qwen/qwen-2.5-coder-32b-instruct:free".into()
                    }
                    _ => String::new(),
                }),
            ));
            rows.push(slider(
                "ai.lines",
                (cfg.assistant.max_lines.saturating_sub(1)) as f32 / 7.0,
                format!("{}", cfg.assistant.max_lines),
                |v| SettingChange::AssistantMaxLines((1.0 + v * 7.0).round() as u32),
            ));
            rows.push(toggle(
                "ai.speak",
                "ai.speak.hint",
                cfg.assistant.speak,
                SettingChange::AssistantSpeak(!cfg.assistant.speak),
            ));
            rows.push(note(tr(lang, "ai.ask").to_string()));
            rows.push(note(
                "Ollama: 127.0.0.1:11434 · OpenRouter: openrouter.ai/keys (free tier)"
                    .to_string(),
            ));
        }
        SettingsPage::Wallpaper => {
            rows.push(section("nav.wallpaper"));
            rows.push(toggle(
                "wall.enabled",
                "wall.enabled.hint",
                cfg.wallpaper.enabled,
                SettingChange::WallpaperEnabled(!cfg.wallpaper.enabled),
            ));
            rows.push(RowDef {
                kind: RowKind::Text {
                    label: tr(lang, "wall.dir").to_string(),
                    field: EditField::WallpaperDirectory,
                    value: cfg.wallpaper.directory.clone(),
                    placeholder: "~/Pictures/Wallpapers",
                    secret: false,
                },
            });
            rows.push(slider(
                "wall.every",
                cfg.wallpaper.every_min.min(240) as f32 / 240.0,
                format!("{} {}", cfg.wallpaper.every_min, tr(lang, "power.minutes")),
                |v| SettingChange::WallpaperEvery((v * 240.0).round() as u64),
            ));
            rows.push(choice(
                "wall.mode",
                "wall.enabled.hint",
                cfg.wallpaper.mode.clone(),
                SettingChange::WallpaperMode(match cfg.wallpaper.mode.as_str() {
                    "fill" => "fit".into(),
                    "fit" => "stretch".into(),
                    "stretch" => "center".into(),
                    _ => "fill".into(),
                }),
            ));
            rows.push(toggle(
                "wall.shuffle",
                "wall.shuffle.hint",
                cfg.wallpaper.shuffle,
                SettingChange::WallpaperShuffle(!cfg.wallpaper.shuffle),
            ));
            rows.push(section("wall.gallery"));
            rows.push(RowDef {
                kind: RowKind::Info {
                    label: tr(lang, "wall.gallery").to_string(),
                    value: cfg.wallpaper.gallery.clone(),
                    action: Some((tr(lang, "wall.open"), 0x5345_7001)),
                },
            });
            rows.push(note(tr(lang, "wall.gallery.hint").to_string()));
        }
        SettingsPage::Power => {
            rows.push(section("nav.power"));
            rows.push(toggle(
                "power.enabled",
                "power.enabled.hint",
                cfg.power.enabled,
                SettingChange::PowerEnabled(!cfg.power.enabled),
            ));
            rows.push(slider(
                "power.dim",
                cfg.power.dim_after_secs as f32 / 1800.0,
                duration(lang, cfg.power.dim_after_secs),
                |v| SettingChange::DimAfter((v * 1800.0).round() as u64),
            ));
            rows.push(slider(
                "power.off",
                cfg.power.screen_off_after_secs as f32 / 3600.0,
                duration(lang, cfg.power.screen_off_after_secs),
                |v| SettingChange::ScreenOffAfter((v * 3600.0).round() as u64),
            ));
            rows.push(slider(
                "power.lock",
                cfg.power.lock_after_secs as f32 / 7200.0,
                duration(lang, cfg.power.lock_after_secs),
                |v| SettingChange::LockAfter((v * 7200.0).round() as u64),
            ));
            rows.push(slider(
                "power.suspend",
                cfg.power.suspend_after_secs as f32 / 10800.0,
                duration(lang, cfg.power.suspend_after_secs),
                |v| SettingChange::SuspendAfter((v * 10800.0).round() as u64),
            ));
            rows.push(note(tr(lang, "power.fullscreen").to_string()));
        }
        SettingsPage::Screensaver => {
            rows.push(section("nav.screensaver"));
            rows.push(toggle(
                "saver.enabled",
                "saver.enabled.hint",
                cfg.screensaver.enabled,
                SettingChange::ScreensaverEnabled(!cfg.screensaver.enabled),
            ));
            rows.push(slider(
                "saver.idle",
                cfg.screensaver.idle_secs as f32 / 1800.0,
                duration(lang, cfg.screensaver.idle_secs),
                |v| SettingChange::ScreensaverIdle((v * 1800.0).round() as u64),
            ));
            rows.push(choice(
                "saver.style",
                "saver.enabled.hint",
                match cfg.screensaver.style {
                    ScreensaverStyle::Clock => tr(lang, "saver.style.clock").to_string(),
                    ScreensaverStyle::Blank => tr(lang, "saver.style.blank").to_string(),
                    ScreensaverStyle::Gradient => tr(lang, "saver.style.gradient").to_string(),
                },
                SettingChange::ScreensaverStyle(match cfg.screensaver.style {
                    ScreensaverStyle::Clock => ScreensaverStyle::Gradient,
                    ScreensaverStyle::Gradient => ScreensaverStyle::Blank,
                    ScreensaverStyle::Blank => ScreensaverStyle::Clock,
                }),
            ));
            rows.push(toggle(
                "saver.lock",
                "saver.lock.hint",
                cfg.screensaver.lock,
                SettingChange::ScreensaverLock(!cfg.screensaver.lock),
            ));
            rows.push(note(tr(lang, "saver.hint").to_string()));
        }
        SettingsPage::Calendar => {
            rows.push(section("nav.calendar"));
            rows.push(toggle(
                "cal.week",
                "cal.week.hint",
                cfg.calendar.week_starts_monday,
                SettingChange::CalendarWeekMonday(!cfg.calendar.week_starts_monday),
            ));
            rows.push(slider(
                "cal.reminder",
                cfg.calendar.default_reminder_min as f32 / 60.0,
                format!("{} {}", cfg.calendar.default_reminder_min, tr(lang, "cal.before")),
                |v| SettingChange::CalendarReminder((v * 60.0).round() as u32),
            ));
            rows.push(slider(
                "cal.snooze",
                cfg.calendar.snooze_min.saturating_sub(1) as f32 / 59.0,
                format!("{} {}", cfg.calendar.snooze_min, tr(lang, "power.minutes")),
                |v| SettingChange::CalendarSnooze((1.0 + v * 59.0).round() as u32),
            ));
            rows.push(toggle(
                "cal.sound",
                "cal.sound.hint",
                cfg.calendar.alarm_sound,
                SettingChange::CalendarSound(!cfg.calendar.alarm_sound),
            ));
            rows.push(note(format!(
                "{}: {}",
                tr(lang, "cal.storage"),
                tr(lang, "cal.storage.hint")
            )));
        }
        SettingsPage::About => {
            rows.push(section("nav.about"));
            rows.push(note(tr(lang, "about.tagline").to_string()));
            rows.push(note(format!(
                "{} {}",
                tr(lang, "about.version"),
                env!("CARGO_PKG_VERSION")
            )));
            rows.push(note(format!(
                "{}: {}",
                tr(lang, "about.session"),
                std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".into())
            )));
            rows.push(note(format!(
                "{}: {}",
                tr(lang, "about.backend"),
                if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                    "wayland"
                } else {
                    "x11"
                }
            )));
            rows.push(note(tr(lang, "about.resources").to_string()));
            rows.push(note(format!(
                "{}: {}",
                tr(lang, "about.font"),
                ui_font_name()
            )));
        }
    }
    rows
}

/// The font the canvas actually loaded, for the About page.
fn ui_font_name() -> String {
    vetro_core::fonts::discover("")
        .map(|pick| pick.family)
        .unwrap_or_else(|| "DejaVu Sans".into())
}

fn next_action(current: vetro_core::GestureAction) -> vetro_core::GestureAction {
    let all = vetro_core::GestureAction::ALL;
    let index = all
        .iter()
        .position(|action| *action == current)
        .unwrap_or(0);
    all[(index + 1) % all.len()]
}

pub fn draw(ui: &mut Ui, state: &mut SettingsState, cfg: &Config) -> Option<SettingsEvent> {
    let theme = ui.theme.clone();
    let lang = state.lang;
    let bounds = ui.canvas.bounds();
    ui.canvas.clear(theme.flyout_bg());
    ui.block(bounds);
    let mut event = None;

    // Nav rail: flat, one highlight, no shadow.
    let rail_width = 176.0_f32.min(bounds.w * 0.32);
    ui.canvas
        .fill_rect(Rect::new(0.0, 0.0, rail_width, bounds.h), theme.surface.fade(0.45));
    let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
    let user_shown = ui.canvas.ellipsize(&user, 13.0, rail_width - 40.0);
    ui.canvas.text_in(
        Rect::new(16.0, 14.0, rail_width - 28.0, 24.0),
        &user_shown,
        13.0,
        theme.text,
    );

    // Compact the nav on short windows so every page stays reachable.
    let nav_top = if bounds.h < 480.0 { 40.0 } else { 48.0 };
    let nav_step = ((bounds.h - nav_top - 6.0) / SettingsPage::ALL.len() as f32).clamp(20.0, 34.0);
    let mut y = nav_top;
    for page in SettingsPage::ALL {
        let rect = Rect::new(8.0, y, rail_width - 16.0, nav_step - 2.0);
        let id = 0x5345_1000 + page as u64;
        let selected = state.page == page;
        let t = ui.t(id);
        if selected || t > 0.01 {
            ui.canvas.fill_round(
                rect,
                5.0,
                if selected {
                    theme.surface_hover
                } else {
                    theme.surface_alt.mix(theme.surface_hover, t)
                },
            );
        }
        if let Some(box_) = Rect::new(rect.x + 8.0, rect.y, 16.0, rect.h).square_centered(14.0) {
            icons::draw(
                &mut ui.canvas,
                page.icon(),
                box_,
                if selected { theme.accent } else { theme.text_secondary },
            );
        }
        ui.canvas.text_in(
            Rect::new(rect.x + 30.0, rect.y, rect.w - 34.0, rect.h),
            tr(lang, page.title_key()),
            if nav_step < 26.0 { 11.0 } else { 12.0 },
            if selected { theme.text } else { theme.text_secondary },
        );
        ui.hit(id, rect, Cursor::Pointer);
        if ui.is_clicked(id) {
            state.page = page;
            state.scroll = 0;
            state.editing = None;
            state.edit_text.clear();
            state.slider_pending = None;
        }
        y += nav_step;
    }

    // Content.
    let content_x = rail_width + 20.0;
    let content_w = bounds.w - content_x - 20.0;
    ui.canvas.text_in(
        Rect::new(content_x, 12.0, content_w - 40.0, 28.0),
        tr(lang, state.page.title_key()),
        17.0,
        theme.text,
    );
    ui.canvas.line(
        content_x,
        y.min(48.0) + 8.0,
        bounds.right() - 16.0,
        y.min(48.0) + 8.0,
        1.0,
        theme.stroke,
    );

    let close = Rect::new(bounds.right() - 36.0, 10.0, 26.0, 26.0);
    if ui.is_hovered(0x5345_0001) {
        ui.canvas.fill_round(close, 4.0, theme.danger.fade(0.85));
    }
    if let Some(box_) = close.square_centered(11.0) {
        icons::draw(&mut ui.canvas, Icon::Close, box_, theme.text);
    }
    ui.hit(0x5345_0001, close, Cursor::Pointer);
    if ui.is_clicked(0x5345_0001) {
        event = Some(SettingsEvent::Close);
    }

    let list = Rect::new(content_x, 48.0, content_w, bounds.h - 56.0);
    let rows = rows_for(state.page, cfg, lang, state);
    let visible = (list.h / ROW) as u32;
    let max_scroll = (rows.len() as u32).saturating_sub(visible);
    if state.scroll > max_scroll {
        state.scroll = max_scroll;
    }
    let offset = state.scroll as f32 * ROW;

    for (index, row) in rows.iter().enumerate() {
        let rect = Rect::new(list.x, list.y + index as f32 * ROW - offset, list.w, ROW);
        // Skip rows outside the list, and a bottom row that is less than
        // half visible; a mostly-visible partial row is drawn, but its hit
        // regions are clamped to the list below.
        let visible_h = rect.bottom().min(list.bottom()) - rect.y.max(list.y);
        if visible_h < ROW * 0.5 {
            continue;
        }
        let hits_before = ui.hits.len();
        let id = 0x5345_2000 + index as u64;
        match &row.kind {
            RowKind::Section(label) => {
                ui.canvas.text_in(
                    Rect::new(rect.x, rect.y + 10.0, rect.w, 20.0),
                    tr(lang, label),
                    11.0,
                    theme.text_secondary,
                );
            }
            RowKind::Note(text) => {
                let wrapped = ui.canvas.ellipsize(text, 11.0, rect.w);
                ui.canvas.text_in(
                    Rect::new(rect.x, rect.y + 10.0, rect.w, 20.0),
                    &wrapped,
                    11.0,
                    theme.text_disabled,
                );
            }
            RowKind::Info {
                label,
                value,
                action,
            } => {
                let label_shown = ui.canvas.ellipsize(label, 12.0, rect.w * 0.6);
                ui.canvas.text_in(
                    Rect::new(rect.x, rect.y + 3.0, rect.w * 0.62, 20.0),
                    &label_shown,
                    12.0,
                    theme.text,
                );
                if !value.is_empty() {
                    let value_shown = ui.canvas.ellipsize(value, 11.0, rect.w * 0.3);
                    ui.canvas.text_right(
                        Rect::new(rect.x, rect.y + 3.0, rect.w - 4.0, 20.0),
                        &value_shown,
                        11.0,
                        theme.text_secondary,
                    );
                }
                if let Some((label, id)) = action {
                    let button = Rect::new(rect.right() - 130.0, rect.center_y() - 12.0, 124.0, 24.0);
                    if ui.is_hovered(*id) {
                        ui.canvas.fill_round(button, 5.0, theme.surface_hover);
                    }
                    ui.canvas.stroke_round(button, 5.0, 1.0, theme.stroke_strong);
                    ui.canvas.text_centered(button, label, 11.0, theme.text);
                    ui.hit(*id, button, Cursor::Pointer);
                    if ui.is_clicked(*id) {
                        // The row's value is the address itself.
                        event = Some(SettingsEvent::OpenUrl(value.clone()));
                    }
                }
            }
            RowKind::Action {
                label,
                value,
                button,
                danger,
                action,
            } => {
                let label_shown = ui.canvas.ellipsize(label, 12.0, rect.w * 0.5);
                ui.canvas.text_in(
                    Rect::new(rect.x, rect.y + 3.0, rect.w * 0.5, 20.0),
                    &label_shown,
                    12.0,
                    theme.text,
                );
                if !value.is_empty() {
                    let value_shown = ui.canvas.ellipsize(value, 10.5, rect.w * 0.2);
                    ui.canvas.text_right(
                        Rect::new(rect.x + rect.w * 0.5, rect.y + 3.0, rect.w * 0.2, 20.0),
                        &value_shown,
                        10.5,
                        theme.text_secondary,
                    );
                }
                let button_rect = Rect::new(rect.right() - 130.0, rect.center_y() - 12.0, 124.0, 24.0);
                let button_id = id ^ 0x33;
                if ui.is_hovered(button_id) {
                    ui.canvas.fill_round(
                        button_rect,
                        5.0,
                        if *danger {
                            theme.danger.fade(0.18)
                        } else {
                            theme.surface_hover
                        },
                    );
                }
                ui.canvas.stroke_round(
                    button_rect,
                    5.0,
                    1.0,
                    if *danger {
                        theme.danger.fade(0.7)
                    } else {
                        theme.stroke_strong
                    },
                );
                let text = ui.canvas.ellipsize(button, 11.0, button_rect.w - 12.0);
                ui.canvas.text_centered(
                    button_rect,
                    &text,
                    11.0,
                    if *danger { theme.danger } else { theme.text },
                );
                ui.hit(button_id, button_rect, Cursor::Pointer);
                if ui.is_clicked(button_id) {
                    event = Some(match action {
                        RowAction::OpenUrl(url) => SettingsEvent::OpenUrl(url.clone()),
                        RowAction::Uninstall(id) => SettingsEvent::Uninstall(id.clone()),
                        RowAction::RefreshDevices => SettingsEvent::RefreshDevices,
                    });
                }
            }
            RowKind::Toggle {
                label,
                hint,
                value,
                change,
            } => {
                ui.canvas.text_in(
                    Rect::new(rect.x, rect.y + 3.0, rect.w - 70.0, 20.0),
                    tr(lang, label),
                    12.5,
                    theme.text,
                );
                let hint_shown = ui.canvas.ellipsize(tr(lang, hint), 10.0, rect.w - 80.0);
                ui.canvas.text_in(
                    Rect::new(rect.x, rect.y + 21.0, rect.w - 70.0, 16.0),
                    &hint_shown,
                    10.0,
                    theme.text_secondary,
                );
                let switch_rect = Rect::new(rect.right() - 50.0, rect.center_y() - 9.0, 36.0, 18.0);
                widgets::switch(ui, id ^ 0xA1, switch_rect, *value);
                ui.hit(id, rect, Cursor::Pointer);
                if ui.is_clicked(id) || ui.is_clicked(id ^ 0xA1) {
                    event = Some(SettingsEvent::Change(change.clone()));
                }
            }
            RowKind::Slider {
                label,
                value,
                readout,
                change,
            } => {
                ui.canvas.text_in(
                    Rect::new(rect.x, rect.y + 3.0, rect.w - 110.0, 20.0),
                    tr(lang, label),
                    12.5,
                    theme.text,
                );
                ui.canvas.text_right(
                    Rect::new(rect.x, rect.y + 3.0, rect.w - 4.0, 20.0),
                    readout,
                    11.0,
                    theme.text_secondary,
                );
                let track = Rect::new(rect.x, rect.y + 26.0, rect.w - 8.0, 14.0);
                // The knob follows the pending value while dragging, but a
                // change is only emitted on a real step or when the drag
                // ends, not on every frame.
                let shown = match state.slider_pending {
                    Some((page, pending_id, pending)) if page == state.page && pending_id == id => {
                        pending
                    }
                    _ => *value,
                };
                match widgets::slider(ui, id, track, shown) {
                    Some(new_value) => {
                        let last = match state.slider_emitted {
                            Some((page, emitted_id, emitted))
                                if page == state.page && emitted_id == id =>
                            {
                                Some(emitted)
                            }
                            _ => None,
                        };
                        if last.map_or(true, |emitted| (new_value - emitted).abs() >= 0.01) {
                            state.slider_emitted = Some((state.page, id, new_value));
                            state.slider_pending = None;
                            event = Some(SettingsEvent::Change(change(new_value)));
                        } else {
                            state.slider_pending = Some((state.page, id, new_value));
                        }
                    }
                    None => {
                        if let Some((page, pending_id, pending)) = state.slider_pending {
                            if page == state.page && pending_id == id {
                                state.slider_pending = None;
                                state.slider_emitted = Some((state.page, id, pending));
                                event = Some(SettingsEvent::Change(change(pending)));
                            }
                        }
                    }
                }
            }
            RowKind::Choice {
                label,
                hint,
                value,
                change,
            } => {
                ui.canvas.text_in(
                    Rect::new(rect.x, rect.y + 3.0, rect.w - 130.0, 20.0),
                    tr(lang, label),
                    12.5,
                    theme.text,
                );
                let hint_shown = ui.canvas.ellipsize(tr(lang, hint), 10.0, rect.w - 140.0);
                ui.canvas.text_in(
                    Rect::new(rect.x, rect.y + 21.0, rect.w - 130.0, 16.0),
                    &hint_shown,
                    10.0,
                    theme.text_secondary,
                );
                let button = Rect::new(rect.right() - 118.0, rect.center_y() - 13.0, 112.0, 26.0);
                ui.canvas.fill_round(
                    button,
                    5.0,
                    if ui.is_hovered(id) {
                        theme.surface_hover
                    } else {
                        theme.surface_alt
                    },
                );
                ui.canvas.stroke_round(button, 5.0, 1.0, theme.stroke_strong);
                let text = ui.canvas.ellipsize(value, 11.5, button.w - 22.0);
                ui.canvas.text_in(
                    Rect::new(button.x + 9.0, button.y, button.w - 22.0, button.h),
                    &text,
                    11.5,
                    theme.text,
                );
                if let Some(box_) = Rect::new(button.right() - 16.0, button.y, 10.0, button.h).square_centered(9.0) {
                    icons::draw(&mut ui.canvas, Icon::ChevronDown, box_, theme.text_secondary);
                }
                ui.hit(id, button, Cursor::Pointer);
                if ui.is_clicked(id) {
                    event = Some(SettingsEvent::Change(change.clone()));
                }
            }
            RowKind::Accents(selected) => {
                ui.canvas.text_in(
                    Rect::new(rect.x, rect.y + 4.0, rect.w - 250.0, 20.0),
                    tr(lang, "appearance.accent"),
                    12.5,
                    theme.text,
                );
                let mut x = rect.right() - 6.0 * 26.0;
                for (index, hex) in ACCENTS.iter().enumerate() {
                    let color = Rgba::from_hex(hex).unwrap_or(theme.accent);
                    let swatch = Rect::new(x, rect.center_y() - 9.0, 18.0, 18.0);
                    ui.canvas.fill_round(swatch, 9.0, color);
                    if hex.eq_ignore_ascii_case(&selected) {
                        ui.canvas.ring(swatch.center_x(), swatch.center_y(), 11.0, 1.4, theme.text);
                    }
                    let id = 0x5345_4000 + index as u64 * 7;
                    ui.hit(id, swatch.inset(-2.0), Cursor::Pointer);
                    if ui.is_clicked(id) {
                        event = Some(SettingsEvent::Change(SettingChange::Accent(hex.to_string())));
                    }
                    x += 26.0;
                }
            }
            RowKind::Language => {
                ui.canvas.text_in(
                    Rect::new(rect.x, rect.y + 3.0, rect.w - 130.0, 20.0),
                    tr(lang, "appearance.language"),
                    12.5,
                    theme.text,
                );
                ui.canvas.text_in(
                    Rect::new(rect.x, rect.y + 21.0, rect.w - 130.0, 16.0),
                    tr(lang, "appearance.language.hint"),
                    10.0,
                    theme.text_secondary,
                );
                // Two segments, like a Windows 11 segmented control.
                let group = Rect::new(rect.right() - 178.0, rect.center_y() - 13.0, 172.0, 26.0);
                ui.canvas.fill_round(group, 5.0, theme.surface_alt);
                for (index, lang_option) in [Lang::En, Lang::It].iter().enumerate() {
                    let segment = Rect::new(
                        group.x + 2.0 + index as f32 * 85.0,
                        group.y + 2.0,
                        83.0,
                        group.h - 4.0,
                    );
                    let selected = state.lang == *lang_option;
                    if selected {
                        ui.canvas.fill_round(segment, 4.0, theme.accent);
                    }
                    ui.canvas.text_centered(
                        segment,
                        lang_option.label(),
                        11.5,
                        if selected { theme.on_accent } else { theme.text_secondary },
                    );
                    let id = 0x5345_5000 + index as u64;
                    ui.hit(id, segment, Cursor::Pointer);
                    if ui.is_clicked(id) {
                        state.lang = *lang_option;
                        event = Some(SettingsEvent::Change(SettingChange::Language(
                            lang_option.id().to_string(),
                        )));
                    }
                }
            }
            RowKind::Text {
                label,
                field,
                value,
                placeholder,
                secret,
            } => {
                let editing = state.editing == Some(*field);
                let field_w = (rect.w * 0.55).min(340.0);
                let field_rect = Rect::new(
                    rect.right() - field_w,
                    rect.center_y() - 13.0,
                    field_w,
                    26.0,
                );
                let label_shown = ui.canvas.ellipsize(label, 12.5, rect.w - field_w - 12.0);
                ui.canvas.text_in(
                    Rect::new(rect.x, rect.y + 3.0, rect.w - field_w - 8.0, 20.0),
                    &label_shown,
                    12.5,
                    theme.text,
                );
                ui.canvas.fill_round(field_rect, 5.0, theme.surface_alt);
                ui.canvas.stroke_round(
                    field_rect,
                    5.0,
                    1.0,
                    if editing { theme.accent } else { theme.stroke_strong },
                );
                let text_rect = field_rect.inset_xy(8.0, 0.0);
                if editing {
                    // Show the tail so what is being typed stays visible.
                    let shown = tail_fit(ui, &state.edit_text, 11.5, text_rect.w - 6.0);
                    ui.canvas.text_in(text_rect, &shown, 11.5, theme.text);
                    let caret_x = (text_rect.x + ui.canvas.text_width(&shown, 11.5) + 1.0)
                        .min(text_rect.right() - 1.0);
                    ui.canvas.line(
                        caret_x,
                        text_rect.center_y() - 7.0,
                        caret_x,
                        text_rect.center_y() + 7.0,
                        1.3,
                        theme.accent,
                    );
                } else if value.is_empty() {
                    ui.canvas
                        .text_in(text_rect, placeholder, 11.5, theme.text_disabled);
                } else if *secret {
                    // Masked: bullets plus the last four characters only.
                    let masked = format!("••••{}", tail(value, 4));
                    ui.canvas.text_in(text_rect, &masked, 11.5, theme.text_secondary);
                } else {
                    let shown = tail_fit(ui, value, 11.5, text_rect.w);
                    ui.canvas.text_in(text_rect, &shown, 11.5, theme.text_secondary);
                }
                let field_id = id ^ 0xB2;
                ui.hit(field_id, field_rect, Cursor::Text);
                if ui.is_clicked(field_id) && !editing {
                    state.editing = Some(*field);
                    state.edit_text = value.clone();
                }
            }
        }
        // Clamp this row's hit regions to the list so a partial bottom row
        // cannot be clicked through the area below the list.
        for hit in &mut ui.hits[hits_before..] {
            let top = hit.rect.y.max(list.y);
            let bottom = hit.rect.bottom().min(list.bottom());
            hit.rect.y = top;
            hit.rect.h = (bottom - top).max(0.0);
        }
    }

    widgets::scrollbar(ui, list, state.scroll, visible, rows.len() as u32);
    event
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(keysym: u32, text: Option<char>) -> vetro_core::KeyPress {
        vetro_core::KeyPress {
            keysym,
            text,
            pressed: true,
            ..Default::default()
        }
    }

    #[test]
    fn editing_api_key_commits_on_enter_and_cancels_on_escape() {
        let mut state = SettingsState::new(SettingsPage::Assistant, Lang::En);
        state.editing = Some(EditField::AssistantKey);
        state.edit_text = "sk-old".to_string();
        assert!(state.is_editing());
        handle_key(&mut state, key(0x78, Some('x')));
        match handle_key(&mut state, key(vetro_core::keys::sym::RETURN, None)) {
            Some(SettingsEvent::Change(SettingChange::AssistantKey(value))) => {
                assert_eq!(value, "sk-oldx");
            }
            _ => panic!("expected AssistantKey change"),
        }
        assert!(!state.is_editing());

        state.editing = Some(EditField::WallpaperDirectory);
        state.edit_text = "/tmp/walls".to_string();
        assert!(handle_key(&mut state, key(vetro_core::keys::sym::ESCAPE, None)).is_none());
        assert!(!state.is_editing());
        assert!(state.edit_text.is_empty());
    }
}
