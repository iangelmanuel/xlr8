//! Unified window top bar: sidebar toggle button, horizontal tab strip (with
//! profile icon, title, inline rename, background activity indicator, close
//! button, drag-to-reorder and horizontal overflow scroll), split `+` / `▾`
//! new-tab button, action buttons (Files, Browser, Settings), and macOS
//! transparent titlebar integration. With custom decorations (SPEC 12) it
//! is the window's title bar: the window buttons sit at its right and a
//! free drag zone is always kept right of `+`.

use std::time::Instant;

use winit::window::CursorIcon;

use crate::config::theme::Theme;
use crate::event::TabId;
use crate::renderer::Renderer;
use crate::tabs::TabActivity;

use super::chrome;
use super::design::TITLEBAR_H;
use super::icons::Icon;
use super::layout::{Align, Padding, Rect, Row, rgba};
use super::primitives::{RectInstance, UiDrawList};
use super::state::{HitRegion, TopbarAction, UiState, WidgetId};
use super::text::{TextCache, UiFont};

/// Minimum and maximum width of a horizontal tab, in logical pixels.
const MIN_TAB_W_LOGICAL: f32 = 110.0;
const MAX_TAB_W_LOGICAL: f32 = 200.0;

/// Left margin reserved on macOS for the native window traffic-light buttons,
/// in logical pixels.
#[cfg(target_os = "macos")]
const MACOS_TRAFFIC_LIGHT_INSET: f32 = 78.0;

/// Physical pixel height of the top bar for effective scale `scale`
/// (`ui_scale * window_scale`).
pub fn height_px(scale: f32) -> f32 {
    (TITLEBAR_H * scale).round().max(24.0)
}

/// Resolves the primary text shown in the top bar:
/// `OSC 0/2 title` → `abbreviated cwd` → `active profile name` → `"xlr8"`.
pub fn resolve_title(
    osc_title: Option<&str>,
    cwd_display: Option<&str>,
    profile_name: &str,
) -> String {
    if let Some(title) = osc_title.map(str::trim).filter(|s| !s.is_empty()) {
        return title.to_owned();
    }
    if let Some(cwd) = cwd_display.map(str::trim).filter(|s| !s.is_empty()) {
        return cwd.to_owned();
    }
    let prof = profile_name.trim();
    if !prof.is_empty() {
        return prof.to_owned();
    }
    "xlr8".to_owned()
}

/// View model for one tab rendered in the horizontal tab strip.
pub struct TabItem<'a> {
    pub id: TabId,
    pub title: &'a str,
    pub icon: Icon,
    pub activity: TabActivity,
    pub active: bool,
    /// When `Some`, this tab is being renamed inline and displays this buffer.
    pub renaming: Option<&'a str>,
}

/// Persistent scroll and layout state of the horizontal tab strip.
#[derive(Debug, Default)]
pub struct TabBarLayout {
    pub scroll_x: f32,
    pub max_scroll: f32,
    pub strip_rect: Rect,
    pub tab_rects: Vec<(TabId, Rect)>,
}

impl TabBarLayout {
    /// Scrolls the strip horizontally by `delta_px`, returning `true` if the
    /// scroll offset changed.
    pub fn scroll_by(&mut self, delta_px: f32) -> bool {
        let next = (self.scroll_x + delta_px).clamp(0.0, self.max_scroll);
        if (next - self.scroll_x).abs() < 0.5 {
            return false;
        }
        self.scroll_x = next;
        true
    }

    /// Adjusts `scroll_x` so the tab at `index` (out of `count` tabs) is
    /// visible inside the last known strip width.
    pub fn ensure_visible(&mut self, index: usize, count: usize, scale: f32) {
        if count == 0 || self.strip_rect.w <= 0.0 {
            return;
        }
        let gap = (4.0 * scale).round();
        let tab_w = compute_tab_width(self.strip_rect.w, count, gap, scale);
        let left = index as f32 * (tab_w + gap);
        let right = left + tab_w;
        if left < self.scroll_x {
            self.scroll_x = left;
        } else if right > self.scroll_x + self.strip_rect.w {
            self.scroll_x = (right - self.strip_rect.w).max(0.0);
        }
        self.scroll_x = self.scroll_x.clamp(0.0, self.max_scroll);
    }

    /// Returns the drop target index when dragging a tab to physical `x`.
    pub fn drop_index_at(&self, x: f32) -> Option<usize> {
        if self.tab_rects.is_empty() {
            return None;
        }
        for (i, (_, rect)) in self.tab_rects.iter().enumerate() {
            if x < rect.x + rect.w * 0.5 {
                return Some(i);
            }
        }
        Some(self.tab_rects.len() - 1)
    }
}

fn compute_tab_width(avail_w: f32, count: usize, gap: f32, scale: f32) -> f32 {
    let min_w = (MIN_TAB_W_LOGICAL * scale).round();
    let max_w = (MAX_TAB_W_LOGICAL * scale).round();
    if count == 0 {
        return max_w;
    }
    let total_gaps = gap * count.saturating_sub(1) as f32;
    let equal = ((avail_w - total_gaps) / count as f32).floor();
    equal.clamp(min_w, max_w)
}

/// Parameters controlling top bar layout and animation state.
pub struct TopbarParams<'a> {
    pub title: &'a str,
    pub tabs: &'a [TabItem<'a>],
    pub show_sidebar_toggle: bool,
    pub sidebar_open: bool,
    /// Animated opacity (`0.0..=1.0`) of the horizontal tab strip.
    pub tab_bar_opacity: f32,
    pub dragging_tab: Option<TabId>,
    pub now: Instant,
    /// `Some` with custom decorations: draw the window buttons.
    pub window_buttons: Option<WindowButtons>,
}

/// State of the window buttons of a custom title bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowButtons {
    pub maximized: bool,
    /// Hover of the maximize button reported by the OS (Windows snap
    /// layouts, where it is non-client).
    pub max_hovered: bool,
}

/// Renders the unified top bar into `out`, updates `tab_layout` and appends
/// interactive/tooltip hit regions to `hits`.
#[allow(clippy::too_many_arguments)]
pub fn render_topbar(
    params: &TopbarParams<'_>,
    tab_layout: &mut TabBarLayout,
    ui_state: &UiState,
    theme: &Theme,
    viewport_w: f32,
    bar_h: f32,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    tab_layout.tab_rects.clear();
    tab_layout.strip_rect = Rect::default();
    if bar_h <= 0.0 || viewport_w <= 0.0 {
        return;
    }
    let bar = Rect::new(0.0, 0.0, viewport_w, bar_h);
    let border_h = (1.0 * scale).round().max(1.0);

    // Background + 1 px bottom separator.
    out.push_rect(RectInstance::solid(
        [bar.x, bar.y],
        [bar.w, bar.h],
        rgba(theme.ui.surface, 1.0),
    ));
    out.push_rect(RectInstance::solid(
        [bar.x, bar.bottom() - border_h],
        [bar.w, border_h],
        rgba(theme.ui.border, 1.0),
    ));

    let pad_x = (8.0 * scale).round();
    #[cfg(target_os = "macos")]
    let left_pad = (MACOS_TRAFFIC_LIGHT_INSET * scale).round() + pad_x;
    #[cfg(not(target_os = "macos"))]
    let left_pad = pad_x;

    let buttons_w = if params.window_buttons.is_some() {
        chrome::window_buttons_width(Rect::new(0.0, 0.0, bar.w, bar.h))
    } else {
        0.0
    };
    let inner = bar.inset(Padding {
        top: 0.0,
        right: pad_x + buttons_w,
        bottom: border_h,
        left: left_pad,
    });
    let gap = (4.0 * scale).round();
    let mut row = Row::new(inner, gap, Align::Center);

    let btn_size = (24.0 * scale).round().min(inner.h);
    let icon_size = (14.0 * scale).round().max(10.0);
    let radius = (5.0 * scale).round();

    // Left: sidebar toggle button (visible in "both" and "sidebar" modes).
    if params.show_sidebar_toggle {
        let slot = row.next(btn_size, btn_size);
        let id = WidgetId::SidebarToggle;
        let hover_t = ui_state.hover_t(id, params.now);
        let active_bg = if params.sidebar_open { 0.08 } else { 0.0 };
        let bg_alpha = (active_bg + 0.08 * hover_t).min(0.20);
        if bg_alpha > 0.001 {
            out.push_rect(RectInstance {
                pos: [slot.x, slot.y],
                size: [slot.w, slot.h],
                color: rgba(theme.foreground, bg_alpha),
                border_color: [0.0; 4],
                clip: bar.clip_array(),
                radius: [radius; 4],
                border_width: 0.0,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
        }
        let fg = if params.sidebar_open || ui_state.hovered == Some(id) {
            rgba(theme.foreground, 0.95)
        } else {
            rgba(theme.ui.text_muted, 0.90)
        };
        emit_icon(
            Icon::PanelLeft,
            slot,
            icon_size,
            fg,
            bar.clip_array(),
            renderer,
            text_cache,
            out,
        );
        hits.push(HitRegion {
            id,
            rect: slot,
            cursor: CursorIcon::Pointer,
            tooltip: Some("Toggle Sidebar".to_owned()),
            enabled: true,
        });
    }

    // Right-aligned action buttons (right-to-left order); Files and Browser
    // are disabled placeholders until SPEC 12/13.
    let actions = [
        (TopbarAction::Settings, Icon::Settings, "Settings", true),
        (
            TopbarAction::Browser,
            Icon::Globe,
            "Browser — coming soon",
            false,
        ),
        (
            TopbarAction::Files,
            Icon::Folder,
            "Files — coming soon",
            false,
        ),
    ];
    let disabled_fg = rgba(theme.ui.text_muted, 0.50);
    let enabled_fg = rgba(theme.foreground, 0.80);
    let hover_bg = rgba(theme.foreground, 0.05);

    for (action, icon, tooltip, enabled) in actions {
        let slot = row.next_right(btn_size, btn_size);
        let id = WidgetId::TopbarAction(action);
        if ui_state.hovered == Some(id) {
            out.push_rect(RectInstance {
                pos: [slot.x, slot.y],
                size: [slot.w, slot.h],
                color: hover_bg,
                border_color: [0.0; 4],
                clip: bar.clip_array(),
                radius: [radius; 4],
                border_width: 0.0,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
        }
        emit_icon(
            icon,
            slot,
            icon_size,
            if enabled { enabled_fg } else { disabled_fg },
            bar.clip_array(),
            renderer,
            text_cache,
            out,
        );
        hits.push(HitRegion {
            id,
            rect: slot,
            cursor: if enabled {
                CursorIcon::Pointer
            } else {
                CursorIcon::Default
            },
            tooltip: Some(tooltip.into()),
            enabled,
        });
    }

    if let Some(buttons) = params.window_buttons {
        let mut p = super::widgets::Painter::new(renderer, text_cache, out, theme, scale);
        chrome::draw_window_buttons(
            &mut p,
            ui_state,
            hits,
            bar,
            buttons.maximized,
            buttons.max_hovered,
        );
    }

    let mut center = row.remaining_rect();
    if params.window_buttons.is_some() {
        // A free drag zone is always left right of the tabs and `+`.
        center.w = (center.w - (chrome::MIN_DRAG_ZONE * scale).round()).max(0.0);
    }
    if center.w <= 8.0 {
        return;
    }

    let tab_alpha = params.tab_bar_opacity.clamp(0.0, 1.0);

    // Title view (when tabs are hidden or fading out).
    if tab_alpha < 0.99 {
        let title_alpha = 1.0 - tab_alpha;
        let font_size = (13.0 * scale).round().max(9.0);
        let shaped = text_cache
            .shape(
                renderer.fonts_mut(),
                params.title,
                UiFont::Sans,
                font_size,
                500,
                Some(center.w),
            )
            .clone();
        let ty = center.y + ((center.h - shaped.height) * 0.5).floor();
        renderer.emit_ui_text(
            &shaped,
            [center.x + (4.0 * scale).round(), ty],
            rgba(theme.foreground, title_alpha),
            center.clip_array(),
            out,
        );
    }

    // Horizontal tab strip + split `+` / `▾` button (when visible or fading in).
    if tab_alpha > 0.01 {
        render_tab_strip(
            params, tab_layout, center, tab_alpha, ui_state, theme, scale, renderer, text_cache,
            out, hits,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_tab_strip(
    params: &TopbarParams<'_>,
    tab_layout: &mut TabBarLayout,
    center: Rect,
    alpha: f32,
    ui_state: &UiState,
    theme: &Theme,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    let gap = (4.0 * scale).round();
    let plus_w = (24.0 * scale).round();
    let menu_w = (16.0 * scale).round();
    let split_h = (24.0 * scale).round().min(center.h);
    let split_w = plus_w + menu_w + (1.0 * scale).round().max(1.0);

    let max_strip_w = (center.w - split_w - gap).max(0.0);
    let count = params.tabs.len();
    let tab_w = compute_tab_width(max_strip_w, count, gap, scale);
    let total_w = if count == 0 {
        0.0
    } else {
        count as f32 * tab_w + (count - 1) as f32 * gap
    };
    tab_layout.max_scroll = (total_w - max_strip_w).max(0.0);
    tab_layout.scroll_x = tab_layout.scroll_x.clamp(0.0, tab_layout.max_scroll);

    let strip_w = total_w.min(max_strip_w);
    let strip = Rect::new(center.x, center.y, strip_w, center.h);
    tab_layout.strip_rect = Rect::new(center.x, center.y, max_strip_w, center.h);

    let tab_h = (26.0 * scale).round().min(center.h);
    let tab_y = center.y + ((center.h - tab_h) * 0.5).floor();
    let tab_radius = (6.0 * scale).round();
    let icon_size = (13.0 * scale).round().max(9.0);
    let close_size = (16.0 * scale).round();
    let font_size = (12.0 * scale).round().max(9.0);
    let inner_pad = (8.0 * scale).round();
    let item_gap = (5.0 * scale).round();

    for (i, tab) in params.tabs.iter().enumerate() {
        let tx = strip.x + i as f32 * (tab_w + gap) - tab_layout.scroll_x;
        let rect = Rect::new(tx, tab_y, tab_w, tab_h);
        tab_layout.tab_rects.push((tab.id, rect));

        if rect.right() <= strip.x || rect.x >= strip.right() {
            continue;
        }
        let clipped_rect = rect.intersect(strip);
        if clipped_rect.is_empty() {
            continue;
        }
        let clip = clipped_rect.clip_array();

        let tab_widget = WidgetId::Tab(tab.id);
        let close_widget = WidgetId::TabClose(tab.id);
        let hovered =
            ui_state.hovered == Some(tab_widget) || ui_state.hovered == Some(close_widget);
        let hover_t = ui_state.hover_t(tab_widget, params.now);
        let is_dragged = params.dragging_tab == Some(tab.id);

        // Tab background.
        if tab.active {
            out.push_rect(RectInstance {
                pos: [rect.x, rect.y],
                size: [rect.w, rect.h],
                color: rgba(theme.ui.surface_elevated, alpha),
                border_color: rgba(theme.ui.border, 0.7 * alpha),
                clip: strip.clip_array(),
                radius: [tab_radius; 4],
                border_width: (1.0 * scale).round().max(1.0),
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
            // Subtle bottom accent indicator.
            let accent_h = (2.0 * scale).round().max(1.0);
            let accent_pad = (8.0 * scale).round();
            if rect.w > accent_pad * 2.0 {
                out.push_rect(RectInstance {
                    pos: [rect.x + accent_pad, rect.bottom() - accent_h],
                    size: [rect.w - accent_pad * 2.0, accent_h],
                    color: rgba(theme.ui.accent, alpha),
                    border_color: [0.0; 4],
                    clip: strip.clip_array(),
                    radius: [accent_h * 0.5; 4],
                    border_width: 0.0,
                    shadow_blur: 0.0,
                    shadow_offset: [0.0; 2],
                    shadow_color: [0.0; 4],
                });
            }
        } else if hover_t > 0.001 || is_dragged {
            let bg_a = if is_dragged { 0.14 } else { 0.07 * hover_t };
            out.push_rect(RectInstance {
                pos: [rect.x, rect.y],
                size: [rect.w, rect.h],
                color: rgba(theme.foreground, bg_a * alpha),
                border_color: [0.0; 4],
                clip: strip.clip_array(),
                radius: [tab_radius; 4],
                border_width: 0.0,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
        }

        // Register tab body hit region first (close button registers on top).
        hits.push(HitRegion {
            id: tab_widget,
            rect: clipped_rect,
            cursor: CursorIcon::Pointer,
            tooltip: Some(tab.title.to_owned()),
            enabled: true,
        });

        let content = rect.inset(Padding::xy(inner_pad, 0.0));
        let mut inner_row = Row::new(content, item_gap, Align::Center);

        // Profile icon.
        let icon_slot = inner_row.next(icon_size, icon_size);
        let icon_fg = if tab.active {
            rgba(theme.ui.accent, alpha)
        } else {
            rgba(theme.ui.text_muted, 0.85 * alpha)
        };
        emit_icon(
            tab.icon, icon_slot, icon_size, icon_fg, clip, renderer, text_cache, out,
        );

        // Background activity dot (inactive tabs only).
        if !tab.active && tab.activity != TabActivity::None {
            let dot_size = (6.0 * scale).round().max(4.0);
            let dot_slot = inner_row.next(dot_size, dot_size);
            let dot_color = match tab.activity {
                TabActivity::Running => rgba(theme.ui.accent, alpha),
                TabActivity::Finished { ok: true } => rgba(theme.ui.success, alpha),
                TabActivity::Finished { ok: false } => rgba(theme.ui.error, alpha),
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

        // Close button (`×`) on the right (shown on active or hovered tab).
        let show_close = tab.active || hovered;
        if show_close {
            let close_slot = inner_row.next_right(close_size, close_size);
            let close_clipped = close_slot.intersect(strip);
            if !close_clipped.is_empty() {
                let close_hover = ui_state.hovered == Some(close_widget);
                if close_hover {
                    out.push_rect(RectInstance {
                        pos: [close_slot.x, close_slot.y],
                        size: [close_slot.w, close_slot.h],
                        color: rgba(theme.foreground, 0.12 * alpha),
                        border_color: [0.0; 4],
                        clip,
                        radius: [(4.0 * scale).round(); 4],
                        border_width: 0.0,
                        shadow_blur: 0.0,
                        shadow_offset: [0.0; 2],
                        shadow_color: [0.0; 4],
                    });
                }
                let close_fg = if close_hover {
                    rgba(theme.foreground, alpha)
                } else {
                    rgba(theme.ui.text_muted, 0.85 * alpha)
                };
                emit_icon(
                    Icon::Close,
                    close_slot,
                    (11.0 * scale).round().max(8.0),
                    close_fg,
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

        // Title text or inline rename input box.
        let text_area = inner_row.remaining_rect();
        if text_area.w > 4.0 {
            if let Some(editing) = tab.renaming {
                let edit_rect = Rect::new(
                    text_area.x,
                    rect.y + (3.0 * scale).round(),
                    text_area.w,
                    (rect.h - (6.0 * scale).round()).max(12.0),
                );
                out.push_rect(RectInstance {
                    pos: [edit_rect.x, edit_rect.y],
                    size: [edit_rect.w, edit_rect.h],
                    color: rgba(theme.background, alpha),
                    border_color: rgba(theme.ui.accent, alpha),
                    clip,
                    radius: [(3.0 * scale).round(); 4],
                    border_width: (1.0 * scale).round().max(1.0),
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
                        font_size,
                        400,
                        Some((edit_rect.w - pad_in * 2.0).max(4.0)),
                    )
                    .clone();
                let ty = edit_rect.y + ((edit_rect.h - shaped.height) * 0.5).floor();
                renderer.emit_ui_text(
                    &shaped,
                    [edit_rect.x + pad_in, ty],
                    rgba(theme.foreground, alpha),
                    edit_rect.intersect(strip).clip_array(),
                    out,
                );
            } else {
                let shaped = text_cache
                    .shape(
                        renderer.fonts_mut(),
                        tab.title,
                        UiFont::Sans,
                        font_size,
                        if tab.active { 500 } else { 400 },
                        Some(text_area.w),
                    )
                    .clone();
                let ty = text_area.y + ((text_area.h - shaped.height) * 0.5).floor();
                let fg = if tab.active {
                    rgba(theme.foreground, alpha)
                } else {
                    rgba(theme.ui.text_muted, 0.92 * alpha)
                };
                renderer.emit_ui_text(
                    &shaped,
                    [text_area.x, ty],
                    fg,
                    text_area.intersect(strip).clip_array(),
                    out,
                );
            }
        }
    }

    // Split `+` / `▾` button immediately to the right of the tab strip.
    let split_x = if strip.w > 0.0 {
        strip.right() + gap
    } else {
        center.x
    };
    let split_y = center.y + ((center.h - split_h) * 0.5).floor();
    let split_rect = Rect::new(split_x, split_y, split_w, split_h);
    let plus_rect = Rect::new(split_x, split_y, plus_w, split_h);
    let sep_w = (1.0 * scale).round().max(1.0);
    let menu_rect = Rect::new(plus_rect.right() + sep_w, split_y, menu_w, split_h);
    let btn_radius = (5.0 * scale).round();

    let plus_hover = ui_state.hover_t(WidgetId::NewTab, params.now);
    let menu_hover = ui_state.hover_t(WidgetId::NewTabMenu, params.now);

    if plus_hover > 0.001 {
        out.push_rect(RectInstance {
            pos: [plus_rect.x, plus_rect.y],
            size: [plus_rect.w, plus_rect.h],
            color: rgba(theme.foreground, 0.10 * plus_hover * alpha),
            border_color: [0.0; 4],
            clip: center.clip_array(),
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
            color: rgba(theme.foreground, 0.10 * menu_hover * alpha),
            border_color: [0.0; 4],
            clip: center.clip_array(),
            radius: [0.0, btn_radius, btn_radius, 0.0],
            border_width: 0.0,
            shadow_blur: 0.0,
            shadow_offset: [0.0; 2],
            shadow_color: [0.0; 4],
        });
    }
    // Subtle divider between `+` and `▾` when either side is hovered.
    if plus_hover > 0.001 || menu_hover > 0.001 {
        out.push_rect(RectInstance::solid(
            [plus_rect.right(), split_rect.y + (4.0 * scale).round()],
            [sep_w, (split_rect.h - (8.0 * scale).round()).max(4.0)],
            rgba(theme.ui.border, alpha),
        ));
    }

    let plus_fg = if ui_state.hovered == Some(WidgetId::NewTab) {
        rgba(theme.foreground, alpha)
    } else {
        rgba(theme.ui.text_muted, 0.90 * alpha)
    };
    emit_icon(
        Icon::Plus,
        plus_rect,
        (13.0 * scale).round().max(9.0),
        plus_fg,
        center.clip_array(),
        renderer,
        text_cache,
        out,
    );
    hits.push(HitRegion {
        id: WidgetId::NewTab,
        rect: plus_rect,
        cursor: CursorIcon::Pointer,
        tooltip: Some("New Tab".to_owned()),
        enabled: true,
    });

    let menu_fg = if ui_state.hovered == Some(WidgetId::NewTabMenu) {
        rgba(theme.foreground, alpha)
    } else {
        rgba(theme.ui.text_muted, 0.85 * alpha)
    };
    emit_icon(
        Icon::ChevronDown,
        menu_rect,
        (11.0 * scale).round().max(8.0),
        menu_fg,
        center.clip_array(),
        renderer,
        text_cache,
        out,
    );
    hits.push(HitRegion {
        id: WidgetId::NewTabMenu,
        rect: menu_rect,
        cursor: CursorIcon::Pointer,
        tooltip: Some("New Tab with Profile".to_owned()),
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
    fn title_priority_follows_osc_then_cwd_then_profile() {
        assert_eq!(
            resolve_title(Some("vim main.rs"), Some("~/dev/xlr8"), "PowerShell"),
            "vim main.rs"
        );
        assert_eq!(
            resolve_title(Some("   "), Some("~/dev/xlr8"), "PowerShell"),
            "~/dev/xlr8"
        );
        assert_eq!(resolve_title(None, None, "PowerShell"), "PowerShell");
        assert_eq!(resolve_title(None, None, ""), "xlr8");
    }

    #[test]
    fn height_scales_with_ui_scale() {
        assert_eq!(height_px(1.0), 40.0);
        assert_eq!(height_px(1.5), 60.0);
    }

    #[test]
    fn tab_width_clamps_between_min_and_max() {
        assert_eq!(compute_tab_width(1000.0, 2, 4.0, 1.0), 200.0);
        assert_eq!(compute_tab_width(300.0, 10, 4.0, 1.0), 110.0);
        assert_eq!(compute_tab_width(600.0, 4, 4.0, 1.0), 147.0);
    }

    #[test]
    fn tab_bar_scroll_clamps_and_drop_index_tracks_midpoints() {
        let mut layout = TabBarLayout {
            scroll_x: 0.0,
            max_scroll: 120.0,
            strip_rect: Rect::new(0.0, 0.0, 300.0, 34.0),
            tab_rects: vec![
                (TabId(1), Rect::new(0.0, 4.0, 100.0, 26.0)),
                (TabId(2), Rect::new(104.0, 4.0, 100.0, 26.0)),
                (TabId(3), Rect::new(208.0, 4.0, 100.0, 26.0)),
            ],
        };
        assert!(layout.scroll_by(50.0));
        assert_eq!(layout.scroll_x, 50.0);
        assert!(layout.scroll_by(500.0));
        assert_eq!(layout.scroll_x, 120.0);
        assert!(!layout.scroll_by(10.0));

        assert_eq!(layout.drop_index_at(20.0), Some(0));
        assert_eq!(layout.drop_index_at(140.0), Some(1));
        assert_eq!(layout.drop_index_at(260.0), Some(2));
    }
}
