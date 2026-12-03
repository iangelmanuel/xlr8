//! The «Changes» section of the sidebar (SPEC 13): the files changed
//! against HEAD in the repo of the active tab, grouped in Staged and
//! Unstaged with their `+N −M`.

use std::time::Instant;

use winit::window::CursorIcon;

use crate::files::tree::GitBadge;
use crate::git::{FileChange, RepoChanges};
use crate::ui::design::{
    CAPTION, ICON_SM, LABEL, LABEL_STRONG, RADIUS_MD, ROW_COMPACT_H, SPACE, StateAlpha,
};
use crate::ui::icons::Icon;
use crate::ui::layout::{Rect, rgba};
use crate::ui::state::{HitRegion, UiState, WidgetId};
use crate::ui::widgets::{self, Painter};

use super::panel::badge_color;

/// Scroll and layout of the Changes section between frames.
#[derive(Debug, Default)]
pub struct ChangesPanel {
    pub scroll_y: f32,
    pub max_scroll: f32,
    pub list_rect: Rect,
    pub row_h: f32,
}

impl ChangesPanel {
    pub fn scroll_by(&mut self, delta_px: f32) -> bool {
        let next = (self.scroll_y + delta_px).clamp(0.0, self.max_scroll);
        if (next - self.scroll_y).abs() < 0.5 {
            return false;
        }
        self.scroll_y = next;
        true
    }
}

/// What the section knows about the repository.
#[derive(Debug, Clone, Copy)]
pub enum ChangesView<'a> {
    /// No answer from git yet.
    Unknown,
    NotRepo,
    Repo(&'a RepoChanges),
}

/// One row of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeListRow {
    Header {
        staged: bool,
        count: usize,
    },
    /// `index` into `RepoChanges::files`; `staged` says which side.
    File {
        index: usize,
        staged: bool,
    },
}

/// Identifier of a file row in [`WidgetId::ChangeRow`].
pub fn row_id(index: usize, staged: bool) -> u32 {
    u32::try_from(index * 2 + usize::from(staged)).unwrap_or(u32::MAX)
}

/// `(index, staged)` of a [`row_id`].
pub fn row_of_id(id: u32) -> (usize, bool) {
    ((id / 2) as usize, id % 2 == 1)
}

/// The rows to show: «Staged» then «Unstaged» (untracked and conflicts
/// included), each with the files whose path contains `filter` (case
/// ignored). A file changed on both sides shows in both groups.
pub fn change_rows(files: &[FileChange], filter: &str) -> Vec<ChangeListRow> {
    let needle = filter.trim().to_lowercase();
    let keep = |f: &FileChange| needle.is_empty() || f.path.to_lowercase().contains(&needle);
    let mut rows = Vec::new();
    for staged in [true, false] {
        let files: Vec<usize> = files
            .iter()
            .enumerate()
            .filter(|(_, f)| keep(f))
            .filter(|(_, f)| {
                if staged {
                    f.staged.is_some()
                } else {
                    f.unstaged.is_some()
                }
            })
            .map(|(i, _)| i)
            .collect();
        if files.is_empty() {
            continue;
        }
        rows.push(ChangeListRow::Header {
            staged,
            count: files.len(),
        });
        rows.extend(
            files
                .into_iter()
                .map(|index| ChangeListRow::File { index, staged }),
        );
    }
    rows
}

/// «N files · +A −D»: distinct files, and the lines of both sides.
pub fn totals(files: &[FileChange]) -> (usize, u32, u32) {
    let (mut added, mut deleted) = (0u32, 0u32);
    for f in files {
        for (a, d) in [f.staged_stat, f.unstaged_stat].into_iter().flatten() {
            added = added.saturating_add(a);
            deleted = deleted.saturating_add(d);
        }
    }
    (files.len(), added, deleted)
}

/// `+N −M` of one side; zero parts are left out (`+3` for a new file).
pub fn stat_label(stat: Option<(u32, u32)>) -> (Option<String>, Option<String>) {
    match stat {
        Some((a, d)) => (
            (a > 0).then(|| format!("+{a}")),
            (d > 0).then(|| format!("\u{2212}{d}")),
        ),
        None => (None, None),
    }
}

/// Paints the Changes section into `area` (below the sidebar header).
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_changes(
    p: &mut Painter,
    state: &mut ChangesPanel,
    view: ChangesView<'_>,
    filter: &str,
    ui_state: &UiState,
    area: Rect,
    now: Instant,
    hits: &mut Vec<HitRegion>,
) {
    let t = *p.tokens();
    state.list_rect = Rect::default();
    state.row_h = p.s(ROW_COMPACT_H);
    if area.h <= 0.0 || area.w <= 0.0 {
        return;
    }
    let changes = match view {
        ChangesView::Unknown => return,
        ChangesView::NotRepo => {
            widgets::empty_state(
                p,
                area,
                Icon::GitBranch,
                "Not a git repository",
                "Changes show up in a folder under git",
            );
            return;
        }
        ChangesView::Repo(changes) => changes,
    };
    if changes.files.is_empty() {
        widgets::empty_state(
            p,
            area,
            Icon::Success,
            "Working tree clean",
            "Nothing changed since the last commit",
        );
        return;
    }

    // Totals: «N files · +A −D».
    let pad = p.s(SPACE[2]);
    let header = Rect::new(
        area.x + pad + p.s(SPACE[3]),
        area.y,
        (area.w - pad * 2.0 - p.s(SPACE[3])).max(0.0),
        p.s(ROW_COMPACT_H),
    );
    let (count, added, deleted) = totals(&changes.files);
    let noun = if count == 1 { "file" } else { "files" };
    let mut x = header.x;
    for (text, color) in [
        (format!("{count} {noun} · "), rgba(t.text_muted, 1.0)),
        (format!("+{added} "), rgba(t.git_added, 1.0)),
        (format!("\u{2212}{deleted}"), rgba(t.git_deleted, 1.0)),
    ] {
        let shaped = p.styled(&text, CAPTION, None);
        p.emit_centered_y(&shaped, x, header.y, header.h, color, area);
        x += shaped.width;
    }

    let list = Rect::new(
        area.x,
        header.bottom() + p.s(SPACE[1]),
        area.w,
        (area.bottom() - header.bottom() - p.s(SPACE[1])).max(0.0),
    );
    state.list_rect = list;
    let rows = change_rows(&changes.files, filter);
    if rows.is_empty() {
        widgets::empty_state(
            p,
            list,
            Icon::Search,
            "No match",
            "No changed path contains this text",
        );
        return;
    }
    let row_h = state.row_h;
    state.max_scroll = (rows.len() as f32 * row_h - list.h).max(0.0);
    state.scroll_y = state.scroll_y.clamp(0.0, state.max_scroll);
    let first = (state.scroll_y / row_h).floor() as usize;
    let visible = (list.h / row_h).ceil() as usize + 1;
    let row_w = (list.w - pad * 2.0).max(0.0);
    let gap = p.s(SPACE[2]);
    let badge_w = p.s(ICON_SM);
    for (i, row) in rows.iter().enumerate().skip(first).take(visible) {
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
        let inner_x = rect.x + p.s(SPACE[3]);
        let (index, staged) = match *row {
            ChangeListRow::Header { staged, count } => {
                let title = if staged { "STAGED" } else { "UNSTAGED" };
                let shaped = p.styled(&format!("{title} · {count}"), CAPTION, None);
                p.emit_centered_y(
                    &shaped,
                    inner_x,
                    rect.y,
                    rect.h,
                    rgba(t.text_muted, 1.0),
                    clip,
                );
                continue;
            }
            ChangeListRow::File { index, staged } => (index, staged),
        };
        let Some(file) = changes.files.get(index) else {
            continue;
        };
        let id = WidgetId::ChangeRow(row_id(index, staged));
        let hover = ui_state.hover_t(id, now);
        if hover > 0.001 {
            let tint = p.fg(StateAlpha::HOVER * hover);
            p.rect(rect, tint, None, p.s(RADIUS_MD), list);
        }
        let (kind, stat) = if staged {
            (file.staged, file.staged_stat)
        } else {
            (file.unstaged, file.unstaged_stat)
        };
        if let Some(kind) = kind {
            let badge = GitBadge::of(kind);
            let letter = p.styled(badge.letter(), LABEL_STRONG, None);
            let lx = inner_x + ((badge_w - letter.width) * 0.5).floor();
            p.emit_centered_y(
                &letter,
                lx,
                rect.y,
                rect.h,
                rgba(badge_color(&t, badge), 1.0),
                clip,
            );
        }
        // `+N −M` on the right.
        let mut right = rect.right() - p.s(SPACE[3]);
        let (plus, minus) = stat_label(stat);
        for (text, color) in [(minus, t.git_deleted), (plus, t.git_added)] {
            if let Some(text) = text {
                let shaped = p.styled(&text, CAPTION, None);
                right -= shaped.width;
                p.emit_centered_y(&shaped, right, rect.y, rect.h, rgba(color, 1.0), clip);
                right -= p.s(SPACE[1]);
            }
        }
        // Name, then its folder in CAPTION.
        let (dir, name) = file
            .path
            .rsplit_once('/')
            .map_or(("", file.path.as_str()), |(d, n)| (d, n));
        let name_x = inner_x + badge_w + gap;
        let avail = (right - gap - name_x).max(0.0);
        if avail > 4.0 {
            let shaped = p.styled(name, LABEL, Some(avail));
            p.emit_centered_y(&shaped, name_x, rect.y, rect.h, p.fg(0.9), clip);
            let dir_x = name_x + shaped.width + gap;
            let dir_w = right - gap - dir_x;
            let dir_text = match &file.old_path {
                Some(old) if staged => format!("{old} \u{2192}"),
                _ => dir.to_owned(),
            };
            if dir_w > p.s(SPACE[5]) && !dir_text.is_empty() {
                let shaped = p.styled(&dir_text, CAPTION, Some(dir_w));
                p.emit_centered_y(
                    &shaped,
                    dir_x,
                    rect.y,
                    rect.h,
                    rgba(t.text_muted, 1.0),
                    clip,
                );
            }
        }
        hits.push(HitRegion {
            id,
            rect: clip,
            cursor: CursorIcon::Pointer,
            tooltip: Some(file.path.clone()),
            enabled: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::ChangeKind;

    fn change(path: &str, staged: Option<ChangeKind>, unstaged: Option<ChangeKind>) -> FileChange {
        FileChange {
            path: path.to_owned(),
            old_path: None,
            staged,
            unstaged,
            staged_stat: staged.map(|_| (2, 1)),
            unstaged_stat: unstaged.map(|_| (5, 0)),
        }
    }

    #[test]
    fn rows_group_staged_then_unstaged_and_repeat_files_with_both() {
        use ChangeKind::*;
        let files = [
            change("src/a.rs", Some(Modified), Some(Modified)),
            change("b.rs", None, Some(Untracked)),
            change("c.rs", Some(Added), None),
        ];
        assert_eq!(
            change_rows(&files, ""),
            [
                ChangeListRow::Header {
                    staged: true,
                    count: 2
                },
                ChangeListRow::File {
                    index: 0,
                    staged: true
                },
                ChangeListRow::File {
                    index: 2,
                    staged: true
                },
                ChangeListRow::Header {
                    staged: false,
                    count: 2
                },
                ChangeListRow::File {
                    index: 0,
                    staged: false
                },
                ChangeListRow::File {
                    index: 1,
                    staged: false
                },
            ]
        );
        // The filter keeps paths containing it; an empty group disappears.
        assert_eq!(
            change_rows(&files, "SRC/"),
            [
                ChangeListRow::Header {
                    staged: true,
                    count: 1
                },
                ChangeListRow::File {
                    index: 0,
                    staged: true
                },
                ChangeListRow::Header {
                    staged: false,
                    count: 1
                },
                ChangeListRow::File {
                    index: 0,
                    staged: false
                },
            ]
        );
        assert_eq!(
            change_rows(&files, "b.rs"),
            [
                ChangeListRow::Header {
                    staged: false,
                    count: 1
                },
                ChangeListRow::File {
                    index: 1,
                    staged: false
                },
            ]
        );
    }

    #[test]
    fn totals_count_files_once_and_lines_of_both_sides() {
        use ChangeKind::*;
        let mut binary = change("logo.png", Some(Added), None);
        binary.staged_stat = None;
        let files = [
            change("a.rs", Some(Modified), Some(Modified)),
            change("b.rs", None, Some(Untracked)),
            binary,
        ];
        assert_eq!(totals(&files), (3, 2 + 5 + 5, 1));
    }

    #[test]
    fn stat_labels_drop_zero_parts() {
        assert_eq!(
            stat_label(Some((3, 2))),
            (Some("+3".to_owned()), Some("\u{2212}2".to_owned()))
        );
        assert_eq!(stat_label(Some((4, 0))), (Some("+4".to_owned()), None));
        assert_eq!(stat_label(None), (None, None));
    }

    #[test]
    fn row_ids_round_trip() {
        for (index, staged) in [(0, false), (0, true), (41, true), (7, false)] {
            assert_eq!(row_of_id(row_id(index, staged)), (index, staged));
        }
    }
}
