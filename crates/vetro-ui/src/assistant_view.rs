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

/// Flyout size clamped to the available screen area.
pub fn size_clamped(max_w: f32, max_h: f32) -> (f32, f32) {
    (WIDTH.min(max_w.max(0.0)), HEIGHT.min(max_h.max(0.0)))
}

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
    /// Most wrapped answer lines to show. The shell should set this from
    /// `cfg.assistant.max_lines` when opening the flyout.
    pub max_lines: u32,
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
            max_lines: 6,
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
    ui.block(bounds);
    let anim = state.anim.clamp(0.0, 1.0);
    let panel = bounds.inset(4.0).shifted(0.0, (1.0 - anim) * 8.0);

    ui.canvas
        .shadow(panel, theme.radius_lg, 8.0, theme.shadow.fade(anim));
    let [top, bottom] = theme.mica_gradient();
    ui.canvas
        .gradient_round_top(panel, theme.radius_lg, top.fade(anim), bottom.fade(anim));
    ui.canvas
        .stroke_round_top(panel, theme.radius_lg, 1.0, theme.stroke.fade(anim));

    let submit = false;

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
    // Wrap to the flyout width, capped by the configured line count and by
    // what actually fits; a cut answer ends with an ellipsis.
    let fits = (answer_area.h / 20.0).floor().max(1.0) as usize;
    let cap = (state.max_lines.clamp(1, 12) as usize).min(fits);
    if let Some(answer) = &state.answer {
        let lines = wrap_lines(ui, answer, answer_area.w, 13.0, cap);
        let mut y = answer_area.y;
        for line in &lines {
            ui.canvas
                .text(y_left(answer_area), y, line, 13.0, theme.text);
            y += 20.0;
        }
    } else if let Some(error) = &state.error {
        let lines = wrap_lines(ui, error, answer_area.w, 12.0, cap.min(3));
        let mut y = answer_area.y + 4.0;
        for line in &lines {
            ui.canvas.text(answer_area.x, y, line, 12.0, theme.danger);
            y += 18.0;
        }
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

/// Word-wrap `text` to `width` using real text widths, at most `cap` lines.
/// Words longer than a line are broken by character. When text is cut, the
/// last line ends with an ellipsis.
fn wrap_lines(ui: &mut Ui, text: &str, width: f32, px: f32, cap: usize) -> Vec<String> {
    let paragraphs: Vec<&str> = text.lines().collect();
    let mut lines: Vec<String> = Vec::new();
    let mut truncated = false;
    'outer: for (index, paragraph) in paragraphs.iter().enumerate() {
        if paragraph.trim().is_empty() {
            if !lines.is_empty() && lines.len() < cap {
                lines.push(String::new());
            }
            continue;
        }
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            // Break a single over-long word into fitting chunks.
            let mut rest = word;
            while ui.canvas.text_width(rest, px) > width {
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                    if lines.len() >= cap {
                        truncated = true;
                        break 'outer;
                    }
                }
                let mut end = 0;
                for (index, ch) in rest.char_indices() {
                    if ui.canvas.text_width(&rest[..index + ch.len_utf8()], px) > width {
                        break;
                    }
                    end = index + ch.len_utf8();
                }
                if end == 0 {
                    end = rest.chars().next().map_or(0, |ch| ch.len_utf8());
                }
                lines.push(rest[..end].to_string());
                if lines.len() >= cap {
                    truncated = true;
                    break 'outer;
                }
                rest = &rest[end..];
            }
            if current.is_empty() {
                current.push_str(rest);
            } else if ui.canvas.text_width(&format!("{current} {rest}"), px) <= width {
                current.push(' ');
                current.push_str(rest);
            } else {
                lines.push(std::mem::take(&mut current));
                if lines.len() >= cap {
                    truncated = true;
                    break 'outer;
                }
                current.push_str(rest);
            }
        }
        if !current.is_empty() {
            lines.push(current);
            if lines.len() >= cap {
                truncated = paragraphs[index + 1..]
                    .iter()
                    .any(|line| !line.trim().is_empty());
                break;
            }
        }
    }
    lines.truncate(cap.max(1));
    if truncated {
        if let Some(last) = lines.last_mut() {
            while !last.is_empty() && ui.canvas.text_width(&format!("{last}…"), px) > width {
                last.pop();
            }
            last.push('…');
        }
    }
    lines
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
            // No resubmitting while an answer is already on its way.
            if state.thinking || state.query.trim().is_empty() {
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
                if !key.ctrl && !key.alt && !c.is_control() {
                    if state.query.chars().count() < 512 {
                        state.query.push(c);
                    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn key(keysym: u32, text: Option<char>) -> vetro_core::KeyPress {
        vetro_core::KeyPress {
            keysym,
            text,
            pressed: true,
            ..Default::default()
        }
    }

    #[test]
    fn enter_while_thinking_does_not_resubmit_and_input_is_capped() {
        let mut state = AssistantState {
            query: "ciao".to_string(),
            thinking: true,
            ..Default::default()
        };
        assert!(handle_key(&mut state, key(vetro_core::keys::sym::RETURN, None)).is_none());
        state.thinking = false;
        state.query = "x".repeat(512);
        handle_key(&mut state, key(0x79, Some('y')));
        assert_eq!(state.query.chars().count(), 512);
    }
}
