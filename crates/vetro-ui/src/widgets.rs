//! Immediate-mode UI state: animated hover, hit regions, pointer bookkeeping
//! and the handful of controls every surface needs.

use crate::canvas::{Canvas, Rect};
use crate::icons::{self, Icon};
use std::collections::HashMap;
use std::sync::Arc;
use vetro_core::theme::{Rgba, Theme};

pub type HitId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cursor {
    Default,
    Pointer,
    Text,
}

#[derive(Debug, Clone, Copy)]
pub struct Hit {
    pub id: HitId,
    pub rect: Rect,
    pub cursor: Cursor,
    /// Sliders and scrollbars keep receiving the pointer after the press.
    pub draggable: bool,
}

pub struct Ui {
    pub canvas: Canvas,
    pub theme: Theme,
    pub hits: Vec<Hit>,
    pub hover: Option<HitId>,
    pub pressed: Option<HitId>,
    pub focus: Option<HitId>,
    /// The id that was clicked during the frame being drawn.
    pub clicked: Option<HitId>,
    pending_click: Option<HitId>,
    pub pointer: (f32, f32),
    pub pointer_inside: bool,
    pub drag: Option<HitId>,
    pub dt: f32,
    anim: HashMap<HitId, f32>,
    /// Next id for [`Ui::block`], counting down from the top of the id
    /// space so blocking regions never collide with real controls.
    next_block_id: HitId,
}

impl Ui {
    pub fn new(canvas: Canvas, theme: Theme) -> Ui {
        Ui {
            canvas,
            theme,
            hits: Vec::new(),
            hover: None,
            pressed: None,
            focus: None,
            clicked: None,
            pending_click: None,
            pointer: (0.0, 0.0),
            pointer_inside: false,
            drag: None,
            dt: 0.0,
            anim: HashMap::new(),
            next_block_id: HitId::MAX,
        }
    }

    /// Start a frame: resolve the hover from last frame's hit regions, carry
    /// clicks forward, advance hover animations and clear the hit list.
    pub fn begin_frame(&mut self, dt: f32) {
        self.dt = dt.clamp(0.0, 0.1);
        self.hover = if self.pointer_inside {
            self.hits
                .iter()
                .rev()
                .find(|hit| hit.rect.contains(self.pointer.0, self.pointer.1))
                .map(|hit| hit.id)
        } else {
            None
        };
        self.clicked = self.pending_click.take();
        self.hits.clear();

        let speed = if self.theme.animations {
            (self.dt * 1000.0 / 120.0).clamp(0.05, 1.0)
        } else {
            1.0
        };
        let active: Vec<HitId> = [self.hover, self.pressed, self.focus]
            .into_iter()
            .flatten()
            .collect();
        for (id, value) in self.anim.iter_mut() {
            let target = if active.contains(id) { 1.0 } else { 0.0 };
            *value += (target - *value) * speed;
            if (*value - target).abs() < 0.001 {
                *value = target;
            }
        }
        for id in active {
            self.anim.entry(id).or_insert(0.0);
        }
    }

    pub fn end_frame(&mut self) {
        self.anim.retain(|_, value| *value > 0.001);
    }

    pub fn hit(&mut self, id: HitId, rect: Rect, cursor: Cursor) {
        self.hits.push(Hit {
            id,
            rect,
            cursor,
            draggable: false,
        });
    }

    pub fn hit_drag(&mut self, id: HitId, rect: Rect) {
        self.hits.push(Hit {
            id,
            rect,
            cursor: Cursor::Pointer,
            draggable: true,
        });
    }

    /// Register a blocking hit region, e.g. a modal flyout's background.
    /// Controls registered after it still win where they overlap, but
    /// clicks elsewhere on `rect` land here instead of falling through to
    /// whatever was registered before it. Each call gets a unique reserved
    /// id, so `pointer_down` on it returns (and focuses) that id, which no
    /// control will ever claim as a click.
    pub fn block(&mut self, rect: Rect) {
        let id = self.next_block_id;
        // Stay in the reserved range at the very top of the id space.
        self.next_block_id = if id <= HitId::MAX - 1_000_000 {
            HitId::MAX
        } else {
            id - 1
        };
        self.hits.push(Hit {
            id,
            rect,
            cursor: Cursor::Default,
            draggable: false,
        });
    }

    pub fn is_hovered(&self, id: HitId) -> bool {
        self.hover == Some(id)
    }

    pub fn is_pressed(&self, id: HitId) -> bool {
        self.pressed == Some(id)
    }

    pub fn is_clicked(&self, id: HitId) -> bool {
        self.clicked == Some(id)
    }

    pub fn has_focus(&self, id: HitId) -> bool {
        self.focus == Some(id)
    }

    /// Animated 0..1 hover amount, for lift/highlight transitions.
    pub fn t(&self, id: HitId) -> f32 {
        self.anim.get(&id).copied().unwrap_or(0.0)
    }

    pub fn set_pointer(&mut self, x: f32, y: f32, inside: bool) {
        self.pointer = (x, y);
        self.pointer_inside = inside;
    }

    pub fn pointer_down(&mut self, x: f32, y: f32) -> Option<HitId> {
        self.pointer = (x, y);
        self.pointer_inside = true;
        let hit = self
            .hits
            .iter()
            .rev()
            .find(|hit| hit.rect.contains(x, y))
            .copied();
        self.pressed = hit.map(|h| h.id);
        if let Some(h) = hit {
            if h.draggable {
                self.drag = Some(h.id);
            }
            self.focus = Some(h.id);
        } else {
            self.focus = None;
        }
        hit.map(|h| h.id)
    }

    /// Returns the id that was clicked, if press and release landed on the same
    /// region.
    pub fn pointer_up(&mut self, x: f32, y: f32) -> Option<HitId> {
        self.pointer = (x, y);
        let released = self
            .hits
            .iter()
            .rev()
            .find(|hit| hit.rect.contains(x, y))
            .map(|hit| hit.id);
        let clicked = match (self.pressed, released) {
            (Some(pressed), Some(released)) if pressed == released => Some(pressed),
            _ => None,
        };
        if clicked.is_some() {
            self.pending_click = clicked;
        }
        self.pressed = None;
        self.drag = None;
        clicked
    }

    pub fn pointer_leave(&mut self) {
        self.pointer_inside = false;
        self.hover = None;
        self.pressed = None;
        self.drag = None;
    }

    pub fn cursor(&self) -> Cursor {
        self.hits
            .iter()
            .rev()
            .find(|hit| hit.rect.contains(self.pointer.0, self.pointer.1))
            .map(|hit| hit.cursor)
            .unwrap_or(Cursor::Default)
    }
}

/// A rounded button with an optional icon and label.
pub fn button(ui: &mut Ui, id: HitId, rect: Rect, label: &str, icon: Option<Icon>) {
    let t = ui.t(id);
    let theme = ui.theme.clone();
    let background = if ui.is_pressed(id) {
        theme.surface_pressed
    } else if t > 0.01 {
        theme.surface_alt.mix(theme.surface_hover, t)
    } else {
        theme.surface_alt
    };
    ui.canvas.fill_round(rect, theme.radius, background);
    ui.canvas
        .stroke_round(rect, theme.radius, 1.0, theme.stroke);
    ui.hit(id, rect, Cursor::Pointer);

    let inner = rect.inset(12.0);
    match icon {
        Some(icon) if label.is_empty() => {
            if let Some(box_) = inner.square_centered(18.0) {
                icons::draw(&mut ui.canvas, icon, box_, theme.text);
            }
        }
        Some(icon) => {
            if let Some(box_) = Rect::new(inner.x, inner.y, 16.0, inner.h).square_centered(16.0) {
                icons::draw(&mut ui.canvas, icon, box_, theme.text);
            }
            let text = ui
                .canvas
                .ellipsize(label, 13.0, inner.w - 24.0);
            ui.canvas
                .text_in(Rect::new(inner.x + 22.0, inner.y, inner.w, inner.h), &text, 13.0, theme.text);
        }
        None => {
            let text = ui.canvas.ellipsize(label, 13.0, inner.w);
            ui.canvas
                .text_in(Rect::new(inner.x, inner.y, inner.w, inner.h), &text, 13.0, theme.text);
        }
    }
}

/// A Windows 11 style switch. Returns nothing: read `ui.is_clicked(id)`.
pub fn switch(ui: &mut Ui, id: HitId, rect: Rect, on: bool) {
    let theme = ui.theme.clone();
    let track = Rect::new(rect.x, rect.center_y() - 10.0, 40.0, 20.0);
    let t = ui.t(id);
    let background = if on {
        theme.accent
    } else {
        theme.stroke_strong.mix(theme.surface_alt, 0.4)
    };
    let background = background.mix(if on { theme.accent_hover } else { theme.surface_hover }, t * 0.5);
    ui.canvas.fill_round(track, 10.0, background);
    if !on {
        ui.canvas.stroke_round(track, 10.0, 1.0, theme.stroke_strong);
    }
    let knob_x = if on { track.right() - 10.0 } else { track.x + 10.0 };
    ui.canvas
        .circle(knob_x, track.center_y(), 7.0, if on { theme.on_accent } else { theme.text_secondary });
    ui.hit(id, Rect::new(rect.x, track.y - 6.0, track.w, track.h + 12.0), Cursor::Pointer);
}

/// A horizontal slider; returns the new value while it is being dragged.
pub fn slider(ui: &mut Ui, id: HitId, rect: Rect, value: f32) -> Option<f32> {
    let theme = ui.theme.clone();
    let track = Rect::new(rect.x, rect.center_y() - 2.0, rect.w, 4.0);
    let value = value.clamp(0.0, 1.0);
    ui.canvas.fill_round(track, 2.0, theme.stroke_strong);
    let filled = Rect::new(track.x, track.y, track.w * value, track.h);
    ui.canvas.fill_round(filled, 2.0, theme.accent);

    let hit_area = Rect::new(rect.x, rect.center_y() - 12.0, rect.w, 24.0);
    ui.hit_drag(id, hit_area);
    let dragging = ui.drag == Some(id);
    let radius = if dragging { 9.0 } else { 7.0 };
    let knob_x = track.x + track.w * value;
    ui.canvas
        .circle(knob_x, rect.center_y(), radius, theme.surface_alt);
    ui.canvas
        .ring(knob_x, rect.center_y(), radius, 2.0, theme.accent);

    if dragging {
        let x = ui.pointer.0.clamp(track.x, track.right());
        Some(if track.w > 0.0 {
            (x - track.x) / track.w
        } else {
            0.0
        })
    } else {
        None
    }
}

/// A rounded search field. The caller owns the text and the keyboard focus.
pub fn search_box(ui: &mut Ui, id: HitId, rect: Rect, query: &str, placeholder: &str) {
    let theme = ui.theme.clone();
    let focused = ui.has_focus(id);
    ui.canvas.fill_round(rect, theme.radius, theme.surface_alt);
    ui.canvas.stroke_round(
        rect,
        theme.radius,
        1.0,
        if focused { theme.accent } else { theme.stroke },
    );
    ui.hit(id, rect, Cursor::Text);

    let icon_box = Rect::new(rect.x + 10.0, rect.y, 18.0, rect.h);
    if let Some(box_) = icon_box.square_centered(15.0) {
        icons::draw(&mut ui.canvas, Icon::Search, box_, theme.text_secondary);
    }
    let text_rect = Rect::new(rect.x + 34.0, rect.y, (rect.w - 44.0).max(0.0), rect.h);
    // A long query shows its tail (where the caret is), dropping leading
    // characters behind an ellipsis until the rest fits.
    let shown = if query.is_empty() {
        String::new()
    } else if ui.canvas.text_width(query, 13.0) <= text_rect.w {
        query.to_string()
    } else {
        let boundaries: Vec<usize> = query.char_indices().map(|(at, _)| at).collect();
        // Smallest drop count whose remaining tail, ellipsis included, fits.
        let (mut lo, mut hi) = (1usize, boundaries.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            let tail = &query[boundaries[mid]..];
            if ui.canvas.text_width("…", 13.0) + ui.canvas.text_width(tail, 13.0)
                <= text_rect.w
            {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        if lo >= boundaries.len() {
            "…".to_string()
        } else {
            format!("…{}", &query[boundaries[lo]..])
        }
    };
    if query.is_empty() {
        let shown = ui.canvas.ellipsize(placeholder, 13.0, text_rect.w);
        ui.canvas
            .text_in(text_rect, &shown, 13.0, theme.text_disabled);
    } else {
        ui.canvas.text_in(text_rect, &shown, 13.0, theme.text);
    }
    if focused {
        let width = ui.canvas.text_width(&shown, 13.0);
        let caret_x = (text_rect.x + width + 1.0)
            .min(text_rect.right() - 1.0)
            .max(text_rect.x);
        ui.canvas.line(
            caret_x,
            text_rect.center_y() - 8.0,
            caret_x,
            text_rect.center_y() + 8.0,
            1.4,
            theme.accent,
        );
    }
}

/// A section heading, like "Pinned" in the start menu.
pub fn section_header(ui: &mut Ui, rect: Rect, label: &str) {
    let color = ui.theme.text_secondary;
    let text = ui.canvas.ellipsize(label, 12.0, rect.w);
    ui.canvas.text_in(rect, &text, 12.0, color);
}

/// A list row with an icon and a label; returns true while hovered.
pub fn list_row(
    ui: &mut Ui,
    id: HitId,
    rect: Rect,
    icon: Option<Icon>,
    label: &str,
    secondary: Option<&str>,
    selected: bool,
) -> bool {
    list_row_inner(ui, id, rect, icon, false, label, secondary, selected)
}

/// Like [`list_row`] with no glyph icon, but reserving the space a 24px
/// app icon drawn by the caller at `rect.x + 10` needs, so the label
/// starts clear of it instead of underneath it.
pub fn list_row_with_icon_space(
    ui: &mut Ui,
    id: HitId,
    rect: Rect,
    label: &str,
    secondary: Option<&str>,
    selected: bool,
) -> bool {
    list_row_inner(ui, id, rect, None, true, label, secondary, selected)
}

fn list_row_inner(
    ui: &mut Ui,
    id: HitId,
    rect: Rect,
    icon: Option<Icon>,
    reserve_icon_space: bool,
    label: &str,
    secondary: Option<&str>,
    selected: bool,
) -> bool {
    let theme = ui.theme.clone();
    let t = ui.t(id);
    if selected || t > 0.01 {
        let background = if selected {
            theme.surface_hover
        } else {
            theme.surface_alt.mix(theme.surface_hover, t)
        };
        ui.canvas.fill_round(rect, theme.radius, background);
    }
    let mut text_x = if reserve_icon_space {
        rect.x + 42.0
    } else {
        rect.x + 12.0
    };
    if let Some(icon) = icon {
        let icon_box = Rect::new(rect.x + 10.0, rect.y, 20.0, rect.h);
        if let Some(box_) = icon_box.square_centered(16.0) {
            icons::draw(&mut ui.canvas, icon, box_, theme.text_secondary);
        }
        text_x = rect.x + 36.0;
    }
    let (label_rect, secondary_rect) = match secondary {
        Some(_) => rect.split_right(rect.w * 0.32, 8.0),
        None => (rect, rect),
    };
    let color = if selected { theme.text } else { theme.text_secondary };
    let shown = ui
        .canvas
        .ellipsize(label, 13.0, label_rect.right() - text_x - 4.0);
    ui.canvas.text_in(
        Rect::new(text_x, rect.y, label_rect.right() - text_x, rect.h),
        &shown,
        13.0,
        color,
    );
    if let Some(secondary) = secondary {
        let shown = ui
            .canvas
            .ellipsize(secondary, 12.0, secondary_rect.w - 8.0);
        ui.canvas
            .text_right(secondary_rect, &shown, 12.0, theme.text_secondary);
    }
    ui.hit(id, rect, Cursor::Pointer);
    t > 0.0 || selected
}

/// Thin scrollbar drawn on the right edge of `rect`.
pub fn scrollbar(ui: &mut Ui, rect: Rect, offset_rows: u32, visible: u32, total: u32) {
    if total <= visible || visible == 0 {
        return;
    }
    let theme = ui.theme.clone();
    let track = Rect::new(rect.right() - 4.0, rect.y, 3.0, rect.h);
    ui.canvas.fill_round(track, 1.5, theme.stroke);
    let ratio = visible as f32 / total as f32;
    let thumb_h = (track.h * ratio).max(24.0);
    let max_offset = total.saturating_sub(visible) as f32;
    let progress = if max_offset > 0.0 {
        (offset_rows as f32 / max_offset).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let thumb = Rect::new(
        track.x,
        track.y + (track.h - thumb_h) * progress,
        track.w,
        thumb_h,
    );
    ui.canvas.fill_round(thumb, 1.5, theme.text_disabled);
}

/// Dim a background colour, used when a flyout closes.
pub fn fade(color: Rgba, amount: f32) -> Rgba {
    color.fade(1.0 - amount.clamp(0.0, 1.0))
}

/// Decoded app icons, keyed by icon name so repeated frames are free.
pub struct AppIcons {
    cache: HashMap<String, Option<Arc<tiny_skia::Pixmap>>>,
}

impl Default for AppIcons {
    fn default() -> Self {
        AppIcons::new()
    }
}

impl AppIcons {
    pub fn new() -> AppIcons {
        AppIcons {
            cache: HashMap::new(),
        }
    }

    /// Drop every cached icon, including negative results, so the next
    /// lookup re-resolves from disk (e.g. after the app catalog changed
    /// and an icon that was missing may now exist).
    pub fn invalidate(&mut self) {
        self.cache.clear();
    }

    pub fn get(&mut self, icon: Option<&str>) -> Option<Arc<tiny_skia::Pixmap>> {
        let name = icon?;
        if let Some(cached) = self.cache.get(name) {
            return cached.clone();
        }
        let pixmap = vetro_core::apps::resolve_icon(name)
            .and_then(|path| Canvas::load_png(&path))
            .map(Arc::new);
        if self.cache.len() >= 512 {
            self.cache.clear();
        }
        self.cache.insert(name.to_string(), pixmap.clone());
        pixmap
    }
}
