//! `vetro-calendar` — the calendar window.
//!
//! Same renderer as the panel's calendar flyout, in a roomier window: month grid
//! on the left, agenda and the quick-add box on the right.

use chrono::{Datelike, Local};
use std::time::Instant;
use vetro_calendar::store::CalendarStore;
use vetro_core::config::Config;
use vetro_core::theme::Theme;
use vetro_shell::platform::{self, PlatformEvent, SurfaceSpec};use vetro_ui::calendar_view::{self, CalendarAction, CalendarState};
use vetro_ui::{Canvas, Ui};

fn main() {
    if let Err(err) = run() {
        eprintln!("vetro-calendar: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let (config, warnings) = Config::load();
    for warning in warnings {
        eprintln!("vetro-calendar: {warning}");
    }
    let theme = Theme::from_config(&config);
    let mut platform = platform::connect()?;
    let scale = platform.scale();
    let (width, height) = (980.0, 660.0);
    let id = platform.create_surface(SurfaceSpec::window(width, height, "Vetro Calendar"))?;
    let canvas = Canvas::try_new(width, height, scale, &config.theme.font)?;
    let mut ui = Ui::new(canvas, theme.clone());
    let mut store = CalendarStore::open_default();
    let mut state = CalendarState::new(Local::now().date_naive(), &config);
    let mut running = true;
    let mut last_frame = Instant::now();
    let mut last_save = Instant::now();

    while running {
        let dt = last_frame.elapsed().as_secs_f32().clamp(0.001, 0.1);
        last_frame = Instant::now();
        ui.begin_frame(dt);
        let action = calendar_view::draw(&mut ui, &mut state, &store, &config);
        ui.end_frame();
        if platform.opaque() {
            ui.canvas.flatten(theme.flyout_bg().fade(1.0));
        }
        platform.present(id, &ui.canvas)?;

        if let Some(action) = action {
            match action {
                CalendarAction::AddEvent(quick) => {
                    let now = Local::now().naive_local();
                    store.add_from_quick_add(&quick, now, config.calendar.default_reminder_min);
                    state.set_quick(String::new());
                    state.status = Some("Saved".to_string());
                }
                CalendarAction::AddReminder(text) => {
                    store.add_reminder(text, None, config.calendar.default_reminder_min);
                    state.set_quick(String::new());
                }
                CalendarAction::SelectDay(day) => {
                    state.selected = day;
                    if day.month() != state.month.month() {
                        state.month = chrono::NaiveDate::from_ymd_opt(day.year(), day.month(), 1)
                            .unwrap_or(day);
                    }
                }
                CalendarAction::PrevMonth => {
                    state.month = shift_month(state.month, -1);
                }
                CalendarAction::NextMonth => {
                    state.month = shift_month(state.month, 1);
                }
                CalendarAction::Today => {
                    state.today = Local::now().date_naive();
                    state.selected = state.today;
                }
                CalendarAction::ToggleDone(id) => store.toggle_done(id),
                CalendarAction::ToggleReminder(id) => store.complete_reminder(id),
                CalendarAction::RemoveEvent(id) => {
                    store.remove_event(id);
                }
                CalendarAction::ToggleView | CalendarAction::Close => running = false,
            }
        }

        if last_save.elapsed().as_secs() > 2 {
            last_save = Instant::now();
            if store.is_dirty() {
                if let Err(err) = store.save() {
                    eprintln!("vetro-calendar: cannot save: {err}");
                }
            }
        }

        let timeout = if ui.hover.is_some() || ui.pressed.is_some() {
            platform::FRAME
        } else {
            platform::IDLE_TICK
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
                PlatformEvent::Scroll { dy, .. } => {
                    let delta = if dy > 0.0 { -1 } else { 1 };
                    state.agenda_scroll = (state.agenda_scroll as i32 + delta).max(0) as u32;
                }
                PlatformEvent::Configure { width, height, .. } => {
                    ui.canvas.resize(width.max(1.0), height.max(1.0), scale)?;
                }
                PlatformEvent::Key { key, .. } => {
                    use vetro_core::keys::sym;
                    if key.pressed && (key.keysym == sym::RETURN || key.keysym == sym::KP_ENTER) {
                        if let Some(quick) = state.quick_preview.clone() {
                            if quick.start.is_some() {
                                let now = Local::now().naive_local();
                                store.add_from_quick_add(
                                    &quick,
                                    now,
                                    config.calendar.default_reminder_min,
                                );
                                state.set_quick(String::new());
                            } else if !quick.title.trim().is_empty() {
                                let text = quick.title.clone();
                                store.add_reminder(text, None, config.calendar.default_reminder_min);
                                state.set_quick(String::new());
                            }
                        }
                        continue;
                    }
                    if key.pressed && key.keysym == sym::BACKSPACE {
                        let mut text = state.quick.clone();
                        text.pop();
                        state.set_quick(text);
                        continue;
                    }
                    if key.pressed {
                        if let Some(c) = key.text {
                            if !key.ctrl && !key.alt {
                                let mut text = state.quick.clone();
                                text.push(c);
                                state.set_quick(text);
                                continue;
                            }
                        }
                    }
                    if let Some(action) = calendar_view::handle_key(&mut state, key) {
                        if matches!(action, CalendarAction::Close) {
                            running = false;
                        }
                    }
                }
                PlatformEvent::CloseRequest { .. } | PlatformEvent::Disconnected => running = false,
                _ => {}
            }
        }
    }
    store.save_if_dirty();
    platform.destroy_surface(id);
    Ok(())
}

fn shift_month(date: chrono::NaiveDate, delta: i32) -> chrono::NaiveDate {
    let mut month = date.month() as i32 + delta;
    let mut year = date.year();
    while month < 1 {
        month += 12;
        year -= 1;
    }
    while month > 12 {
        month -= 12;
        year += 1;
    }
    chrono::NaiveDate::from_ymd_opt(year, month as u32, 1).unwrap_or(date)
}
