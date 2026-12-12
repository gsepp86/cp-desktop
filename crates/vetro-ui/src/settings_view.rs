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
use vetro_core::config::{Config, PanelPosition, ScreensaverStyle, StartMenuStyle, ThemeMode};
use vetro_core::i18n::{tr, Lang};
use vetro_core::ipc::SettingChange;
use vetro_core::theme::Rgba;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    System,
    Personalization,
    Gestures,
    Power,
    Screensaver,
    Calendar,
    About,
}

impl SettingsPage {
    pub const ALL: [SettingsPage; 7] = [
        SettingsPage::System,
        SettingsPage::Personalization,
        SettingsPage::Gestures,
        SettingsPage::Power,
        SettingsPage::Screensaver,
        SettingsPage::Calendar,
        SettingsPage::About,
    ];

    pub fn title_key(self) -> &'static str {
        match self {
            SettingsPage::System => "nav.system",
            SettingsPage::Personalization => "nav.personalization",
            SettingsPage::Gestures => "nav.gestures",
            SettingsPage::Power => "nav.power",
            SettingsPage::Screensaver => "nav.screensaver",
            SettingsPage::Calendar => "nav.calendar",
            SettingsPage::About => "nav.about",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            SettingsPage::System => Icon::Monitor,
            SettingsPage::Personalization => Icon::Sun,
            SettingsPage::Gestures => Icon::Grid,
            SettingsPage::Power => Icon::Battery(0.8),
            SettingsPage::Screensaver => Icon::Clock,
            SettingsPage::Calendar => Icon::Calendar,
            SettingsPage::About => Icon::Settings,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            SettingsPage::System => "system",
            SettingsPage::Personalization => "personalization",
            SettingsPage::Gestures => "gestures",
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

pub struct SettingsState {
    pub page: SettingsPage,
    pub scroll: u32,
    pub lang: Lang,
}

impl SettingsState {
    pub fn new(page: SettingsPage, lang: Lang) -> SettingsState {
        SettingsState {
            page,
            scroll: 0,
            lang,
        }
    }
}

pub enum SettingsEvent {
    Change(SettingChange),
    Close,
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
    Note(String),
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

fn rows_for(page: SettingsPage, cfg: &Config, lang: Lang) -> Vec<RowDef> {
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
                SettingChange::PanelLabels(cfg.panel.show_labels),
            ));
            rows.push(section("sys.startmenu"));
            rows.push(choice(
                "sys.startmenu",
                "sys.startmenu.hint",
                match cfg.panel.start_menu {
                    StartMenuStyle::Windows => tr(lang, "menu.windows").to_string(),
                    StartMenuStyle::Whisker => tr(lang, "menu.whisker").to_string(),
                },
                SettingChange::StartMenuStyle(match cfg.panel.start_menu {
                    StartMenuStyle::Windows => StartMenuStyle::Whisker,
                    StartMenuStyle::Whisker => StartMenuStyle::Windows,
                }),
            ));
            rows.push(note(tr(lang, "menu.whisker.hint").to_string()));
            rows.push(section("appearance.language"));
            rows.push(RowDef {
                kind: RowKind::Language,
            });
        }
        SettingsPage::Personalization => {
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
            rows.push(section("nav.gestures"));
            rows.push(toggle(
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
        }
    }
    let _ = Rgba::WHITE;
    let _ = icons::Icon::Pin;
    let _ = widgets::fade;
    rows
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

    let mut y = 48.0;
    for page in SettingsPage::ALL {
        let rect = Rect::new(8.0, y, rail_width - 16.0, 32.0);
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
            12.0,
            if selected { theme.text } else { theme.text_secondary },
        );
        ui.hit(id, rect, Cursor::Pointer);
        if ui.is_clicked(id) {
            state.page = page;
            state.scroll = 0;
        }
        y += 34.0;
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
    let rows = rows_for(state.page, cfg, lang);
    let visible = (list.h / ROW) as u32;
    let max_scroll = (rows.len() as u32).saturating_sub(visible);
    if state.scroll > max_scroll {
        state.scroll = max_scroll;
    }
    let offset = state.scroll as f32 * ROW;

    for (index, row) in rows.iter().enumerate() {
        let rect = Rect::new(list.x, list.y + index as f32 * ROW - offset, list.w, ROW);
        if rect.bottom() < list.y || rect.y > list.bottom() {
            continue;
        }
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
                if let Some(new_value) = widgets::slider(ui, id, track, *value) {
                    event = Some(SettingsEvent::Change(change(new_value)));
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
        }
    }

    widgets::scrollbar(ui, list, state.scroll, visible, rows.len() as u32);
    event
}
