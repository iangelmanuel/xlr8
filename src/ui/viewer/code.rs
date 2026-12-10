//! The code viewer's body (SPEC 13): line numbers in a gutter, the text in
//! the user's monospace font, the current line and the selection. Only the
//! visible lines are shaped and painted; columns come from the font's
//! advance, so a line is cut to the visible columns before shaping.

use crate::config::theme::{ResolvedSyntax, Rgb};
use crate::files::document::{MAX_PAINTED_CHARS, TAB_WIDTH};
use crate::files::highlight::{StyledSpan, SyntaxColor};

use super::super::design::{SPACE, WEIGHT_REGULAR};

/// Weight of `markup.heading`.
const WEIGHT_BOLD: u16 = 700;
use super::super::layout::{Rect, rgba};
use super::super::state::HitRegion;
use super::super::text::UiFont;
use super::super::widgets::Painter;
use super::{FileView, ViewerParams, push_text_hit};

/// Lines beyond the visible ones that the viewer models (highlight
/// requests ask for them ahead of the scroll).
pub const MARGIN_LINES: usize = 20;

/// The lines to model when `top` is the first visible one and `visible`
/// fit: the visible ones and [`MARGIN_LINES`] on each side.
pub fn modeled_range(top: f32, visible: f32, count: usize) -> std::ops::Range<usize> {
    let first = top.floor().max(0.0) as usize;
    let start = first.saturating_sub(MARGIN_LINES);
    let end = (first + visible.ceil() as usize + 1 + MARGIN_LINES).min(count);
    start.min(end)..end
}

/// A stretch of painted text in one color, starting at display column
/// `col`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub col: usize,
    pub text: String,
    pub color: SyntaxColor,
    pub bold: bool,
}

/// Display column of UTF-8 byte offset `byte` in `line`, expanding tabs to
/// `tab_size` stops.
pub fn column_of_byte_tab(line: &str, byte: usize, tab_size: usize) -> usize {
    let tab = tab_size.max(1);
    let end = byte.min(line.len());
    let mut col = 0usize;
    for (i, c) in line.char_indices() {
        if i >= end {
            break;
        }
        if c == '\t' {
            col = (col / tab + 1) * tab;
        } else {
            col += 1;
        }
    }
    col
}

/// Display width of `line` in columns, expanding tabs to `tab_size` stops.
pub fn display_columns_tab(line: &str, tab_size: usize) -> usize {
    column_of_byte_tab(line, line.len(), tab_size)
}

/// The painted text of `line` in display columns `[first, first + count)`
/// (tabs expanded to [`TAB_WIDTH`], `…` past [`MAX_PAINTED_CHARS`]), split
/// where the color of `spans` changes.
pub fn painted_runs(line: &str, spans: &[StyledSpan], first: usize, count: usize) -> Vec<Run> {
    painted_runs_with_tab(line, spans, first, count, TAB_WIDTH)
}

/// Same as [`painted_runs`] with an explicit `tab_size` stop width.
pub fn painted_runs_with_tab(
    line: &str,
    spans: &[StyledSpan],
    first: usize,
    count: usize,
    tab_size: usize,
) -> Vec<Run> {
    let mut runs = Vec::new();
    painted_runs_into(line, spans, first, count, tab_size, &mut runs);
    runs
}

/// Populates `runs` (clearing any previous contents) with the painted text of
/// `line` in display columns `[first, first + count)`, tracking the current
/// run's end column in O(1) to avoid O(N²) char counting.
pub fn painted_runs_into(
    line: &str,
    spans: &[StyledSpan],
    first: usize,
    count: usize,
    tab_size: usize,
    runs: &mut Vec<Run>,
) {
    runs.clear();
    let tab = tab_size.max(1);
    let end = first.saturating_add(count);
    let mut last_end_col = 0usize;
    let mut push = |col: usize, c: char, color: SyntaxColor, bold: bool| {
        if let Some(last) = runs.last_mut()
            && last.color == color
            && last.bold == bold
            && last_end_col == col
        {
            last.text.push(c);
            last_end_col = col + 1;
            return;
        }
        let mut text = String::with_capacity(16);
        text.push(c);
        runs.push(Run {
            col,
            text,
            color,
            bold,
        });
        last_end_col = col + 1;
    };
    let mut col = 0usize;
    let mut si = 0usize;
    for (i, c) in line.char_indices() {
        if col >= end {
            break;
        }
        if col >= MAX_PAINTED_CHARS {
            if col >= first {
                push(col, '…', SyntaxColor::Plain, false);
            }
            break;
        }
        while si < spans.len() && (spans[si].byte_end as usize) <= i {
            si += 1;
        }
        let (color, bold) = match spans.get(si) {
            Some(s) if (s.byte_start as usize) <= i => (s.color, s.bold),
            _ => (SyntaxColor::Plain, false),
        };
        if c == '\t' {
            let next = (col / tab + 1) * tab;
            for k in col.max(first)..next.min(end) {
                push(k, ' ', color, bold);
            }
            col = next;
        } else {
            if col >= first {
                push(col, c, color, bold);
            }
            col += 1;
        }
    }
}

/// Formats `n` in base-10 into a stack buffer without heap allocation.
fn format_usize_stack(mut n: usize, buf: &mut [u8; 20]) -> &str {
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    // SAFETY: `buf[i..]` contains only ASCII digits `b'0'..=b'9'`.
    unsafe { std::str::from_utf8_unchecked(&buf[i..]) }
}

/// The theme color of `color` (`Plain`: the foreground).
pub fn resolve_color(syntax: &ResolvedSyntax, color: SyntaxColor, foreground: Rgb) -> Rgb {
    match color {
        SyntaxColor::Comment => syntax.comment,
        SyntaxColor::String => syntax.string,
        SyntaxColor::Number => syntax.number,
        SyntaxColor::Keyword => syntax.keyword,
        SyntaxColor::Function => syntax.function,
        SyntaxColor::Type => syntax.r#type,
        SyntaxColor::Parameter => syntax.parameter,
        SyntaxColor::Tag => syntax.tag,
        SyntaxColor::Property => syntax.property,
        SyntaxColor::Operator => syntax.operator,
        SyntaxColor::Punctuation => syntax.punctuation,
        SyntaxColor::Heading => syntax.heading,
        SyntaxColor::Plain => foreground,
    }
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
    let line_count = view.line_count();
    if line_count == 0 {
        return;
    }
    let t = *p.tokens();
    let tab_size = usize::from(params.tab_size.clamp(1, 8));
    let line_h = view.layout.line_h;
    let char_w = view.layout.char_w;
    let size = params.font_px / p.scale;
    let pad = p.s(SPACE[4]);
    let gutter_w = (gutter_digits(line_count) as f32 * char_w + pad * 2.0).ceil();
    let text = Rect::new(
        body.x + gutter_w,
        body.y,
        (body.w - gutter_w).max(0.0),
        body.h,
    );
    view.layout.text = text;
    push_text_hit(hits, body);
    view.scroll_x = view.scroll_x.clamp(0.0, view.max_scroll_x());
    let scroll_x = view.scroll_x;

    let top = params.top.max(0.0);
    let first = top.floor() as usize;
    let dy = ((top - first as f32) * line_h).round();
    let rows = (body.h / line_h).ceil() as usize + 1;
    let col0 = (scroll_x / char_w).floor() as usize;
    let shift = scroll_x - col0 as f32 * char_w;
    let cols = (text.w / char_w).ceil() as usize + 2;

    let (current, selection, matching, cursor) = if let Some(buf) = &view.buffer {
        let sel = buf
            .selection()
            .map(|(a, b)| ((a.line, a.byte_col), (b.line, b.byte_col)));
        let bracket = buf
            .matching_bracket()
            .map(|(a, b)| ((a.line, a.byte_col), (b.line, b.byte_col)));
        let show_caret = view.is_editable()
            && params.focused
            && view.goto.is_none()
            && !view.search.as_ref().is_some_and(|s| s.focused);
        let caret = show_caret.then_some((buf.cursor.line, buf.cursor.byte_col));
        (Some(buf.cursor.line), sel, bracket, caret)
    } else {
        let sel = view.selection.filter(|s| !s.is_empty()).map(|s| {
            let (a, b) = s.ordered();
            (
                (a.line as usize, a.byte as usize),
                (b.line as usize, b.byte as usize),
            )
        });
        let cur = view.selection.map(|s| s.head.line as usize);
        (cur, sel, None, None)
    };

    let muted = rgba(t.text_muted, 1.0);
    let fg = p.fg(1.0);
    let sel_color = rgba(p.theme.selection_background, 0.9);
    let active_line_bg = rgba(t.accent_soft, if params.focused { 0.55 } else { 0.32 });
    let bracket_bg = rgba(t.accent_soft, 0.9);
    let bracket_border = Some(rgba(t.accent, 0.75));
    let bracket_radius = p.s(2.0);
    let caret_color = rgba(p.theme.cursor, 1.0);
    let beam_w = p.s(2.0).round().max(2.0);
    let gutter = Rect::new(body.x, body.y, gutter_w, body.h);

    let buf_ref = &view.buffer;
    let doc_ref = &view.doc;
    let highlight = &mut view.highlight;
    let search_ref = &view.search;
    let max_columns = &mut view.max_columns;
    let mut runs_scratch: Vec<Run> = Vec::new();
    let mut num_buf = [0u8; 20];

    for row in 0..rows {
        let i = first + row;
        if i >= line_count {
            break;
        }
        let y = body.y + row as f32 * line_h - dy;
        let line = if let Some(buf) = buf_ref {
            buf.line(i)
        } else {
            doc_ref.as_ref().map_or("", |d| d.line(i))
        };
        let line_cols = display_columns_tab(line, tab_size).min(MAX_PAINTED_CHARS + 1);
        if line_cols > *max_columns {
            *max_columns = line_cols;
        }

        if current == Some(i) {
            p.rect(
                Rect::new(body.x, y, body.w, line_h),
                active_line_bg,
                None,
                0.0,
                body,
            );
        }
        if let Some(((sl, sb), (el, eb))) = selection
            && (sl..=el).contains(&i)
        {
            let from = if sl == i {
                column_of_byte_tab(line, sb, tab_size)
            } else {
                0
            };
            let to = if el == i {
                column_of_byte_tab(line, eb, tab_size)
            } else {
                // The newline counts as one column.
                display_columns_tab(line, tab_size) + 1
            };
            if to > from {
                let x0 = text.x + from as f32 * char_w - scroll_x;
                let w = (to - from) as f32 * char_w;
                p.rect(Rect::new(x0, y, w, line_h), sel_color, None, 0.0, text);
            }
        }
        if let Some(search) = search_ref {
            let (base, found) = search.on_line(i as u32);
            for (k, &(_, a, b)) in found.iter().enumerate() {
                let from = column_of_byte_tab(line, a as usize, tab_size);
                let to = column_of_byte_tab(line, b as usize, tab_size);
                let is_current = search.current == Some(base + k);
                let color = if is_current {
                    rgba(t.accent, 0.55)
                } else {
                    rgba(t.accent_soft, 1.0)
                };
                let x0 = text.x + from as f32 * char_w - scroll_x;
                let w = (to.saturating_sub(from)).max(1) as f32 * char_w;
                p.rect(Rect::new(x0, y, w, line_h), color, None, 0.0, text);
            }
        }
        if let Some((b1, b2)) = matching {
            for (bl, bb) in [b1, b2] {
                if bl == i {
                    let col = column_of_byte_tab(line, bb, tab_size);
                    let bx = text.x + col as f32 * char_w - scroll_x;
                    p.rect(
                        Rect::new(bx, y, char_w, line_h),
                        bracket_bg,
                        bracket_border,
                        bracket_radius,
                        text,
                    );
                }
            }
        }

        let number = format_usize_stack(i + 1, &mut num_buf);
        let shaped = p.text(number, UiFont::Mono, size, WEIGHT_REGULAR, None);
        let nx = body.x + gutter_w - pad - shaped.width;
        let color = if current == Some(i) { fg } else { muted };
        p.emit_centered_y(&shaped, nx, y, line_h, color, gutter);

        let spans = highlight.get(i as u32).unwrap_or(&[]);
        painted_runs_into(line, spans, col0, cols, tab_size, &mut runs_scratch);
        for run in &runs_scratch {
            if run.text.trim_end().is_empty() {
                continue;
            }
            let weight = if run.bold {
                WEIGHT_BOLD
            } else {
                WEIGHT_REGULAR
            };
            let shaped = p.text(&run.text, UiFont::Mono, size, weight, None);
            let color = rgba(resolve_color(&t.syntax, run.color, p.theme.foreground), 1.0);
            let x = text.x - shift + (run.col - col0) as f32 * char_w;
            p.emit_centered_y(&shaped, x, y, line_h, color, text);
        }

        if let Some((cl, cb)) = cursor
            && cl == i
        {
            let col = column_of_byte_tab(line, cb, tab_size);
            let cx = (text.x + col as f32 * char_w - scroll_x).floor();
            p.rect(
                Rect::new(cx, y + 1.0, beam_w, (line_h - 2.0).max(2.0)),
                caret_color,
                None,
                0.0,
                text,
            );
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
    fn runs_follow_the_spans_and_tabs() {
        let span = |a, b, color| StyledSpan {
            byte_start: a,
            byte_end: b,
            color,
            bold: false,
        };
        let spans = [
            span(0, 2, SyntaxColor::Keyword),
            span(4, 7, SyntaxColor::String),
        ];
        let runs = painted_runs("fn\tx\"s\" y", &spans, 0, 40);
        let summary: Vec<(usize, &str, SyntaxColor)> = runs
            .iter()
            .map(|r| (r.col, r.text.as_str(), r.color))
            .collect();
        assert_eq!(
            summary,
            vec![
                (0, "fn", SyntaxColor::Keyword),
                (2, "  x", SyntaxColor::Plain),
                (5, "\"s\"", SyntaxColor::String),
                (8, " y", SyntaxColor::Plain),
            ]
        );
        // A window that starts inside the tab.
        let runs = painted_runs("fn\tx", &spans, 3, 10);
        assert_eq!(runs[0].col, 3);
        assert_eq!(runs[0].text, " x");
        // Without spans it is the plain painted slice.
        let plain: String = painted_runs("a\tb", &[], 0, 10)
            .iter()
            .map(|r| r.text.as_str())
            .collect();
        assert_eq!(plain, crate::files::document::painted_slice("a\tb", 0, 10));
        // Custom tab width of 2 expands `\t` to 2 spaces at column 0.
        let tab2: String = painted_runs_with_tab("\tx", &[], 0, 10, 2)
            .iter()
            .map(|r| r.text.as_str())
            .collect();
        assert_eq!(tab2, "  x");
        assert_eq!(column_of_byte_tab("\tx", 1, 2), 2);
        assert_eq!(display_columns_tab("a\tb", 2), 3);
    }

    #[test]
    fn gutter_fits_the_last_number() {
        assert_eq!(gutter_digits(0), 3);
        assert_eq!(gutter_digits(99), 3);
        assert_eq!(gutter_digits(10_000), 5);
    }
}
