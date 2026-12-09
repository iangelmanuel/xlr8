//! The app side of the file viewer (SPEC 13): opening a file in the active
//! tab's view, its reads in `fs-worker`, keys, pointer, scroll, the header
//! buttons and reloading when the watcher reports a change.

use std::path::PathBuf;
use std::time::Instant;

use winit::event::{ElementState, KeyEvent, MouseScrollDelta};
use winit::keyboard::{Key, NamedKey};

use super::files_ui::{EditorRequest, FileMenu, FileMenuAction};
use super::{App, Prompt};
use crate::clipboard::ClipboardKind;
use crate::event::UserEvent;
use crate::files::document::{Document, OpenError};
use crate::files::highlight::{HighlightRequest, HighlightWorker, StyledSpan};
use crate::files::worker::{FsRequest, FsWorker};
use crate::input::Mods;
use crate::ui::anim::{self, AnimKey, Easing, MotionKind};
use crate::ui::context_menu::{ContextMenu, MenuItem};
use crate::ui::icons::Icon;
use crate::ui::layout::Rect;
use crate::ui::toast::ToastKind;
use crate::ui::viewer::code::modeled_range;
use crate::ui::viewer::{
    EditorTabDrag, EditorWindow, FileView, TabView, TextRange, ViewerAction, ViewerSearch,
};

/// Lines per wheel notch.
const WHEEL_LINES: f32 = 3.0;

impl App {
    /// Whether the active tab shows a view instead of its grid.
    pub(super) fn viewer_active(&self) -> bool {
        self.active_tab().is_some_and(|t| !t.view.is_terminal())
    }

    fn active_file_view(&self) -> Option<&FileView> {
        self.active_tab().and_then(|t| t.view.file())
    }

    fn active_file_view_mut(&mut self) -> Option<&mut FileView> {
        self.active_tab_mut().and_then(|t| t.view.file_mut())
    }

    /// Opens `path` as a tab inside the active group's editor window (or
    /// activates its existing tab if already open).
    pub(super) fn open_file(&mut self, path: PathBuf) {
        // In a window of its own, next to the terminal (v0.17.0).
        self.ensure_viewer_tab(false);
        // If `path` is already open in this editor window, activate that tab.
        if let Some(tab) = self.active_tab_mut()
            && let Some(editor) = tab.view.editor_mut()
            && let Some(idx) = editor.find_path(&path)
        {
            let id = tab.id.0;
            if editor.activate(idx) {
                self.ui_state.anims.remove(AnimKey::ViewerScroll(id));
            }
            self.viewer_dragging = false;
            if matches!(self.prompt, Prompt::FilesTree) {
                self.prompt = Prompt::None;
            }
            self.schedule_redraw();
            return;
        }

        let relative = self.viewer_relative(&path);
        let request = self.request_file(path.clone(), false);
        let new_view = FileView::new(path, relative, request);
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let id = tab.id.0;
        if let Some(editor) = tab.view.editor_mut() {
            editor.tabs.push(new_view);
            editor.active = editor.tabs.len() - 1;
            editor.ensure_active_tab_visible();
        } else {
            let old = std::mem::replace(
                &mut tab.view,
                TabView::File(Box::new(EditorWindow::single(new_view))),
            );
            self.forget_highlights(old);
        }
        self.ui_state.anims.remove(AnimKey::ViewerScroll(id));
        self.viewer_dragging = false;
        if matches!(self.prompt, Prompt::FilesTree) {
            self.prompt = Prompt::None;
        }
        self.sync_watch();
        self.schedule_redraw();
    }

    /// The header's path: relative to the tree's root (or the cwd) when
    /// inside it, else absolute.
    pub(super) fn viewer_relative(&self, path: &std::path::Path) -> String {
        let bases = [
            self.sidebar.files.tree.as_ref().map(|t| t.root.clone()),
            self.active_tab().and_then(|t| t.cwd.clone()),
        ];
        bases
            .iter()
            .flatten()
            .find_map(|base| crate::files::tree::relative_parts(path, base))
            .filter(|parts| !parts.is_empty())
            .map_or_else(|| path.display().to_string(), |parts| parts.join("/"))
    }

    /// Asks `fs-worker` to read `path`; returns the request id.
    pub(super) fn request_file(&mut self, path: PathBuf, force_plain: bool) -> u64 {
        self.viewer_request += 1;
        let request = self.viewer_request;
        let proxy = &self.proxy;
        self.files_worker
            .get_or_insert_with(|| FsWorker::spawn(proxy.clone()))
            .request(FsRequest::ReadFile {
                request,
                path,
                force_plain,
            });
        request
    }

    /// `UserEvent::FileLoaded`: the view that asked for it (any tab) takes
    /// it; an older read is dropped.
    pub(super) fn on_file_loaded(&mut self, request: u64, result: Result<Document, OpenError>) {
        let view = self
            .tabs
            .tabs_mut()
            .iter_mut()
            .filter_map(|t| t.view.editor_mut())
            .flat_map(|ed| ed.tabs.iter_mut())
            .find(|v| v.request == request);
        let Some(view) = view else {
            return;
        };
        let before = view.doc.as_ref().map(|d| d.id);
        view.apply_loaded(result);
        let after = view.doc.as_ref().map(|d| (d.id, d.plain));
        let changed = after.map(|(id, _)| id) != before;
        let research = changed && view.search.as_ref().is_some_and(|s| !s.query.is_empty());
        if changed {
            // A new text: the worker highlights it from scratch.
            let close = view.highlight.reset();
            let open = match (&view.doc, after) {
                (Some(doc), Some((_, false))) => {
                    view.highlight.doc = Some(doc.id);
                    Some(HighlightRequest::Open {
                        doc: doc.id,
                        path: doc.path.clone(),
                        text: doc.text.clone(),
                        line_starts: doc.line_starts.clone(),
                    })
                }
                _ => {
                    view.highlight.plain = true;
                    None
                }
            };
            let proxy = &self.proxy;
            let worker = self
                .highlight_worker
                .get_or_insert_with(|| HighlightWorker::spawn(proxy.clone()));
            if let Some(doc) = close {
                worker.request(HighlightRequest::Close { doc });
            }
            if let Some(open) = open {
                worker.request(open);
            }
        }
        // The matches of a changed text are found again (only the active
        // view searches).
        if research
            && self
                .active_file_view()
                .is_some_and(|v| v.request == request)
        {
            self.run_viewer_search();
        }
        self.schedule_redraw();
    }

    /// A view left its tab: the worker drops its document(s).
    pub(super) fn forget_highlights(&mut self, mut view: TabView) {
        let docs: Vec<u64> = match &mut view {
            TabView::File(ed) => ed
                .tabs
                .iter_mut()
                .filter_map(|v| v.highlight.reset())
                .collect(),
            TabView::Diff(v) => v
                .hl_old
                .reset()
                .into_iter()
                .chain(v.hl_new.reset())
                .collect(),
            TabView::Terminal => Vec::new(),
        };
        if let Some(worker) = &self.highlight_worker {
            for doc in docs {
                worker.request(HighlightRequest::Close { doc });
            }
        }
    }

    fn forget_file_highlight(&mut self, view: &mut FileView) {
        if let Some(doc) = view.highlight.reset()
            && let Some(worker) = &self.highlight_worker
        {
            worker.request(HighlightRequest::Close { doc });
        }
    }

    /// Asks for the lines about to be painted that are not highlighted
    /// yet (the visible ones and a margin), one range at a time.
    pub(super) fn request_highlights(&mut self, now: Instant) {
        let top = self.viewer_top(now);
        if self.active_tab().is_some_and(|t| t.view.diff().is_some()) {
            self.request_diff_highlights(top);
            return;
        }
        let Some(view) = self.active_file_view_mut() else {
            return;
        };
        let (Some(doc), cache) = (view.doc.as_ref(), &mut view.highlight) else {
            return;
        };
        if cache.plain || cache.pending || cache.doc != Some(doc.id) {
            return;
        }
        let range = modeled_range(top, view.layout.visible_lines(), doc.line_count());
        let Some((first, last)) = cache.missing(range) else {
            return;
        };
        cache.pending = true;
        let doc = doc.id;
        if let Some(worker) = &self.highlight_worker {
            worker.request(HighlightRequest::Range { doc, first, last });
        }
    }

    /// `UserEvent::Highlighted`.
    pub(super) fn on_highlighted(
        &mut self,
        doc: u64,
        version: u64,
        lines: Vec<(u32, Vec<StyledSpan>)>,
        plain: bool,
    ) {
        let cache = self
            .tabs
            .tabs_mut()
            .iter_mut()
            .flat_map(|t| match &mut t.view {
                TabView::File(ed) => ed.tabs.iter_mut().map(|v| &mut v.highlight).collect(),
                TabView::Diff(v) => vec![&mut v.hl_old, &mut v.hl_new],
                TabView::Terminal => Vec::new(),
            })
            .find(|c| c.doc == Some(doc));
        let Some(cache) = cache else {
            return;
        };
        if version != cache.version {
            return;
        }
        cache.pending = false;
        if plain {
            cache.plain = true;
        }
        cache.insert(lines);
        self.schedule_redraw();
    }

    /// Back to the grid of the active tab (it gets the keyboard).
    pub(super) fn close_viewer(&mut self) {
        // A file or diff window closes with its view.
        if let Some(id) = self.active_tab().filter(|t| t.is_viewer()).map(|t| t.id) {
            self.pending_closes.push(id);
            self.schedule_redraw();
            return;
        }
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        if tab.view.is_terminal() {
            return;
        }
        let id = tab.id.0;
        let old = std::mem::take(&mut tab.view);
        self.forget_highlights(old);
        self.ui_state.anims.remove(AnimKey::ViewerScroll(id));
        self.viewer_dragging = false;
        // The grid was not rebuilt while hidden.
        if let Some(renderer) = &mut self.renderer {
            renderer.damage_all();
        }
        self.sync_watch();
        self.schedule_redraw();
    }

    /// Folders of the files open in any tab's viewer or editor tabs (the
    /// watcher reloads them).
    pub(super) fn viewer_watch_dirs(&self) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        let mut push_parent = |path: &std::path::Path| {
            if let Some(dir) = path.parent()
                && !dirs.iter().any(|d| d == dir)
            {
                dirs.push(dir.to_path_buf());
            }
        };
        for tab in self.tabs.tabs() {
            match &tab.view {
                TabView::File(ed) => {
                    for v in &ed.tabs {
                        if v.git_output.is_none() {
                            push_parent(&v.path);
                        }
                    }
                }
                TabView::Diff(v) => push_parent(&v.path),
                TabView::Terminal => {}
            }
        }
        dirs
    }

    /// `FsChanged`: reads again every open file in a changed folder,
    /// keeping its scroll.
    pub(super) fn reload_open_files(&mut self, dirs: &[PathBuf]) {
        let mut wanted: Vec<(usize, usize, PathBuf, bool)> = Vec::new();
        for (i, t) in self.tabs.tabs().iter().enumerate() {
            if let Some(ed) = t.view.editor() {
                for (j, view) in ed.tabs.iter().enumerate() {
                    if view.git_output.is_some() {
                        continue;
                    }
                    if let Some(parent) = view.path.parent()
                        && dirs.iter().any(|d| d == parent)
                    {
                        wanted.push((i, j, view.path.clone(), view.force_plain));
                    }
                }
            }
        }
        // Diffs of files in those folders are computed again.
        let diffs: Vec<usize> = self
            .tabs
            .tabs()
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                t.view
                    .diff()
                    .and_then(|v| v.path.parent())
                    .is_some_and(|parent| dirs.iter().any(|d| d == parent))
            })
            .map(|(i, _)| i)
            .collect();
        for i in diffs {
            self.request_diff_at(i);
        }
        for (i, j, path, plain) in wanted {
            let request = self.request_file(path, plain);
            if let Some(view) = self
                .tabs
                .tabs_mut()
                .get_mut(i)
                .and_then(|t| t.view.editor_mut())
                .and_then(|ed| ed.tabs.get_mut(j))
            {
                view.request = request;
            }
        }
    }

    /// The editor request of the open view: its file at the selection's
    /// line or the top visible one.
    pub(super) fn viewer_editor_request(&self) -> Option<EditorRequest> {
        if let Some(diff) = self.active_tab().and_then(|t| t.view.diff()) {
            let line = diff.model.as_ref().map(|_| diff.top_new_line());
            return Some(EditorRequest::File(diff.path.clone(), line));
        }
        let view = self.active_file_view().filter(|v| v.git_output.is_none())?;
        let line = view.doc.as_ref().map(|_| view.editor_line());
        Some(EditorRequest::File(view.path.clone(), line))
    }

    /// First line drawn this frame (the smooth scroll's value).
    pub(super) fn viewer_top(&self, now: Instant) -> f32 {
        let Some(tab) = self.active_tab() else {
            return 0.0;
        };
        if tab.view.is_terminal() {
            return 0.0;
        }
        self.ui_state
            .anims
            .value(AnimKey::ViewerScroll(tab.id.0), tab.view.scroll(), now)
    }

    /// Moves the first visible line to `target` (clamped), sliding with
    /// `ui.smooth_scroll`.
    pub(super) fn viewer_scroll_to(&mut self, target: f32, smooth: bool) {
        let now = Instant::now();
        let from = self.viewer_top(now);
        let smooth = smooth && self.settings.config.ui.smooth_scroll;
        let Some(tab) = self.tabs.active_mut() else {
            return;
        };
        let key = AnimKey::ViewerScroll(tab.id.0);
        if tab.view.is_terminal() {
            return;
        }
        let target = tab.view.set_scroll(target);
        if smooth && (target - from).abs() >= 0.01 {
            self.ui_state.anims.start(
                key,
                from,
                target,
                anim::FAST,
                Easing::OutCubic,
                MotionKind::Move,
                now,
            );
        } else {
            self.ui_state.anims.remove(key);
        }
        self.schedule_redraw();
    }

    fn viewer_scroll_by(&mut self, lines: f32, smooth: bool) {
        let Some(tab) = self.active_tab().filter(|t| !t.view.is_terminal()) else {
            return;
        };
        let target = tab.view.scroll() + lines;
        self.viewer_scroll_to(target, smooth);
    }

    /// The scrollbar moved the view to `offset` pixels.
    pub(super) fn viewer_set_offset(&mut self, offset: f32) {
        let line_h = self
            .active_tab()
            .map_or(1.0, |t| t.view.layout().line_h.max(1.0));
        self.viewer_scroll_to(offset / line_h, false);
    }

    /// The wheel over the viewer; `false` when the pointer is elsewhere.
    pub(super) fn viewer_wheel(&mut self, delta: MouseScrollDelta, x: f32, y: f32) -> bool {
        // Horizontal scroll over an editor window's internal tab bar (even if
        // another pane currently has focus).
        for tab in self.tabs.tabs_mut() {
            if let Some(ed) = tab.view.editor_mut()
                && ed.tab_bar_rect.contains(x, y)
            {
                let shift_px = match delta {
                    MouseScrollDelta::LineDelta(dx, dy) => {
                        let v = if dx.abs() > dy.abs() { -dx } else { -dy };
                        v * 40.0
                    }
                    MouseScrollDelta::PixelDelta(p) => {
                        let v = if p.x.abs() > p.y.abs() { -p.x } else { -p.y };
                        v as f32
                    }
                };
                if ed.scroll_tabs_by(shift_px) {
                    self.schedule_redraw();
                }
                return true;
            }
        }
        let Some(tab) = self.active_tab().filter(|t| !t.view.is_terminal()) else {
            return false;
        };
        let layout = tab.view.layout();
        if !layout.area.contains(x, y) {
            return false;
        }
        let shift = Mods::from_winit(&self.modifiers).shift();
        let (line_h, char_w) = (layout.line_h.max(1.0), layout.char_w.max(1.0));
        let (dx, dy, smooth) = match delta {
            MouseScrollDelta::LineDelta(dx, dy) => {
                (-dx * WHEEL_LINES * char_w, -dy * WHEEL_LINES * line_h, true)
            }
            MouseScrollDelta::PixelDelta(p) => (-p.x as f32, -p.y as f32, false),
        };
        // Shift turns a vertical wheel into a horizontal one.
        let (dx, dy) = if shift && dx == 0.0 {
            (dy, 0.0)
        } else {
            (dx, dy)
        };
        if dx != 0.0
            && let Some(tab) = self.active_tab_mut()
        {
            tab.view.scroll_x_by(dx);
            self.schedule_redraw();
        }
        if dy != 0.0 {
            self.viewer_scroll_by(dy / line_h, smooth);
        }
        true
    }

    /// A left press on the text: places the caret (Shift extends).
    pub(super) fn viewer_press(&mut self, pos: [f32; 2]) {
        let top = self.viewer_top(Instant::now());
        let extend = Mods::from_winit(&self.modifiers).shift();
        let Some(view) = self.active_file_view_mut() else {
            return;
        };
        view.goto = None;
        if let Some(search) = &mut view.search {
            search.focused = false;
        }
        let Some(at) = view.pos_at(pos[0], pos[1], top) else {
            return;
        };
        view.selection = match view.selection {
            Some(sel) if extend => Some(TextRange {
                anchor: sel.anchor,
                head: at,
            }),
            _ => Some(TextRange::caret(at)),
        };
        self.viewer_dragging = true;
        if !matches!(self.prompt, Prompt::None) {
            self.prompt = Prompt::None;
        }
        self.schedule_redraw();
    }

    /// The pointer moved while selecting: extends the selection and
    /// scrolls when it leaves the text.
    pub(super) fn viewer_drag(&mut self, pos: [f32; 2]) {
        let top = self.viewer_top(Instant::now());
        let Some(view) = self.active_file_view_mut() else {
            return;
        };
        let body = view.layout.body;
        let step = if pos[1] < body.y {
            -1.0
        } else if pos[1] > body.bottom() {
            1.0
        } else {
            0.0
        };
        if let Some(at) = view.pos_at(pos[0], pos[1], top)
            && let Some(sel) = &mut view.selection
        {
            sel.head = at;
        }
        if step != 0.0 {
            self.viewer_scroll_by(step, false);
        }
        self.schedule_redraw();
    }

    /// Copies the selection (Linux: also to PRIMARY).
    fn viewer_copy(&mut self) {
        if let Some(text) = self.active_file_view().and_then(FileView::selected_text) {
            self.clipboard.store(ClipboardKind::Clipboard, text);
        }
    }

    /// The menu's «Copy»: the selection, else the line clicked.
    pub(super) fn viewer_copy_or_line(&mut self, line: Option<u32>) {
        let Some(view) = self.active_file_view() else {
            return;
        };
        let text = view.selected_text().or_else(|| {
            let doc = view.doc.as_ref()?;
            let i = line?.checked_sub(1)? as usize;
            Some(doc.line(i).to_owned())
        });
        if let Some(text) = text {
            self.clipboard.store(ClipboardKind::Clipboard, text);
        }
    }

    /// Right click on the text: Copy, Copy path:line, Open in <editor> at
    /// line.
    pub(super) fn open_viewer_menu(&mut self, pos: [f32; 2]) {
        let top = self.viewer_top(Instant::now());
        let Some(view) = self.active_file_view() else {
            return;
        };
        let Some(at) = view.pos_at(pos[0], pos[1], top) else {
            return;
        };
        let line = at.line + 1;
        let (path, relative) = (view.path.clone(), view.relative.clone());
        self.detect_editors(false);
        let name = self.editor_name();
        let mut items = vec![
            MenuItem::new("Copy", Some(Icon::Copy), FileMenuAction::CopyText),
            MenuItem::new("Copy path:line", None, FileMenuAction::CopyPathLine),
            MenuItem::new(
                format!("Open in {name} at line"),
                Some(Icon::ExternalLink),
                FileMenuAction::OpenInEditorAtLine,
            )
            .group(),
        ];
        let editors = self.open_with_items(false, &mut items);
        self.prompt = Prompt::ContextMenu(Box::new(FileMenu {
            menu: ContextMenu::new(items, Rect::new(pos[0], pos[1], 0.0, 0.0)),
            path,
            relative,
            is_dir: false,
            change: None,
            from_tree: false,
            line: Some(line),
            editors,
            tab: None,
        }));
        self.schedule_redraw();
    }

    /// A button of the header or of an empty state.
    pub(super) fn viewer_action(&mut self, action: ViewerAction) {
        if action == ViewerAction::Maximize {
            if let Some(id) = self.tabs.active_id() {
                self.toggle_maximize(id);
            }
            return;
        }
        if action == ViewerAction::Detach {
            if let Some(id) = self.tabs.active_id() {
                self.request_detach(super::detach_ui::DetachKind::Tab(id));
            }
            return;
        }
        let Some(path) = self
            .active_tab()
            .and_then(|t| t.view.path())
            .map(std::path::Path::to_path_buf)
        else {
            return;
        };
        match action {
            ViewerAction::Maximize | ViewerAction::Detach => {}
            ViewerAction::Close => self.close_viewer(),
            ViewerAction::CopyPath | ViewerAction::Reveal
                if self
                    .active_file_view()
                    .is_some_and(|v| v.git_output.is_some()) => {}
            ViewerAction::CopyPath => self
                .clipboard
                .store(ClipboardKind::Clipboard, path.display().to_string()),
            ViewerAction::OpenInEditor => {
                if let Some(request) = self.viewer_editor_request() {
                    self.open_in_editor(request);
                }
            }
            ViewerAction::Reveal => {
                let proxy = self.proxy.clone();
                crate::files::reveal::reveal(path, move |message| {
                    let _ = proxy.send_event(UserEvent::Toast {
                        kind: ToastKind::Warning,
                        message,
                    });
                });
            }
            ViewerAction::OpenPlain => {
                let request = self.request_file(path, true);
                if let Some(view) = self.active_file_view_mut() {
                    view.request = request;
                    view.force_plain = true;
                    view.error = None;
                }
            }
            ViewerAction::Search => self.open_viewer_search(),
            ViewerAction::SearchCase => {
                if let Some(search) = self.active_search_mut() {
                    search.case_sensitive = !search.case_sensitive;
                }
                self.run_viewer_search();
            }
            ViewerAction::GoToLine => {
                if let Some(view) = self.active_file_view_mut()
                    && view.goto.is_none()
                {
                    view.goto = Some(String::new());
                }
            }
            ViewerAction::ToggleDiff => self.toggle_file_diff(),
            ViewerAction::ToggleLayout => self.toggle_diff_layout(),
            ViewerAction::BannerKeep => {
                if let Some(buf) = self.active_file_view_mut().and_then(|v| v.buffer.as_mut()) {
                    buf.external_state = crate::files::code_buffer::ExternalFileState::Synced;
                }
            }
            ViewerAction::BannerReload => {
                let target = self
                    .active_file_view()
                    .map(|v| (v.path.clone(), v.force_plain));
                if let Some((path, force_plain)) = target {
                    let req = self.request_file(path, force_plain);
                    if let Some(view) = self.active_file_view_mut() {
                        view.buffer = None;
                        view.doc = None;
                        view.request = req;
                    }
                }
            }
        }
        self.schedule_redraw();
    }

    /// Keys while a view shows (before the keymap). `true` when it took
    /// the key.
    pub(super) fn viewer_key(&mut self, event: &KeyEvent) -> bool {
        if event.state != ElementState::Pressed {
            // Releases of the view's own keys go nowhere either.
            return self.viewer_active();
        }
        let mods = Mods::from_winit(&self.modifiers);
        let primary = if cfg!(target_os = "macos") {
            mods.super_key()
        } else {
            mods.ctrl()
        };
        if self.goto_key(event, primary) {
            self.schedule_redraw();
            return true;
        }
        if self.viewer_search_key(event, mods, primary) {
            self.schedule_redraw();
            return true;
        }
        if self.diff_key(event, mods) {
            self.schedule_redraw();
            return true;
        }
        let Some(tab) = self.active_tab().filter(|t| !t.view.is_terminal()) else {
            return false;
        };
        let layout = tab.view.layout();
        let page = (layout.visible_lines() - 1.0).max(1.0);
        let char_w = layout.char_w.max(1.0);
        let goto_key = if cfg!(target_os = "macos") { "l" } else { "g" };
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.close_viewer(),
            Key::Named(NamedKey::Tab) if mods.ctrl() && !mods.alt() && !mods.super_key() => {
                let delta = if mods.shift() { -1 } else { 1 };
                if let Some(tab) = self.active_tab_mut() {
                    let id = tab.id.0;
                    if let Some(ed) = tab.view.editor_mut()
                        && ed.cycle(delta)
                    {
                        self.ui_state.anims.remove(AnimKey::ViewerScroll(id));
                        self.schedule_redraw();
                    }
                }
            }
            Key::Character(c)
                if primary && !mods.shift() && !mods.alt() && c.eq_ignore_ascii_case("w") =>
            {
                if let Some((pane_id, active_idx)) = self
                    .active_tab()
                    .and_then(|t| t.view.editor().map(|ed| (t.id, ed.active)))
                {
                    self.editor_tab_close(pane_id, active_idx);
                } else {
                    self.close_viewer();
                }
            }
            Key::Character(c) if primary && c.eq_ignore_ascii_case(goto_key) => {
                if let Some(view) = self.active_file_view_mut() {
                    view.goto = Some(String::new());
                }
                self.schedule_redraw();
            }
            Key::Character(c) if primary && !mods.shift() && c.eq_ignore_ascii_case("c") => {
                self.viewer_copy();
            }
            Key::Character(c) if primary && !mods.shift() && c.eq_ignore_ascii_case("a") => {
                if let Some(view) = self.active_file_view_mut() {
                    view.select_all();
                }
                self.schedule_redraw();
            }
            Key::Named(NamedKey::ArrowUp) => self.viewer_scroll_by(-1.0, true),
            Key::Named(NamedKey::ArrowDown) => self.viewer_scroll_by(1.0, true),
            Key::Named(NamedKey::PageUp) => self.viewer_scroll_by(-page, true),
            Key::Named(NamedKey::PageDown) => self.viewer_scroll_by(page, true),
            Key::Named(NamedKey::Home) if primary => self.viewer_scroll_to(0.0, true),
            Key::Named(NamedKey::End) if primary => self.viewer_scroll_to(f32::MAX, true),
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight) => {
                let dir = if matches!(event.logical_key, Key::Named(NamedKey::ArrowLeft)) {
                    -1.0
                } else {
                    1.0
                };
                if let Some(tab) = self.active_tab_mut() {
                    tab.view.scroll_x_by(dir * 4.0 * char_w);
                }
                self.schedule_redraw();
            }
            _ => return false,
        }
        true
    }

    /// The go-to-line field of the file view takes every key while open.
    fn goto_key(&mut self, event: &KeyEvent, primary: bool) -> bool {
        let Some(view) = self.active_file_view_mut() else {
            return false;
        };
        let Some(text) = &mut view.goto else {
            return false;
        };
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => view.goto = None,
            Key::Named(NamedKey::Backspace) => {
                text.pop();
            }
            Key::Named(NamedKey::Enter) => {
                let line = text.parse::<usize>().ok();
                view.goto = None;
                if let Some(line) = line {
                    view.go_to_line(line);
                    let target = view.scroll_line;
                    if let Some(tab) = self.tabs.active_id() {
                        self.ui_state.anims.remove(AnimKey::ViewerScroll(tab.0));
                    }
                    self.viewer_scroll_to(target, true);
                }
            }
            _ => {
                if let Some(digits) = event.text.as_deref()
                    && !primary
                {
                    text.extend(digits.chars().filter(char::is_ascii_digit).take(9));
                }
            }
        }
        true
    }
}

impl App {
    /// The git badge of the open file (its most severe side).
    pub(super) fn viewer_badge(&self) -> Option<crate::files::tree::GitBadge> {
        let path = self.active_tab()?.view.path()?;
        let changes = self.changes.as_ref()?;
        let parts = crate::files::tree::relative_parts(path, &changes.repo_root)?;
        let rel = parts.join("/");
        let change = changes.files.iter().find(|f| f.path == rel)?;
        [change.staged, change.unstaged]
            .into_iter()
            .flatten()
            .map(crate::files::tree::GitBadge::of)
            .max()
    }
}

impl App {
    fn active_search_mut(&mut self) -> Option<&mut ViewerSearch> {
        self.active_tab_mut()?.view.search_slot()?.as_mut()
    }

    /// `Ctrl+F` (`Cmd+F`) or the header's button: opens the search field
    /// (or gives it the keyboard back).
    pub(super) fn open_viewer_search(&mut self) {
        if let Some(view) = self.active_file_view_mut() {
            view.goto = None;
        }
        let Some(slot) = self.active_tab_mut().and_then(|t| t.view.search_slot()) else {
            return;
        };
        slot.get_or_insert_with(ViewerSearch::default).focused = true;
        self.schedule_redraw();
    }

    /// Searches the active view (the file, or the diff's rows) for its
    /// query again.
    pub(super) fn run_viewer_search(&mut self) {
        self.viewer_request += 1;
        let request = self.viewer_request;
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let source = tab.view.search_source();
        let Some(search) = tab.view.search_slot().and_then(|s| s.as_mut()) else {
            return;
        };
        search.request = request;
        search.done = false;
        let Some((text, line_starts)) = source else {
            return;
        };
        if search.query.is_empty() {
            search.matches.clear();
            search.current = None;
            search.done = true;
            self.schedule_redraw();
            return;
        }
        let job = FsRequest::Search {
            request,
            text,
            line_starts,
            needle: search.query.clone(),
            case_sensitive: search.case_sensitive,
        };
        let proxy = &self.proxy;
        self.files_worker
            .get_or_insert_with(|| FsWorker::spawn(proxy.clone()))
            .request(job);
        self.schedule_redraw();
    }

    /// `UserEvent::SearchDone`: the matches of the active view's query;
    /// the current one is the first at or below the top line.
    pub(super) fn on_search_done(&mut self, request: u64, matches: Vec<(u32, u32, u32)>) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        // In the diff the search lines are inline rows.
        let top = match &tab.view {
            TabView::Diff(v) => match v.shown {
                crate::ui::viewer::DiffLayout::Inline => v.scroll_row,
                crate::ui::viewer::DiffLayout::SideBySide => {
                    v.inline_of_display(v.scroll_row.floor().max(0.0) as usize) as f32
                }
            },
            view => view.scroll(),
        };
        let top = top.floor().max(0.0) as u32;
        let Some(search) = tab
            .view
            .search_slot()
            .and_then(|s| s.as_mut())
            .filter(|s| s.request == request)
        else {
            return;
        };
        search.set_matches(matches, top);
        let current = search.current.and_then(|c| search.matches.get(c).copied());
        if let Some(m) = current {
            self.reveal_match(m);
        }
        self.schedule_redraw();
    }

    /// Scrolls so match `(line, start, end)` shows (a line of the file, or
    /// an inline row of the diff).
    fn reveal_match(&mut self, (line, start, end): (u32, u32, u32)) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let layout = tab.view.layout();
        let (row, text) = match &tab.view {
            TabView::File(ed) => {
                let Some(v) = ed.active_view() else {
                    return;
                };
                (
                    line as f32,
                    v.doc.as_ref().map(|d| d.line(line as usize).to_owned()),
                )
            }
            TabView::Diff(v) => (
                v.display_row(line as usize, v.shown) as f32,
                v.search_text.as_ref().map(|(t, s)| {
                    let a = s.get(line as usize).copied().unwrap_or(0) as usize;
                    let b = s
                        .get(line as usize + 1)
                        .map_or(t.len(), |&n| (n as usize).saturating_sub(1));
                    t.get(a..b).unwrap_or("").to_owned()
                }),
            ),
            TabView::Terminal => return,
        };
        let visible = layout.visible_lines().max(1.0);
        let scroll = tab.view.scroll();
        let target =
            (row < scroll || row > scroll + visible - 1.0).then(|| row - (visible / 3.0).floor());
        if let Some(text) = text {
            let char_w = layout.char_w.max(1.0);
            let a = crate::files::document::column_of_byte(&text, start as usize) as f32 * char_w;
            let b = crate::files::document::column_of_byte(&text, end as usize) as f32 * char_w;
            let w = layout.text.w;
            let current = match &tab.view {
                TabView::File(ed) => ed.active_view().map_or(0.0, |v| v.scroll_x),
                TabView::Diff(v) => v.scroll_x,
                TabView::Terminal => 0.0,
            };
            if a < current || b > current + w {
                tab.view.scroll_x_by((a - w / 3.0).max(0.0) - current);
            }
        }
        if let Some(target) = target {
            self.viewer_scroll_to(target, true);
        }
        self.schedule_redraw();
    }

    /// Keys of the search: `Ctrl+F` opens it; with it open, `Enter`/`F3`
    /// go to the next match and `Shift` to the previous, `Esc` closes it;
    /// while its field has the keyboard, typing edits the query. `true`
    /// when the key was taken.
    fn viewer_search_key(&mut self, event: &KeyEvent, mods: Mods, primary: bool) -> bool {
        if let Key::Character(c) = &event.logical_key
            && primary
            && !mods.shift()
            && c.eq_ignore_ascii_case("f")
        {
            self.open_viewer_search();
            return true;
        }
        let Some(search) = self.active_search_mut() else {
            return false;
        };
        let focused = search.focused;
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => {
                if let Some(slot) = self.active_tab_mut().and_then(|t| t.view.search_slot()) {
                    *slot = None;
                }
                true
            }
            Key::Named(NamedKey::F3) => {
                self.step_viewer_search(!mods.shift());
                true
            }
            Key::Named(NamedKey::Enter) if focused => {
                self.step_viewer_search(!mods.shift());
                true
            }
            Key::Named(NamedKey::Backspace) if focused => {
                search.query.pop();
                self.run_viewer_search();
                true
            }
            _ if focused && !primary && !mods.ctrl() && !mods.alt() => {
                let Some(typed) = event.text.as_deref() else {
                    return false;
                };
                let typed: String = typed.chars().filter(|c| !c.is_control()).collect();
                if typed.is_empty() {
                    return false;
                }
                search.query.push_str(&typed);
                self.run_viewer_search();
                true
            }
            _ => false,
        }
    }

    fn step_viewer_search(&mut self, forward: bool) {
        let next = self.active_search_mut().and_then(|s| s.step(forward));
        if let Some(m) = next {
            self.reveal_match(m);
        }
    }

    /// Updates the path and relative label of any open editor tab whose file
    /// (or ancestor folder) was renamed or moved from `from` to `to` (SPEC 18).
    pub(super) fn remap_open_file_paths(&mut self, from: &std::path::Path, to: &std::path::Path) {
        let mut updates: Vec<(usize, usize, PathBuf, String)> = Vec::new();
        for (i, t) in self.tabs.tabs().iter().enumerate() {
            if let Some(ed) = t.view.editor() {
                for (j, view) in ed.tabs.iter().enumerate() {
                    if view.git_output.is_some() {
                        continue;
                    }
                    let new_path = if view.path == from {
                        to.to_path_buf()
                    } else if let Ok(rel) = view.path.strip_prefix(from) {
                        to.join(rel)
                    } else {
                        continue;
                    };
                    let relative = self.viewer_relative(&new_path);
                    updates.push((i, j, new_path, relative));
                }
            }
        }
        if updates.is_empty() {
            return;
        }
        for (i, j, new_path, relative) in updates {
            if let Some(view) = self
                .tabs
                .tabs_mut()
                .get_mut(i)
                .and_then(|t| t.view.editor_mut())
                .and_then(|ed| ed.tabs.get_mut(j))
            {
                view.path = new_path;
                view.relative = relative;
            }
        }
        self.sync_watch();
        self.schedule_redraw();
    }

    // -----------------------------------------------------------------------
    // Editor internal tab interactions (SPEC 18)
    // -----------------------------------------------------------------------

    /// Activates tab `index` inside editor pane `pane_id` and begins a
    /// potential horizontal drag-to-reorder.
    pub(super) fn editor_tab_press(&mut self, pane_id: crate::event::TabId, index: usize, x: f32) {
        self.focus_pane(pane_id);
        if let Some(tab) = self.tabs.tabs_mut().iter_mut().find(|t| t.id == pane_id)
            && let Some(ed) = tab.view.editor_mut()
        {
            if ed.activate(index) {
                self.ui_state.anims.remove(AnimKey::ViewerScroll(pane_id.0));
            }
            if index < ed.tabs.len() {
                ed.drag_tab = Some(EditorTabDrag {
                    index,
                    start_x: x,
                    x,
                    active: false,
                });
            }
        }
        self.schedule_redraw();
    }

    /// Updates horizontal drag-to-reorder of an internal editor tab. Returns
    /// `true` while an active tab drag consumes cursor motion.
    pub(super) fn editor_tab_drag_move(&mut self, x: f32, threshold: f32) -> bool {
        for tab in self.tabs.tabs_mut() {
            let Some(ed) = tab.view.editor_mut() else {
                continue;
            };
            let Some(drag) = ed.drag_tab.as_mut() else {
                continue;
            };
            drag.x = x;
            if !drag.active && (x - drag.start_x).abs() >= threshold {
                drag.active = true;
            }
            if drag.active {
                let from = drag.index;
                if let Some(to) = ed.nearest_tab_index(x)
                    && to != from
                {
                    ed.reorder(from, to);
                    if let Some(drag) = ed.drag_tab.as_mut() {
                        drag.index = to;
                    }
                }
                self.schedule_redraw();
                return true;
            }
        }
        false
    }

    /// Finishes any in-progress internal editor tab drag on mouse release.
    /// Returns `true` if a drag was active.
    pub(super) fn editor_tab_drag_finish(&mut self) -> bool {
        let mut was_active = false;
        for tab in self.tabs.tabs_mut() {
            if let Some(ed) = tab.view.editor_mut()
                && let Some(drag) = ed.drag_tab.take()
                && drag.active
            {
                was_active = true;
            }
        }
        if was_active {
            self.schedule_redraw();
        }
        was_active
    }

    /// Closes internal tab `index` of editor pane `pane_id`; if it was the
    /// last tab, closes the editor pane itself.
    pub(super) fn editor_tab_close(&mut self, pane_id: crate::event::TabId, index: usize) {
        let mut removed = None;
        let mut became_empty = false;
        if let Some(tab) = self.tabs.tabs_mut().iter_mut().find(|t| t.id == pane_id)
            && let Some(ed) = tab.view.editor_mut()
        {
            removed = ed.close_tab(index);
            became_empty = ed.tabs.is_empty();
        }
        if let Some(mut view) = removed {
            self.forget_file_highlight(&mut view);
        }
        self.ui_state.anims.remove(AnimKey::ViewerScroll(pane_id.0));
        if became_empty {
            self.focus_pane(pane_id);
            self.close_viewer();
        } else {
            self.sync_watch();
            self.schedule_redraw();
        }
    }
}
