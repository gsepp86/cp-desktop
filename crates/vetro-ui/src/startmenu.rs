//! The start menu, in two styles that both open **attached to the bar** — no
//! gap, square bottom corners, mica background.
//!
//! * [`StartMenuStyle::Windows`] — search on top, pinned grid, All apps grouped
//!   by category, footer with the user and the power button.
//! * [`StartMenuStyle::Whisker`] — the XFCE whisker idea reduced to its bones:
//!   categories in a left column, the apps of the selected category on the
//!   right, and a strip of favourite apps along the bottom.

use crate::canvas::Rect;
use crate::icons::{self, Icon};
use crate::widgets::{self, AppIcons, Cursor, Ui};
use vetro_core::apps::{AppEntry, Section};
use vetro_core::config::StartMenuStyle;
use vetro_core::i18n::{tr, Lang};

pub use vetro_core::config::StartMenuStyle as MenuStyle;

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
    /// Indices into the app catalog, reused as the favourites strip.
    pub pinned: Vec<usize>,
    pub scroll_row: u32,
    pub selected: usize,
    /// Whisker: `None` means "All"; otherwise the section on the left.
    pub category: Option<Section>,
    pub power_open: bool,
    pub user: String,
    pub anim: f32,
    pub focus_search: bool,
    pub lang: Lang,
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
            category: None,
            power_open: false,
            user: String::new(),
            anim: 0.0,
            focus_search: true,
            lang: Lang::En,
        }
    }
}

/// Size of the flyout for each style, in logical pixels.
pub fn size(style: StartMenuStyle) -> (f32, f32) {
    match style {
        StartMenuStyle::Windows => (640.0, 664.0),
        StartMenuStyle::Whisker => (560.0, 480.0),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Header(Section),
    App(usize),
}

pub fn rows(state: &StartMenuState, style: StartMenuStyle) -> Vec<Row> {
    match style {
        StartMenuStyle::Whisker => {
            let mut out = Vec::new();
            for (section, apps) in &state.categories {
                if state.category.map(|wanted| wanted == *section).unwrap_or(true) {
                    out.extend(apps.iter().map(|index| Row::App(*index)));
                }
            }
            out
        }
        StartMenuStyle::Windows => match state.view {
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
        },
    }
}

/// Visible list rows for a style: the row height is shared by both layouts.
pub fn visible_rows(style: StartMenuStyle) -> u32 {
    match style {
        StartMenuStyle::Windows => 14,
        StartMenuStyle::Whisker => 9,
    }
}

pub fn max_scroll(state: &StartMenuState, style: StartMenuStyle) -> u32 {
    let total = rows(state, style).len() as u32;
    total.saturating_sub(visible_rows(style))
}

pub fn scroll(state: &mut StartMenuState, style: StartMenuStyle, delta: i32) {
    let max = max_scroll(state, style);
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
    state.scroll_row = 0;
    state.selected = 0;
}

pub fn set_query(state: &mut StartMenuState, apps: &[AppEntry], query: String) {
    state.query = query;
    refresh(state, apps);
}

/// Keyboard: arrows move the selection, Enter launches, Tab switches view,
/// Escape closes.
pub fn handle_key(
    state: &mut StartMenuState,
    apps: &[AppEntry],
    style: StartMenuStyle,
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
            let list = rows(state, style);
            list.get(state.selected).and_then(|row| match row {
                Row::App(index) => Some(StartAction::Launch(*index)),
                Row::Header(_) => None,
            })
        }
        sym::TAB if style == StartMenuStyle::Windows => {
            state.view = match state.view {
                StartView::AllApps => StartView::Home,
                _ => StartView::AllApps,
            };
            state.scroll_row = 0;
            state.selected = 0;
            None
        }
        sym::LEFT if style == StartMenuStyle::Whisker => {
            // Walk the category column instead of the app list.
            let mut all: Vec<Option<Section>> = vec![None];
            all.extend(state.categories.iter().map(|(section, _)| Some(*section)));
            let current = all
                .iter()
                .position(|entry| *entry == state.category)
                .unwrap_or(0);
            state.category = all[(current + all.len() - 1) % all.len()];
            state.scroll_row = 0;
            state.selected = 0;
            None
        }
        sym::RIGHT if style == StartMenuStyle::Whisker => {
            let mut all: Vec<Option<Section>> = vec![None];
            all.extend(state.categories.iter().map(|(section, _)| Some(*section)));
            let current = all
                .iter()
                .position(|entry| *entry == state.category)
                .unwrap_or(0);
            state.category = all[(current + 1) % all.len()];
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
            let total = rows(state, style).len();
            if total > 0 && state.selected + 1 < total {
                state.selected += 1;
            }
            let visible = visible_rows(style);
            if state.selected as u32 >= state.scroll_row + visible {
                state.scroll_row = (state.selected as u32 + 1).saturating_sub(visible);
            }
            None
        }
        sym::PAGE_DOWN => {
            scroll(state, style, visible_rows(style) as i32);
            None
        }
        sym::PAGE_UP => {
            scroll(state, style, -(visible_rows(style) as i32));
            None
        }
        sym::BACKSPACE if style == StartMenuStyle::Windows => {
            let mut query = state.query.clone();
            query.pop();
            set_query(state, apps, query);
            None
        }
        _ => {
            if style == StartMenuStyle::Windows {
                if let Some(c) = key.text {
                    if !key.ctrl {
                        let mut query = state.query.clone();
                        query.push(c);
                        set_query(state, apps, query);
                    }
                }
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
    style: StartMenuStyle,
) -> Option<StartAction> {
    match style {
        StartMenuStyle::Windows => draw_windows(ui, state, apps, icons),
        StartMenuStyle::Whisker => draw_whisker(ui, state, apps, icons),
    }
}

/// Shared mica background for the attached flyouts.
fn draw_shell(ui: &mut Ui, state: &StartMenuState, radius: f32) {
    let theme = ui.theme.clone();
    let bounds = ui.canvas.bounds();
    let anim = state.anim.clamp(0.0, 1.0);
    let [top, bottom] = theme.mica_gradient();
    // No inset and no shadow: the flyout starts exactly where the bar ends.
    ui.canvas
        .gradient_round_top(bounds, radius, top.fade(anim), bottom.fade(anim));
    ui.canvas
        .stroke_round_top(bounds, radius, 1.0, theme.stroke.fade(anim));
}

fn draw_windows(
    ui: &mut Ui,
    state: &mut StartMenuState,
    apps: &[AppEntry],
    icons: &mut AppIcons,
) -> Option<StartAction> {
    let theme = ui.theme.clone();
    let lang = state.lang;
    let radius = theme.radius_lg;
    draw_shell(ui, state, radius);

    let bounds = ui.canvas.bounds();
    let mut action = None;

    let search = Rect::new(24.0, 18.0, bounds.w - 48.0, 36.0);
    widgets::search_box(ui, 0x5747_0001, search, &state.query, tr(lang, "shell.search"));
    if ui.is_clicked(0x5747_0001) {
        state.focus_search = true;
    }

    let body = Rect::new(24.0, search.bottom() + 26.0, bounds.w - 48.0, 484.0);
    match state.view {
        StartView::Home => draw_home(ui, state, apps, icons, body, &mut action),
        StartView::AllApps | StartView::Search => {
            draw_rows(ui, state, apps, icons, body, &mut action)
        }
    }

    draw_footer(ui, state, &mut action);
    action
}

/// The minimal menu: categories, apps, favourites.
fn draw_whisker(
    ui: &mut Ui,
    state: &mut StartMenuState,
    apps: &[AppEntry],
    icons: &mut AppIcons,
) -> Option<StartAction> {
    let theme = ui.theme.clone();
    let lang = state.lang;
    let radius = theme.radius;
    draw_shell(ui, state, radius);

    let bounds = ui.canvas.bounds();
    let mut action = None;

    let favourites_height = 56.0;
    let body = Rect::new(
        0.0,
        0.0,
        bounds.w,
        (bounds.h - favourites_height).max(0.0),
    );

    // Left column: All + one entry per non-empty section.
    let rail_width = 168.0_f32.min(bounds.w * 0.38);
    ui.canvas.fill_rect(
        Rect::new(0.0, 0.0, rail_width, body.h),
        theme.surface.fade(0.55),
    );
    let mut y = 10.0;
    let mut entries: Vec<(Option<Section>, &str)> = vec![(None, tr(lang, "shell.all"))];
    for (section, _) in &state.categories {
        entries.push((Some(*section), section.label()));
    }
    for (slot, (section, label)) in entries.iter().enumerate() {
        let rect = Rect::new(6.0, y, rail_width - 12.0, 28.0);
        let id = 0x5748_0000 + slot as u64;
        let selected = state.category == *section;
        let hovered = ui.is_hovered(id);
        if selected || hovered {
            ui.canvas.fill_round(
                rect,
                4.0,
                if selected { theme.surface_hover } else { theme.surface_alt },
            );
        }
        if selected {
            ui.canvas.fill_round(
                Rect::new(rect.x, rect.center_y() - 7.0, 2.5, 14.0),
                1.25,
                theme.accent,
            );
        }
        ui.canvas.text_in(
            Rect::new(rect.x + 10.0, rect.y, rect.w - 14.0, rect.h),
            label,
            12.0,
            if selected { theme.text } else { theme.text_secondary },
        );
        ui.hit(id, rect, Cursor::Pointer);
        if ui.is_clicked(id) {
            state.category = *section;
            state.scroll_row = 0;
            state.selected = 0;
        }
        y += 30.0;
    }

    // Right column: the apps of the selected category.
    let list = Rect::new(
        rail_width + 8.0,
        8.0,
        (bounds.w - rail_width - 16.0).max(1.0),
        (body.h - 16.0).max(1.0),
    );
    let row_height = 32.0;
    let visible = (list.h / row_height).floor().max(1.0) as usize;
    let entries = rows(state, StartMenuStyle::Whisker);
    let start = (state.scroll_row as usize).min(entries.len());
    for (offset, row) in entries.iter().skip(start).take(visible).enumerate() {
        let index = start + offset;
        let Row::App(app_index) = row else {
            continue;
        };
        let Some(app) = apps.get(*app_index) else {
            continue;
        };
        let rect = Rect::new(list.x, list.y + offset as f32 * row_height, list.w, row_height - 2.0);
        let id = 0x5748_1000 + index as u64;
        let selected = state.selected == index;
        if selected || ui.is_hovered(id) {
            ui.canvas.fill_round(
                rect,
                4.0,
                if selected { theme.surface_hover } else { theme.surface_alt },
            );
        }
        let icon_box = Rect::new(rect.x + 6.0, rect.y + 5.0, 20.0, 20.0);
        match icons.get(app.icon.as_deref()) {
            Some(pixmap) => ui.canvas.draw_image(&pixmap, icon_box, 4.0),
            None => crate::panel::letter_tile(ui, icon_box, app.name.chars().next().unwrap_or('?')),
        }
        let label = ui.canvas.ellipsize(&app.name, 12.0, rect.w - 42.0);
        ui.canvas.text_in(
            Rect::new(rect.x + 32.0, rect.y, rect.w - 38.0, rect.h),
            &label,
            12.0,
            theme.text,
        );
        ui.hit(id, rect, Cursor::Pointer);
        if ui.is_clicked(id) {
            action = Some(StartAction::Launch(*app_index));
        }
    }
    widgets::scrollbar(
        ui,
        list,
        state.scroll_row,
        visible as u32,
        entries.len() as u32,
    );

    // Favourites strip along the bottom, like the whisker menu's launchers.
    let strip = Rect::new(
        0.0,
        bounds.h - favourites_height,
        bounds.w,
        favourites_height,
    );
    ui.canvas
        .fill_rect(strip, theme.surface_alt.fade(0.35));
    ui.canvas.line(strip.x, strip.y, strip.right(), strip.y, 1.0, theme.stroke);
    let mut x = 10.0;
    for (slot, app_index) in state.pinned.iter().take(10).enumerate() {
        let Some(app) = apps.get(*app_index) else {
            continue;
        };
        let tile = Rect::new(x, strip.y + 12.0, 32.0, 32.0);
        let id = 0x5748_2000 + slot as u64;
        if ui.is_hovered(id) {
            ui.canvas.fill_round(tile.inset(-3.0), 5.0, theme.surface_hover);
        }
        match icons.get(app.icon.as_deref()) {
            Some(pixmap) => ui.canvas.draw_image(&pixmap, tile, 5.0),
            None => crate::panel::letter_tile(ui, tile, app.name.chars().next().unwrap_or('?')),
        }
        ui.hit(id, tile.inset(-3.0), Cursor::Pointer);
        if ui.is_clicked(id) {
            action = Some(StartAction::Launch(*app_index));
        }
        x += 40.0;
        if x > bounds.w - 120.0 {
            break;
        }
    }

    // Power and settings on the far right of the strip.
    let power = Rect::new(bounds.w - 42.0, strip.y + 14.0, 28.0, 28.0);
    if ui.is_hovered(0x5748_3000) {
        ui.canvas.fill_round(power, 4.0, theme.surface_hover);
    }
    if let Some(box_) = power.square_centered(16.0) {
        icons::draw(&mut ui.canvas, Icon::Power, box_, theme.text);
    }
    ui.hit(0x5748_3000, power, Cursor::Pointer);
    if ui.is_clicked(0x5748_3000) {
        state.power_open = !state.power_open;
    }
    let settings = Rect::new(bounds.w - 76.0, strip.y + 14.0, 28.0, 28.0);
    if ui.is_hovered(0x5748_3001) {
        ui.canvas.fill_round(settings, 4.0, theme.surface_hover);
    }
    if let Some(box_) = settings.square_centered(16.0) {
        icons::draw(&mut ui.canvas, Icon::Settings, box_, theme.text);
    }
    ui.hit(0x5748_3001, settings, Cursor::Pointer);
    if ui.is_clicked(0x5748_3001) {
        action = Some(StartAction::OpenSettings);
    }

    if state.power_open {
        draw_power_menu(ui, state, Rect::new(bounds.w - 176.0, strip.y - 116.0, 168.0, 110.0), &mut action);
    }

    action
}

fn draw_power_menu(
    ui: &mut Ui,
    state: &mut StartMenuState,
    menu: Rect,
    action: &mut Option<StartAction>,
) {
    let theme = ui.theme.clone();
    let lang = state.lang;
    ui.canvas.shadow(menu, theme.radius, 6.0, theme.shadow);
    ui.canvas.fill_round(menu, theme.radius, theme.surface_alt);
    ui.canvas
        .stroke_round(menu, theme.radius, 1.0, theme.stroke_strong);
    let entries = [
        (Icon::Moon, tr(lang, "shell.sleep"), 0x5747_0010u64),
        (Icon::Power, tr(lang, "shell.restart"), 0x5747_0011),
        (Icon::Power, tr(lang, "shell.shutdown"), 0x5747_0012),
    ];
    for (index, (icon, label, id)) in entries.iter().enumerate() {
        let row = Rect::new(
            menu.x + 5.0,
            menu.y + 5.0 + index as f32 * 34.0,
            menu.w - 10.0,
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

fn draw_footer(ui: &mut Ui, state: &mut StartMenuState, action: &mut Option<StartAction>) {
    let theme = ui.theme.clone();
    let lang = state.lang;
    let panel = ui.canvas.bounds();
    let footer_y = panel.bottom() - 58.0;
    ui.canvas.line(
        24.0,
        footer_y,
        panel.right() - 24.0,
        footer_y,
        1.0,
        theme.stroke,
    );
    let avatar = Rect::new(24.0, footer_y + 12.0, 32.0, 32.0);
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
    let menu = Rect::new(
        power.right() - 172.0,
        power.y - 110.0,
        172.0,
        102.0,
    );
    let _ = lang;
    draw_power_menu(ui, state, menu, action);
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
    let lang = state.lang;
    widgets::section_header(
        ui,
        Rect::new(body.x, body.y - 18.0, body.w, 16.0),
        tr(lang, "shell.pinned"),
    );

    let columns = 6usize;
    let gap = 8.0;
    let cell_w = (body.w - gap * (columns - 1) as f32) / columns as f32;
    let cell_h = 92.0;
    let capacity = columns * 3;

    if state.pinned.is_empty() {
        ui.canvas.text_in(
            Rect::new(body.x, body.y + 20.0, body.w, 20.0),
            tr(lang, "shell.empty"),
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
            None => crate::panel::letter_tile(ui, icon_box, app.name.chars().next().unwrap_or('?')),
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

    let row_y = body.y + 3.0 * (cell_h + gap) + 8.0;
    let buttons = [
        (Icon::Grid, tr(lang, "shell.allapps"), 0x5747_0030u64),
        (Icon::Calendar, tr(lang, "nav.calendar"), 0x5747_0031),
        (Icon::Settings, tr(lang, "nav.about"), 0x5747_0032),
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
    let lang = state.lang;
    let list = rows(state, StartMenuStyle::Windows);
    let header = match state.view {
        StartView::Search => format!("{} “{}”", tr(lang, "shell.matches"), state.query),
        StartView::AllApps => tr(lang, "shell.allapps").to_string(),
        StartView::Home => tr(lang, "shell.pinned").to_string(),
    };
    ui.canvas.text_in(
        Rect::new(body.x, body.y - 18.0, body.w, 16.0),
        &header,
        11.0,
        theme.text_secondary,
    );
    let visible = visible_rows(StartMenuStyle::Windows) as usize;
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
                    None => crate::panel::letter_tile(
                        ui,
                        icon_box,
                        app.name.chars().next().unwrap_or('?'),
                    ),
                }
                if ui.is_clicked(id) {
                    *action = Some(StartAction::Launch(*app_index));
                }
            }
        }
    }
    widgets::scrollbar(ui, body, state.scroll_row, visible as u32, list.len() as u32);
}
