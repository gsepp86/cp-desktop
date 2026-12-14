//! The first-run installer: what completes CP-Desktop, with alternatives.
//!
//! One row per job the desktop needs (browser, terminal, files…), a tick to
//! include it, the recommended app and its alternatives, and a field to add
//! another candidate. The choice is saved, so the window can be reopened and
//! edited at any time; installing runs one command per app.

use crate::canvas::Rect;
use crate::icons::{self, Icon};
use crate::widgets::{self, Cursor, Ui};
use vetro_core::setup_catalog::{Selection, Slot};

pub const WIDTH: f32 = 760.0;
pub const HEIGHT: f32 = 620.0;

/// Window size clamped to the available screen area.
pub fn size_clamped(max_w: f32, max_h: f32) -> (f32, f32) {
    (WIDTH.min(max_w.max(0.0)), HEIGHT.min(max_h.max(0.0)))
}

pub struct SetupState {
    pub slots: Vec<Slot>,
    pub selection: Selection,
    /// Which slot has the "add another app" field.
    pub editing: Option<usize>,
    pub draft: String,
    pub status: Option<String>,
    pub italian: bool,
    pub scroll: u32,
    /// Indexes of the slots whose install is running.
    pub running: Option<usize>,
    pub done: Vec<usize>,
}

impl SetupState {
    pub fn new(slots: Vec<Slot>, selection: Selection, italian: bool) -> SetupState {
        SetupState {
            slots,
            selection,
            editing: None,
            draft: String::new(),
            status: None,
            italian,
            scroll: 0,
            running: None,
            done: Vec::new(),
        }
    }

    pub fn plan(&self) -> Vec<vetro_core::setup_catalog::Candidate> {
        self.selection.plan(&self.slots)
    }
}

pub enum SetupAction {
    InstallAll,
    InstallOne(usize),
    Save,
    Close,
}

const ROW: f32 = 74.0;

pub fn draw(ui: &mut Ui, state: &mut SetupState) -> Option<SetupAction> {
    let theme = ui.theme.clone();
    let bounds = ui.canvas.bounds();
    ui.canvas.clear(theme.flyout_bg());
    ui.block(bounds);
    let mut action = None;

    let title = if state.italian {
        "Completa CP-Desktop"
    } else {
        "Finish setting up CP-Desktop"
    };
    ui.canvas
        .text_in(Rect::new(20.0, 12.0, bounds.w - 80.0, 26.0), title, 17.0, theme.text);
    let subtitle = if state.italian {
        "Scegli le app che completano il desktop: ogni riga ha alternative."
    } else {
        "Pick the apps that complete the desktop: every row has alternatives."
    };
    ui.canvas.text_in(
        Rect::new(20.0, 36.0, bounds.w - 40.0, 20.0),
        subtitle,
        11.5,
        theme.text_secondary,
    );

    let close = Rect::new(bounds.right() - 40.0, 10.0, 28.0, 26.0);
    if ui.is_hovered(0x5365_0001) {
        ui.canvas.fill_round(close, 5.0, theme.danger.fade(0.85));
    }
    if let Some(box_) = close.square_centered(11.0) {
        icons::draw(&mut ui.canvas, Icon::Close, box_, theme.text);
    }
    ui.hit(0x5365_0001, close, Cursor::Pointer);
    if ui.is_clicked(0x5365_0001) {
        action = Some(SetupAction::Close);
    }

    // The list: one card per slot, rows scroll as a whole.
    let list = Rect::new(20.0, 66.0, bounds.w - 40.0, bounds.h - 66.0 - 60.0);
    let visible = (list.h / ROW).floor().max(1.0) as u32;
    let max_scroll = (state.slots.len() as u32).saturating_sub(visible);
    if state.scroll > max_scroll {
        state.scroll = max_scroll;
    }

    // The editing row expands to hold its field, pushing later rows down
    // instead of the field being covered by the next row. The field itself
    // is drawn after the loop, on top of everything.
    let mut edit_field: Option<(usize, Rect)> = None;
    let mut row_y = list.y;
    for index in (0..state.slots.len()).skip(state.scroll as usize) {
        let editing = state.editing == Some(index);
        let row_h = if editing { ROW + 30.0 } else { ROW };
        if row_y + ROW - 6.0 > list.bottom() && !editing {
            break;
        }
        if row_y >= list.bottom() {
            break;
        }
        let slot = &state.slots[index];
        let rect = Rect::new(list.x, row_y, list.w, row_h - 6.0);
        row_y += row_h;
        let included = state.selection.is_included(slot);
        ui.canvas
            .fill_round(rect, theme.radius, theme.surface_alt.fade(if included { 0.7 } else { 0.25 }));

        // Tick: include this slot.
        let tick_id = 0x5365_1000 + index as u64;
        let tick = Rect::new(rect.x + 10.0, rect.y + 10.0, 16.0, 16.0);
        ui.canvas.stroke_round(tick, 4.0, 1.2, theme.stroke_strong);
        if included {
            ui.canvas.fill_round(tick, 4.0, theme.accent);
            if let Some(box_) = tick.square_centered(9.0) {
                icons::draw(&mut ui.canvas, Icon::Check, box_, theme.on_accent);
            }
        }
        ui.hit(tick_id, tick.inset(-4.0), Cursor::Pointer);
        if ui.is_clicked(tick_id) {
            state.selection.toggle(slot);
        }

        // Title and why.
        let title = slot.title_for(state.italian);
        ui.canvas.text_in(
            Rect::new(rect.x + 34.0, rect.y + 6.0, rect.w - 240.0, 20.0),
            title,
            12.5,
            theme.text,
        );
        ui.canvas.text_in(
            Rect::new(rect.x + 34.0, rect.y + 24.0, rect.w - 240.0, 16.0),
            slot.why_for(state.italian),
            10.0,
            theme.text_secondary,
        );

        // The chosen candidate, with "Alternatives" cycling through them.
        let chosen = state.selection.chosen(slot);
        let chip = Rect::new(rect.x + 34.0, rect.y + 42.0, rect.w - 240.0, 22.0);
        if let Some(candidate) = &chosen {
            let label = format!("{} · {}", candidate.name, candidate.format.label());
            ui.canvas.fill_round(chip, 9.0, theme.surface_hover.fade(0.6));
            let shown = ui.canvas.ellipsize(&label, 11.0, chip.w - 12.0);
            ui.canvas
                .text_in(chip.inset_xy(8.0, 0.0), &shown, 11.0, theme.text);
            if !editing {
                let note = ui
                    .canvas
                    .ellipsize(&candidate.note, 9.5, rect.w - 260.0);
                ui.canvas.text_in(
                    Rect::new(rect.x + 34.0, rect.y + 62.0, rect.w - 240.0, 12.0),
                    &note,
                    9.5,
                    theme.text_disabled,
                );
            }
        }
        let cycle = Rect::new(rect.right() - 208.0, rect.center_y() - 13.0, 108.0, 26.0);
        let cycle_id = 0x5365_2000 + index as u64;
        ui.canvas.fill_round(
            cycle,
            5.0,
            if ui.is_hovered(cycle_id) { theme.surface_hover } else { theme.surface },
        );
        ui.canvas.stroke_round(cycle, 5.0, 1.0, theme.stroke_strong);
        let label = if state.italian { "Alternative" } else { "Alternatives" };
        ui.canvas.text_centered(cycle, label, 10.5, theme.text);
        ui.hit(cycle_id, cycle, Cursor::Pointer);
        if ui.is_clicked(cycle_id) {
            state.selection.cycle(slot);
            state.status = None;
        }

        // Add another app: opens a small field under the row.
        let add = Rect::new(rect.right() - 92.0, rect.center_y() - 13.0, 78.0, 26.0);
        let add_id = 0x5365_3000 + index as u64;
        if ui.is_hovered(add_id) {
            ui.canvas.fill_round(add, 5.0, theme.surface_hover);
        }
        ui.canvas.stroke_round(add, 5.0, 1.0, theme.stroke_strong);
        let label = if state.italian { "Aggiungi" } else { "Add" };
        ui.canvas.text_centered(add, label, 10.5, theme.text);
        ui.hit(add_id, add, Cursor::Pointer);
        if ui.is_clicked(add_id) {
            state.editing = if state.editing == Some(index) { None } else { Some(index) };
            state.draft.clear();
        }

        if editing {
            // Inside the expanded row; clamped into the list if this is the
            // last row and the expansion runs past the bottom.
            let field_y = (rect.bottom() - 30.0).min(list.bottom() - 26.0);
            edit_field = Some((
                index,
                Rect::new(rect.x + 34.0, field_y, rect.w - 60.0, 24.0),
            ));
        }

        // Per-row state: installing or done.
        if state.running == Some(index) {
            ui.canvas.text_right(
                Rect::new(rect.right() - 220.0, rect.y + 4.0, 200.0, 16.0),
                if state.italian { "Installazione…" } else { "Installing…" },
                10.0,
                theme.accent,
            );
        } else if state.done.contains(&index) {
            ui.canvas.text_right(
                Rect::new(rect.right() - 220.0, rect.y + 4.0, 200.0, 16.0),
                if state.italian { "Fatto" } else { "Done" },
                10.0,
                theme.success,
            );
        }
    }

    if let Some((index, field)) = edit_field {
        widgets::search_box(
            ui,
            0x5365_4000 + index as u64,
            field,
            &state.draft,
            "flathub:org.example.App",
        );
    }

    widgets::scrollbar(ui, list, state.scroll, visible, state.slots.len() as u32);

    // Footer: save, install everything, close.
    let footer = Rect::new(20.0, bounds.bottom() - 52.0, bounds.w - 40.0, 36.0);
    let count = state.plan().len();
    let summary = if state.italian {
        format!("{count} app da installare")
    } else {
        format!("{count} apps to install")
    };
    ui.canvas.text_in(footer, &summary, 11.5, theme.text_secondary);

    if let Some(status) = &state.status {
        let shown = ui.canvas.ellipsize(status, 10.5, footer.w * 0.4);
        ui.canvas
            .text_in(Rect::new(footer.x, footer.y - 18.0, footer.w, 16.0), &shown, 10.5, theme.text_disabled);
    }

    let install = Rect::new(footer.right() - 190.0, footer.y, 190.0, 34.0);
    ui.canvas.fill_round(install, theme.radius, theme.accent);
    let label = if state.running.is_some() {
        if state.italian { "Installazione…" } else { "Installing…" }
    } else if state.italian {
        "Installa selezionate"
    } else {
        "Install selected"
    };
    ui.canvas.text_centered(install, label, 12.0, theme.on_accent);
    if state.running.is_none() {
        ui.hit(0x5365_5000, install, Cursor::Pointer);
        if ui.is_clicked(0x5365_5000) {
            action = Some(SetupAction::InstallAll);
        }
    }

    action
}

/// Keyboard: type into the open field, Enter adds, Escape closes.
pub fn handle_key(state: &mut SetupState, key: vetro_core::KeyPress) -> Option<SetupAction> {
    use vetro_core::keys::sym;
    if !key.pressed {
        return None;
    }
    match key.keysym {
        sym::ESCAPE => {
            if state.editing.is_some() {
                state.editing = None;
                state.draft.clear();
                None
            } else {
                Some(SetupAction::Close)
            }
        }
        sym::RETURN | sym::KP_ENTER => {
            if let Some(index) = state.editing {
                if let Some(slot) = state.slots.get(index) {
                    let note = if state.italian { "aggiunta" } else { "added" };
                    state.selection.add_candidate(slot, &state.draft, note);
                    state.status = Some(format!(
                        "{}: {}",
                        slot.title_for(state.italian),
                        state.draft
                    ));
                    state.draft.clear();
                    state.editing = None;
                }
            } else {
                return Some(SetupAction::InstallAll);
            }
            None
        }
        sym::BACKSPACE => {
            if state.editing.is_some() {
                state.draft.pop();
            }
            None
        }
        _ => {
            if state.editing.is_some() {
                if let Some(c) = key.text {
                    if !key.ctrl && !key.alt && !c.is_control() {
                        if state.draft.chars().count() < 256 {
                            state.draft.push(c);
                        }
                    }
                }
            }
            None
        }
    }
}
