//! Usage statistics panel (SPEC 09): a centered modal like the palette
//! (`Esc` or a click outside closes it) with vertical scroll, drawn with the
//! toolkit primitives and theme tokens.
//!
//! Content: summary (commands run, success rate, average duration),
//! horizontal bars of the 10 most used programs and directories, vertical
//! bars of the focused time of the last 14 days and the 10 slowest commands.

use std::path::Path;
use std::time::Duration;

use winit::window::CursorIcon;

use crate::blocks::render::format_duration;
use crate::config::theme::Theme;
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

/// Dialog size and parts, in logical pixels.
const MODAL_W: f32 = 640.0;
const MODAL_MAX_H: f32 = 720.0;
const HEADER_H: f32 = 48.0;
const CHART_H: f32 = 96.0;
/// The big number of a summary tile.
const TILE_VALUE: f32 = 20.0;
const TILE_VALUE_LINE: f32 = 24.0;
const TOP_N: usize = 10;
const DAYS: i64 = 14;

/// Interactive state of the open panel.
#[derive(Debug, Clone, Default)]
pub struct StatsPanelState {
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
    let w = p.s(MODAL_W).min((viewport.w - margin).max(p.s(240.0)));
    let h = (viewport.h - margin * 2.0).clamp(p.s(160.0).min(viewport.h), p.s(MODAL_MAX_H));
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
    let header_h = p.s(HEADER_H);
    let pad = p.s(SPACE[6]);
    let title = p.styled("Statistics", TITLE, None);
    let fg = p.fg(1.0);
    p.emit_centered_y(&title, modal.x + pad, modal.y, header_h, fg, modal);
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
        size: TILE_VALUE,
        line_height: TILE_VALUE_LINE,
        ..TITLE
    };
    let tile_h = p.s(CAPTION.line_height + TILE_VALUE_LINE + SPACE[4] * 2.0 + SPACE[1]);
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
    let chart_h = p.s(CHART_H);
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
