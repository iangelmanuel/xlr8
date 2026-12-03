//! The app side of the sidebar's Files section (SPEC 13): opening and
//! closing it, following the active tab's folder, talking to `fs-worker`
//! and the tree's keyboard and mouse.

use std::path::PathBuf;

use winit::event::KeyEvent;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;

use super::{App, Prompt};
use crate::config::LayoutMode;
use crate::files::tree::{DirEntryInfo, FileTree, NodeId, ROOT, badge_map};
use crate::files::worker::{FsRequest, FsWorker, WalkOpts};
use crate::git::RepoChanges;
use crate::input::Mods;
use crate::ui::files::changes::ChangeListRow;
use crate::ui::files::panel::{PathIndex, SHELL_INTEGRATION_DOCS, TreeCommand};
use crate::ui::sidebar::SidebarSection;

/// Index progress redraws at most this often.
const INDEX_REDRAW_EVERY: std::time::Duration = std::time::Duration::from_millis(100);

/// Sections of the switcher with and without the sessions list.
const WITH_SESSIONS: [SidebarSection; 3] = [
    SidebarSection::Sessions,
    SidebarSection::Files,
    SidebarSection::Changes,
];
const WITHOUT_SESSIONS: [SidebarSection; 2] = [SidebarSection::Files, SidebarSection::Changes];

impl App {
    /// Whether the sidebar takes space: open in `"both"`/`"sidebar"`, or
    /// opened on Files in `"tabs"`.
    pub(super) fn sidebar_visible(&self) -> bool {
        match self.layout_mode {
            LayoutMode::Tabs => self.files_overlay,
            LayoutMode::Both | LayoutMode::Sidebar => self.sidebar_open,
        }
    }

    /// Whether the Files section is on screen.
    pub(super) fn files_visible(&self) -> bool {
        self.sidebar_visible() && self.sidebar.section == SidebarSection::Files
    }

    /// Whether Files or Changes is on screen: both follow the active tab's
    /// folder and its repository.
    pub(super) fn explorer_visible(&self) -> bool {
        self.sidebar_visible()
            && matches!(
                self.sidebar.section,
                SidebarSection::Files | SidebarSection::Changes
            )
    }

    /// Sections the switcher offers: no Sessions in `"tabs"`, where the top
    /// tabs list them.
    pub(super) fn sidebar_sections(&self) -> &'static [SidebarSection] {
        if self.layout_mode == LayoutMode::Tabs {
            &WITHOUT_SESSIONS
        } else {
            &WITH_SESSIONS
        }
    }

    /// `toggle_files` and the top bar's Files button: opens the sidebar on
    /// Files with the keyboard on the tree; on Files already, closes it.
    pub(super) fn toggle_files(&mut self) {
        if self.files_visible() {
            self.close_sidebar_panel();
            return;
        }
        match self.layout_mode {
            LayoutMode::Tabs => self.files_overlay = true,
            LayoutMode::Both | LayoutMode::Sidebar => self.sidebar_open = true,
        }
        self.sidebar.section = SidebarSection::Files;
        self.prompt = Prompt::FilesTree;
        self.sync_files_root(false);
        self.request_changes();
        if self.sidebar.files.cursor.is_none() {
            self.sidebar.files.move_cursor(1);
        }
        self.sync_watch();
        self.sync_layout_anims();
        self.schedule_redraw();
    }

    /// Hides the sidebar (in `"tabs"` it goes away again) and gives the
    /// keyboard back to the terminal.
    pub(super) fn close_sidebar_panel(&mut self) {
        match self.layout_mode {
            LayoutMode::Tabs => self.files_overlay = false,
            LayoutMode::Both | LayoutMode::Sidebar => self.sidebar_open = false,
        }
        if matches!(self.prompt, Prompt::FilesTree | Prompt::SidebarSearch) {
            self.prompt = Prompt::None;
        }
        self.sync_watch();
        self.sync_layout_anims();
        self.schedule_redraw();
    }

    /// A click on the section switcher.
    pub(super) fn select_sidebar_section(&mut self, section: SidebarSection) {
        if self.sidebar.section == section {
            return;
        }
        self.sidebar.section = section;
        if matches!(self.prompt, Prompt::FilesTree | Prompt::SidebarSearch) {
            self.prompt = Prompt::None;
        }
        if section != SidebarSection::Sessions {
            self.sync_files_root(false);
            self.request_changes();
        }
        self.sync_watch();
        self.schedule_redraw();
    }

    /// `open_changes`: the sidebar on Changes and the diff of the first
    /// changed file (with no changes, only the section).
    pub(super) fn open_changes(&mut self) {
        if !self.sidebar_visible() {
            match self.layout_mode {
                LayoutMode::Tabs => self.files_overlay = true,
                LayoutMode::Both | LayoutMode::Sidebar => self.sidebar_open = true,
            }
            self.sync_layout_anims();
        }
        if matches!(self.prompt, Prompt::FilesTree | Prompt::SidebarSearch) {
            self.prompt = Prompt::None;
        }
        self.sidebar.section = SidebarSection::Changes;
        self.sync_files_root(false);
        self.request_changes();
        self.sync_watch();
        let first = self.changes.as_ref().and_then(|changes| {
            crate::ui::files::changes::change_rows(&changes.files, "")
                .into_iter()
                .find_map(|row| match row {
                    ChangeListRow::File { index, staged } => Some((index, staged)),
                    ChangeListRow::Header { .. } => None,
                })
        });
        if let Some((index, staged)) = first {
            self.open_change(index, staged);
        }
        self.schedule_redraw();
    }

    /// A click on a Changes row: its diff (SPEC 13 step 16).
    pub(super) fn open_change(&mut self, index: usize, staged: bool) {
        if let Some(file) = self.changes.as_ref().and_then(|c| c.files.get(index)) {
            log::info!("files: open diff of {} (staged: {staged})", file.path);
        }
    }

    fn walk_opts(&self) -> WalkOpts {
        WalkOpts::from(self.settings.config.files)
    }

    /// Points the tree at the active tab's folder (or the repo root the
    /// user went to from it). Only while Files is visible: a hidden tree is
    /// synced when it shows again. `force` rebuilds it even when the root
    /// did not change (new `files` settings).
    pub(super) fn sync_files_root(&mut self, force: bool) {
        if !self.explorer_visible() {
            return;
        }
        let (cwd, repo) = self
            .active_tab()
            .map(|t| (t.cwd.clone(), t.project_root.clone()))
            .unwrap_or_default();
        let root = match (&cwd, &self.files_root_override) {
            (Some(cwd), Some((for_cwd, root))) if for_cwd == cwd => Some(root.clone()),
            _ => {
                self.files_root_override = None;
                cwd
            }
        };
        let current = self.sidebar.files.tree.as_ref().map(|t| t.root.clone());
        if current != root || force {
            // A new root: the old walk is useless.
            if let Some(worker) = &self.files_worker {
                worker.cancel_index();
            }
        }
        let panel = &mut self.sidebar.files;
        if !force && current == root {
            if let Some(tree) = &mut panel.tree
                && tree.repo_root != repo
            {
                tree.repo_root = repo;
                self.schedule_redraw();
            }
            return;
        }
        self.changes = None;
        self.changes_answered = false;
        match root {
            None => {
                // No folder: nothing to ask git about.
                self.changes_answered = true;
                panel.set_tree(None);
            }
            Some(root) => {
                self.files_generation += 1;
                panel.set_tree(Some(FileTree::new(root, repo, self.files_generation)));
                self.request_dir(ROOT);
                self.request_changes();
            }
        }
        self.sync_watch();
        // A filter typed before the new root keeps filtering it.
        self.files_filter_changed();
        self.schedule_redraw();
    }

    /// Tells `fs-watch` which folders to watch: the root and the expanded
    /// folders while Files or Changes shows, nothing otherwise (no idle
    /// cost).
    pub(super) fn sync_watch(&mut self) {
        // Hiding the explorer drops the filter's index (and its walk).
        if !self.explorer_visible() && self.sidebar.files.index.is_some() {
            self.drop_file_index();
        }
        if self.bench.is_some() || self.files_watch_failed {
            return;
        }
        let set = if self.explorer_visible() {
            self.sidebar.files.watch_set()
        } else {
            Vec::new()
        };
        self.sidebar.files.watched = set.iter().map(|(n, _)| *n).collect();
        let dirs: Vec<PathBuf> = set.into_iter().map(|(_, p)| p).collect();
        if dirs == self.files_watched {
            return;
        }
        if self.files_watcher.is_none() {
            if dirs.is_empty() {
                return;
            }
            self.files_watcher = crate::files::watch::DirWatcher::spawn(self.proxy.clone());
            if self.files_watcher.is_none() {
                self.files_watch_failed = true;
                self.sidebar.files.watched.clear();
                return;
            }
        }
        if let Some(watcher) = &self.files_watcher {
            watcher.set(dirs.clone());
        }
        self.files_watched = dirs;
    }

    /// The Files filter text changed: builds the index the first time (in
    /// `fs-worker`) and refilters at the next frame.
    pub(super) fn files_filter_changed(&mut self) {
        if self.sidebar.section != SidebarSection::Files {
            return;
        }
        let panel = &mut self.sidebar.files;
        panel.hits_dirty = true;
        panel.hits_scroll_y = 0.0;
        panel.hit_cursor = None;
        if !panel.filtering() {
            return;
        }
        let Some(tree) = &panel.tree else {
            return;
        };
        if panel
            .index
            .as_ref()
            .is_some_and(|i| i.generation == tree.generation)
        {
            return;
        }
        let (generation, root) = (tree.generation, tree.root.clone());
        panel.index = Some(PathIndex {
            generation,
            ..PathIndex::default()
        });
        let opts = self.walk_opts();
        let proxy = &self.proxy;
        self.files_worker
            .get_or_insert_with(|| FsWorker::spawn(proxy.clone()))
            .request(FsRequest::BuildIndex {
                generation,
                root,
                opts,
            });
    }

    /// Forgets the filter's index and stops its walk.
    fn drop_file_index(&mut self) {
        self.sidebar.files.index = None;
        self.sidebar.files.hits.clear();
        self.sidebar.files.hits_dirty = true;
        if let Some(worker) = &self.files_worker {
            worker.cancel_index();
        }
    }

    /// `UserEvent::IndexProgress`: more paths; the results refilter at the
    /// next frame, at most every 100 ms while indexing.
    pub(super) fn on_index_progress(
        &mut self,
        generation: u64,
        paths: Vec<String>,
        done: bool,
        truncated: bool,
    ) {
        let panel = &mut self.sidebar.files;
        let Some(index) = panel.index.as_mut().filter(|i| i.generation == generation) else {
            return;
        };
        index.paths.extend(paths);
        index.done = done;
        index.truncated = truncated;
        panel.hits_dirty = true;
        let filtering = panel.filtering();
        if !self.files_visible() || !filtering {
            return;
        }
        let now = std::time::Instant::now();
        let at = self
            .index_redraw_at
            .map_or(now, |last| (last + INDEX_REDRAW_EVERY).max(now));
        self.index_redraw_at = Some(at);
        if done || at <= now {
            self.schedule_redraw();
        } else {
            self.redraw_at = Some(self.redraw_at.map_or(at, |t| t.min(at)));
        }
    }

    /// A click (or `Enter`) on a filter result: it gets the keyboard and
    /// the file opens.
    pub(super) fn files_hit_click(&mut self, i: usize) {
        self.prompt = Prompt::FilesTree;
        self.sidebar.files.hit_cursor = Some(i);
        let path = match (&self.sidebar.files.tree, self.sidebar.files.hit_path(i)) {
            (Some(tree), Some(rel)) => Some(tree.root.join(rel)),
            _ => None,
        };
        if let Some(path) = path {
            self.open_file(path);
        }
        self.schedule_redraw();
    }

    /// Opens a file in the viewer (SPEC 13 step 12).
    fn open_file(&mut self, path: PathBuf) {
        log::info!("files: open {}", path.display());
    }

    /// `UserEvent::FsChanged`: relists the changed folders that are still
    /// shown, and asks git again.
    pub(super) fn on_fs_changed(&mut self, dirs: &[PathBuf]) {
        if !self.explorer_visible() {
            return;
        }
        let nodes: Vec<NodeId> = match &self.sidebar.files.tree {
            Some(tree) => dirs
                .iter()
                .filter_map(|d| tree.find(d))
                .filter(|&n| n == ROOT || self.sidebar.files.expanded.contains(&n))
                .collect(),
            None => Vec::new(),
        };
        for node in nodes {
            self.reload_dir(node);
        }
        self.request_changes();
    }

    /// Lists an already listed folder again (watcher, or no watcher).
    fn reload_dir(&mut self, node: NodeId) {
        let opts = self.walk_opts();
        let Some(tree) = self.sidebar.files.tree.as_mut() else {
            return;
        };
        let Some(path) = tree.begin_reload(node) else {
            return;
        };
        let generation = tree.generation;
        let proxy = &self.proxy;
        self.files_worker
            .get_or_insert_with(|| FsWorker::spawn(proxy.clone()))
            .request(FsRequest::ListDir {
                generation,
                node,
                path,
                opts,
            });
    }

    /// Asks the git worker for the changes of the repo the tree is in (only
    /// while Files is visible).
    pub(super) fn request_changes(&self) {
        if self.bench.is_some() || !self.explorer_visible() {
            return;
        }
        if let Some(tree) = &self.sidebar.files.tree {
            self.git_worker.request_changes(tree.root.clone());
        }
    }

    /// `UserEvent::ChangesUpdated`: badges for the tree when it answers the
    /// tree's current root (the newest answer wins).
    pub(super) fn on_changes_updated(
        &mut self,
        generation: u64,
        root: PathBuf,
        changes: Option<RepoChanges>,
    ) {
        if generation <= self.changes_generation {
            return;
        }
        let panel = &mut self.sidebar.files;
        let Some(tree) = panel.tree.as_ref().filter(|t| t.root == root) else {
            return;
        };
        self.changes_generation = generation;
        let badges = changes
            .as_ref()
            .map(|c| badge_map(&tree.root, c))
            .unwrap_or_default();
        if let Some(changes) = &changes
            && tree.repo_root.is_none()
            && let Some(tree) = &mut panel.tree
        {
            tree.repo_root = Some(changes.repo_root.clone());
        }
        panel.set_badges(badges);
        self.changes = changes;
        self.changes_answered = true;
        // Without a watcher, the git triggers (end of a command, focus, cd)
        // also refresh the shown folders.
        if self.files_watch_failed {
            let shown: Vec<NodeId> = std::iter::once(ROOT)
                .chain(self.sidebar.files.expand_order.iter().copied())
                .collect();
            for node in shown {
                self.reload_dir(node);
            }
        }
        if self.explorer_visible() {
            self.schedule_redraw();
        }
    }

    /// «Go to repo root»: the tree shows the repository root until the tab's
    /// folder changes.
    pub(super) fn files_go_to_repo_root(&mut self) {
        let Some(repo) = self.sidebar.files.repo_root_offer().map(PathBuf::from) else {
            return;
        };
        let Some(cwd) = self.active_tab().and_then(|t| t.cwd.clone()) else {
            return;
        };
        self.files_root_override = Some((cwd, repo));
        self.sync_files_root(false);
    }

    /// Asks `fs-worker` for the listing of folder `node`.
    fn request_dir(&mut self, node: NodeId) {
        let opts = self.walk_opts();
        let Some(tree) = self.sidebar.files.tree.as_mut() else {
            return;
        };
        let Some(path) = tree.begin_load(node) else {
            return;
        };
        let generation = tree.generation;
        let proxy = &self.proxy;
        self.files_worker
            .get_or_insert_with(|| FsWorker::spawn(proxy.clone()))
            .request(FsRequest::ListDir {
                generation,
                node,
                path,
                opts,
            });
    }

    /// `UserEvent::DirListed`.
    pub(super) fn on_dir_listed(
        &mut self,
        generation: u64,
        node: NodeId,
        entries: Result<Vec<DirEntryInfo>, String>,
        truncated: u32,
    ) {
        let panel = &mut self.sidebar.files;
        let Some(tree) = panel.tree.as_mut().filter(|t| t.generation == generation) else {
            return;
        };
        if let Err(err) = &entries {
            log::warn!("files: cannot list {}: {err}", tree.path(node).display());
        }
        tree.apply_listing(node, entries, truncated);
        panel.refresh_rows();
        if self.files_visible() {
            self.schedule_redraw();
        }
    }

    /// The repo root of a folder was resolved: the tree may offer «Go to
    /// repo root» now.
    pub(super) fn files_repo_root_resolved(
        &mut self,
        cwd: &std::path::Path,
        root: Option<&PathBuf>,
    ) {
        if let Some(tree) = &mut self.sidebar.files.tree
            && tree.root == cwd
            && tree.repo_root.as_ref() != root
        {
            tree.repo_root = root.cloned();
            self.schedule_redraw();
        }
    }

    /// A click on a tree row: it gets the keyboard; folders open or close.
    pub(super) fn files_click(&mut self, node: NodeId) {
        self.prompt = Prompt::FilesTree;
        let command = self.sidebar.files.activate(node);
        self.run_tree_command(command);
        self.sync_watch();
        self.schedule_redraw();
    }

    fn run_tree_command(&mut self, command: TreeCommand) {
        match command {
            TreeCommand::None => {}
            TreeCommand::Load(node) => self.request_dir(node),
            TreeCommand::Reload(node) => self.reload_dir(node),
            // SPEC 13: the viewer (step 12) and the context menu (step 10).
            TreeCommand::Open(node) => {
                if let Some(path) = self.sidebar.files.tree.as_ref().map(|t| t.path(node)) {
                    self.open_file(path);
                }
            }
            TreeCommand::Menu(node) => {
                if let Some(tree) = &self.sidebar.files.tree {
                    log::info!("files: context menu {}", tree.path(node).display());
                }
            }
        }
    }

    /// Keys while the tree has the keyboard: `↑`/`↓`, `→` expands, `←`
    /// collapses or climbs, `Enter` opens, `Shift+F10`/Menu opens the
    /// context menu, `Esc` gives the keyboard back to the terminal. Other
    /// shortcuts still work.
    pub(super) fn files_tree_key(&mut self, event: &KeyEvent, event_loop: &ActiveEventLoop) {
        let mods = Mods::from_winit(&self.modifiers);
        if self.sidebar.files.filtering() && self.files_results_key(event) {
            return;
        }
        let panel = &mut self.sidebar.files;
        let page = if panel.row_h > 0.0 {
            ((panel.list_rect.h / panel.row_h).floor() as isize - 1).max(1)
        } else {
            10
        };
        let command = match &event.logical_key {
            Key::Named(NamedKey::ArrowUp) => {
                panel.move_cursor(-1);
                TreeCommand::None
            }
            Key::Named(NamedKey::ArrowDown) => {
                panel.move_cursor(1);
                TreeCommand::None
            }
            Key::Named(NamedKey::PageUp) => {
                panel.move_cursor(-page);
                TreeCommand::None
            }
            Key::Named(NamedKey::PageDown) => {
                panel.move_cursor(page);
                TreeCommand::None
            }
            Key::Named(NamedKey::Home) => {
                panel.move_cursor(isize::MIN / 2);
                TreeCommand::None
            }
            Key::Named(NamedKey::End) => {
                panel.move_cursor(isize::MAX / 2);
                TreeCommand::None
            }
            Key::Named(NamedKey::ArrowRight) => panel.key_right(),
            Key::Named(NamedKey::ArrowLeft) => {
                panel.key_left();
                TreeCommand::None
            }
            Key::Named(NamedKey::Enter) => panel
                .cursor
                .map_or(TreeCommand::None, |node| panel.activate(node)),
            Key::Named(NamedKey::F10) if mods.shift() => {
                panel.cursor.map_or(TreeCommand::None, TreeCommand::Menu)
            }
            Key::Named(NamedKey::ContextMenu) => {
                panel.cursor.map_or(TreeCommand::None, TreeCommand::Menu)
            }
            Key::Named(NamedKey::Escape) => {
                self.prompt = Prompt::None;
                self.schedule_redraw();
                return;
            }
            _ => {
                let base = event.key_without_modifiers();
                if let Some(action) = self.settings.keymap.lookup(&base, mods) {
                    self.perform(action, event_loop);
                }
                return;
            }
        };
        self.sidebar.files.ensure_cursor_visible();
        self.run_tree_command(command);
        self.sync_watch();
        self.schedule_redraw();
    }

    /// Keys on the filter results; `false` for the keys they leave to the
    /// tree's handler (`Esc`, shortcuts).
    fn files_results_key(&mut self, event: &KeyEvent) -> bool {
        let panel = &mut self.sidebar.files;
        let page = if panel.row_h > 0.0 {
            ((panel.list_rect.h / panel.row_h).floor() as isize - 1).max(1)
        } else {
            10
        };
        match &event.logical_key {
            Key::Named(NamedKey::ArrowUp) if panel.hit_cursor == Some(0) => {
                // Back to the filter field.
                self.prompt = Prompt::SidebarSearch;
            }
            Key::Named(NamedKey::ArrowUp) => panel.move_hit_cursor(-1),
            Key::Named(NamedKey::ArrowDown) => panel.move_hit_cursor(1),
            Key::Named(NamedKey::PageUp) => panel.move_hit_cursor(-page),
            Key::Named(NamedKey::PageDown) => panel.move_hit_cursor(page),
            Key::Named(NamedKey::Home) => panel.move_hit_cursor(isize::MIN / 2),
            Key::Named(NamedKey::End) => panel.move_hit_cursor(isize::MAX / 2),
            Key::Named(NamedKey::Enter) => {
                if let Some(i) = panel.hit_cursor {
                    self.files_hit_click(i);
                }
            }
            _ => return false,
        }
        self.schedule_redraw();
        true
    }

    /// The Files empty state's link, opened off the UI thread.
    pub(super) fn open_shell_integration_docs(&self) {
        let spawned = std::thread::Builder::new()
            .name("open-url".into())
            .spawn(|| {
                if let Err(err) = open::that_detached(SHELL_INTEGRATION_DOCS) {
                    log::warn!("files: cannot open {SHELL_INTEGRATION_DOCS}: {err}");
                }
            });
        if let Err(err) = spawned {
            log::warn!("files: open-url thread failed to start: {err}");
        }
    }
}
