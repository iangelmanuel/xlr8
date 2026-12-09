//! The commit message box of the Source Control panel (SPEC 17): the
//! multiline [`InputEditor`] of SPEC 08/10 (undo, selection, word moves)
//! drawn in a field, monospaced, growing from one to [`MAX_LINES`] lines
//! and scrolling after that. `Ctrl+Enter` (`Cmd+Enter`) commits; it does
//! nothing anywhere else.

use winit::keyboard::{Key, NamedKey};
use winit::window::CursorIcon;

use crate::editor::InputEditor;
use crate::input::Mods;
use crate::ui::design::{CAPTION, SPACE};
use crate::ui::layout::{Rect, rgba};
use crate::ui::state::{HitRegion, WidgetId};
use crate::ui::text::UiFont;
use crate::ui::widgets::{self, Painter};

/// Lines shown before the box scrolls.
pub const MAX_LINES: usize = 8;

/// One repo's message draft and its view state (in memory only).
#[derive(Debug, Default, Clone)]
pub struct MessageBox {
    pub editor: InputEditor,
    pub scroll_x: f32,
    /// The view follows the cursor on the next frame.
    pub follow: bool,
    /// «Message required»: a commit was asked with an empty message.
    pub required: bool,
    /// Geometry of the last frame (hit testing).
    pub text_rect: Rect,
    pub line_h: f32,
    pub cell_w: f32,
}

/// What a key in the box asks for besides a redraw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoxKey {
    Redraw,
    /// `Ctrl+Enter` / `Cmd+Enter`.
    Commit,
    Copy(String),
    Paste,
    /// `Esc` (or `Tab`): the box gives the keyboard back.
    Leave,
}

impl MessageBox {
    pub fn text(&self) -> &str {
        self.editor.text()
    }

    /// Replaces the whole text as one undoable edit (a message back from
    /// Undo Last Commit, or the AI's): `Ctrl+Z` brings the old one back.
    pub fn set_text(&mut self, text: &str) {
        self.editor.select_all();
        self.editor.insert_str(text);
        self.required = false;
        self.follow = true;
    }

    /// Shows `text` while a message streams in (no undo step per piece).
    pub fn show_streaming(&mut self, text: &str) {
        self.editor = InputEditor::new();
        self.editor.insert_str(text);
        self.follow = true;
    }

    /// The generated `text` replaces `previous` as one edit: `Ctrl+Z`
    /// brings `previous` back.
    pub fn finish_generated(&mut self, previous: &str, text: &str) {
        self.editor = InputEditor::new();
        if !previous.is_empty() {
            self.editor.insert_str(previous);
        }
        self.set_text(text);
    }

    /// Empties the box after a commit (not undoable: a new message starts).
    pub fn clear(&mut self) {
        self.editor = InputEditor::new();
        self.scroll_x = 0.0;
        self.required = false;
    }

    pub fn paste(&mut self, text: &str) {
        self.editor.paste(text);
        self.required = false;
        self.follow = true;
    }

    /// A click (`extend`: with `Shift`) at `(x, y)` places the cursor.
    pub fn pointer(&mut self, x: f32, y: f32, extend: bool) {
        if self.line_h <= 0.0 || self.cell_w <= 0.0 {
            return;
        }
        let row = ((y - self.text_rect.y) / self.line_h).floor().max(0.0) as usize;
        let col = ((x - self.text_rect.x + self.scroll_x) / self.cell_w)
            .round()
            .max(0.0) as usize;
        let line = self.editor.scroll_line() + row;
        self.editor.set_cursor_at_line_col(line, col, extend);
        self.follow = true;
    }

    /// A key while the box has the keyboard.
    pub fn key(&mut self, key: &Key, text: Option<&str>, mods: Mods) -> BoxKey {
        let mac = cfg!(target_os = "macos");
        let cmd = if mac {
            mods.super_key() && !mods.ctrl() && !mods.alt()
        } else {
            mods.ctrl() && !mods.alt() && !mods.super_key()
        };
        let word = if mac {
            mods.alt() && !mods.ctrl() && !mods.super_key()
        } else {
            mods.ctrl() && !mods.alt() && !mods.super_key()
        };
        let shift = mods.shift();
        self.follow = true;
        let ed = &mut self.editor;
        if cmd {
            match key {
                Key::Named(NamedKey::Enter) => return BoxKey::Commit,
                Key::Character(c) => {
                    match c.to_ascii_lowercase().as_str() {
                        "a" => ed.select_all(),
                        "c" => return ed.copy().map_or(BoxKey::Redraw, BoxKey::Copy),
                        "x" => return ed.cut().map_or(BoxKey::Redraw, BoxKey::Copy),
                        "v" => return BoxKey::Paste,
                        "z" => {
                            if shift {
                                ed.redo();
                            } else {
                                ed.undo();
                            }
                        }
                        "y" if !mac => {
                            ed.redo();
                        }
                        _ => {}
                    }
                    return BoxKey::Redraw;
                }
                _ => {}
            }
        }
        let mut typed = false;
        match key {
            Key::Named(NamedKey::Escape | NamedKey::Tab) => return BoxKey::Leave,
            Key::Named(NamedKey::Enter) => {
                ed.insert_newline();
                typed = true;
            }
            Key::Named(NamedKey::Backspace) => {
                typed = if word {
                    ed.delete_word_backward()
                } else {
                    ed.backspace()
                };
            }
            Key::Named(NamedKey::Delete) => {
                typed = if word {
                    ed.delete_word_forward()
                } else {
                    ed.delete_forward()
                };
            }
            Key::Named(NamedKey::ArrowLeft) if word => ed.move_word_left(shift),
            Key::Named(NamedKey::ArrowLeft) => ed.move_left(shift),
            Key::Named(NamedKey::ArrowRight) if word => ed.move_word_right(shift),
            Key::Named(NamedKey::ArrowRight) => ed.move_right(shift),
            Key::Named(NamedKey::ArrowUp) => {
                ed.move_up(shift);
            }
            Key::Named(NamedKey::ArrowDown) => {
                ed.move_down(shift);
            }
            Key::Named(NamedKey::Home) if mods.ctrl() || mods.super_key() => {
                ed.set_cursor_at_line_col(0, 0, shift);
            }
            Key::Named(NamedKey::End) if mods.ctrl() || mods.super_key() => {
                ed.set_cursor_at_line_col(usize::MAX, usize::MAX, shift);
            }
            Key::Named(NamedKey::Home) => ed.move_home(shift),
            Key::Named(NamedKey::End) => ed.move_end(shift),
            _ => {
                if let Some(t) = text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control))
                    && !mods.ctrl()
                    && !mods.super_key()
                {
                    ed.insert_str(t);
                    typed = true;
                }
            }
        }
        if typed {
            self.required = false;
        }
        BoxKey::Redraw
    }
}

/// Height the box wants for its text at `line_h` (one to [`MAX_LINES`]
/// lines plus padding).
pub fn box_height(p: &Painter, mb: &MessageBox, line_h: f32) -> f32 {
    let lines = mb.editor.line_count().clamp(1, MAX_LINES) as f32;
    (lines * line_h + p.s(SPACE[2]) * 2.0).ceil()
}

/// Line height of the box's monospaced text.
pub fn line_height(p: &mut Painter) -> (f32, f32) {
    let shaped = p.text("0", UiFont::Mono, CAPTION.size * p.scale, 400, None);
    (
        shaped.width.max(1.0),
        (CAPTION.line_height * p.scale).round().max(shaped.height),
    )
}

/// Draws the box in `rect`: field, text (or `placeholder`), selection and
/// the caret while `focused`. `right_pad` keeps room for a button inside.
pub fn render(
    p: &mut Painter,
    mb: &mut MessageBox,
    rect: Rect,
    placeholder: &str,
    focused: bool,
    right_pad: f32,
    hits: &mut Vec<HitRegion>,
) {
    let t = *p.tokens();
    widgets::field_box(p, rect, focused, mb.required, rect);
    let (cell_w, line_h) = line_height(p);
    let pad = p.s(SPACE[2]);
    let text_rect = Rect::new(
        rect.x + pad,
        rect.y + pad,
        (rect.w - pad * 2.0 - right_pad).max(0.0),
        (rect.h - pad * 2.0).max(0.0),
    );
    mb.text_rect = text_rect;
    mb.line_h = line_h;
    mb.cell_w = cell_w;
    hits.push(HitRegion {
        id: WidgetId::ScmMessageBox,
        rect,
        cursor: CursorIcon::Text,
        tooltip: None,
        enabled: true,
    });
    let visible = ((text_rect.h / line_h).floor() as usize).max(1);
    if mb.follow {
        mb.editor.ensure_cursor_visible(visible);
    }
    let line_count = mb.editor.line_count();
    let max_first = line_count.saturating_sub(visible);
    if mb.editor.scroll_line() > max_first {
        mb.editor.set_scroll_line(max_first);
    }
    let first = mb.editor.scroll_line();
    let (cur_line, cur_col) = mb.editor.cursor_line_col();
    if mb.follow {
        let cx = cur_col as f32 * cell_w;
        if cx < mb.scroll_x {
            mb.scroll_x = (cx - cell_w * 4.0).max(0.0);
        } else if cx > mb.scroll_x + text_rect.w - cell_w * 2.0 {
            mb.scroll_x = cx - text_rect.w + cell_w * 6.0;
        }
        mb.follow = false;
    }
    mb.scroll_x = mb.scroll_x.max(0.0);
    let font_px = CAPTION.size * p.scale;

    if mb.editor.is_empty() {
        let shaped = p.text(placeholder, UiFont::Sans, font_px, 400, Some(text_rect.w));
        p.emit_centered_y(
            &shaped,
            text_rect.x,
            text_rect.y,
            line_h,
            rgba(t.text_muted, 1.0),
            text_rect,
        );
    }
    let selection = mb.editor.selection_range();
    let text = mb.editor.text().to_owned();
    for row in 0..visible.min(line_count.saturating_sub(first)) {
        let line = first + row;
        let (start, end) = mb.editor.line_byte_bounds(line);
        let y = text_rect.y + row as f32 * line_h;
        let x0 = text_rect.x - mb.scroll_x;
        if let Some((s, e)) = selection {
            let (from, to) = (s.max(start), e.min(end));
            let to_eol = e > end;
            if from < to || (to_eol && s <= end) {
                let c0 = text[start..from.min(end).max(start)].chars().count() as f32;
                let c1 = text[start..to.max(start)].chars().count() as f32
                    + if to_eol { 0.5 } else { 0.0 };
                p.rect(
                    Rect::new(x0 + c0 * cell_w, y, ((c1 - c0) * cell_w).max(1.0), line_h),
                    rgba(p.theme.selection_background, 0.9),
                    None,
                    0.0,
                    text_rect,
                );
            }
        }
        let content = &text[start..end];
        if !content.is_empty() {
            let shaped = p.text(content, UiFont::Mono, font_px, 400, None);
            let fg = p.fg(0.95);
            p.emit_centered_y(&shaped, x0, y, line_h, fg, text_rect);
        }
        if focused && line == cur_line {
            let caret_w = p.s(1.5).max(1.0);
            p.rect(
                Rect::new(x0 + cur_col as f32 * cell_w, y, caret_w, line_h),
                rgba(t.accent, 1.0),
                None,
                0.0,
                text_rect,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_generated_message_is_one_undoable_edit() {
        let mut mb = MessageBox::default();
        mb.editor.insert_str("my draft");
        mb.show_streaming("feat: par");
        assert_eq!(mb.text(), "feat: par");
        mb.finish_generated("my draft", "feat: parse things");
        assert_eq!(mb.text(), "feat: parse things");
        assert!(mb.editor.undo());
        assert_eq!(mb.text(), "my draft", "Ctrl+Z brings the old text back");

        let mut empty = MessageBox::default();
        empty.finish_generated("", "fix: x");
        assert_eq!(empty.text(), "fix: x");
        empty.clear();
        assert!(empty.text().is_empty());
    }
}
