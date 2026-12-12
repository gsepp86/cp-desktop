//! The start menu: search on top, a pinned grid, and an "All apps" list grouped
//! by category exactly like the XFCE whisker menu — with Windows 11 looks.
//!
//! The list scrolls by whole rows so nothing has to be clipped, which keeps the
//! renderer simple and the scrolling crisp.

use crate::canvas::Rect;
use crate::icons::{self, Icon};
use crate::widgets::{self, AppIcons, Cursor, Ui};
use vetro_core::apps::{AppEntry, Section};

pub const WIDTH: f32 = 640.0;
pub const HEIGHT: f32 = 664.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartView {
    Home,
    AllApps,
    Search,
}

pub enum StartAction {
    Launch(usize),
    NewInstance(usize),
    OpenSettings,
    OpenCalendar,
    Suspend,
    Restart,
    Shutdown,
    Close,
}

pub struct StartMenuState {
    pub view: StartView,
    pub query: String,
    pub results: Vec<usize>,
    pub categories: Vec<(Section, Vec<usize>)>,
    /// Indices into the app catalog.
    pub pinned: Vec<usize>,
    pub scroll_row: u32,
    pub selected: usize,
    pub power_open: bool,
    pub user: String,
    pub anim: f32,
    pub focus_search: bool,
}

impl Default for StartMenuState {
    fn default() -> Self {
        StartMenuState {
            view: StartView::Home,
            query: String::new(),
            results: Vec::new(),
            categories: Vec::new(),
            pinned: Vec::new(),
            scroll_row: 0,
            selected: 0,
            power_open: false,
            user: String::new(),
            anim: 0.0,
            focus_search: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Header(Section),
    App(usize),
}

pub fn rows(state: &StartMenuState) -> Vec<Row> {
    match state.view {
        StartView::Home => state.pinned.iter().map(|index| Row::App(*index)).collect(),
        StartView::Search => state.results.iter().map(|index| Row::App(*index)).collect(),
        StartView::AllApps => {
            let mut out = Vec::new();
            for (section, apps) in &state.categories {
                out.push(Row::Header(*section));
                out.extend(apps.iter().map(|index| Row::App(*index)));
            }
            out
        }
    }
}

fn body_bounds() -> Rect {
    Rect::new(24.0, 88.0, WIDTH - 48.0, 484.0)
}

pub fn visible_rows() -> u32 {
    (body_bounds().h / 34.0).floor() as u32
}

pub fn max_scroll(state: &StartMenuState) -> u32 {
    let total = rows(state).len() as u32;
    total.saturating_sub(visible_rows())
}

pub fn scroll(state: &mut StartMenuState, delta: i32) {
    let max = max_scroll(state);
    let next = state.scroll_row as i32 + delta;
    state.scroll_row = next.clamp(0, max as i32) as u32;
}

/// Recompute the search results and the grouping after the catalog or the query
/// changed.
pub fn refresh(state: &mut StartMenuState, apps: &[AppEntry]) {
    state.categories = vetro_core::apps::categorize(apps);
    state.results = vetro_core::apps::search(apps, &state.query);
    state.view = if state.query.trim().is_empty() {
        StartView::Home
    } else {
        StartView::Search
    };
    state.scroll_row = state.scroll_row.min(max_scroll(state));
    state.selected = 0;
}

pub fn set_query(state: &mut StartMenuState, apps: &[AppEntry], query: String) {
    state.query = query;
    refresh(state, apps);
}

/// Keyboard: arrows move the selection, Enter launches, Tab switches view,
/// Escape closes. Returns an action when one is triggered.
pub fn handle_key(
    state: &mut StartMenuState,
    apps: &[AppEntry],
    key: vetro_core::KeyPress,
) -> Option<StartAction> {
    use vetro_core::keys::sym;
    if !key.pressed {
        return None;
    }
    match key.keysym {
        sym::ESCAPE => {
            if state.power_open {
                state.power_open = false;
                return None;
            }
            if state.query.is_empty() {
                return Some(StartAction::Close);
            }
            set_query(state, apps, String::new());
            None
        }
        sym::RETURN | sym::KP_ENTER => {
            let list = rows(state);
            list.get(state.selected).and_then(|row| match row {
                Row::App(index) => Some(StartAction::Launch(*index)),
                Row::Header(_) => None,
            })
        }
        sym::TAB => {
            state.view = match state.view {
                StartView::AllApps => StartView::Home,
                _ => StartView::AllApps,
            };
            state.scroll_row = 0;
            state.selected = 0;
            None
        }
        sym::UP => {
            state.selected = state.selected.saturating_sub(1);
            if (state.selected as u32) < state.scroll_row {
                state.scroll_row = state.selected as u32;
            }
            None
        }
        sym::DOWN => {
            let total = rows(state).len();
            if total > 0 && state.selected + 1 < total {
                state.selected += 1;
            }
            let visible = visible_rows();
            if state.selected as u32 >= state.scroll_row + visible {
                state.scroll_row = (state.selected as u32 + 1).saturating_sub(visible);
            }
            None
        }
        sym::PAGE_DOWN => {
            scroll(state, visible_rows() as i32);
            None
        }
        sym::PAGE_UP => {
            scroll(state, -(visible_rows() as i32));
            None
        }
        sym::BACKSPACE => {
            let mut query = state.query.clone();
            query.pop();
            set_query(state, apps, query);
            None
        }
        _ => {
            if let Some(c) = key.text {
                if key.ctrl {
                    return None;
                }
                let mut query = state.query.clone();
                query.push(c);
                set_query(state, apps, query);
            }
            None
        }
    }
}

pub fn draw(
    ui: &mut Ui,
    state: &mut StartMenuState,
    apps: &[AppEntry],
    icons: &mut AppIcons,
) -> Option<StartAction> {
    let theme = ui.theme.clone();
    let bounds = ui.canvas.bounds();
    // Open animation: a small lift plus a fade, like the Windows 11 start menu.
    let anim = state.anim.clamp(0.0, 1.0);
    let lift = (1.0 - anim) * 10.0;
    let panel = bounds.inset(6.0).shifted(0.0, lift);

    ui.canvas
        .shadow(panel, theme.radius_lg, 10.0, theme.shadow.fade(anim));
    let [top, bottom] = theme.mica_gradient();
    ui.canvas
        .gradient_round(panel, theme.radius_lg, top.fade(anim), bottom.fade(anim));
    ui.canvas
        .stroke_round(panel, theme.radius_lg, 1.0, theme.stroke.fade(anim));

    let mut action = None;

    let search = Rect::new(panel.x + 24.0, panel.y + 20.0, panel.w - 48.0, 36.0);
    widgets::search_box(
        ui,
        0x5747_0001,
        search,
        &state.query,
        "Search apps, settings, or type “domani 15:00 dentista”",
    );
    if ui.is_clicked(0x5747_0001) {
        state.focus_search = true;
    }

    let body = body_bounds().shifted(panel.x - 6.0, panel.y - 6.0);
    match state.view {
        StartView::Home => draw_home(ui, state, apps, icons, body, &mut action),
        StartView::AllApps | StartView::Search => {
            draw_rows(ui, state, apps, icons, body, &mut action)
        }
    }

    draw_footer(ui, state, panel, &mut action);
    action
}

fn draw_footer(
    ui: &mut Ui,
    state: &mut StartMenuState,
    panel: Rect,
    action: &mut Option<StartAction>,
) {
    let theme = ui.theme.clone();
    let footer_y = panel.bottom() - 60.0;
    ui.canvas.line(
        panel.x + 24.0,
        footer_y,
        panel.right() - 24.0,
        footer_y,
        1.0,
        theme.stroke,
    );
    let avatar = Rect::new(panel.x + 24.0, footer_y + 12.0, 32.0, 32.0);
    ui.canvas.fill_round(avatar, 16.0, theme.accent.fade(0.9));
    let initial = state
        .user
        .chars()
        .next()
        .unwrap_or('V')
        .to_uppercase()
        .to_string();
    ui.canvas.text_centered(avatar, &initial, 14.0, theme.on_accent);
    let name = ui.canvas.ellipsize(&state.user, 13.0, panel.w - 180.0);
    ui.canvas.text_in(
        Rect::new(avatar.right() + 12.0, avatar.y, panel.w - 180.0, 32.0),
        &name,
        13.0,
        theme.text,
    );

    let power = Rect::new(panel.right() - 24.0 - 34.0, footer_y + 11.0, 34.0, 34.0);
    if ui.is_hovered(0x5747_0002) {
        ui.canvas.fill_round(power, theme.radius, theme.surface_hover);
    }
    if let Some(box_) = power.square_centered(18.0) {
        icons::draw(&mut ui.canvas, Icon::Power, box_, theme.text);
    }
    ui.hit(0x5747_0002, power, Cursor::Pointer);
    if ui.is_clicked(0x5747_0002) {
        state.power_open = !state.power_open;
    }

    if !state.power_open {
        return;
    }
    let menu_w = 172.0;
    let menu_h = 3.0 * 34.0 + 12.0;
    let menu = Rect::new(
        power.right() - menu_w,
        power.y - menu_h - 8.0,
        menu_w,
        menu_h,
    );
    ui.canvas.shadow(menu, theme.radius, 8.0, theme.shadow);
    ui.canvas.fill_round(menu, theme.radius, theme.surface_alt);
    ui.canvas
        .stroke_round(menu, theme.radius, 1.0, theme.stroke_strong);
    let entries = [
        (Icon::Moon, "Sleep", 0x5747_0010u64),
        (Icon::Power, "Restart", 0x5747_0011),
        (Icon::Power, "Shut down", 0x5747_0012),
    ];
    for (index, (icon, label, id)) in entries.iter().enumerate() {
        let row = Rect::new(
            menu.x + 6.0,
            menu.y + 6.0 + index as f32 * 34.0,
            menu.w - 12.0,
            30.0,
        );
        widgets::list_row(ui, *id, row, Some(*icon), label, None, false);
        if ui.is_clicked(*id) {
            *action = Some(match index {
                0 => StartAction::Suspend,
                1 => StartAction::Restart,
                _ => StartAction::Shutdown,
            });
            state.power_open = false;
        }
    }
}

fn draw_home(
    ui: &mut Ui,
    state: &mut StartMenuState,
    apps: &[AppEntry],
    icons: &mut AppIcons,
    body: Rect,
    action: &mut Option<StartAction>,
) {
    let theme = ui.theme.clone();
    widgets::section_header(ui, Rect::new(body.x, body.y - 18.0, body.w, 16.0), "Pinned");

    let columns = 6usize;
    let gap = 8.0;
    let cell_w = (body.w - gap * (columns - 1) as f32) / columns as f32;
    let cell_h = 92.0;
    let capacity = columns * 3;

    if state.pinned.is_empty() {
        ui.canvas.text_in(
            Rect::new(body.x, body.y + 20.0, body.w, 20.0),
            "No pinned apps yet — open All apps to add some",
            12.0,
            theme.text_secondary,
        );
    }

    for (slot, app_index) in state.pinned.iter().take(capacity).enumerate() {
        let Some(app) = apps.get(*app_index) else {
            continue;
        };
        let column = (slot % columns) as f32;
        let row = (slot / columns) as f32;
        let rect = Rect::new(
            body.x + column * (cell_w + gap),
            body.y + row * (cell_h + gap),
            cell_w,
            cell_h,
        );
        let id = 0x5747_2000 + slot as u64;
        let t = ui.t(id);
        if t > 0.01 || ui.is_pressed(id) {
            ui.canvas.fill_round(
                rect,
                theme.radius,
                theme.surface_alt.mix(theme.surface_hover, t.max(0.25)),
            );
        }
        let icon_box = Rect::new(rect.center_x() - 16.0, rect.y + 14.0, 32.0, 32.0);
        match icons.get(app.icon.as_deref()) {
            Some(pixmap) => ui.canvas.draw_image(&pixmap, icon_box, 6.0),
            None => {
                let letter = app.name.chars().next().unwrap_or('?');
                crate::panel::letter_tile(ui, icon_box, letter);
            }
        }
        let label = ui.canvas.ellipsize(&app.name, 11.5, cell_w - 10.0);
        ui.canvas.text_centered(
            Rect::new(rect.x + 4.0, rect.y + 54.0, rect.w - 8.0, 26.0),
            &label,
            11.5,
            theme.text,
        );
        ui.hit(id, rect, Cursor::Pointer);
        if ui.is_clicked(id) {
            *action = Some(StartAction::Launch(*app_index));
        }
    }

    // Quick access row under the grid.
    let row_y = body.y + 3.0 * (cell_h + gap) + 8.0;
    let buttons = [
        (Icon::Grid, "All apps", 0x5747_0030u64),
        (Icon::Calendar, "Calendar", 0x5747_0031),
        (Icon::Settings, "Settings", 0x5747_0032),
    ];
    let button_w = (body.w - gap * 2.0) / 3.0;
    for (index, (icon, label, id)) in buttons.iter().enumerate() {
        let rect = Rect::new(
            body.x + index as f32 * (button_w + gap),
            row_y,
            button_w,
            40.0,
        );
        widgets::button(ui, *id, rect, label, Some(*icon));
        if ui.is_clicked(*id) {
            *action = Some(match index {
                0 => {
                    state.view = StartView::AllApps;
                    state.scroll_row = 0;
                    state.selected = 0;
                    continue;
                }
                1 => StartAction::OpenCalendar,
                _ => StartAction::OpenSettings,
            });
        }
    }
}

fn draw_rows(
    ui: &mut Ui,
    state: &StartMenuState,
    apps: &[AppEntry],
    icons: &mut AppIcons,
    body: Rect,
    action: &mut Option<StartAction>,
) {
    let theme = ui.theme.clone();
    let list = rows(state);
    let header = match state.view {
        StartView::Search => format!("Best matches for “{}”", state.query),
        StartView::AllApps => "All apps".to_string(),
        StartView::Home => "Pinned".to_string(),
    };
    ui.canvas.text_in(
        Rect::new(body.x, body.y - 18.0, body.w, 16.0),
        &header,
        11.0,
        theme.text_secondary,
    );
    let visible = visible_rows() as usize;
    let start = state.scroll_row as usize;
    let row_height = 34.0;
    for (offset, row) in list.iter().skip(start).take(visible).enumerate() {
        let index = start + offset;
        let rect = Rect::new(
            body.x,
            body.y + offset as f32 * row_height,
            body.w,
            row_height - 2.0,
        );
        match row {
            Row::Header(section) => {
                widgets::section_header(ui, rect, section.label());
            }
            Row::App(app_index) => {
                let Some(app) = apps.get(*app_index) else {
                    continue;
                };
                let id = 0x5747_1000 + index as u64;
                let pixmap = icons.get(app.icon.as_deref());
                let selected = state.selected == index;
                widgets::list_row(
                    ui,
                    id,
                    rect,
                    None,
                    &app.name,
                    app.generic_name.as_deref(),
                    selected,
                );
                let icon_box = Rect::new(rect.x + 10.0, rect.y + 5.0, 24.0, 24.0);
                match pixmap {
                    Some(pixmap) => ui.canvas.draw_image(&pixmap, icon_box, 5.0),
                    None => {
                        let letter = app.name.chars().next().unwrap_or('?');
                        crate::panel::letter_tile(ui, icon_box, letter);
                    }
                }
                if ui.is_clicked(id) {
                    *action = Some(StartAction::Launch(*app_index));
                }
            }
        }
    }
    widgets::scrollbar(ui, body, state.scroll_row, visible as u32, list.len() as u32);
}
