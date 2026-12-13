//! The assistant flyout: one field, one answer, Siri-like in shape.
//!
//! It is drawn like the other flyouts, attached to the bar, and it is driven
//! from the keyboard: type, Enter, read. Local intents (open an app, add an
//! event, change the volume, lock) run before any model is asked, so the common
//! requests are instant and offline.

use crate::canvas::Rect;
use crate::icons::{self, Icon};
use crate::widgets::{self, Cursor, Ui};
use vetro_core::assistant::Reply;
use vetro_core::i18n::{tr, Lang};

pub const WIDTH: f32 = 480.0;
pub const HEIGHT: f32 = 260.0;

pub struct AssistantState {
    pub query: String,
    /// The answer shown under the field, wrapped in at most a few lines.
    pub answer: Option<String>,
    /// Where the answer came from: the model id, or "offline".
    pub source: Option<String>,
    pub thinking: bool,
    pub error: Option<String>,
    pub lang: Lang,
    pub anim: f32,
}

impl Default for AssistantState {
    fn default() -> Self {
        AssistantState {
            query: String::new(),
            answer: None,
            source: None,
            thinking: false,
            error: None,
            lang: Lang::It,
            anim: 0.0,
        }
    }
}

impl AssistantState {
    pub fn show_reply(&mut self, reply: &Reply) {
        self.thinking = false;
        self.error = None;
        self.answer = Some(reply.text.clone());
        self.source = Some(if reply.online {
            format!("{} · {}", reply.model, reply.tier.label())
        } else {
            tr(self.lang, "ai.offline").to_string()
        });
    }

    pub fn show_error(&mut self, message: String) {
        self.thinking = false;
        self.answer = None;
        self.source = None;
        self.error = Some(message);
    }
}

pub fn draw(ui: &mut Ui, state: &mut AssistantState) -> bool {
    let theme = ui.theme.clone();
    let bounds = ui.canvas.bounds();
    let anim = state.anim.clamp(0.0, 1.0);
    let panel = bounds.inset(4.0).shifted(0.0, (1.0 - anim) * 8.0);

    ui.canvas
        .shadow(panel, theme.radius_lg, 8.0, theme.shadow.fade(anim));
    let [top, bottom] = theme.mica_gradient();
    ui.canvas
        .gradient_round_top(panel, theme.radius_lg, top.fade(anim), bottom.fade(anim));
    ui.canvas
        .stroke_round_top(panel, theme.radius_lg, 1.0, theme.stroke.fade(anim));

    let mut submit = false;

    // The sparkle and the field, like the Siri bar.
    let header = Rect::new(panel.x + 16.0, panel.y + 14.0, panel.w - 32.0, 28.0);
    if let Some(box_) = Rect::new(header.x, header.y, 20.0, header.h).square_centered(17.0) {
        icons::draw_with(
            &mut ui.canvas,
            Icon::Assistant,
            box_,
            theme.text,
            theme.accent,
        );
    }
    let field = Rect::new(header.x + 28.0, header.y, header.w - 28.0, header.h);
    widgets::search_box(ui, 0x4153_0001, field, &state.query, tr(state.lang, "ai.ask"));
    if ui.is_clicked(0x4153_0001) {
        // Focus is implicit: the flyout has one field.
    }
    if state.thinking {
        ui.canvas.text_in(
            Rect::new(field.x, field.bottom() + 14.0, field.w, 18.0),
            tr(state.lang, "ai.thinking"),
            12.0,
            theme.text_secondary,
        );
    }

    // Answer: at most the configured lines, drawn as they came.
    let answer_top = field.bottom() + 16.0;
    let answer_area = Rect::new(
        panel.x + 16.0,
        answer_top,
        panel.w - 32.0,
        (panel.bottom() - answer_top - 34.0).max(20.0),
    );
    if let Some(answer) = &state.answer {
        let mut y = answer_area.y;
        for line in answer.lines().take(6) {
            let shown = ui.canvas.ellipsize(line, 13.0, answer_area.w);
            ui.canvas
                .text(y_left(answer_area), y, &shown, 13.0, theme.text);
            y += 20.0;
            if y > answer_area.bottom() {
                break;
            }
        }
    } else if let Some(error) = &state.error {
        let shown = ui.canvas.ellipsize(error, 12.0, answer_area.w);
        ui.canvas
            .text(answer_area.x, answer_area.y + 4.0, &shown, 12.0, theme.danger);
    }

    // Footer: the model that answered, and a hint for Enter.
    if let Some(source) = &state.source {
        ui.canvas.text_in(
            Rect::new(panel.x + 16.0, panel.bottom() - 28.0, panel.w - 32.0, 20.0),
            source,
            10.5,
            theme.text_disabled,
        );
    }
    ui.canvas.text_right(
        Rect::new(panel.x + 16.0, panel.bottom() - 28.0, panel.w - 32.0, 20.0),
        "Enter",
        10.5,
        theme.text_disabled,
    );

    submit
}

/// The field's left edge, kept in a function so the answer lines up with it.
fn y_left(rect: Rect) -> f32 {
    rect.x
}

/// Keyboard: type, Backspace, Enter to ask, Escape to close.
pub fn handle_key(
    state: &mut AssistantState,
    key: vetro_core::KeyPress,
) -> Option<AssistantAction> {
    use vetro_core::keys::sym;
    if !key.pressed {
        return None;
    }
    match key.keysym {
        sym::ESCAPE => Some(AssistantAction::Close),
        sym::RETURN | sym::KP_ENTER => {
            if state.query.trim().is_empty() {
                return None;
            }
            state.thinking = true;
            state.error = None;
            Some(AssistantAction::Ask(state.query.trim().to_string()))
        }
        sym::BACKSPACE => {
            state.query.pop();
            None
        }
        _ => {
            if let Some(c) = key.text {
                if !key.ctrl && !key.alt {
                    state.query.push(c);
                }
            }
            None
        }
    }
}

pub enum AssistantAction {
    Ask(String),
    Close,
}

/// A "cursor" for the field, so the caret blinks where the text ends.
pub fn caret(ui: &mut Ui, state: &AssistantState, field: Rect) {
    let width = ui.canvas.text_width(&state.query, 12.5);
    let x = (field.x + 34.0 + width + 1.0).min(field.right() - 6.0);
    ui.canvas
        .line(x, field.center_y() - 7.0, x, field.center_y() + 7.0, 1.3, ui.theme.accent);
    let _ = Cursor::Text;
}
