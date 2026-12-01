//! Resizable and collapsible left sidebar with extensible sections
//! (`Sessions` in SPEC 07; `Files` added in SPEC 11).

use std::time::Instant;

use winit::window::CursorIcon;

use crate::config::SIDEBAR_WIDTH_RANGE;
use crate::config::theme::Theme;
use crate::event::TabId;
use crate::renderer::Renderer;
use crate::tabs::TabActivity;

use super::icons::Icon;
use super::layout::{Align, Padding, Rect, Row, rgba};
use super::primitives::{RectInstance, UiDrawList};
use super::state::{HitRegion, SidebarSectionId, UiState, WidgetId};
use super::text::{TextCache, UiFont};

/// Maximum fraction of the window width the sidebar may occupy.
const MAX_WIDTH_FRACTION: f32 = 0.45;

/// Row height of one session item in logical pixels.
const ITEM_HEIGHT_LOGICAL: f32 = 48.0;

/// Header height of a sidebar section in logical pixels.
const HEADER_HEIGHT_LOGICAL: f32 = 30.0;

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
    pub item_rects: Vec<(TabId, Rect)>,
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
        let item_h = (ITEM_HEIGHT_LOGICAL * scale).round();
        let gap = (2.0 * scale).round();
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
#[allow(clippy::too_many_arguments)]
fn render_stats_entry(
    footer: Rect,
    ui_state: &UiState,
    theme: &Theme,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    if footer.h <= 0.0 || footer.w <= 0.0 {
        return;
    }
    let border_w = (1.0 * scale).round().max(1.0);
    out.push_rect(RectInstance::solid(
        [footer.x, footer.y],
        [footer.w, border_w],
        rgba(theme.ui.border, 1.0),
    ));
    let pad = (6.0 * scale).round();
    let row = Rect::new(
        footer.x + pad,
        footer.y + pad * 0.5 + border_w,
        (footer.w - pad * 2.0).max(0.0),
        (footer.h - pad - border_w).max(0.0),
    );
    let hovered = ui_state.hovered == Some(WidgetId::SidebarStats);
    if hovered {
        out.push_rect(RectInstance {
            pos: [row.x, row.y],
            size: [row.w, row.h],
            color: rgba(theme.ui.accent, 0.12),
            border_color: [0.0; 4],
            clip: footer.clip_array(),
            radius: [(6.0 * scale).round(); 4],
            border_width: 0.0,
            shadow_blur: 0.0,
            shadow_offset: [0.0; 2],
            shadow_color: [0.0; 4],
        });
    }
    let color = if hovered {
        rgba(theme.foreground, 1.0)
    } else {
        rgba(theme.ui.text_muted, 1.0)
    };
    let icon_sz = (13.0 * scale).round().max(9.0);
    let icon_x = row.x + (8.0 * scale).round();
    emit_icon(
        Icon::Chart,
        Rect::new(
            icon_x,
            row.y + ((row.h - icon_sz) * 0.5).floor(),
            icon_sz,
            icon_sz,
        ),
        icon_sz,
        color,
        footer.clip_array(),
        renderer,
        text_cache,
        out,
    );
    let label = text_cache
        .shape(
            renderer.fonts_mut(),
            "Statistics",
            UiFont::Sans,
            (12.5 * scale).round().max(9.0),
            400,
            Some((row.right() - icon_x - icon_sz - (16.0 * scale).round()).max(8.0)),
        )
        .clone();
    renderer.emit_ui_text(
        &label,
        [
            icon_x + icon_sz + (8.0 * scale).round(),
            row.y + ((row.h - label.height) * 0.5).floor(),
        ],
        color,
        footer.clip_array(),
        out,
    );
    hits.push(HitRegion {
        id: WidgetId::SidebarStats,
        rect: row,
        cursor: CursorIcon::Pointer,
        tooltip: None,
        enabled: true,
    });
}

/// Renders the left sidebar panel into `out`, updates `state`, and appends
/// hit regions to `hits`.
#[allow(clippy::too_many_arguments)]
pub fn render_sidebar(
    params: &SidebarParams<'_>,
    state: &mut SidebarState,
    ui_state: &UiState,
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

    let panel = Rect::new(0.0, params.top_y, params.width_px, h);
    state.panel_rect = panel;
    let border_w = (1.0 * scale).round().max(1.0);

    // Background + right separator.
    out.push_rect(RectInstance::solid(
        [panel.x, panel.y],
        [panel.w, panel.h],
        rgba(theme.ui.surface, 1.0),
    ));

    let handle_hovered = ui_state.hovered == Some(WidgetId::SidebarResizeHandle) || params.resizing;
    let sep_w = if handle_hovered {
        (2.0 * scale).round().max(2.0)
    } else {
        border_w
    };
    let sep_color = if handle_hovered {
        rgba(theme.ui.accent, 0.9)
    } else {
        rgba(theme.ui.border, 1.0)
    };
    out.push_rect(RectInstance::solid(
        [panel.right() - sep_w, panel.y],
        [sep_w, panel.h],
        sep_color,
    ));

    // Resize handle hit strip straddling the right border.
    let handle_w = (6.0 * scale).round().max(4.0);
    let handle_rect = Rect::new(
        (panel.right() - handle_w * 0.5).max(panel.x),
        panel.y,
        handle_w,
        panel.h,
    );

    let pad_x = (8.0 * scale).round();
    let mut cursor_y = panel.y + (6.0 * scale).round();
    let content_w = (panel.w - border_w).max(0.0);

    // Render extensible sections (SPEC 07: Sessions).
    let (section_title, sections_collapsed) = state
        .sections
        .iter()
        .find(|s| s.id == SidebarSectionId::Sessions)
        .map_or(("SESSIONS", false), |s| (s.title, s.collapsed));
    let header_h = (HEADER_HEIGHT_LOGICAL * scale).round();
    let header_rect = Rect::new(panel.x, cursor_y, content_w, header_h);
    let header_inner = header_rect.inset(Padding::xy(pad_x, 0.0));
    let mut hrow = Row::new(header_inner, (4.0 * scale).round(), Align::Center);

    // Right side of header: split `+` / `▾` button.
    let btn_h = (22.0 * scale).round().min(header_inner.h);
    let menu_w = (16.0 * scale).round();
    let plus_w = (22.0 * scale).round();
    let menu_rect = hrow.next_right(menu_w, btn_h);
    let plus_rect = hrow.next_right(plus_w, btn_h);

    // Left side of header: section collapse toggle (chevron + "SESSIONS").
    let header_id = WidgetId::SidebarSectionHeader(SidebarSectionId::Sessions);
    let chevron = if sections_collapsed {
        Icon::ChevronRight
    } else {
        Icon::ChevronDown
    };
    let chev_size = (12.0 * scale).round().max(8.0);
    let chev_slot = hrow.next(chev_size, chev_size);
    let header_fg = if ui_state.hovered == Some(header_id) {
        rgba(theme.foreground, 0.95)
    } else {
        rgba(theme.ui.text_muted, 0.85)
    };
    emit_icon(
        chevron,
        chev_slot,
        chev_size,
        header_fg,
        panel.clip_array(),
        renderer,
        text_cache,
        out,
    );
    let title_area = hrow.remaining_rect();
    if title_area.w > 8.0 {
        let shaped = text_cache
            .shape(
                renderer.fonts_mut(),
                section_title,
                UiFont::Sans,
                (11.0 * scale).round().max(8.0),
                600,
                Some(title_area.w),
            )
            .clone();
        let ty = title_area.y + ((title_area.h - shaped.height) * 0.5).floor();
        renderer.emit_ui_text(
            &shaped,
            [title_area.x, ty],
            header_fg,
            title_area.intersect(panel).clip_array(),
            out,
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

    // Draw split `+` / `▾` buttons in header.
    let btn_radius = (4.0 * scale).round();
    let plus_hover = ui_state.hover_t(WidgetId::NewTab, params.now);
    let menu_hover = ui_state.hover_t(WidgetId::NewTabMenu, params.now);
    if plus_hover > 0.001 {
        out.push_rect(RectInstance {
            pos: [plus_rect.x, plus_rect.y],
            size: [plus_rect.w, plus_rect.h],
            color: rgba(theme.foreground, 0.10 * plus_hover),
            border_color: [0.0; 4],
            clip: panel.clip_array(),
            radius: [btn_radius, 0.0, 0.0, btn_radius],
            border_width: 0.0,
            shadow_blur: 0.0,
            shadow_offset: [0.0; 2],
            shadow_color: [0.0; 4],
        });
    }
    if menu_hover > 0.001 {
        out.push_rect(RectInstance {
            pos: [menu_rect.x, menu_rect.y],
            size: [menu_rect.w, menu_rect.h],
            color: rgba(theme.foreground, 0.10 * menu_hover),
            border_color: [0.0; 4],
            clip: panel.clip_array(),
            radius: [0.0, btn_radius, btn_radius, 0.0],
            border_width: 0.0,
            shadow_blur: 0.0,
            shadow_offset: [0.0; 2],
            shadow_color: [0.0; 4],
        });
    }
    emit_icon(
        Icon::Plus,
        plus_rect,
        (13.0 * scale).round().max(9.0),
        if ui_state.hovered == Some(WidgetId::NewTab) {
            rgba(theme.foreground, 1.0)
        } else {
            rgba(theme.ui.text_muted, 0.90)
        },
        panel.clip_array(),
        renderer,
        text_cache,
        out,
    );
    emit_icon(
        Icon::ChevronDown,
        menu_rect,
        (11.0 * scale).round().max(8.0),
        if ui_state.hovered == Some(WidgetId::NewTabMenu) {
            rgba(theme.foreground, 1.0)
        } else {
            rgba(theme.ui.text_muted, 0.85)
        },
        panel.clip_array(),
        renderer,
        text_cache,
        out,
    );
    hits.push(HitRegion {
        id: WidgetId::NewTab,
        rect: plus_rect.intersect(panel),
        cursor: CursorIcon::Pointer,
        tooltip: Some("New Tab".to_owned()),
        enabled: true,
    });
    hits.push(HitRegion {
        id: WidgetId::NewTabMenu,
        rect: menu_rect.intersect(panel),
        cursor: CursorIcon::Pointer,
        tooltip: Some("New Tab with Profile".to_owned()),
        enabled: true,
    });

    cursor_y = header_rect.bottom() + (2.0 * scale).round();

    // `Statistics` entry at the foot (SPEC 09).
    let footer_h = (34.0 * scale).round();
    let footer = Rect::new(
        panel.x,
        (panel.bottom() - footer_h).max(cursor_y),
        content_w,
        footer_h,
    );
    render_stats_entry(
        footer, ui_state, theme, scale, renderer, text_cache, out, hits,
    );

    // Vertical session list.
    if !sections_collapsed {
        let list_h = (footer.y - cursor_y - (6.0 * scale).round()).max(0.0);
        let list_rect = Rect::new(panel.x, cursor_y, content_w, list_h);
        state.list_rect = list_rect;

        let item_h = (ITEM_HEIGHT_LOGICAL * scale).round();
        let item_gap = (2.0 * scale).round();
        let count = params.tabs.len();
        let total_h = if count == 0 {
            0.0
        } else {
            count as f32 * item_h + (count - 1) as f32 * item_gap
        };
        state.max_scroll = (total_h - list_rect.h).max(0.0);
        state.scroll_y = state.scroll_y.clamp(0.0, state.max_scroll);

        let item_pad_x = (6.0 * scale).round();
        let item_radius = (6.0 * scale).round();
        let icon_size = (13.0 * scale).round().max(9.0);
        let close_size = (16.0 * scale).round();
        let title_font = (12.5 * scale).round().max(9.0);
        let sub_font = (11.0 * scale).round().max(8.0);

        for (i, tab) in params.tabs.iter().enumerate() {
            let iy = list_rect.y + i as f32 * (item_h + item_gap) - state.scroll_y;
            let row_rect = Rect::new(
                list_rect.x + item_pad_x,
                iy,
                (list_rect.w - item_pad_x * 2.0).max(0.0),
                item_h,
            );
            state.item_rects.push((tab.id, row_rect));

            if row_rect.bottom() <= list_rect.y || row_rect.y >= list_rect.bottom() {
                continue;
            }
            let clipped = row_rect.intersect(list_rect);
            if clipped.is_empty() {
                continue;
            }
            let clip = clipped.clip_array();

            let tab_widget = WidgetId::SidebarTab(tab.id);
            let close_widget = WidgetId::SidebarTabClose(tab.id);
            let hovered =
                ui_state.hovered == Some(tab_widget) || ui_state.hovered == Some(close_widget);
            let hover_t = ui_state.hover_t(tab_widget, params.now);
            let is_dragged = params.dragging_tab == Some(tab.id);

            if tab.active {
                out.push_rect(RectInstance {
                    pos: [row_rect.x, row_rect.y],
                    size: [row_rect.w, row_rect.h],
                    color: rgba(theme.ui.surface_elevated, 1.0),
                    border_color: rgba(theme.ui.border, 0.7),
                    clip: list_rect.clip_array(),
                    radius: [item_radius; 4],
                    border_width: border_w,
                    shadow_blur: 0.0,
                    shadow_offset: [0.0; 2],
                    shadow_color: [0.0; 4],
                });
                let accent_w = (2.5 * scale).round().max(2.0);
                let accent_pad = (6.0 * scale).round();
                if row_rect.h > accent_pad * 2.0 {
                    out.push_rect(RectInstance {
                        pos: [row_rect.x, row_rect.y + accent_pad],
                        size: [accent_w, row_rect.h - accent_pad * 2.0],
                        color: rgba(theme.ui.accent, 1.0),
                        border_color: [0.0; 4],
                        clip: list_rect.clip_array(),
                        radius: [accent_w * 0.5; 4],
                        border_width: 0.0,
                        shadow_blur: 0.0,
                        shadow_offset: [0.0; 2],
                        shadow_color: [0.0; 4],
                    });
                }
            } else if hover_t > 0.001 || is_dragged {
                let bg_a = if is_dragged { 0.14 } else { 0.07 * hover_t };
                out.push_rect(RectInstance {
                    pos: [row_rect.x, row_rect.y],
                    size: [row_rect.w, row_rect.h],
                    color: rgba(theme.foreground, bg_a),
                    border_color: [0.0; 4],
                    clip: list_rect.clip_array(),
                    radius: [item_radius; 4],
                    border_width: 0.0,
                    shadow_blur: 0.0,
                    shadow_offset: [0.0; 2],
                    shadow_color: [0.0; 4],
                });
            }

            hits.push(HitRegion {
                id: tab_widget,
                rect: clipped,
                cursor: CursorIcon::Pointer,
                tooltip: None,
                enabled: true,
            });

            // Two-line content layout inside row_rect.
            let inner = row_rect.inset(Padding::xy((8.0 * scale).round(), (5.0 * scale).round()));
            let top_h = (inner.h * 0.54).floor();
            let top_rect = Rect::new(inner.x, inner.y, inner.w, top_h);
            let bot_rect = Rect::new(
                inner.x,
                inner.y + top_h,
                inner.w,
                (inner.h - top_h).max(0.0),
            );

            // Top line: profile icon, optional activity dot, title (or rename input), close button.
            let mut trow = Row::new(top_rect, (5.0 * scale).round(), Align::Center);
            let icon_slot = trow.next(icon_size, icon_size);
            emit_icon(
                tab.icon,
                icon_slot,
                icon_size,
                if tab.active {
                    rgba(theme.ui.accent, 1.0)
                } else {
                    rgba(theme.ui.text_muted, 0.85)
                },
                clip,
                renderer,
                text_cache,
                out,
            );

            if !tab.active && tab.activity != TabActivity::None {
                let dot_size = (6.0 * scale).round().max(4.0);
                let dot_slot = trow.next(dot_size, dot_size);
                let dot_color = match tab.activity {
                    TabActivity::Running => rgba(theme.ui.accent, 1.0),
                    TabActivity::Finished { ok: true } => rgba(theme.ui.success, 1.0),
                    TabActivity::Finished { ok: false } => rgba(theme.ui.error, 1.0),
                    TabActivity::None => [0.0; 4],
                };
                out.push_rect(RectInstance {
                    pos: [dot_slot.x, dot_slot.y],
                    size: [dot_slot.w, dot_slot.h],
                    color: dot_color,
                    border_color: [0.0; 4],
                    clip,
                    radius: [dot_size * 0.5; 4],
                    border_width: 0.0,
                    shadow_blur: 0.0,
                    shadow_offset: [0.0; 2],
                    shadow_color: [0.0; 4],
                });
            }

            if tab.active || hovered {
                let close_slot = trow.next_right(close_size, close_size);
                let close_clipped = close_slot.intersect(list_rect);
                if !close_clipped.is_empty() {
                    let close_hover = ui_state.hovered == Some(close_widget);
                    if close_hover {
                        out.push_rect(RectInstance {
                            pos: [close_slot.x, close_slot.y],
                            size: [close_slot.w, close_slot.h],
                            color: rgba(theme.foreground, 0.12),
                            border_color: [0.0; 4],
                            clip,
                            radius: [(4.0 * scale).round(); 4],
                            border_width: 0.0,
                            shadow_blur: 0.0,
                            shadow_offset: [0.0; 2],
                            shadow_color: [0.0; 4],
                        });
                    }
                    emit_icon(
                        Icon::Close,
                        close_slot,
                        (11.0 * scale).round().max(8.0),
                        if close_hover {
                            rgba(theme.foreground, 1.0)
                        } else {
                            rgba(theme.ui.text_muted, 0.85)
                        },
                        clip,
                        renderer,
                        text_cache,
                        out,
                    );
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
                    out.push_rect(RectInstance {
                        pos: [edit_rect.x, edit_rect.y],
                        size: [edit_rect.w, edit_rect.h],
                        color: rgba(theme.background, 1.0),
                        border_color: rgba(theme.ui.accent, 1.0),
                        clip,
                        radius: [(3.0 * scale).round(); 4],
                        border_width: border_w,
                        shadow_blur: 0.0,
                        shadow_offset: [0.0; 2],
                        shadow_color: [0.0; 4],
                    });
                    let display = format!("{editing}|");
                    let pad_in = (4.0 * scale).round();
                    let shaped = text_cache
                        .shape(
                            renderer.fonts_mut(),
                            &display,
                            UiFont::Sans,
                            title_font,
                            400,
                            Some((edit_rect.w - pad_in * 2.0).max(4.0)),
                        )
                        .clone();
                    let ty = edit_rect.y + ((edit_rect.h - shaped.height) * 0.5).floor();
                    renderer.emit_ui_text(
                        &shaped,
                        [edit_rect.x + pad_in, ty],
                        rgba(theme.foreground, 1.0),
                        edit_rect.intersect(list_rect).clip_array(),
                        out,
                    );
                } else {
                    let shaped = text_cache
                        .shape(
                            renderer.fonts_mut(),
                            tab.title,
                            UiFont::Sans,
                            title_font,
                            if tab.active { 500 } else { 400 },
                            Some(title_area.w),
                        )
                        .clone();
                    let ty = title_area.y + ((title_area.h - shaped.height) * 0.5).floor();
                    renderer.emit_ui_text(
                        &shaped,
                        [title_area.x, ty],
                        if tab.active {
                            rgba(theme.foreground, 1.0)
                        } else {
                            rgba(theme.ui.text_muted, 0.95)
                        },
                        title_area.intersect(list_rect).clip_array(),
                        out,
                    );
                }
            }

            // Bottom line: abbreviated cwd (left) + git branch (right).
            let mut brow = Row::new(bot_rect, (6.0 * scale).round(), Align::Center);
            if let Some(branch) = tab.git_branch {
                let branch_label = if tab.git_dirty {
                    format!("{branch}*")
                } else {
                    branch.to_owned()
                };
                let max_branch_w = (bot_rect.w * 0.45).max(32.0);
                let shaped = text_cache
                    .shape(
                        renderer.fonts_mut(),
                        &branch_label,
                        UiFont::Sans,
                        sub_font,
                        500,
                        Some(max_branch_w),
                    )
                    .clone();
                let git_icon_sz = (10.5 * scale).round().max(8.0);
                let text_slot = brow.next_right(shaped.width.ceil(), bot_rect.h);
                let icon_slot = brow.next_right(git_icon_sz, git_icon_sz);
                let git_fg = if tab.git_dirty {
                    rgba(theme.ui.warning, 0.95)
                } else {
                    rgba(theme.ui.accent, 0.90)
                };
                emit_icon(
                    Icon::GitBranch,
                    icon_slot,
                    git_icon_sz,
                    git_fg,
                    clip,
                    renderer,
                    text_cache,
                    out,
                );
                let ty = text_slot.y + ((text_slot.h - shaped.height) * 0.5).floor();
                renderer.emit_ui_text(
                    &shaped,
                    [text_slot.x, ty],
                    git_fg,
                    text_slot.intersect(list_rect).clip_array(),
                    out,
                );
            }
            let cwd_area = brow.remaining_rect();
            if let Some(cwd) = tab.cwd
                && cwd_area.w > 8.0
            {
                let shaped = text_cache
                    .shape(
                        renderer.fonts_mut(),
                        cwd,
                        UiFont::Sans,
                        sub_font,
                        400,
                        Some(cwd_area.w),
                    )
                    .clone();
                let ty = cwd_area.y + ((cwd_area.h - shaped.height) * 0.5).floor();
                renderer.emit_ui_text(
                    &shaped,
                    [cwd_area.x, ty],
                    rgba(theme.ui.text_muted, 0.75),
                    cwd_area.intersect(list_rect).clip_array(),
                    out,
                );
            }
        }
    }

    // Register resize handle last so it wins along the right border.
    hits.push(HitRegion {
        id: WidgetId::SidebarResizeHandle,
        rect: handle_rect,
        cursor: CursorIcon::ColResize,
        tooltip: None,
        enabled: true,
    });
}

#[allow(clippy::too_many_arguments)]
fn emit_icon(
    icon: Icon,
    slot: Rect,
    size: f32,
    color: [f32; 4],
    clip: [f32; 4],
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
) {
    let mut buf = [0u8; 4];
    let icon_str = icon.codepoint().encode_utf8(&mut buf);
    let shaped = text_cache
        .shape(
            renderer.fonts_mut(),
            icon_str,
            UiFont::Icon,
            size,
            400,
            None,
        )
        .clone();
    let ix = slot.x + ((slot.w - shaped.width) * 0.5).floor();
    let iy = slot.y + ((slot.h - shaped.height) * 0.5).floor();
    renderer.emit_ui_text(&shaped, [ix, iy], color, clip, out);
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
