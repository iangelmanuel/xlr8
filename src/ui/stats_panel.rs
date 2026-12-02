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

use super::layout::{Rect, rgba};
use super::primitives::{RectInstance, UiDrawList};
use super::state::{HitRegion, WidgetId};
use super::text::{TextCache, UiFont};

const MODAL_WIDTH_LOGICAL: f32 = 640.0;
const HEADER_HEIGHT_LOGICAL: f32 = 44.0;
const TOP_N: usize = 10;
const DAYS: i64 = 14;

/// Interactive state of the open panel.
#[derive(Debug, Clone, Default)]
pub struct StatsPanelState {
    /// Body scroll in physical pixels.
    pub scroll: f32,
    pub max_scroll: f32,
    pub modal_rect: Rect,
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

/// Draws the panel over `viewport`.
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
    // Level 3 dialog over the scrim (SPEC 12).
    let style = crate::ui::design::Design::new(scale, crate::config::theme::resolve_ui(theme))
        .elevation(crate::ui::design::Elevation::Overlay);
    if let Some(scrim) = style.scrim {
        let mut veil =
            RectInstance::solid([viewport.x, viewport.y], [viewport.w, viewport.h], scrim);
        veil.clip = viewport.clip_array();
        out.push_rect(veil);
    }

    let s = |v: f32| (v * scale).round();
    let border_w = s(1.0).max(1.0);
    let w = s(MODAL_WIDTH_LOGICAL).min((viewport.w - s(32.0)).max(240.0));
    let h = (viewport.h - s(64.0)).clamp(s(160.0).min(viewport.h), s(720.0));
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
    let shadow = style.shadow.unwrap_or(crate::ui::design::Shadow {
        blur: 0.0,
        offset_y: 0.0,
        color: [0.0; 4],
    });
    out.push_rect(RectInstance {
        pos: [modal.x, modal.y],
        size: [modal.w, modal.h],
        color: style.surface,
        border_color: style.border,
        clip: [0.0; 4],
        radius: [s(crate::ui::design::RADIUS_LG); 4],
        border_width: border_w,
        shadow_blur: shadow.blur,
        shadow_offset: [0.0, shadow.offset_y],
        shadow_color: shadow.color,
    });

    let mut draw = Draw {
        renderer,
        text_cache,
        out,
        theme,
        scale,
    };

    // Header (fixed).
    let header_h = s(HEADER_HEIGHT_LOGICAL);
    let pad = s(20.0);
    let title = draw.text("Statistics", UiFont::Sans, 15.0, 600, None);
    draw.emit(
        &title,
        modal.x + pad,
        modal.y + ((header_h - title.height) * 0.5).floor(),
        rgba(theme.foreground, 1.0),
        modal,
    );
    draw.out.push_rect(RectInstance::solid(
        [modal.x + border_w, modal.y + header_h],
        [(modal.w - border_w * 2.0).max(0.0), border_w],
        rgba(theme.ui.border, 1.0),
    ));

    let body = Rect::new(
        modal.x,
        modal.y + header_h + border_w,
        modal.w,
        (modal.h - header_h - border_w).max(0.0),
    );
    if stats.is_empty() {
        let empty = draw.text("No statistics yet", UiFont::Sans, 13.0, 400, None);
        draw.emit(
            &empty,
            body.x + ((body.w - empty.width) * 0.5).floor(),
            body.y + ((body.h - empty.height) * 0.5).floor(),
            rgba(theme.ui.text_muted, 1.0),
            body,
        );
        state.max_scroll = 0.0;
        state.scroll = 0.0;
        draw.out.finish_layer();
        return;
    }

    let inner_w = (body.w - pad * 2.0).max(0.0);
    let x0 = body.x + pad;
    let mut y = body.y + s(16.0) - state.scroll;
    let start_y = y;

    // Summary tiles.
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
    let gap = s(10.0);
    let tile_w = ((inner_w - gap * 2.0) / 3.0).floor().max(0.0);
    let tile_h = s(58.0);
    for (i, (label, value)) in tiles.iter().enumerate() {
        let tile = Rect::new(x0 + i as f32 * (tile_w + gap), y, tile_w, tile_h);
        draw.out.push_rect(RectInstance {
            pos: [tile.x, tile.y],
            size: [tile.w, tile.h],
            color: rgba(theme.ui.surface, 1.0),
            border_color: rgba(theme.ui.border, 1.0),
            clip: body.clip_array(),
            radius: [s(8.0); 4],
            border_width: border_w,
            shadow_blur: 0.0,
            shadow_offset: [0.0; 2],
            shadow_color: [0.0; 4],
        });
        let l = draw.text(label, UiFont::Sans, 11.0, 400, Some(tile.w - s(20.0)));
        draw.emit(
            &l,
            tile.x + s(10.0),
            tile.y + s(8.0),
            rgba(theme.ui.text_muted, 1.0),
            body,
        );
        let v = draw.text(value, UiFont::Sans, 18.0, 600, Some(tile.w - s(20.0)));
        draw.emit(
            &v,
            tile.x + s(10.0),
            tile.y + s(26.0),
            rgba(theme.foreground, 1.0),
            body,
        );
    }
    y += tile_h + s(20.0);

    // Most used programs and directories.
    let programs: Vec<(String, u64)> = stats
        .top_programs(TOP_N)
        .into_iter()
        .map(|(name, p)| (name.to_owned(), p.count))
        .collect();
    y = draw.bars_section("Most used programs", &programs, x0, y, inner_w, body);
    let dirs: Vec<(String, u64)> = stats
        .top_dirs(TOP_N)
        .into_iter()
        .map(|(dir, n)| (abbreviate(dir, home), n))
        .collect();
    y = draw.bars_section("Most used directories", &dirs, x0, y, inner_w, body);

    // Focused time of the last 14 days.
    let days = last_days(stats, now_secs, offset);
    let total: u64 = days.iter().map(|(_, secs)| secs).sum();
    y = draw.section_title(
        &format!("Usage, last 14 days · {}", format_active(total)),
        x0,
        y,
        body,
    );
    let chart_h = s(96.0);
    let max = days.iter().map(|(_, secs)| *secs).max().unwrap_or(0).max(1);
    let col_w = (inner_w / DAYS as f32).floor();
    let bar_w = (col_w * 0.6).floor().max(2.0);
    for (i, (day, secs)) in days.iter().enumerate() {
        let col_x = x0 + i as f32 * col_w;
        let bar_h = (chart_h * (*secs as f32 / max as f32)).round();
        if *secs > 0 {
            draw.bar(
                Rect::new(
                    col_x + ((col_w - bar_w) * 0.5).floor(),
                    y + chart_h - bar_h.max(s(2.0)),
                    bar_w,
                    bar_h.max(s(2.0)),
                ),
                body,
            );
        }
        let label = draw.text(day.get(8..).unwrap_or(day), UiFont::Sans, 10.0, 400, None);
        draw.emit(
            &label,
            col_x + ((col_w - label.width) * 0.5).floor(),
            y + chart_h + s(4.0),
            rgba(theme.ui.text_muted, 1.0),
            body,
        );
    }
    y += chart_h + s(4.0) + s(14.0) + s(18.0);

    // Slowest commands.
    y = draw.section_title("Slowest commands", x0, y, body);
    if stats.slowest.is_empty() {
        let none = draw.text("No commands yet", UiFont::Sans, 12.0, 400, None);
        draw.emit(&none, x0, y, rgba(theme.ui.text_muted, 1.0), body);
        y += s(22.0);
    }
    for cmd in stats.slowest.iter().take(TOP_N) {
        let dur = draw.text(
            &format_duration(Duration::from_millis(cmd.duration_ms)),
            UiFont::Sans,
            12.0,
            600,
            None,
        );
        let line_w = (inner_w - dur.width - s(12.0)).max(8.0);
        let first_line = cmd.command.lines().next().unwrap_or("");
        let c = draw.text(first_line, UiFont::Mono, 12.0, 400, Some(line_w));
        draw.emit(&c, x0, y, rgba(theme.foreground, 1.0), body);
        draw.emit(
            &dur,
            x0 + inner_w - dur.width,
            y,
            rgba(theme.foreground, 1.0),
            body,
        );
        let when =
            localtime::date_string(i64::try_from(cmd.finished_at).unwrap_or(i64::MAX), offset);
        let place = cmd
            .cwd
            .as_deref()
            .map(|p| abbreviate(&crate::history::json_path::to_json(p), home))
            .unwrap_or_default();
        let meta_text = if place.is_empty() {
            when
        } else {
            format!("{place} · {when}")
        };
        let meta = draw.text(&meta_text, UiFont::Sans, 11.0, 400, Some(inner_w));
        draw.emit(
            &meta,
            x0,
            y + c.height.max(dur.height) + s(2.0),
            rgba(theme.ui.text_muted, 1.0),
            body,
        );
        y += c.height.max(dur.height) + meta.height + s(12.0);
    }
    y += s(8.0);

    let content_h = y - start_y + s(16.0);
    state.max_scroll = (content_h - body.h).max(0.0);
    state.scroll = state.scroll.min(state.max_scroll);
    draw.out.finish_layer();
}

/// Drawing helpers sharing the renderer, cache and theme.
struct Draw<'a> {
    renderer: &'a mut Renderer,
    text_cache: &'a mut TextCache,
    out: &'a mut UiDrawList,
    theme: &'a Theme,
    scale: f32,
}

impl Draw<'_> {
    fn text(
        &mut self,
        text: &str,
        font: UiFont,
        size: f32,
        weight: u16,
        max_w: Option<f32>,
    ) -> crate::ui::text::ShapedText {
        let px = (size * self.scale).round().max(8.0);
        self.text_cache
            .shape(self.renderer.fonts_mut(), text, font, px, weight, max_w)
            .clone()
    }

    fn emit(
        &mut self,
        shaped: &crate::ui::text::ShapedText,
        x: f32,
        y: f32,
        color: [f32; 4],
        clip: Rect,
    ) {
        self.renderer.emit_ui_text(
            shaped,
            [x.round(), y.round()],
            color,
            clip.clip_array(),
            self.out,
        );
    }

    fn bar(&mut self, rect: Rect, clip: Rect) {
        let r = (2.0 * self.scale).round();
        self.out.push_rect(RectInstance {
            pos: [rect.x, rect.y],
            size: [rect.w, rect.h],
            color: rgba(self.theme.ui.accent, 0.75),
            border_color: [0.0; 4],
            clip: clip.clip_array(),
            radius: [r; 4],
            border_width: 0.0,
            shadow_blur: 0.0,
            shadow_offset: [0.0; 2],
            shadow_color: [0.0; 4],
        });
    }

    /// Section heading; returns the `y` below it.
    fn section_title(&mut self, title: &str, x: f32, y: f32, clip: Rect) -> f32 {
        let t = self.text(title, UiFont::Sans, 12.0, 600, None);
        self.emit(&t, x, y, rgba(self.theme.ui.text_muted, 1.0), clip);
        y + t.height + (8.0 * self.scale).round()
    }

    /// Titled list of horizontal bars (label, bar, count); returns the `y`
    /// below it.
    fn bars_section(
        &mut self,
        title: &str,
        rows: &[(String, u64)],
        x: f32,
        y: f32,
        w: f32,
        clip: Rect,
    ) -> f32 {
        let scale = self.scale;
        let s = move |v: f32| (v * scale).round();
        let mut y = self.section_title(title, x, y, clip);
        let label_w = (w * 0.34).floor();
        let row_h = s(20.0);
        let max = rows.iter().map(|(_, n)| *n).max().unwrap_or(1).max(1);
        for (label, count) in rows {
            let l = self.text(label, UiFont::Mono, 12.0, 400, Some(label_w - s(8.0)));
            self.emit(
                &l,
                x,
                y + ((row_h - l.height) * 0.5).floor(),
                rgba(self.theme.foreground, 1.0),
                clip,
            );
            let n = self.text(&count.to_string(), UiFont::Sans, 11.0, 400, None);
            let bar_space = (w - label_w - n.width - s(10.0)).max(0.0);
            let bar_w = (bar_space * (*count as f32 / max as f32))
                .round()
                .max(s(2.0));
            let bar_h = s(10.0);
            self.bar(
                Rect::new(
                    x + label_w,
                    y + ((row_h - bar_h) * 0.5).floor(),
                    bar_w,
                    bar_h,
                ),
                clip,
            );
            self.emit(
                &n,
                x + label_w + bar_w + s(6.0),
                y + ((row_h - n.height) * 0.5).floor(),
                rgba(self.theme.ui.text_muted, 1.0),
                clip,
            );
            y += row_h + s(4.0);
        }
        y + s(16.0)
    }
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
