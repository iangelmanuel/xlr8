//! GPU rendering for command block cards, sticky headers, truncation banners,
//! and hover/selection action controls (SPEC 08).

use std::collections::VecDeque;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use alacritty_terminal::Term;
use alacritty_terminal::event::EventListener;
use winit::window::CursorIcon;

use crate::config::theme::{Rgb, Theme};
use crate::renderer::{Highlights, ProjectedRow, Renderer};
use crate::shell::record::{CommandRecord, CommandState};
use crate::ui::icons::Icon;
use crate::ui::layout::{Align, Padding, Rect, Row, rgba};
use crate::ui::primitives::{RectInstance, UiDrawList};
use crate::ui::state::{HitRegion, WidgetId};
use crate::ui::statusbar::abbreviate_cwd;
use crate::ui::text::{TextCache, UiFont};

use super::{BlockId, BlockLayoutEntry, BlockMetrics, BlockViewport};

const CARD_MARGIN_X_LOGICAL: f32 = 10.0;
const CARD_PAD_X_LOGICAL: f32 = 10.0;
const CARD_RADIUS_LOGICAL: f32 = 6.0;

/// Inputs needed to render the block viewport for one frame.
#[allow(dead_code)]
pub struct BlocksRenderContext<'a> {
    pub area: Rect,
    pub records: &'a VecDeque<CommandRecord>,
    pub lines_to_history: u64,
    pub running_elapsed: Option<Duration>,
    pub home: Option<&'a Path>,
    pub highlights: &'a Highlights,
    pub metrics: BlockMetrics,
    pub scale: f32,
    pub theme: &'a Theme,
    pub hovered: Option<WidgetId>,
    pub copied_widget: Option<WidgetId>,
}

/// Formats `time` as `HH:MM:SS`.
#[allow(dead_code)]
pub fn format_time_hhmmss(time: SystemTime) -> String {
    let secs = time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) % 86_400;
    let h = secs / 3_600;
    let m = (secs % 3_600) / 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

/// Formats a command duration compactly (`12ms`, `1.4s`, `2m 05s`).
#[allow(dead_code)]
pub fn format_duration(d: Duration) -> String {
    let ms = d.as_millis();
    if ms < 1_000 {
        format!("{ms}ms")
    } else if d.as_secs() < 60 {
        format!("{:.1}s", d.as_secs_f64())
    } else {
        let total_s = d.as_secs();
        let mins = total_s / 60;
        let secs = total_s % 60;
        format!("{mins}m {secs:02}s")
    }
}

/// Returns `(badge_text, badge_rgb)` for a command's state and exit code.
#[allow(dead_code)]
pub fn exit_badge(state: CommandState, exit_code: Option<i32>, theme: &Theme) -> (String, Rgb) {
    match state {
        CommandState::Succeeded => (format!("{}", exit_code.unwrap_or(0)), theme.ui.success),
        CommandState::Failed => (format!("{}", exit_code.unwrap_or(1)), theme.ui.error),
        CommandState::Interrupted => (format!("{}", exit_code.unwrap_or(130)), theme.ui.warning),
        CommandState::Running => ("…".to_owned(), theme.ui.warning),
    }
}

/// Whether the action controls for `block_id` should be shown (hovered on the
/// header/buttons or currently selected).
#[allow(dead_code)]
pub fn actions_visible(
    block_id: u64,
    selected: Option<BlockId>,
    hovered: Option<WidgetId>,
) -> bool {
    if selected == Some(BlockId(block_id)) {
        return true;
    }
    matches!(
        hovered,
        Some(
            WidgetId::BlockHeader(id)
                | WidgetId::BlockCopyCmd(id)
                | WidgetId::BlockCopyOut(id)
                | WidgetId::BlockRerun(id)
                | WidgetId::BlockToggleCollapse(id)
        ) if id == block_id
    )
}

/// Horizontal X offset where projected terminal output cells begin inside the
/// block viewport (physical pixels). Shared with pointer hit-testing.
#[allow(dead_code)]
pub fn block_output_x(area: Rect, scale: f32) -> f32 {
    area.x + (CARD_MARGIN_X_LOGICAL * scale).round() + (CARD_PAD_X_LOGICAL * scale).round()
}

/// Renders all visible blocks, their projected terminal rows, optional sticky
/// header, and virtual scrollbar into `out`, appending hit regions to `hits`.
#[allow(dead_code)]
pub fn render_blocks<T: EventListener>(
    viewport: &BlockViewport,
    term: &Term<T>,
    ctx: &BlocksRenderContext<'_>,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    let area = ctx.area;
    if area.is_empty() {
        return;
    }

    let clip = area.clip_array();
    let margin_x = (CARD_MARGIN_X_LOGICAL * ctx.scale).round();
    let pad_x = (CARD_PAD_X_LOGICAL * ctx.scale).round();
    let radius = (CARD_RADIUS_LOGICAL * ctx.scale).round();
    let border_w = (1.0 * ctx.scale).round().max(1.0);
    let card_x = area.x + margin_x;
    let card_w = (area.w - 2.0 * margin_x).max(0.0);
    let output_x = card_x + pad_x;

    let visible = viewport.visible_range(area.h);
    let mut projected_rows: Vec<ProjectedRow> = Vec::new();

    // Pass 1: block cards, headers, truncation banners, and collect projected rows.
    for idx in visible.clone() {
        let entry = &viewport.entries[idx];
        let card_y = area.y + (entry.y_start - viewport.scroll_y);
        let card_rect = Rect::new(card_x, card_y, card_w, entry.height);
        let is_selected = viewport.selected == Some(entry.id);

        // Card container rectangle.
        let mut card = RectInstance::solid(
            [card_rect.x, card_rect.y],
            [card_rect.w, card_rect.h],
            rgba(ctx.theme.ui.surface, 0.72),
        );
        card.radius = [radius; 4];
        card.border_width = if is_selected {
            (1.5 * ctx.scale).round().max(1.5)
        } else {
            border_w
        };
        card.border_color = if is_selected {
            rgba(ctx.theme.ui.accent, 0.95)
        } else {
            rgba(ctx.theme.ui.border, 0.85)
        };
        card.clip = clip;
        out.push_rect(card);

        if entry.id != BlockId::BANNER
            && let Some(rec) = find_record(ctx.records, entry.id.0)
        {
            let header_rect = Rect::new(card_rect.x, card_rect.y, card_rect.w, entry.header_height);
            render_block_header(
                rec,
                entry,
                viewport,
                header_rect,
                clip,
                false,
                ctx,
                renderer,
                text_cache,
                out,
                hits,
            );
        }

        // Truncation banner if scrollback evicted part/all of this block.
        if entry.truncated {
            let banner_y = card_rect.y
                + entry.header_height
                + if entry.header_height > 0.0 {
                    ctx.metrics.padding_top_px
                } else {
                    0.0
                };
            let banner_rect = Rect::new(
                card_rect.x + pad_x,
                banner_y,
                (card_rect.w - 2.0 * pad_x).max(0.0),
                ctx.metrics.truncation_banner_px,
            );
            render_truncation_banner(banner_rect, clip, ctx, renderer, text_cache, out);
        }

        // Collect visible projected rows for this block.
        let body_clip = area.intersect(card_rect).clip_array();
        for (abs_line, screen_y) in
            viewport.visible_rows_for_block(entry, area.y, area.h, ctx.metrics)
        {
            projected_rows.push(ProjectedRow {
                abs_line,
                x_px: output_x,
                y_px: screen_y,
                clip: body_clip,
            });
        }
    }

    // Pass 2: projected terminal cells on top of card backgrounds.
    if !projected_rows.is_empty() {
        out.finish_layer();
        renderer.emit_projected_rows(
            term,
            &projected_rows,
            ctx.lines_to_history,
            ctx.highlights,
            out,
        );
    }

    // Pass 3: sticky header on top of scrolled output for a tall active block.
    if let Some(sticky_idx) = viewport.sticky_block(area.h) {
        let entry = &viewport.entries[sticky_idx];
        if let Some(rec) = find_record(ctx.records, entry.id.0) {
            out.finish_layer();
            let sticky_rect = Rect::new(card_x, area.y, card_w, entry.header_height);
            render_block_header(
                rec,
                entry,
                viewport,
                sticky_rect,
                clip,
                true,
                ctx,
                renderer,
                text_cache,
                out,
                hits,
            );
        }
    }

    // Pass 4: subtle virtual scrollbar when content overflows the viewport.
    if viewport.total_height > area.h + 1.0 {
        let bar_w = (4.0 * ctx.scale).round().max(3.0);
        let pad_v = (4.0 * ctx.scale).round();
        let track_h = (area.h - 2.0 * pad_v).max(1.0);
        let thumb_h = (track_h * (area.h / viewport.total_height))
            .max((24.0 * ctx.scale).round())
            .min(track_h);
        let max_s = viewport.max_scroll(area.h).max(1.0);
        let frac = (viewport.scroll_y / max_s).clamp(0.0, 1.0);
        let thumb_y = area.y + pad_v + frac * (track_h - thumb_h);
        let mut thumb = RectInstance::solid(
            [area.right() - bar_w - (2.0 * ctx.scale).round(), thumb_y],
            [bar_w, thumb_h],
            rgba(ctx.theme.ui.border, 0.85),
        );
        thumb.radius = [bar_w * 0.5; 4];
        out.push_rect(thumb);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_block_header(
    rec: &CommandRecord,
    entry: &BlockLayoutEntry,
    viewport: &BlockViewport,
    rect: Rect,
    clip: [f32; 4],
    is_sticky: bool,
    ctx: &BlocksRenderContext<'_>,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    let radius = (CARD_RADIUS_LOGICAL * ctx.scale).round();
    let pad_x = (CARD_PAD_X_LOGICAL * ctx.scale).round();
    let border_h = (1.0 * ctx.scale).round().max(1.0);
    let is_selected = viewport.selected == Some(entry.id);

    // Header surface background.
    let bg_rgb = if is_sticky {
        ctx.theme.ui.surface_elevated
    } else {
        ctx.theme.ui.surface
    };
    let mut bg = RectInstance::solid([rect.x, rect.y], [rect.w, rect.h], rgba(bg_rgb, 0.96));
    bg.radius = if is_sticky {
        [0.0, 0.0, radius, radius]
    } else {
        [radius, radius, 0.0, 0.0]
    };
    if is_sticky {
        bg.border_width = border_h;
        bg.border_color = if is_selected {
            rgba(ctx.theme.ui.accent, 0.95)
        } else {
            rgba(ctx.theme.ui.border, 0.95)
        };
    }
    bg.clip = clip;
    out.push_rect(bg);

    // Subtle divider below header when block has body content.
    if !is_sticky && (entry.visible_line_count > 0 || entry.truncated) {
        let mut sep = RectInstance::solid(
            [rect.x + border_h, rect.bottom() - border_h],
            [(rect.w - 2.0 * border_h).max(0.0), border_h],
            rgba(ctx.theme.ui.border, 0.5),
        );
        sep.clip = clip;
        out.push_rect(sep);
    }

    // Register header click region (before buttons so buttons win hit-testing).
    let visible_header = rect.intersect(ctx.area);
    if !visible_header.is_empty() {
        hits.push(HitRegion {
            id: WidgetId::BlockHeader(rec.id),
            rect: visible_header,
            cursor: CursorIcon::Pointer,
            tooltip: None,
            enabled: true,
        });
    }

    let meta_h = (rect.h * 0.44).round();
    let cmd_h = (rect.h - meta_h).max(14.0);
    let meta_rect = Rect::new(
        rect.x + pad_x,
        rect.y + (2.0 * ctx.scale).round(),
        (rect.w - 2.0 * pad_x).max(0.0),
        meta_h,
    );
    let cmd_rect = Rect::new(
        rect.x + pad_x,
        rect.y + meta_h,
        (rect.w - 2.0 * pad_x).max(0.0),
        cmd_h,
    );

    let meta_font = (11.0 * ctx.scale).round().max(8.5);
    let cmd_font = (12.5 * ctx.scale).round().max(9.5);
    let icon_size = (12.0 * ctx.scale).round().max(9.0);
    let gap = (6.0 * ctx.scale).round();

    // --- Row 1: metadata (left: cwd + git branch; right: exit badge + duration + time + actions) ---
    let mut meta_row = Row::new(meta_rect, gap, Align::Center);

    // Right side first (allocated right-to-left) so left side never overlaps it.
    let show_actions = actions_visible(rec.id, viewport.selected, ctx.hovered);
    if show_actions {
        let collapsed = viewport.is_collapsed(entry.id);
        let buttons = [
            (
                WidgetId::BlockToggleCollapse(rec.id),
                if collapsed {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                },
                if collapsed {
                    "Expand output"
                } else {
                    "Collapse output"
                },
            ),
            (
                WidgetId::BlockRerun(rec.id),
                Icon::ArrowUp,
                "Re-run command",
            ),
            (WidgetId::BlockCopyOut(rec.id), Icon::File, "Copy output"),
            (WidgetId::BlockCopyCmd(rec.id), Icon::Copy, "Copy command"),
        ];
        let btn_size = (20.0 * ctx.scale).round().min(meta_rect.h).max(16.0);
        for (wid, icon, tip) in buttons {
            let slot = meta_row.next_right(btn_size, btn_size);
            let is_hov = ctx.hovered == Some(wid);
            let is_copied = ctx.copied_widget == Some(wid);
            if is_hov || is_copied {
                let mut pill = RectInstance::solid(
                    [slot.x, slot.y],
                    [slot.w, slot.h],
                    rgba(
                        if is_copied {
                            ctx.theme.ui.success
                        } else {
                            ctx.theme.ui.accent
                        },
                        0.18,
                    ),
                );
                pill.radius = [(4.0 * ctx.scale).round(); 4];
                pill.clip = clip;
                out.push_rect(pill);
            }
            let draw_icon = if is_copied { Icon::Check } else { icon };
            let mut ibuf = [0u8; 4];
            let istr = draw_icon.codepoint().encode_utf8(&mut ibuf);
            let shaped = text_cache
                .shape(
                    renderer.fonts_mut(),
                    istr,
                    UiFont::Icon,
                    icon_size,
                    400,
                    None,
                )
                .clone();
            let ix = slot.x + (slot.w - shaped.width) * 0.5;
            let iy = slot.y + (slot.h - shaped.height) * 0.5;
            let color = if is_copied {
                rgba(ctx.theme.ui.success, 1.0)
            } else if is_hov {
                rgba(ctx.theme.foreground, 1.0)
            } else {
                rgba(ctx.theme.ui.text_muted, 1.0)
            };
            renderer.emit_ui_text(&shaped, [ix, iy], color, clip, out);

            let hit_rect = slot.intersect(ctx.area);
            if !hit_rect.is_empty() {
                hits.push(HitRegion {
                    id: wid,
                    rect: hit_rect,
                    cursor: CursorIcon::Pointer,
                    tooltip: Some(tip.to_owned()),
                    enabled: true,
                });
            }
        }
    }

    // Exit code badge.
    let (badge_txt, badge_rgb) = exit_badge(rec.state, rec.exit_code, ctx.theme);
    let shaped_badge = text_cache
        .shape(
            renderer.fonts_mut(),
            &badge_txt,
            UiFont::Mono,
            meta_font,
            600,
            None,
        )
        .clone();
    let badge_pad_x = (5.0 * ctx.scale).round();
    let badge_w = shaped_badge.width.ceil() + 2.0 * badge_pad_x;
    let badge_h = (16.0 * ctx.scale).round().min(meta_rect.h).max(13.0);
    let badge_slot = meta_row.next_right(badge_w, badge_h);
    let mut badge_bg = RectInstance::solid(
        [badge_slot.x, badge_slot.y],
        [badge_slot.w, badge_slot.h],
        rgba(badge_rgb, 0.18),
    );
    badge_bg.radius = [(4.0 * ctx.scale).round(); 4];
    badge_bg.clip = clip;
    out.push_rect(badge_bg);
    renderer.emit_ui_text(
        &shaped_badge,
        [
            badge_slot.x + badge_pad_x,
            badge_slot.y + (badge_slot.h - shaped_badge.height) * 0.5,
        ],
        rgba(badge_rgb, 1.0),
        clip,
        out,
    );

    // Duration (finished or live elapsed).
    let dur = rec.duration.or(if rec.state == CommandState::Running {
        ctx.running_elapsed
    } else {
        None
    });
    if let Some(d) = dur {
        let dtxt = format_duration(d);
        let shaped = text_cache
            .shape(
                renderer.fonts_mut(),
                &dtxt,
                UiFont::Mono,
                meta_font,
                400,
                None,
            )
            .clone();
        let slot = meta_row.next_right(shaped.width.ceil(), shaped.height);
        renderer.emit_ui_text(
            &shaped,
            [slot.x, slot.y],
            rgba(ctx.theme.ui.text_muted, 0.9),
            clip,
            out,
        );
    }

    // Start timestamp (HH:MM:SS).
    let ts = format_time_hhmmss(rec.started_at);
    let shaped_ts = text_cache
        .shape(
            renderer.fonts_mut(),
            &ts,
            UiFont::Mono,
            meta_font,
            400,
            None,
        )
        .clone();
    let ts_slot = meta_row.next_right(shaped_ts.width.ceil(), shaped_ts.height);
    renderer.emit_ui_text(
        &shaped_ts,
        [ts_slot.x, ts_slot.y],
        rgba(ctx.theme.ui.text_muted, 0.75),
        clip,
        out,
    );

    // Left: abbreviated CWD + git branch snapshot.
    if let Some(cwd) = rec.cwd.as_deref() {
        let cwd_text = abbreviate_cwd(cwd, ctx.home, 38);
        if !cwd_text.is_empty() {
            let shaped = text_cache
                .shape(
                    renderer.fonts_mut(),
                    &cwd_text,
                    UiFont::Mono,
                    meta_font,
                    500,
                    Some((meta_row.remaining_rect().w * 0.65).max(40.0)),
                )
                .clone();
            let slot = meta_row.next(shaped.width.ceil(), shaped.height);
            renderer.emit_ui_text(
                &shaped,
                [slot.x, slot.y],
                rgba(ctx.theme.ui.text_muted, 1.0),
                clip,
                out,
            );
        }
    }

    if let Some(branch) = viewport.git_branch(entry.id)
        && !branch.is_empty()
        && meta_row.remaining_rect().w > 40.0
    {
        let mut gbuf = [0u8; 4];
        let gstr = Icon::GitBranch.codepoint().encode_utf8(&mut gbuf);
        let shaped_g = text_cache
            .shape(
                renderer.fonts_mut(),
                gstr,
                UiFont::Icon,
                (11.0 * ctx.scale).round().max(8.5),
                400,
                None,
            )
            .clone();
        let gslot = meta_row.next(shaped_g.width.ceil(), shaped_g.height);
        renderer.emit_ui_text(
            &shaped_g,
            [gslot.x, gslot.y],
            rgba(ctx.theme.ui.accent, 0.85),
            clip,
            out,
        );

        let shaped_b = text_cache
            .shape(
                renderer.fonts_mut(),
                branch,
                UiFont::Mono,
                meta_font,
                400,
                Some(meta_row.remaining_rect().w.max(24.0)),
            )
            .clone();
        let bslot = meta_row.next(shaped_b.width.ceil(), shaped_b.height);
        renderer.emit_ui_text(
            &shaped_b,
            [bslot.x, bslot.y],
            rgba(ctx.theme.ui.accent, 0.85),
            clip,
            out,
        );
    }

    // --- Row 2: command text (or muted placeholder if command text was empty) ---
    let (cmd_display, cmd_color) = match rec.command.as_deref().map(str::trim) {
        Some(cmd) if !cmd.is_empty() => {
            let single_line = cmd.replace('\n', " ↵ ");
            (single_line, rgba(ctx.theme.foreground, 1.0))
        }
        _ => ("(command)".to_owned(), rgba(ctx.theme.ui.text_muted, 0.75)),
    };
    let shaped_cmd = text_cache
        .shape(
            renderer.fonts_mut(),
            &cmd_display,
            UiFont::Mono,
            cmd_font,
            600,
            Some(cmd_rect.w),
        )
        .clone();
    let cy = cmd_rect.y + ((cmd_rect.h - shaped_cmd.height) * 0.5).max(0.0);
    renderer.emit_ui_text(&shaped_cmd, [cmd_rect.x, cy], cmd_color, clip, out);
}

fn render_truncation_banner(
    rect: Rect,
    clip: [f32; 4],
    ctx: &BlocksRenderContext<'_>,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
) {
    if rect.is_empty() {
        return;
    }
    let mut bg = RectInstance::solid(
        [rect.x, rect.y],
        [rect.w, rect.h],
        rgba(ctx.theme.ui.warning, 0.12),
    );
    bg.radius = [(4.0 * ctx.scale).round(); 4];
    bg.clip = clip;
    out.push_rect(bg);

    let inner = rect.inset(Padding::xy((8.0 * ctx.scale).round(), 0.0));
    let mut row = Row::new(inner, (6.0 * ctx.scale).round(), Align::Center);
    let icon_size = (12.0 * ctx.scale).round().max(9.0);
    let font_size = (11.0 * ctx.scale).round().max(8.5);

    let mut ibuf = [0u8; 4];
    let istr = Icon::Warning.codepoint().encode_utf8(&mut ibuf);
    let shaped_i = text_cache
        .shape(
            renderer.fonts_mut(),
            istr,
            UiFont::Icon,
            icon_size,
            400,
            None,
        )
        .clone();
    let islot = row.next(shaped_i.width.ceil(), shaped_i.height);
    renderer.emit_ui_text(
        &shaped_i,
        [islot.x, islot.y],
        rgba(ctx.theme.ui.warning, 1.0),
        clip,
        out,
    );

    let msg = "Output truncated (evicted from scrollback)";
    let shaped_m = text_cache
        .shape(
            renderer.fonts_mut(),
            msg,
            UiFont::Sans,
            font_size,
            500,
            Some(row.remaining_rect().w.max(40.0)),
        )
        .clone();
    let mslot = row.next(shaped_m.width.ceil(), shaped_m.height);
    renderer.emit_ui_text(
        &shaped_m,
        [mslot.x, mslot.y],
        rgba(ctx.theme.ui.warning, 0.95),
        clip,
        out,
    );
}

fn find_record(records: &VecDeque<CommandRecord>, id: u64) -> Option<&CommandRecord> {
    // Records are ordered by strictly increasing `id`, so binary search is O(log N).
    records
        .binary_search_by_key(&id, |r| r.id)
        .ok()
        .and_then(|idx| records.get(idx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::theme::{Theme, Variant};

    #[test]
    fn formats_time_and_duration_compactly() {
        let t = UNIX_EPOCH + Duration::from_secs(14 * 3_600 + 5 * 60 + 9);
        assert_eq!(format_time_hhmmss(t), "14:05:09");

        assert_eq!(format_duration(Duration::from_millis(42)), "42ms");
        assert_eq!(format_duration(Duration::from_millis(1_500)), "1.5s");
        assert_eq!(format_duration(Duration::from_secs(125)), "2m 05s");
    }

    #[test]
    fn exit_badge_uses_theme_semantic_colors() {
        let theme = Theme::base(Variant::Dark);
        assert_eq!(
            exit_badge(CommandState::Succeeded, Some(0), &theme),
            ("0".to_owned(), theme.ui.success)
        );
        assert_eq!(
            exit_badge(CommandState::Failed, Some(2), &theme),
            ("2".to_owned(), theme.ui.error)
        );
        assert_eq!(
            exit_badge(CommandState::Interrupted, Some(130), &theme),
            ("130".to_owned(), theme.ui.warning)
        );
        assert_eq!(
            exit_badge(CommandState::Running, None, &theme),
            ("…".to_owned(), theme.ui.warning)
        );
    }

    #[test]
    fn actions_visible_on_hover_or_selection_only() {
        assert!(!actions_visible(5, None, None));
        assert!(actions_visible(5, Some(BlockId(5)), None));
        assert!(actions_visible(5, None, Some(WidgetId::BlockHeader(5))));
        assert!(actions_visible(5, None, Some(WidgetId::BlockRerun(5))));
        assert!(!actions_visible(
            5,
            Some(BlockId(6)),
            Some(WidgetId::BlockHeader(6))
        ));
    }
}
