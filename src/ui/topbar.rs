//! Unified window top bar: sidebar toggle button, horizontal tab strip (with
//! profile icon, title, inline rename, background activity indicator, close
//! button, drag-to-reorder and horizontal overflow scroll), split `+` / `▾`
//! new-tab button, action buttons (Files, Browser, Settings), and macOS
//! transparent titlebar integration. With custom decorations (SPEC 12) it
//! is the window's title bar: the window buttons sit at its right and a
//! free drag zone is always kept right of `+`.

#[allow(unused_imports)]
use crate::ui::design::*;
use std::time::Instant;

use winit::window::CursorIcon;

use crate::config::theme::{ResolvedUiTokens, Rgb, Theme};
use crate::event::TabId;
use crate::renderer::Renderer;
use crate::tabs::TabActivity;

use super::anim::{AnimKey, BASE, SLOW};
use super::chrome;
use super::design::{
    ACTIVITY_DOT, CONTROL_H, ICON_MD, ICON_SM, INDICATOR, LABEL, RADIUS_MD, RADIUS_SM,
    ROW_COMPACT_H, SPACE, StateAlpha, TAB_MAX_W, TAB_MIN_W, TITLEBAR_H,
};
use super::icons::Icon;
use super::layout::{Align, Padding, Rect, Row, rgba};
use super::primitives::{RectInstance, UiDrawList};
use super::state::{HitRegion, TopbarAction, UiState, WidgetId};
use super::text::{TextCache, UiFont};
use super::widgets::{self, Painter};

/// Physical pixel height of the top bar for effective scale `scale`
/// (`ui_scale * window_scale`).
pub fn height_px(scale: f32) -> f32 {
    (TITLEBAR_H * scale).round().max(24.0)
}

/// Resolves the primary text shown in the top bar:
/// `OSC 0/2 title` → `abbreviated cwd` → `active profile name` → `"xlr8"`.
pub fn resolve_title(
    running: Option<&str>,
    osc_title: Option<&str>,
    shell_label: Option<&str>,
    profile_name: &str,
) -> String {
    // What runs (`Claude Code`, `pnpm dev`) says most (SPEC 12).
    if let Some(label) = running.and_then(super::brands::running_label) {
        return label;
    }
    // A title that is only a path or an executable says nothing the tab
    // does not show already.
    if let Some(title) = osc_title
        .map(str::trim)
        .filter(|s| !s.is_empty() && !super::brands::is_path_title(s))
    {
        return title.to_owned();
    }
    if let Some(shell) = shell_label {
        return shell.to_owned();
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
    /// Logo of what runs in the session (SPEC 12); `None`: `icon`.
    pub brand: Option<super::brands::Brand>,
    pub activity: TabActivity,
    /// A notification is waiting (SPEC 14): an `accent` dot.
    pub attention: bool,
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
    /// Slots of the tabs (drop targets), not where they are sliding.
    pub tab_rects: Vec<(TabId, Rect)>,
    /// Tabs drawn last frame: a tab not in it appears at its slot at once.
    pub seen: Vec<TabId>,
    /// The active indicator was drawn last frame (else it appears at once).
    pub indicator_shown: bool,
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
        let gap = (TAB_GAP * scale).round();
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
    let min_w = (TAB_MIN_W * scale).round();
    let max_w = (TAB_MAX_W * scale).round();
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
    /// Tooltip of the Files button, with its shortcut (SPEC 13).
    pub files_tooltip: &'a str,
    /// The sidebar shows the Files section: the button is drawn active.
    pub files_active: bool,
    /// Tooltip of the Browser button, with its shortcut (SPEC 14).
    pub browser_tooltip: &'a str,
    /// Local servers listening in the active tab: the button's badge
    /// (none with 0).
    pub browser_badge: usize,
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
    ui_state: &mut UiState,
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
    let border_h = (BORDER_HAIRLINE * scale).round().max(1.0);

    // Background + 1 px bottom separator.
    out.push_rect(RectInstance::solid(
        [bar.x, bar.y],
        [bar.w, bar.h],
        rgba(crate::config::theme::resolve_ui(theme).chrome, 1.0),
    ));
    out.push_rect(RectInstance::solid(
        [bar.x, bar.bottom() - border_h],
        [bar.w, border_h],
        rgba(theme.ui.border, 1.0),
    ));

    let pad_x = (SPACE[3] * scale).round();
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
    let gap = (SPACE[2] * scale).round();
    let mut row = Row::new(inner, gap, Align::Center);

    let btn_size = (CONTROL_H * scale).round().min(inner.h);
    let icon_size = (ICON_MD * scale).round();
    let radius = (RADIUS_MD * scale).round();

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

    // Right-aligned action buttons (right-to-left order).
    let actions = [
        (TopbarAction::Settings, Icon::Settings, "Settings", true),
        (
            TopbarAction::Browser,
            Icon::Globe,
            params.browser_tooltip,
            true,
        ),
        (
            TopbarAction::Files,
            Icon::Folder,
            params.files_tooltip,
            true,
        ),
    ];
    let disabled_fg = rgba(theme.ui.text_muted, 0.50);
    let enabled_fg = rgba(theme.foreground, 0.80);
    let hover_bg = rgba(theme.foreground, 0.05);

    for (action, icon, tooltip, enabled) in actions {
        let slot = row.next_right(btn_size, btn_size);
        let id = WidgetId::TopbarAction(action);
        let active = action == TopbarAction::Files && params.files_active;
        if active {
            out.push_rect(RectInstance {
                pos: [slot.x, slot.y],
                size: [slot.w, slot.h],
                color: rgba(theme.foreground, 0.10),
                border_color: [0.0; 4],
                clip: bar.clip_array(),
                radius: [radius; 4],
                border_width: 0.0,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
        } else if ui_state.hovered == Some(id) {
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
        if action == TopbarAction::Browser && params.browser_badge > 0 {
            // The number of listening servers, top right of the icon.
            let mut p = super::widgets::Painter::new(renderer, text_cache, out, theme, scale);
            let t = *p.tokens();
            let text = if params.browser_badge > 9 {
                "9+".to_owned()
            } else {
                params.browser_badge.to_string()
            };
            let shaped = p.styled(&text, super::design::CAPTION, None);
            let h = (slot.h * 0.5).round().max(1.0);
            let w = (shaped.width + p.s(4.0)).max(h).ceil();
            let badge = Rect::new(slot.right() - w + p.s(2.0), slot.y - p.s(1.0), w, h);
            p.rect(badge, rgba(t.accent, 1.0), None, h * 0.5, bar);
            let x = badge.x + (badge.w - shaped.width) * 0.5;
            p.emit_centered_y(&shaped, x, badge.y, badge.h, rgba(t.on_accent, 1.0), bar);
        }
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
        center.w = (center.w - (MIN_DRAG_ZONE * scale).round()).max(0.0);
    }
    if center.w <= 8.0 {
        return;
    }

    let tab_alpha = params.tab_bar_opacity.clamp(0.0, 1.0);

    // Title view (when tabs are hidden or fading out).
    if tab_alpha < 0.99 {
        let title_alpha = 1.0 - tab_alpha;
        let font_size = (BODY_MEDIUM.size * scale).round();
        let shaped = text_cache
            .shape(
                renderer.fonts_mut(),
                params.title,
                BODY_MEDIUM.font,
                font_size,
                BODY_MEDIUM.weight,
                Some(center.w),
            )
            .clone();
        let ty = center.y + ((center.h - shaped.height) * 0.5).floor();
        renderer.emit_ui_text(
            &shaped,
            [center.x + (SPACE[2] * scale).round(), ty],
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

/// Color of the background activity dot of a tab or session: `accent` for
/// activity, `error` for a command that failed; `None` without activity.
pub fn activity_color(tokens: &ResolvedUiTokens, activity: TabActivity) -> Option<Rgb> {
    match activity {
        TabActivity::None => None,
        TabActivity::Running | TabActivity::Finished { ok: true } => Some(tokens.accent),
        TabActivity::Finished { ok: false } => Some(tokens.error),
    }
}

/// Gap between tabs, in logical pixels.
const TAB_GAP: f32 = SPACE[2];

#[allow(clippy::too_many_arguments)]
fn render_tab_strip(
    params: &TopbarParams<'_>,
    tab_layout: &mut TabBarLayout,
    center: Rect,
    alpha: f32,
    ui_state: &mut UiState,
    theme: &Theme,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    let mut p = Painter::new(renderer, text_cache, out, theme, scale);
    let t = *p.tokens();
    let now = params.now;
    let gap = p.s(TAB_GAP);
    let split_h = p.s(CONTROL_H).min(center.h);
    let plus_w = split_h;
    let menu_w = p.s(ICON_MD + SPACE[1]);
    let sep_w = p.hairline();
    let split_w = plus_w + menu_w + sep_w;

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

    let tab_h = p.s(ROW_COMPACT_H).min(center.h);
    let tab_y = center.y + ((center.h - tab_h) * 0.5).floor();
    let radius = p.s(RADIUS_MD);
    let icon_px = p.s(ICON_SM);
    let close_size = (tab_h - p.s(SPACE[3])).max(1.0);
    let inner_pad = p.s(SPACE[3]);
    let item_gap = p.s(SPACE[2]);
    let fade = |c: [f32; 4]| [c[0], c[1], c[2], c[3] * alpha];

    // Positions slide when tabs move (reorder, close); a new tab and the
    // one being dragged jump to their slot.
    let seen = std::mem::take(&mut tab_layout.seen);
    let mut active_x = None;
    for (i, tab) in params.tabs.iter().enumerate() {
        let target = i as f32 * (tab_w + gap);
        let snap = !seen.contains(&tab.id) || params.dragging_tab == Some(tab.id);
        let offset = ui_state
            .anims
            .slide(AnimKey::TabOffset(tab.id.0), target, BASE, snap, now);
        tab_layout.seen.push(tab.id);
        // Drop targets follow the slots, not the sliding tabs.
        let slot = Rect::new(strip.x + target - tab_layout.scroll_x, tab_y, tab_w, tab_h);
        tab_layout.tab_rects.push((tab.id, slot));
        if tab.active {
            active_x = Some(target);
        }

        let rect = Rect::new(strip.x + offset - tab_layout.scroll_x, tab_y, tab_w, tab_h);
        if rect.right() <= strip.x || rect.x >= strip.right() {
            continue;
        }
        let clipped_rect = rect.intersect(strip);
        if clipped_rect.is_empty() {
            continue;
        }

        let tab_widget = WidgetId::Tab(tab.id);
        let close_widget = WidgetId::TabClose(tab.id);
        let hovered =
            ui_state.hovered == Some(tab_widget) || ui_state.hovered == Some(close_widget);
        let hover_t = ui_state.hover_t(tab_widget, now);
        let is_dragged = params.dragging_tab == Some(tab.id);

        if tab.active {
            p.rect(
                rect,
                fade(rgba(t.surface_elevated, 1.0)),
                None,
                radius,
                strip,
            );
        } else if hover_t > 0.001 || is_dragged {
            let a = if is_dragged {
                StateAlpha::SELECTED
            } else {
                StateAlpha::HOVER * hover_t
            };
            let tint = fade(p.fg(a));
            p.rect(rect, tint, None, radius, strip);
        }

        // Body first; the close button registers on top.
        hits.push(HitRegion {
            id: tab_widget,
            rect: clipped_rect,
            cursor: CursorIcon::Pointer,
            tooltip: Some(tab.title.to_owned()),
            enabled: true,
        });

        let content = rect.inset(Padding::xy(inner_pad, 0.0));
        let clip = clipped_rect;
        let mut inner_row = Row::new(content, item_gap, Align::Center);

        let icon_slot = inner_row.next(icon_px, icon_px);
        let icon_fg = if tab.active {
            rgba(t.accent, alpha)
        } else {
            rgba(t.text_muted, alpha)
        };
        match tab.brand {
            // Logos keep their brand color, dimmed on inactive tabs.
            Some(brand) => {
                let a = if tab.active { alpha } else { alpha * 0.7 };
                p.brand(brand, icon_slot, icon_px, rgba(brand.color(), a), clip);
            }
            None => p.icon(tab.icon, icon_slot, icon_px, icon_fg, clip),
        }

        let dot_color = if tab.attention {
            Some(t.accent)
        } else if tab.active {
            None
        } else {
            activity_color(&t, tab.activity)
        };
        if let Some(color) = dot_color {
            let dot = p.s(ACTIVITY_DOT).max(4.0);
            let slot = inner_row.next(dot, dot);
            p.rect(slot, rgba(color, alpha), None, dot * 0.5, clip);
        }

        if tab.active || hovered {
            let close_slot = inner_row.next_right(close_size, close_size);
            let close_clipped = close_slot.intersect(strip);
            if !close_clipped.is_empty() {
                let close_hover = ui_state.hovered == Some(close_widget);
                if close_hover {
                    let tint = fade(p.fg(StateAlpha::SELECTED));
                    let r = p.s(RADIUS_SM);
                    p.rect(close_slot, tint, None, r, clip);
                }
                let close_fg = if close_hover {
                    p.fg(alpha)
                } else {
                    rgba(t.text_muted, alpha)
                };
                p.icon(Icon::Close, close_slot, icon_px, close_fg, clip);
                hits.push(HitRegion {
                    id: close_widget,
                    rect: close_clipped,
                    cursor: CursorIcon::Pointer,
                    tooltip: Some("Close Tab".to_owned()),
                    enabled: true,
                });
            }
        }

        let text_area = inner_row.remaining_rect();
        if text_area.w > 4.0 {
            if let Some(editing) = tab.renaming {
                let inset = p.s(SPACE[1]);
                let edit_rect = Rect::new(
                    text_area.x,
                    rect.y + inset,
                    text_area.w,
                    (rect.h - inset * 2.0).max(12.0),
                );
                widgets::field_box(&mut p, edit_rect, true, false, clip);
                let display = format!("{editing}|");
                let pad_in = p.s(SPACE[2]);
                let shaped = p.styled(&display, LABEL, Some((edit_rect.w - pad_in * 2.0).max(4.0)));
                let fg = p.fg(alpha);
                p.emit_centered_y(
                    &shaped,
                    edit_rect.x + pad_in,
                    edit_rect.y,
                    edit_rect.h,
                    fg,
                    edit_rect.intersect(strip),
                );
            } else {
                let shaped = p.styled(tab.title, LABEL, Some(text_area.w));
                let fg = if tab.active {
                    p.fg(alpha)
                } else {
                    rgba(t.text_muted, alpha)
                };
                p.emit_centered_y(
                    &shaped,
                    text_area.x,
                    text_area.y,
                    text_area.h,
                    fg,
                    text_area.intersect(strip),
                );
            }
        }
    }

    // Active tab indicator: 2 px of `accent` under the active tab, sliding
    // to the new one when the active tab changes.
    if let Some(target) = active_x {
        let snap = !tab_layout.indicator_shown;
        let x = ui_state
            .anims
            .slide(AnimKey::TabIndicator, target, SLOW, snap, now);
        tab_layout.indicator_shown = true;
        let h = p.s(INDICATOR).max(1.0);
        let pad = p.s(SPACE[3]);
        if tab_w > pad * 2.0 {
            let bar = Rect::new(
                strip.x + x - tab_layout.scroll_x + pad,
                tab_y + tab_h - h,
                tab_w - pad * 2.0,
                h,
            );
            p.rect(bar, rgba(t.accent, alpha), None, h * 0.5, strip);
        }
    } else {
        tab_layout.indicator_shown = false;
    }

    // Split `+` / `▾` button right of the strip.
    let split_x = if strip.w > 0.0 {
        strip.right() + gap
    } else {
        center.x
    };
    let split_y = center.y + ((center.h - split_h) * 0.5).floor();
    let plus_rect = Rect::new(split_x, split_y, plus_w, split_h);
    let menu_rect = Rect::new(plus_rect.right() + sep_w, split_y, menu_w, split_h);
    let btn_radius = p.s(RADIUS_MD);

    let plus_hover = ui_state.hover_t(WidgetId::NewTab, now);
    let menu_hover = ui_state.hover_t(WidgetId::NewTabMenu, now);
    for (rect, hover, corners) in [
        (plus_rect, plus_hover, [btn_radius, 0.0, 0.0, btn_radius]),
        (menu_rect, menu_hover, [0.0, btn_radius, btn_radius, 0.0]),
    ] {
        if hover > 0.001 {
            let tint = fade(p.fg(StateAlpha::PRESSED * hover));
            p.out.push_rect(RectInstance {
                pos: [rect.x, rect.y],
                size: [rect.w, rect.h],
                color: tint,
                border_color: [0.0; 4],
                clip: center.clip_array(),
                radius: corners,
                border_width: 0.0,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
        }
    }
    if plus_hover > 0.001 || menu_hover > 0.001 {
        let inset = p.s(SPACE[2]);
        p.rect(
            Rect::new(
                plus_rect.right(),
                split_y + inset,
                sep_w,
                (split_h - inset * 2.0).max(4.0),
            ),
            rgba(t.border, alpha),
            None,
            0.0,
            center,
        );
    }
    let muted = rgba(t.text_muted, alpha);
    let plus_fg = if ui_state.hovered == Some(WidgetId::NewTab) {
        p.fg(alpha)
    } else {
        muted
    };
    let icon_md = p.s(ICON_MD);
    p.icon(Icon::Plus, plus_rect, icon_md, plus_fg, center);
    hits.push(HitRegion {
        id: WidgetId::NewTab,
        rect: plus_rect,
        cursor: CursorIcon::Pointer,
        tooltip: Some("New Tab".to_owned()),
        enabled: true,
    });
    let menu_fg = if ui_state.hovered == Some(WidgetId::NewTabMenu) {
        p.fg(alpha)
    } else {
        muted
    };
    p.icon(Icon::ChevronDown, menu_rect, icon_px, menu_fg, center);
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
    fn title_priority_follows_command_then_osc_then_shell() {
        assert_eq!(
            resolve_title(Some("claude"), Some("x"), Some("Bash"), "Git Bash"),
            "Claude Code"
        );
        assert_eq!(
            resolve_title(Some("pnpm dev"), None, Some("Bash"), "Git Bash"),
            "pnpm dev"
        );
        assert_eq!(
            resolve_title(None, Some("vim main.rs"), Some("Bash"), "Git Bash"),
            "vim main.rs"
        );
        assert_eq!(
            resolve_title(
                None,
                Some("C:/Program Files/Git/bin/bash.exe"),
                Some("Bash"),
                "Git Bash"
            ),
            "Bash"
        );
        assert_eq!(resolve_title(None, Some("   "), None, "Custom"), "Custom");
        assert_eq!(resolve_title(None, None, None, ""), "xlr8");
    }

    #[test]
    fn height_scales_with_ui_scale() {
        assert_eq!(height_px(1.0), 40.0);
        assert_eq!(height_px(1.5), 60.0);
    }

    #[test]
    fn tab_width_clamps_between_min_and_max() {
        assert_eq!(compute_tab_width(1000.0, 2, 4.0, 1.0), 200.0);
        assert_eq!(compute_tab_width(300.0, 10, 4.0, 1.0), 112.0);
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
            ..TabBarLayout::default()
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
