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
use vetro_calendar::store::CalendarStore;
use vetro_core::config::Config;
use vetro_core::i18n::Lang;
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
    pub lang: Lang,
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
            lang: cfg.lang(),
        }
    }

    pub fn set_quick(&mut self, text: String) {
        self.quick = text.chars().take(256).collect();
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

/// First cell of the 6×7 grid.
fn grid_start(month: NaiveDate, week_monday: bool) -> NaiveDate {
    let weekday = if week_monday {
        month.weekday().num_days_from_monday()
    } else {
        month.weekday().num_days_from_sunday()
    };
    month - Duration::days(weekday as i64)
}

fn weekday_headers(week_monday: bool, lang: Lang) -> [&'static str; 7] {
    match (week_monday, lang) {
        (true, Lang::It) => ["L", "M", "M", "G", "V", "S", "D"],
        (false, Lang::It) => ["D", "L", "M", "M", "G", "V", "S"],
        (true, Lang::En) => ["M", "T", "W", "T", "F", "S", "S"],
        (false, Lang::En) => ["S", "M", "T", "W", "T", "F", "S"],
    }
}

/// Keep the displayed month on the selected day, so arrowing across a
/// month boundary moves the grid with the selection.
fn sync_month(state: &mut CalendarState) {
    state.month = NaiveDate::from_ymd_opt(state.selected.year(), state.selected.month(), 1)
        .unwrap_or(state.selected);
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
            sync_month(state);
            state.agenda_scroll = 0;
            Some(CalendarAction::SelectDay(state.selected))
        }
        sym::RIGHT => {
            state.selected += Duration::days(1);
            sync_month(state);
            state.agenda_scroll = 0;
            Some(CalendarAction::SelectDay(state.selected))
        }
        sym::UP => {
            state.selected -= Duration::days(7);
            sync_month(state);
            state.agenda_scroll = 0;
            Some(CalendarAction::SelectDay(state.selected))
        }
        sym::DOWN => {
            state.selected += Duration::days(7);
            sync_month(state);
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
    ui.block(bounds);
    let mut action = None;
    state.lang = cfg.lang();
    let lang = state.lang;

    let wide = bounds.w >= 700.0;
    let padded = if wide {
        bounds.inset(16.0)
    } else {
        Rect::new(16.0, 16.0, bounds.w - 32.0, bounds.h - 16.0)
    };

    // Header: month, navigation, today.
    let header = Rect::new(padded.x, padded.y, padded.w, 32.0);
    let title = format!(
        "{} {}",
        month_name_lang(state.month.month(), lang),
        state.month.year()
    );
    ui.canvas.text_in(header, &title, 15.0, theme.text);

    let nav = Rect::new(header.right() - 132.0, header.y, 132.0, 32.0);
    let today_btn = Rect::new(nav.x, nav.y + 2.0, 56.0, 28.0);
    if ui.is_hovered(0x4341_0001) {
        ui.canvas
            .fill_round(today_btn, theme.radius, theme.surface_hover);
    }
    ui.canvas
        .text_centered(today_btn, tr(lang, "shell.today"), 12.0, theme.accent);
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
            // Emit only: the shell shifts the month on Prev/NextMonth, so
            // mutating it here as well jumped two months per click.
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
    let headers = weekday_headers(state.week_monday, lang);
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

    // Reserve room for the hint line inside the bounds, under the field.
    let quick_height = 40.0;
    let hint_height = 16.0;
    let quick = Rect::new(
        agenda_left,
        padded.bottom() - hint_height - quick_height,
        agenda_width,
        quick_height,
    );
    let hint = Rect::new(quick.x, quick.bottom() + 2.0, quick.w, 14.0);

    draw_agenda(
        ui,
        state,
        store,
        Rect::new(agenda_left, agenda_top, agenda_width, quick.y - agenda_top - 8.0),
        lang,
        &mut action,
    );

    widgets::search_box(
        ui,
        0x4341_0010,
        quick,
        &state.quick,
        match lang {
            Lang::It => "Aggiungi: domani 15:30 dentista 45m",
            Lang::En => "Add: tomorrow 15:30 dentist 45m",
        },
    );
    if let Some(preview) = &state.quick_preview {
        let text = preview.describe();
        let shown = ui.canvas.ellipsize(&text, 11.0, hint.w);
        ui.canvas
            .text_in(hint, &shown, 11.0, theme.text_secondary);
    } else if let Some(status) = &state.status {
        let shown = ui.canvas.ellipsize(status, 11.0, hint.w);
        ui.canvas.text_in(hint, &shown, 11.0, theme.success);
    }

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
    lang: Lang,
    action: &mut Option<CalendarAction>,
) {
    let theme = ui.theme.clone();
    if bounds.h < 40.0 {
        return;
    }
    let occurrences = store.occurrences_on(state.selected);
    let heading = format!(
        "{} {} {}",
        weekday_name_lang(state.selected.weekday(), lang),
        state.selected.day(),
        month_name_lang(state.selected.month(), lang)
    );
    ui.canvas.text_in(
        Rect::new(bounds.x, bounds.y, bounds.w, 20.0),
        &heading,
        12.5,
        theme.text,
    );
    ui.canvas.text_right(
        Rect::new(bounds.x, bounds.y, bounds.w, 20.0),
        &format!("{} {}", occurrences.len(), tr(lang, "shell.events")),
        11.0,
        theme.text_secondary,
    );

    let list_top = bounds.y + 24.0;
    let row_height = 38.0;
    // Reserve the reminder block at the bottom first (capped to what fits
    // while leaving room for at least one agenda row), so agenda rows are
    // never drawn underneath it.
    let reminders = store.pending_reminders();
    let mut reminder_rows = reminders.len().min(2);
    while reminder_rows > 0
        && bounds.bottom() - (22.0 + reminder_rows as f32 * 26.0) < list_top + row_height
    {
        reminder_rows -= 1;
    }
    let agenda_bottom = if reminder_rows > 0 {
        bounds.bottom() - (22.0 + reminder_rows as f32 * 26.0)
    } else {
        bounds.bottom()
    };
    let available = ((agenda_bottom - list_top) / row_height).floor().max(0.0) as usize;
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
            match lang {
                Lang::It => "Tutto il giorno".to_string(),
                Lang::En => "All day".to_string(),
            }
        } else {
            occurrence.start.format("%H:%M").to_string()
        };
        // "Tutto il giorno" needs a wider column than "15:30".
        let title_x = if occurrence.all_day { 108.0 } else { 72.0 };
        ui.canvas.text_in(
            Rect::new(rect.x + 10.0, rect.y, title_x - 14.0, rect.h),
            &time,
            11.5,
            theme.text_secondary,
        );
        let title = ui
            .canvas
            .ellipsize(&occurrence.title, 12.5, rect.w - title_x - 26.0);
        let title_color = if occurrence.done {
            theme.text_disabled
        } else {
            theme.text
        };
        ui.canvas.text_in(
            Rect::new(rect.x + title_x, rect.y, rect.w - title_x - 26.0, rect.h),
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
            tr(lang, "shell.nothing"),
            11.5,
            theme.text_disabled,
        );
    }

    // Pending reminders, so the calendar doubles as a to-do list. The space
    // was reserved above, so this never overlaps the agenda rows.
    if reminder_rows > 0 {
        let reminder_top = bounds.bottom() - reminder_rows as f32 * 26.0;
        ui.canvas.text_in(
            Rect::new(bounds.x, reminder_top - 20.0, bounds.w, 16.0),
            tr(lang, "shell.reminders"),
            11.0,
            theme.text_secondary,
        );
        for (index, reminder) in reminders.iter().take(reminder_rows).enumerate() {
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
    month_name_lang(month, Lang::En)
}

pub fn month_name_lang(month: u32, lang: Lang) -> &'static str {
    match (lang, month) {
        (Lang::It, 1) => "Gennaio",
        (Lang::It, 2) => "Febbraio",
        (Lang::It, 3) => "Marzo",
        (Lang::It, 4) => "Aprile",
        (Lang::It, 5) => "Maggio",
        (Lang::It, 6) => "Giugno",
        (Lang::It, 7) => "Luglio",
        (Lang::It, 8) => "Agosto",
        (Lang::It, 9) => "Settembre",
        (Lang::It, 10) => "Ottobre",
        (Lang::It, 11) => "Novembre",
        (Lang::It, _) => "Dicembre",
        (Lang::En, 1) => "January",
        (Lang::En, 2) => "February",
        (Lang::En, 3) => "March",
        (Lang::En, 4) => "April",
        (Lang::En, 5) => "May",
        (Lang::En, 6) => "June",
        (Lang::En, 7) => "July",
        (Lang::En, 8) => "August",
        (Lang::En, 9) => "September",
        (Lang::En, 10) => "October",
        (Lang::En, 11) => "November",
        (Lang::En, _) => "December",
    }
}

pub fn weekday_name(day: Weekday) -> &'static str {
    weekday_name_lang(day, Lang::En)
}

pub fn weekday_name_lang(day: Weekday, lang: Lang) -> &'static str {
    match (lang, day) {
        (Lang::It, Weekday::Mon) => "Lunedì",
        (Lang::It, Weekday::Tue) => "Martedì",
        (Lang::It, Weekday::Wed) => "Mercoledì",
        (Lang::It, Weekday::Thu) => "Giovedì",
        (Lang::It, Weekday::Fri) => "Venerdì",
        (Lang::It, Weekday::Sat) => "Sabato",
        (Lang::It, Weekday::Sun) => "Domenica",
        (Lang::En, Weekday::Mon) => "Monday",
        (Lang::En, Weekday::Tue) => "Tuesday",
        (Lang::En, Weekday::Wed) => "Wednesday",
        (Lang::En, Weekday::Thu) => "Thursday",
        (Lang::En, Weekday::Fri) => "Friday",
        (Lang::En, Weekday::Sat) => "Saturday",
        (Lang::En, Weekday::Sun) => "Sunday",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_keep_month_synced_to_selected() {
        let cfg = Config::default();
        let today = NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
        let mut state = CalendarState::new(today, &cfg);
        let key = vetro_core::KeyPress {
            keysym: vetro_core::keys::sym::RIGHT,
            pressed: true,
            ..Default::default()
        };
        handle_key(&mut state, key);
        assert_eq!(state.selected, NaiveDate::from_ymd_opt(2026, 2, 1).unwrap());
        assert_eq!(state.month, NaiveDate::from_ymd_opt(2026, 2, 1).unwrap());
    }

    #[test]
    fn italian_names() {
        assert_eq!(month_name_lang(1, Lang::It), "Gennaio");
        assert_eq!(weekday_name_lang(Weekday::Mon, Lang::It), "Lunedì");
        assert_eq!(month_name_lang(1, Lang::En), "January");
    }
}
