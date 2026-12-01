//! Window top bar: title/cwd display, disabled placeholder action buttons
//! (Files, Browser, Settings), and macOS transparent titlebar integration.

use winit::window::CursorIcon;

use crate::config::theme::Theme;
use crate::renderer::Renderer;

use super::icons::Icon;
use super::layout::{Align, Padding, Rect, Row, rgba};
use super::primitives::{RectInstance, UiDrawList};
use super::state::{HitRegion, TopbarAction, UiState, WidgetId};
use super::text::{TextCache, UiFont};

/// Base logical height of the top bar, in logical pixels (scaled by `ui_scale`).
pub const TOPBAR_HEIGHT_LOGICAL: f32 = 34.0;

/// Left margin reserved on macOS for the native window traffic-light buttons,
/// in logical pixels.
#[cfg(target_os = "macos")]
const MACOS_TRAFFIC_LIGHT_INSET: f32 = 78.0;

/// Physical pixel height of the top bar for effective scale `scale`
/// (`ui_scale * window_scale`).
pub fn height_px(scale: f32) -> f32 {
    (TOPBAR_HEIGHT_LOGICAL * scale).round().max(24.0)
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

/// Renders the top bar into `out` and appends its interactive/tooltip hit
/// regions to `hits`.
#[allow(clippy::too_many_arguments)]
pub fn render_topbar(
    title: &str,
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

    let pad_x = (12.0 * scale).round();
    #[cfg(target_os = "macos")]
    let left_pad = (MACOS_TRAFFIC_LIGHT_INSET * scale).round() + pad_x;
    #[cfg(not(target_os = "macos"))]
    let left_pad = pad_x;

    let inner = bar.inset(Padding {
        top: 0.0,
        right: pad_x,
        bottom: border_h,
        left: left_pad,
    });
    let gap = (4.0 * scale).round();
    let mut row = Row::new(inner, gap, Align::Center);

    // Right-aligned disabled placeholder action buttons (right-to-left order).
    let btn_size = (24.0 * scale).round().min(inner.h);
    let icon_size = (14.0 * scale).round().max(10.0);
    let actions = [
        (
            TopbarAction::Settings,
            Icon::Settings,
            "Settings — coming soon",
        ),
        (TopbarAction::Browser, Icon::Globe, "Browser — coming soon"),
        (TopbarAction::Files, Icon::Folder, "Files — coming soon"),
    ];
    let disabled_fg = rgba(theme.ui.text_muted, 0.50);
    let hover_bg = rgba(theme.foreground, 0.05);

    for (action, icon, tooltip) in actions {
        let slot = row.next_right(btn_size, btn_size);
        let id = WidgetId::TopbarAction(action);
        if ui_state.hovered == Some(id) {
            out.push_rect(RectInstance {
                pos: [slot.x, slot.y],
                size: [slot.w, slot.h],
                color: hover_bg,
                border_color: [0.0; 4],
                clip: bar.clip_array(),
                radius: [(5.0 * scale).round(); 4],
                border_width: 0.0,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
        }
        let mut buf = [0u8; 4];
        let icon_str = icon.codepoint().encode_utf8(&mut buf);
        let shaped = text_cache
            .shape(
                renderer.fonts_mut(),
                icon_str,
                UiFont::Icon,
                icon_size,
                400,
                None,
            )
            .clone();
        let ix = slot.x + ((slot.w - shaped.width) * 0.5).floor();
        let iy = slot.y + ((slot.h - shaped.height) * 0.5).floor();
        renderer.emit_ui_text(&shaped, [ix, iy], disabled_fg, bar.clip_array(), out);

        hits.push(HitRegion {
            id,
            rect: slot,
            cursor: CursorIcon::Default,
            tooltip: Some(tooltip.into()),
            enabled: false,
        });
    }

    // Primary title in the remaining space.
    let title_area = row.remaining_rect();
    if title_area.w > 8.0 {
        let font_size = (13.0 * scale).round().max(9.0);
        let shaped = text_cache
            .shape(
                renderer.fonts_mut(),
                title,
                UiFont::Sans,
                font_size,
                500,
                Some(title_area.w),
            )
            .clone();
        let ty = title_area.y + ((title_area.h - shaped.height) * 0.5).floor();
        renderer.emit_ui_text(
            &shaped,
            [title_area.x, ty],
            rgba(theme.foreground, 1.0),
            title_area.clip_array(),
            out,
        );
    }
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
        assert_eq!(height_px(1.0), 34.0);
        assert_eq!(height_px(1.5), 51.0);
    }
}
