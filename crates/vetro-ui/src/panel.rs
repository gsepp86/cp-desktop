//! The taskbar: Windows 11 centred app strip, tray, clock and hover previews.

use crate::canvas::{Canvas, Rect};
use crate::icons::{self, Icon};
use crate::widgets::{Cursor, HitId, Ui};
use std::sync::Arc;
use vetro_core::config::{Config, PanelPosition};
use vetro_core::theme::Rgba;

#[derive(Clone)]
pub struct TaskItem {
    /// Window id from the platform backend (X11 window or foreign-toplevel).
    pub window: u64,
    pub title: String,
    pub app_id: String,
    /// Decoded PNG of the app icon, when one could be found.
    pub icon: Option<Arc<tiny_skia::Pixmap>>,
    /// Fallback glyph when the app ships no PNG icon.
    pub glyph: Icon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelAction {
    ToggleStart,
    ToggleCalendar,
    Activate(u64),
    Close(u64),
    NewInstance,
    ShowDesktop,
    TaskView,
    Tray,
    /// Open the assistant flyout.
    Assistant,
    /// Switch to the virtual desktop at this (zero-based) index.
    Workspace(u8),
}

#[derive(Clone)]
pub struct PanelState {
    pub tasks: Vec<TaskItem>,
    pub pinned: Vec<TaskItem>,
    pub active_window: Option<u64>,
    pub time: String,
    pub date: String,
    pub battery: Option<(f32, bool)>,
    pub volume: f32,
    pub muted: bool,
    pub network: bool,
    pub wiring: bool,
    pub start_open: bool,
    pub calendar_open: bool,
    /// 0..1 open animation for the start menu.
    pub start_anim: f32,
    pub hover_window: Option<u64>,
    pub hover_since_ms: u64,
    pub show_desktop_hover: f32,
    /// Virtual desktops: how many, and which one is active.
    pub workspaces: u8,
    pub active_workspace: u8,
    pub show_workspaces: bool,
    /// Highlight the assistant button while its flyout is open.
    pub assistant_open: bool,
}

impl Default for PanelState {
    fn default() -> Self {
        PanelState {
            tasks: Vec::new(),
            pinned: Vec::new(),
            active_window: None,
            time: String::new(),
            date: String::new(),
            battery: None,
            volume: 0.5,
            muted: false,
            network: true,
            wiring: false,
            start_open: false,
            calendar_open: false,
            start_anim: 0.0,
            hover_window: None,
            hover_since_ms: 0,
            show_desktop_hover: 0.0,
            workspaces: 4,
            active_workspace: 0,
            show_workspaces: true,
            assistant_open: false,
        }
    }
}

/// Layout of the panel, reused by the input handler.
pub struct PanelLayout {
    pub panel: Rect,
    pub start: Rect,
    pub workspace_rects: Vec<Rect>,
    pub task_rects: Vec<Rect>,
    pub pinned_rects: Vec<Rect>,
    pub clock: Rect,
    pub tray: Rect,
    pub show_desktop: Rect,
}

pub fn layout(width: f32, height: f32, state: &PanelState, _cfg: &Config) -> PanelLayout {
    let panel = Rect::new(0.0, 0.0, width, height);
    let button = 40.0_f32.min(height - 6.0);
    let gap = 4.0;

    let task_count = state.tasks.len();
    let pinned_count = state.pinned.len();
    let workspace_count = if state.show_workspaces {
        state.workspaces as usize
    } else {
        0
    };
    let cluster_width = button
        + gap
        + workspace_count as f32 * (14.0 + 4.0)
        + (pinned_count + task_count) as f32 * (button + gap);

    let tray_width = 24.0 + 24.0 + 34.0 + 24.0 + 96.0;
    let cluster_x = ((width - cluster_width + tray_width) / 2.0).max(8.0);
    let y = (height - button) / 2.0;

    let start = Rect::new(cluster_x, y, button, button);
    let mut x = start.right() + gap;
    let mut workspace_rects = Vec::with_capacity(workspace_count);
    for _ in 0..workspace_count {
        workspace_rects.push(Rect::new(x, y + 4.0, 14.0, button - 8.0));
        x += 14.0 + 4.0;
    }
    if workspace_count > 0 {
        x += gap;
    }
    let mut pinned_rects = Vec::with_capacity(pinned_count);
    for _ in 0..pinned_count {
        pinned_rects.push(Rect::new(x, y, button, button));
        x += button + gap;
    }
    let mut task_rects = Vec::with_capacity(task_count);
    for _ in 0..task_count {
        task_rects.push(Rect::new(x, y, button, button));
        x += button + gap;
    }

    let show_desktop = Rect::new(width - 6.0, 0.0, 6.0, height);
    let clock = Rect::new(width - 12.0 - 92.0, 0.0, 92.0, height);
    let tray = Rect::new(clock.x - 110.0, 0.0, 100.0, height);

    PanelLayout {
        panel,
        start,
        workspace_rects,
        task_rects,
        pinned_rects,
        clock,
        tray,
        show_desktop,
    }
}

/// Draw the bar. Returns the action triggered by a click in this frame.
pub fn draw(ui: &mut Ui, state: &PanelState, cfg: &Config) -> Option<PanelAction> {
    let theme = ui.theme.clone();
    let width = ui.canvas.width();
    let height = cfg.panel.height;
    let layout = layout(width, height, state, cfg);

    // Mica background with a hairline border on the inner edge.
    let top = theme.panel_bg();
    let bottom = top.mix(if theme.dark { Rgba::BLACK } else { Rgba::WHITE }, 0.08);
    ui.canvas.gradient_round(layout.panel, 0.0, top, bottom);
    match cfg.panel.position {
        PanelPosition::Bottom => ui.canvas.line(
            0.0,
            0.5,
            width,
            0.5,
            1.0,
            theme.stroke,
        ),
        PanelPosition::Top => ui.canvas.line(
            0.0,
            height - 0.5,
            width,
            height - 0.5,
            1.0,
            theme.stroke,
        ),
    }

    let mut action = None;

    // Start button.
    let start_id = hit_id(1);
    let t = ui.t(start_id);
    if state.start_open || t > 0.01 {
        ui.canvas.fill_round(
            layout.start,
            theme.radius,
            theme.surface_hover.fade(if state.start_open { 1.0 } else { t }),
        );
    }
    if let Some(box_) = layout.start.square_centered(cfg.panel.icon_size) {
        icons::draw_with(
            &mut ui.canvas,
            Icon::Start,
            box_,
            theme.text,
            theme.accent,
        );
    }
    ui.hit(start_id, layout.start, Cursor::Pointer);
    if ui.is_clicked(start_id) {
        action = Some(PanelAction::ToggleStart);
    }

    // Virtual desktops: one dash per desktop, the active one filled.
    for (index, rect) in layout.workspace_rects.iter().enumerate() {
        let id = hit_id(400 + index as u64);
        let active = state.active_workspace as usize == index;
        let hovered = ui.is_hovered(id);
        let color = if active {
            theme.accent
        } else if hovered {
            theme.text
        } else {
            theme.text_disabled
        };
        ui.canvas.fill_round(
            Rect::new(rect.x, rect.y + 4.0, rect.w, rect.h - 8.0),
            2.0,
            color,
        );
        ui.hit(id, *rect, Cursor::Pointer);
        if ui.is_clicked(id) {
            action = Some(PanelAction::Workspace(index as u8));
        }
    }

    // Pinned launchers.
    for (index, rect) in layout.pinned_rects.iter().enumerate() {
        let Some(task) = state.pinned.get(index) else {
            continue;
        };
        let id = hit_id(100 + index as u64);
        draw_task_button(ui, id, *rect, task, false, false, cfg);
        if ui.is_clicked(id) {
            action = Some(PanelAction::NewInstance);
        }
    }

    // Running windows.
    for (index, rect) in layout.task_rects.iter().enumerate() {
        let Some(task) = state.tasks.get(index) else {
            continue;
        };
        let id = hit_id(200 + index as u64);
        let active = state.active_window == Some(task.window);
        let hovered = state.hover_window == Some(task.window);
        draw_task_button(ui, id, *rect, task, active, hovered, cfg);
        if ui.is_clicked(id) {
            action = Some(if active {
                PanelAction::Activate(task.window)
            } else {
                PanelAction::Activate(task.window)
            });
        }
    }

    // Tray.
    let mut tray_x = layout.tray.x;
    // The assistant sits first in the tray: sparkles, like Siri's button.
    let assistant = Rect::new(tray_x, layout.tray.y, 26.0, height);
    let id = hit_id(6);
    if ui.is_hovered(id) || state.assistant_open {
        ui.canvas
            .fill_round(assistant.inset_xy(-2.0, 6.0), theme.radius, theme.surface_hover);
    }
    if let Some(box_) = assistant.square_centered(17.0) {
        icons::draw_with(
            &mut ui.canvas,
            Icon::Assistant,
            box_,
            theme.text,
            theme.accent,
        );
    }
    ui.hit(id, assistant, Cursor::Pointer);
    if ui.is_clicked(id) {
        action = Some(PanelAction::Assistant);
    }
    tray_x += 28.0;
    if cfg.panel.show_network {
        let icon = if state.wiring { Icon::Monitor } else if state.network { Icon::Wifi } else { Icon::WifiOff };
        let box_ = Rect::new(tray_x, layout.tray.y, 24.0, height);
        if let Some(square) = box_.square_centered(16.0) {
            icons::draw(&mut ui.canvas, icon, square, theme.text);
        }
        tray_x += 26.0;
    }
    if cfg.panel.show_volume {
        let box_ = Rect::new(tray_x, layout.tray.y, 24.0, height);
        let icon = if state.muted { Icon::VolumeMute } else { Icon::Volume };
        if let Some(square) = box_.square_centered(16.0) {
            icons::draw(&mut ui.canvas, icon, square, theme.text);
        }
        tray_x += 26.0;
    }
    if cfg.panel.show_battery {
        if let Some((level, charging)) = state.battery {
            let box_ = Rect::new(tray_x, layout.tray.y, 30.0, height);
            let icon = if charging {
                Icon::BatteryCharging(level)
            } else {
                Icon::Battery(level)
            };
            if let Some(square) = box_.square_centered(18.0) {
                icons::draw(&mut ui.canvas, icon, square, theme.text);
            }
        }
    }

    // Clock + date, clickable to open the calendar flyout.
    let clock_id = hit_id(2);
    let t = ui.t(clock_id);
    if state.calendar_open || t > 0.01 {
        ui.canvas.fill_round(
            layout.clock,
            theme.radius,
            theme.surface_hover.fade(if state.calendar_open { 1.0 } else { t }),
        );
    }
    ui.canvas
        .text_centered(layout.clock.with_height(height / 2.0), &state.time, 12.0, theme.text);
    ui.canvas.text_centered(
        Rect::new(layout.clock.x, height / 2.0 - 3.0, layout.clock.w, height / 2.0),
        &state.date,
        11.0,
        theme.text_secondary,
    );
    ui.hit(clock_id, layout.clock, Cursor::Pointer);
    if ui.is_clicked(clock_id) {
        action = Some(PanelAction::ToggleCalendar);
    }

    // Show desktop sliver on the trailing edge.
    let show_desktop_id = hit_id(3);
    if ui.is_hovered(show_desktop_id) || ui.is_pressed(show_desktop_id) {
        ui.canvas
            .fill_round(layout.show_desktop.inset_xy(0.0, 2.0), 2.0, theme.stroke_strong);
    }
    ui.hit(show_desktop_id, layout.show_desktop, Cursor::Pointer);
    if ui.is_clicked(show_desktop_id) {
        action = Some(PanelAction::ShowDesktop);
    }

    action
}

fn draw_task_button(
    ui: &mut Ui,
    id: HitId,
    rect: Rect,
    task: &TaskItem,
    active: bool,
    hovered: bool,
    cfg: &Config,
) {
    let theme = ui.theme.clone();
    let t = ui.t(id);
    if active || hovered || t > 0.01 {
        let amount = if active { 1.0 } else { t };
        ui.canvas.fill_round(
            rect,
            theme.radius,
            theme.surface_hover.fade(amount.max(0.35)),
        );
    }
    let size = cfg.panel.icon_size;
    if let Some(box_) = rect.square_centered(size) {
        match &task.icon {
            Some(pixmap) => ui.canvas.draw_image(
                pixmap,
                box_.inset(-1.0),
                if active { 6.0 } else { 4.0 },
            ),
            None => icons::draw(&mut ui.canvas, task.glyph, box_, theme.text),
        }
    }
    // Running indicator: the Windows 11 pill under the icon.
    if active {
        let pill = Rect::new(
            rect.center_x() - 8.0,
            rect.bottom() - 3.0,
            16.0,
            3.0,
        );
        ui.canvas.fill_round(pill, 1.5, theme.accent);
    }
    ui.hit(id, rect, Cursor::Pointer);
}

/// Where the preview cards for the hovering task should be placed, relative to
/// the panel's own window. The shell turns this into a popup surface.
#[derive(Debug, Clone)]
pub struct PreviewPlan {
    pub width: f32,
    pub height: f32,
    /// Offset of the popup's left edge from the panel's left edge.
    pub x: f32,
    pub cards: Vec<(u64, Rect)>,
}

pub fn plan_previews(
    panel_width: f32,
    panel_height: f32,
    state: &PanelState,
    cfg: &Config,
) -> Option<PreviewPlan> {
    let index = state
        .tasks
        .iter()
        .position(|task| Some(task.window) == state.hover_window)?;
    let layout = layout(panel_width, panel_height, state, cfg);
    let anchor = *layout.task_rects.get(index)?;

    let card_height = cfg.panel.thumbnail_height;
    let card_width = cfg
        .panel
        .thumbnail_max_width
        .min(card_height * 16.0 / 9.0)
        .max(120.0);
    let padding = 8.0;
    let gap = 6.0;
    // Up to four cards side by side, centred over the hovered button.
    let count = state.tasks.len().min(4);
    let width = count as f32 * (card_width + gap) - gap + padding * 2.0;
    let height = card_height + padding * 2.0 + 18.0;
    let x = (anchor.center_x() - width / 2.0).clamp(4.0, (panel_width - width - 4.0).max(4.0));

    let mut cards = Vec::new();
    for slot in 0..count {
        let card_x = padding + slot as f32 * (card_width + gap);
        cards.push((
            state.tasks[slot].window,
            Rect::new(card_x, padding, card_width, card_height + 18.0),
        ));
    }
    let _ = panel_height;
    Some(PreviewPlan {
        width,
        height,
        x,
        cards,
    })
}

/// Draw the preview popup: title, live thumbnail (when the backend provides one)
/// and close button.
pub fn draw_previews(
    ui: &mut Ui,
    plan: &PreviewPlan,
    state: &PanelState,
    thumbnails: &[(u64, Option<tiny_skia::Pixmap>)],
) -> Option<PanelAction> {
    let theme = ui.theme.clone();
    let bounds = ui.canvas.bounds();
    ui.canvas
        .shadow(bounds.inset(6.0), theme.radius_lg, 8.0, theme.shadow);
    let [top, bottom] = theme.mica_gradient();
    ui.canvas
        .gradient_round(bounds.inset(4.0), theme.radius_lg, top, bottom);
    ui.canvas
        .stroke_round(bounds.inset(4.0), theme.radius_lg, 1.0, theme.stroke);

    let mut action = None;
    for (index, (window, card)) in plan.cards.iter().enumerate() {
        let Some(task) = state.tasks.get(index) else {
            continue;
        };
        let card = card.inset(2.0);
        let id = hit_id(500 + index as u64);
        let active = state.active_window == Some(*window);
        if active || ui.is_hovered(id) {
            ui.canvas
                .fill_round(card.inset(-2.0), theme.radius, theme.surface_hover.fade(0.6));
        }
        let title_bar = Rect::new(card.x, card.y + 4.0, card.w, 18.0);
        let title = ui.canvas.ellipsize(&task.title, 12.0, card.w - 34.0);
        ui.canvas.text_in(title_bar, &title, 12.0, theme.text);

        let close_id = hit_id(600 + index as u64);
        let close_rect = Rect::new(card.right() - 22.0, card.y + 3.0, 20.0, 20.0);
        if ui.is_hovered(close_id) {
            ui.canvas
                .fill_round(close_rect, 4.0, theme.surface_hover);
        }
        if let Some(box_) = close_rect.square_centered(10.0) {
            icons::draw(&mut ui.canvas, Icon::Close, box_, theme.text_secondary);
        }
        ui.hit(close_id, close_rect, Cursor::Pointer);
        if ui.is_clicked(close_id) {
            action = Some(PanelAction::Close(*window));
        }

        let preview = Rect::new(
            card.x,
            card.y + 24.0,
            card.w,
            card.h - 26.0,
        );
        match thumbnails.iter().find(|(id, _)| id == window).and_then(|(_, p)| p.as_ref()) {
            Some(pixmap) => ui.canvas.draw_image(pixmap, preview, 6.0),
            None => {
                // Without a compositor screenshot the card shows the app icon,
                // so the preview is still useful.
                ui.canvas
                    .fill_round(preview, 6.0, theme.surface_alt.with_alpha(200));
                if let Some(box_) = preview.square_centered(36.0) {
                    match &task.icon {
                        Some(pixmap) => ui.canvas.draw_image(pixmap, box_, 8.0),
                        None => icons::draw(
                            &mut ui.canvas,
                            task.glyph,
                            box_,
                            theme.text_secondary,
                        ),
                    }
                }
            }
        }

        ui.hit(id, card, Cursor::Pointer);
        if ui.is_clicked(id) {
            action = Some(PanelAction::Activate(*window));
        }
    }
    action
}

/// Stable hit ids, namespaced so panel and popup ids never collide.
pub fn hit_id(slot: u64) -> HitId {
    0x5041_4e45_4c00 | slot
}

/// Paint an app icon for a flyout, cached by the shell.
pub fn icon_pixmap(icon: &str) -> Option<tiny_skia::Pixmap> {
    let path = vetro_core::apps::resolve_icon(icon)?;
    Canvas::load_png(&path)
}

/// The small tile used when an app has no PNG icon: a rounded square with the
/// first letter of its name.
pub fn letter_tile(ui: &mut Ui, rect: Rect, letter: char) {
    let theme = ui.theme.clone();
    ui.canvas.fill_round(rect, 6.0, theme.accent.fade(0.85));
    let text = letter.to_uppercase().to_string();
    ui.canvas.text_centered(rect, &text, rect.h * 0.5, theme.on_accent);
}
