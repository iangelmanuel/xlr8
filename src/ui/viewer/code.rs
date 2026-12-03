//! The code viewer's body (SPEC 13): line numbers in a gutter, the text in
//! the user's monospace font, the current line and the selection. Only the
//! visible lines are shaped and painted; columns come from the font's
//! advance, so a line is cut to the visible columns before shaping.

use crate::files::document;

use super::super::design::{SPACE, WEIGHT_REGULAR};
use super::super::layout::{Rect, rgba};
use super::super::state::HitRegion;
use super::super::text::UiFont;
use super::super::widgets::Painter;
use super::{FileView, ViewerParams, push_text_hit};

/// Lines beyond the visible ones that the viewer models (highlight
/// requests ask for them ahead of the scroll).
#[allow(dead_code)] // Highlight requests (SPEC 13 step 13).
pub const MARGIN_LINES: usize = 20;

/// The lines to model when `top` is the first visible one and `visible`
/// fit: the visible ones and [`MARGIN_LINES`] on each side.
#[allow(dead_code)] // Highlight requests (SPEC 13 step 13).
pub fn modeled_range(top: f32, visible: f32, count: usize) -> std::ops::Range<usize> {
    let first = top.floor().max(0.0) as usize;
    let start = first.saturating_sub(MARGIN_LINES);
    let end = (first + visible.ceil() as usize + 1 + MARGIN_LINES).min(count);
    start.min(end)..end
}

/// Digits of the gutter for `count` lines (at least 3).
pub fn gutter_digits(count: usize) -> usize {
    count.max(1).to_string().len().max(3)
}

pub(super) fn render_code(
    p: &mut Painter,
    view: &mut FileView,
    params: &ViewerParams,
    hits: &mut Vec<HitRegion>,
    body: Rect,
) {
    let Some(doc) = view.doc.as_ref() else {
        return;
    };
    let t = *p.tokens();
    let line_h = view.layout.line_h;
    let char_w = view.layout.char_w;
    let size = params.font_px / p.scale;
    let pad = p.s(SPACE[4]);
    let gutter_w = (gutter_digits(doc.line_count()) as f32 * char_w + pad * 2.0).ceil();
    let text = Rect::new(
        body.x + gutter_w,
        body.y,
        (body.w - gutter_w).max(0.0),
        body.h,
    );
    view.layout.text = text;
    push_text_hit(hits, body);
    view.scroll_x = view.scroll_x.clamp(0.0, view.max_scroll_x());

    let top = params.top.max(0.0);
    let first = top.floor() as usize;
    let dy = ((top - first as f32) * line_h).round();
    let rows = (body.h / line_h).ceil() as usize + 1;
    let col0 = (view.scroll_x / char_w).floor() as usize;
    let shift = view.scroll_x - col0 as f32 * char_w;
    let cols = (text.w / char_w).ceil() as usize + 2;
    let selection = view.selection.map(|s| s.ordered());
    let current = view.selection.map(|s| s.head.line as usize);
    let muted = rgba(t.text_muted, 1.0);
    let fg = p.fg(1.0);
    let sel_color = rgba(p.theme.selection_background, 0.9);

    for row in 0..rows {
        let i = first + row;
        if i >= doc.line_count() {
            break;
        }
        let y = body.y + row as f32 * line_h - dy;
        let line = doc.line(i);
        if current == Some(i) {
            p.rect(
                Rect::new(body.x, y, body.w, line_h),
                rgba(t.accent_soft, 0.6),
                None,
                0.0,
                body,
            );
        }
        if let Some((start, end)) = selection
            && start != end
            && (start.line as usize..=end.line as usize).contains(&i)
        {
            let from = if start.line as usize == i {
                document::column_of_byte(line, start.byte as usize)
            } else {
                0
            };
            let to = if end.line as usize == i {
                document::column_of_byte(line, end.byte as usize)
            } else {
                // The newline counts as one column.
                document::display_columns(line) + 1
            };
            if to > from {
                let x0 = text.x + from as f32 * char_w - view.scroll_x;
                let w = (to - from) as f32 * char_w;
                p.rect(Rect::new(x0, y, w, line_h), sel_color, None, 0.0, text);
            }
        }
        let number = (i + 1).to_string();
        let shaped = p.text(&number, UiFont::Mono, size, WEIGHT_REGULAR, None);
        let nx = body.x + gutter_w - pad - shaped.width;
        let gutter = Rect::new(body.x, body.y, gutter_w, body.h);
        let color = if current == Some(i) { fg } else { muted };
        p.emit_centered_y(&shaped, nx, y, line_h, color, gutter);
        let painted = document::painted_slice(line, col0, cols);
        if !painted.trim_end().is_empty() {
            let shaped = p.text(&painted, UiFont::Mono, size, WEIGHT_REGULAR, None);
            p.emit_centered_y(&shaped, text.x - shift, y, line_h, fg, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modeled_lines_have_a_margin() {
        assert_eq!(modeled_range(0.0, 30.0, 1000), 0..51);
        assert_eq!(modeled_range(100.5, 30.0, 1000), 80..151);
        assert_eq!(modeled_range(990.0, 30.0, 1000), 970..1000);
        assert_eq!(modeled_range(0.0, 30.0, 0), 0..0);
    }

    #[test]
    fn gutter_fits_the_last_number() {
        assert_eq!(gutter_digits(0), 3);
        assert_eq!(gutter_digits(99), 3);
        assert_eq!(gutter_digits(10_000), 5);
    }
}
