//! Month grid, agenda and quick-add box.
//!
//! Deliberately keyboard-first: the month grid, the day agenda and the input box
//! are all reachable without the mouse, and the input box accepts a sentence
//! (`domani 15:30 dentista 45m`) with a live parse preview underneath. That is
//! the part the Windows calendar makes you click through three dialogs for.

use crate::canvas::Rect;
use crate::icons::{self, Icon};
use crate::widgets::{self, Cursor, Ui};
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use vetro_calendar::nlp::{parse_quick_add, QuickAdd};
use vetro_calendar::recur::last_day_of_month;
use vetro_calendar::store::CalendarStore;
use vetro_core::config::Config;
use vetro_core::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarView {
    Month,
    Agenda,
}

pub struct CalendarState {
    pub view: CalendarView,
    /// First day of the displayed month.
    pub month: NaiveDate,
    pub selected: NaiveDate,
    pub today: NaiveDate,
    pub quick: String,
    pub quick_preview: Option<QuickAdd>,
    pub reminder_lead: u32,
    pub week_monday: bool,
    pub show_week_numbers: bool,
    pub agenda_scroll: u32,
    pub status: Option<String>,
}

impl CalendarState {
    pub fn new(today: NaiveDate, cfg: &Config) -> CalendarState {
        CalendarState {
            view: CalendarView::Month,
            month: NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today),
            selected: today,
            today,
            quick: String::new(),
            quick_preview: None,
            reminder_lead: cfg.calendar.default_reminder_min,
            week_monday: cfg.calendar.week_starts_monday,
            show_week_numbers: cfg.calendar.show_week_numbers,
            agenda_scroll: 0,
            status: None,
        }
    }

    pub fn set_quick(&mut self, text: String) {
        self.quick = text;
        let now = chrono::Local::now().naive_local();
        let parsed = parse_quick_add(&self.quick, now);
        self.quick_preview = if parsed.is_empty() { None } else { Some(parsed) };
    }
}

pub enum CalendarAction {
    AddEvent(QuickAdd),
    AddReminder(String),
    SelectDay(NaiveDate),
    PrevMonth,
    NextMonth,
    Today,
    ToggleView,
    ToggleDone(u64),
    ToggleReminder(u64),
    RemoveEvent(u64),
    Close,
}

fn add_months(date: NaiveDate, delta: i32) -> NaiveDate {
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
    let day = date.day().min(last_day_of_month(year, month as u32));
    NaiveDate::from_ymd_opt(year, month as u32, day).unwrap_or(date)
}

/// First cell of the 6×7 grid.
fn grid_start(month: NaiveDate, week_monday: bool) -> NaiveDate {
    let weekday = if week_monday {
        month.weekday().num_days_from_monday()
    } else {
        month.weekday().num_days_from_sunday()
    };
    month - Duration::days(weekday as i64)
}

fn weekday_headers(week_monday: bool) -> [&'static str; 7] {
    if week_monday {
        ["M", "T", "W", "T", "F", "S", "S"]
    } else {
        ["S", "M", "T", "W", "T", "F", "S"]
    }
}

pub fn handle_key(state: &mut CalendarState, key: vetro_core::KeyPress) -> Option<CalendarAction> {
    use vetro_core::keys::sym;
    if !key.pressed {
        return None;
    }
    match key.keysym {
        sym::ESCAPE => Some(CalendarAction::Close),
        sym::LEFT => {
            state.selected -= Duration::days(1);
            state.agenda_scroll = 0;
            Some(CalendarAction::SelectDay(state.selected))
        }
        sym::RIGHT => {
            state.selected += Duration::days(1);
            state.agenda_scroll = 0;
            Some(CalendarAction::SelectDay(state.selected))
        }
        sym::UP => {
            state.selected -= Duration::days(7);
            state.agenda_scroll = 0;
            Some(CalendarAction::SelectDay(state.selected))
        }
        sym::DOWN => {
            state.selected += Duration::days(7);
            state.agenda_scroll = 0;
            Some(CalendarAction::SelectDay(state.selected))
        }
        _ => match key.text {
            Some('t') | Some('T') if !key.ctrl => {
                state.selected = state.today;
                state.month = NaiveDate::from_ymd_opt(state.today.year(), state.today.month(), 1)
                    .unwrap_or(state.today);
                None
            }
            Some('v') | Some('V') => {
                state.view = match state.view {
                    CalendarView::Month => CalendarView::Agenda,
                    CalendarView::Agenda => CalendarView::Month,
                };
                None
            }
            Some('/') => None,
            _ => None,
        },
    }
}

pub fn draw(
    ui: &mut Ui,
    state: &mut CalendarState,
    store: &CalendarStore,
    cfg: &Config,
) -> Option<CalendarAction> {
    let theme = ui.theme.clone();
    let bounds = ui.canvas.bounds();
    ui.canvas.clear(theme.flyout_bg());
    let mut action = None;

    let wide = bounds.w >= 700.0;
    let padded = if wide {
        bounds.inset(16.0)
    } else {
        Rect::new(16.0, 16.0, bounds.w - 32.0, bounds.h - 16.0)
    };

    // Header: month, navigation, today.
    let header = Rect::new(padded.x, padded.y, padded.w, 32.0);
    let title = format!("{} {}", month_name(state.month.month()), state.month.year());
    ui.canvas.text_in(header, &title, 15.0, theme.text);

    let nav = Rect::new(header.right() - 132.0, header.y, 132.0, 32.0);
    let today_btn = Rect::new(nav.x, nav.y + 2.0, 56.0, 28.0);
    if ui.is_hovered(0x4341_0001) {
        ui.canvas
            .fill_round(today_btn, theme.radius, theme.surface_hover);
    }
    ui.canvas.text_centered(today_btn, "Today", 12.0, theme.accent);
    ui.hit(0x4341_0001, today_btn, Cursor::Pointer);
    if ui.is_clicked(0x4341_0001) {
        state.selected = state.today;
        state.month = NaiveDate::from_ymd_opt(state.today.year(), state.today.month(), 1)
            .unwrap_or(state.today);
        action = Some(CalendarAction::Today);
    }

    let prev = Rect::new(nav.x + 62.0, nav.y + 2.0, 30.0, 28.0);
    let next = Rect::new(nav.x + 96.0, nav.y + 2.0, 30.0, 28.0);
    for (id, rect, icon, delta) in [
        (0x4341_0002u64, prev, Icon::ChevronLeft, -1),
        (0x4341_0003u64, next, Icon::ChevronRight, 1),
    ] {
        if ui.is_hovered(id) {
            ui.canvas.fill_round(rect, theme.radius, theme.surface_hover);
        }
        if let Some(box_) = rect.square_centered(14.0) {
            icons::draw(&mut ui.canvas, icon, box_, theme.text_secondary);
        }
        ui.hit(id, rect, Cursor::Pointer);
        if ui.is_clicked(id) {
            state.month = add_months(state.month, delta);
            action = Some(if delta < 0 {
                CalendarAction::PrevMonth
            } else {
                CalendarAction::NextMonth
            });
        }
    }

    // Grid.
    let grid_top = header.bottom() + 10.0;
    let grid_width = if wide { padded.w * 0.52 } else { padded.w };
    let cell_w = grid_width / 7.0;
    let cell_h = if wide { 46.0 } else { 44.0 };
    let headers = weekday_headers(state.week_monday);
    for (column, label) in headers.iter().enumerate() {
        let rect = Rect::new(
            padded.x + column as f32 * cell_w,
            grid_top,
            cell_w,
            16.0,
        );
        ui.canvas
            .text_centered(rect, label, 10.5, theme.text_secondary);
    }

    let first = grid_start(state.month, state.week_monday);
    for row in 0..6u32 {
        for column in 0..7u32 {
            let day = first + Duration::days((row * 7 + column) as i64);
            let rect = Rect::new(
                padded.x + column as f32 * cell_w,
                grid_top + 18.0 + row as f32 * cell_h,
                cell_w,
                cell_h - 2.0,
            );
            draw_day_cell(ui, state, store, day, rect, &mut action);
        }
    }

    // Agenda.
    let agenda_left = if wide {
        padded.x + grid_width + 16.0
    } else {
        padded.x
    };
    let agenda_top = if wide {
        grid_top
    } else {
        grid_top + 18.0 + 6.0 * cell_h + 10.0
    };
    let agenda_width = if wide {
        padded.right() - agenda_left
    } else {
        padded.w
    };

    let quick_height = 40.0;
    let quick = Rect::new(
        agenda_left,
        padded.bottom() - quick_height,
        agenda_width,
        quick_height,
    );
    let hint = Rect::new(quick.x, quick.bottom() + 2.0, quick.w, 14.0);

    draw_agenda(
        ui,
        state,
        store,
        Rect::new(agenda_left, agenda_top, agenda_width, quick.y - agenda_top - 8.0),
        &mut action,
    );

    widgets::search_box(
        ui,
        0x4341_0010,
        quick,
        &state.quick,
        "Add: domani 15:30 dentista 45m",
    );
    if let Some(preview) = &state.quick_preview {
        let text = preview.describe();
        ui.canvas
            .text_in(hint, &text, 11.0, theme.text_secondary);
    } else if let Some(status) = &state.status {
        ui.canvas.text_in(hint, status, 11.0, theme.success);
    }

    let _ = cfg;
    action
}

fn draw_day_cell(
    ui: &mut Ui,
    state: &CalendarState,
    store: &CalendarStore,
    day: NaiveDate,
    rect: Rect,
    action: &mut Option<CalendarAction>,
) {
    let theme = ui.theme.clone();
    let id = 0x4341_1000 + day.num_days_from_ce() as u64;
    let in_month = day.month() == state.month.month();
    let is_today = day == state.today;
    let is_selected = day == state.selected;

    if is_selected || ui.is_hovered(id) {
        ui.canvas.fill_round(
            rect,
            theme.radius,
            if is_selected {
                theme.surface_hover
            } else {
                theme.surface_alt.fade(0.6)
            },
        );
    }
    if is_today {
        ui.canvas
            .ring(rect.center_x(), rect.y + 15.0, 12.0, 1.4, theme.accent);
    }

    let color = if !in_month {
        theme.text_disabled
    } else if is_today {
        theme.accent
    } else {
        theme.text
    };
    ui.canvas.text_centered(
        Rect::new(rect.x, rect.y + 2.0, rect.w, 24.0),
        &day.day().to_string(),
        12.0,
        color,
    );

    // Density heat: a bar per event, capped at four, so a busy day is obvious
    // at a glance without opening it.
    let occurrences = store.occurrences_on(day);
    let shown = occurrences.len().min(4);
    if shown > 0 {
        let bar_width = 4.0;
        let gap = 2.0;
        let total = shown as f32 * (bar_width + gap) - gap;
        let mut x = rect.center_x() - total / 2.0;
        for occurrence in occurrences.iter().take(shown) {
            let color = if occurrence.done {
                theme.text_disabled
            } else {
                vetro_core::theme::Rgba::from_hex(&occurrence.color).unwrap_or(theme.accent)
            };
            let height = 6.0 + occurrence.priority as f32 * 2.0;
            ui.canvas.fill_round(
                Rect::new(x, rect.bottom() - height - 4.0, bar_width, height),
                1.5,
                color,
            );
            x += bar_width + gap;
        }
    }

    ui.hit(id, rect, Cursor::Pointer);
    if ui.is_clicked(id) {
        *action = Some(CalendarAction::SelectDay(day));
    }
}

fn draw_agenda(
    ui: &mut Ui,
    state: &mut CalendarState,
    store: &CalendarStore,
    bounds: Rect,
    action: &mut Option<CalendarAction>,
) {
    let theme = ui.theme.clone();
    if bounds.h < 40.0 {
        return;
    }
    let heading = format!(
        "{} {} {}",
        weekday_name(state.selected.weekday()),
        state.selected.day(),
        month_name(state.selected.month())
    );
    ui.canvas.text_in(
        Rect::new(bounds.x, bounds.y, bounds.w, 20.0),
        &heading,
        12.5,
        theme.text,
    );
    ui.canvas.text_right(
        Rect::new(bounds.x, bounds.y, bounds.w, 20.0),
        &format!("{} events", store.occurrences_on(state.selected).len()),
        11.0,
        theme.text_secondary,
    );

    let list_top = bounds.y + 24.0;
    let row_height = 38.0;
    let available = ((bounds.bottom() - list_top) / row_height).floor().max(0.0) as usize;
    let occurrences = store.occurrences_on(state.selected);
    let start = (state.agenda_scroll as usize).min(occurrences.len().saturating_sub(1));
    for (offset, occurrence) in occurrences.iter().skip(start).take(available).enumerate() {
        let index = start + offset;
        let rect = Rect::new(
            bounds.x,
            list_top + offset as f32 * row_height,
            bounds.w,
            row_height - 4.0,
        );
        let id = 0x4341_2000 + index as u64;
        if ui.is_hovered(id) {
            ui.canvas.fill_round(rect, theme.radius, theme.surface_alt);
        }
        // Colour bar.
        ui.canvas.fill_round(
            Rect::new(rect.x, rect.y + 4.0, 3.0, rect.h - 8.0),
            1.5,
            vetro_core::theme::Rgba::from_hex(&occurrence.color).unwrap_or(theme.accent),
        );
        let time = if occurrence.all_day {
            "All day".to_string()
        } else {
            occurrence.start.format("%H:%M").to_string()
        };
        ui.canvas.text_in(
            Rect::new(rect.x + 10.0, rect.y, 58.0, rect.h),
            &time,
            11.5,
            theme.text_secondary,
        );
        let title = ui
            .canvas
            .ellipsize(&occurrence.title, 12.5, rect.w - 90.0);
        let title_color = if occurrence.done {
            theme.text_disabled
        } else {
            theme.text
        };
        ui.canvas.text_in(
            Rect::new(rect.x + 72.0, rect.y, rect.w - 90.0, rect.h),
            &title,
            12.5,
            title_color,
        );
        let check = Rect::new(rect.right() - 22.0, rect.y + 6.0, 18.0, 18.0);
        if occurrence.done {
            icons::draw(&mut ui.canvas, Icon::Check, check, theme.success);
        } else if ui.is_hovered(id) {
            ui.canvas
                .stroke_round(check, 4.0, 1.0, theme.stroke_strong);
        }
        ui.hit(id, rect, Cursor::Pointer);
        if ui.is_clicked(id) {
            *action = Some(CalendarAction::ToggleDone(occurrence.event_id));
        }
    }

    if occurrences.is_empty() {
        ui.canvas.text_in(
            Rect::new(bounds.x, list_top, bounds.w, 20.0),
            tr(state_lang(), "shell.nothing"),
            11.5,
            theme.text_disabled,
        );
    }

    // Pending reminders, so the calendar doubles as a to-do list.
    let reminders = store.pending_reminders();
    let reminder_top = bounds.bottom() - (reminders.len().min(2) as f32 * 26.0) - 22.0;
    if reminder_top > list_top + 30.0 && !reminders.is_empty() {
        ui.canvas.text_in(
            Rect::new(bounds.x, reminder_top - 18.0, bounds.w, 16.0),
            tr(state_lang(), "shell.reminders"),
            11.0,
            theme.text_secondary,
        );
        for (index, reminder) in reminders.iter().take(2).enumerate() {
            let rect = Rect::new(
                bounds.x,
                reminder_top + index as f32 * 26.0,
                bounds.w,
                24.0,
            );
            let id = 0x4341_3000 + index as u64;
            if ui.is_hovered(id) {
                ui.canvas.fill_round(rect, 4.0, theme.surface_alt);
            }
            let box_ = Rect::new(rect.x + 2.0, rect.y + 5.0, 14.0, 14.0);
            ui.canvas
                .stroke_round(box_, 3.0, 1.2, theme.stroke_strong);
            let text = ui.canvas.ellipsize(&reminder.text, 11.5, rect.w - 28.0);
            ui.canvas
                .text_in(Rect::new(rect.x + 22.0, rect.y, rect.w - 24.0, rect.h), &text, 11.5, theme.text);
            ui.hit(id, rect, Cursor::Pointer);
            if ui.is_clicked(id) {
                *action = Some(CalendarAction::ToggleReminder(reminder.id));
            }
        }
    }
}

pub fn month_name(month: u32) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        _ => "December",
    }
}

/// The calendar view keeps its own language so the shell can switch it without
/// threading a `Lang` through every call.
fn state_lang() -> vetro_core::Lang {
    vetro_core::Lang::resolve("")
}

pub fn weekday_name(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}
