//! `Ctrl+R` history search of the input editor (SPEC 09): a popup above the
//! editor with a query box and a fuzzy search (the palette's
//! [`fuzzy_score`](super::palette::fuzzy_score), prepared once per query as a
//! [`FuzzyQuery`]) over the whole persistent history.
//!
//! Results are ordered by fuzzy score, then frecency. Refiltering is
//! incremental: when the query extends the previous one, only the previous
//! results are scanned again.

use winit::window::CursorIcon;

use crate::config::theme::Theme;
use crate::event::TabId;
use crate::history::{History, HistoryEntry};
use crate::renderer::Renderer;

use super::layout::{Rect, rgba};
use super::palette::FuzzyQuery;
use super::primitives::{RectInstance, UiDrawList};
use super::state::{HitRegion, UiState, WidgetId};
use super::text::{TextCache, UiFont};

/// Rows shown at once; the list scrolls with the selection.
pub const MAX_VISIBLE_ROWS: usize = 10;
const ROW_HEIGHT_LOGICAL: f32 = 26.0;
const INPUT_HEIGHT_LOGICAL: f32 = 32.0;
const MAX_WIDTH_LOGICAL: f32 = 720.0;

/// Open `Ctrl+R` search.
#[derive(Debug, Clone)]
pub struct HistorySearchState {
    pub tab: TabId,
    pub query: String,
    /// Editor text when the search opened (`Esc` puts it back).
    pub draft: String,
    /// Matching entries (indices into [`History::entries`]), best first.
    results: Vec<u32>,
    /// Query that produced `results`.
    results_query: String,
    pub selected: usize,
    pub scroll: usize,
    /// Last drawn rectangle (clicks outside close it).
    pub rect: Rect,
}

impl HistorySearchState {
    /// Opens with the query prefilled with the editor text.
    pub fn new(tab: TabId, draft: String, history: &History, now: u64) -> Self {
        let mut state = Self {
            tab,
            query: draft.clone(),
            draft,
            results: Vec::new(),
            results_query: String::new(),
            selected: 0,
            scroll: 0,
            rect: Rect::default(),
        };
        state.refilter(history, now, true);
        state
    }

    pub fn results_len(&self) -> usize {
        self.results.len()
    }

    /// Entry of the `i`-th result.
    pub fn result<'h>(&self, history: &'h History, i: usize) -> Option<&'h HistoryEntry> {
        let idx = *self.results.get(i)?;
        history.entries().get(idx as usize)
    }

    pub fn selected_command<'h>(&self, history: &'h History) -> Option<&'h str> {
        self.result(history, self.selected)
            .map(|e| e.command.as_str())
    }

    pub fn push_str(&mut self, text: &str, history: &History, now: u64) {
        self.query.push_str(text);
        self.refilter(history, now, false);
    }

    pub fn backspace(&mut self, history: &History, now: u64) {
        if self.query.pop().is_some() {
            self.refilter(history, now, false);
        }
    }

    /// The history changed while open: search everything again.
    pub fn reset(&mut self, history: &History, now: u64) {
        self.refilter(history, now, true);
    }

    pub fn next(&mut self) {
        if self.selected + 1 < self.results.len() {
            self.selected += 1;
            self.follow_selection();
        }
    }

    pub fn prev(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
            self.follow_selection();
        }
    }

    /// Result index of a visible row.
    pub fn index_of_row(&self, row: usize) -> usize {
        self.scroll + row
    }

    fn follow_selection(&mut self) {
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + MAX_VISIBLE_ROWS {
            self.scroll = self.selected + 1 - MAX_VISIBLE_ROWS;
        }
    }

    /// Recomputes `results` for `query`: only the previous results when the
    /// query extends the one that produced them (incremental), everything
    /// otherwise.
    fn refilter(&mut self, history: &History, now: u64, full: bool) {
        let entries = history.entries();
        let incremental = !full && self.query.starts_with(self.results_query.as_str());
        let candidates: Box<dyn Iterator<Item = u32>> = if incremental {
            Box::new(std::mem::take(&mut self.results).into_iter())
        } else {
            Box::new(0..entries.len() as u32)
        };
        let query = FuzzyQuery::new(&self.query);
        let mut buf = Vec::new();
        let mut scored: Vec<(u32, i32, f64, u64)> = candidates
            .filter_map(|i| {
                let e = entries.get(i as usize)?;
                let score = query.score(&e.command, &mut buf)?;
                Some((i, score, e.score(now, None), e.last_used))
            })
            .collect();
        scored.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| b.2.total_cmp(&a.2))
                .then_with(|| b.3.cmp(&a.3))
        });
        self.results = scored.into_iter().map(|(i, ..)| i).collect();
        self.results_query.clone_from(&self.query);
        self.selected = 0;
        self.scroll = 0;
    }
}

/// `3d`-style age of a use `secs` ago.
pub fn relative_age(secs: u64) -> String {
    const MIN: u64 = 60;
    const HOUR: u64 = 60 * MIN;
    const DAY: u64 = 24 * HOUR;
    match secs {
        s if s < MIN => "now".to_owned(),
        s if s < HOUR => format!("{}m", s / MIN),
        s if s < DAY => format!("{}h", s / HOUR),
        s if s < 30 * DAY => format!("{}d", s / DAY),
        s if s < 365 * DAY => format!("{}mo", s / (30 * DAY)),
        s => format!("{}y", s / (365 * DAY)),
    }
}

/// Text of a row: the first line, with `↵` when there are more.
pub fn row_label(command: &str) -> String {
    match command.split_once('\n') {
        Some((first, _)) => format!("{first} ↵"),
        None => command.to_owned(),
    }
}

/// Draws the search above `anchor` (the editor area), inside `bounds`.
#[allow(clippy::too_many_arguments)]
pub fn render_history_search(
    state: &mut HistorySearchState,
    history: &History,
    now: u64,
    anchor: Rect,
    bounds: Rect,
    ui_state: &UiState,
    theme: &Theme,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    if bounds.w <= 0.0 || bounds.h <= 0.0 {
        state.rect = Rect::default();
        return;
    }
    out.finish_layer();
    let border_w = (1.0 * scale).round().max(1.0);
    let pad = (4.0 * scale).round();
    let text_pad = (10.0 * scale).round();
    let row_h = (ROW_HEIGHT_LOGICAL * scale).round();
    let input_h = (INPUT_HEIGHT_LOGICAL * scale).round();
    let font = (13.0 * scale).round().max(9.0);
    let meta_font = (11.0 * scale).round().max(8.0);

    let visible = state
        .results_len()
        .saturating_sub(state.scroll)
        .min(MAX_VISIBLE_ROWS);
    let list_h = visible.max(1) as f32 * row_h + pad * 2.0;
    let w = (MAX_WIDTH_LOGICAL * scale)
        .round()
        .min((anchor.w - (16.0 * scale).round()).max(200.0))
        .min(bounds.w);
    let h = (input_h + border_w + list_h).min(bounds.h);
    let x = (anchor.x + (8.0 * scale).round())
        .min(bounds.right() - w)
        .max(bounds.x)
        .round();
    let y = (anchor.y - h - pad).max(bounds.y).round();
    let rect = Rect::new(x, y, w, h);
    state.rect = rect;
    let clip = rect.clip_array();

    out.push_rect(RectInstance {
        pos: [rect.x, rect.y],
        size: [rect.w, rect.h],
        color: rgba(theme.ui.surface_elevated, 0.99),
        border_color: rgba(theme.ui.border, 1.0),
        clip: [0.0; 4],
        radius: [(8.0 * scale).round(); 4],
        border_width: border_w,
        shadow_blur: (18.0 * scale).round(),
        shadow_offset: [0.0, (6.0 * scale).round()],
        shadow_color: [0.0, 0.0, 0.0, 0.40],
    });

    // Query box.
    let prompt = text_cache
        .shape(
            renderer.fonts_mut(),
            "history:",
            UiFont::Sans,
            meta_font,
            500,
            None,
        )
        .clone();
    renderer.emit_ui_text(
        &prompt,
        [
            rect.x + text_pad,
            rect.y + ((input_h - prompt.height) * 0.5).floor(),
        ],
        rgba(theme.ui.accent, 1.0),
        clip,
        out,
    );
    let query_x = rect.x + text_pad * 1.5 + prompt.width;
    let query = text_cache
        .shape(
            renderer.fonts_mut(),
            &format!("{}|", state.query),
            UiFont::Mono,
            font,
            400,
            Some((rect.right() - query_x - text_pad).max(8.0)),
        )
        .clone();
    renderer.emit_ui_text(
        &query,
        [query_x, rect.y + ((input_h - query.height) * 0.5).floor()],
        rgba(theme.foreground, 1.0),
        clip,
        out,
    );
    out.push_rect(RectInstance::solid(
        [rect.x + border_w, rect.y + input_h],
        [(rect.w - border_w * 2.0).max(0.0), border_w],
        rgba(theme.ui.border, 1.0),
    ));

    let list_y = rect.y + input_h + border_w + pad;
    if state.results_len() == 0 {
        let empty = text_cache
            .shape(
                renderer.fonts_mut(),
                "No matching commands",
                UiFont::Sans,
                meta_font,
                400,
                None,
            )
            .clone();
        renderer.emit_ui_text(
            &empty,
            [
                rect.x + text_pad,
                list_y + ((row_h - empty.height) * 0.5).floor(),
            ],
            rgba(theme.ui.text_muted, 1.0),
            clip,
            out,
        );
        out.finish_layer();
        return;
    }

    for row in 0..visible {
        let index = state.index_of_row(row);
        let Some(entry) = state.result(history, index) else {
            break;
        };
        let row_rect = Rect::new(
            rect.x + pad,
            list_y + row as f32 * row_h,
            (rect.w - pad * 2.0).max(0.0),
            row_h,
        );
        if row_rect.bottom() > rect.bottom() + 1.0 {
            break;
        }
        let id = WidgetId::HistorySearchItem(row);
        if index == state.selected || ui_state.hovered == Some(id) {
            out.push_rect(RectInstance {
                pos: [row_rect.x, row_rect.y],
                size: [row_rect.w, row_rect.h],
                color: rgba(
                    theme.ui.accent,
                    if index == state.selected { 0.22 } else { 0.12 },
                ),
                border_color: [0.0; 4],
                clip,
                radius: [(4.0 * scale).round(); 4],
                border_width: 0.0,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
        }
        let meta_text = format!(
            "×{}  {}",
            entry.count,
            relative_age(now.saturating_sub(entry.last_used))
        );
        let meta = text_cache
            .shape(
                renderer.fonts_mut(),
                &meta_text,
                UiFont::Sans,
                meta_font,
                400,
                None,
            )
            .clone();
        let meta_x = row_rect.right() - text_pad - meta.width;
        let label_w = (meta_x - row_rect.x - text_pad * 2.0).max(8.0);
        let label = text_cache
            .shape(
                renderer.fonts_mut(),
                &row_label(&entry.command),
                UiFont::Mono,
                font,
                400,
                Some(label_w),
            )
            .clone();
        let label_clip = Rect::new(row_rect.x, row_rect.y, label_w + text_pad, row_rect.h)
            .intersect(rect)
            .clip_array();
        renderer.emit_ui_text(
            &label,
            [
                row_rect.x + text_pad,
                row_rect.y + ((row_h - label.height) * 0.5).floor(),
            ],
            rgba(theme.foreground, 1.0),
            label_clip,
            out,
        );
        renderer.emit_ui_text(
            &meta,
            [meta_x, row_rect.y + ((row_h - meta.height) * 0.5).floor()],
            rgba(theme.ui.text_muted, 1.0),
            clip,
            out,
        );
        hits.push(HitRegion {
            id,
            rect: row_rect,
            cursor: CursorIcon::Pointer,
            tooltip: None,
            enabled: true,
        });
    }
    out.finish_layer();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    const NOW: u64 = 1_764_547_200;

    fn history(entries: &[(&str, u32, u64)]) -> History {
        let mut h = History::new(100_000);
        h.merge(
            entries
                .iter()
                .map(|(c, n, age)| HistoryEntry {
                    command: (*c).to_owned(),
                    count: *n,
                    last_used: NOW - age,
                    projects: Vec::new(),
                })
                .collect(),
            NOW,
        );
        h
    }

    fn commands(s: &HistorySearchState, h: &History) -> Vec<String> {
        (0..s.results_len())
            .filter_map(|i| s.result(h, i).map(|e| e.command.clone()))
            .collect()
    }

    #[test]
    fn fuzzy_then_frecency() {
        let h = history(&[
            ("git status", 1, 0),
            ("git stash", 9, 0),
            ("cargo test", 5, 0),
            ("grep -r status src", 1, 0),
        ]);
        let mut s = HistorySearchState::new(TabId(1), String::new(), &h, NOW);
        // Empty query: everything, by frecency.
        assert_eq!(commands(&s, &h)[0], "git stash");
        assert_eq!(s.results_len(), 4);
        s.push_str("status", &h, NOW);
        let found = commands(&s, &h);
        assert_eq!(found[0], "git status");
        assert!(found.contains(&"grep -r status src".to_owned()));
        assert!(!found.contains(&"cargo test".to_owned()));
        // Equal fuzzy score: frecency decides.
        let h = history(&[("ab one", 1, 0), ("ab two", 7, 0)]);
        let s = HistorySearchState::new(TabId(1), "ab".into(), &h, NOW);
        assert_eq!(commands(&s, &h)[0], "ab two");
    }

    #[test]
    fn opens_with_the_editor_text() {
        let h = history(&[("make all", 1, 0), ("ls", 1, 0)]);
        let s = HistorySearchState::new(TabId(1), "mak".into(), &h, NOW);
        assert_eq!(s.query, "mak");
        assert_eq!(s.draft, "mak");
        assert_eq!(s.selected_command(&h), Some("make all"));
    }

    #[test]
    fn incremental_refilter_narrows_and_backspace_widens() {
        let h = history(&[("cargo build", 1, 0), ("cargo test", 1, 0), ("cat x", 1, 0)]);
        let mut s = HistorySearchState::new(TabId(1), "ca".into(), &h, NOW);
        assert_eq!(s.results_len(), 3);
        s.push_str("r", &h, NOW);
        // Only the previous results were scanned: still correct.
        assert_eq!(s.results_len(), 2);
        assert_eq!(s.results_query, "car");
        s.push_str("go t", &h, NOW);
        assert_eq!(commands(&s, &h), ["cargo test"]);
        // Shorter query: a full search again.
        s.backspace(&h, NOW);
        s.backspace(&h, NOW);
        s.backspace(&h, NOW);
        s.backspace(&h, NOW);
        s.backspace(&h, NOW);
        assert_eq!(s.query, "ca");
        assert_eq!(s.results_len(), 3);
    }

    #[test]
    fn navigation_and_rows() {
        let h = history(
            &(0..15)
                .map(|i| (Box::leak(format!("cmd {i}").into_boxed_str()) as &str, 1, i))
                .collect::<Vec<_>>(),
        );
        let mut s = HistorySearchState::new(TabId(1), String::new(), &h, NOW);
        s.prev();
        assert_eq!(s.selected, 0);
        for _ in 0..12 {
            s.next();
        }
        assert_eq!((s.selected, s.scroll), (12, 3));
        assert_eq!(s.index_of_row(0), 3);
        for _ in 0..20 {
            s.next();
        }
        assert_eq!(s.selected, 14);
        assert_eq!(row_label("a\nb"), "a ↵");
        assert_eq!(relative_age(10), "now");
        assert_eq!(relative_age(3 * 86_400 + 5), "3d");
        assert_eq!(relative_age(7200), "2h");
        assert_eq!(relative_age(400 * 86_400), "1y");
    }

    /// Opening over 50 000 entries and typing stays interactive.
    #[test]
    fn search_perf_50k() {
        let h = history(
            &(0..50_000u64)
                .map(|i| {
                    (
                        Box::leak(format!("git commit -m \"change number {i}\"").into_boxed_str())
                            as &str,
                        (i % 37 + 1) as u32,
                        i,
                    )
                })
                .collect::<Vec<_>>(),
        );
        let t = Instant::now();
        let mut s = HistorySearchState::new(TabId(1), "g".into(), &h, NOW);
        let open = t.elapsed();
        let t = Instant::now();
        s.push_str("c", &h, NOW);
        let typed = t.elapsed();
        eprintln!("ctrl+r over 50 000 entries: open {open:?}, next key {typed:?}");
        let budget = if cfg!(debug_assertions) {
            Duration::from_secs(2)
        } else {
            // Guard against regressions (~18 ms measured alone); headroom for
            // other tests running in parallel.
            Duration::from_millis(50)
        };
        assert!(
            open < budget && typed < budget,
            "open {open:?}, typed {typed:?}"
        );
    }
}
