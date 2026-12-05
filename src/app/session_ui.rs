//! The app side of the saved session (SPEC 14): the UI thread describes the
//! window, the layout and the tabs as a small [`SessionMeta`] and sends it
//! to the `session-store` thread when something may have changed. It never
//! serializes nor writes.

use std::time::{Duration, Instant};

use super::App;
use crate::restore::model::{
    ExpandedDirs, LayoutSnapshot, MAX_EXPANDED_PER_ROOT, ViewSnapshot, WindowSnapshot,
};
use crate::restore::store::{BlockMeta, SessionMeta, StoreLimits, StoreRequest, TabMeta};
use crate::shell::record::CommandRecord;
use crate::ui::viewer::TabView;

/// Most frequent metadata update: dragging the window or typing sends one
/// every 250 ms at most.
const META_THROTTLE: Duration = Duration::from_millis(250);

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
