//! Resizable and collapsible left sidebar with extensible sections
//! (`Sessions` in SPEC 07; `Files` added in SPEC 12).

use std::time::Instant;

use winit::window::CursorIcon;

use crate::config::SIDEBAR_WIDTH_RANGE;
use crate::config::theme::Theme;
use crate::event::TabId;
use crate::renderer::Renderer;
use crate::tabs::TabActivity;

use super::anim::{AnimKey, BASE, SLOW};
use super::design::{
    ACTIVITY_DOT, BODY, CAPTION, CONTROL_H, ICON_MD, ICON_SM, INDICATOR, LABEL, RADIUS_MD,
    RADIUS_SM, ROW_H, SIDEBAR_ITEM_H, SPACE, StateAlpha, TypeStyle, WEIGHT_SEMIBOLD,
};
use super::icons::Icon;
use super::layout::{Align, Padding, Rect, Row, rgba};
use super::primitives::{RectInstance, UiDrawList};
use super::state::{HitRegion, SidebarSectionId, UiState, WidgetId};
use super::text::TextCache;
use super::topbar::activity_color;
use super::widgets::{self, Painter};

/// Maximum fraction of the window width the sidebar may occupy.
const MAX_WIDTH_FRACTION: f32 = 0.45;

/// Gap between session rows, in logical pixels.
const ITEM_GAP: f32 = SPACE[1];

/// Clamps a logical sidebar width to `160..=480` and at most 45 % of the
/// window's logical width.
pub fn clamp_width_logical(width_logical: f32, viewport_w_px: f32, scale: f32) -> f32 {
    let (min_w, max_w) = SIDEBAR_WIDTH_RANGE;
    let max_by_window = if scale > 0.0 && viewport_w_px > 0.0 {
        (viewport_w_px / scale) * MAX_WIDTH_FRACTION
    } else {
        max_w
    };
    let upper = max_w.min(max_by_window).max(min_w.min(max_by_window));
    let lower = min_w.min(upper);
    width_logical.clamp(lower, upper)
}

/// One collapsible section inside the sidebar.
#[derive(Debug, Clone)]
pub struct SidebarSection {
    pub id: SidebarSectionId,
    pub title: &'static str,
    pub collapsed: bool,
}

/// Persistent UI state of the sidebar (sections, vertical scroll, hit rects).
#[derive(Debug)]
pub struct SidebarState {
    pub sections: Vec<SidebarSection>,
    pub scroll_y: f32,
    pub max_scroll: f32,
    pub panel_rect: Rect,
    pub list_rect: Rect,
    /// Slots of the session rows (drop targets), not where they slide.
    pub item_rects: Vec<(TabId, Rect)>,
    /// Sessions drawn last frame: a new one appears at its slot at once.
    pub seen: Vec<TabId>,
    /// The active indicator was drawn last frame.
    pub indicator_shown: bool,
}

impl Default for SidebarState {
    fn default() -> Self {
        Self {
            sections: vec![SidebarSection {
                id: SidebarSectionId::Sessions,
                title: "SESSIONS",
                collapsed: false,
            }],
            scroll_y: 0.0,
            max_scroll: 0.0,
            panel_rect: Rect::default(),
            list_rect: Rect::default(),
            item_rects: Vec::new(),
            seen: Vec::new(),
            indicator_shown: false,
        }
    }
}

impl SidebarState {
    pub fn toggle_section(&mut self, id: SidebarSectionId) {
        if let Some(sec) = self.sections.iter_mut().find(|s| s.id == id) {
            sec.collapsed = !sec.collapsed;
        }
    }

    #[cfg(test)]
    pub fn is_collapsed(&self, id: SidebarSectionId) -> bool {
        self.sections
            .iter()
            .find(|s| s.id == id)
            .is_some_and(|s| s.collapsed)
    }

    pub fn scroll_by(&mut self, delta_px: f32) -> bool {
        let next = (self.scroll_y + delta_px).clamp(0.0, self.max_scroll);
        if (next - self.scroll_y).abs() < 0.5 {
            return false;
        }
        self.scroll_y = next;
        true
    }

    pub fn ensure_visible(&mut self, index: usize, count: usize, scale: f32) {
        if count == 0 || self.list_rect.h <= 0.0 {
            return;
        }
        let item_h = (SIDEBAR_ITEM_H * scale).round();
        let gap = (ITEM_GAP * scale).round();
        let top = index as f32 * (item_h + gap);
        let bottom = top + item_h;
        if top < self.scroll_y {
            self.scroll_y = top;
        } else if bottom > self.scroll_y + self.list_rect.h {
            self.scroll_y = (bottom - self.list_rect.h).max(0.0);
        }
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll);
    }

    /// Returns the drop target index when dragging a session row vertically to `y`.
    pub fn drop_index_at(&self, y: f32) -> Option<usize> {
        if self.item_rects.is_empty() {
            return None;
        }
        for (i, (_, rect)) in self.item_rects.iter().enumerate() {
            if y < rect.y + rect.h * 0.5 {
                return Some(i);
            }
        }
        Some(self.item_rects.len() - 1)
    }
}

/// View model for one session row in the sidebar.
pub struct SidebarTabItem<'a> {
    pub id: TabId,
    pub title: &'a str,
    pub cwd: Option<&'a str>,
    pub git_branch: Option<&'a str>,
    pub git_dirty: bool,
    pub icon: Icon,
    pub activity: TabActivity,
    pub active: bool,
    pub renaming: Option<&'a str>,
}

/// Parameters for rendering the sidebar.
pub struct SidebarParams<'a> {
    pub tabs: &'a [SidebarTabItem<'a>],
    pub width_px: f32,
    pub top_y: f32,
    pub bottom_y: f32,
    pub resizing: bool,
    pub dragging_tab: Option<TabId>,
    pub now: Instant,
}

/// `Statistics` row at the foot of the sidebar: chart icon and label.
fn render_stats_entry(
    p: &mut Painter,
    footer: Rect,
    ui_state: &UiState,
    hits: &mut Vec<HitRegion>,
) {
    if footer.h <= 0.0 || footer.w <= 0.0 {
        return;
    }
    let t = *p.tokens();
    let line = p.hairline();
    p.rect(
        Rect::new(footer.x, footer.y, footer.w, line),
        rgba(t.border, 1.0),
        None,
        0.0,
        footer,
    );
    let pad = p.s(SPACE[2]);
    let row_h = p.s(ROW_H).min((footer.h - line).max(0.0));
    let row = Rect::new(
        footer.x + pad,
        footer.y + line + ((footer.h - line - row_h) * 0.5).floor(),
        (footer.w - pad * 2.0).max(0.0),
        row_h,
    );
    let id = WidgetId::SidebarStats;
    widgets::list_row(p, ui_state, hits, row, false, Some(id), footer);
    let color = if ui_state.hovered == Some(id) {
        p.fg(1.0)
    } else {
        rgba(t.text_muted, 1.0)
    };
    let icon_px = p.s(ICON_MD);
    let icon_x = row.x + p.s(SPACE[3]);
    p.icon(
        Icon::Chart,
        Rect::new(icon_x, row.y, icon_px, row.h),
        icon_px,
        color,
        footer,
    );
    let text_x = icon_x + icon_px + p.s(SPACE[3]);
    let label = p.styled("Statistics", BODY, Some((row.right() - text_x).max(8.0)));
    p.emit_centered_y(&label, text_x, row.y, row.h, color, footer);
}

/// Renders the left sidebar panel into `out`, updates `state`, and appends
/// hit regions to `hits`.
#[allow(clippy::too_many_arguments)]
pub fn render_sidebar(
    params: &SidebarParams<'_>,
    state: &mut SidebarState,
    ui_state: &mut UiState,
    theme: &Theme,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    state.item_rects.clear();
    state.panel_rect = Rect::default();
    state.list_rect = Rect::default();

    let h = (params.bottom_y - params.top_y).max(0.0);
    if params.width_px < 1.0 || h <= 0.0 {
        return;
    }
    let mut painter = Painter::new(renderer, text_cache, out, theme, scale);
    let p = &mut painter;
    let t = *p.tokens();
    let now = params.now;

    let panel = Rect::new(0.0, params.top_y, params.width_px, h);
    state.panel_rect = panel;
    let border_w = p.hairline();

    // Level 1 surface; hairline separator on the right (accent while the
    // resize handle is hovered or dragged).
    p.rect(panel, rgba(t.surface, 1.0), None, 0.0, panel);
    let handle_hovered = ui_state.hovered == Some(WidgetId::SidebarResizeHandle) || params.resizing;
    let (sep_w, sep_color) = if handle_hovered {
        (p.s(INDICATOR).max(2.0), rgba(t.accent, 1.0))
    } else {
        (border_w, rgba(t.border, 1.0))
    };
    p.rect(
        Rect::new(panel.right() - sep_w, panel.y, sep_w, panel.h),
        sep_color,
        None,
        0.0,
        panel,
    );

    // Resize handle hit strip straddling the right border.
    let handle_w = p.s(SPACE[3]).max(4.0);
    let handle_rect = Rect::new(
        (panel.right() - handle_w * 0.5).max(panel.x),
        panel.y,
        handle_w,
        panel.h,
    );

    let pad_x = p.s(SPACE[3]);
    let content_w = (panel.w - border_w).max(0.0);

    // Sections (SPEC 07: Sessions).
    let (section_title, sections_collapsed) = state
        .sections
        .iter()
        .find(|s| s.id == SidebarSectionId::Sessions)
        .map_or(("SESSIONS", false), |s| (s.title, s.collapsed));
    let header_rect = Rect::new(panel.x, panel.y + p.s(SPACE[2]), content_w, p.s(ROW_H));
    let header_inner = header_rect.inset(Padding::xy(pad_x, 0.0));
    let mut hrow = Row::new(header_inner, p.s(SPACE[2]), Align::Center);

    // Right of the header: split `+` / `▾`.
    let btn_h = p.s(CONTROL_H).min(header_inner.h);
    let menu_w = p.s(ICON_MD + SPACE[1]);
    let menu_rect = hrow.next_right(menu_w, btn_h);
    let plus_rect = hrow.next_right(btn_h, btn_h);

    // Left: collapse toggle (chevron + "SESSIONS").
    let header_id = WidgetId::SidebarSectionHeader(SidebarSectionId::Sessions);
    let chevron = if sections_collapsed {
        Icon::ChevronRight
    } else {
        Icon::ChevronDown
    };
    let icon_sm = p.s(ICON_SM);
    let chev_slot = hrow.next(icon_sm, icon_sm);
    let header_fg = if ui_state.hovered == Some(header_id) {
        p.fg(1.0)
    } else {
        rgba(t.text_muted, 1.0)
    };
    p.icon(chevron, chev_slot, icon_sm, header_fg, panel);
    let title_area = hrow.remaining_rect();
    if title_area.w > 8.0 {
        let style = TypeStyle {
            weight: WEIGHT_SEMIBOLD,
            ..CAPTION
        };
        let shaped = p.styled(section_title, style, Some(title_area.w));
        p.emit_centered_y(
            &shaped,
            title_area.x,
            title_area.y,
            title_area.h,
            header_fg,
            title_area.intersect(panel),
        );
    }
    let toggle_rect = Rect::new(
        header_inner.x,
        header_rect.y,
        (plus_rect.x - header_inner.x).max(0.0),
        header_rect.h,
    );
    if !toggle_rect.is_empty() {
        hits.push(HitRegion {
            id: header_id,
            rect: toggle_rect,
            cursor: CursorIcon::Pointer,
            tooltip: None,
            enabled: true,
        });
    }

    let btn_radius = p.s(RADIUS_MD);
    for (id, rect, corners) in [
        (
            WidgetId::NewTab,
            plus_rect,
            [btn_radius, 0.0, 0.0, btn_radius],
        ),
        (
            WidgetId::NewTabMenu,
            menu_rect,
            [0.0, btn_radius, btn_radius, 0.0],
        ),
    ] {
        let hover = ui_state.hover_t(id, now);
        if hover > 0.001 {
            let tint = p.fg(StateAlpha::PRESSED * hover);
            p.out.push_rect(RectInstance {
                pos: [rect.x, rect.y],
                size: [rect.w, rect.h],
                color: tint,
                border_color: [0.0; 4],
                clip: panel.clip_array(),
                radius: corners,
                border_width: 0.0,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
        }
        let fg = if ui_state.hovered == Some(id) {
            p.fg(1.0)
        } else {
            rgba(t.text_muted, 1.0)
        };
        let (icon, size) = if id == WidgetId::NewTab {
            (Icon::Plus, p.s(ICON_MD))
        } else {
            (Icon::ChevronDown, icon_sm)
        };
        p.icon(icon, rect, size, fg, panel);
        let tooltip = if id == WidgetId::NewTab {
            "New Tab"
        } else {
            "New Tab with Profile"
        };
        hits.push(HitRegion {
            id,
            rect: rect.intersect(panel),
            cursor: CursorIcon::Pointer,
            tooltip: Some(tooltip.to_owned()),
            enabled: true,
        });
    }

    let list_top = header_rect.bottom() + p.s(SPACE[1]);

    // `Statistics` at the foot (SPEC 09).
    let footer_h = p.s(ROW_H + SPACE[3]);
    let footer = Rect::new(
        panel.x,
        (panel.bottom() - footer_h).max(list_top),
        content_w,
        footer_h,
    );
    render_stats_entry(p, footer, ui_state, hits);

    if sections_collapsed {
        state.seen.clear();
        state.indicator_shown = false;
    } else {
        render_sessions(p, params, state, ui_state, panel, list_top, footer.y, hits);
    }

    // Resize handle last, so it wins along the right border.
    hits.push(HitRegion {
        id: WidgetId::SidebarResizeHandle,
        rect: handle_rect,
        cursor: CursorIcon::ColResize,
        tooltip: None,
        enabled: true,
    });
}

/// The session rows: the active one on `surface_elevated` with a sliding
/// 2 px `accent` indicator on its left, activity dots, close on hover or on
/// the active row, and rows that slide when the list reorders.
#[allow(clippy::too_many_arguments)]
fn render_sessions(
    p: &mut Painter,
    params: &SidebarParams<'_>,
    state: &mut SidebarState,
    ui_state: &mut UiState,
    panel: Rect,
    top: f32,
    footer_y: f32,
    hits: &mut Vec<HitRegion>,
) {
    let t = *p.tokens();
    let now = params.now;
    let content_w = (panel.w - p.hairline()).max(0.0);
    let list_h = (footer_y - top - p.s(SPACE[2])).max(0.0);
    let list_rect = Rect::new(panel.x, top, content_w, list_h);
    state.list_rect = list_rect;

    let item_h = p.s(SIDEBAR_ITEM_H);
    let item_gap = p.s(ITEM_GAP);
    let count = params.tabs.len();
    let total_h = if count == 0 {
        0.0
    } else {
        count as f32 * item_h + (count - 1) as f32 * item_gap
    };
    state.max_scroll = (total_h - list_rect.h).max(0.0);
    state.scroll_y = state.scroll_y.clamp(0.0, state.max_scroll);

    let item_pad_x = p.s(SPACE[2]);
    let radius = p.s(RADIUS_MD);
    let icon_px = p.s(ICON_SM);
    let close_size = p.s(LABEL.line_height + SPACE[1]);
    let row_w = (list_rect.w - item_pad_x * 2.0).max(0.0);

    let seen = std::mem::take(&mut state.seen);
    let mut active_y = None;
    for (i, tab) in params.tabs.iter().enumerate() {
        let target = i as f32 * (item_h + item_gap);
        let snap = !seen.contains(&tab.id) || params.dragging_tab == Some(tab.id);
        let offset =
            ui_state
                .anims
                .slide(AnimKey::SidebarOffset(tab.id.0), target, BASE, snap, now);
        state.seen.push(tab.id);
        let slot = Rect::new(
            list_rect.x + item_pad_x,
            list_rect.y + target - state.scroll_y,
            row_w,
            item_h,
        );
        state.item_rects.push((tab.id, slot));
        if tab.active {
            active_y = Some(target);
        }

        let row_rect = Rect::new(slot.x, list_rect.y + offset - state.scroll_y, row_w, item_h);
        if row_rect.bottom() <= list_rect.y || row_rect.y >= list_rect.bottom() {
            continue;
        }
        let clip = row_rect.intersect(list_rect);
        if clip.is_empty() {
            continue;
        }

        let tab_widget = WidgetId::SidebarTab(tab.id);
        let close_widget = WidgetId::SidebarTabClose(tab.id);
        let hovered =
            ui_state.hovered == Some(tab_widget) || ui_state.hovered == Some(close_widget);
        let hover_t = ui_state.hover_t(tab_widget, now);
        let is_dragged = params.dragging_tab == Some(tab.id);

        if tab.active {
            p.rect(
                row_rect,
                rgba(t.surface_elevated, 1.0),
                None,
                radius,
                list_rect,
            );
        } else if hover_t > 0.001 || is_dragged {
            let a = if is_dragged {
                StateAlpha::SELECTED
            } else {
                StateAlpha::HOVER * hover_t
            };
            let tint = p.fg(a);
            p.rect(row_rect, tint, None, radius, list_rect);
        }
        hits.push(HitRegion {
            id: tab_widget,
            rect: clip,
            cursor: CursorIcon::Pointer,
            tooltip: None,
            enabled: true,
        });

        // Two lines: title (LABEL) over cwd and branch (CAPTION).
        let inner = row_rect.inset(Padding::xy(p.s(SPACE[4]), p.s(SPACE[3])));
        let top_h = p.s(LABEL.line_height).min(inner.h);
        let top_rect = Rect::new(inner.x, inner.y, inner.w, top_h);
        let bot_rect = Rect::new(
            inner.x,
            inner.y + top_h,
            inner.w,
            (inner.h - top_h).max(0.0),
        );

        let mut trow = Row::new(top_rect, p.s(SPACE[2]), Align::Center);
        let icon_slot = trow.next(icon_px, icon_px);
        let icon_fg = if tab.active {
            rgba(t.accent, 1.0)
        } else {
            rgba(t.text_muted, 1.0)
        };
        p.icon(tab.icon, icon_slot, icon_px, icon_fg, clip);

        if !tab.active
            && let Some(color) = activity_color(&t, tab.activity)
        {
            let dot = p.s(ACTIVITY_DOT).max(4.0);
            let slot = trow.next(dot, dot);
            p.rect(slot, rgba(color, 1.0), None, dot * 0.5, clip);
        }

        if tab.active || hovered {
            let close_slot = trow.next_right(close_size, close_size);
            let close_clipped = close_slot.intersect(list_rect);
            if !close_clipped.is_empty() {
                let close_hover = ui_state.hovered == Some(close_widget);
                if close_hover {
                    let tint = p.fg(StateAlpha::SELECTED);
                    let r = p.s(RADIUS_SM);
                    p.rect(close_slot, tint, None, r, clip);
                }
                let fg = if close_hover {
                    p.fg(1.0)
                } else {
                    rgba(t.text_muted, 1.0)
                };
                p.icon(Icon::Close, close_slot, icon_px, fg, clip);
                hits.push(HitRegion {
                    id: close_widget,
                    rect: close_clipped,
                    cursor: CursorIcon::Pointer,
                    tooltip: Some("Close Tab".to_owned()),
                    enabled: true,
                });
            }
        }

        let title_area = trow.remaining_rect();
        if title_area.w > 4.0 {
            if let Some(editing) = tab.renaming {
                let edit_rect =
                    Rect::new(title_area.x, top_rect.y, title_area.w, top_rect.h.max(12.0));
                widgets::field_box(p, edit_rect, true, false, clip);
                let display = format!("{editing}|");
                let pad_in = p.s(SPACE[2]);
                let shaped = p.styled(&display, LABEL, Some((edit_rect.w - pad_in * 2.0).max(4.0)));
                let fg = p.fg(1.0);
                p.emit_centered_y(
                    &shaped,
                    edit_rect.x + pad_in,
                    edit_rect.y,
                    edit_rect.h,
                    fg,
                    edit_rect.intersect(list_rect),
                );
            } else {
                let shaped = p.styled(tab.title, LABEL, Some(title_area.w));
                let fg = if tab.active {
                    p.fg(1.0)
                } else {
                    rgba(t.text_muted, 1.0)
                };
                p.emit_centered_y(
                    &shaped,
                    title_area.x,
                    title_area.y,
                    title_area.h,
                    fg,
                    title_area.intersect(list_rect),
                );
            }
        }

        // Second line: abbreviated cwd (left), git branch (right).
        let mut brow = Row::new(bot_rect, p.s(SPACE[2]), Align::Center);
        if let Some(branch) = tab.git_branch {
            let label = if tab.git_dirty {
                format!("{branch}*")
            } else {
                branch.to_owned()
            };
            let max_w = (bot_rect.w * 0.45).max(32.0);
            let shaped = p.styled(&label, CAPTION, Some(max_w));
            let text_slot = brow.next_right(shaped.width.ceil(), bot_rect.h);
            let git_icon = brow.next_right(icon_px, icon_px);
            let git_fg = if tab.git_dirty {
                rgba(t.warning, 1.0)
            } else {
                rgba(t.text_muted, 1.0)
            };
            p.icon(Icon::GitBranch, git_icon, icon_px, git_fg, clip);
            p.emit_centered_y(
                &shaped,
                text_slot.x,
                text_slot.y,
                text_slot.h,
                git_fg,
                text_slot.intersect(list_rect),
            );
        }
        let cwd_area = brow.remaining_rect();
        if let Some(cwd) = tab.cwd
            && cwd_area.w > 8.0
        {
            let shaped = p.styled(cwd, CAPTION, Some(cwd_area.w));
            let muted = rgba(t.text_muted, 1.0);
            p.emit_centered_y(
                &shaped,
                cwd_area.x,
                cwd_area.y,
                cwd_area.h,
                muted,
                cwd_area.intersect(list_rect),
            );
        }
    }

    // Active session indicator: 2 px of `accent` on the left of the active
    // row, sliding to the new one.
    if let Some(target) = active_y {
        let snap = !state.indicator_shown;
        let y = ui_state
            .anims
            .slide(AnimKey::SidebarIndicator, target, SLOW, snap, now);
        state.indicator_shown = true;
        let w = p.s(INDICATOR).max(1.0);
        let pad = p.s(SPACE[3]);
        if item_h > pad * 2.0 {
            let bar = Rect::new(
                list_rect.x + item_pad_x,
                list_rect.y + y - state.scroll_y + pad,
                w,
                item_h - pad * 2.0,
            );
            p.rect(bar, rgba(t.accent, 1.0), None, w * 0.5, list_rect);
        }
    } else {
        state.indicator_shown = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_width_respects_range_and_45_percent_cap() {
        assert_eq!(clamp_width_logical(100.0, 1200.0, 1.0), 160.0);
        assert_eq!(clamp_width_logical(600.0, 1200.0, 1.0), 480.0);
        // 45% of 800 logical px = 360.
        assert_eq!(clamp_width_logical(450.0, 800.0, 1.0), 360.0);
        // 45% of 800 physical px at 2x scale (400 logical px) = 180.
        assert_eq!(clamp_width_logical(300.0, 800.0, 2.0), 180.0);
    }

    #[test]
    fn sidebar_scroll_and_drop_index() {
        let mut state = SidebarState {
            max_scroll: 200.0,
            item_rects: vec![
                (TabId(1), Rect::new(6.0, 40.0, 200.0, 48.0)),
                (TabId(2), Rect::new(6.0, 90.0, 200.0, 48.0)),
                (TabId(3), Rect::new(6.0, 140.0, 200.0, 48.0)),
            ],
            ..Default::default()
        };
        assert!(state.scroll_by(60.0));
        assert_eq!(state.scroll_y, 60.0);
        assert!(state.scroll_by(500.0));
        assert_eq!(state.scroll_y, 200.0);
        assert_eq!(state.drop_index_at(50.0), Some(0));
        assert_eq!(state.drop_index_at(100.0), Some(1));
        assert_eq!(state.drop_index_at(200.0), Some(2));
    }

    #[test]
    fn toggle_section_collapses_and_expands() {
        let mut state = SidebarState::default();
        assert!(!state.is_collapsed(SidebarSectionId::Sessions));
        state.toggle_section(SidebarSectionId::Sessions);
        assert!(state.is_collapsed(SidebarSectionId::Sessions));
        state.toggle_section(SidebarSectionId::Sessions);
        assert!(!state.is_collapsed(SidebarSectionId::Sessions));
    }
}
