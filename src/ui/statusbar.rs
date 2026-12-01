//! Bottom status bar: active profile with icon, abbreviated cwd (with full
//! path tooltip), and right-aligned git status block (hidden outside repos).

use std::path::Path;

use winit::window::CursorIcon;

use crate::config::theme::Theme;
use crate::git::GitStatus;
use crate::renderer::Renderer;
use crate::shell::profiles::{Profile, ShellKind};

use super::icons::Icon;
use super::layout::{Align, Padding, Rect, Row, rgba};
use super::primitives::{RectInstance, UiDrawList};
use super::state::{HitRegion, WidgetId};
use super::text::{TextCache, UiFont};

/// Base logical height of the status bar, in logical pixels (scaled by
/// `ui_scale`).
pub const STATUSBAR_HEIGHT_LOGICAL: f32 = 26.0;

/// Physical pixel height of the status bar for effective scale `scale`
/// (`ui_scale * window_scale`).
pub fn height_px(scale: f32) -> f32 {
    (STATUSBAR_HEIGHT_LOGICAL * scale).round().max(20.0)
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

/// Renders the bottom status bar into `out` and appends its tooltip hit
/// regions to `hits`.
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
    let bar = Rect::new(0.0, viewport.h - bar_h, viewport.w, bar_h);
    let border_h = (1.0 * scale).round().max(1.0);

    // Background + 1 px top separator.
    out.push_rect(RectInstance::solid(
        [bar.x, bar.y],
        [bar.w, bar.h],
        rgba(theme.ui.surface, 1.0),
    ));
    out.push_rect(RectInstance::solid(
        [bar.x, bar.y],
        [bar.w, border_h],
        rgba(theme.ui.border, 1.0),
    ));

    let pad_x = (10.0 * scale).round();
    let inner = bar.inset(Padding {
        top: border_h,
        right: pad_x,
        bottom: 0.0,
        left: pad_x,
    });
    let gap = (6.0 * scale).round();
    let mut row = Row::new(inner, gap, Align::Center);

    let font_size = (12.0 * scale).round().max(9.0);
    let mono_size = (11.5 * scale).round().max(9.0);
    let icon_size = (13.0 * scale).round().max(9.0);
    let fg = rgba(theme.foreground, 1.0);
    let muted = rgba(theme.ui.text_muted, 1.0);
    let accent = rgba(theme.ui.accent, 1.0);

    // Left: profile icon + name.
    let mut icon_buf = [0u8; 4];
    let prof_icon_str = profile_icon(profile).codepoint().encode_utf8(&mut icon_buf);
    let shaped_picon = text_cache
        .shape(
            renderer.fonts_mut(),
            prof_icon_str,
            UiFont::Icon,
            icon_size,
            400,
            None,
        )
        .clone();
    let picon_slot = row.next(shaped_picon.width.ceil(), shaped_picon.height);
    renderer.emit_ui_text(
        &shaped_picon,
        [picon_slot.x, picon_slot.y],
        accent,
        bar.clip_array(),
        out,
    );

    let shaped_pname = text_cache
        .shape(
            renderer.fonts_mut(),
            profile_name,
            UiFont::Sans,
            font_size,
            500,
            Some((160.0 * scale).round()),
        )
        .clone();
    let pname_slot = row.next(shaped_pname.width.ceil(), shaped_pname.height);
    renderer.emit_ui_text(
        &shaped_pname,
        [pname_slot.x, pname_slot.y],
        fg,
        bar.clip_array(),
        out,
    );

    // Right: git status block (hidden when `git` is `None`).
    if let Some(git) = git {
        let git_right_edge = inner.right();

        // Diff lines: −M then +N (allocated right-to-left).
        if git.deleted > 0 {
            let txt = format!("−{}", git.deleted);
            let shaped = text_cache
                .shape(
                    renderer.fonts_mut(),
                    &txt,
                    UiFont::Mono,
                    mono_size,
                    500,
                    None,
                )
                .clone();
            let slot = row.next_right(shaped.width.ceil(), shaped.height);
            renderer.emit_ui_text(
                &shaped,
                [slot.x, slot.y],
                rgba(theme.ui.git_deleted, 1.0),
                bar.clip_array(),
                out,
            );
        }
        if git.added > 0 {
            let txt = format!("+{}", git.added);
            let shaped = text_cache
                .shape(
                    renderer.fonts_mut(),
                    &txt,
                    UiFont::Mono,
                    mono_size,
                    500,
                    None,
                )
                .clone();
            let slot = row.next_right(shaped.width.ceil(), shaped.height);
            renderer.emit_ui_text(
                &shaped,
                [slot.x, slot.y],
                rgba(theme.ui.git_added, 1.0),
                bar.clip_array(),
                out,
            );
        }

        // Dirty dot indicator.
        if git.dirty {
            let dot = (6.0 * scale).round().max(4.0);
            let slot = row.next_right(dot, dot);
            out.push_rect(RectInstance {
                pos: [slot.x, slot.y],
                size: [slot.w, slot.h],
                color: rgba(theme.ui.warning, 1.0),
                border_color: [0.0; 4],
                clip: bar.clip_array(),
                radius: [dot * 0.5; 4],
                border_width: 0.0,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
        }

        // Behind / ahead counts.
        if git.behind > 0 {
            let txt = format!("↓{}", git.behind);
            let shaped = text_cache
                .shape(
                    renderer.fonts_mut(),
                    &txt,
                    UiFont::Mono,
                    mono_size,
                    400,
                    None,
                )
                .clone();
            let slot = row.next_right(shaped.width.ceil(), shaped.height);
            renderer.emit_ui_text(&shaped, [slot.x, slot.y], muted, bar.clip_array(), out);
        }
        if git.ahead > 0 {
            let txt = format!("↑{}", git.ahead);
            let shaped = text_cache
                .shape(
                    renderer.fonts_mut(),
                    &txt,
                    UiFont::Mono,
                    mono_size,
                    400,
                    None,
                )
                .clone();
            let slot = row.next_right(shaped.width.ceil(), shaped.height);
            renderer.emit_ui_text(&shaped, [slot.x, slot.y], muted, bar.clip_array(), out);
        }

        // Branch name + branch icon.
        let shaped_branch = text_cache
            .shape(
                renderer.fonts_mut(),
                &git.branch,
                UiFont::Sans,
                font_size,
                500,
                Some((180.0 * scale).round()),
            )
            .clone();
        let b_slot = row.next_right(shaped_branch.width.ceil(), shaped_branch.height);
        renderer.emit_ui_text(
            &shaped_branch,
            [b_slot.x, b_slot.y],
            fg,
            bar.clip_array(),
            out,
        );

        let mut g_buf = [0u8; 4];
        let g_str = Icon::GitBranch.codepoint().encode_utf8(&mut g_buf);
        let shaped_gicon = text_cache
            .shape(
                renderer.fonts_mut(),
                g_str,
                UiFont::Icon,
                icon_size,
                400,
                None,
            )
            .clone();
        let gi_slot = row.next_right(shaped_gicon.width.ceil(), shaped_gicon.height);
        let git_left_edge = gi_slot.x;
        renderer.emit_ui_text(
            &shaped_gicon,
            [gi_slot.x, gi_slot.y],
            accent,
            bar.clip_array(),
            out,
        );

        hits.push(HitRegion {
            id: WidgetId::StatusGit,
            rect: Rect::new(
                git_left_edge - (4.0 * scale).round(),
                bar.y,
                (git_right_edge - git_left_edge + (8.0 * scale).round()).max(0.0),
                bar.h,
            ),
            cursor: CursorIcon::Default,
            tooltip: Some(git_tooltip(git)),
            enabled: false,
        });
    }

    // Middle-left: subtle divider + abbreviated cwd.
    if let Some(cwd_path) = cwd {
        let sep_w = (1.0 * scale).round().max(1.0);
        let sep_h = (12.0 * scale).round();
        let sep_slot = row.next(sep_w, sep_h);
        out.push_rect(RectInstance::solid(
            [sep_slot.x, sep_slot.y],
            [sep_slot.w, sep_slot.h],
            rgba(theme.ui.border, 1.0),
        ));

        let rem = row.remaining_rect();
        if rem.w > 16.0 {
            let approx_chars = ((rem.w / (mono_size * 0.62)).floor() as usize).max(12);
            let abbrev = abbreviate_cwd(cwd_path, home, approx_chars);
            let shaped_cwd = text_cache
                .shape(
                    renderer.fonts_mut(),
                    &abbrev,
                    UiFont::Mono,
                    mono_size,
                    400,
                    Some(rem.w),
                )
                .clone();
            let cy = rem.y + ((rem.h - shaped_cwd.height) * 0.5).floor();
            renderer.emit_ui_text(&shaped_cwd, [rem.x, cy], muted, rem.clip_array(), out);
            hits.push(HitRegion {
                id: WidgetId::StatusCwd,
                rect: Rect::new(rem.x, bar.y, shaped_cwd.width.min(rem.w), bar.h),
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
