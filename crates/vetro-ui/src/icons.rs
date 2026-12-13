//! Fluent-style icon glyphs, drawn as vector shapes on a 24 unit grid.
//!
//! Drawing them instead of shipping SVGs keeps the binary self-contained and
//! makes every glyph follow the theme colour (and the accent colour) exactly.

use crate::canvas::{Canvas, Rect};
use std::sync::atomic::{AtomicU8, Ordering};
use vetro_core::config::IconStyle;
use vetro_core::theme::Rgba;

/// Glyph weight, set once per frame by the shell from the settings.
static STYLE: AtomicU8 = AtomicU8::new(0);

pub fn set_style(style: IconStyle) {
    let value = match style {
        IconStyle::Fluent => 0,
        IconStyle::Outline => 1,
        IconStyle::Filled => 2,
    };
    STYLE.store(value, Ordering::Relaxed);
}

fn weight() -> f32 {
    match STYLE.load(Ordering::Relaxed) {
        1 => 0.7,
        2 => 1.35,
        _ => 1.0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Icon {
    Start,
    Search,
    Settings,
    Power,
    Wifi,
    WifiOff,
    Volume,
    VolumeMute,
    Battery(f32),
    BatteryCharging(f32),
    Calendar,
    Clock,
    Grid,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    Bell,
    Alarm,
    Plus,
    Check,
    Close,
    Sun,
    Moon,
    Lock,
    User,
    Folder,
    Globe,
    Monitor,
    Bluetooth,
    Plane,
    ArrowLeft,
    ArrowRight,
    Pin,
    Edit,
    Trash,
    TaskView,
    /// The assistant: four sparkles, no microphone needed.
    Assistant,
}

/// Draw `icon` inside `rect` using `color` (and `accent` where a glyph has two
/// tones, such as the Start logo).
pub fn draw(canvas: &mut Canvas, icon: Icon, rect: Rect, color: Rgba) {
    draw_with(canvas, icon, rect, color, color);
}

pub fn draw_with(canvas: &mut Canvas, icon: Icon, rect: Rect, color: Rgba, accent: Rgba) {
    let size = rect.w.min(rect.h);
    if size <= 1.0 {
        return;
    }
    let u = size / 24.0;
    let ox = rect.center_x() - size / 2.0;
    let oy = rect.center_y() - size / 2.0;
    // Grid helper: 24x24 units to logical pixels.
    let gx = |v: f32| ox + v * u;
    let gy = |v: f32| oy + v * u;
    let gr = |v: f32| v * u;
    let stroke = ((size / 14.0).clamp(1.1, 2.4) * weight()).max(0.6);

    match icon {
        Icon::Start => {
            // The Windows 11 logo: four squares with a 1 unit gutter.
            let cell = 9.5;
            for (col, row) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let x = gx(2.5 + col * (cell + 0.5));
                let y = gy(2.5 + row * (cell + 0.5));
                canvas.fill_round(
                    Rect::new(x, y, gr(cell), gr(cell)),
                    gr(1.2),
                    accent,
                );
            }
        }
        Icon::Search => {
            canvas.ring(gx(10.5), gy(10.5), gr(6.0), stroke, color);
            canvas.line(gx(15.0), gy(15.0), gx(20.0), gy(20.0), stroke, color);
        }
        Icon::Settings => {
            for i in 0..8 {
                let angle = std::f32::consts::PI / 4.0 * i as f32;
                let (sin, cos) = angle.sin_cos();
                let x = gx(12.0) + cos * gr(8.2);
                let y = gy(12.0) + sin * gr(8.2);
                canvas.fill_round(
                    Rect::new(x - gr(1.1), y - gr(1.1), gr(2.2), gr(2.2)),
                    gr(0.6),
                    color,
                );
            }
            canvas.ring(gx(12.0), gy(12.0), gr(6.4), gr(2.6), color);
            canvas.ring(gx(12.0), gy(12.0), gr(2.4), gr(1.4), color);
        }
        Icon::Power => {
            arc(canvas, gx(12.0), gy(13.0), gr(6.6), 0.6, 5.7, stroke, color);
            canvas.line(gx(12.0), gy(4.5), gx(12.0), gy(11.0), stroke, color);
        }
        Icon::Wifi => {
            for (radius, from, to) in [(3.2, 3.5, 5.9), (6.4, 3.6, 5.8), (9.6, 3.7, 5.7)] {
                arc(canvas, gx(12.0), gy(17.5), gr(radius), from, to, stroke, color);
            }
            canvas.circle(gx(12.0), gy(17.8), gr(1.1), color);
        }
        Icon::WifiOff => {
            for (radius, from, to) in [(3.2, 3.5, 5.9), (6.4, 3.6, 5.8)] {
                arc(canvas, gx(12.0), gy(17.5), gr(radius), from, to, stroke, color);
            }
            canvas.circle(gx(12.0), gy(17.8), gr(1.1), color);
            canvas.line(gx(4.5), gy(4.5), gx(19.5), gy(19.5), stroke, color);
        }
        Icon::Volume | Icon::VolumeMute => {
            canvas.fill_round(
                Rect::new(gx(3.5), gy(9.5), gr(3.6), gr(5.0)),
                gr(1.0),
                color,
            );
            canvas.fill_round(
                Rect::new(gx(6.5), gy(7.0), gr(4.5), gr(10.0)),
                gr(1.6),
                color,
            );
            if icon == Icon::Volume {
                arc(canvas, gx(10.0), gy(12.0), gr(5.0), -1.2, 1.2, stroke, color);
                arc(canvas, gx(10.0), gy(12.0), gr(8.0), -1.15, 1.15, stroke, color);
            } else {
                canvas.line(gx(12.5), gy(9.0), gx(18.5), gy(15.0), stroke, color);
                canvas.line(gx(18.5), gy(9.0), gx(12.5), gy(15.0), stroke, color);
            }
        }
        Icon::Battery(level) | Icon::BatteryCharging(level) => {
            let level = level.clamp(0.0, 1.0);
            canvas.stroke_round(
                Rect::new(gx(2.0), gy(8.0), gr(17.5), gr(8.0)),
                gr(2.0),
                stroke,
                color,
            );
            canvas.fill_round(
                Rect::new(gx(20.0), gy(10.5), gr(1.8), gr(3.0)),
                gr(0.6),
                color,
            );
            if level > 0.0 {
                let width = (gr(17.5) - stroke * 2.0) * level;
                canvas.fill_round(
                    Rect::new(gx(2.0) + stroke, gy(8.0) + stroke, width, gr(8.0) - stroke * 2.0),
                    gr(1.2),
                    color,
                );
            }
            if let Icon::BatteryCharging(_) = icon {
                bolt(canvas, gx(11.5), gy(11.0), gr(6.0), color);
            }
        }
        Icon::Calendar => {
            canvas.stroke_round(
                Rect::new(gx(3.0), gy(4.5), gr(18.0), gr(16.5)),
                gr(2.4),
                stroke,
                color,
            );
            canvas.line(gx(3.0), gy(9.0), gx(21.0), gy(9.0), stroke, color);
            canvas.line(gx(7.5), gy(2.5), gx(7.5), gy(6.0), stroke, color);
            canvas.line(gx(16.5), gy(2.5), gx(16.5), gy(6.0), stroke, color);
            for (x, y) in [(8.0, 13.0), (12.0, 13.0), (16.0, 13.0), (8.0, 17.0), (12.0, 17.0)] {
                canvas.circle(gx(x), gy(y), gr(1.0), color);
            }
        }
        Icon::Clock | Icon::Alarm => {
            if icon == Icon::Alarm {
                canvas.line(gx(4.0), gy(6.0), gx(6.5), gy(3.5), stroke, color);
                canvas.line(gx(20.0), gy(6.0), gx(17.5), gy(3.5), stroke, color);
            }
            canvas.ring(gx(12.0), gy(12.5), gr(7.0), stroke, color);
            canvas.line(gx(12.0), gy(8.5), gx(12.0), gy(12.5), stroke, color);
            canvas.line(gx(12.0), gy(12.5), gx(15.0), gy(14.5), stroke, color);
        }
        Icon::Grid => {
            for (col, row) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                canvas.fill_round(
                    Rect::new(
                        gx(3.5 + col * 9.5),
                        gy(3.5 + row * 9.5),
                        gr(8.0),
                        gr(8.0),
                    ),
                    gr(1.6),
                    color,
                );
            }
        }
        Icon::ChevronDown => {
            canvas.line(gx(7.0), gy(10.0), gx(12.0), gy(15.0), stroke, color);
            canvas.line(gx(12.0), gy(15.0), gx(17.0), gy(10.0), stroke, color);
        }
        Icon::ChevronLeft => {
            canvas.line(gx(14.5), gy(6.0), gx(8.5), gy(12.0), stroke, color);
            canvas.line(gx(8.5), gy(12.0), gx(14.5), gy(18.0), stroke, color);
        }
        Icon::ChevronRight => {
            canvas.line(gx(9.5), gy(6.0), gx(15.5), gy(12.0), stroke, color);
            canvas.line(gx(15.5), gy(12.0), gx(9.5), gy(18.0), stroke, color);
        }
        Icon::Bell => {
            canvas.fill_round(
                Rect::new(gx(5.5), gy(4.0), gr(13.0), gr(11.5)),
                gr(6.5),
                color,
            );
            canvas.fill_rect(Rect::new(gx(4.0), gy(14.0), gr(16.0), gr(1.8)), color);
            canvas.circle(gx(12.0), gy(18.5), gr(1.7), color);
        }
        Icon::Plus => {
            canvas.line(gx(12.0), gy(5.0), gx(12.0), gy(19.0), stroke, color);
            canvas.line(gx(5.0), gy(12.0), gx(19.0), gy(12.0), stroke, color);
        }
        Icon::Check => {
            canvas.line(gx(5.0), gy(12.5), gx(10.0), gy(17.5), stroke * 1.15, color);
            canvas.line(gx(10.0), gy(17.5), gx(19.0), gy(6.5), stroke * 1.15, color);
        }
        Icon::Close => {
            canvas.line(gx(6.0), gy(6.0), gx(18.0), gy(18.0), stroke, color);
            canvas.line(gx(18.0), gy(6.0), gx(6.0), gy(18.0), stroke, color);
        }
        Icon::Sun => {
            canvas.circle(gx(12.0), gy(12.0), gr(4.6), color);
            for i in 0..8 {
                let angle = std::f32::consts::PI / 4.0 * i as f32;
                let (sin, cos) = angle.sin_cos();
                canvas.line(
                    gx(12.0) + cos * gr(6.8),
                    gy(12.0) + sin * gr(6.8),
                    gx(12.0) + cos * gr(9.3),
                    gy(12.0) + sin * gr(9.3),
                    stroke,
                    color,
                );
            }
        }
        Icon::Moon => {
            // A crescent: an outer disc minus an offset disc wound the other
            // way round, so the non-zero fill rule leaves a hole.
            let mut builder = tiny_skia::PathBuilder::new();
            circle_path(&mut builder, gx(12.0), gy(12.0), gr(7.6), false);
            circle_path(&mut builder, gx(16.4), gy(10.6), gr(6.6), true);
            if let Some(path) = builder.finish() {
                canvas.fill_path(&path, color);
            }
        }
        Icon::Lock => {
            arc(canvas, gx(12.0), gy(9.5), gr(4.6), 3.45, 5.98, stroke, color);
            canvas.fill_round(
                Rect::new(gx(4.8), gy(11.0), gr(14.4), gr(9.5)),
                gr(2.4),
                color,
            );
        }
        Icon::User => {
            canvas.ring(gx(12.0), gy(8.5), gr(3.8), stroke, color);
            arc(canvas, gx(12.0), gy(20.0), gr(7.0), 3.45, 5.98, stroke, color);
        }
        Icon::Folder => {
            canvas.fill_round(
                Rect::new(gx(3.0), gy(7.0), gr(18.0), gr(12.0)),
                gr(2.2),
                color,
            );
            canvas.fill_round(
                Rect::new(gx(3.0), gy(4.5), gr(9.5), gr(4.5)),
                gr(1.4),
                color,
            );
        }
        Icon::Globe => {
            canvas.ring(gx(12.0), gy(12.0), gr(8.2), stroke, color);
            canvas.line(gx(3.8), gy(12.0), gx(20.2), gy(12.0), stroke, color);
            for radius in [3.4f32, 6.4] {
                arc(canvas, gx(12.0), gy(12.0), gr(radius), 4.55, 4.87, stroke * 0.9, color);
                arc(canvas, gx(12.0), gy(12.0), gr(radius), 1.41, 1.73, stroke * 0.9, color);
            }
        }
        Icon::Monitor => {
            canvas.stroke_round(
                Rect::new(gx(2.5), gy(4.0), gr(19.0), gr(13.0)),
                gr(2.0),
                stroke,
                color,
            );
            canvas.line(gx(9.0), gy(20.5), gx(15.0), gy(20.5), stroke, color);
            canvas.line(gx(12.0), gy(17.0), gx(12.0), gy(20.5), stroke, color);
        }
        Icon::Bluetooth => {
            canvas.line(gx(12.0), gy(3.0), gx(12.0), gy(21.0), stroke, color);
            canvas.line(gx(12.0), gy(3.0), gx(17.5), gy(7.5), stroke, color);
            canvas.line(gx(17.5), gy(7.5), gx(7.0), gy(16.5), stroke, color);
            canvas.line(gx(12.0), gy(21.0), gx(17.5), gy(16.5), stroke, color);
            canvas.line(gx(17.5), gy(16.5), gx(7.0), gy(7.5), stroke, color);
        }
        Icon::Plane => {
            canvas.line(gx(3.0), gy(13.0), gx(21.0), gy(11.0), stroke, color);
            canvas.line(gx(9.0), gy(7.0), gx(13.0), gy(12.0), stroke * 0.85, color);
            canvas.line(gx(13.0), gy(12.0), gx(8.5), gy(18.0), stroke * 0.85, color);
        }
        Icon::ArrowLeft => {
            canvas.line(gx(19.0), gy(12.0), gx(5.5), gy(12.0), stroke, color);
            canvas.line(gx(5.5), gy(12.0), gx(10.5), gy(7.0), stroke, color);
            canvas.line(gx(5.5), gy(12.0), gx(10.5), gy(17.0), stroke, color);
        }
        Icon::ArrowRight => {
            canvas.line(gx(5.0), gy(12.0), gx(18.5), gy(12.0), stroke, color);
            canvas.line(gx(18.5), gy(12.0), gx(13.5), gy(7.0), stroke, color);
            canvas.line(gx(18.5), gy(12.0), gx(13.5), gy(17.0), stroke, color);
        }
        Icon::Pin => {
            canvas.circle(gx(12.0), gy(9.5), gr(3.4), color);
            canvas.line(gx(12.0), gy(13.0), gx(12.0), gy(21.0), stroke, color);
        }
        Icon::Edit => {
            canvas.fill_round(
                Rect::new(gx(4.0), gy(15.5), gr(12.0), gr(3.2)),
                gr(1.0),
                color,
            );
            canvas.line(gx(13.5), gy(15.0), gx(19.5), gy(4.5), stroke * 1.3, color);
        }
        Icon::Trash => {
            canvas.fill_round(
                Rect::new(gx(6.0), gy(7.0), gr(12.0), gr(14.0)),
                gr(2.0),
                color,
            );
            canvas.fill_rect(Rect::new(gx(3.5), gy(4.5), gr(17.0), gr(2.0)), color);
            canvas.line(gx(9.5), gy(2.5), gx(14.5), gy(2.5), stroke, color);
        }
        Icon::TaskView => {
            canvas.stroke_round(
                Rect::new(gx(3.0), gy(5.0), gr(11.0), gr(14.0)),
                gr(2.0),
                stroke,
                color,
            );
            canvas.fill_round(
                Rect::new(gx(9.5), gy(9.0), gr(11.0), gr(11.0)),
                gr(2.0),
                color,
            );
        }
        Icon::Assistant => {
            // One big four-point star and three small ones: the "sparkles".
            sparkle(canvas, gx(10.0), gy(10.5), gr(6.2), color);
            sparkle(canvas, gx(17.5), gy(7.0), gr(2.6), color);
            sparkle(canvas, gx(17.0), gy(16.5), gr(2.0), color);
            sparkle(canvas, gx(6.0), gy(17.5), gr(1.6), color);
        }
    }
}

/// A four point star, the usual assistant glyph.
fn sparkle(canvas: &mut Canvas, cx: f32, cy: f32, radius: f32, color: Rgba) {
    let mut builder = tiny_skia::PathBuilder::new();
    builder.move_to(cx, cy - radius);
    builder.quad_to(cx + radius * 0.18, cy - radius * 0.18, cx + radius, cy);
    builder.quad_to(cx + radius * 0.18, cy + radius * 0.18, cx, cy + radius);
    builder.quad_to(cx - radius * 0.18, cy + radius * 0.18, cx - radius, cy);
    builder.quad_to(cx - radius * 0.18, cy - radius * 0.18, cx, cy - radius);
    builder.close();
    if let Some(path) = builder.finish() {
        canvas.fill_path(&path, color);
    }
}

fn arc(
    canvas: &mut Canvas,
    cx: f32,
    cy: f32,
    radius: f32,
    from: f32,
    to: f32,
    width: f32,
    color: Rgba,
) {
    let steps = 18;
    let mut previous: Option<(f32, f32)> = None;
    for step in 0..=steps {
        let t = from + (to - from) * step as f32 / steps as f32;
        let point = (cx + radius * t.cos(), cy + radius * t.sin());
        if let Some(prev) = previous {
            canvas.line(prev.0, prev.1, point.0, point.1, width, color);
        }
        previous = Some(point);
    }
}

fn circle_path(
    builder: &mut tiny_skia::PathBuilder,
    cx: f32,
    cy: f32,
    radius: f32,
    reverse: bool,
) {
    let k = radius * 0.5523;
    if reverse {
        builder.move_to(cx - radius, cy);
        builder.cubic_to(cx - radius, cy - k, cx - k, cy - radius, cx, cy - radius);
        builder.cubic_to(cx + k, cy - radius, cx + radius, cy - k, cx + radius, cy);
        builder.cubic_to(cx + radius, cy + k, cx + k, cy + radius, cx, cy + radius);
        builder.cubic_to(cx - k, cy + radius, cx - radius, cy + k, cx - radius, cy);
    } else {
        builder.move_to(cx + radius, cy);
        builder.cubic_to(cx + radius, cy + k, cx + k, cy + radius, cx, cy + radius);
        builder.cubic_to(cx - k, cy + radius, cx - radius, cy + k, cx - radius, cy);
        builder.cubic_to(cx - radius, cy - k, cx - k, cy - radius, cx, cy - radius);
        builder.cubic_to(cx + k, cy - radius, cx + radius, cy - k, cx + radius, cy);
    }
    builder.close();
}

fn bolt(canvas: &mut Canvas, cx: f32, cy: f32, size: f32, color: Rgba) {
    let u = size / 12.0;
    canvas.line(cx + 1.0 * u, cy - 6.0 * u, cx - 2.0 * u, cy + 1.0 * u, 1.8 * u, color);
    canvas.line(cx - 2.0 * u, cy + 1.0 * u, cx + 1.0 * u, cy + 1.0 * u, 1.8 * u, color);
    canvas.line(cx + 1.0 * u, cy + 1.0 * u, cx - 1.0 * u, cy + 6.0 * u, 1.8 * u, color);
}
