//! The Source Control panel's input (SPEC 17): clicks with `Ctrl`/`Shift`
//! selection, section folding, Refresh, the row and section buttons, the
//! keyboard while the list has it (`Prompt::ScmList`), the operations sent
//! to `scm-worker` (spinner, status line, error toasts) and the Git Output
//! window.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use winit::event::KeyEvent;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;

use super::files_ui::{FileMenu, FileMenuAction};
use super::{App, Prompt};
use crate::files::document;
use crate::git::ChangeKind;
use crate::input::Mods;
use crate::scm::ops::{ScmError, ScmOp};
use crate::scm::output;
use crate::ui::anim::AnimKey;
use crate::ui::confirm_dialog::{self, ConfirmDialog, DialogButton};
use crate::ui::context_menu::{ContextMenu, MenuItem};
use crate::ui::icons::Icon;
use crate::ui::layout::Rect;
use crate::ui::scm::{
    ClickMode, RowKey, ScmRow, ScmRowAction, ScmSection, ScmSectionAction, ScmTarget, file_keys,
    row_of_id, rows,
};
use crate::ui::toast::{ToastAction, ToastKind};
use crate::ui::viewer::{FileView, TabView};
use crate::ui::widgets::ButtonKind;

/// Frame interval of the spinners while an operation runs.
pub(super) const SPINNER_FRAME: Duration = Duration::from_millis(80);

/// Name of the Git Output window (its header and tab title).
const GIT_OUTPUT_TITLE: &str = "Git Output";

/// An operation sent to `scm-worker` that has not answered yet.
#[derive(Debug, Clone)]
pub(super) struct PendingScm {
    id: u64,
    /// «Staging…»: the status line while it runs.
    pub(super) label: &'static str,
    /// «Stage»: the error toast's verb.
    verb: &'static str,
    /// The button that spins meanwhile.
    pub(super) target: ScmTarget,
}

/// Source Control items of a row's context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScmMenuAction {
    Stage,
    Unstage,
    Discard,
    AddToGitignore,
}

/// What answering a Source Control question does.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum ScmConfirm {
    /// Discard these working tree changes (`DiscardAll` for all).
    Discard { op: ScmOp, target: ScmTarget },
}

/// The discard dialog's title, message and warning for `files` changed
/// files of which `untracked` are untracked (`name`: the file when only
/// one), or for everything (`all`).
pub(super) fn discard_texts(
    all: bool,
    files: usize,
    untracked: usize,
    name: Option<&str>,
) -> (String, String, Option<String>) {
    let title = match (all, files, name) {
        (true, _, _) => "Discard all changes?".to_owned(),
        (false, 1, Some(name)) => format!("Discard changes in \u{201c}{name}\u{201d}?"),
        (false, n, _) => format!("Discard changes in {n} files?"),
    };
    let message = "This can't be undone.".to_owned();
    let warning = match (files, untracked) {
        (_, 0) => None,
        (1, 1) => Some("This file is untracked and will be deleted permanently.".to_owned()),
        (_, 1) => Some("1 untracked file will be deleted permanently.".to_owned()),
        (_, n) => Some(format!("{n} untracked files will be deleted permanently.")),
    };
    (title, message, warning)
}

impl App {
    /// The shown rows and their file keys, as the panel draws them.
    fn scm_rows(&self) -> (Vec<ScmRow>, Vec<RowKey>) {
        let Some(changes) = &self.changes else {
            return (Vec::new(), Vec::new());
        };
        let rows = rows(
            &changes.files,
            &self.sidebar.changes_filter,
            &self.sidebar.scm.collapsed,
        );
        let keys = file_keys(&rows, &changes.files);
        (rows, keys)
    }

    /// The key of file row `id`.
    fn scm_key_of(&self, id: u32) -> Option<RowKey> {
        let (index, staged) = row_of_id(id);
        let path = self.changes.as_ref()?.files.get(index)?.path.clone();
        Some(RowKey { path, staged })
    }

    /// What an action on `key` applies to: the whole selection when `key`
    /// is selected, else just `key`.
    fn scm_targets(&self, key: &RowKey) -> Vec<RowKey> {
        let panel = &self.sidebar.scm;
        if panel.is_selected(key) {
            panel.selection.clone()
        } else {
            vec![key.clone()]
        }
    }

    /// The distinct paths of `keys`, in order.
    fn scm_paths(keys: &[RowKey]) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = Vec::new();
        for key in keys {
            let path = PathBuf::from(&key.path);
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
        paths
    }

    /// Sends `op` on the panel's repo to `scm-worker`; `target` spins and
    /// the status line says `label` until it answers.
    fn scm_submit(
        &mut self,
        op: ScmOp,
        label: &'static str,
        verb: &'static str,
        target: ScmTarget,
    ) {
        let Some(repo) = self.changes.as_ref().map(|c| c.repo_root.clone()) else {
            return;
        };
        let id = self.scm_worker.submit(repo, op);
        self.scm_pending.push(PendingScm {
            id,
            label,
            verb,
            target,
        });
        self.schedule_redraw();
    }

    /// Discards `keys` (their unstaged side; staged rows are left alone),
    /// or everything with `all`, after the confirmation when
    /// `source_control.confirm_discard` asks for it.
    fn scm_request_discard(&mut self, keys: &[RowKey], all: bool, target: ScmTarget) {
        let Some(changes) = &self.changes else {
            return;
        };
        let unstaged: Vec<&crate::git::FileChange> = changes
            .files
            .iter()
            .filter(|f| f.unstaged.is_some())
            .filter(|f| all || keys.iter().any(|k| !k.staged && k.path == f.path))
            .collect();
        if unstaged.is_empty() {
            return;
        }
        let untracked = unstaged
            .iter()
            .filter(|f| f.unstaged == Some(ChangeKind::Untracked))
            .count();
        let name = (unstaged.len() == 1).then(|| {
            let path = unstaged[0].path.as_str();
            path.rsplit_once('/').map_or(path, |(_, n)| n).to_owned()
        });
        let count = unstaged.len();
        let op = if all {
            ScmOp::DiscardAll
        } else {
            ScmOp::Discard(unstaged.iter().map(|f| PathBuf::from(&f.path)).collect())
        };
        if !self.settings.config.source_control.confirm_discard {
            self.scm_submit(op, "Discarding\u{2026}", "Discard", target);
            return;
        }
        let (title, message, warning) = discard_texts(all, count, untracked, name.as_deref());
        let label = if all { "Discard All" } else { "Discard" };
        self.prompt = Prompt::ScmConfirm(Box::new(ConfirmDialog {
            title,
            message: Some(message),
            warning,
            buttons: vec![
                DialogButton::new(label, ButtonKind::Danger),
                DialogButton::new("Cancel", ButtonKind::Secondary),
            ],
            cancel: 1,
            dont_ask: Some(false),
            purpose: ScmConfirm::Discard { op, target },
        }));
        self.schedule_redraw();
    }

    /// Writes `value` at `path` of `config.json` (through `settings-worker`).
    fn set_config_value(&mut self, path: &str, value: serde_json::Value) {
        let patch = crate::config::patch::ConfigPatch::Set {
            path: crate::config::patch::parse_path(path),
            value,
        };
        match &self.settings_worker {
            Some(worker) => worker.send(crate::ui::settings::worker::SettingsJob::Patch(patch)),
            None => log::warn!("no config directory; {path} not saved"),
        }
    }

    /// A button of the open Source Control question (`0` confirms).
    pub(super) fn scm_confirm_button(&mut self, button: u8) {
        if button == confirm_dialog::DONT_ASK {
            if let Prompt::ScmConfirm(dialog) = &mut self.prompt {
                dialog.toggle_dont_ask();
            }
            self.schedule_redraw();
            return;
        }
        if button == confirm_dialog::SURFACE {
            return;
        }
        let Prompt::ScmConfirm(dialog) = std::mem::replace(&mut self.prompt, Prompt::None) else {
            return;
        };
        // The list gets the keyboard back.
        self.prompt = Prompt::ScmList;
        self.schedule_redraw();
        if button != 0 {
            return;
        }
        let dont_ask = dialog.dont_ask();
        match dialog.purpose {
            ScmConfirm::Discard { op, target } => {
                if dont_ask {
                    self.set_config_value(
                        "source_control.confirm_discard",
                        serde_json::Value::Bool(false),
                    );
                    self.settings.config.source_control.confirm_discard = false;
                }
                self.scm_submit(op, "Discarding\u{2026}", "Discard", target);
            }
        }
    }

    /// Keys of the open question: `Enter` confirms, `Esc` cancels, `Space`
    /// toggles `Don't ask again`.
    pub(super) fn scm_confirm_key(&mut self, event: &KeyEvent) {
        if event.state != winit::event::ElementState::Pressed {
            return;
        }
        let Prompt::ScmConfirm(dialog) = &self.prompt else {
            return;
        };
        let cancel = dialog.cancel;
        match &event.logical_key {
            Key::Named(NamedKey::Enter) => self.scm_confirm_button(0),
            Key::Named(NamedKey::Escape) => self.scm_confirm_button(cancel),
            Key::Named(NamedKey::Space) => self.scm_confirm_button(confirm_dialog::DONT_ASK),
            _ => {}
        }
    }

    fn scm_stage(&mut self, keys: &[RowKey], target: ScmTarget) {
        let paths = Self::scm_paths(keys);
        if !paths.is_empty() {
            self.scm_submit(ScmOp::Stage(paths), "Staging…", "Stage", target);
        }
    }

    fn scm_unstage(&mut self, keys: &[RowKey], target: ScmTarget) {
        let paths = Self::scm_paths(keys);
        if !paths.is_empty() {
            self.scm_submit(ScmOp::Unstage(paths), "Unstaging…", "Unstage", target);
        }
    }

    /// `UserEvent::ScmDone`: the spinner stops, a failure shows a toast
    /// with «Show Output», and every status and the changes list refresh
    /// now (forced, skipping the cache).
    pub(super) fn on_scm_done(&mut self, id: u64, repo: &Path, result: Result<(), ScmError>) {
        let pending = self
            .scm_pending
            .iter()
            .position(|p| p.id == id)
            .map(|i| self.scm_pending.remove(i));
        if let Err(err) = &result {
            log::debug!("scm operation {id} in {} failed: {err:?}", repo.display());
            let verb = pending.as_ref().map_or("Git operation", |p| p.verb);
            let message = format!("{verb} failed: {err}");
            self.toasts.push_with_action(
                ToastKind::Error,
                message,
                Some(ToastAction::ShowGitOutput),
                Instant::now(),
            );
        }
        self.refresh_all_git_statuses();
        self.schedule_redraw();
    }

    /// A click on a toast's link.
    pub(super) fn toast_action(&mut self, id: u64) {
        let Some(action) = self.toasts.action_of(id) else {
            return;
        };
        self.toasts.dismiss(id);
        match action {
            ToastAction::ShowGitOutput => self.open_git_output(),
        }
        self.schedule_redraw();
    }

    /// A click on file row `id`: selects it (`Ctrl`/`Cmd` toggles, `Shift`
    /// extends) and gives the list the keyboard. A plain click opens its
    /// diff, as in Changes.
    pub(super) fn scm_file_click(&mut self, id: u32) {
        let Some(key) = self.scm_key_of(id) else {
            return;
        };
        let (index, staged) = row_of_id(id);
        let mods = Mods::from_winit(&self.modifiers);
        let toggle = if cfg!(target_os = "macos") {
            mods.super_key()
        } else {
            mods.ctrl()
        };
        let mode = if mods.shift() {
            ClickMode::Range
        } else if toggle {
            ClickMode::Toggle
        } else {
            ClickMode::Single
        };
        let (_, order) = self.scm_rows();
        self.sidebar.scm.click(key, mode, &order);
        self.prompt = Prompt::ScmList;
        if mode == ClickMode::Single {
            self.open_change(index, staged);
        }
        self.schedule_redraw();
    }

    /// A button of a hovered file row (it applies to the selection when the
    /// row is selected).
    pub(super) fn scm_row_action(&mut self, id: u32, action: ScmRowAction) {
        let Some(key) = self.scm_key_of(id) else {
            return;
        };
        match action {
            ScmRowAction::OpenFile => {
                if let Some(root) = self.changes.as_ref().map(|c| c.repo_root.clone()) {
                    self.open_file(root.join(&key.path));
                }
            }
            ScmRowAction::Stage => {
                let targets = self.scm_targets(&key);
                self.scm_stage(&targets, ScmTarget::Row(key, action));
            }
            ScmRowAction::Unstage => {
                let targets = self.scm_targets(&key);
                self.scm_unstage(&targets, ScmTarget::Row(key, action));
            }
            ScmRowAction::Discard => {
                let targets = self.scm_targets(&key);
                self.scm_request_discard(&targets, false, ScmTarget::Row(key, action));
            }
        }
    }

    /// A button of a hovered section header.
    pub(super) fn scm_section_action(&mut self, action: ScmSectionAction) {
        match action {
            ScmSectionAction::Stage => self.scm_submit(
                ScmOp::StageAll,
                "Staging…",
                "Stage All",
                ScmTarget::Section(ScmSection::Changes, action),
            ),
            ScmSectionAction::Unstage => self.scm_submit(
                ScmOp::UnstageAll,
                "Unstaging…",
                "Unstage All",
                ScmTarget::Section(ScmSection::Staged, action),
            ),
            ScmSectionAction::Discard => {
                let target = ScmTarget::Section(ScmSection::Changes, action);
                self.scm_request_discard(&[], true, target);
            }
        }
    }

    /// A click on a section header folds or unfolds it.
    pub(super) fn scm_toggle_section(&mut self, section: ScmSection) {
        self.sidebar.scm.toggle_section(section);
        let (_, order) = self.scm_rows();
        self.sidebar.scm.retain_existing(&order);
        self.schedule_redraw();
    }

    /// «Refresh» of the repo header: statuses and changes, forced.
    pub(super) fn scm_refresh(&mut self) {
        self.refresh_all_git_statuses();
    }

    /// New changes arrived: the selection keeps the rows still listed.
    pub(super) fn scm_changes_arrived(&mut self) {
        let (_, order) = self.scm_rows();
        self.sidebar.scm.retain_existing(&order);
    }

    /// The context menu of file row `id` below `anchor`.
    pub(super) fn open_scm_row_menu(&mut self, id: u32, anchor: Rect) {
        let Some(key) = self.scm_key_of(id) else {
            return;
        };
        let Some(root) = self.changes.as_ref().map(|c| c.repo_root.clone()) else {
            return;
        };
        let (index, staged) = row_of_id(id);
        let mut side = vec![
            if staged {
                MenuItem::new(
                    "Unstage",
                    Some(Icon::Minus),
                    FileMenuAction::Scm(ScmMenuAction::Unstage),
                )
            } else {
                MenuItem::new(
                    "Stage",
                    Some(Icon::Plus),
                    FileMenuAction::Scm(ScmMenuAction::Stage),
                )
            }
            .group(),
        ];
        if !staged {
            side.push(MenuItem::new(
                "Discard Changes",
                Some(Icon::RotateCcw),
                FileMenuAction::Scm(ScmMenuAction::Discard),
            ));
        }
        self.detect_editors(false);
        let editor = format!("Open in {}", self.editor_name());
        let mut items = vec![
            MenuItem::new(
                "Open Changes",
                Some(Icon::GitCompare),
                FileMenuAction::OpenDiff,
            ),
            MenuItem::new("Open File", Some(Icon::FileText), FileMenuAction::Open),
            MenuItem::new(
                editor,
                Some(Icon::ExternalLink),
                FileMenuAction::OpenInEditor,
            ),
        ];
        items.extend(side);
        items.extend([
            MenuItem::new("Copy path", Some(Icon::Copy), FileMenuAction::CopyPath).group(),
            MenuItem::new("Copy relative path", None, FileMenuAction::CopyRelativePath),
            MenuItem::new(
                "Reveal in file manager",
                Some(Icon::FolderOpen),
                FileMenuAction::Reveal,
            )
            .group(),
            MenuItem::new(
                "Add to .gitignore",
                None,
                FileMenuAction::Scm(ScmMenuAction::AddToGitignore),
            ),
        ]);
        let editors = self.open_with_items(false, &mut items);
        self.prompt = Prompt::ContextMenu(Box::new(FileMenu {
            menu: ContextMenu::new(items, anchor),
            path: root.join(&key.path),
            relative: key.path,
            is_dir: false,
            change: Some((index, staged)),
            from_tree: false,
            line: None,
            editors,
            tab: None,
        }));
        self.schedule_redraw();
    }

    /// A Source Control item of a row's context menu: on the selection
    /// when the row is selected.
    pub(super) fn scm_menu_action(&mut self, action: ScmMenuAction, change: Option<(usize, bool)>) {
        let Some((index, staged)) = change else {
            return;
        };
        let Some(path) = self
            .changes
            .as_ref()
            .and_then(|c| c.files.get(index))
            .map(|f| f.path.clone())
        else {
            return;
        };
        let key = RowKey { path, staged };
        let targets = self.scm_targets(&key);
        match action {
            ScmMenuAction::Stage => {
                self.scm_stage(&targets, ScmTarget::Row(key, ScmRowAction::Stage));
            }
            ScmMenuAction::Unstage => {
                self.scm_unstage(&targets, ScmTarget::Row(key, ScmRowAction::Unstage));
            }
            ScmMenuAction::Discard => {
                let target = ScmTarget::Row(key, ScmRowAction::Discard);
                self.scm_request_discard(&targets, false, target);
            }
            ScmMenuAction::AddToGitignore => {
                let paths = Self::scm_paths(&targets);
                self.scm_submit(
                    ScmOp::Ignore(paths),
                    "Updating .gitignore…",
                    "Add to .gitignore",
                    ScmTarget::Panel,
                );
            }
        }
    }

    /// Keys while the list has the keyboard: `↑`/`↓` (with `Shift` to
    /// extend), `PageUp`/`PageDown`, `Home`/`End`, `Enter` opens the
    /// cursor's diff, `Space` stages or unstages it (the selection when it
    /// is selected), `Shift+F10`/menu key opens its menu, `Esc` gives the
    /// keyboard back. Other keys run their shortcut.
    pub(super) fn scm_list_key(&mut self, event: &KeyEvent, event_loop: &ActiveEventLoop) {
        let mods = Mods::from_winit(&self.modifiers);
        let (rows, order) = self.scm_rows();
        let panel = &mut self.sidebar.scm;
        let page = if panel.row_h > 0.0 {
            ((panel.list_rect.h / panel.row_h).floor() as isize - 1).max(1)
        } else {
            10
        };
        let cursor_index = panel.cursor.clone().and_then(|cursor| {
            let index = self
                .changes
                .as_ref()?
                .files
                .iter()
                .position(|f| f.path == cursor.path)?;
            Some((cursor, index))
        });
        let delta = match &event.logical_key {
            Key::Named(NamedKey::ArrowUp) => Some(-1),
            Key::Named(NamedKey::ArrowDown) => Some(1),
            Key::Named(NamedKey::PageUp) => Some(-page),
            Key::Named(NamedKey::PageDown) => Some(page),
            Key::Named(NamedKey::Home) => Some(isize::MIN / 2),
            Key::Named(NamedKey::End) => Some(isize::MAX / 2),
            Key::Named(NamedKey::Enter) => {
                if let Some((cursor, index)) = cursor_index {
                    self.open_change(index, cursor.staged);
                }
                None
            }
            Key::Named(NamedKey::Space) => {
                if let Some((cursor, _)) = cursor_index {
                    let targets = self.scm_targets(&cursor);
                    if cursor.staged {
                        let target = ScmTarget::Row(cursor, ScmRowAction::Unstage);
                        self.scm_unstage(&targets, target);
                    } else {
                        let target = ScmTarget::Row(cursor, ScmRowAction::Stage);
                        self.scm_stage(&targets, target);
                    }
                }
                None
            }
            Key::Named(NamedKey::Delete) => {
                if let Some((cursor, _)) = cursor_index {
                    let targets = self.scm_targets(&cursor);
                    let target = ScmTarget::Row(cursor, ScmRowAction::Discard);
                    self.scm_request_discard(&targets, false, target);
                }
                None
            }
            Key::Named(NamedKey::ContextMenu) | Key::Named(NamedKey::F10)
                if mods.shift()
                    || matches!(event.logical_key, Key::Named(NamedKey::ContextMenu)) =>
            {
                if let Some((cursor, index)) = cursor_index {
                    let id = crate::ui::scm::row_id(index, cursor.staged);
                    if let Some(anchor) = self
                        .ui_state
                        .rect_of(crate::ui::state::WidgetId::ScmFile(id))
                    {
                        self.open_scm_row_menu(id, anchor);
                    }
                }
                return;
            }
            Key::Named(NamedKey::Escape) => {
                self.prompt = Prompt::None;
                None
            }
            _ => {
                let base = event.key_without_modifiers();
                if let Some(action) = self.settings.keymap.lookup(&base, mods) {
                    self.perform(action, event_loop);
                }
                return;
            }
        };
        if let Some(delta) = delta {
            let panel = &mut self.sidebar.scm;
            panel.move_cursor(delta, mods.shift(), &order);
            if let Some(changes) = &self.changes {
                panel.ensure_cursor_visible(&rows, &changes.files);
            }
        }
        self.schedule_redraw();
    }

    /// «Show Git Output»: the log in a read-only window of the mosaic,
    /// scrolled to its end.
    pub(super) fn open_git_output(&mut self) {
        // Already open: it gets the focus.
        if let Some(id) = self
            .tabs
            .tabs()
            .iter()
            .find(|t| t.view.file().is_some_and(|v| v.git_output.is_some()))
            .map(|t| t.id)
        {
            self.focus_pane(id);
            self.schedule_redraw();
            return;
        }
        self.ensure_viewer_tab(false);
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let id = tab.id.0;
        let mut view = FileView::new(
            PathBuf::from(GIT_OUTPUT_TITLE),
            GIT_OUTPUT_TITLE.to_owned(),
            0,
        );
        view.git_output = Some(0);
        let old = std::mem::replace(&mut tab.view, TabView::File(Box::new(view)));
        self.forget_highlights(old);
        self.ui_state.anims.remove(AnimKey::ViewerScroll(id));
        self.viewer_dragging = false;
        self.sync_git_output();
        if let Some(view) = self.active_tab_mut().and_then(|t| t.view.file_mut()) {
            view.scroll_line = view.max_scroll_line();
        }
        self.sync_watch();
        self.schedule_redraw();
    }

    /// Rebuilds open Git Output windows when the log has new entries; one at
    /// the end stays at the end.
    pub(super) fn sync_git_output(&mut self) {
        let last = output::last_seq();
        let stale = self.tabs.tabs().iter().any(|t| {
            t.view
                .file()
                .is_some_and(|v| v.git_output.is_some_and(|s| s != last))
        });
        if !stale {
            return;
        }
        let text = output::render_text(&output::entries(), crate::localtime::cached_offset_secs());
        self.viewer_request += 1;
        let doc_id = self.viewer_request;
        let path = PathBuf::from(GIT_OUTPUT_TITLE);
        let doc = document::from_text(doc_id, &path, text);
        for tab in self.tabs.tabs_mut() {
            let Some(view) = tab.view.file_mut() else {
                continue;
            };
            if view.git_output.is_none_or(|s| s == last) {
                continue;
            }
            let at_end = view.scroll_line + 1.0 >= view.max_scroll_line();
            view.apply_loaded(Ok(doc.clone()));
            view.highlight.reset();
            view.highlight.plain = true;
            view.git_output = Some(last);
            if at_end {
                view.scroll_line = view.max_scroll_line();
            }
        }
        self.schedule_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::discard_texts;

    #[test]
    fn discard_dialog_texts() {
        let (title, message, warning) = discard_texts(false, 1, 0, Some("a.rs"));
        assert_eq!(title, "Discard changes in \u{201c}a.rs\u{201d}?");
        assert_eq!(message, "This can't be undone.");
        assert_eq!(warning, None);

        let (_, _, warning) = discard_texts(false, 1, 1, Some("new.txt"));
        assert_eq!(
            warning.as_deref(),
            Some("This file is untracked and will be deleted permanently.")
        );

        let (title, _, warning) = discard_texts(false, 3, 2, None);
        assert_eq!(title, "Discard changes in 3 files?");
        assert_eq!(
            warning.as_deref(),
            Some("2 untracked files will be deleted permanently.")
        );

        let (title, _, warning) = discard_texts(true, 5, 1, None);
        assert_eq!(title, "Discard all changes?");
        assert_eq!(
            warning.as_deref(),
            Some("1 untracked file will be deleted permanently.")
        );
    }
}
