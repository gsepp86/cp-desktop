//! The App Store: three columns, no web view.
//!
//! Categories on the left, the filtered list in the middle, and a preview with
//! name, description, format and one button on the right. It reads the catalog
//! written by `vetro_core::store_catalog` (Flatpak, Snap and the XDG menu) and
//! installs with one command; nothing is drawn that is not in the catalog.

use crate::canvas::Rect;
use crate::icons::{self, Icon};
use crate::widgets::{self, Cursor, Ui};
use vetro_core::i18n::{tr, Lang};
use vetro_core::store_catalog::{self, Format, StoreApp, CATEGORIES};

pub const WIDTH: f32 = 980.0;
pub const HEIGHT: f32 = 620.0;

pub struct StoreState {
    pub category: String,
    pub query: String,
    pub apps: Vec<StoreApp>,
    pub formats: Vec<Format>,
    pub preferred: Format,
    pub only_installed: bool,
    pub selected: usize,
    pub scroll: u32,
    pub status: Option<String>,
    pub loading: bool,
    pub lang: Lang,
}

impl StoreState {
    pub fn new(
        apps: Vec<StoreApp>,
        formats: Vec<Format>,
        preferred: Format,
        only_installed: bool,
    ) -> StoreState {
        StoreState {
            category: "All".to_string(),
            query: String::new(),
            apps,
            formats,
            preferred,
            only_installed,
            selected: 0,
            scroll: 0,
            status: None,
            loading: false,
            lang: Lang::It,
        }
    }

    /// The apps the list shows right now. Owned, so drawing never holds a
    /// borrow of the state while it changes it.
    pub fn visible(&self) -> Vec<StoreApp> {
        store_catalog::filter(
            &self.apps,
            &self.category,
            &self.query,
            &self.formats,
            self.only_installed,
        )
        .into_iter()
        .cloned()
        .collect()
    }

    pub fn selected_app(&self) -> Option<StoreApp> {
        self.visible().get(self.selected).cloned()
    }

    pub fn refresh_selection(&mut self) {
        let count = self.visible().len();
        if count == 0 {
            self.selected = 0;
            self.scroll = 0;
        } else if self.selected >= count {
            self.selected = count - 1;
        }
    }
}

pub enum StoreAction {
    Install(usize),
    Open(usize),
    Refresh,
    Close,
}

/// Draw the window; `installing` shows the row that is being installed.
pub fn draw(
    ui: &mut Ui,
    state: &mut StoreState,
    installing: Option<usize>,
) -> Option<StoreAction> {
    let theme = ui.theme.clone();
    let lang = state.lang;
    let bounds = ui.canvas.bounds();
    ui.canvas.clear(theme.flyout_bg());
    let mut action = None;

    // Title bar.
    let header = Rect::new(16.0, 12.0, bounds.w - 80.0, 26.0);
    ui.canvas
        .text_in(header, tr(lang, "store.title"), 16.0, theme.text);
    let close = Rect::new(bounds.right() - 40.0, 10.0, 28.0, 26.0);
    if ui.is_hovered(0x5374_0001) {
        ui.canvas.fill_round(close, 5.0, theme.danger.fade(0.85));
    }
    if let Some(box_) = close.square_centered(11.0) {
        icons::draw(&mut ui.canvas, Icon::Close, box_, theme.text);
    }
    ui.hit(0x5374_0001, close, Cursor::Pointer);
    if ui.is_clicked(0x5374_0001) {
        action = Some(StoreAction::Close);
    }

    let body_top = 46.0;
    let body = Rect::new(16.0, body_top, bounds.w - 32.0, bounds.h - body_top - 16.0);
    let rail_width = 176.0_f32.min(body.w * 0.24);
    let preview_width = 280.0_f32.min(body.w * 0.34);
    let list = Rect::new(
        body.x + rail_width + 12.0,
        body.y,
        (body.w - rail_width - preview_width - 24.0).max(120.0),
        body.h,
    );
    let preview = Rect::new(
        list.right() + 12.0,
        body.y,
        (body.right() - list.right() - 12.0).max(120.0),
        body.h,
    );

    // Left rail: search, categories, formats.
    let search = Rect::new(body.x, body.y, rail_width, 32.0);
    widgets::search_box(ui, 0x5374_0010, search, &state.query, tr(lang, "store.search"));

    let mut y = search.bottom() + 8.0;
    for category in CATEGORIES {
        let rect = Rect::new(body.x, y, rail_width, 24.0);
        let id = 0x5374_1000 + (y as u64 % 997);
        let selected = state.category == category;
        if selected || ui.is_hovered(id) {
            ui.canvas.fill_round(
                rect,
                4.0,
                if selected { theme.surface_hover } else { theme.surface_alt },
            );
        }
        let label = match category {
            "All" => tr(lang, "shell.all").to_string(),
            other => other.to_string(),
        };
        ui.canvas
            .text_in(rect.inset_xy(8.0, 0.0), &label, 11.5, theme.text);
        ui.hit(id, rect, Cursor::Pointer);
        if ui.is_clicked(id) {
            state.category = category.to_string();
            state.selected = 0;
            state.scroll = 0;
        }
        y += 26.0;
    }

    y += 8.0;
    ui.canvas.text_in(
        Rect::new(body.x, y, rail_width, 16.0),
        tr(lang, "store.formats"),
        10.5,
        theme.text_secondary,
    );
    y += 20.0;
    for format in [Format::Flatpak, Format::Snap, Format::Native, Format::AppImage] {
        let enabled = state.formats.contains(&format);
        let rect = Rect::new(body.x, y, rail_width, 22.0);
        let id = 0x5374_2000 + (y as u64 % 997);
        ui.canvas.fill_round(
            rect,
            4.0,
            if enabled { theme.accent.fade(0.16) } else { theme.surface_alt.fade(0.4) },
        );
        let color = if enabled { theme.text } else { theme.text_disabled };
        ui.canvas.text_in(
            rect.inset_xy(8.0, 0.0),
            format.label(),
            11.0,
            color,
        );
        // The preferred format gets a dot, so the choice is visible.
        if state.preferred == format {
            ui.canvas.circle(rect.right() - 10.0, rect.center_y(), 3.0, theme.accent);
        }
        ui.hit(id, rect, Cursor::Pointer);
        if ui.is_clicked(id) {
            if enabled {
                state.formats.retain(|entry| *entry != format);
            } else {
                state.formats.push(format);
            }
            state.refresh_selection();
        }
        y += 24.0;
    }

    y += 6.0;
    let only = Rect::new(body.x, y, rail_width, 24.0);
    let only_id = 0x5374_3000;
    if ui.is_hovered(only_id) || state.only_installed {
        ui.canvas
            .fill_round(only, 4.0, theme.surface_alt.fade(0.7));
    }
    let box_ = Rect::new(only.x + 4.0, only.y + 6.0, 12.0, 12.0);
    ui.canvas.stroke_round(box_, 3.0, 1.2, theme.stroke_strong);
    if state.only_installed {
        ui.canvas.fill_round(box_, 3.0, theme.accent);
    }
    ui.canvas.text_in(
        Rect::new(only.x + 22.0, only.y, only.w - 22.0, only.h),
        tr(lang, "store.only"),
        11.0,
        theme.text_secondary,
    );
    ui.hit(only_id, only, Cursor::Pointer);
    if ui.is_clicked(only_id) {
        state.only_installed = !state.only_installed;
        state.refresh_selection();
    }

    // Middle: the list, by rows so nothing is clipped.
    state.refresh_selection();
    let visible = state.visible();
    let row_height = 56.0;
    let rows = (list.h / row_height).floor().max(1.0) as u32;
    let max_scroll = (visible.len() as u32).saturating_sub(rows);
    if state.scroll > max_scroll {
        state.scroll = max_scroll;
    }
    if state.loading {
        ui.canvas.text_in(
            Rect::new(list.x, list.y + 8.0, list.w, 20.0),
            tr(lang, "store.loading"),
            12.0,
            theme.text_secondary,
        );
    } else if visible.is_empty() {
        ui.canvas.text_in(
            Rect::new(list.x, list.y + 8.0, list.w, 20.0),
            tr(lang, "store.empty"),
            12.0,
            theme.text_disabled,
        );
    }
    for (offset, app) in visible
        .iter()
        .skip(state.scroll as usize)
        .take(rows as usize)
        .enumerate()
    {
        let index = state.scroll as usize + offset;
        let rect = Rect::new(
            list.x,
            list.y + offset as f32 * row_height,
            list.w,
            row_height - 4.0,
        );
        let id = 0x5374_4000 + index as u64;
        let selected = state.selected == index;
        if selected || ui.is_hovered(id) {
            ui.canvas.fill_round(
                rect,
                6.0,
                if selected { theme.surface_hover } else { theme.surface_alt.fade(0.6) },
            );
        }
        let icon_box = Rect::new(rect.x + 8.0, rect.y + 8.0, 32.0, 32.0);
        match app.icon.as_deref().and_then(vetro_core::apps::resolve_icon) {
            Some(path) => {
                if let Some(pixmap) = crate::canvas::Canvas::load_png(&path) {
                    ui.canvas.draw_image(&pixmap, icon_box, 7.0);
                }
            }
            None => crate::panel::letter_tile(ui, icon_box, app.name.chars().next().unwrap_or('?')),
        }
        let name = ui.canvas.ellipsize(&app.name, 13.0, rect.w - 130.0);
        ui.canvas.text_in(
            Rect::new(rect.x + 48.0, rect.y + 6.0, rect.w - 130.0, 20.0),
            &name,
            13.0,
            theme.text,
        );
        let summary = ui.canvas.ellipsize(&app.summary, 10.5, rect.w - 130.0);
        ui.canvas.text_in(
            Rect::new(rect.x + 48.0, rect.y + 24.0, rect.w - 130.0, 18.0),
            &summary,
            10.5,
            theme.text_secondary,
        );
        // Format badge on the right, plus a tick when installed.
        let badge = Rect::new(rect.right() - 78.0, rect.center_y() - 9.0, 68.0, 18.0);
        ui.canvas.fill_round(badge, 9.0, theme.surface_alt);
        ui.canvas.text_centered(badge, app.format.label(), 9.5, theme.text_secondary);
        if app.installed {
            if let Some(tick) = Rect::new(rect.right() - 6.0, rect.y, 6.0, rect.h).square_centered(10.0)
            {
                icons::draw(&mut ui.canvas, Icon::Check, tick, theme.success);
            }
        }
        ui.hit(id, rect, Cursor::Pointer);
        if ui.is_clicked(id) {
            state.selected = index;
        }
    }
    widgets::scrollbar(ui, list, state.scroll, rows, visible.len() as u32);

    // Right: the preview.
    ui.canvas
        .fill_round(preview, theme.radius, theme.surface_alt.fade(0.55));
    if let Some(app) = visible.get(state.selected) {
        let icon_box = Rect::new(preview.x + 16.0, preview.y + 16.0, 48.0, 48.0);
        match app.icon.as_deref().and_then(vetro_core::apps::resolve_icon) {
            Some(path) => {
                if let Some(pixmap) = crate::canvas::Canvas::load_png(&path) {
                    ui.canvas.draw_image(&pixmap, icon_box, 10.0);
                }
            }
            None => crate::panel::letter_tile(ui, icon_box, app.name.chars().next().unwrap_or('?')),
        }
        let name = ui.canvas.ellipsize(&app.name, 15.0, preview.w - 90.0);
        ui.canvas.text_in(
            Rect::new(preview.x + 74.0, preview.y + 18.0, preview.w - 90.0, 24.0),
            &name,
            15.0,
            theme.text,
        );
        ui.canvas.text_in(
            Rect::new(preview.x + 74.0, preview.y + 44.0, preview.w - 90.0, 20.0),
            &format!("{} · {}", app.category, app.format.label()),
            10.5,
            theme.text_secondary,
        );

        let mut text_y = preview.y + 78.0;
        for line in wrap(&app.description, preview.w - 32.0, 12.0) {
            ui.canvas.text(
                preview.x + 16.0,
                text_y,
                &line,
                12.0,
                theme.text_secondary,
            );
            text_y += 18.0;
            if text_y > preview.bottom() - 60.0 {
                break;
            }
        }

        let button = Rect::new(
            preview.x + 16.0,
            preview.bottom() - 44.0,
            preview.w - 32.0,
            32.0,
        );
        let id = 0x5374_5000;
        let label = if app.installed {
            tr(state.lang, "store.open")
        } else if installing == Some(state.selected) {
            tr(state.lang, "store.installing")
        } else {
            tr(state.lang, "store.install")
        };
        let enabled = installing != Some(state.selected);
        ui.canvas.fill_round(
            button,
            6.0,
            if enabled { theme.accent } else { theme.surface_hover },
        );
        ui.canvas
            .text_centered(button, label, 12.5, if enabled { theme.on_accent } else { theme.text_secondary });
        if enabled {
            ui.hit(id, button, Cursor::Pointer);
        }
        if enabled && ui.is_clicked(id) {
            action = Some(if app.installed {
                StoreAction::Open(state.selected)
            } else {
                StoreAction::Install(state.selected)
            });
        }

        // Install the preferred format first, when several match.
        let same_name: Vec<&StoreApp> = visible
            .iter()
            .filter(|other| other.name == app.name && !other.installed)
            .collect();
        if same_name.len() > 1 {
            let hint = format!(
                "{}: {}",
                tr(state.lang, "store.preferred"),
                state.preferred.label()
            );
            ui.canvas.text_in(
                Rect::new(preview.x + 16.0, button.y - 22.0, preview.w - 32.0, 16.0),
                &hint,
                10.0,
                theme.text_disabled,
            );
        }
    }

    if let Some(status) = &state.status {
        ui.canvas.text_in(
            Rect::new(list.x, body.bottom() - 20.0, list.w, 18.0),
            status,
            10.5,
            theme.text_secondary,
        );
    }

    action
}

/// Greedy word wrap, good enough for a description panel.
fn wrap(text: &str, width: f32, px: f32) -> Vec<String> {
    let chars_per_line = (width / (px * 0.52)).max(12.0) as usize;
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.len() + 1 + word.len() <= chars_per_line {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current.push_str(word);
        }
        if lines.len() >= 12 {
            break;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

pub fn handle_key(state: &mut StoreState, key: vetro_core::KeyPress) -> Option<StoreAction> {
    use vetro_core::keys::sym;
    if !key.pressed {
        return None;
    }
    match key.keysym {
        sym::ESCAPE => Some(StoreAction::Close),
        sym::UP => {
            state.selected = state.selected.saturating_sub(1);
            if (state.selected as u32) < state.scroll {
                state.scroll = state.selected as u32;
            }
            None
        }
        sym::DOWN => {
            let count = state.visible().len();
            if count > 0 && state.selected + 1 < count {
                state.selected += 1;
            }
            let rows = (630.0 / 56.0) as u32;
            if state.selected as u32 >= state.scroll + rows {
                state.scroll = state.selected as u32 + 1 - rows;
            }
            None
        }
        sym::RETURN | sym::KP_ENTER => Some(StoreAction::Install(state.selected)),
        _ => None,
    }
}
