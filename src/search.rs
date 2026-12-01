//! Search in the terminal output (grid + scrollback) with `alacritty_terminal`'s
//! `RegexSearch`.
//!
//! Incremental: every change of the query searches again from the bottom
//! towards older output. There is no total match count: it would walk the
//! whole history on every key.

use alacritty_terminal::Term;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Boundary, Column, Direction, Line, Point, Side};
use alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};

/// Characters with a meaning in regex syntax, escaped for literal search.
const REGEX_META: &[char] = &[
    '\\', '.', '+', '*', '?', '(', ')', '|', '[', ']', '{', '}', '^', '$', '#', '&', '-', '~',
];

/// The regex for `query`. Case is explicit (`(?i)` / `(?-i)`), so the
/// behavior never depends on `RegexSearch`'s smart case; a literal query
/// is escaped.
pub fn pattern(query: &str, case_sensitive: bool, regex: bool) -> String {
    let mut out = String::from(if case_sensitive { "(?-i)" } else { "(?i)" });
    if regex {
        out.push_str(query);
    } else {
        for c in query.chars() {
            if REGEX_META.contains(&c) {
                out.push('\\');
            }
            out.push(c);
        }
    }
    out
}

/// State of the search bar.
#[derive(Debug, Default)]
pub struct SearchState {
    pub query: String,
    /// Case-sensitive matching (off by default).
    pub case_sensitive: bool,
    /// Query is a regex (off by default: literal).
    pub regex: bool,
    compiled: Option<RegexSearch>,
    /// The query is an invalid regex.
    pub error: bool,
    /// The selected match.
    pub current: Option<Match>,
    /// Matches in the viewport, for highlighting.
    pub visible: Vec<Match>,
}

impl SearchState {
    /// Recompiles the query after a change and searches again from the
    /// bottom.
    pub fn update<T>(&mut self, term: &Term<T>) {
        self.current = None;
        self.compiled = None;
        self.error = false;
        if !self.query.is_empty() {
            match RegexSearch::new(&pattern(&self.query, self.case_sensitive, self.regex)) {
                Ok(regex) => self.compiled = Some(regex),
                Err(_) => self.error = true,
            }
        }
        self.search_from_bottom(term);
    }

    /// Selects the newest match, searching up from the bottom of the grid.
    pub fn search_from_bottom<T>(&mut self, term: &Term<T>) {
        let bottom = Point::new(Line(term.screen_lines() as i32 - 1), term.last_column());
        self.current = self.search(term, bottom, Direction::Left);
    }

    /// Selects the next older match, wrapping to the newest at the top.
    pub fn next_older<T>(&mut self, term: &Term<T>) {
        let Some(current) = &self.current else {
            return self.search_from_bottom(term);
        };
        let origin = current.start().sub(term, Boundary::None, 1);
        self.current = self.search(term, origin, Direction::Left);
    }

    /// Selects the next newer match, wrapping to the oldest at the bottom.
    pub fn next_newer<T>(&mut self, term: &Term<T>) {
        let Some(current) = &self.current else {
            return self.search_from_bottom(term);
        };
        let origin = current.end().add(term, Boundary::None, 1);
        self.current = self.search(term, origin, Direction::Right);
    }

    fn search<T>(&mut self, term: &Term<T>, origin: Point, direction: Direction) -> Option<Match> {
        let regex = self.compiled.as_mut()?;
        term.search_next(regex, origin, direction, Side::Left, None)
    }

    /// Recomputes the matches in the viewport.
    pub fn update_visible<T>(&mut self, term: &Term<T>) {
        let top = Line(-(term.grid().display_offset() as i32));
        let bottom = top + (term.screen_lines() as i32 - 1);
        self.update_visible_range(term, top, bottom);
    }

    /// Recomputes the matches within `[top..=bottom]` grid lines (used in blocks view).
    pub fn update_visible_range<T>(&mut self, term: &Term<T>, top: Line, bottom: Line) {
        self.visible.clear();
        let Some(regex) = self.compiled.as_mut() else {
            return;
        };
        let min_line = Line(-(term.grid().history_size() as i32));
        let max_line = Line(term.screen_lines() as i32 - 1);
        let clamped_top = top.max(min_line).min(max_line);
        let clamped_bottom = bottom.max(clamped_top).min(max_line);
        let start = Point::new(clamped_top, Column(0));
        let end = Point::new(clamped_bottom, term.last_column());
        self.visible
            .extend(RegexIter::new(start, end, Direction::Right, term, regex));
    }
}

/// Lines to scroll (positive: up, into the history) so that `m` is inside
/// the top `visible_rows` rows of the viewport, moving as little as
/// possible.
pub fn scroll_delta(m: &Match, display_offset: usize, visible_rows: usize) -> i32 {
    let top = -(display_offset as i32);
    let bottom = top + visible_rows.max(1) as i32 - 1;
    if m.start().line.0 < top {
        top - m.start().line.0
    } else if m.end().line.0 > bottom {
        -(m.end().line.0 - bottom).min(display_offset as i32)
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;

    use crate::session::TermSize;

    /// The default `scrollback_lines`.
    const SCROLLBACK_LINES: usize = 10_000;

    fn term(rows: usize, input: &str) -> Term<VoidListener> {
        let config = Config {
            scrolling_history: SCROLLBACK_LINES,
            ..Config::default()
        };
        let mut term = Term::new(config, &TermSize { cols: 20, rows }, VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, input.replace('\n', "\r\n").as_bytes());
        term
    }

    fn search(query: &str, term: &Term<VoidListener>) -> SearchState {
        let mut state = SearchState {
            query: query.into(),
            ..SearchState::default()
        };
        state.update(term);
        state
    }

    fn start_line(state: &SearchState) -> Option<i32> {
        state.current.as_ref().map(|m| m.start().line.0)
    }

    #[test]
    fn literal_patterns_are_escaped_with_explicit_case() {
        assert_eq!(pattern("a.b", false, false), "(?i)a\\.b");
        assert_eq!(pattern("a.b", true, false), "(?-i)a\\.b");
        assert_eq!(pattern("a.b", false, true), "(?i)a.b");
        assert_eq!(pattern("(x)+[y]", false, false), "(?i)\\(x\\)\\+\\[y\\]");
    }

    #[test]
    fn finds_newest_first_and_walks_older_with_wrap() {
        let t = term(6, "foo 1\nbar\nfoo 2\nbaz");
        let mut state = search("foo", &t);
        assert_eq!(start_line(&state), Some(2));
        state.next_older(&t);
        assert_eq!(start_line(&state), Some(0));
        // Wraps from the oldest back to the newest.
        state.next_older(&t);
        assert_eq!(start_line(&state), Some(2));
        state.next_newer(&t);
        // Wraps from the newest to the oldest.
        assert_eq!(start_line(&state), Some(0));
        state.next_newer(&t);
        assert_eq!(start_line(&state), Some(2));
    }

    #[test]
    fn case_insensitive_by_default() {
        let t = term(4, "Hello World");
        assert!(search("hello", &t).current.is_some());
        let mut state = SearchState {
            query: "hello".into(),
            case_sensitive: true,
            ..SearchState::default()
        };
        state.update(&t);
        assert!(state.current.is_none());
        // Upper-case query with case off still matches lower-case text.
        assert!(search("WORLD", &t).current.is_some());
    }

    #[test]
    fn literal_by_default_regex_on_request() {
        let t = term(4, "abc");
        assert!(search("a.c", &t).current.is_none());
        let mut state = SearchState {
            query: "a.c".into(),
            regex: true,
            ..SearchState::default()
        };
        state.update(&t);
        assert!(state.current.is_some());
    }

    #[test]
    fn invalid_regex_is_an_error_without_matches() {
        let t = term(4, "a(b");
        let mut state = SearchState {
            query: "a(".into(),
            regex: true,
            ..SearchState::default()
        };
        state.update(&t);
        assert!(state.error);
        assert!(state.current.is_none());
        // The same text as a literal is fine.
        let literal = search("a(", &t);
        assert!(!literal.error);
        assert!(literal.current.is_some());
    }

    #[test]
    fn empty_query_has_no_match() {
        let t = term(4, "abc");
        let state = search("", &t);
        assert!(state.current.is_none());
        assert!(!state.error);
    }

    #[test]
    fn finds_matches_in_the_scrollback() {
        let mut text = String::from("needle\n");
        for i in 0..50 {
            text.push_str(&format!("line {i}\n"));
        }
        let t = term(5, &text);
        let state = search("needle", &t);
        // 51 lines printed on a 5-row screen: "needle" is in the history.
        assert!(start_line(&state).is_some_and(|line| line < 0));
    }

    #[test]
    fn visible_matches_are_only_in_the_viewport() {
        let mut text = String::new();
        for i in 0..20 {
            text.push_str(&format!("x{i}\n"));
        }
        let t = term(5, &text);
        let mut state = search("x", &t);
        state.update_visible(&t);
        // The viewport shows x16..x19 and an empty last line.
        assert_eq!(state.visible.len(), 4);
        assert!(state.visible.iter().all(|m| m.start().line.0 >= 0));
    }

    /// `cargo test --release -- --ignored search_perf`: the first match at
    /// the top of a full scrollback is found in under 50 ms.
    #[test]
    #[ignore = "performance check; run in release with --ignored"]
    fn search_perf() {
        let mut text = String::from("needle at the top\n");
        // needle + filler + the empty cursor line = history + 24 rows: the
        // history is full and the needle is its oldest line.
        for i in 0..SCROLLBACK_LINES + 22 {
            text.push_str(&format!("{i:05} lorem ipsum dolor sit amet, consectetur\n"));
        }
        let config = Config {
            scrolling_history: SCROLLBACK_LINES,
            ..Config::default()
        };
        let mut t = Term::new(config, &TermSize { cols: 80, rows: 24 }, VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut t, text.replace('\n', "\r\n").as_bytes());
        assert_eq!(t.grid().history_size(), SCROLLBACK_LINES);

        let start = std::time::Instant::now();
        let state = search("needle", &t);
        let elapsed = start.elapsed();
        let found = state.current.as_ref().map(|m| m.start().line.0);
        assert_eq!(found, Some(-(SCROLLBACK_LINES as i32)), "needle at the top");
        println!("search_perf: {:.2} ms", elapsed.as_secs_f64() * 1000.0);
        assert!(
            elapsed < std::time::Duration::from_millis(50),
            "search took {elapsed:?}"
        );
    }

    fn line_match(start: i32, end: i32) -> Match {
        Point::new(Line(start), Column(0))..=Point::new(Line(end), Column(0))
    }

    #[test]
    fn scrolls_as_little_as_needed() {
        // Viewport at the bottom, 10 visible rows: lines 0..=9.
        assert_eq!(scroll_delta(&line_match(3, 3), 0, 10), 0);
        // A match 25 lines up in the history: scroll so it is the top row.
        assert_eq!(scroll_delta(&line_match(-25, -25), 0, 10), 25);
        // Scrolled up 30 (lines -30..=-21); a match below: scroll down until
        // it is the last visible row.
        assert_eq!(scroll_delta(&line_match(-15, -15), 30, 10), -6);
        // Never below the bottom of the output.
        assert_eq!(scroll_delta(&line_match(12, 12), 0, 10), 0);
    }
}
