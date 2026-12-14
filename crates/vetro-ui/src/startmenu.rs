//! The start menu, in three styles. Windows and Whisker open **attached to the
//! bar** — no gap, square bottom corners, mica background. The macOS theme
//! lifts the flyout by a small gap and rounds all four corners.
//!
//! * [`StartMenuStyle::Windows`] — search on top, pinned grid, All apps grouped
//!   by category, footer with the user and the power button.
//! * [`StartMenuStyle::Whisker`] — the XFCE whisker idea reduced to its bones:
//!   categories in a left column, the apps of the selected category on the
//!   right, and a strip of favourite apps along the bottom.
//! * [`StartMenuStyle::Launchpad`] — the macOS grid: icon pages, search on top,
//!   page dots and a trash can that uninstalls the apps you put in it.

use crate::canvas::Rect;
use crate::icons::{self, Icon};
use crate::widgets::{self, AppIcons, Cursor, Ui};
use vetro_core::apps::{AppEntry, Section};
use vetro_core::config::StartMenuStyle;
use vetro_core::i18n::{tr, Lang};
use vetro_core::theme::Rgba;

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
    /// The Launchpad's trash: uninstall these apps (Flatpak/Snap) or hide them.
    Uninstall(Vec<usize>),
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
    /// Launchpad: current page, edit mode, and the apps queued for removal.
    pub page: usize,
    pub editing: bool,
    pub trash: Vec<usize>,
    pub trash_open: bool,
    /// The macOS theme floats the flyout above the bar instead of touching it.
    pub detached: bool,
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
            page: 0,
            editing: false,
            trash: Vec::new(),
            trash_open: false,
            detached: false,
        }
    }
}

/// Size of the flyout for each style, in logical pixels.
pub fn size(style: StartMenuStyle) -> (f32, f32) {
    match style {
        StartMenuStyle::Windows => (640.0, 664.0),
        StartMenuStyle::Whisker => (560.0, 480.0),
        StartMenuStyle::Launchpad => (900.0, 560.0),
    }
}

/// [`size`] clamped to the space actually available, so the flyout never
/// asks for more than the screen (minus whatever margin the caller keeps).
pub fn size_clamped(style: StartMenuStyle, max_w: f32, max_h: f32) -> (f32, f32) {
    let (width, height) = size(style);
    (width.min(max_w.max(0.0)), height.min(max_h.max(0.0)))
}

/// Longest search query kept, in characters; longer input is truncated.
pub const MAX_QUERY_CHARS: usize = 128;

fn cap_query(query: &str) -> String {
    query.chars().take(MAX_QUERY_CHARS).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Header(Section),
    App(usize),
}

pub fn rows(state: &StartMenuState, style: StartMenuStyle) -> Vec<Row> {
    match style {
        StartMenuStyle::Launchpad => {
            // A search narrows the grid; otherwise every app, in pages.
            let source: Vec<usize> = if state.query.trim().is_empty() {
                state
                    .categories
                    .iter()
                    .flat_map(|(_, apps)| apps.iter().copied())
                    .collect()
            } else {
                state.results.clone()
            };
            source
                .into_iter()
                .filter(|index| !state.trash.contains(index))
                .map(Row::App)
                .collect()
        }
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
        StartMenuStyle::Launchpad => LAUNCHPAD_COLUMNS as u32 * LAUNCHPAD_ROWS as u32,
    }
}

/// The grid of icons on one Launchpad page.
pub const LAUNCHPAD_COLUMNS: usize = 7;
pub const LAUNCHPAD_ROWS: usize = 3;

pub fn page_count(state: &StartMenuState, style: StartMenuStyle) -> usize {
    if style != StartMenuStyle::Launchpad {
        return 1;
    }
    let total = rows(state, style).len();
    let capacity = LAUNCHPAD_COLUMNS * LAUNCHPAD_ROWS;
    total.div_ceil(capacity.max(1)).max(1)
}

pub fn max_scroll(state: &StartMenuState, style: StartMenuStyle) -> u32 {
    if style == StartMenuStyle::Launchpad {
        return 0;
    }
    let total = rows(state, style).len() as u32;
    total.saturating_sub(visible_rows(style))
}

pub fn scroll(state: &mut StartMenuState, style: StartMenuStyle, delta: i32) {
    if style == StartMenuStyle::Launchpad {
        let pages = page_count(state, style);
        let next = state.page as i32 + delta.signum();
        state.page = next.clamp(0, pages.saturating_sub(1) as i32) as usize;
        let total = rows(state, style).len();
        sync_launchpad_selection(state, total);
        return;
    }
    let max = max_scroll(state, style);
    let next = state.scroll_row as i32 + delta;
    state.scroll_row = next.clamp(0, max as i32) as u32;
}

/// Recompute the search results and the grouping after the catalog or the query
/// changed.
pub fn refresh(state: &mut StartMenuState, apps: &[AppEntry]) {
    if state.query.chars().count() > MAX_QUERY_CHARS {
        state.query = cap_query(&state.query.clone());
    }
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
    state.query = cap_query(&query);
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
    if style == StartMenuStyle::Launchpad {
        return handle_launchpad_key(state, apps, key);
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
                    if !key.ctrl && state.query.chars().count() < MAX_QUERY_CHARS {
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
    // Modal: clicks on the flyout background must not fall through to
    // whatever was drawn (and hit-registered) before it. Controls drawn
    // by the style handlers register after this and still win.
    ui.block(ui.canvas.bounds());
    match style {
        StartMenuStyle::Windows => draw_windows(ui, state, apps, icons),
        StartMenuStyle::Whisker => draw_whisker(ui, state, apps, icons),
        StartMenuStyle::Launchpad => draw_launchpad(ui, state, apps, icons),
    }
}

/// The macOS grid: arrow keys walk the icons, Enter launches, Escape leaves
/// Edit mode before it closes the menu.
fn handle_launchpad_key(
    state: &mut StartMenuState,
    apps: &[AppEntry],
    key: vetro_core::KeyPress,
) -> Option<StartAction> {
    use vetro_core::keys::sym;
    let list = rows(state, StartMenuStyle::Launchpad);
    match key.keysym {
        sym::ESCAPE => {
            if state.trash_open {
                state.trash_open = false;
            } else if state.editing {
                state.editing = false;
            } else if !state.query.is_empty() {
                set_query(state, apps, String::new());
            } else {
                return Some(StartAction::Close);
            }
            None
        }
        sym::RETURN | sym::KP_ENTER => {
            // Launch the highlighted icon on the page being shown, never a
            // stale selection left on another page.
            sync_launchpad_selection(state, list.len());
            list.get(state.selected).and_then(|row| match row {
                Row::App(index) => Some(StartAction::Launch(*index)),
                Row::Header(_) => None,
            })
        }
        sym::LEFT => {
            state.selected = state.selected.saturating_sub(1);
            keep_page_visible(state);
            None
        }
        sym::RIGHT => {
            if !list.is_empty() && state.selected + 1 < list.len() {
                state.selected += 1;
            }
            keep_page_visible(state);
            None
        }
        sym::UP => {
            state.selected = state.selected.saturating_sub(LAUNCHPAD_COLUMNS);
            keep_page_visible(state);
            None
        }
        sym::DOWN => {
            let next = state.selected + LAUNCHPAD_COLUMNS;
            if next < list.len() {
                state.selected = next;
            }
            keep_page_visible(state);
            None
        }
        sym::PAGE_DOWN => {
            let pages = page_count(state, StartMenuStyle::Launchpad);
            state.page = (state.page + 1).min(pages - 1);
            sync_launchpad_selection(state, list.len());
            None
        }
        sym::PAGE_UP => {
            state.page = state.page.saturating_sub(1);
            sync_launchpad_selection(state, list.len());
            None
        }
        sym::BACKSPACE => {
            let mut query = state.query.clone();
            query.pop();
            set_query(state, apps, query);
            state.page = 0;
            None
        }
        _ => {
            if let Some(c) = key.text {
                if !key.ctrl && !key.alt && state.query.chars().count() < MAX_QUERY_CHARS {
                    let mut query = state.query.clone();
                    query.push(c);
                    set_query(state, apps, query);
                    state.page = 0;
                }
            }
            None
        }
    }
}

/// After a keyboard move, bring the selected icon's page into view.
fn keep_page_visible(state: &mut StartMenuState) {
    let capacity = LAUNCHPAD_COLUMNS * LAUNCHPAD_ROWS;
    state.page = state.selected / capacity;
}

/// Keep the keyboard selection on the page being shown: after a page
/// change by dots, wheel or PageUp/PageDown (or a stale selection past
/// the end of a narrowed list) the highlight moves to the first icon of
/// the current page, so Enter launches what is highlighted.
fn sync_launchpad_selection(state: &mut StartMenuState, total: usize) {
    let capacity = LAUNCHPAD_COLUMNS * LAUNCHPAD_ROWS;
    let pages = total.div_ceil(capacity).max(1);
    state.page = state.page.min(pages - 1);
    if total == 0 {
        state.selected = 0;
        return;
    }
    let start = state.page * capacity;
    if state.selected < start || state.selected >= (start + capacity).min(total) {
        state.selected = start.min(total - 1);
    }
}

/// Shared mica background for the flyouts.
fn draw_shell(ui: &mut Ui, state: &StartMenuState, radius: f32) {
    let theme = ui.theme.clone();
    let bounds = ui.canvas.bounds();
    let anim = state.anim.clamp(0.0, 1.0);
    let [top, bottom] = theme.mica_gradient();
    if state.detached {
        // macOS: the flyout floats above the bar, so it is rounded on all four
        // corners and casts a soft shadow inside its own surface.
        ui.canvas
            .shadow(bounds.inset(7.0), radius, 7.0, theme.shadow.fade(anim));
        ui.canvas
            .gradient_round(bounds, radius, top.fade(anim), bottom.fade(anim));
        ui.canvas
            .stroke_round(bounds.inset(0.5), radius, 1.0, theme.stroke.fade(anim));
        return;
    }
    // No inset and no shadow: the flyout starts exactly where the bar ends.
    ui.canvas
        .gradient_round_top(bounds, radius, top.fade(anim), bottom.fade(anim));
    ui.canvas
        .stroke_round_top(bounds, radius, 1.0, theme.stroke.fade(anim));
}

/// The Launchpad: icon pages on a floating glass card, a search box on top and
/// a trash can in the corner. In Edit mode every icon shows a ✕ that puts the
/// app in the trash; emptying the trash uninstalls it.
fn draw_launchpad(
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

    let pad = 26.0;
    let inner = Rect::new(pad, pad - 4.0, bounds.w - pad * 2.0, bounds.h - pad * 2.0 + 4.0);

    // Search, centred on top like the Launchpad.
    let search_w = (inner.w * 0.4).clamp(240.0, 360.0);
    let search = Rect::new(inner.center_x() - search_w / 2.0, inner.y, search_w, 30.0);
    widgets::search_box(
        ui,
        0x5749_0001,
        search,
        &state.query,
        tr(lang, "launchpad.search"),
    );
    if ui.is_clicked(0x5749_0001) {
        state.focus_search = true;
    }

    // Grid: 7 columns by 3 rows per page.
    let footer = 48.0;
    let grid = Rect::new(
        inner.x,
        search.bottom() + 14.0,
        inner.w,
        (inner.bottom() - footer - (search.bottom() + 14.0)).max(1.0),
    );
    let columns = LAUNCHPAD_COLUMNS;
    let cell_w = grid.w / columns as f32;
    let cell_h = grid.h / LAUNCHPAD_ROWS as f32;

    let list = rows(state, StartMenuStyle::Launchpad);
    let pages = page_count(state, StartMenuStyle::Launchpad);
    sync_launchpad_selection(state, list.len());
    let capacity = columns * LAUNCHPAD_ROWS;
    let start = (state.page * capacity).min(list.len());

    for (offset, row) in list.iter().skip(start).take(capacity).enumerate() {
        let index = start + offset;
        let Row::App(app_index) = row else {
            continue;
        };
        let Some(app) = apps.get(*app_index) else {
            continue;
        };
        let column = (offset % columns) as f32;
        let line = (offset / columns) as f32;
        let cell = Rect::new(
            grid.x + column * cell_w,
            grid.y + line * cell_h,
            cell_w,
            cell_h,
        );
        let tile_size = (cell_w.min(cell_h) - 34.0).clamp(40.0, 72.0);
        let tile = Rect::new(
            cell.center_x() - tile_size / 2.0,
            cell.y + 10.0,
            tile_size,
            tile_size,
        );
        let id = 0x5749_1000 + index as u64;
        let selected = state.selected == index;
        if selected {
            // Keyboard selection: a solid highlight with an accent ring,
            // distinct from the softer hover wash.
            ui.canvas
                .fill_round(tile.inset(-9.0), 18.0, theme.surface_hover);
            ui.canvas
                .stroke_round(tile.inset(-9.0), 18.0, 1.5, theme.accent);
        } else if ui.t(id) > 0.01 || ui.is_pressed(id) {
            ui.canvas
                .fill_round(tile.inset(-9.0), 18.0, theme.surface_hover.fade(0.5));
        }
        match icons.get(app.icon.as_deref()) {
            Some(pixmap) => ui.canvas.draw_image(&pixmap, tile, tile_size * 0.24),
            None => crate::panel::letter_tile(ui, tile, app.name.chars().next().unwrap_or('?')),
        }
        let label = ui.canvas.ellipsize(&app.name, 11.5, cell.w - 12.0);
        ui.canvas.text_centered(
            Rect::new(cell.x + 4.0, tile.bottom() + 7.0, cell.w - 8.0, 18.0),
            &label,
            11.5,
            theme.text,
        );
        ui.hit(
            id,
            Rect::new(cell.x, cell.y, cell.w, tile.bottom() - cell.y + 26.0),
            Cursor::Pointer,
        );
        if ui.is_clicked(id) && !state.editing {
            state.selected = index;
            action = Some(StartAction::Launch(*app_index));
        }

        if state.editing {
            let badge = Rect::new(tile.x - 7.0, tile.y - 7.0, 20.0, 20.0);
            let badge_id = 0x5749_2000 + index as u64;
            ui.canvas
                .circle(badge.center_x(), badge.center_y(), 9.0, theme.danger);
            if let Some(box_) = badge.square_centered(11.0) {
                icons::draw(&mut ui.canvas, Icon::Close, box_, Rgba::WHITE);
            }
            ui.hit(badge_id, badge.inset(-2.0), Cursor::Pointer);
            if ui.is_clicked(badge_id) {
                state.trash.push(*app_index);
            }
        }
    }

    if list.is_empty() {
        ui.canvas.text_centered(
            Rect::new(grid.x, grid.center_y() - 10.0, grid.w, 20.0),
            tr(lang, "shell.empty"),
            12.0,
            theme.text_secondary,
        );
    }

    // Footer: Edit on the left, page dots in the middle, the trash on the right.
    let footer_rect = Rect::new(inner.x, inner.bottom() - 34.0, inner.w, 34.0);
    let edit = Rect::new(footer_rect.x, footer_rect.y, 118.0, 30.0);
    widgets::button(
        ui,
        0x5749_3000,
        edit,
        tr(lang, if state.editing { "launchpad.done" } else { "launchpad.edit" }),
        Some(if state.editing { Icon::Check } else { Icon::Edit }),
    );
    if ui.is_clicked(0x5749_3000) {
        state.editing = !state.editing;
        state.trash_open = false;
    }

    let mut dot_x = footer_rect.center_x() - pages as f32 * 7.0;
    for page in 0..pages {
        let active = page == state.page;
        ui.canvas.circle(
            dot_x,
            footer_rect.center_y(),
            if active { 3.5 } else { 2.5 },
            if active { theme.text } else { theme.text_disabled },
        );
        let id = 0x5749_4000 + page as u64;
        ui.hit(
            id,
            Rect::new(dot_x - 6.0, footer_rect.center_y() - 8.0, 12.0, 16.0),
            Cursor::Pointer,
        );
        if ui.is_clicked(id) {
            state.page = page;
            sync_launchpad_selection(state, list.len());
        }
        dot_x += 14.0;
    }

    let trash = Rect::new(footer_rect.right() - 34.0, footer_rect.y - 2.0, 34.0, 34.0);
    if ui.is_hovered(0x5749_3001) || state.trash_open {
        ui.canvas.fill_round(trash, 8.0, theme.surface_hover);
    }
    if let Some(box_) = trash.square_centered(20.0) {
        icons::draw(
            &mut ui.canvas,
            Icon::Trash,
            box_,
            if state.trash_open {
                theme.accent
            } else {
                theme.text
            },
        );
    }
    ui.hit(0x5749_3001, trash, Cursor::Pointer);
    if ui.is_clicked(0x5749_3001) {
        state.trash_open = !state.trash_open;
    }
    if !state.trash.is_empty() {
        let badge = Rect::new(trash.right() - 20.0, trash.y - 3.0, 20.0, 20.0);
        ui.canvas
            .circle(badge.center_x(), badge.center_y(), 9.0, theme.accent);
        ui.canvas
            .text_centered(badge, &state.trash.len().to_string(), 10.0, theme.on_accent);
    }

    if state.trash_open {
        let names: Vec<&str> = state
            .trash
            .iter()
            .filter_map(|index| apps.get(*index))
            .map(|app| app.name.as_str())
            .collect();
        let panel_w = 340.0_f32.min(bounds.w - 48.0);
        let height = (86.0 + names.len().min(5) as f32 * 22.0).min(240.0);
        let panel = Rect::new(
            trash.right() - panel_w,
            (footer_rect.y - 12.0 - height).max(12.0),
            panel_w,
            height,
        );
        ui.canvas.shadow(panel, theme.radius, 8.0, theme.shadow);
        ui.canvas.fill_round(panel, theme.radius, theme.surface_alt);
        ui.canvas
            .stroke_round(panel, theme.radius, 1.0, theme.stroke_strong);
        ui.canvas.text_in(
            Rect::new(panel.x + 14.0, panel.y + 10.0, panel.w - 28.0, 18.0),
            tr(lang, "launchpad.trash"),
            12.5,
            theme.text,
        );
        if names.is_empty() {
            ui.canvas.text_in(
                Rect::new(panel.x + 14.0, panel.y + 32.0, panel.w - 28.0, 18.0),
                tr(lang, "launchpad.trash-empty"),
                11.0,
                theme.text_secondary,
            );
        } else {
            for (line, name) in names.iter().take(5).enumerate() {
                let shown = ui.canvas.ellipsize(name, 11.5, panel.w - 28.0);
                ui.canvas.text_in(
                    Rect::new(
                        panel.x + 14.0,
                        panel.y + 32.0 + line as f32 * 22.0,
                        panel.w - 28.0,
                        20.0,
                    ),
                    &shown,
                    11.5,
                    theme.text,
                );
            }
        }
        let buttons_y = panel.bottom() - 44.0;
        let empty = Rect::new(panel.x + 12.0, buttons_y, (panel.w - 32.0) * 0.58, 30.0);
        ui.canvas.fill_round(empty, theme.radius, theme.danger);
        ui.canvas
            .text_centered(empty, tr(lang, "launchpad.empty"), 11.5, Rgba::WHITE);
        ui.hit(0x5749_5000, empty, Cursor::Pointer);
        if ui.is_clicked(0x5749_5000) && !state.trash.is_empty() {
            action = Some(StartAction::Uninstall(state.trash.clone()));
            state.trash.clear();
            state.trash_open = false;
            state.editing = false;
        }
        let restore = Rect::new(
            empty.right() + 8.0,
            buttons_y,
            (panel.right() - 12.0 - (empty.right() + 8.0)).max(1.0),
            30.0,
        );
        ui.canvas.fill_round(restore, theme.radius, theme.surface_hover);
        let restore_text = ui.canvas.ellipsize(tr(lang, "launchpad.restore"), 11.0, restore.w - 12.0);
        ui.canvas
            .text_centered(restore, &restore_text, 11.0, theme.text);
        ui.hit(0x5749_5001, restore, Cursor::Pointer);
        if ui.is_clicked(0x5749_5001) {
            state.trash.clear();
            state.trash_open = false;
        }
    }

    action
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
    let mut entries: Vec<(Option<Section>, &str)> = vec![(None, tr(lang, "shell.all"))];
    for (section, _) in &state.categories {
        entries.push((Some(*section), section.label()));
    }
    // Only as many categories as fit above the favourites strip; the
    // window follows the selected category so keyboard cycling and
    // clicks can reach every entry without overflowing the strip.
    let row_step = 30.0;
    let visible_categories = (((body.h - 10.0) / row_step).floor() as usize)
        .min(entries.len());
    let selected_slot = entries
        .iter()
        .position(|(section, _)| *section == state.category)
        .unwrap_or(0);
    let first_category = if visible_categories == 0 || selected_slot < visible_categories {
        0
    } else {
        (selected_slot + 1 - visible_categories)
            .min(entries.len() - visible_categories)
    };
    let mut y = 10.0;
    for (offset, (section, label)) in entries
        .iter()
        .skip(first_category)
        .take(visible_categories)
        .enumerate()
    {
        let slot = first_category + offset;
        let rect = Rect::new(6.0, y, (rail_width - 12.0).max(1.0), 28.0);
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
        let label = ui.canvas.ellipsize(label, 12.0, rect.w - 14.0);
        ui.canvas.text_in(
            Rect::new(rect.x + 10.0, rect.y, rect.w - 14.0, rect.h),
            &label,
            12.0,
            if selected { theme.text } else { theme.text_secondary },
        );
        ui.hit(id, rect, Cursor::Pointer);
        if ui.is_clicked(id) {
            state.category = *section;
            state.scroll_row = 0;
            state.selected = 0;
        }
        y += row_step;
    }
    if visible_categories > 0 && visible_categories < entries.len() {
        widgets::scrollbar(
            ui,
            Rect::new(0.0, 10.0, rail_width, (body.h - 20.0).max(1.0)),
            first_category as u32,
            visible_categories as u32,
            entries.len() as u32,
        );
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
                widgets::list_row_with_icon_space(
                    ui,
                    id,
                    rect,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_clamped_never_exceeds_the_available_space() {
        assert_eq!(
            size_clamped(StartMenuStyle::Windows, 1920.0, 1080.0),
            size(StartMenuStyle::Windows)
        );
        assert_eq!(size_clamped(StartMenuStyle::Launchpad, 800.0, 500.0), (800.0, 500.0));
        assert_eq!(size_clamped(StartMenuStyle::Whisker, 0.0, -10.0), (0.0, 0.0));
    }

    #[test]
    fn query_is_capped_by_characters() {
        let long = "é".repeat(MAX_QUERY_CHARS + 40);
        assert_eq!(cap_query(&long).chars().count(), MAX_QUERY_CHARS);
        assert_eq!(cap_query("firefox"), "firefox");
    }

    #[test]
    fn launchpad_selection_stays_on_the_current_page() {
        let capacity = LAUNCHPAD_COLUMNS * LAUNCHPAD_ROWS;
        let mut state = StartMenuState {
            page: 1,
            selected: 0,
            ..StartMenuState::default()
        };
        sync_launchpad_selection(&mut state, capacity * 2 + 3);
        assert_eq!(state.selected, capacity);
        // A selection already on the page is left alone.
        state.selected = capacity + 2;
        sync_launchpad_selection(&mut state, capacity * 2 + 3);
        assert_eq!(state.selected, capacity + 2);
        // Past the end of a narrowed list, page and selection clamp back.
        state.page = 9;
        sync_launchpad_selection(&mut state, 5);
        assert_eq!((state.page, state.selected), (0, 0));
    }
}
