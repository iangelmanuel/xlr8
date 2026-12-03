//! Usage statistics panel (SPEC 09): a centered modal like the palette
//! (`Esc` or a click outside closes it) with vertical scroll, drawn with the
//! toolkit primitives and theme tokens.
//!
//! Two tabs (SPEC 12):
//! - **General**: summary (commands run, success rate, average duration), a
//!   year of daily activity as a heatmap, horizontal bars of the 10 most
//!   used programs and directories, vertical bars of the focused time of the
//!   last 14 days and the 10 slowest commands.
//! - **AI**: tokens, estimated cost and active time of the AI agents
//!   (`history::ai_usage`): summary, heatmap, per tool, per model, per hour
//!   of the day and the last 7 days. Read-only.

#[allow(unused_imports)]
use crate::ui::design::*;
use std::path::Path;
use std::time::Duration;

use winit::window::CursorIcon;

use crate::blocks::render::format_duration;
use crate::config::theme::Theme;
use crate::history::ai_usage::{self, AiStats, format_cost, format_tokens};
use crate::history::stats::Stats;
use crate::localtime;
use crate::renderer::Renderer;

use super::design::{
    BODY, CAPTION, Elevation, LABEL, MONO, RADIUS_LG, RADIUS_MD, RADIUS_SM, SPACE, TITLE,
    TypeStyle, WEIGHT_SEMIBOLD,
};
use super::icons::Icon;
use super::layout::{Rect, rgba};
use super::primitives::UiDrawList;
use super::state::{HitRegion, WidgetId};
use super::text::TextCache;
use super::widgets::{self, Painter};

const TOP_N: usize = 10;
const DAYS: i64 = 14;

/// Tab of the Stats screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatsTab {
    #[default]
    General,
    Ai,
}

/// Interactive state of the open panel.
#[derive(Debug, Clone, Default)]
pub struct StatsPanelState {
    pub tab: StatsTab,
    /// Body scroll in physical pixels.
    pub scroll: f32,
    pub max_scroll: f32,
    pub modal_rect: Rect,
    /// The scrolling body (its scrollbar).
    pub body_rect: Rect,
}

impl StatsPanelState {
    /// Scrolls the body by `delta` pixels; returns whether it moved.
    pub fn scroll_by(&mut self, delta: f32) -> bool {
        let next = (self.scroll + delta).clamp(0.0, self.max_scroll);
        if (next - self.scroll).abs() < 0.5 {
            return false;
        }
        self.scroll = next;
        true
    }
}

/// Success rate in percent over finished commands; `None` when empty.
pub fn success_rate(stats: &Stats) -> Option<f64> {
    let t = &stats.totals;
    (t.executed > 0).then(|| t.succeeded as f64 * 100.0 / t.executed as f64)
}

/// Mean duration of the finished commands; `None` when empty.
pub fn average_duration(stats: &Stats) -> Option<Duration> {
    let t = &stats.totals;
    (t.executed > 0).then(|| Duration::from_millis(t.total_duration_ms / t.executed))
}

/// The last [`DAYS`] local days up to the day of `now_secs`, oldest first,
/// with their focused seconds.
pub fn last_days(stats: &Stats, now_secs: i64, offset: i32) -> Vec<(String, u64)> {
    (0..DAYS)
        .rev()
        .map(|back| {
            let day = localtime::date_string(now_secs - back * 86_400, offset);
            let secs = stats.days.get(&day).map_or(0, |d| d.active_secs);
            (day, secs)
        })
        .collect()
}

/// `2h 05m`, `12m`, `45s`.
pub fn format_active(secs: u64) -> String {
    let (h, m) = (secs / 3600, secs % 3600 / 60);
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m")
    } else {
        format!("{secs}s")
    }
}

/// `~/…` for paths under `home`.
fn abbreviate(path: &str, home: Option<&Path>) -> String {
    if let Some(home) = home.map(crate::history::json_path::to_json)
        && !home.is_empty()
        && let Some(rest) = path.strip_prefix(home.as_str())
        && (rest.is_empty() || rest.starts_with('/'))
    {
        return format!("~{rest}");
    }
    path.to_owned()
}

/// Draws the panel over `viewport`: a level 3 dialog over the scrim, with a
/// fixed header and a scrolling body (summary tiles, bars, the last 14 days
/// and the slowest commands), or an empty state without data.
#[allow(clippy::too_many_arguments)]
pub fn render_stats_panel(
    state: &mut StatsPanelState,
    stats: &Stats,
    ai: Option<&AiStats>,
    ai_scanning: bool,
    ui_hovered: Option<WidgetId>,
    home: Option<&Path>,
    now_secs: i64,
    offset: i32,
    theme: &Theme,
    viewport: Rect,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    if viewport.w <= 0.0 || viewport.h <= 0.0 {
        state.modal_rect = Rect::default();
        return;
    }
    out.finish_layer();
    let mut painter = Painter::new(renderer, text_cache, out, theme, scale);
    let p = &mut painter;
    let t = *p.tokens();
    let style = p.design.elevation(Elevation::Overlay);
    if let Some(scrim) = style.scrim {
        p.rect(viewport, scrim, None, 0.0, viewport);
    }

    let margin = p.s(SPACE[7]);
    let w = p
        .s(STATS_W)
        .min((viewport.w - margin).max(p.s(MIN_DIALOG_W)));
    let h = (viewport.h - margin * 2.0).clamp(p.s(MIN_DIALOG_H).min(viewport.h), p.s(STATS_MAX_H));
    let modal = Rect::new(
        (viewport.x + (viewport.w - w) * 0.5).round(),
        (viewport.y + (viewport.h - h) * 0.5).round(),
        w,
        h,
    );
    state.modal_rect = modal;
    hits.push(HitRegion {
        id: WidgetId::StatsPanel,
        rect: modal,
        cursor: CursorIcon::Default,
        tooltip: None,
        enabled: true,
    });
    let radius = p.s(RADIUS_LG);
    p.surface(modal, &style, radius, viewport);

    // Fixed header.
    let header_h = p.s(STATS_HEADER_H);
    let pad = p.s(SPACE[6]);
    let title = p.styled("Stats", TITLE, None);
    let fg = p.fg(1.0);
    p.emit_centered_y(&title, modal.x + pad, modal.y, header_h, fg, modal);
    // Tabs, right of the title: the active one in the foreground with a
    // 2 px accent line under it.
    let mut tx = modal.x + pad + title.width + p.s(SPACE[6]);
    for (tab, label) in [(StatsTab::General, "General"), (StatsTab::Ai, "AI")] {
        let id = WidgetId::StatsTab(tab == StatsTab::Ai);
        let active = state.tab == tab;
        let style = if active { LABEL_STRONG } else { LABEL };
        let shaped = p.styled(label, style, None);
        let pad_x = p.s(SPACE[3]);
        let rect = Rect::new(tx, modal.y, shaped.width + pad_x * 2.0, header_h);
        let color = if active {
            p.fg(1.0)
        } else if ui_hovered == Some(id) {
            p.fg(0.86)
        } else {
            rgba(t.text_muted, 1.0)
        };
        p.emit_centered_y(&shaped, rect.x + pad_x, rect.y, rect.h, color, modal);
        if active {
            let h = p.s(INDICATOR).max(2.0);
            p.rect(
                Rect::new(rect.x + pad_x, rect.bottom() - h, shaped.width, h),
                rgba(t.accent, 1.0),
                None,
                0.0,
                modal,
            );
        }
        hits.push(HitRegion {
            id,
            rect,
            cursor: CursorIcon::Pointer,
            tooltip: None,
            enabled: true,
        });
        tx = rect.right();
    }
    let line = p.hairline();
    p.rect(
        Rect::new(
            modal.x + line,
            modal.y + header_h,
            (modal.w - line * 2.0).max(0.0),
            line,
        ),
        rgba(t.border, 1.0),
        None,
        0.0,
        modal,
    );

    let body = Rect::new(
        modal.x,
        modal.y + header_h + line,
        modal.w,
        (modal.h - header_h - line).max(0.0),
    );
    state.body_rect = body;
    if state.tab == StatsTab::Ai {
        let inner_w = (body.w - pad * 2.0).max(0.0);
        let x0 = body.x + pad;
        let y0 = body.y + p.s(SPACE[5]) - state.scroll;
        let y = match ai.filter(|a| !a.is_empty()) {
            Some(ai) => ai_body(p, ai, now_secs, offset, x0, y0, inner_w, body),
            None => {
                let (title, hint) = if ai_scanning {
                    (
                        "Reading the agents' logs…",
                        "Claude Code, Codex CLI, Gemini CLI and OpenCode.",
                    )
                } else {
                    (
                        "No AI usage yet",
                        "Use Claude Code, Codex CLI, Gemini CLI or OpenCode: tokens, cost and time show up here.",
                    )
                };
                widgets::empty_state(p, body, Icon::Chart, title, hint);
                state.max_scroll = 0.0;
                state.scroll = 0.0;
                p.out.finish_layer();
                return;
            }
        };
        let content_h = y - y0 + p.s(SPACE[5]);
        state.max_scroll = (content_h - body.h).max(0.0);
        state.scroll = state.scroll.min(state.max_scroll);
        p.out.finish_layer();
        return;
    }
    if stats.is_empty() {
        widgets::empty_state(
            p,
            body,
            Icon::Chart,
            "No statistics yet",
            "Run a few commands: counts, durations and usage show up here.",
        );
        state.max_scroll = 0.0;
        state.scroll = 0.0;
        p.out.finish_layer();
        return;
    }

    let inner_w = (body.w - pad * 2.0).max(0.0);
    let x0 = body.x + pad;
    let mut y = body.y + p.s(SPACE[5]) - state.scroll;
    let start_y = y;

    // Summary tiles (level 1 inside the dialog).
    let tiles = [
        ("Commands run", stats.totals.executed.to_string()),
        (
            "Success rate",
            success_rate(stats).map_or_else(|| "—".to_owned(), |r| format!("{r:.1}%")),
        ),
        (
            "Average duration",
            average_duration(stats).map_or_else(|| "—".to_owned(), format_duration),
        ),
    ];
    let gap = p.s(SPACE[4]);
    let tile_w = ((inner_w - gap * 2.0) / 3.0).floor().max(0.0);
    let tile_pad = p.s(SPACE[4]);
    let value_style = TypeStyle {
        size: STATS_TILE_VALUE,
        line_height: STATS_TILE_VALUE_LINE,
        ..TITLE
    };
    let tile_h = p.s(CAPTION.line_height + STATS_TILE_VALUE_LINE + SPACE[4] * 2.0 + SPACE[1]);
    let tile_radius = p.s(RADIUS_MD);
    for (i, (label, value)) in tiles.iter().enumerate() {
        let tile = Rect::new(x0 + i as f32 * (tile_w + gap), y, tile_w, tile_h);
        p.rect(tile, rgba(t.surface, 1.0), None, tile_radius, body);
        let l = p.styled(label, CAPTION, Some(tile.w - tile_pad * 2.0));
        p.emit(
            &l,
            tile.x + tile_pad,
            tile.y + tile_pad,
            rgba(t.text_muted, 1.0),
            body,
        );
        let v = p.styled(value, value_style, Some(tile.w - tile_pad * 2.0));
        let vy = tile.bottom() - tile_pad - v.height;
        p.emit(&v, tile.x + tile_pad, vy, fg, body);
    }
    y += tile_h + p.s(SPACE[6]);

    // A year of activity (commands per day).
    y = heatmap(
        p,
        "Activity",
        |day| stats.days.get(day).map_or(0, |d| d.commands),
        |n| format!("{n} commands"),
        now_secs,
        offset,
        x0,
        y,
        inner_w,
        body,
    );

    // Most used programs and directories.
    let programs: Vec<(String, u64)> = stats
        .top_programs(TOP_N)
        .into_iter()
        .map(|(name, p)| (name.to_owned(), p.count))
        .collect();
    y = bars_section(p, "Most used programs", &programs, x0, y, inner_w, body);
    let dirs: Vec<(String, u64)> = stats
        .top_dirs(TOP_N)
        .into_iter()
        .map(|(dir, n)| (abbreviate(dir, home), n))
        .collect();
    y = bars_section(p, "Most used directories", &dirs, x0, y, inner_w, body);

    // Focused time of the last 14 days.
    let days = last_days(stats, now_secs, offset);
    let total: u64 = days.iter().map(|(_, secs)| secs).sum();
    y = section_title(
        p,
        &format!("Usage, last 14 days · {}", format_active(total)),
        x0,
        y,
        body,
    );
    let chart_h = p.s(STATS_CHART_H);
    let max = days.iter().map(|(_, secs)| *secs).max().unwrap_or(0).max(1);
    let col_w = (inner_w / DAYS as f32).floor();
    let bar_w = (col_w * 0.6).floor().max(2.0);
    let min_bar = p.s(SPACE[1]);
    let caption_gap = p.s(SPACE[2]);
    for (i, (day, secs)) in days.iter().enumerate() {
        let col_x = x0 + i as f32 * col_w;
        let bar_h = (chart_h * (*secs as f32 / max as f32)).round();
        if *secs > 0 {
            bar(
                p,
                Rect::new(
                    col_x + ((col_w - bar_w) * 0.5).floor(),
                    y + chart_h - bar_h.max(min_bar),
                    bar_w,
                    bar_h.max(min_bar),
                ),
                body,
            );
        }
        let label = p.styled(day.get(8..).unwrap_or(day), CAPTION, None);
        p.emit(
            &label,
            col_x + ((col_w - label.width) * 0.5).floor(),
            y + chart_h + caption_gap,
            rgba(t.text_muted, 1.0),
            body,
        );
    }
    y += chart_h + caption_gap + p.s(CAPTION.line_height + SPACE[6]);

    // Slowest commands.
    y = section_title(p, "Slowest commands", x0, y, body);
    let mono = MONO;
    let strong = TypeStyle {
        weight: WEIGHT_SEMIBOLD,
        ..BODY
    };
    for cmd in stats.slowest.iter().take(TOP_N) {
        let dur = p.styled(
            &format_duration(Duration::from_millis(cmd.duration_ms)),
            strong,
            None,
        );
        let line_w = (inner_w - dur.width - p.s(SPACE[4])).max(8.0);
        let first_line = cmd.command.lines().next().unwrap_or("");
        let c = p.styled(first_line, mono, Some(line_w));
        p.emit(&c, x0, y, fg, body);
        p.emit(&dur, x0 + inner_w - dur.width, y, fg, body);
        let when =
            localtime::date_string(i64::try_from(cmd.finished_at).unwrap_or(i64::MAX), offset);
        let place = cmd
            .cwd
            .as_deref()
            .map(|path| abbreviate(&crate::history::json_path::to_json(path), home))
            .unwrap_or_default();
        let meta_text = if place.is_empty() {
            when
        } else {
            format!("{place} · {when}")
        };
        let meta = p.styled(&meta_text, CAPTION, Some(inner_w));
        let row_h = c.height.max(dur.height);
        p.emit(
            &meta,
            x0,
            y + row_h + p.s(SPACE[1]),
            rgba(t.text_muted, 1.0),
            body,
        );
        y += row_h + meta.height + p.s(SPACE[4]);
    }
    y += p.s(SPACE[3]);

    let content_h = y - start_y + p.s(SPACE[5]);
    state.max_scroll = (content_h - body.h).max(0.0);
    state.scroll = state.scroll.min(state.max_scroll);
    p.out.finish_layer();
}

/// Summary tiles (label over a large value) in one row; returns the `y`
/// below them.
fn tiles(p: &mut Painter, items: &[(&str, String)], x0: f32, y: f32, w: f32, clip: Rect) -> f32 {
    let t = *p.tokens();
    let n = items.len().max(1) as f32;
    let gap = p.s(SPACE[4]);
    let tile_w = ((w - gap * (n - 1.0)) / n).floor().max(0.0);
    let tile_pad = p.s(SPACE[4]);
    let value_style = TypeStyle {
        size: STATS_TILE_VALUE,
        line_height: STATS_TILE_VALUE_LINE,
        ..TITLE
    };
    let tile_h = p.s(CAPTION.line_height + STATS_TILE_VALUE_LINE + SPACE[4] * 2.0 + SPACE[1]);
    let radius = p.s(RADIUS_MD);
    let fg = p.fg(1.0);
    for (i, (label, value)) in items.iter().enumerate() {
        let tile = Rect::new(x0 + i as f32 * (tile_w + gap), y, tile_w, tile_h);
        p.rect(tile, rgba(t.surface, 1.0), None, radius, clip);
        let l = p.styled(label, CAPTION, Some(tile.w - tile_pad * 2.0));
        p.emit(
            &l,
            tile.x + tile_pad,
            tile.y + tile_pad,
            rgba(t.text_muted, 1.0),
            clip,
        );
        let v = p.styled(value, value_style, Some(tile.w - tile_pad * 2.0));
        p.emit(
            &v,
            tile.x + tile_pad,
            tile.bottom() - tile_pad - v.height,
            fg,
            clip,
        );
    }
    y + tile_h + p.s(SPACE[6])
}

/// A year of daily values as a grid of weeks (columns) by weekdays (rows),
/// like a contribution graph: empty days on `surface_elevated`, the rest in
/// four steps of `accent`. Returns the `y` below it.
#[allow(clippy::too_many_arguments)]
fn heatmap(
    p: &mut Painter,
    title: &str,
    value: impl Fn(&str) -> u64,
    format: impl Fn(u64) -> String,
    now_secs: i64,
    offset: i32,
    x0: f32,
    y: f32,
    w: f32,
    clip: Rect,
) -> f32 {
    let t = *p.tokens();
    let today = (now_secs + i64::from(offset)).div_euclid(86_400);
    // Sunday = 0 (1970-01-01 was a Thursday).
    let weekday = (today + 4).rem_euclid(7);
    let gap = p.s(SPACE[1] + 1.0).max(2.0);
    let label_w = p.s(SPACE[6] + SPACE[2]);
    let cell = p.s(HEATMAP_CELL);
    let step = cell + gap;
    let weeks = (((w - label_w + gap) / step).floor() as i64).clamp(1, 53);
    let first = today - weekday - (weeks - 1) * 7;
    let day_key = |d: i64| localtime::date_string(d * 86_400, 0);
    let values: Vec<u64> = (0..weeks * 7)
        .map(|i| {
            let d = first + i;
            if d > today { 0 } else { value(&day_key(d)) }
        })
        .collect();
    let total: u64 = values.iter().sum();
    let active_days = values.iter().filter(|v| **v > 0).count();
    let y = section_title(
        p,
        &format!("{title} · {} on {active_days} days", format(total)),
        x0,
        y,
        clip,
    );
    let max = values.iter().copied().max().unwrap_or(0).max(1);
    let muted = rgba(t.text_muted, 1.0);
    // Month names above the weeks where a month starts.
    let month_h = p.s(CAPTION.line_height);
    let grid_y = y + month_h + p.s(SPACE[1]);
    let mut last_month = String::new();
    let mut last_label_x = f32::MIN;
    for week in 0..weeks {
        let key = day_key(first + week * 7);
        let month = key.get(5..7).unwrap_or("").to_owned();
        let x = x0 + label_w + week as f32 * step;
        if month != last_month {
            if !last_month.is_empty() && x - last_label_x > p.s(SPACE[7]) {
                let name = month_name(&month);
                let shaped = p.styled(name, CAPTION, None);
                p.emit(&shaped, x, y, muted, clip);
                last_label_x = x;
            }
            last_month = month;
        }
    }
    for (row, name) in [(1, "Mon"), (3, "Wed"), (5, "Fri")] {
        let shaped = p.styled(name, CAPTION, None);
        p.emit_centered_y(&shaped, x0, grid_y + row as f32 * step, cell, muted, clip);
    }
    let r = p.s(RADIUS_SM * 0.5);
    for (i, v) in values.iter().enumerate() {
        let d = first + i as i64;
        if d > today {
            continue;
        }
        let (week, row) = (i as i64 / 7, i as i64 % 7);
        let rect = Rect::new(
            x0 + label_w + week as f32 * step,
            grid_y + row as f32 * step,
            cell,
            cell,
        );
        let color = level_color(&t, *v, max);
        p.rect(rect, color, None, r, clip);
    }
    let grid_bottom = grid_y + 7.0 * step;
    // Legend: Less ■■■■■ More, right-aligned.
    let less = p.styled("Less", CAPTION, None);
    let more = p.styled("More", CAPTION, None);
    let legend_w = less.width + more.width + 5.0 * step + p.s(SPACE[2]) * 2.0;
    let mut lx = x0 + w - legend_w;
    let ly = grid_bottom + p.s(SPACE[2]);
    p.emit_centered_y(&less, lx, ly, cell, muted, clip);
    lx += less.width + p.s(SPACE[2]);
    for level in 0..5u64 {
        let color = level_color(&t, level * 25, 100);
        p.rect(Rect::new(lx, ly, cell, cell), color, None, r, clip);
        lx += step;
    }
    p.emit_centered_y(&more, lx + p.s(SPACE[2]) - gap, ly, cell, muted, clip);
    ly + cell + p.s(SPACE[6])
}

fn level_color(t: &crate::config::theme::ResolvedUiTokens, v: u64, max: u64) -> [f32; 4] {
    if v == 0 {
        return rgba(t.border, 1.0);
    }
    let f = v as f32 / max as f32;
    let alpha = if f <= 0.25 {
        0.3
    } else if f <= 0.5 {
        0.55
    } else if f <= 0.75 {
        0.8
    } else {
        1.0
    };
    rgba(t.accent, alpha)
}

fn month_name(mm: &str) -> &'static str {
    match mm {
        "01" => "Jan",
        "02" => "Feb",
        "03" => "Mar",
        "04" => "Apr",
        "05" => "May",
        "06" => "Jun",
        "07" => "Jul",
        "08" => "Aug",
        "09" => "Sep",
        "10" => "Oct",
        "11" => "Nov",
        _ => "Dec",
    }
}

/// The AI tab's body; returns the `y` below it.
#[allow(clippy::too_many_arguments)]
fn ai_body(
    p: &mut Painter,
    ai: &AiStats,
    now_secs: i64,
    offset: i32,
    x0: f32,
    y: f32,
    w: f32,
    clip: Rect,
) -> f32 {
    let t = *p.tokens();
    let total = ai.total();
    let mut y = tiles(
        p,
        &[
            ("Tokens", format_tokens(total.tokens())),
            ("Estimated cost", format_cost(total.cost_usd())),
            ("Active time", format_active(total.active_secs)),
        ],
        x0,
        y,
        w,
        clip,
    );
    y = heatmap(
        p,
        "Activity",
        |day| ai.day_total(day).tokens(),
        |n| format!("{} tokens", format_tokens(n)),
        now_secs,
        offset,
        x0,
        y,
        w,
        clip,
    );

    // Per tool: logo, name, tokens, cost, time.
    y = section_title(p, "By tool", x0, y, clip);
    let row_h = p.s(ROW_H);
    let fg = p.fg(1.0);
    let muted = rgba(t.text_muted, 1.0);
    let icon_px = p.s(ICON_MD);
    for (tool, usage) in ai.by_tool().into_iter().filter(|(_, u)| u.tokens() > 0) {
        let row = Rect::new(x0, y, w, row_h);
        let brand = super::brands::detect(
            &tool
                .to_ascii_lowercase()
                .replace(" cli", "")
                .replace(" code", ""),
        );
        let slot = Rect::new(row.x, row.y, icon_px, row.h);
        match brand {
            Some(b) => p.brand(b, slot, icon_px, fg, clip),
            None => p.icon(Icon::Terminal, slot, icon_px, fg, clip),
        }
        let name = p.styled(&tool, BODY_MEDIUM, None);
        p.emit_centered_y(
            &name,
            row.x + icon_px + p.s(SPACE[3]),
            row.y,
            row.h,
            fg,
            clip,
        );
        let right = format!(
            "{} tokens · {} · {}",
            format_tokens(usage.tokens()),
            format_cost(usage.cost_usd()),
            format_active(usage.active_secs)
        );
        let r = p.styled(&right, CAPTION, None);
        p.emit_centered_y(&r, row.right() - r.width, row.y, row.h, muted, clip);
        y += row_h;
    }
    y += p.s(SPACE[5]);

    // Per model: name and provider, tokens and cost, a bar of its share.
    y = section_title(p, "By model", x0, y, clip);
    let models: Vec<(String, ai_usage::Usage)> = ai
        .by_model()
        .into_iter()
        .filter(|(_, u)| u.tokens() > 0)
        .take(TOP_N)
        .collect();
    let max = models.first().map_or(1, |(_, u)| u.tokens()).max(1);
    let bar_h = p.s(SPACE[1]);
    for (model, usage) in &models {
        let row = Rect::new(x0, y, w, row_h);
        let name = model.strip_prefix("local:").unwrap_or(model);
        let right = format!(
            "{} tokens · {}",
            format_tokens(usage.tokens()),
            format_cost(usage.cost_usd())
        );
        let r = p.styled(&right, CAPTION, None);
        let label_w = (row.w - r.width - p.s(SPACE[4])).max(8.0);
        let l = p.styled(name, MONO, Some(label_w));
        let text_h = row.h - bar_h - p.s(SPACE[1]);
        p.emit_centered_y(&l, row.x, row.y, text_h, fg, clip);
        let prov = p.styled(ai_usage::provider_of(model), CAPTION, None);
        if l.width + prov.width + p.s(SPACE[3]) < label_w {
            p.emit_centered_y(
                &prov,
                row.x + l.width + p.s(SPACE[3]),
                row.y,
                text_h,
                muted,
                clip,
            );
        }
        p.emit_centered_y(&r, row.right() - r.width, row.y, text_h, muted, clip);
        let share = usage.tokens() as f32 / max as f32;
        let track = Rect::new(row.x, row.y + text_h, row.w, bar_h);
        p.rect(track, rgba(t.border, 1.0), None, bar_h * 0.5, clip);
        p.rect(
            Rect::new(track.x, track.y, (track.w * share).max(bar_h), bar_h),
            rgba(t.accent, 1.0),
            None,
            bar_h * 0.5,
            clip,
        );
        y += row_h + p.s(SPACE[2]);
    }
    y += p.s(SPACE[5]);

    // Tokens per hour of the day.
    let total_h: u64 = ai.hours.iter().sum();
    y = section_title(p, "By hour of the day", x0, y, clip);
    let chart_h = p.s(STATS_CHART_H);
    let max = ai.hours.iter().copied().max().unwrap_or(0).max(1);
    let col_w = (w / 24.0).floor();
    let bar_w = (col_w * 0.6).floor().max(2.0);
    let min_bar = p.s(SPACE[1]);
    for (h, v) in ai.hours.iter().enumerate() {
        let col_x = x0 + h as f32 * col_w;
        if *v > 0 {
            let bh = (chart_h * (*v as f32 / max as f32)).round().max(min_bar);
            bar(
                p,
                Rect::new(
                    col_x + ((col_w - bar_w) * 0.5).floor(),
                    y + chart_h - bh,
                    bar_w,
                    bh,
                ),
                clip,
            );
        }
        if h % 3 == 0 {
            let label = p.styled(&format!("{h:02}"), CAPTION, None);
            p.emit(
                &label,
                col_x + ((col_w - label.width) * 0.5).floor(),
                y + chart_h + p.s(SPACE[2]),
                muted,
                clip,
            );
        }
    }
    let _ = total_h;
    y += chart_h + p.s(SPACE[2] + CAPTION.line_height + SPACE[6]);

    // The last 7 days.
    y = section_title(p, "Last 7 days", x0, y, clip);
    let today = (now_secs + i64::from(offset)).div_euclid(86_400);
    for back in 0..7 {
        let day = localtime::date_string((today - back) * 86_400, 0);
        let u = ai.day_total(&day);
        let row = Rect::new(x0, y, w, p.s(BODY.line_height + SPACE[2]));
        let d = p.styled(&day, MONO, None);
        p.emit_centered_y(&d, row.x, row.y, row.h, fg, clip);
        let text = if u.tokens() == 0 {
            "—".to_owned()
        } else {
            format!(
                "{} tokens · {} · {}",
                format_tokens(u.tokens()),
                format_cost(u.cost_usd()),
                format_active(u.active_secs)
            )
        };
        let r = p.styled(&text, CAPTION, None);
        p.emit_centered_y(&r, row.right() - r.width, row.y, row.h, muted, clip);
        y += row.h;
    }
    y + p.s(SPACE[3])
}

fn bar(p: &mut Painter, rect: Rect, clip: Rect) {
    let accent = rgba(p.tokens().accent, 1.0);
    let r = p.s(RADIUS_SM * 0.5);
    p.rect(rect, accent, None, r, clip);
}

/// Section heading; returns the `y` below it.
fn section_title(p: &mut Painter, title: &str, x: f32, y: f32, clip: Rect) -> f32 {
    let style = TypeStyle {
        weight: WEIGHT_SEMIBOLD,
        ..LABEL
    };
    let shaped = p.styled(title, style, None);
    let muted = rgba(p.tokens().text_muted, 1.0);
    p.emit(&shaped, x, y, muted, clip);
    y + shaped.height + p.s(SPACE[3])
}

/// Titled list of horizontal bars (label, bar, count); returns the `y`
/// below it.
fn bars_section(
    p: &mut Painter,
    title: &str,
    rows: &[(String, u64)],
    x: f32,
    y: f32,
    w: f32,
    clip: Rect,
) -> f32 {
    let mut y = section_title(p, title, x, y, clip);
    let label_w = (w * 0.34).floor();
    let row_h = p.s(BODY.line_height);
    let bar_h = p.s(SPACE[4] - SPACE[1]);
    let max = rows.iter().map(|(_, n)| *n).max().unwrap_or(1).max(1);
    let fg = p.fg(1.0);
    let muted = rgba(p.tokens().text_muted, 1.0);
    for (label, count) in rows {
        let l = p.styled(label, MONO, Some(label_w - p.s(SPACE[3])));
        p.emit_centered_y(&l, x, y, row_h, fg, clip);
        let n = p.styled(&count.to_string(), CAPTION, None);
        let bar_space = (w - label_w - n.width - p.s(SPACE[4])).max(0.0);
        let bar_w = (bar_space * (*count as f32 / max as f32))
            .round()
            .max(p.s(SPACE[1]));
        bar(
            p,
            Rect::new(
                x + label_w,
                y + ((row_h - bar_h) * 0.5).floor(),
                bar_w,
                bar_h,
            ),
            clip,
        );
        p.emit_centered_y(
            &n,
            x + label_w + bar_w + p.s(SPACE[3]),
            y,
            row_h,
            muted,
            clip,
        );
        y += row_h + p.s(SPACE[2]);
    }
    y + p.s(SPACE[5])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::stats::Totals;

    #[test]
    fn summary_values() {
        let mut stats = Stats::default();
        assert_eq!(success_rate(&stats), None);
        assert_eq!(average_duration(&stats), None);
        stats.totals = Totals {
            executed: 4,
            succeeded: 3,
            failed: 1,
            interrupted: 0,
            total_duration_ms: 1000,
        };
        assert_eq!(success_rate(&stats), Some(75.0));
        assert_eq!(average_duration(&stats), Some(Duration::from_millis(250)));
    }

    #[test]
    fn last_14_days_oldest_first() {
        let mut stats = Stats::default();
        stats.add_active_time("2025-12-01", 600);
        stats.add_active_time("2025-11-18", 60);
        stats.add_active_time("2025-11-17", 999); // 15 days back: out.
        let days = last_days(&stats, 1_764_547_200 + 3600, 0);
        assert_eq!(days.len(), 14);
        assert_eq!(days[0], ("2025-11-18".to_owned(), 60));
        assert_eq!(days[13], ("2025-12-01".to_owned(), 600));
        assert_eq!(days.iter().map(|(_, s)| s).sum::<u64>(), 660);
    }

    #[test]
    fn active_time_format() {
        assert_eq!(format_active(45), "45s");
        assert_eq!(format_active(600), "10m");
        assert_eq!(format_active(7500), "2h 05m");
    }

    #[test]
    fn home_is_abbreviated() {
        let home = if cfg!(windows) {
            Path::new(r"C:\Users\u")
        } else {
            Path::new("/home/u")
        };
        let under = if cfg!(windows) {
            "C:/Users/u/dev"
        } else {
            "/home/u/dev"
        };
        assert_eq!(abbreviate(under, Some(home)), "~/dev");
        assert_eq!(abbreviate("/srv/x", Some(home)), "/srv/x");
        let sibling = if cfg!(windows) {
            "C:/Users/uu"
        } else {
            "/home/uu"
        };
        assert_eq!(abbreviate(sibling, Some(home)), sibling);
    }

    #[test]
    fn scroll_is_bounded() {
        let mut s = StatsPanelState {
            max_scroll: 100.0,
            ..Default::default()
        };
        assert!(s.scroll_by(60.0));
        assert!(s.scroll_by(60.0));
        assert_eq!(s.scroll, 100.0);
        assert!(!s.scroll_by(10.0));
        assert!(s.scroll_by(-500.0));
        assert_eq!(s.scroll, 0.0);
    }
}
