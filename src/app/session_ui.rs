//! The app side of the saved session (SPEC 14): the UI thread describes the
//! window, the layout and the tabs as a small [`SessionMeta`] and sends it
//! to the `session-store` thread when something may have changed. It never
//! serializes nor writes.

use std::time::{Duration, Instant};

use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Fullscreen, WindowAttributes};

use super::App;
use crate::event::TabId;
use crate::restore::model::{
    self, ExpandedDirs, LayoutSnapshot, MAX_EXPANDED_PER_ROOT, SessionFile, ViewSnapshot,
    WindowSnapshot,
};
use crate::restore::prelude::Prelude;
use crate::restore::store::{BlockMeta, SessionMeta, StoreLimits, StoreRequest, TabMeta};
use crate::restore::window::{MonitorInfo, place};
use crate::session::{Launch, TermSession};
use crate::shell::detect::RealSystem;
use crate::shell::profiles::{Profile, resolve_saved};
use crate::shell::record::{AbsLine, CommandRecord};
use crate::tabs::Tab;
use crate::ui::viewer::TabView;

/// The grid line of `abs` when `lines_to_history` lines entered the
/// history (negative in the scrollback).
pub(super) fn grid_line(abs: AbsLine, lines_to_history: u64) -> alacritty_terminal::index::Line {
    let line = abs.0 as i64 - lines_to_history as i64;
    alacritty_terminal::index::Line(line.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
}

/// Most frequent metadata update: dragging the window or typing sends one
/// every 250 ms at most.
const META_THROTTLE: Duration = Duration::from_millis(250);

/// What a restored tab keeps from the saved session until its shell is
/// running (it is spawned on `tab-spawn`).
pub(super) struct PendingRestore {
    /// Position in the saved order.
    pub order: usize,
    pub key: String,
    pub custom_title: Option<String>,
    pub osc_title: Option<String>,
}

/// A saved tab ready to spawn.
pub(super) struct RestoreTab {
    pub profile: Profile,
    pub launch: Launch,
    pub pending: PendingRestore,
}

impl App {
    /// Something the session saves may have changed (a tab, a title, the
    /// window, the sidebar…); the metadata is rebuilt and sent soon.
    pub(super) fn mark_session_dirty(&mut self) {
        if self.session_store.is_some() {
            self.session_meta_dirty = true;
        }
    }

    /// Sends the metadata if it is dirty and the throttle allows it;
    /// otherwise returns when to try again.
    pub(super) fn flush_session_meta(&mut self, now: Instant) -> Option<Instant> {
        if !self.session_meta_dirty {
            return None;
        }
        if let Some(sent) = self.session_meta_sent_at {
            let due = sent + META_THROTTLE;
            if now < due {
                return Some(due);
            }
        }
        // No window or tabs yet (startup): wait for them.
        let meta = self.session_meta()?;
        let store = self.session_store.as_ref()?;
        store.send(StoreRequest::Meta(Box::new(meta)));
        self.session_meta_dirty = false;
        self.session_meta_sent_at = Some(now);
        None
    }

    /// Tells the store that `tab` is gone (its `.ansi` goes at the next save).
    pub(super) fn session_tab_closed(&mut self, tab: crate::event::TabId) {
        if let Some(store) = &self.session_store {
            store.send(StoreRequest::TabClosed { tab });
        }
        self.mark_session_dirty();
    }

    /// The saved window's monitor, position, size, maximized and full
    /// screen state applied to `attrs`.
    pub(super) fn restored_window_attrs(
        &self,
        event_loop: &ActiveEventLoop,
        mut attrs: WindowAttributes,
    ) -> WindowAttributes {
        let Some(saved) = self.restored_session.as_ref().map(|f| &f.window) else {
            return attrs;
        };
        let monitors: Vec<_> = event_loop.available_monitors().collect();
        let infos: Vec<MonitorInfo> = monitors
            .iter()
            .map(|m| MonitorInfo {
                name: m.name(),
                position: (m.position().x, m.position().y),
                size: (m.size().width, m.size().height),
                scale_factor: m.scale_factor(),
            })
            .collect();
        let primary = event_loop
            .primary_monitor()
            .and_then(|p| monitors.iter().position(|m| *m == p));
        let placement = place(saved, &infos, primary);
        if let Some((w, h)) = placement.size {
            attrs = attrs.with_inner_size(PhysicalSize::new(w, h));
        }
        if let Some((x, y)) = placement.position {
            attrs = attrs.with_position(PhysicalPosition::new(x, y));
        }
        if saved.maximized {
            attrs = attrs.with_maximized(true);
        }
        if saved.fullscreen {
            attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        attrs
    }

    /// The saved tabs, in order, with their profiles resolved (the default
    /// one, with a warning, when it no longer exists) and their shells set
    /// to start in their saved folder (the profile's when it is gone).
    pub(super) fn restore_plan(
        &self,
        file: &SessionFile,
        warnings: &mut Vec<String>,
    ) -> Vec<RestoreTab> {
        let session_dir = self.data_dir.as_ref().map(|d| d.join("session"));
        let names: Vec<&str> = file.tabs.iter().map(|t| t.profile.as_str()).collect();
        let profiles = resolve_saved(&names, &self.settings.config);
        let mut missing = Vec::new();
        let plan = file
            .tabs
            .iter()
            .zip(profiles)
            .enumerate()
            .map(|(order, (saved, profile))| {
                let profile = profile.unwrap_or_else(|| {
                    if !missing.contains(&saved.profile) {
                        missing.push(saved.profile.clone());
                    }
                    self.default_profile()
                });
                let mut note = None;
                let start_dir = match &saved.cwd {
                    Some(cwd) if cwd.is_dir() => Some(cwd.clone()),
                    Some(cwd) => {
                        log::info!(
                            "session: {} no longer exists; tab starts in the profile's folder",
                            cwd.display()
                        );
                        let dir = profile.start_dir(&RealSystem);
                        note = Some(format!(
                            "folder not found, started in {}",
                            dir.as_deref().map_or_else(
                                || "the home folder".to_owned(),
                                |d| d.display().to_string()
                            )
                        ));
                        dir
                    }
                    None => profile.start_dir(&RealSystem),
                };
                let mut launch = self.launch_in(&profile, start_dir);
                launch.prelude = Some(Prelude {
                    ansi: session_dir
                        .as_deref()
                        .filter(|_| saved.output_lines > 0)
                        .and_then(|dir| saved.ansi_file(dir)),
                    blocks: saved.blocks.clone(),
                    clean_shutdown: file.clean_shutdown,
                    saved_at: file.saved_at,
                    note,
                });
                let key = if model::is_valid_key(&saved.key) {
                    saved.key.to_ascii_lowercase()
                } else {
                    model::new_key()
                };
                RestoreTab {
                    profile,
                    launch,
                    pending: PendingRestore {
                        order,
                        key,
                        custom_title: saved.custom_title.clone(),
                        osc_title: saved.osc_title.clone(),
                    },
                }
            })
            .collect();
        for name in missing {
            warnings.push(format!(
                "Profile \"{name}\" no longer exists; its tabs were restored with the default profile."
            ));
        }
        plan
    }

    /// Spawns a restored tab on `tab-spawn`; it is placed in its saved
    /// position when ready, without becoming active.
    pub(super) fn spawn_restored(&mut self, restore: RestoreTab) {
        let id = self.tabs.allocate_id();
        self.pending_restore.insert(id, restore.pending);
        TermSession::spawn_async(
            id,
            restore.profile,
            restore.launch,
            self.current_term_size(),
            self.proxy.clone(),
            self.settings.config.clone(),
        );
    }

    /// Gives `tab` what it had in the saved session.
    pub(super) fn apply_restore(&mut self, tab: &mut Tab, pending: &PendingRestore) {
        tab.key.clone_from(&pending.key);
        tab.custom_title.clone_from(&pending.custom_title);
        tab.osc_title.clone_from(&pending.osc_title);
        self.restore_order.insert(tab.id, pending.order);
    }

    /// The saved state of `id` if it is a restored tab still spawning.
    pub(super) fn take_pending_restore(&mut self, id: TabId) -> Option<PendingRestore> {
        self.pending_restore.remove(&id)
    }

    /// A restored tab finished spawning: it goes after the restored tabs
    /// that come before it, and the active tab stays.
    pub(super) fn place_restored_tab(&mut self, mut tab: Tab, pending: &PendingRestore) {
        self.apply_restore(&mut tab, pending);
        let index = self
            .tabs
            .tabs()
            .iter()
            .filter(|t| {
                self.restore_order
                    .get(&t.id)
                    .is_some_and(|&order| order < pending.order)
            })
            .count();
        self.tabs.insert_at(index, tab);
        self.mark_session_dirty();
    }

    /// A restored tab could not start.
    pub(super) fn restored_tab_failed(&mut self, id: TabId) {
        self.pending_restore.remove(&id);
    }

    fn session_meta(&self) -> Option<SessionMeta> {
        let window = self.window.as_ref()?;
        if self.tabs.is_empty() {
            return None;
        }
        let size = window.inner_size();
        let window = WindowSnapshot {
            monitor: window.current_monitor().and_then(|m| m.name()),
            position: window.outer_position().ok().map(|p| (p.x, p.y)),
            size: (size.width, size.height),
            scale_factor: window.scale_factor(),
            maximized: window.is_maximized(),
            fullscreen: window.fullscreen().is_some(),
        };
        let tabs = self.tabs.tabs().iter().map(tab_meta).collect();
        let session = &self.settings.config.session;
        Some(SessionMeta {
            window,
            layout: self.layout_snapshot(),
            active_tab: self.tabs.active_index().unwrap_or(0),
            tabs,
            limits: StoreLimits {
                max_lines_per_tab: session.max_lines_per_tab as usize,
                max_save_delay: Duration::from_secs(session.max_save_delay_secs.into()),
            },
        })
    }

    fn layout_snapshot(&self) -> LayoutSnapshot {
        let files = &self.sidebar.files;
        let expanded = files
            .tree
            .as_ref()
            .map(|tree| {
                let mut dirs: Vec<String> = files
                    .expand_order
                    .iter()
                    .filter(|id| files.expanded.contains(id))
                    .filter_map(|&id| {
                        let path = tree.path(id);
                        let rel = path.strip_prefix(&tree.root).ok()?;
                        let parts: Vec<_> = rel
                            .components()
                            .map(|c| c.as_os_str().to_string_lossy())
                            .collect();
                        (!parts.is_empty()).then(|| parts.join("/"))
                    })
                    .collect();
                // The most recently expanded are kept.
                let skip = dirs.len().saturating_sub(MAX_EXPANDED_PER_ROOT);
                dirs.drain(..skip);
                ExpandedDirs {
                    root: tree.root.clone(),
                    dirs,
                }
            })
            .filter(|e| !e.dirs.is_empty())
            .into_iter()
            .collect();
        LayoutSnapshot {
            sidebar_open: self.sidebar_open,
            sidebar_width: self.sidebar_width_logical,
            sidebar_section: self.sidebar.section,
            expanded,
        }
    }
}

fn tab_meta(tab: &crate::tabs::Tab) -> TabMeta {
    let view = match &tab.view {
        TabView::Terminal => None,
        TabView::File(view) => Some(ViewSnapshot::File {
            path: view.path.clone(),
            top_line: view.scroll_line.max(0.0) as u32,
        }),
        TabView::Diff(view) => Some(ViewSnapshot::Diff {
            path: view.path.clone(),
            mode: view.mode,
            top_row: view.scroll_row.max(0.0) as u32,
        }),
    };
    let blocks = {
        let log = tab
            .session
            .command_log()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        log.records()
            .iter()
            .filter(|r| !log.is_evicted(r.lines.prompt))
            .map(block_meta)
            .collect()
    };
    TabMeta {
        tab: tab.id,
        key: tab.key.clone(),
        profile: tab.profile.name.clone(),
        custom_title: tab.custom_title.clone(),
        osc_title: tab.osc_title.clone(),
        cwd: tab.cwd.clone(),
        view,
        blocks,
    }
}

fn block_meta(record: &CommandRecord) -> BlockMeta {
    BlockMeta {
        command: record.command.clone(),
        cwd: record.cwd.clone(),
        started_at: record.started_at,
        finished_at: record.finished_at,
        duration_ms: record.duration.map(|d| d.as_millis() as u64),
        exit_code: record.exit_code,
        state: record.state,
        prompt: record.lines.prompt,
        output: record.lines.output,
        end: record.lines.end,
    }
}
