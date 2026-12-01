//! Profile dropdown menu listing visible shell profiles (SPEC 05/07),
//! anchored to the split `+` / `▾` button or opened via `new_tab_with_profile`.

use winit::window::CursorIcon;

use crate::config::theme::Theme;
use crate::renderer::Renderer;
use crate::shell::profiles::Profile;

use super::layout::{Align, Padding, Rect, Row, rgba};
use super::primitives::{RectInstance, UiDrawList};
use super::state::{HitRegion, UiState, WidgetId};
use super::statusbar;
use super::text::{TextCache, UiFont};

const MENU_WIDTH_LOGICAL: f32 = 220.0;
const ITEM_HEIGHT_LOGICAL: f32 = 30.0;
const MENU_PAD_LOGICAL: f32 = 4.0;

/// Active state of the open profile dropdown menu.
#[derive(Debug, Clone)]
pub struct ProfileMenuState {
    pub profiles: Vec<Profile>,
    pub selected: usize,
    pub anchor: Option<Rect>,
    pub menu_rect: Rect,
}

impl ProfileMenuState {
    pub fn new(profiles: Vec<Profile>, anchor: Option<Rect>) -> Self {
        Self {
            profiles,
            selected: 0,
            anchor,
            menu_rect: Rect::default(),
        }
    }

    pub fn move_up(&mut self) {
        if self.profiles.is_empty() {
            return;
        }
        self.selected = if self.selected == 0 {
            self.profiles.len() - 1
        } else {
            self.selected - 1
        };
    }

    pub fn move_down(&mut self) {
        if self.profiles.is_empty() {
            return;
        }
        self.selected = (self.selected + 1) % self.profiles.len();
    }

    pub fn selected_profile(&self) -> Option<Profile> {
        self.profiles.get(self.selected).cloned()
    }
}

/// Computes the popup rectangle anchored to `anchor` (or near top-center when
/// `anchor` is `None`), clamped inside `viewport`.
pub fn place_menu(anchor: Option<Rect>, w: f32, h: f32, margin: f32, viewport: Rect) -> Rect {
    let (ideal_x, ideal_y) = match anchor {
        Some(a) => {
            let gap = (margin * 0.5).max(4.0);
            let below = a.bottom() + gap;
            let y = if below + h + margin <= viewport.bottom() {
                below
            } else {
                (a.y - gap - h).max(viewport.y + margin)
            };
            (a.x, y)
        }
        None => (
            viewport.x + (viewport.w - w) * 0.5,
            viewport.y + (viewport.h * 0.18).max(margin * 5.0),
        ),
    };
    let min_x = viewport.x + margin;
    let max_x = (viewport.right() - margin - w).max(min_x);
    let min_y = viewport.y + margin;
    let max_y = (viewport.bottom() - margin - h).max(min_y);
    Rect::new(
        ideal_x.clamp(min_x, max_x).round(),
        ideal_y.clamp(min_y, max_y).round(),
        w,
        h,
    )
}

/// Renders the profile menu popup on its own topmost layer in `out`.
#[allow(clippy::too_many_arguments)]
pub fn render_profile_menu(
    state: &mut ProfileMenuState,
    alpha: f32,
    ui_state: &UiState,
    theme: &Theme,
    viewport: Rect,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    if state.profiles.is_empty() || alpha <= 0.01 {
        state.menu_rect = Rect::default();
        return;
    }

    out.finish_layer();

    let pad = (MENU_PAD_LOGICAL * scale).round();
    let item_h = (ITEM_HEIGHT_LOGICAL * scale).round();
    let width = (MENU_WIDTH_LOGICAL * scale)
        .round()
        .min((viewport.w - (16.0 * scale).round()).max(120.0));
    let max_h = (viewport.h * 0.65).max(item_h + pad * 2.0);
    let height = (state.profiles.len() as f32 * item_h + pad * 2.0).min(max_h);
    let margin = (8.0 * scale).round();
    let menu_rect = place_menu(state.anchor, width, height, margin, viewport);
    state.menu_rect = menu_rect;

    let border_w = (1.0 * scale).round().max(1.0);
    let radius = (8.0 * scale).round();

    out.push_rect(RectInstance {
        pos: [menu_rect.x, menu_rect.y],
        size: [menu_rect.w, menu_rect.h],
        color: rgba(theme.ui.surface_elevated, 0.98 * alpha),
        border_color: rgba(theme.ui.border, alpha),
        clip: [0.0; 4],
        radius: [radius; 4],
        border_width: border_w,
        shadow_blur: (14.0 * scale).round(),
        shadow_offset: [0.0, (5.0 * scale).round()],
        shadow_color: [0.0, 0.0, 0.0, 0.38 * alpha],
    });

    let inner = menu_rect.inset(Padding::all(pad));
    let item_radius = (5.0 * scale).round();
    let icon_size = (13.0 * scale).round().max(9.0);
    let font_size = (12.5 * scale).round().max(9.0);
    let row_pad_x = (8.0 * scale).round();
    let row_gap = (8.0 * scale).round();

    for (i, profile) in state.profiles.iter().enumerate() {
        let y = inner.y + i as f32 * item_h;
        if y + item_h > inner.bottom() + 1.0 {
            break;
        }
        let item_rect = Rect::new(inner.x, y, inner.w, item_h);
        let id = WidgetId::ProfileMenuItem(i);
        let is_selected = i == state.selected || ui_state.hovered == Some(id);

        if is_selected {
            out.push_rect(RectInstance {
                pos: [item_rect.x, item_rect.y],
                size: [item_rect.w, item_rect.h],
                color: rgba(theme.ui.accent, 0.18 * alpha),
                border_color: [0.0; 4],
                clip: menu_rect.clip_array(),
                radius: [item_radius; 4],
                border_width: 0.0,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
        }

        let content = item_rect.inset(Padding::xy(row_pad_x, 0.0));
        let mut row = Row::new(content, row_gap, Align::Center);

        let icon = statusbar::profile_icon(Some(profile));
        let icon_slot = row.next(icon_size, icon_size);
        let mut buf = [0u8; 4];
        let icon_str = icon.codepoint().encode_utf8(&mut buf);
        let shaped_icon = text_cache
            .shape(
                renderer.fonts_mut(),
                icon_str,
                UiFont::Icon,
                icon_size,
                400,
                None,
            )
            .clone();
        let ix = icon_slot.x + ((icon_slot.w - shaped_icon.width) * 0.5).floor();
        let iy = icon_slot.y + ((icon_slot.h - shaped_icon.height) * 0.5).floor();
        let icon_fg = if is_selected {
            rgba(theme.ui.accent, alpha)
        } else {
            rgba(theme.ui.text_muted, 0.90 * alpha)
        };
        renderer.emit_ui_text(&shaped_icon, [ix, iy], icon_fg, menu_rect.clip_array(), out);

        let text_area = row.remaining_rect();
        if text_area.w > 4.0 {
            let shaped = text_cache
                .shape(
                    renderer.fonts_mut(),
                    &profile.name,
                    UiFont::Sans,
                    font_size,
                    if is_selected { 500 } else { 400 },
                    Some(text_area.w),
                )
                .clone();
            let ty = text_area.y + ((text_area.h - shaped.height) * 0.5).floor();
            renderer.emit_ui_text(
                &shaped,
                [text_area.x, ty],
                rgba(theme.foreground, alpha),
                text_area.intersect(menu_rect).clip_array(),
                out,
            );
        }

        hits.push(HitRegion {
            id,
            rect: item_rect,
            cursor: CursorIcon::Pointer,
            tooltip: None,
            enabled: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_profiles() -> Vec<Profile> {
        vec![
            Profile::detected("PowerShell", PathBuf::from("pwsh.exe")),
            Profile::detected("Git Bash", PathBuf::from("bash.exe")),
            Profile::detected("Command Prompt", PathBuf::from("cmd.exe")),
        ]
    }

    #[test]
    fn navigation_wraps_around() {
        let mut menu = ProfileMenuState::new(sample_profiles(), None);
        assert_eq!(menu.selected, 0);
        menu.move_up();
        assert_eq!(menu.selected, 2);
        menu.move_down();
        assert_eq!(menu.selected, 0);
        menu.move_down();
        assert_eq!(menu.selected, 1);
        assert_eq!(menu.selected_profile().unwrap().name, "Git Bash");
    }

    #[test]
    fn place_menu_clamps_inside_viewport() {
        let vp = Rect::new(0.0, 0.0, 800.0, 600.0);
        let r = place_menu(
            Some(Rect::new(760.0, 10.0, 20.0, 24.0)),
            220.0,
            100.0,
            8.0,
            vp,
        );
        assert_eq!(r.x, 572.0);
        assert_eq!(r.y, 38.0);

        let centered = place_menu(None, 220.0, 100.0, 8.0, vp);
        assert_eq!(centered.x, 290.0);
    }
}
