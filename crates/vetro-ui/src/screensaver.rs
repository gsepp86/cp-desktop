//! Full screen screensaver: a big clock, a date, and nothing to burn CPU on.
//!
//! Drawn once and re-drawn only when the minute changes, unless a fade is
//! running. The binary exits on the first key press or pointer move.

use crate::canvas::{Canvas, Rect};
use crate::widgets::Ui;
use chrono::{Datelike, NaiveDateTime, Timelike};
use vetro_core::config::ScreensaverStyle;
use vetro_core::i18n::{tr, Lang};
use vetro_core::theme::Rgba;

pub struct SaverState {
    pub style: ScreensaverStyle,
    pub show_date: bool,
    /// 0..1 fade-in progress.
    pub fade: f32,
    pub lang: Lang,
}

impl Default for SaverState {
    fn default() -> Self {
        SaverState {
            style: ScreensaverStyle::Clock,
            show_date: true,
            fade: 0.0,
            lang: Lang::En,
        }
    }
}

pub fn draw(ui: &mut Ui, now: NaiveDateTime, state: &SaverState) {
    let fade = state.fade.clamp(0.0, 1.0);
    let bounds = ui.canvas.bounds();
    match state.style {
        ScreensaverStyle::Blank => {
            ui.canvas.clear(Rgba::BLACK);
            return;
        }
        ScreensaverStyle::Gradient => {
            let top = Rgba::rgb(0x10, 0x14, 0x1c);
            let bottom = Rgba::rgb(0x2a, 0x1c, 0x3a);
            ui.canvas.gradient_round(bounds, 0.0, top, bottom);
            return;
        }
        ScreensaverStyle::Clock => {}
    }

    // Mica-ish wallpaper: a vertical gradient plus a soft accent glow.
    let top = Rgba::rgb(0x12, 0x16, 0x1f);
    let bottom = Rgba::rgb(0x1d, 0x24, 0x33);
    ui.canvas.gradient_round(bounds, 0.0, top, bottom);
    let accent = ui.theme.accent;
    for step in 0..12 {
        let radius = bounds.w.min(bounds.h) * (0.22 + step as f32 * 0.02);
        ui.canvas.circle(
            bounds.center_x(),
            bounds.center_y() - bounds.h * 0.06,
            radius,
            accent.with_alpha(((1.0 - step as f32 / 12.0) * 5.0) as u8),
        );
    }

    let time = format!("{:02}:{:02}", now.hour(), now.minute());
    let clock = Rect::new(
        bounds.x,
        bounds.center_y() - bounds.h * 0.16,
        bounds.w,
        bounds.h * 0.24,
    );
    ui.canvas.text_centered(
        clock,
        &time,
        (bounds.h * 0.16).min(180.0),
        Rgba::WHITE.fade(0.94 * fade.max(0.15)),
    );

    if state.show_date {
        let date = format!(
            "{} {} {}",
            tr(state.lang, weekday_key(now.weekday())),
            now.day(),
            tr(state.lang, month_key(now.month()))
        );
        ui.canvas.text_centered(
            Rect::new(bounds.x, clock.bottom() + 8.0, bounds.w, 32.0),
            &date,
            20.0,
            Rgba::WHITE.fade(0.7 * fade.max(0.15)),
        );
    }
}

/// A dim overlay for the power ladder's "dim" step: cheap, and it keeps the
/// screen readable instead of blanking it.
pub fn draw_dim(ui: &mut Ui, level: f32) {
    let bounds = ui.canvas.bounds();
    ui.canvas
        .fill_rect(bounds, Canvas::dim_layer(level.clamp(0.0, 0.95)));
}

pub fn weekday_key(day: chrono::Weekday) -> &'static str {
    use chrono::Weekday;
    match day {
        Weekday::Mon => "day.mon",
        Weekday::Tue => "day.tue",
        Weekday::Wed => "day.wed",
        Weekday::Thu => "day.thu",
        Weekday::Fri => "day.fri",
        Weekday::Sat => "day.sat",
        Weekday::Sun => "day.sun",
    }
}

pub fn month_key(month: u32) -> &'static str {
    match month {
        1 => "month.1",
        2 => "month.2",
        3 => "month.3",
        4 => "month.4",
        5 => "month.5",
        6 => "month.6",
        7 => "month.7",
        8 => "month.8",
        9 => "month.9",
        10 => "month.10",
        11 => "month.11",
        _ => "month.12",
    }
}
