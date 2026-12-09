//! Links in the terminal output: OSC 8 hyperlinks and URLs found by regex
//! in the logical line under the pointer.
//!
//! Detection only runs on demand (Ctrl/Cmd held over a new cell), so plain
//! output never pays for the regex.

use std::cell::RefCell;

use alacritty_terminal::Term;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Point};
use alacritty_terminal::term::search::RegexSearch;

/// Schemes a link may open with. Anything else (`javascript:`,
/// `ms-msdt:`...) is ignored, so terminal output cannot launch handlers.
const ALLOWED_SCHEMES: [&str; 4] = ["http", "https", "mailto", "file"];

/// URL candidates (the list Alacritty uses). Disallowed schemes are found
/// too and rejected by [`allowed_scheme`] when opening.
const URL_PATTERN: &str = "(ipfs:|ipns:|magnet:|mailto:|gemini://|gopher://|https://|http://|news:|file:|git://|ssh:|ftp://)[^\u{0000}-\u{001F}\u{007F}-\u{009F}<>\"\\s{-}\\^⟨⟩`\\\\]+";

/// Characters dropped from the end of a URL: sentence punctuation.
const TRAILING_PUNCTUATION: &[char] = &['.', ',', ';', ':', '!', '?', '\'', '"'];

thread_local! {
    /// Compiled once per thread (the event loop), on first use.
    static URL_REGEX: RefCell<Option<RegexSearch>> = const { RefCell::new(None) };
}

/// A link and the cells it covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub uri: String,
    pub start: Point,
    pub end: Point,
}

/// The link under `point`: an OSC 8 hyperlink first, else a URL in the
/// logical line (wrapped lines included).
pub fn link_at<T>(term: &Term<T>, point: Point) -> Option<Link> {
    // A cell from before a resize may be outside the grid now (a mosaic
    // window shrank under the pointer).
    let grid = term.grid();
    let top = -(grid.history_size() as i32);
    let bottom = grid.screen_lines() as i32;
    if point.column.0 >= grid.columns() || point.line.0 < top || point.line.0 >= bottom {
        return None;
    }
    hyperlink_at(term, point).or_else(|| url_at(term, point))
}

/// Whether `uri` uses one of [`ALLOWED_SCHEMES`].
pub fn allowed_scheme(uri: &str) -> bool {
    let Some((scheme, _)) = uri.split_once(':') else {
        return false;
    };
    ALLOWED_SCHEMES
        .iter()
        .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
}

/// `candidate` without trailing punctuation and unbalanced closing
/// brackets: `https://a.b/c).` → `https://a.b/c`, while
/// `https://a.b/(x)` keeps its balanced parenthesis.
pub fn trim_url(candidate: &str) -> &str {
    let mut url = candidate;
    loop {
        let Some(last) = url.chars().next_back() else {
            return url;
        };
        let unbalanced = |open: char, close: char| {
            last == close && url.matches(close).count() > url.matches(open).count()
        };
        if TRAILING_PUNCTUATION.contains(&last) || unbalanced('(', ')') || unbalanced('[', ']') {
            url = &url[..url.len() - last.len_utf8()];
        } else {
            return url;
        }
    }
}

/// Bounds of the logical line holding `point`.
fn logical_line<T>(term: &Term<T>, point: Point) -> (Point, Point) {
    (term.line_search_left(point), term.line_search_right(point))
}

/// The cell before `point` within `[start, ..]`.
fn prev<T>(term: &Term<T>, point: Point, start: Point) -> Option<Point> {
    if point <= start {
        None
    } else if point.column.0 > 0 {
        Some(Point::new(point.line, point.column - 1))
    } else {
        Some(Point::new(point.line - 1, term.last_column()))
    }
}

/// The cell after `point` within `[.., end]`.
fn next<T>(term: &Term<T>, point: Point, end: Point) -> Option<Point> {
    if point >= end {
        None
    } else if point.column < term.last_column() {
        Some(Point::new(point.line, point.column + 1))
    } else {
        Some(Point::new(point.line + 1, Column(0)))
    }
}

/// The OSC 8 hyperlink at `point` and the run of cells that share it.
fn hyperlink_at<T>(term: &Term<T>, point: Point) -> Option<Link> {
    let grid = term.grid();
    let link = grid[point].hyperlink()?;
    let (line_start, line_end) = logical_line(term, point);
    let mut start = point;
    while let Some(p) = prev(term, start, line_start) {
        if grid[p].hyperlink().as_ref() != Some(&link) {
            break;
        }
        start = p;
    }
    let mut end = point;
    while let Some(p) = next(term, end, line_end) {
        if grid[p].hyperlink().as_ref() != Some(&link) {
            break;
        }
        end = p;
    }
    Some(Link {
        uri: link.uri().to_owned(),
        start,
        end,
    })
}

/// The URL covering `point` in its logical line, trimmed.
fn url_at<T>(term: &Term<T>, point: Point) -> Option<Link> {
    let (line_start, line_end) = logical_line(term, point);
    URL_REGEX.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            match RegexSearch::new(URL_PATTERN) {
                Ok(regex) => *slot = Some(regex),
                Err(err) => {
                    log::warn!("URL regex failed to build: {err}");
                    return None;
                }
            }
        }
        let regex = slot.as_mut()?;
        let mut origin = line_start;
        while let Some(found) = term.regex_search_right(regex, origin, line_end) {
            let (start, end) = (*found.start(), *found.end());
            if start > point {
                return None;
            }
            let text = term.bounds_to_string(start, end);
            let trimmed = trim_url(&text);
            let mut trimmed_end = end;
            for _ in 0..text.chars().count() - trimmed.chars().count() {
                trimmed_end = prev(term, trimmed_end, start)?;
            }
            if point <= trimmed_end {
                return Some(Link {
                    uri: trimmed.to_owned(),
                    start,
                    end: trimmed_end,
                });
            }
            origin = next(term, end, line_end)?;
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::index::Line;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;

    use crate::session::TermSize;

    fn term(cols: usize, input: &[u8]) -> Term<VoidListener> {
        let mut term = Term::new(Config::default(), &TermSize { cols, rows: 4 }, VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, input);
        term
    }

    fn p(line: i32, col: usize) -> Point {
        Point::new(Line(line), Column(col))
    }

    #[test]
    fn trims_trailing_punctuation_and_unbalanced_parens() {
        assert_eq!(trim_url("https://a.b/c)."), "https://a.b/c");
        assert_eq!(trim_url("https://a.b/(x))"), "https://a.b/(x)");
        assert_eq!(trim_url("https://a.b/(x)"), "https://a.b/(x)");
        assert_eq!(trim_url("https://a.b/c,"), "https://a.b/c");
        assert_eq!(trim_url("https://a.b/[1]]"), "https://a.b/[1]");
        assert_eq!(trim_url("https://a.b/c"), "https://a.b/c");
    }

    #[test]
    fn scheme_allowlist() {
        assert!(allowed_scheme("https://example.com"));
        assert!(allowed_scheme("HTTP://example.com"));
        assert!(allowed_scheme("mailto:a@b.c"));
        assert!(allowed_scheme("file:///C:/x.txt"));
        assert!(!allowed_scheme("javascript:alert(1)"));
        assert!(!allowed_scheme("ms-settings:display"));
        assert!(!allowed_scheme("ssh://host"));
        assert!(!allowed_scheme("no scheme"));
    }

    #[test]
    fn finds_the_url_under_the_point() {
        let t = term(40, b"see https://example.com/a_(b) now.");
        let link = link_at(&t, p(0, 10)).unwrap();
        assert_eq!(link.uri, "https://example.com/a_(b)");
        assert_eq!(link.start, p(0, 4));
        assert_eq!(link.end, p(0, 28));
        assert_eq!(link_at(&t, p(0, 1)), None);
        assert_eq!(link_at(&t, p(0, 31)), None);
    }

    #[test]
    fn trailing_punctuation_is_not_part_of_the_link() {
        let t = term(40, b"(https://a.b/c).");
        let link = link_at(&t, p(0, 3)).unwrap();
        assert_eq!(link.uri, "https://a.b/c");
        assert_eq!(link.end, p(0, 13));
        // The ')' after the URL is outside it.
        assert_eq!(link_at(&t, p(0, 14)), None);
    }

    #[test]
    fn second_url_on_a_line() {
        let t = term(60, b"http://one.example and https://two.example");
        assert_eq!(link_at(&t, p(0, 30)).unwrap().uri, "https://two.example");
    }

    #[test]
    fn url_across_a_wrapped_line() {
        // 10 columns: the URL wraps onto the next line.
        let t = term(10, b"https://example.com/x");
        let link = link_at(&t, p(1, 2)).unwrap();
        assert_eq!(link.uri, "https://example.com/x");
        assert_eq!(link.start, p(0, 0));
        assert_eq!(link.end, p(2, 0));
    }

    #[test]
    fn osc8_hyperlink_has_priority() {
        let t = term(
            40,
            b"\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\ after",
        );
        let link = link_at(&t, p(0, 2)).unwrap();
        assert_eq!(link.uri, "https://example.com");
        assert_eq!(link.start, p(0, 0));
        assert_eq!(link.end, p(0, 3));
        assert_eq!(link_at(&t, p(0, 6)), None);
    }

    #[test]
    fn osc8_with_a_disallowed_scheme_is_found_but_not_allowed() {
        let t = term(40, b"\x1b]8;;ms-settings:display\x1b\\open\x1b]8;;\x1b\\");
        let link = link_at(&t, p(0, 0)).unwrap();
        assert!(!allowed_scheme(&link.uri));
    }
}
