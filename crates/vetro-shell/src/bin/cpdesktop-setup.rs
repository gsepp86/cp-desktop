//! `cpdesktop-setup` — the first-run installer.
//!
//! It offers the apps that make CP-Desktop complete, one row per job, each with
//! a recommendation and alternatives the user can cycle through, add to, or skip.
//! The choice is saved and can be edited every time the window is reopened;
//! installing runs one command per chosen app, in order.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Instant;
use vetro_core::config::Config;
use vetro_core::i18n::Lang;
use vetro_core::setup_catalog::{self, Selection};
use vetro_core::theme::Theme;
use vetro_shell::platform::{self, PlatformEvent, SurfaceSpec};
use vetro_ui::setup_view::{self, SetupAction, SetupState};
use vetro_ui::{Canvas, Ui};

fn state_path() -> PathBuf {
    vetro_core::state_dir().join("setup.json")
}

fn main() {
    if let Err(err) = run() {
        eprintln!("cpdesktop-setup: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let (config, warnings) = Config::load();
    for warning in warnings {
        eprintln!("cpdesktop-setup: {warning}");
    }
    let theme = Theme::from_config(&config);
    let lang = config.lang();
    let mut platform = platform::connect()?;
    let scale = platform.scale();
    let (screen_w, screen_h) = platform.screen_size().unwrap_or((1920.0, 1080.0));
    let (width, height) = setup_view::size_clamped(screen_w, screen_h);
    let id = platform.create_surface(SurfaceSpec::window(width, height, "CP-Desktop Setup"))?;
    let canvas = Canvas::try_new(width, height, scale, &config.theme.font)?;
    let mut ui = Ui::new(canvas, theme.clone());

    let slots = setup_catalog::recommended();
    let path = state_path();
    let selection = Selection::load(&path, &slots);
    let mut state = SetupState::new(slots, selection, lang == Lang::It);

    let mut running = true;
    let mut last_frame = Instant::now();
    let mut queue: Vec<usize> = Vec::new();
    let mut child: Option<std::process::Child> = None;

    while running {
        let dt = last_frame.elapsed().as_secs_f32().clamp(0.001, 0.1);
        last_frame = Instant::now();
        ui.begin_frame(dt);
        let action = setup_view::draw(&mut ui, &mut state);
        ui.end_frame();
        if platform.opaque() {
            ui.canvas.flatten(theme.flyout_bg().fade(1.0));
        }
        platform.present(id, &ui.canvas)?;

        if let Some(action) = action {
            match action {
                SetupAction::InstallAll => {
                    if child.is_some() || !queue.is_empty() {
                        state.status = Some("Installazione già in corso".to_string());
                    } else {
                    queue = (0..state.slots.len()).collect();
                    state.done.clear();
                    state.running = queue.first().copied();
                    let save = state.selection.save(&path);
                    if let Err(err) = save {
                        state.status = Some(format!("cannot save: {err}"));
                    }
                    }
                }
                SetupAction::InstallOne(index) => {
                    if child.is_some() || !queue.is_empty() {
                        state.status = Some("Installazione già in corso".to_string());
                    } else if index < state.slots.len() {
                        queue = vec![index];
                        state.running = Some(index);
                    }
                }
                SetupAction::Save => {
                    if let Err(err) = state.selection.save(&path) {
                        state.status = Some(err.to_string());
                    }
                }
                SetupAction::Close => {
                    let _ = state.selection.save(&path);
                    running = false;
                }
            }
        }

        // One app at a time; when a child exits, take the next from the queue.
        if child.is_none() {
            if let Some(index) = queue.first().copied() {
                let Some(slot) = state.slots.get(index).cloned() else {
                    queue.remove(0);
                    continue;
                };
                match state.selection.chosen(&slot) {
                    Some(candidate) => {
                        let (program, args) = candidate.install_command();
                        // Null, not piped: nobody drains the pipes, so a
                        // chatty installer would deadlock on a full pipe.
                        match Command::new(program)
                            .args(&args)
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()
                        {
                            Ok(handle) => {
                                state.running = Some(index);
                                state.status = Some(format!("{} {}", program, args.join(" ")));
                                child = Some(handle);
                            }
                            Err(err) => {
                                state.status = Some(format!("{program}: {err}"));
                                queue.remove(0);
                            }
                        }
                    }
                    None => {
                        queue.remove(0);
                    }
                }
            } else {
                state.running = None;
            }
        }
        if let Some(handle) = child.as_mut() {
            if let Ok(Some(status)) = handle.try_wait() {
                child = None;
                if let Some(index) = queue.first().copied() {
                    if status.success() {
                        if !state.done.contains(&index) {
                            state.done.push(index);
                        }
                    }
                    queue.remove(0);
                }
                state.running = queue.first().copied();
                state.status = Some(if status.success() {
                    "Fatto".to_string()
                } else {
                    format!("exit {:?}", status.code())
                });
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
                    if let Some(action) = setup_view::handle_key(&mut state, key) {
                        match action {
                            SetupAction::InstallAll => {
                                if child.is_none() && queue.is_empty() {
                                    queue = (0..state.slots.len()).collect();
                                    state.done.clear();
                                }
                            }
                            SetupAction::Close => {
                                let _ = state.selection.save(&path);
                                running = false;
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
        let _ = std::io::stdout().flush();
    }

    let _ = state.selection.save(&path);
    platform.destroy_surface(id);
    Ok(())
}
