//! `vetro-settings` — the settings window.
//!
//! It owns its own surface, applies changes to `config.toml` and tells the panel
//! through the IPC socket so the bar updates immediately.

use chrono::Timelike;
use std::time::{Duration, Instant};
use vetro_core::config::{Config, ScreensaverStyle};
use vetro_core::ipc::{send_detached, Command};
use vetro_core::theme::Theme;
use vetro_shell::platform::{self, PlatformEvent, SurfaceSpec};
use vetro_ui::settings_view::{self, SettingsEvent, SettingsPage, SettingsState};
use vetro_ui::{Canvas, Ui};

fn main() {
    let page = std::env::args()
        .position(|arg| arg == "--page")
        .and_then(|index| std::env::args().nth(index + 1))
        .map(|name| SettingsPage::from_id(&name))
        .unwrap_or(SettingsPage::System);

    if let Err(err) = run(page) {
        eprintln!("vetro-settings: {err}");
        std::process::exit(1);
    }
}

fn run(page: SettingsPage) -> Result<(), String> {
    let (mut config, warnings) = Config::load();
    for warning in warnings {
        eprintln!("vetro-settings: {warning}");
    }
    let mut theme = Theme::from_config(&config);
    let mut platform = platform::connect()?;
    let scale = platform.scale();
    let (screen_w, screen_h) = platform.screen_size().unwrap_or((1920.0, 1080.0));
    let (width, height) = (880.0f32.min(screen_w.max(320.0)), 620.0f32.min(screen_h.max(320.0)));
    let spec = SurfaceSpec::window(width, height, &format!("Vetro — {}", page_title(page)));
    let id = platform.create_surface(spec)?;
    let canvas = Canvas::try_new(width, height, scale, &config.theme.font)?;
    let mut ui = Ui::new(canvas, theme.clone());
    let mut state = SettingsState::new(page, config.lang());
    let mut running = true;
    let mut last_frame = Instant::now();

    eprintln!("vetro-settings: {} ({})", page.id(), platform.name());

    while running {
        let dt = last_frame.elapsed().as_secs_f32().clamp(0.001, 0.1);
        last_frame = Instant::now();
        ui.begin_frame(dt);
        let mut event = settings_view::draw(&mut ui, &mut state, &config);
        ui.end_frame();

        if platform.opaque() {
            ui.canvas.flatten(theme.surface.fade(1.0));
        }
        platform.present(id, &ui.canvas)?;

        // Read the hardware and the catalogue the first time a page opens.
        if state.page == SettingsPage::Devices && !state.devices_loaded {
            state.refresh_devices();
        }
        if state.page == SettingsPage::Apps && !state.apps_loaded {
            state.refresh_apps();
        }

        let timeout = if ui.hover.is_some() || ui.pressed.is_some() {
            platform::FRAME
        } else {
            platform::IDLE_TICK
        };
        for platform_event in platform.poll(timeout)? {
            match platform_event {
                PlatformEvent::Pointer { x, y, .. } => ui.set_pointer(x, y, true),
                PlatformEvent::Leave { .. } => ui.pointer_leave(),
                PlatformEvent::Button { x, y, button, pressed, .. } => {
                    if button != 1 {
                        // right/middle are not clicks
                    } else if pressed {
                        ui.pointer_down(x, y);
                    } else {
                        ui.pointer_up(x, y);
                    }
                }
                PlatformEvent::Scroll { x, y, dy, .. } => {
                    let delta = if dy > 0.0 { -1 } else { 1 };
                    state.scroll = (state.scroll as i32 + delta).max(0) as u32;
                    ui.set_pointer(x, y, true);
                }
                PlatformEvent::Configure { width, height, .. } => {
                    ui.canvas.resize(width.max(1.0), height.max(1.0), scale)?;
                }
                PlatformEvent::Key { key, .. } => {
                    if key.pressed
                        && key.keysym == vetro_core::keys::sym::ESCAPE
                        && !state.is_editing()
                    {
                        running = false;
                    } else if let Some(key_event) = settings_view::handle_key(&mut state, key) {
                        if event.is_none() {
                            event = Some(key_event);
                        }
                    }
                }
                PlatformEvent::CloseRequest { .. } | PlatformEvent::Disconnected => running = false,
                _ => {}
            }
        }
        if let Some(event) = event {
            match event {
                SettingsEvent::Change(change) => {
                    config.apply(&change);
                    theme = Theme::from_config(&config);
                    ui.theme = theme.clone();
                    if let Err(err) = config.save() {
                        eprintln!("vetro-settings: cannot save config: {err}");
                    }
                    send_detached(Command::Apply { change });
                }
                SettingsEvent::Close => running = false,
                SettingsEvent::RefreshDevices => state.refresh_devices(),
                SettingsEvent::OpenUrl(url) => {
                    if let Ok(mut child) = std::process::Command::new("xdg-open").arg(url).spawn() {
                        std::thread::spawn(move || {
                            let _ = child.wait();
                        });
                    }
                }
                SettingsEvent::Uninstall(id) => {
                    // Flatpak/Snap when they own the app, otherwise a hidden
                    // menu entry; either way the list is read again.
                    let app = state.apps.iter().find(|app| app.id == id).cloned();
                    match app {
                        Some(app) => {
                            state.status = match vetro_core::apps::uninstall(&app) {
                                Ok(name) => format!("{} — {}", name, vetro_core::tr(state.lang, "launchpad.removed")),
                                Err(err) => err,
                            };
                        }
                        None => state.status = String::new(),
                    }
                    state.refresh_apps();
                    // The start menu lives in the panel: tell it to re-read the
                    // catalog so the removed app disappears at once.
                    send_detached(Command::ReloadApps);
                }
            }
        }

        // Keep the clock-driven rows honest across midnight.
        if chrono::Local::now().hour() == 0 && state.page == SettingsPage::About {
            let _ = ScreensaverStyle::Clock;
        }
        std::thread::sleep(Duration::from_millis(0));
    }
    platform.destroy_surface(id);
    Ok(())
}

fn page_title(page: SettingsPage) -> &'static str {
    match page {
        SettingsPage::System => "System",
        SettingsPage::Apps => "Applications",
        SettingsPage::Personalization => "Appearance",
        SettingsPage::Gestures => "Gestures",
        SettingsPage::Devices => "Devices",
        SettingsPage::Sound => "Sound",
        SettingsPage::Display => "Display",
        SettingsPage::Assistant => "Assistant",
        SettingsPage::Wallpaper => "Wallpaper",
        SettingsPage::Power => "Power",
        SettingsPage::Screensaver => "Screensaver",
        SettingsPage::Calendar => "Calendar",
        SettingsPage::About => "About",
    }
}
