//! `vetro-screensaver` — a full screen clock that costs one surface and one
//! redraw per minute.
//!
//! Started by the panel when the session idles, and stopped by it when the user
//! comes back. Any key press or pointer move also ends it.

use chrono::{Local, Timelike};
use std::time::{Duration, Instant};
use vetro_core::config::{Config, ScreensaverStyle};
use vetro_core::theme::Theme;
use vetro_shell::platform::{self, PlatformEvent, SurfaceSpec};
use vetro_ui::screensaver::{draw, draw_dim, SaverState};
use vetro_ui::{Canvas, Ui};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args
        .iter()
        .position(|arg| arg == "--once")
        .and_then(|index| args.get(index + 1))
        .cloned()
        .or_else(|| args.iter().find(|arg| arg.starts_with("--")).cloned())
        .unwrap_or_else(|| "--clock".to_string());

    if let Err(err) = run(&mode) {
        eprintln!("vetro-screensaver: {err}");
        std::process::exit(1);
    }
}

fn run(mode: &str) -> Result<(), String> {
    let (config, _warnings) = Config::load();
    let theme = Theme::from_config(&config);
    let mut platform = platform::connect()?;
    let scale = platform.scale();
    let (width, height) = platform
        .screen_size()
        .unwrap_or((1920.0, 1080.0));
    let id = platform.create_surface(SurfaceSpec::overlay(width, height))?;
    let canvas = Canvas::try_new(width, height, scale, &config.theme.font)?;
    let mut ui = Ui::new(canvas, theme);

    let dim = mode.contains("dim");
    let blank = mode.contains("blank");
    let mut state = SaverState {
        style: if blank {
            ScreensaverStyle::Blank
        } else if dim {
            ScreensaverStyle::Gradient
        } else {
            config.screensaver.style
        },
        show_date: config.screensaver.show_date,
        fade: 0.0,
        lang: config.lang(),
    };

    let started = Instant::now();
    let mut running = true;
    let mut last_minute = -1i64;
    let mut dirty = true;
    // The pointer Enter that fires when the overlay appears under a resting
    // cursor must not kill the saver instantly: remember where the pointer
    // first was and only wake on real movement away from it.
    let mut first_pointer: Option<(f32, f32)> = None;

    while running {
        let now = Local::now().naive_local();
        let minute = now.minute() as i64;
        if minute != last_minute {
            last_minute = minute;
            dirty = true;
        }
        if dirty || state.fade < 1.0 {
            ui.begin_frame(1.0 / 30.0);
            if dim {
                draw_dim(&mut ui, 1.0 - config.power.dim_level.clamp(0.0, 1.0));
            } else {
                draw(&mut ui, now, &state);
            }
            ui.end_frame();
            if platform.opaque() {
                ui.canvas.flatten(vetro_core::theme::Rgba::BLACK);
            }
            platform.present(id, &ui.canvas)?;
            state.fade = (state.fade + 0.08).min(1.0);
            dirty = false;
        }

        // Input closes the saver; the panel reopens it on the next idle.
        // Poll slowly: a clock saver redraws once a minute, not 8x/second.
        for event in platform.poll(Duration::from_millis(250))? {
            match event {
                PlatformEvent::Pointer { x, y, .. } => match first_pointer {
                    None => first_pointer = Some((x, y)),
                    Some((fx, fy)) => {
                        if (x - fx).abs() > 4.0 || (y - fy).abs() > 4.0 {
                            running = false;
                        }
                    }
                },
                PlatformEvent::Button { pressed: true, .. }
                | PlatformEvent::Scroll { .. } => running = false,
                PlatformEvent::Key { key, .. } => {
                    if key.pressed {
                        running = false;
                    }
                }
                PlatformEvent::CloseRequest { .. } | PlatformEvent::Disconnected => {
                    running = false
                }
                PlatformEvent::Configure { width, height, .. } => {
                    ui.canvas.resize(width.max(1.0), height.max(1.0), scale)?;
                    dirty = true;
                }
                _ => {}
            }
        }

        if started.elapsed().as_secs() > 8 * 60 * 60 {
            running = false;
        }
    }
    platform.destroy_surface(id);
    Ok(())
}
