//! The «Files» section of the sidebar (SPEC 13): the lazy tree of the active
//! tab's folder, its keyboard navigation and its empty states.
//!
//! The tree model is [`crate::files::tree`]; listing happens in `fs-worker`.
//! This module keeps what the UI needs between frames (expanded folders,
//! flattened rows, the keyboard cursor, scroll) and paints the visible rows
//! only.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use winit::window::CursorIcon;

use crate::config::theme::ResolvedUiTokens;
use crate::files::tree::{DirState, FileTree, FlatRow, GitBadge, NodeId, NodeKind, ROOT};
use crate::ui::design::{
    CAPTION, ICON_SM, LABEL, LABEL_STRONG, RADIUS_MD, ROW_COMPACT_H, SPACE, StateAlpha,
};
use crate::ui::icons::Icon;
use crate::ui::layout::{Rect, rgba};
use crate::ui::state::{HitRegion, UiState, WidgetId};
use crate::ui::widgets::{self, Painter};

use super::file_icons::{FileIcon, file_icon, folder_icon};

/// Where the shell integration is explained (empty state without a cwd).
pub const SHELL_INTEGRATION_DOCS: &str =
    "https://github.com/iangelmanuel/xlr8/blob/main/docs/shell-integration.md";

/// UI state of the Files section.
#[derive(Debug, Default)]
pub struct FilesPanel {
    /// `None`: the active tab has no known folder.
    pub tree: Option<FileTree>,
    pub expanded: HashSet<NodeId>,
    /// Visible rows, recomputed after every expand, collapse or listing.
    pub rows: Vec<FlatRow>,
    /// Keyboard cursor (also the last clicked row).
    pub cursor: Option<NodeId>,
    /// Text of the sidebar search field while Files is the active section.
    pub filter: String,
    pub scroll_y: f32,
    pub max_scroll: f32,
    /// The scrollable rows area of the last frame.
    pub list_rect: Rect,
    /// Row height of the last frame, in physical pixels.
    pub row_h: f32,
    /// Expanded folders, the most recently expanded last (the watcher keeps
    /// the newest ones).
    pub expand_order: Vec<NodeId>,
    /// Folders the watcher covers now: an expanded folder outside it is
    /// relisted when expanded again.
    pub watched: HashSet<NodeId>,
    /// Git badges by relative path (files and their folders), from the
    /// last `ChangesUpdated`; empty outside a repository.
    pub badges: HashMap<String, GitBadge>,
}

/// What a key or click in the tree asks the app to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeCommand {
    /// Nothing more than a redraw (or nothing at all).
    None,
    /// List this folder (`fs-worker`).
    Load(NodeId),
    /// List this already listed folder again (it was not watched).
    Reload(NodeId),
    /// Open this file.
    Open(NodeId),
    /// Open the context menu of this row.
    Menu(NodeId),
}

impl FilesPanel {
    /// Shows `tree` from its top, nothing expanded.
    pub fn set_tree(&mut self, tree: Option<FileTree>) {
        self.tree = tree;
        self.badges.clear();
        self.expanded.clear();
        self.expand_order.clear();
        self.watched.clear();
        self.rows.clear();
        self.cursor = None;
        self.scroll_y = 0.0;
    }

    /// New git badges (`None`: outside a repository).
    pub fn set_badges(&mut self, badges: HashMap<String, GitBadge>) {
        self.badges = badges;
        if let Some(tree) = &mut self.tree {
            tree.apply_badges(&self.badges);
        }
    }

    /// Recomputes the visible rows (and the badges of newly listed rows); a
    /// cursor inside a collapsed folder moves to that folder.
    pub fn refresh_rows(&mut self) {
        if let Some(tree) = &mut self.tree {
            tree.apply_badges(&self.badges);
        }
        let Some(tree) = &self.tree else {
            self.rows.clear();
            self.cursor = None;
            return;
        };
        self.rows = tree.flatten(&self.expanded);
        if let Some(mut node) = self.cursor {
            while !self.rows.iter().any(|r| r.more == 0 && r.node == node) {
                match tree.node(node).and_then(|n| n.parent) {
                    Some(parent) if parent != ROOT => node = parent,
                    _ => {
                        self.cursor = None;
                        return;
                    }
                }
            }
            self.cursor = Some(node);
        }
    }

    fn is_dir(&self, node: NodeId) -> bool {
        matches!(
            self.tree
                .as_ref()
                .and_then(|t| t.node(node))
                .map(|n| &n.kind),
            Some(NodeKind::Dir { .. })
        )
    }

    /// Expands folder `node`; asks for its listing the first time (or after
    /// an error).
    pub fn expand(&mut self, node: NodeId) -> TreeCommand {
        if !self.is_dir(node) {
            return TreeCommand::None;
        }
        self.expanded.insert(node);
        self.expand_order.retain(|&n| n != node);
        self.expand_order.push(node);
        self.refresh_rows();
        let needs_load = matches!(
            self.tree
                .as_ref()
                .and_then(|t| t.node(node))
                .map(|n| &n.kind),
            Some(NodeKind::Dir {
                state: DirState::Unloaded | DirState::Error(_),
                ..
            })
        );
        if needs_load {
            TreeCommand::Load(node)
        } else if !self.watched.contains(&node) {
            TreeCommand::Reload(node)
        } else {
            TreeCommand::None
        }
    }

    pub fn collapse(&mut self, node: NodeId) {
        self.expand_order.retain(|&n| n != node);
        if self.expanded.remove(&node) {
            self.refresh_rows();
        }
    }

    /// A click (or `Enter`) on a row: folders expand or collapse, files
    /// open.
    pub fn activate(&mut self, node: NodeId) -> TreeCommand {
        self.cursor = Some(node);
        if self.is_dir(node) {
            if self.expanded.contains(&node) {
                self.collapse(node);
                TreeCommand::None
            } else {
                self.expand(node)
            }
        } else {
            TreeCommand::Open(node)
        }
    }

    /// Index in `rows` of the cursor.
    pub fn cursor_index(&self) -> Option<usize> {
        let cursor = self.cursor?;
        self.rows
            .iter()
            .position(|r| r.more == 0 && r.node == cursor)
    }

    /// Moves the cursor `delta` rows, skipping «N more» rows; with no
    /// cursor it lands on the first (down) or last (up) row.
    pub fn move_cursor(&mut self, delta: isize) {
        let entries: Vec<NodeId> = self
            .rows
            .iter()
            .filter(|r| r.more == 0)
            .map(|r| r.node)
            .collect();
        if entries.is_empty() {
            return;
        }
        let current = self
            .cursor
            .and_then(|c| entries.iter().position(|&n| n == c));
        let next = match current {
            None if delta >= 0 => 0,
            None => entries.len() - 1,
            Some(i) => i.saturating_add_signed(delta).min(entries.len() - 1),
        };
        self.cursor = Some(entries[next]);
    }

    /// `→`: expands a collapsed folder, enters an expanded one.
    pub fn key_right(&mut self) -> TreeCommand {
        let Some(node) = self.cursor else {
            self.move_cursor(1);
            return TreeCommand::None;
        };
        if !self.is_dir(node) {
            return TreeCommand::None;
        }
        if self.expanded.contains(&node) {
            if let Some(i) = self.cursor_index()
                && let Some(next) = self.rows.get(i + 1)
                && next.more == 0
                && self
                    .tree
                    .as_ref()
                    .and_then(|t| t.node(next.node))
                    .is_some_and(|n| n.parent == Some(node))
            {
                self.cursor = Some(next.node);
            }
            TreeCommand::None
        } else {
            self.expand(node)
        }
    }

    /// `←`: collapses an expanded folder, else goes to the parent.
    pub fn key_left(&mut self) {
        let Some(node) = self.cursor else {
            return;
        };
        if self.expanded.contains(&node) {
            self.collapse(node);
            return;
        }
        let parent = self
            .tree
            .as_ref()
            .and_then(|t| t.node(node))
            .and_then(|n| n.parent);
        if let Some(parent) = parent.filter(|&p| p != ROOT) {
            self.cursor = Some(parent);
        }
    }

    pub fn scroll_by(&mut self, delta_px: f32) -> bool {
        let next = (self.scroll_y + delta_px).clamp(0.0, self.max_scroll);
        if (next - self.scroll_y).abs() < 0.5 {
            return false;
        }
        self.scroll_y = next;
        true
    }

    /// The folders to watch, oldest first: the root, then the expanded
    /// folders in expansion order, keeping the newest [`MAX_WATCHED_DIRS`]
    /// in all.
    pub fn watch_set(&self) -> Vec<(NodeId, std::path::PathBuf)> {
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        let room = crate::files::MAX_WATCHED_DIRS.saturating_sub(1);
        let skip = self.expand_order.len().saturating_sub(room);
        std::iter::once(ROOT)
            .chain(
                self.expand_order
                    .iter()
                    .skip(skip)
                    .copied()
                    .filter(|&n| tree.is_attached(n)),
            )
            .map(|n| (n, tree.path(n)))
            .collect()
    }

    /// Scrolls so the cursor row is inside the list.
    pub fn ensure_cursor_visible(&mut self) {
        let (Some(i), true) = (self.cursor_index(), self.row_h > 0.0) else {
            return;
        };
        let top = i as f32 * self.row_h;
        let bottom = top + self.row_h;
        if top < self.scroll_y {
            self.scroll_y = top;
        } else if bottom > self.scroll_y + self.list_rect.h {
            self.scroll_y = (bottom - self.list_rect.h).max(0.0);
        }
        let max = (self.rows.len() as f32 * self.row_h - self.list_rect.h).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, max);
    }

    /// The repo root to offer with «Go to repo root»: the tree is inside a
    /// repository but not at its root.
    pub fn repo_root_offer(&self) -> Option<&std::path::Path> {
        let tree = self.tree.as_ref()?;
        let repo = tree.repo_root.as_deref()?;
        (tree.root != repo && tree.root.starts_with(repo)).then_some(repo)
    }
}

/// Paints the Files section into `area` (below the sidebar header).
pub(crate) fn render_files(
    p: &mut Painter,
    state: &mut FilesPanel,
    ui_state: &UiState,
    area: Rect,
    focused: bool,
    now: Instant,
    hits: &mut Vec<HitRegion>,
) {
    let t = *p.tokens();
    state.list_rect = Rect::default();
    state.row_h = p.s(ROW_COMPACT_H);
    if area.h <= 0.0 || area.w <= 0.0 {
        return;
    }
    let pad = p.s(SPACE[2]);
    let Some(tree) = &state.tree else {
        let bottom = widgets::empty_state(
            p,
            area,
            Icon::Folder,
            "No folder",
            "The shell did not report its directory",
        );
        let link = p.styled("Set up shell integration", LABEL, Some(area.w - pad * 2.0));
        let link_rect = Rect::new(
            area.x + ((area.w - link.width) * 0.5).floor(),
            bottom + p.s(SPACE[3]),
            link.width,
            p.s(LABEL.line_height),
        );
        let id = WidgetId::FilesDocsLink;
        let alpha = if ui_state.hovered == Some(id) {
            1.0
        } else {
            0.85
        };
        p.emit_centered_y(
            &link,
            link_rect.x,
            link_rect.y,
            link_rect.h,
            rgba(t.accent, alpha),
            area,
        );
        hits.push(HitRegion {
            id,
            rect: link_rect.intersect(area),
            cursor: CursorIcon::Pointer,
            tooltip: Some("docs/shell-integration.md".to_owned()),
            enabled: true,
        });
        return;
    };

    // Section header: the root folder's name and «Go to repo root».
    let header_h = p.s(ROW_COMPACT_H);
    let header = Rect::new(
        area.x + pad,
        area.y,
        (area.w - pad * 2.0).max(0.0),
        header_h,
    );
    let mut name_right = header.right();
    if state.repo_root_offer().is_some() {
        let size = header_h;
        let slot = Rect::new(header.right() - size, header.y, size, size);
        name_right = slot.x - p.s(SPACE[2]);
        let id = WidgetId::FilesRepoRoot;
        if ui_state.hover_t(id, now) > 0.001 {
            let tint = p.fg(StateAlpha::HOVER);
            p.rect(slot, tint, None, p.s(RADIUS_MD), area);
        }
        let fg = if ui_state.hovered == Some(id) {
            p.fg(1.0)
        } else {
            rgba(t.text_muted, 1.0)
        };
        p.icon(Icon::GitBranch, slot, p.s(ICON_SM), fg, area);
        hits.push(HitRegion {
            id,
            rect: slot.intersect(area),
            cursor: CursorIcon::Pointer,
            tooltip: Some("Go to repo root".to_owned()),
            enabled: true,
        });
    }
    let root_name = tree.nodes.first().map_or("", |n| n.name.as_str());
    let name_w = (name_right - header.x - p.s(SPACE[3])).max(0.0);
    if name_w > 8.0 {
        let shaped = p.styled(root_name, LABEL_STRONG, Some(name_w));
        p.emit_centered_y(
            &shaped,
            header.x + p.s(SPACE[3]),
            header.y,
            header.h,
            p.fg(0.86),
            area,
        );
    }

    let list = Rect::new(
        area.x,
        header.bottom() + p.s(SPACE[1]),
        area.w,
        (area.bottom() - header.bottom() - p.s(SPACE[1])).max(0.0),
    );
    state.list_rect = list;

    // Root empty states.
    if let Some(NodeKind::Dir { state: dir, .. }) = tree.node(ROOT).map(|n| &n.kind) {
        match dir {
            DirState::Error(err) => {
                widgets::empty_state(p, list, Icon::Warning, "Cannot read this folder", err);
                return;
            }
            DirState::Loaded if state.rows.is_empty() => {
                widgets::empty_state(
                    p,
                    list,
                    Icon::Folder,
                    "Empty folder",
                    "Nothing to show here",
                );
                return;
            }
            _ => {}
        }
    }

    let row_h = state.row_h;
    state.max_scroll = (state.rows.len() as f32 * row_h - list.h).max(0.0);
    state.scroll_y = state.scroll_y.clamp(0.0, state.max_scroll);
    if row_h <= 0.0 {
        return;
    }
    let first = (state.scroll_y / row_h).floor() as usize;
    let visible = (list.h / row_h).ceil() as usize + 1;
    let indent = p.s(SPACE[4]);
    let icon_px = p.s(ICON_SM);
    let chevron_w = p.s(ICON_SM);
    let gap = p.s(SPACE[2]);
    let row_w = (list.w - pad * 2.0).max(0.0);
    let ansi = p.theme.ansi.to_array();
    let tree = state.tree.as_ref().expect("checked above");
    for (i, row) in state.rows.iter().enumerate().skip(first).take(visible) {
        let rect = Rect::new(
            list.x + pad,
            list.y + i as f32 * row_h - state.scroll_y,
            row_w,
            row_h,
        );
        let clip = rect.intersect(list);
        if clip.is_empty() {
            continue;
        }
        let x0 = rect.x + p.s(SPACE[2]) + f32::from(row.depth) * indent;
        if row.more > 0 {
            let text = format!("{} more — filter to find", row.more);
            let shaped = p.styled(&text, CAPTION, Some((rect.right() - x0).max(0.0)));
            p.emit_centered_y(
                &shaped,
                x0 + chevron_w + gap,
                rect.y,
                rect.h,
                rgba(t.text_muted, 1.0),
                clip,
            );
            continue;
        }
        let Some(node) = tree.node(row.node) else {
            continue;
        };
        let id = WidgetId::FileRow(row.node);
        let selected = state.cursor == Some(row.node);
        if selected && focused {
            p.rect(rect, rgba(t.accent_soft, 1.0), None, p.s(RADIUS_MD), list);
        } else if selected {
            let tint = p.fg(StateAlpha::SELECTED);
            p.rect(rect, tint, None, p.s(RADIUS_MD), list);
        } else {
            let hover = ui_state.hover_t(id, now);
            if hover > 0.001 {
                let tint = p.fg(StateAlpha::HOVER * hover);
                p.rect(rect, tint, None, p.s(RADIUS_MD), list);
            }
        }

        let (icon, tooltip, name_color) = match &node.kind {
            NodeKind::Dir { state: dir, .. } => {
                let expanded = state.expanded.contains(&row.node);
                let chevron = if expanded {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                };
                let slot = Rect::new(x0, rect.y, chevron_w, rect.h);
                p.icon(chevron, slot, icon_px, rgba(t.text_muted, 1.0), clip);
                match dir {
                    DirState::Error(err) => {
                        (folder_icon(expanded), Some(err.clone()), rgba(t.error, 1.0))
                    }
                    _ => (folder_icon(expanded), None, p.fg(0.9)),
                }
            }
            NodeKind::File { .. } => (file_icon(&node.name), None, p.fg(0.9)),
            NodeKind::Symlink { target_is_dir } => {
                let icon = if *target_is_dir {
                    folder_icon(false)
                } else {
                    file_icon(&node.name)
                };
                (icon, Some("Symbolic link".to_owned()), p.fg(0.7))
            }
        };
        let FileIcon { icon, ansi: color } = icon;
        let icon_color = color.map_or(t.text_muted, |i| ansi[usize::from(i) & 15]);
        let icon_slot = Rect::new(x0 + chevron_w + gap * 0.5, rect.y, icon_px, rect.h);
        p.icon(icon, icon_slot, icon_px, rgba(icon_color, 1.0), clip);
        let name_x = icon_slot.right() + gap;
        let mut name_right = rect.right() - p.s(SPACE[2]);
        if let Some(badge) = node.git {
            let color = rgba(badge_color(&t, badge), 1.0);
            if matches!(node.kind, NodeKind::Dir { .. }) {
                // A folder: a dot in the color of its most severe change.
                let dot = p.s(SPACE[2]).max(4.0);
                let slot = Rect::new(
                    name_right - dot - p.s(SPACE[1]),
                    rect.y + ((rect.h - dot) * 0.5).floor(),
                    dot,
                    dot,
                );
                p.rect(slot, color, None, dot * 0.5, clip);
                name_right = slot.x - gap;
            } else {
                let letter = p.styled(badge.letter(), LABEL_STRONG, None);
                let x = name_right - letter.width;
                p.emit_centered_y(&letter, x, rect.y, rect.h, color, clip);
                name_right = x - gap;
            }
        }
        let name_w = (name_right - name_x).max(0.0);
        if name_w > 4.0 {
            let shaped = p.styled(&node.name, LABEL, Some(name_w));
            p.emit_centered_y(&shaped, name_x, rect.y, rect.h, name_color, clip);
        }
        hits.push(HitRegion {
            id,
            rect: clip,
            cursor: CursorIcon::Pointer,
            tooltip,
            enabled: true,
        });
    }
}

/// Badge colors: `M` warning, `A` git_added, `D` git_deleted, `U` error,
/// `?` text_muted, `R` accent.
pub fn badge_color(t: &ResolvedUiTokens, badge: GitBadge) -> crate::config::theme::Rgb {
    match badge {
        GitBadge::Modified => t.warning,
        GitBadge::Added => t.git_added,
        GitBadge::Deleted => t.git_deleted,
        GitBadge::Conflict => t.error,
        GitBadge::Untracked => t.text_muted,
        GitBadge::Renamed => t.accent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tree::{DirEntryInfo, EntryKind};
    use std::path::{Path, PathBuf};

    fn entry(name: &str, dir: bool) -> DirEntryInfo {
        DirEntryInfo {
            name: name.to_owned(),
            kind: if dir {
                EntryKind::Dir
            } else {
                EntryKind::File { size: 0 }
            },
        }
    }

    /// `/r` with `a/` (holding `x.rs`), `b/` and `c.txt`, all listed.
    fn panel() -> FilesPanel {
        let mut tree = FileTree::new(PathBuf::from("/r"), None, 1);
        tree.begin_load(ROOT);
        tree.apply_listing(
            ROOT,
            Ok(vec![
                entry("a", true),
                entry("b", true),
                entry("c.txt", false),
            ]),
            0,
        );
        let mut panel = FilesPanel::default();
        panel.set_tree(Some(tree));
        panel.refresh_rows();
        panel
    }

    fn id(panel: &FilesPanel, path: &str) -> NodeId {
        panel
            .tree
            .as_ref()
            .and_then(|t| t.find(&Path::new("/r").join(path)))
            .expect(path)
    }

    #[test]
    fn arrows_walk_the_rows() {
        let mut p = panel();
        p.move_cursor(1);
        assert_eq!(p.cursor, Some(id(&p, "a")));
        p.move_cursor(5);
        assert_eq!(p.cursor, Some(id(&p, "c.txt")));
        p.move_cursor(-1);
        assert_eq!(p.cursor, Some(id(&p, "b")));
    }

    #[test]
    fn right_expands_then_enters_and_left_collapses_then_climbs() {
        let mut p = panel();
        let a = id(&p, "a");
        p.cursor = Some(a);
        assert_eq!(p.key_right(), TreeCommand::Load(a));
        // The listing arrives.
        let tree = p.tree.as_mut().unwrap();
        tree.begin_load(a);
        tree.apply_listing(a, Ok(vec![entry("x.rs", false)]), 0);
        p.refresh_rows();
        assert_eq!(p.key_right(), TreeCommand::None);
        let x = id(&p, "a/x.rs");
        assert_eq!(p.cursor, Some(x));
        // A file: `←` goes to its folder, then collapses it.
        p.key_left();
        assert_eq!(p.cursor, Some(a));
        p.key_left();
        assert!(!p.expanded.contains(&a));
        assert_eq!(p.rows.len(), 3);
        // A top-level row has no parent row to climb to.
        p.key_left();
        assert_eq!(p.cursor, Some(a));
    }

    #[test]
    fn activate_toggles_folders_and_opens_files() {
        let mut p = panel();
        let b = id(&p, "b");
        assert_eq!(p.activate(b), TreeCommand::Load(b));
        assert!(p.expanded.contains(&b));
        assert_eq!(p.activate(b), TreeCommand::None);
        assert!(!p.expanded.contains(&b));
        let c = id(&p, "c.txt");
        assert_eq!(p.activate(c), TreeCommand::Open(c));
    }

    #[test]
    fn collapsing_moves_a_hidden_cursor_to_its_folder() {
        let mut p = panel();
        let a = id(&p, "a");
        p.expand(a);
        let tree = p.tree.as_mut().unwrap();
        tree.begin_load(a);
        tree.apply_listing(a, Ok(vec![entry("x.rs", false)]), 0);
        p.refresh_rows();
        p.cursor = Some(id(&p, "a/x.rs"));
        p.collapse(a);
        assert_eq!(p.cursor, Some(a));
    }

    #[test]
    fn repo_root_is_offered_only_below_it() {
        let mut p = FilesPanel::default();
        p.set_tree(Some(FileTree::new(
            PathBuf::from("/repo/src"),
            Some(PathBuf::from("/repo")),
            1,
        )));
        assert_eq!(p.repo_root_offer(), Some(Path::new("/repo")));
        p.set_tree(Some(FileTree::new(
            PathBuf::from("/repo"),
            Some(PathBuf::from("/repo")),
            2,
        )));
        assert_eq!(p.repo_root_offer(), None);
        p.set_tree(Some(FileTree::new(PathBuf::from("/other"), None, 3)));
        assert_eq!(p.repo_root_offer(), None);
    }
}
