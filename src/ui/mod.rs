//! Custom GPU UI toolkit built on `wgpu` and `cosmic-text`.

pub mod anim;
pub mod chrome;
pub mod completion_popup;
pub mod design;
pub mod history_search;
pub mod icons;
pub mod layout;
pub mod palette;
pub mod primitives;
pub mod profile_menu;
pub mod settings;
pub mod sidebar;
pub mod state;
pub mod stats_panel;
pub mod statusbar;
pub mod text;
pub mod toast;
pub mod topbar;
pub mod widgets;

use std::time::Instant;

use crate::config::theme::Theme;
use crate::renderer::Renderer;

use self::layout::{Padding, Rect, rgba};
use self::primitives::{RectInstance, UiDrawList};
use self::state::{UiState, place_tooltip};
use self::text::{TextCache, UiFont};

/// Renders the active tooltip (if any) in the topmost z-layer of `out`.
#[allow(clippy::too_many_arguments)]
pub fn render_tooltip(
    ui_state: &mut UiState,
    theme: &Theme,
    viewport: Rect,
    scale: f32,
    now: Instant,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
) {
    let Some((region, alpha)) = ui_state.active_tooltip(now) else {
        return;
    };
    let Some(text) = region.tooltip.clone() else {
        return;
    };
    let anchor = region.rect;
    if alpha <= 0.01 {
        return;
    }

    out.finish_layer();

    let font_size = (12.0 * scale).round().max(9.0);
    let pad = Padding::xy((8.0 * scale).round(), (5.0 * scale).round());
    let gap = (6.0 * scale).round();
    let margin = (8.0 * scale).round();
    let max_text_w = (360.0 * scale)
        .round()
        .min((viewport.w - 4.0 * margin).max(80.0));

    let shaped = text_cache
        .shape(
            renderer.fonts_mut(),
            &text,
            UiFont::Sans,
            font_size,
            400,
            Some(max_text_w),
        )
        .clone();
    let box_w = (shaped.width + pad.left + pad.right).ceil();
    let box_h = (shaped.height + pad.top + pad.bottom).ceil();
    let rect = place_tooltip(anchor, box_w, box_h, gap, margin, viewport);

    out.push_rect(RectInstance {
        pos: [rect.x, rect.y],
        size: [rect.w, rect.h],
        color: rgba(theme.ui.surface_elevated, 0.98 * alpha),
        border_color: rgba(theme.ui.border, alpha),
        clip: [0.0; 4],
        radius: [(6.0 * scale).round(); 4],
        border_width: (1.0 * scale).round().max(1.0),
        shadow_blur: (8.0 * scale).round(),
        shadow_offset: [0.0, (3.0 * scale).round()],
        shadow_color: [0.0, 0.0, 0.0, 0.30 * alpha],
    });
    renderer.emit_ui_text(
        &shaped,
        [rect.x + pad.left, rect.y + pad.top],
        rgba(theme.foreground, alpha),
        rect.clip_array(),
        out,
    );
}
