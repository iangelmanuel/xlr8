//! The Source Control panel's input (SPEC 17): clicks with `Ctrl`/`Shift`
//! selection, section folding, Refresh and the keyboard while the list has
//! it (`Prompt::ScmList`).

use winit::event::KeyEvent;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;

use super::{App, Prompt};
use crate::input::Mods;
use crate::ui::scm::{ClickMode, RowKey, ScmRow, ScmSection, file_keys, row_of_id, rows};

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

    /// A click on file row `id`: selects it (`Ctrl`/`Cmd` toggles, `Shift`
    /// extends) and gives the list the keyboard. A plain click opens its
    /// diff, as in Changes.
    pub(super) fn scm_file_click(&mut self, id: u32) {
        let (index, staged) = row_of_id(id);
        let Some(path) = self
            .changes
            .as_ref()
            .and_then(|c| c.files.get(index))
            .map(|f| f.path.clone())
        else {
            return;
        };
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
        self.sidebar
            .scm
            .click(RowKey { path, staged }, mode, &order);
        self.prompt = Prompt::ScmList;
        if mode == ClickMode::Single {
            self.open_change(index, staged);
        }
        self.schedule_redraw();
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

    /// Keys while the list has the keyboard: `↑`/`↓` (with `Shift` to
    /// extend), `PageUp`/`PageDown`, `Home`/`End`, `Enter` opens the
    /// cursor's diff, `Esc` gives the keyboard back. Other keys run their
    /// shortcut.
    pub(super) fn scm_list_key(&mut self, event: &KeyEvent, event_loop: &ActiveEventLoop) {
        let mods = Mods::from_winit(&self.modifiers);
        let (rows, order) = self.scm_rows();
        let panel = &mut self.sidebar.scm;
        let page = if panel.row_h > 0.0 {
            ((panel.list_rect.h / panel.row_h).floor() as isize - 1).max(1)
        } else {
            10
        };
        let delta = match &event.logical_key {
            Key::Named(NamedKey::ArrowUp) => Some(-1),
            Key::Named(NamedKey::ArrowDown) => Some(1),
            Key::Named(NamedKey::PageUp) => Some(-page),
            Key::Named(NamedKey::PageDown) => Some(page),
            Key::Named(NamedKey::Home) => Some(isize::MIN / 2),
            Key::Named(NamedKey::End) => Some(isize::MAX / 2),
            Key::Named(NamedKey::Enter) => {
                if let Some(cursor) = panel.cursor.clone()
                    && let Some(index) = self
                        .changes
                        .as_ref()
                        .and_then(|c| c.files.iter().position(|f| f.path == cursor.path))
                {
                    self.open_change(index, cursor.staged);
                }
                None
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
}
