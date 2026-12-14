//! `cpdesktop-store` — the App Store.
//!
//! Minimal by design: three columns, the catalog read from the tools already on
//! the machine (Flatpak, Snap, XDG menu), and one install command per app.

use std::process::{Command, Stdio};
use std::time::Instant;
use vetro_core::config::Config;
use vetro_core::store_catalog::{self, Format};
use vetro_core::theme::Theme;
use vetro_shell::platform::{self, PlatformEvent, SurfaceSpec};
use vetro_ui::store_view::{self, StoreAction, StoreState};
use vetro_ui::{Canvas, Ui};

fn main() {
    let page = std::env::args().any(|arg| arg == "--installed");
    if let Err(err) = run(page) {
        eprintln!("cpdesktop-store: {err}");
        std::process::exit(1);
    }
}

fn run(only_installed: bool) -> Result<(), String> {
    let (config, warnings) = Config::load();
    for warning in warnings {
        eprintln!("cpdesktop-store: {warning}");
    }
    let theme = Theme::from_config(&config);
    let mut platform = platform::connect()?;
    let scale = platform.scale();
    let (screen_w, screen_h) = platform.screen_size().unwrap_or((1920.0, 1080.0));
    let (width, height) = store_view::size_clamped(screen_w, screen_h);
    let id = platform.create_surface(SurfaceSpec::window(width, height, "App Store"))?;
    let canvas = Canvas::try_new(width, height, scale, &config.theme.font)?;
    let mut ui = Ui::new(canvas, theme.clone());

    let preferred = Format::from_id(&config.store.preferred);
    let mut formats = Vec::new();
    if config.store.show_flatpak {
        formats.push(Format::Flatpak);
    }
    if config.store.show_snap {
        formats.push(Format::Snap);
    }
    if config.store.show_native {
        formats.push(Format::Native);
    }
    if config.store.show_appimage {
        formats.push(Format::AppImage);
    }

    let mut state = StoreState::new(
        store_catalog::load(preferred),
        formats,
        preferred,
        config.store.only_installed || only_installed,
    );
    state.lang = config.lang();
    state.status = Some(format!(
        "{} {}",
        state.apps.len(),
        if config.lang() == vetro_core::Lang::It {
            "app nel catalogo"
        } else {
            "apps in the catalog"
        }
    ));

    let mut running = true;
    let mut installing: Option<usize> = None;
    let mut child: Option<std::process::Child> = None;
    let mut last_frame = Instant::now();

    while running {
        let dt = last_frame.elapsed().as_secs_f32().clamp(0.001, 0.1);
        last_frame = Instant::now();
        ui.begin_frame(dt);
        let action = store_view::draw(&mut ui, &mut state, installing);
        ui.end_frame();
        if platform.opaque() {
            ui.canvas.flatten(theme.flyout_bg().fade(1.0));
        }
        platform.present(id, &ui.canvas)?;

        if let Some(action) = action {
            match action {
                StoreAction::Install(index) => {
                    try_install(&mut state, &mut installing, &mut child, index);
                }
                StoreAction::Open(index) => {
                    if let Some(package) = state.visible().get(index) {
                        // An installed app is just a desktop entry.
                        if let Some(app) = vetro_core::apps::load_all()
                            .into_iter()
                            .find(|app| app.id == package.id || app.name == package.name)
                        {
                            let _ = app.launch();
                        }
                    }
                }
                StoreAction::Refresh => {
                    state.loading = true;
                    state.apps = store_catalog::load(state.preferred);
                    state.refresh_selection();
                    state.status = None;
                }
                StoreAction::Close => running = false,
            }
        }

        // Reap the installer and refresh the list once it finishes.
        if let Some(handle) = child.as_mut() {
            if let Ok(Some(status)) = handle.try_wait() {
                child = None;
                installing = None;
                state.status = Some(if status.success() {
                    tr(state.lang, "store.done").to_string()
                } else {
                    format!("exit {:?}", status.code())
                });
                state.apps = store_catalog::load(state.preferred);
                state.refresh_selection();
            }
        }

        let timeout = if child.is_some() || ui.hover.is_some() || ui.pressed.is_some() {
            platform::FRAME
        } else {
            std::time::Duration::from_millis(250)
        };
        for event in platform.poll(timeout)? {
            match event {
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
                PlatformEvent::Key { key, .. } => {
                    if let Some(action) = store_view::handle_key(&mut state, key) {
                        match action {
                            StoreAction::Close => running = false,
                            StoreAction::Install(index) => {
                                try_install(&mut state, &mut installing, &mut child, index);
                            }
                            _ => {}
                        }
                    }
                }
                PlatformEvent::Configure { width, height, .. } => {
                    ui.canvas.resize(width.max(1.0), height.max(1.0), scale)?;
                }
                PlatformEvent::CloseRequest { .. } | PlatformEvent::Disconnected => running = false,
                _ => {}
            }
        }
    }
    platform.destroy_surface(id);
    Ok(())
}

/// Start an install unless one is already running (a second installer
/// would lose the first child and run two package managers at once).
fn try_install(
    state: &mut StoreState,
    installing: &mut Option<usize>,
    child: &mut Option<std::process::Child>,
    index: usize,
) {
    if child.is_some() {
        state.status = Some(tr(state.lang, "store.installing").to_string());
        return;
    }
    let command = state
        .visible()
        .get(index)
        .map(|package| package.install_command());
    if let Some((program, args)) = command {
        match Command::new(program)
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(handle) => {
                *installing = Some(index);
                state.status = Some(tr(state.lang, "store.installing").to_string());
                *child = Some(handle);
            }
            Err(err) => {
                state.status = Some(format!("{program}: {err}"));
            }
        }
    }
}

fn tr(lang: vetro_core::Lang, key: &'static str) -> &'static str {
    vetro_core::tr(lang, key)
}
