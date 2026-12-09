//! The per-tab view that replaces the terminal grid (SPEC 13): the read-only
//! code viewer and the diff view, with their shared header.
//!
//! A [`Tab`](crate::tabs::Tab) keeps its own [`TabView`]. While it is not
//! [`TabView::Terminal`] the view covers the terminal area (the input
//! editor hides), the session keeps running behind it and the PTY keeps its
//! size: closing the view shows the grid with whatever arrived meanwhile.

pub mod code;
pub mod diff;

use std::collections::HashMap;
use std::path::PathBuf;

use winit::window::CursorIcon;

use crate::config::theme::Theme;
use crate::files::document::{self, DocId, Document, OpenError};
use crate::files::highlight::{LINE_CACHE, StyledSpan};
use crate::files::tree::GitBadge;
use crate::renderer::Renderer;

use super::design::{
    self, CAPTION, CONTROL_H, ICON_MD, ICON_SM, LABEL, LABEL_STRONG, MONO, SPACE, TITLEBAR_H,
    TypeStyle,
};
use super::files::file_icons::file_icon;
use super::files::panel::badge_color;
use super::icons::Icon;
use super::layout::{Rect, rgba};
use super::primitives::UiDrawList;
use super::state::{HitRegion, UiState, WidgetId};
use super::text::{ShapedText, TextCache};
use super::widgets::{self, ButtonKind, EditView, Painter};
use crate::files::diff::DiffMode;
pub use diff::{DiffLayout, DiffView};

/// What a tab shows in its terminal area.
#[derive(Debug, Default)]
pub enum TabView {
    #[default]
    Terminal,
    File(Box<FileView>),
    Diff(Box<DiffView>),
}

impl TabView {
    pub fn is_terminal(&self) -> bool {
        matches!(self, TabView::Terminal)
    }

    pub fn file(&self) -> Option<&FileView> {
        match self {
            TabView::File(view) => Some(view),
            _ => None,
        }
    }

    pub fn file_mut(&mut self) -> Option<&mut FileView> {
        match self {
            TabView::File(view) => Some(view),
            _ => None,
        }
    }

    pub fn diff(&self) -> Option<&DiffView> {
        match self {
            TabView::Diff(view) => Some(view),
            _ => None,
        }
    }

    pub fn diff_mut(&mut self) -> Option<&mut DiffView> {
        match self {
            TabView::Diff(view) => Some(view),
            _ => None,
        }
    }

    /// The file shown (by either view).
    pub fn path(&self) -> Option<&std::path::Path> {
        match self {
            TabView::File(v) => Some(&v.path),
            TabView::Diff(v) => Some(&v.path),
            TabView::Terminal => None,
        }
    }

    /// First visible line or row (the scroll's target).
    pub fn scroll(&self) -> f32 {
        match self {
            TabView::File(v) => v.scroll_line,
            TabView::Diff(v) => v.scroll_row,
            TabView::Terminal => 0.0,
        }
    }

    pub fn max_scroll(&self) -> f32 {
        match self {
            TabView::File(v) => v.max_scroll_line(),
            TabView::Diff(v) => v.max_scroll(),
            TabView::Terminal => 0.0,
        }
    }

    /// Sets the first visible line or row (clamped); returns it.
    pub fn set_scroll(&mut self, target: f32) -> f32 {
        let target = target.clamp(0.0, self.max_scroll());
        match self {
            TabView::File(v) => v.scroll_line = target,
            TabView::Diff(v) => v.scroll_row = target,
            TabView::Terminal => {}
        }
        target
    }

    pub fn layout(&self) -> ViewerLayout {
        match self {
            TabView::File(v) => v.layout,
            TabView::Diff(v) => v.layout,
            TabView::Terminal => ViewerLayout::default(),
        }
    }

    /// Moves the horizontal scroll by `dx` pixels (clamped).
    pub fn scroll_x_by(&mut self, dx: f32) {
        match self {
            TabView::File(v) => v.scroll_x = (v.scroll_x + dx).clamp(0.0, v.max_scroll_x()),
            TabView::Diff(v) => v.scroll_x = (v.scroll_x + dx).clamp(0.0, v.max_scroll_x()),
            TabView::Terminal => {}
        }
    }

    /// The search slot of the view (`None` for the terminal).
    pub fn search_slot(&mut self) -> Option<&mut Option<ViewerSearch>> {
        match self {
            TabView::File(v) => Some(&mut v.search),
            TabView::Diff(v) => Some(&mut v.search),
            TabView::Terminal => None,
        }
    }

    /// What the search runs on: the document, or the diff's rows.
    pub fn search_source(&self) -> Option<(std::sync::Arc<str>, std::sync::Arc<[u32]>)> {
        match self {
            TabView::File(v) => v
                .doc
                .as_ref()
                .map(|d| (d.text.clone(), d.line_starts.clone())),
            TabView::Diff(v) => v.search_text.clone(),
            TabView::Terminal => None,
        }
    }
}

/// The buttons of the viewer header and empty states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewerAction {
    OpenInEditor,
    CopyPath,
    Close,
    Reveal,
    /// «Open without highlighting» of a large file.
    OpenPlain,
    /// The go-to-line field.
    GoToLine,
    /// Opens the search field (or gives it the keyboard back).
    Search,
    /// The `Aa` toggle of the search field.
    SearchCase,
    /// Switches between the file and its diff.
    ToggleDiff,
    /// Switches the diff between inline and side by side.
    ToggleLayout,
    /// Shows the window alone in the mosaic (or all of them again).
    Maximize,
    /// Into a window of its own, or back into the main one (v0.19.0).
    Detach,
}

/// The viewer's search: a literal query over the whole document, run in
/// `fs-worker` (at most [`document::MAX_MATCHES`] matches).
#[derive(Debug, Default)]
pub struct ViewerSearch {
    pub query: String,
    pub case_sensitive: bool,
    /// `(line, start byte, end byte)`, in document order.
    pub matches: Vec<(u32, u32, u32)>,
    pub current: Option<usize>,
    /// The search in flight (its answer is the one kept).
    pub request: u64,
    /// The matches belong to the current query.
    pub done: bool,
    /// The field has the keyboard (typing edits the query).
    pub focused: bool,
}

impl ViewerSearch {
    /// «i / N», «No results», or nothing while there is no query.
    pub fn counter(&self) -> String {
        if self.query.is_empty() {
            return String::new();
        }
        if !self.done {
            return "…".to_owned();
        }
        if self.matches.is_empty() {
            return "No results".to_owned();
        }
        let more = if self.matches.len() >= document::MAX_MATCHES {
            "+"
        } else {
            ""
        };
        let i = self.current.map_or(0, |c| c + 1);
        format!("{i} / {}{more}", self.matches.len())
    }

    /// New results: the current match is the first at or below `line`.
    pub fn set_matches(&mut self, matches: Vec<(u32, u32, u32)>, line: u32) {
        let first = matches.partition_point(|m| m.0 < line);
        self.current = (!matches.is_empty()).then(|| first % matches.len());
        self.matches = matches;
        self.done = true;
    }

    /// The next (or previous) match, wrapping around.
    pub fn step(&mut self, forward: bool) -> Option<(u32, u32, u32)> {
        let n = self.matches.len();
        if n == 0 {
            return None;
        }
        let next = match self.current {
            None => 0,
            Some(c) if forward => (c + 1) % n,
            Some(c) => (c + n - 1) % n,
        };
        self.current = Some(next);
        self.matches.get(next).copied()
    }

    /// The matches on `line`, with their index in `matches`.
    pub fn on_line(&self, line: u32) -> (usize, &[(u32, u32, u32)]) {
        let a = self.matches.partition_point(|m| m.0 < line);
        let b = self.matches.partition_point(|m| m.0 <= line);
        (a, &self.matches[a..b])
    }
}

/// A place in a document: line and byte offset in that line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct TextPos {
    pub line: u32,
    pub byte: u32,
}

/// A selection: from where it started to where it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextRange {
    pub anchor: TextPos,
    pub head: TextPos,
}

impl TextRange {
    pub fn caret(at: TextPos) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }

    /// `(start, end)` in document order.
    pub fn ordered(self) -> (TextPos, TextPos) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    pub fn is_empty(self) -> bool {
        self.anchor == self.head
    }
}

/// Where the last frame drew the view (for the pointer and the scroll).
#[derive(Debug, Clone, Copy, Default)]
pub struct ViewerLayout {
    pub area: Rect,
    /// Below the header: lines and gutter.
    pub body: Rect,
    /// The text column (right of the gutter).
    pub text: Rect,
    pub line_h: f32,
    pub char_w: f32,
}

impl ViewerLayout {
    /// Whole lines that fit in the body.
    pub fn visible_lines(&self) -> f32 {
        if self.line_h <= 0.0 {
            0.0
        } else {
            (self.body.h / self.line_h).floor()
        }
    }
}

/// Highlighted lines of the open document, least recently painted out
/// first past [`LINE_CACHE`] lines.
#[derive(Debug, Default)]
pub struct HighlightCache {
    lines: HashMap<u32, (Vec<StyledSpan>, u64)>,
    clock: u64,
    /// The document `highlight-worker` holds for this view.
    pub doc: Option<DocId>,
    /// Buffer version currently tracked by this cache (SPEC 18).
    pub version: u64,
    /// A range is in flight (one at a time).
    pub pending: bool,
    /// No highlighting for this document (no syntax, too slow, or plain).
    pub plain: bool,
}

impl HighlightCache {
    /// Forgets everything; returns the document to close in the worker.
    pub fn reset(&mut self) -> Option<DocId> {
        let doc = self.doc.take();
        *self = Self::default();
        doc
    }

    /// Drops cached lines at or after `from_line` and advances `version` so
    /// older worker replies are discarded (SPEC 18).
    #[allow(dead_code)]
    pub fn invalidate_from(&mut self, from_line: u32, version: u64) {
        self.version = version;
        self.pending = false;
        self.lines.retain(|&line, _| line < from_line);
    }

    pub fn insert(&mut self, lines: Vec<(u32, Vec<StyledSpan>)>) {
        for (line, spans) in lines {
            self.clock += 1;
            self.lines.insert(line, (spans, self.clock));
        }
        if self.lines.len() > LINE_CACHE {
            // Down to 7/8 of the cap, oldest first.
            let keep = LINE_CACHE * 7 / 8;
            let mut stamps: Vec<u64> = self.lines.values().map(|(_, t)| *t).collect();
            let cut = stamps.len() - keep;
            let (_, &mut threshold, _) = stamps.select_nth_unstable(cut);
            self.lines.retain(|_, (_, t)| *t >= threshold);
        }
    }

    /// The spans of `line` (marked as just used).
    pub fn get(&mut self, line: u32) -> Option<&[StyledSpan]> {
        self.clock += 1;
        let clock = self.clock;
        self.lines.get_mut(&line).map(|(spans, t)| {
            *t = clock;
            spans.as_slice()
        })
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// First and last line of `range` not highlighted yet.
    pub fn missing(&self, range: std::ops::Range<usize>) -> Option<(u32, u32)> {
        let absent = |i: &usize| !self.lines.contains_key(&(*i as u32));
        let first = range.clone().find(absent)?;
        let last = range.rev().find(absent).unwrap_or(first);
        Some((first as u32, last as u32))
    }
}

/// A file open in the viewer.
#[derive(Debug)]
pub struct FileView {
    pub path: PathBuf,
    /// Shown in the header: relative to the tree's root, else absolute.
    pub relative: String,
    /// `None` while it loads (or when it failed: see `error`).
    pub doc: Option<Document>,
    pub error: Option<OpenError>,
    /// The read in flight (its answer is the one kept).
    pub request: u64,
    /// First visible line (fractional with smooth scrolling: the target).
    pub scroll_line: f32,
    /// Horizontal scroll in physical pixels.
    pub scroll_x: f32,
    pub selection: Option<TextRange>,
    /// The go-to-line field while open.
    pub goto: Option<String>,
    /// The search field while open.
    pub search: Option<ViewerSearch>,
    /// Opened with «Open without highlighting».
    pub force_plain: bool,
    pub layout: ViewerLayout,
    pub highlight: HighlightCache,
    /// The Git Output window (SPEC 17): an in-memory text, no file behind
    /// it. Holds the newest log entry shown.
    pub git_output: Option<u64>,
}

impl FileView {
    pub fn new(path: PathBuf, relative: String, request: u64) -> Self {
        Self {
            path,
            relative,
            doc: None,
            error: None,
            request,
            scroll_line: 0.0,
            scroll_x: 0.0,
            selection: None,
            goto: None,
            search: None,
            force_plain: false,
            layout: ViewerLayout::default(),
            highlight: HighlightCache::default(),
            git_output: None,
        }
    }

    pub fn line_count(&self) -> usize {
        self.doc.as_ref().map_or(0, Document::line_count)
    }

    /// Highest first line: the last line at the bottom of the body.
    pub fn max_scroll_line(&self) -> f32 {
        (self.line_count() as f32 - self.layout.visible_lines()).max(0.0)
    }

    pub fn max_scroll_x(&self) -> f32 {
        let Some(doc) = &self.doc else {
            return 0.0;
        };
        let w = (doc.max_columns as f32 + 2.0) * self.layout.char_w;
        (w - self.layout.text.w).max(0.0)
    }

    /// The answer of a read: a reload (same path) keeps the scroll and,
    /// when the text did not change, the document.
    pub fn apply_loaded(&mut self, result: Result<Document, OpenError>) {
        match result {
            Ok(doc) => {
                let same = self.doc.as_ref().is_some_and(|old| old.text == doc.text);
                if !same {
                    self.doc = Some(doc);
                    let last =
                        u32::try_from(self.line_count().saturating_sub(1)).unwrap_or(u32::MAX);
                    if let Some(sel) = &mut self.selection {
                        sel.anchor.line = sel.anchor.line.min(last);
                        sel.head.line = sel.head.line.min(last);
                        sel.anchor.byte = 0;
                        sel.head.byte = 0;
                    }
                }
                self.error = None;
                self.scroll_line = self.scroll_line.clamp(0.0, self.max_scroll_line());
            }
            Err(err) => {
                self.doc = None;
                self.selection = None;
                self.error = Some(err);
            }
        }
    }

    /// The document position under `(x, y)` (clamped to the text).
    pub fn pos_at(&self, x: f32, y: f32, top: f32) -> Option<TextPos> {
        let doc = self.doc.as_ref()?;
        let l = self.layout;
        if l.line_h <= 0.0 || l.char_w <= 0.0 {
            return None;
        }
        let row = ((y - l.body.y) / l.line_h + top).floor().max(0.0) as usize;
        let line = row.min(doc.line_count().saturating_sub(1));
        let col = ((x - l.text.x + self.scroll_x) / l.char_w).round().max(0.0) as usize;
        let byte = document::byte_of_column(doc.line(line), col);
        Some(TextPos {
            line: u32::try_from(line).unwrap_or(u32::MAX),
            byte: u32::try_from(byte).unwrap_or(u32::MAX),
        })
    }

    fn offset_of(doc: &Document, pos: TextPos) -> usize {
        let range = doc.line_range(pos.line as usize);
        (range.start + pos.byte as usize).min(range.end)
    }

    /// The selected text (the full lines, even past what is painted).
    pub fn selected_text(&self) -> Option<String> {
        let doc = self.doc.as_ref()?;
        let sel = self.selection.filter(|s| !s.is_empty())?;
        let (start, end) = sel.ordered();
        let (a, b) = (Self::offset_of(doc, start), Self::offset_of(doc, end));
        doc.text.get(a..b).map(str::to_owned)
    }

    pub fn select_all(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let last = doc.line_count().saturating_sub(1);
        self.selection = Some(TextRange {
            anchor: TextPos::default(),
            head: TextPos {
                line: u32::try_from(last).unwrap_or(u32::MAX),
                byte: u32::try_from(doc.line(last).len()).unwrap_or(u32::MAX),
            },
        });
    }

    /// Jumps to 1-based `line`: it becomes the current line, a third of
    /// the way down.
    pub fn go_to_line(&mut self, line: usize) {
        let count = self.line_count();
        if count == 0 {
            return;
        }
        let index = line.clamp(1, count) - 1;
        let at = TextPos {
            line: u32::try_from(index).unwrap_or(u32::MAX),
            byte: 0,
        };
        self.selection = Some(TextRange::caret(at));
        let third = (self.layout.visible_lines() / 3.0).floor();
        self.scroll_line = (index as f32 - third).clamp(0.0, self.max_scroll_line());
    }

    /// 1-based line «Open in editor» uses: the selection's, else the top
    /// visible one.
    pub fn editor_line(&self) -> u32 {
        match self.selection {
            Some(sel) => sel.head.line + 1,
            None => self.scroll_line.floor().max(0.0) as u32 + 1,
        }
    }
}

/// What [`render_viewer`] needs besides the view.
pub struct ViewerParams<'a> {
    pub area: Rect,
    /// Terminal font size in physical pixels, and its line height.
    pub font_px: f32,
    pub line_h: f32,
    /// First visible line drawn this frame (animated with smooth scroll).
    pub top: f32,
    pub badge: Option<GitBadge>,
    /// Name of the external editor for the buttons' tooltips.
    pub editor_name: &'a str,
    /// The diff layout chosen (setting or `Alt+V`); `None`: by width.
    pub diff_layout: Option<DiffLayout>,
    /// «Hunk i / N» of the diff header (SPEC 13 step 17).
    pub hunk_label: Option<String>,
    /// In a window of the mosaic (v0.17.0): the header is the window's
    /// (drag to move it) and offers maximize.
    pub window: Option<ViewerWindow>,
}

/// The mosaic window a viewer fills.
#[derive(Debug, Clone, Copy)]
pub struct ViewerWindow {
    pub id: crate::event::TabId,
    pub maximized: bool,
    pub can_maximize: bool,
    /// See [`super::mosaic::PaneItem::detach`].
    pub detach: Option<bool>,
}

/// What the shared header shows.
struct HeaderInfo<'a> {
    path: &'a std::path::Path,
    title: String,
    search: Option<&'a ViewerSearch>,
    goto: Option<&'a str>,
    /// The file/diff switch: `Some(true)` in the diff («Show file»),
    /// `Some(false)` in the viewer of a changed file («Show diff»).
    toggle: Option<bool>,
    /// The diff's mode and layout.
    diff: Option<(DiffMode, DiffLayout)>,
    /// No file behind the text (Git Output): no path buttons.
    in_memory: bool,
}

/// Draws `view` in `params.area`: header, then the code, the diff or an
/// empty state.
#[allow(clippy::too_many_arguments)]
pub fn render_viewer(
    view: &mut TabView,
    params: &ViewerParams,
    ui: &UiState,
    theme: &Theme,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    let area = params.area;
    let mut p = Painter::new(renderer, text_cache, out, theme, scale);
    p.rect(area, rgba(theme.background, 1.0), None, 0.0, area);
    // In a mosaic window the bar is as compact as a terminal window's header.
    let header_h = if params.window.is_some() {
        p.s(crate::ui::mosaic::HEADER_H)
    } else {
        p.s(TITLEBAR_H)
    };
    let header = Rect::new(area.x, area.y, area.w, header_h.min(area.h));
    let body = Rect::new(
        area.x,
        header.bottom(),
        area.w,
        (area.bottom() - header.bottom()).max(0.0),
    );
    let char_w = {
        let probe = p.text(
            &"0".repeat(64),
            super::text::UiFont::Mono,
            params.font_px / scale,
            design::WEIGHT_REGULAR,
            None,
        );
        (probe.width / 64.0).max(1.0)
    };
    let layout = ViewerLayout {
        area,
        body,
        text: body,
        line_h: params.line_h.max(1.0),
        char_w,
    };
    match view {
        TabView::Terminal => {}
        TabView::File(view) => {
            let info = HeaderInfo {
                path: &view.path,
                title: view.relative.clone(),
                search: view.search.as_ref(),
                goto: view.goto.as_deref(),
                toggle: params.badge.map(|_| false),
                diff: None,
                in_memory: view.git_output.is_some(),
            };
            render_header(&mut p, &info, params, ui, hits, header);
            view.layout = layout;
            if let Some(err) = view.error.clone() {
                render_error(&mut p, ui, hits, body, &err, false);
                return;
            }
            if view.doc.is_some() {
                code::render_code(&mut p, view, params, hits, body);
            }
        }
        TabView::Diff(view) => {
            let shown =
                params
                    .diff_layout
                    .unwrap_or(if body.w / char_w >= diff::SIDE_BY_SIDE_COLUMNS {
                        DiffLayout::SideBySide
                    } else {
                        DiffLayout::Inline
                    });
            if shown != view.shown {
                // Keep the same rows in view across layouts.
                let i = view.scroll_row.floor().max(0.0) as usize;
                let inline = match view.shown {
                    DiffLayout::Inline => i,
                    DiffLayout::SideBySide => view.inline_of_display(i),
                };
                view.shown = shown;
                view.scroll_row = view.display_row(inline, shown) as f32;
            }
            let info = HeaderInfo {
                path: &view.path,
                title: view.title(),
                search: view.search.as_ref(),
                goto: None,
                toggle: Some(true),
                diff: Some((view.mode, shown)),
                in_memory: false,
            };
            render_header(&mut p, &info, params, ui, hits, header);
            view.layout = layout;
            if let Some(err) = view.error.clone() {
                render_error(&mut p, ui, hits, body, &err, true);
                return;
            }
            if view.model.as_ref().is_some_and(|m| m.unchanged()) && view.rows.len() <= 1 {
                widgets::empty_state(
                    &mut p,
                    body,
                    Icon::Check,
                    "No changes",
                    &format!("Nothing changed in {} mode", view.mode.label()),
                );
                return;
            }
            diff::render_diff_body(&mut p, view, params, ui, hits, body);
        }
    }
}

fn render_header(
    p: &mut Painter,
    info: &HeaderInfo,
    params: &ViewerParams,
    ui: &UiState,
    hits: &mut Vec<HitRegion>,
    header: Rect,
) {
    let t = *p.tokens();
    if let Some(window) = params.window {
        // The window's header: a press on its free space drags it.
        hits.push(HitRegion {
            id: WidgetId::Pane(window.id, crate::ui::mosaic::PanePart::Header),
            rect: header,
            cursor: winit::window::CursorIcon::Grab,
            tooltip: None,
            enabled: true,
        });
    } else {
        p.rect(header, rgba(t.surface, 1.0), None, 0.0, header);
    }
    let line = p.hairline();
    p.rect(
        Rect::new(header.x, header.bottom() - line, header.w, line),
        rgba(t.border, 1.0),
        None,
        0.0,
        header,
    );
    // Compact (a mosaic window): small icons and plain text, like the
    // terminal windows' headers.
    let compact = params.window.is_some();
    let pad = if compact {
        p.s(SPACE[3])
    } else {
        p.s(SPACE[4])
    };
    let gap = if compact {
        p.s(SPACE[1])
    } else {
        p.s(SPACE[2])
    };
    let button = if compact {
        (header.h - p.s(SPACE[3])).max(1.0)
    } else {
        p.s(CONTROL_H)
    };
    let by = header.y + ((header.h - button) * 0.5).floor();

    // Right to left: close, copy path, open in editor, search, file/diff.
    let mut right = header.right() - pad;
    let find = if cfg!(target_os = "macos") {
        "Find (Cmd+F)"
    } else {
        "Find (Ctrl+F)"
    };
    let mut buttons = vec![(ViewerAction::Close, Icon::Close, "Close (Esc)".to_owned())];
    match params.window.and_then(|w| w.detach) {
        Some(true) => buttons.push((
            ViewerAction::Detach,
            Icon::PictureInPicture,
            "Return to the main window".to_owned(),
        )),
        Some(false) => buttons.push((
            ViewerAction::Detach,
            Icon::PictureInPicture,
            "Open in a new window".to_owned(),
        )),
        None => {}
    }
    if let Some(window) = params.window.filter(|w| w.can_maximize || w.maximized) {
        let tip = if window.maximized {
            "Restore"
        } else {
            "Maximize"
        };
        buttons.push((ViewerAction::Maximize, Icon::Monitor, tip.to_owned()));
    }
    if !info.in_memory {
        buttons.extend([
            (ViewerAction::CopyPath, Icon::Copy, "Copy path".to_owned()),
            (
                ViewerAction::OpenInEditor,
                // Not the pop-out arrow: that read as «new window».
                Icon::Pencil,
                format!("Open in {}", params.editor_name),
            ),
        ]);
    }
    buttons.push((ViewerAction::Search, Icon::Search, find.to_owned()));
    match info.toggle {
        Some(true) => buttons.push((
            ViewerAction::ToggleDiff,
            Icon::FileCode,
            "Show file".to_owned(),
        )),
        Some(false) => buttons.push((
            ViewerAction::ToggleDiff,
            Icon::GitCompare,
            "Show diff".to_owned(),
        )),
        None => {}
    }
    for (action, icon, tip) in buttons {
        right -= button;
        let rect = Rect::new(right, by, button, button);
        if compact {
            let icon_px = p.s(ICON_SM);
            widgets::bar_button(
                p,
                ui,
                hits,
                rect,
                icon,
                icon_px,
                WidgetId::ViewerAction(action),
                false,
                Some(tip),
                header,
            );
            right -= gap;
            continue;
        }
        widgets::icon_button(
            p,
            ui,
            hits,
            rect,
            icon,
            WidgetId::ViewerAction(action),
            header,
        );
        if let Some(hit) = hits.last_mut() {
            hit.tooltip = Some(tip);
        }
        right -= gap;
    }
    if let Some((mode, layout)) = info.diff
        && compact
    {
        // Plain text: the layout switch, the modes (the current one in the
        // foreground), the hunk. A narrow window keeps room for the title:
        // first the hunk and the switch go, then the modes.
        let narrow = header.w < p.s(560.0);
        let tiny = header.w < p.s(400.0);
        right -= gap * 2.0;
        let label = layout.other().label();
        if !narrow {
            right = compact_text(
                p,
                ui,
                hits,
                right,
                header,
                label,
                false,
                WidgetId::ViewerAction(ViewerAction::ToggleLayout),
            );
            if let Some(hit) = hits.last_mut() {
                hit.tooltip = Some(format!("Show {}", label.to_lowercase()));
            }
            right -= gap * 3.0;
        }
        for m in DiffMode::ALL
            .iter()
            .rev()
            .filter(|_| !tiny && mode.selectable())
        {
            right = compact_text(
                p,
                ui,
                hits,
                right,
                header,
                m.label(),
                *m == mode,
                WidgetId::DiffModeSelect(*m),
            );
            right -= gap;
        }
        right -= gap * 2.0;
        if let Some(hunk) = params.hunk_label.as_ref().filter(|_| !narrow) {
            let shaped = p.styled(hunk, CAPTION, None);
            right -= shaped.width;
            let muted = rgba(t.text_muted, 1.0);
            p.emit_centered_y(&shaped, right, header.y, header.h, muted, header);
            right -= gap * 3.0;
        }
    } else if let Some((mode, layout)) = info.diff {
        // The layout switch, then the mode selector.
        let label = layout.other().label();
        let w = button_width(p, label, false);
        right -= w;
        let alt = if cfg!(target_os = "macos") {
            "Option+V"
        } else {
            "Alt+V"
        };
        widgets::button(
            p,
            ui,
            hits,
            right,
            by,
            label,
            None,
            ButtonKind::Ghost,
            WidgetId::ViewerAction(ViewerAction::ToggleLayout),
            header,
        );
        if let Some(hit) = hits.last_mut() {
            hit.tooltip = Some(format!("Show {} ({alt})", label.to_lowercase()));
        }
        right -= gap;
        for m in DiffMode::ALL.iter().rev().filter(|_| mode.selectable()) {
            let w = button_width(p, m.label(), false);
            right -= w;
            let kind = if *m == mode {
                ButtonKind::Secondary
            } else {
                ButtonKind::Ghost
            };
            widgets::button(
                p,
                ui,
                hits,
                right,
                by,
                m.label(),
                None,
                kind,
                WidgetId::DiffModeSelect(*m),
                header,
            );
        }
        right -= gap;
        if let Some(hunk) = &params.hunk_label {
            let shaped = p.styled(hunk, LABEL, None);
            right -= shaped.width;
            let muted = rgba(t.text_muted, 1.0);
            p.emit_centered_y(&shaped, right, header.y, header.h, muted, header);
            right -= gap * 2.0;
        }
    }
    if let Some(search) = info.search {
        // `Aa`, the counter, then the field.
        let aa = p.styled("Aa", LABEL_STRONG, None);
        right -= button;
        let rect = Rect::new(right, by, button, button);
        let id = WidgetId::ViewerAction(ViewerAction::SearchCase);
        let overlay = widgets::Interaction::of(ui, id).overlay();
        let radius = p.s(design::RADIUS_MD);
        if search.case_sensitive {
            p.rect(rect, rgba(t.accent_soft, 1.0), None, radius, header);
        } else if overlay > 0.0 {
            let tint = p.fg(overlay);
            p.rect(rect, tint, None, radius, header);
        }
        let color = if search.case_sensitive {
            rgba(t.accent, 1.0)
        } else {
            rgba(t.text_muted, 1.0)
        };
        p.emit_centered_y(
            &aa,
            rect.x + ((rect.w - aa.width) * 0.5).floor(),
            rect.y,
            rect.h,
            color,
            header,
        );
        hits.push(HitRegion {
            id,
            rect,
            cursor: CursorIcon::Pointer,
            tooltip: Some("Match case".to_owned()),
            enabled: true,
        });
        right -= gap;
        let counter = search.counter();
        if !counter.is_empty() {
            let shaped = p.styled(&counter, LABEL, None);
            right -= shaped.width;
            let muted = rgba(t.text_muted, 1.0);
            p.emit_centered_y(&shaped, right, header.y, header.h, muted, header);
            right -= gap;
        }
        let w = p.s(220.0);
        right -= w;
        let rect = Rect::new(right, by, w, button);
        let edit = search.focused.then_some(EditView {
            text: &search.query,
            cursor: search.query.len(),
            all_selected: false,
        });
        widgets::text_field(
            p,
            hits,
            rect,
            &search.query,
            edit,
            "Find",
            search.done && !search.query.is_empty() && search.matches.is_empty(),
            WidgetId::ViewerAction(ViewerAction::Search),
            header,
        );
        right -= gap;
    }
    if let Some(text) = info.goto {
        let w = p.s(140.0);
        right -= w;
        let rect = Rect::new(right, by, w, button);
        let edit = EditView {
            text,
            cursor: text.len(),
            all_selected: false,
        };
        widgets::text_field(
            p,
            hits,
            rect,
            text,
            Some(edit),
            "Go to line",
            false,
            WidgetId::ViewerAction(ViewerAction::GoToLine),
            header,
        );
        right -= gap;
    }

    let mut x = header.x + pad;
    let icon = file_icon(
        info.path
            .file_name()
            .map(|n| n.to_string_lossy())
            .as_deref()
            .unwrap_or(""),
    );
    let icon_px = if compact { p.s(ICON_SM) } else { p.s(ICON_MD) };
    p.file_icon(
        icon,
        Rect::new(x, header.y, icon_px, header.h),
        icon_px,
        1.0,
        header,
    );
    x += icon_px + p.s(SPACE[2]);
    let badge_w = params.badge.map_or(0.0, |_| p.s(SPACE[5]));
    let max_w = (right - gap - badge_w - x).max(0.0);
    let style = if compact { LABEL_STRONG } else { MONO };
    let path = truncate_middle(p, &info.title, max_w, style);
    let fg = p.fg(1.0);
    p.emit_centered_y(&path, x, header.y, header.h, fg, header);
    x += path.width + gap;
    if let Some(badge) = params.badge {
        let letter = p.styled(badge.letter(), LABEL_STRONG, None);
        let color = rgba(badge_color(&t, badge), 1.0);
        p.emit_centered_y(&letter, x, header.y, header.h, color, header);
    }
}

/// `text` in [`MONO`], cut in the middle with `…` to fit `max_w`.
fn truncate_middle(p: &mut Painter, text: &str, max_w: f32, style: TypeStyle) -> ShapedText {
    let full = p.styled(text, style, None);
    if full.width <= max_w {
        return full;
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    let cut = |keep: usize| -> String {
        let head = keep / 2;
        let tail = keep - head;
        let mut s: String = chars[..head].iter().collect();
        s.push('…');
        s.extend(&chars[chars.len() - tail..]);
        s
    };
    // The most characters that still fit.
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if p.styled(&cut(mid), style, None).width <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    p.styled(&cut(lo), style, None)
}

/// A plain-text toggle of a compact header, its right edge at `right`:
/// the foreground when `active`, `accent` on hover, else muted. Returns
/// its left edge.
#[allow(clippy::too_many_arguments)]
fn compact_text(
    p: &mut Painter,
    ui: &UiState,
    hits: &mut Vec<HitRegion>,
    right: f32,
    header: Rect,
    label: &str,
    active: bool,
    id: WidgetId,
) -> f32 {
    let t = *p.tokens();
    let style = if active { LABEL_STRONG } else { LABEL };
    let shaped = p.styled(label, style, None);
    let pad = p.s(SPACE[1]);
    let w = shaped.width + pad * 2.0;
    let x = right - w;
    let color = if ui.hovered == Some(id) {
        rgba(t.accent, 1.0)
    } else if active {
        p.fg(1.0)
    } else {
        rgba(t.text_muted, 1.0)
    };
    p.emit_centered_y(&shaped, x + pad, header.y, header.h, color, header);
    hits.push(HitRegion {
        id,
        rect: Rect::new(x, header.y, w, header.h),
        cursor: CursorIcon::Pointer,
        tooltip: None,
        enabled: true,
    });
    x
}

/// Width of a [`widgets::button`] with `label` and `icon`.
fn button_width(p: &mut Painter, label: &str, icon: bool) -> f32 {
    let w = p.styled(label, LABEL, None).width;
    let icon_w = if icon {
        p.s(ICON_MD) + p.s(SPACE[2])
    } else {
        0.0
    };
    (w + p.s(SPACE[4]) * 2.0 + icon_w).ceil()
}

/// Human size: `N KB` under a megabyte, else `N.N MB`.
pub fn size_label(size: u64) -> String {
    const MB: u64 = 1024 * 1024;
    if size < MB {
        format!("{} KB", size.div_ceil(1024))
    } else {
        format!("{:.1} MB", size as f64 / MB as f64)
    }
}

fn render_error(
    p: &mut Painter,
    ui: &UiState,
    hits: &mut Vec<HitRegion>,
    body: Rect,
    err: &OpenError,
    diff: bool,
) {
    let (icon, title, hint, buttons): (Icon, String, String, Vec<(&str, ViewerAction, bool)>) =
        match err {
            OpenError::Binary { .. } if diff => (
                Icon::FileArchive,
                "Binary file changed".to_owned(),
                "Binary files have no line diff".to_owned(),
                vec![("Open in editor", ViewerAction::OpenInEditor, true)],
            ),
            OpenError::TooLarge { size, .. } if diff => (
                Icon::FileText,
                format!("Large diff · {}", size_label(*size)),
                "Diffs of files over 5 MB or 100 000 lines are not shown".to_owned(),
                vec![("Open in editor", ViewerAction::OpenInEditor, true)],
            ),
            OpenError::Io(message) if diff => (
                Icon::AlertCircle,
                "Cannot read the diff".to_owned(),
                message.clone(),
                vec![("Close", ViewerAction::Close, true)],
            ),
            OpenError::Binary { size } => (
                Icon::FileArchive,
                format!("Binary file · {}", size_label(*size)),
                "Binary files are not shown".to_owned(),
                vec![
                    ("Open in editor", ViewerAction::OpenInEditor, true),
                    ("Reveal", ViewerAction::Reveal, false),
                ],
            ),
            OpenError::TooLarge { size, lines } if *size <= document::HARD_CAP => (
                Icon::FileText,
                format!("Large file · {}", size_label(*size)),
                match lines {
                    Some(n) => format!(
                        "{} lines: highlighting is off for files over 100 000 lines",
                        crate::ui::files::panel::group_thousands(*n as usize)
                    ),
                    None => "Highlighting is off for files over 5 MB".to_owned(),
                },
                vec![
                    ("Open without highlighting", ViewerAction::OpenPlain, true),
                    ("Open in editor", ViewerAction::OpenInEditor, false),
                ],
            ),
            OpenError::TooLarge { size, .. } => (
                Icon::FileText,
                format!("Large file · {}", size_label(*size)),
                "Files over 64 MB open only in an editor".to_owned(),
                vec![("Open in editor", ViewerAction::OpenInEditor, true)],
            ),
            OpenError::Io(message) => (
                Icon::AlertCircle,
                "Cannot read the file".to_owned(),
                message.clone(),
                vec![("Close", ViewerAction::Close, true)],
            ),
        };
    let bottom = widgets::empty_state(p, body, icon, &title, &hint);
    let gap = p.s(SPACE[3]);
    let widths: Vec<f32> = buttons
        .iter()
        .map(|(label, _, _)| button_width(p, label, false))
        .collect();
    let total = widths.iter().sum::<f32>() + gap * (widths.len().saturating_sub(1)) as f32;
    let mut x = body.x + ((body.w - total) * 0.5).floor();
    let y = bottom + p.s(SPACE[5]);
    for ((label, action, primary), w) in buttons.into_iter().zip(widths) {
        let kind = if primary {
            ButtonKind::Primary
        } else {
            ButtonKind::Secondary
        };
        widgets::button(
            p,
            ui,
            hits,
            x,
            y,
            label,
            None,
            kind,
            WidgetId::ViewerAction(action),
            body,
        );
        x += w + gap;
    }
}

/// Registers the text area for the pointer (I-beam, selection).
pub(crate) fn push_text_hit(hits: &mut Vec<HitRegion>, rect: Rect) {
    hits.push(HitRegion {
        id: WidgetId::ViewerText,
        rect,
        cursor: CursorIcon::Text,
        tooltip: None,
        enabled: true,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn doc(text: &str) -> Document {
        let starts = document::line_starts(text);
        Document {
            id: 1,
            path: PathBuf::from("/x/a.rs"),
            text: Arc::from(text),
            line_starts: Arc::from(starts),
            plain: false,
            max_columns: 10,
            line_ending: crate::files::code_buffer::LineEnding::Lf,
            has_utf8_bom: false,
            mtime: None,
        }
    }

    fn view(text: &str) -> FileView {
        let mut v = FileView::new(PathBuf::from("/x/a.rs"), "a.rs".into(), 1);
        v.doc = Some(doc(text));
        v.layout = ViewerLayout {
            body: Rect::new(0.0, 40.0, 400.0, 100.0),
            text: Rect::new(50.0, 40.0, 350.0, 100.0),
            line_h: 20.0,
            char_w: 10.0,
            ..ViewerLayout::default()
        };
        v
    }

    #[test]
    fn hit_test_select_and_copy() {
        let mut v = view("hello\n\tworld\nend");
        let a = v.pos_at(50.0 + 12.0, 41.0, 0.0).unwrap();
        assert_eq!(a, TextPos { line: 0, byte: 1 });
        // Line 1, column 5 is inside `world` after the tab (byte 2).
        let b = v.pos_at(50.0 + 50.0, 61.0, 0.0).unwrap();
        assert_eq!(b, TextPos { line: 1, byte: 2 });
        v.selection = Some(TextRange { anchor: b, head: a });
        assert_eq!(v.selected_text().as_deref(), Some("ello\n\tw"));
        // Below the last line: the last line.
        assert_eq!(v.pos_at(0.0, 139.0, 0.0).unwrap().line, 2);
        v.select_all();
        assert_eq!(v.selected_text().as_deref(), Some("hello\n\tworld\nend"));
        assert_eq!(v.editor_line(), 3);
    }

    #[test]
    fn go_to_line_scrolls_and_clamps() {
        let text = (1..=100)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let mut v = view(&text);
        v.go_to_line(50);
        assert_eq!(v.selection.unwrap().head.line, 49);
        assert_eq!(v.scroll_line, 49.0 - 1.0);
        assert_eq!(v.editor_line(), 50);
        v.go_to_line(1000);
        assert_eq!(v.selection.unwrap().head.line, 99);
        assert_eq!(v.scroll_line, v.max_scroll_line());
        assert_eq!(v.max_scroll_line(), 95.0);
    }

    #[test]
    fn reload_keeps_scroll_and_unchanged_doc() {
        let text = (1..=100)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let mut v = view(&text);
        v.scroll_line = 40.0;
        v.apply_loaded(Ok(doc(&text)));
        assert_eq!(v.scroll_line, 40.0);
        v.apply_loaded(Ok(doc("short")));
        assert_eq!(v.scroll_line, 0.0);
        v.apply_loaded(Err(OpenError::Io("gone".into())));
        assert!(v.doc.is_none());
        assert_eq!(v.error, Some(OpenError::Io("gone".into())));
    }

    #[test]
    fn highlight_cache_evicts_the_least_recently_used() {
        let mut c = HighlightCache::default();
        assert_eq!(c.missing(0..10), Some((0, 9)));
        c.insert((0..5).map(|i| (i, Vec::new())).collect());
        assert_eq!(c.missing(0..10), Some((5, 9)));
        assert_eq!(c.missing(2..4), None);
        // Line 0 is painted again: it outlives the others.
        c.insert((5..LINE_CACHE as u32).map(|i| (i, Vec::new())).collect());
        assert!(c.get(0).is_some());
        c.insert(vec![(LINE_CACHE as u32, Vec::new())]);
        assert!(c.len() <= LINE_CACHE * 7 / 8 + 1);
        assert!(c.get(0).is_some());
        assert!(c.get(1).is_none());
        c.doc = Some(3);
        assert_eq!(c.reset(), Some(3));
        assert_eq!(c.len(), 0);
    }

    #[test]
    fn search_steps_and_counts() {
        let mut s = ViewerSearch {
            query: "x".into(),
            ..ViewerSearch::default()
        };
        assert_eq!(s.counter(), "…");
        s.set_matches(vec![(1, 0, 1), (5, 0, 1), (5, 3, 4), (9, 0, 1)], 4);
        assert_eq!(s.current, Some(1));
        assert_eq!(s.counter(), "2 / 4");
        assert_eq!(s.step(true), Some((5, 3, 4)));
        assert_eq!(s.step(true), Some((9, 0, 1)));
        assert_eq!(s.step(true), Some((1, 0, 1)));
        assert_eq!(s.step(false), Some((9, 0, 1)));
        assert_eq!(s.on_line(5), (1, &[(5, 0, 1), (5, 3, 4)][..]));
        assert!(s.on_line(6).1.is_empty());
        // Below the last match: wraps to the first.
        s.set_matches(vec![(1, 0, 1)], 50);
        assert_eq!(s.current, Some(0));
        s.set_matches(Vec::new(), 0);
        assert_eq!(s.counter(), "No results");
        assert_eq!(s.step(true), None);
    }

    #[test]
    fn sizes() {
        assert_eq!(size_label(10), "1 KB");
        assert_eq!(size_label(6 * 1024 * 1024), "6.0 MB");
    }
}
