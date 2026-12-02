//! Bottom status bar: active profile with icon, abbreviated cwd (with full
//! path tooltip), and right-aligned git status block (hidden outside repos).

#[allow(unused_imports)]
use crate::ui::design::*;
use std::path::Path;

use winit::window::CursorIcon;

use crate::config::theme::Theme;
use crate::git::GitStatus;
use crate::renderer::Renderer;
use crate::shell::profiles::{Profile, ShellKind};

use super::design::{ACTIVITY_DOT, CAPTION, ICON_SM, SPACE, STATUSBAR_H, TypeStyle, WEIGHT_MEDIUM};
use super::icons::Icon;
use super::layout::{Padding, Rect, rgba};
use super::primitives::UiDrawList;
use super::state::{HitRegion, WidgetId};
use super::text::{TextCache, UiFont};
use super::widgets::Painter;

/// Physical pixel height of the status bar for effective scale `scale`
/// (`ui_scale * window_scale`).
pub fn height_px(scale: f32) -> f32 {
    (STATUSBAR_H * scale).round().max(1.0)
}

/// Resolves the icon for the active shell profile.
pub fn profile_icon(profile: Option<&Profile>) -> Icon {
    if let Some(p) = profile {
        if let Some(name) = p.icon.as_deref()
            && let Some(icon) = Icon::from_name(name)
        {
            return icon;
        }
        return match p.kind() {
            ShellKind::Pwsh | ShellKind::PowerShell => Icon::SquareTerminal,
            ShellKind::Bash | ShellKind::Zsh | ShellKind::Fish | ShellKind::Other => Icon::Terminal,
        };
    }
    Icon::Terminal
}

/// Abbreviates `path` for display:
/// 1. Replaces a leading `home` directory with `~`.
/// 2. When longer than `max_chars`, shortens intermediate segments to their
///    first character (e.g. `~/Desktop/dev/xlr8` → `~/D/d/xlr8`), preserving
///    the root/`~` prefix and the final segment.
pub fn abbreviate_cwd(path: &Path, home: Option<&Path>, max_chars: usize) -> String {
    let raw = path.to_string_lossy();
    if raw.is_empty() {
        return String::new();
    }

    // Detect leading home match (case-insensitive on Windows).
    let (prefix, rest) = match home.and_then(|h| strip_home(&raw, &h.to_string_lossy())) {
        Some(tail) => ("~", tail),
        None => ("", raw.as_ref()),
    };

    let sep = if prefix == "~" || !raw.contains('\\') {
        '/'
    } else {
        '\\'
    };

    let mut display = if prefix == "~" {
        if rest.is_empty() {
            "~".to_owned()
        } else {
            let norm = rest.replace('\\', "/");
            format!("~/{}", norm.trim_start_matches('/'))
        }
    } else {
        raw.into_owned()
    };

    if display.chars().count() <= max_chars {
        return display;
    }

    // Split into segments, keeping the first (root / drive / `~`) and last
    // segment intact while collapsing middle segments to their first char.
    let parts: Vec<&str> = display.split(['/', '\\']).collect();
    if parts.len() <= 2 {
        return display;
    }
    let last_idx = parts.len() - 1;
    let mut out = Vec::with_capacity(parts.len());
    for (i, part) in parts.iter().enumerate() {
        if i == 0 || i == last_idx || part.is_empty() {
            out.push((*part).to_owned());
        } else if let Some(first) = part.chars().next() {
            out.push(first.to_string());
        }
    }
    display = out.join(&sep.to_string());
    display
}

fn strip_home<'a>(path: &'a str, home: &str) -> Option<&'a str> {
    let home = home.trim_end_matches(['/', '\\']);
    if home.is_empty() {
        return None;
    }
    let matches = if cfg!(windows) || home.contains('\\') || path.contains('\\') {
        path.len() >= home.len()
            && path.is_char_boundary(home.len())
            && path[..home.len()].eq_ignore_ascii_case(home)
    } else {
        path.starts_with(home)
    };
    if !matches {
        return None;
    }
    let tail = &path[home.len()..];
    if tail.is_empty() {
        Some("")
    } else if tail.starts_with('/') || tail.starts_with('\\') {
        Some(&tail[1..])
    } else {
        None
    }
}

fn git_tooltip(git: &GitStatus) -> String {
    let mut parts = vec![format!("Branch: {}", git.branch)];
    if git.ahead > 0 || git.behind > 0 {
        parts.push(format!("↑{} ↓{}", git.ahead, git.behind));
    }
    if git.dirty {
        parts.push("Uncommitted changes".into());
    }
    if git.added > 0 || git.deleted > 0 {
        parts.push(format!("+{} −{}", git.added, git.deleted));
    }
    parts.join(" · ")
}

/// Renders the status bar: a level 1 surface 24 px high with the profile,
/// the abbreviated cwd and, right-aligned, the git block (branch, ahead /
/// behind, dirty dot, `+N −M`), all in `CAPTION`.
#[allow(clippy::too_many_arguments)]
pub fn render_statusbar(
    profile: Option<&Profile>,
    profile_name: &str,
    cwd: Option<&Path>,
    home: Option<&Path>,
    git: Option<&GitStatus>,
    theme: &Theme,
    viewport: Rect,
    bar_h: f32,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    if bar_h <= 0.0 || viewport.w <= 0.0 {
        return;
    }
    let mut p = Painter::new(renderer, text_cache, out, theme, scale);
    let t = *p.tokens();
    let bar = Rect::new(0.0, viewport.h - bar_h, viewport.w, bar_h);
    let line = p.hairline();
    p.rect(bar, rgba(t.surface, 1.0), None, 0.0, bar);
    p.rect(
        Rect::new(bar.x, bar.y, bar.w, line),
        rgba(t.border, 1.0),
        None,
        0.0,
        bar,
    );

    let pad_x = p.s(SPACE[4]);
    let inner = bar.inset(Padding {
        top: line,
        right: pad_x,
        bottom: 0.0,
        left: pad_x,
    });
    let gap = p.s(SPACE[2]);
    let group_gap = p.s(SPACE[4]);
    let icon_px = p.s(ICON_SM);
    let fg = p.fg(1.0);
    let muted = rgba(t.text_muted, 1.0);
    let mono = TypeStyle {
        font: UiFont::Mono,
        ..CAPTION
    };
    let medium = TypeStyle {
        weight: WEIGHT_MEDIUM,
        ..CAPTION
    };

    // Left: profile icon and name.
    let mut x = inner.x;
    p.icon(
        profile_icon(profile),
        Rect::new(x, inner.y, icon_px, inner.h),
        icon_px,
        rgba(t.accent, 1.0),
        bar,
    );
    x += icon_px + gap;
    let name = p.styled(profile_name, medium, Some(p.s(STATUS_NAME_MAX_W)));
    p.emit_centered_y(&name, x, inner.y, inner.h, fg, bar);
    x += name.width.ceil() + group_gap;

    // Right: the git block, laid out right to left.
    let mut right = inner.right();
    if let Some(git) = git {
        let git_right = right;
        let text_right = |p: &mut Painter, right: &mut f32, text: &str, color: [f32; 4]| {
            let shaped = p.styled(text, mono, None);
            *right -= shaped.width.ceil();
            p.emit_centered_y(&shaped, *right, inner.y, inner.h, color, bar);
            *right -= gap;
        };
        if git.deleted > 0 {
            let color = rgba(t.git_deleted, 1.0);
            text_right(&mut p, &mut right, &format!("−{}", git.deleted), color);
        }
        if git.added > 0 {
            let color = rgba(t.git_added, 1.0);
            text_right(&mut p, &mut right, &format!("+{}", git.added), color);
        }
        if git.dirty {
            let dot = p.s(ACTIVITY_DOT).max(4.0);
            right -= dot;
            p.rect(
                Rect::new(right, inner.y + ((inner.h - dot) * 0.5).floor(), dot, dot),
                rgba(t.warning, 1.0),
                None,
                dot * 0.5,
                bar,
            );
            right -= gap;
        }
        if git.behind > 0 {
            text_right(&mut p, &mut right, &format!("↓{}", git.behind), muted);
        }
        if git.ahead > 0 {
            text_right(&mut p, &mut right, &format!("↑{}", git.ahead), muted);
        }
        let branch = p.styled(&git.branch, medium, Some(p.s(STATUS_BRANCH_MAX_W)));
        right -= branch.width.ceil();
        p.emit_centered_y(&branch, right, inner.y, inner.h, fg, bar);
        right -= gap + icon_px;
        p.icon(
            Icon::GitBranch,
            Rect::new(right, inner.y, icon_px, inner.h),
            icon_px,
            rgba(t.accent, 1.0),
            bar,
        );
        hits.push(HitRegion {
            id: WidgetId::StatusGit,
            rect: Rect::new(
                right - gap,
                bar.y,
                (git_right - right + gap * 2.0).max(0.0),
                bar.h,
            ),
            cursor: CursorIcon::Default,
            tooltip: Some(git_tooltip(git)),
            enabled: false,
        });
        right -= group_gap;
    }

    // Middle: a hairline divider and the abbreviated cwd.
    if let Some(cwd_path) = cwd {
        let div_h = p.s(CAPTION.line_height - SPACE[2]);
        p.rect(
            Rect::new(
                x - group_gap * 0.5,
                inner.y + ((inner.h - div_h) * 0.5).floor(),
                line,
                div_h,
            ),
            rgba(t.border, 1.0),
            None,
            0.0,
            bar,
        );
        let rem_w = (right - x).max(0.0);
        if rem_w > p.s(SPACE[5]) {
            let char_w = (CAPTION.size * scale * 0.62).max(1.0);
            let approx_chars = ((rem_w / char_w).floor() as usize).max(12);
            let abbrev = abbreviate_cwd(cwd_path, home, approx_chars);
            let shaped = p.styled(&abbrev, mono, Some(rem_w));
            let clip = Rect::new(x, bar.y, rem_w, bar.h);
            p.emit_centered_y(&shaped, x, inner.y, inner.h, muted, clip);
            hits.push(HitRegion {
                id: WidgetId::StatusCwd,
                rect: Rect::new(x, bar.y, shaped.width.min(rem_w), bar.h),
                cursor: CursorIcon::Default,
                tooltip: Some(cwd_path.to_string_lossy().into_owned()),
                enabled: false,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn abbreviate_replaces_home_on_unix_and_windows() {
        let unix_home = Path::new("/home/alice");
        assert_eq!(
            abbreviate_cwd(Path::new("/home/alice"), Some(unix_home), 40),
            "~"
        );
        assert_eq!(
            abbreviate_cwd(Path::new("/home/alice/dev/xlr8"), Some(unix_home), 40),
            "~/dev/xlr8"
        );

        let win_home = Path::new(r"C:\Users\Alice");
        assert_eq!(
            abbreviate_cwd(
                Path::new(r"c:\users\alice\Desktop\dev\xlr8"),
                Some(win_home),
                40
            ),
            "~/Desktop/dev/xlr8"
        );
    }

    #[test]
    fn abbreviate_shortens_middle_segments_for_long_paths() {
        let home = Path::new("/home/alice");
        let long = PathBuf::from("/home/alice/workspace/projects/rust/xlr8");
        assert_eq!(abbreviate_cwd(&long, Some(home), 20), "~/w/p/r/xlr8");

        let outside = Path::new(r"D:\Work\Repositories\Terminal\xlr8");
        assert_eq!(abbreviate_cwd(outside, Some(home), 20), r"D:\W\R\T\xlr8");
    }

    #[test]
    fn abbreviate_does_not_match_partial_home_prefix() {
        let home = Path::new("/home/al");
        assert_eq!(
            abbreviate_cwd(Path::new("/home/alice/dev"), Some(home), 40),
            "/home/alice/dev"
        );
    }
}
