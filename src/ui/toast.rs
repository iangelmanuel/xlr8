//! Stackable toast notifications in the bottom-right corner (above the status
//! bar), with auto-dismiss, hover-pause, manual close and entrance fade.

use std::time::{Duration, Instant};

use winit::window::CursorIcon;

use crate::config::theme::Theme;
use crate::renderer::Renderer;

use super::anim::ease_out_cubic;
use super::icons::Icon;
use super::layout::{Align, Column, Padding, Rect, Row, lerp_color, rgba};
use super::primitives::{RectInstance, UiDrawList};
use super::state::{FADE_ANIM_DURATION, HitRegion, UiState, WidgetId};
use super::text::{TextCache, UiFont};

/// Default lifetime of a toast before it auto-dismisses.
pub const TOAST_DURATION: Duration = Duration::from_secs(5);

/// Maximum number of toasts visible simultaneously.
pub const MAX_TOASTS: usize = 4;

/// Severity / visual style of a toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // Info used by future callers and tests.
pub enum ToastKind {
    Info,
    Warning,
    Error,
}

impl ToastKind {
    fn icon(self) -> Icon {
        match self {
            Self::Info => Icon::Info,
            Self::Warning => Icon::Warning,
            Self::Error => Icon::Error,
        }
    }

    fn accent(self, theme: &Theme) -> [f32; 4] {
        match self {
            Self::Info => rgba(theme.ui.accent, 1.0),
            Self::Warning => rgba(theme.ui.warning, 1.0),
            Self::Error => rgba(theme.ui.error, 1.0),
        }
    }
}

/// One active toast notification.
#[derive(Debug, Clone)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub message: String,
    pub created_at: Instant,
    pub expires_at: Instant,
    pub paused: bool,
    remaining: Duration,
}

/// Manages the active toast stack (at most [`MAX_TOASTS`]).
#[derive(Debug, Default)]
pub struct ToastManager {
    toasts: Vec<Toast>,
    next_id: u64,
}

impl ToastManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a toast, evicting the oldest if [`MAX_TOASTS`] are already
    /// visible. Returns the new toast's id.
    pub fn push(&mut self, kind: ToastKind, message: String, now: Instant) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        if self.toasts.len() >= MAX_TOASTS {
            self.toasts.remove(0);
        }
        self.toasts.push(Toast {
            id,
            kind,
            message,
            created_at: now,
            expires_at: now + TOAST_DURATION,
            paused: false,
            remaining: TOAST_DURATION,
        });
        id
    }

    /// Manually dismisses toast `id`. Returns whether it existed.
    pub fn dismiss(&mut self, id: u64) -> bool {
        let before = self.toasts.len();
        self.toasts.retain(|t| t.id != id);
        self.toasts.len() != before
    }

    /// Pauses the countdown of the hovered toast (if any) and resumes all
    /// others.
    pub fn set_hovered(&mut self, hovered_id: Option<u64>, now: Instant) {
        for toast in &mut self.toasts {
            let want_pause = hovered_id == Some(toast.id);
            if want_pause && !toast.paused {
                toast.remaining = toast.expires_at.saturating_duration_since(now);
                toast.paused = true;
            } else if !want_pause && toast.paused {
                toast.expires_at = now + toast.remaining;
                toast.paused = false;
            }
        }
    }

    /// Removes expired (unpaused) toasts. Returns `true` if any were removed.
    pub fn expire(&mut self, now: Instant) -> bool {
        let before = self.toasts.len();
        self.toasts.retain(|t| t.paused || now < t.expires_at);
        self.toasts.len() != before
    }

    /// Earliest instant when an unpaused toast expires, if any.
    pub fn next_expiry(&self) -> Option<Instant> {
        self.toasts
            .iter()
            .filter(|t| !t.paused)
            .map(|t| t.expires_at)
            .min()
    }

    /// `true` while any toast is still playing its entrance fade.
    pub fn is_animating(&self, now: Instant) -> bool {
        self.toasts
            .iter()
            .any(|t| now < t.created_at + FADE_ANIM_DURATION)
    }

    pub fn is_empty(&self) -> bool {
        self.toasts.is_empty()
    }

    pub fn toasts(&self) -> &[Toast] {
        &self.toasts
    }
}

/// Splits `message` into at most two lines that fit `max_w` (measured via
/// `text_cache`), breaking on whitespace where possible.
fn wrap_two_lines(
    message: &str,
    fonts: &mut crate::renderer::FontSet,
    text_cache: &mut TextCache,
    size_px: f32,
    max_w: f32,
) -> (String, Option<String>) {
    let clean: String = message
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if text_cache
        .shape(fonts, &clean, UiFont::Sans, size_px, 400, None)
        .width
        <= max_w
    {
        return (clean, None);
    }

    // Find the longest prefix (preferring word boundaries) that fits line 1.
    let mut best_split = 0usize;
    for (idx, ch) in clean.char_indices() {
        if ch.is_whitespace() && idx > 0 {
            let w = text_cache
                .shape(fonts, &clean[..idx], UiFont::Sans, size_px, 400, None)
                .width;
            if w <= max_w {
                best_split = idx;
            } else {
                break;
            }
        }
    }
    if best_split == 0 {
        // No whitespace fit; split at the last character that fits.
        for (idx, _) in clean.char_indices().skip(1) {
            let w = text_cache
                .shape(fonts, &clean[..idx], UiFont::Sans, size_px, 400, None)
                .width;
            if w <= max_w {
                best_split = idx;
            } else {
                break;
            }
        }
    }
    if best_split == 0 {
        return (clean, None);
    }
    let line1 = clean[..best_split].trim_end().to_owned();
    let line2 = clean[best_split..].trim_start().to_owned();
    if line2.is_empty() {
        (line1, None)
    } else {
        (line1, Some(line2))
    }
}

/// Renders all active toasts into `out` (in their own z-layer) and appends
/// their hit regions to `hits`.
#[allow(clippy::too_many_arguments)]
pub fn render_toasts(
    manager: &ToastManager,
    ui_state: &UiState,
    theme: &Theme,
    viewport: Rect,
    bottom_inset: f32,
    scale: f32,
    now: Instant,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    if manager.is_empty() {
        return;
    }
    out.finish_layer();

    let margin = (12.0 * scale).round();
    let gap = (8.0 * scale).round();
    let max_toast_w = (360.0 * scale)
        .round()
        .min((viewport.w - 2.0 * margin).max(120.0));
    let pad_x = (12.0 * scale).round();
    let pad_y = (10.0 * scale).round();
    let icon_size = (15.0 * scale).round().max(10.0);
    let font_size = (12.5 * scale).round().max(9.0);
    let close_size = (20.0 * scale).round();
    let item_gap = (8.0 * scale).round();
    let radius = (8.0 * scale).round();

    let stack_area = Rect::new(
        viewport.x + margin,
        viewport.y + margin,
        (viewport.w - 2.0 * margin).max(0.0),
        (viewport.h - bottom_inset - 2.0 * margin).max(0.0),
    );
    let mut col = Column::new(stack_area, gap, Align::End);

    let text_max_w =
        (max_toast_w - 2.0 * pad_x - icon_size - close_size - 2.0 * item_gap).max(40.0);
    let line_h = (font_size * 1.3).round();

    for toast in manager.toasts().iter().rev() {
        let elapsed = now
            .saturating_duration_since(toast.created_at)
            .as_secs_f32();
        let fade = ease_out_cubic((elapsed / FADE_ANIM_DURATION.as_secs_f32()).clamp(0.0, 1.0));
        let slide_y = (1.0 - fade) * (8.0 * scale);

        let (line1, line2) = wrap_two_lines(
            &toast.message,
            renderer.fonts_mut(),
            text_cache,
            font_size,
            text_max_w,
        );
        let lines_h = if line2.is_some() {
            line_h * 2.0
        } else {
            line_h
        };
        let toast_h = (lines_h + 2.0 * pad_y).max(icon_size + 2.0 * pad_y).round();

        let mut card = col.next_bottom(max_toast_w, toast_h);
        card.y += slide_y;

        let mut bg = rgba(theme.ui.surface_elevated, 0.96 * fade);
        let border = rgba(theme.ui.border, fade);
        let shadow = [0.0, 0.0, 0.0, 0.28 * fade];
        let accent = {
            let mut c = toast.kind.accent(theme);
            c[3] *= fade;
            c
        };
        let fg = rgba(theme.foreground, fade);
        let muted = rgba(theme.ui.text_muted, fade);

        if ui_state.hovered == Some(WidgetId::ToastBody(toast.id)) {
            bg = lerp_color(bg, rgba(theme.ui.surface, 0.98 * fade), 0.15);
        }

        out.push_rect(RectInstance {
            pos: [card.x, card.y],
            size: [card.w, card.h],
            color: bg,
            border_color: border,
            clip: [0.0; 4],
            radius: [radius; 4],
            border_width: (1.0 * scale).round().max(1.0),
            shadow_blur: (10.0 * scale).round(),
            shadow_offset: [0.0, (4.0 * scale).round()],
            shadow_color: shadow,
        });

        // Left severity accent bar inside the card.
        let inner = card.inset(Padding::xy(pad_x, pad_y));
        let mut row = Row::new(inner, item_gap, Align::Center);

        let icon_slot = row.next(icon_size, icon_size);
        let mut icon_buf = [0u8; 4];
        let icon_str = toast.kind.icon().codepoint().encode_utf8(&mut icon_buf);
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
        let icon_y = icon_slot.y + ((icon_slot.h - shaped_icon.height) * 0.5).floor();
        renderer.emit_ui_text(
            &shaped_icon,
            [icon_slot.x, icon_y],
            accent,
            card.clip_array(),
            out,
        );

        // Close button on the right.
        let close_slot = row.next_right(close_size, close_size);
        let close_id = WidgetId::ToastClose(toast.id);
        let close_hover = ui_state.hover_t(close_id, now);
        if close_hover > 0.01 {
            out.push_rect(RectInstance {
                pos: [close_slot.x, close_slot.y],
                size: [close_slot.w, close_slot.h],
                color: rgba(theme.foreground, 0.10 * close_hover * fade),
                border_color: [0.0; 4],
                clip: card.clip_array(),
                radius: [(4.0 * scale).round(); 4],
                border_width: 0.0,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
        }
        let close_icon_sz = (12.0 * scale).round().max(9.0);
        let mut close_buf = [0u8; 4];
        let close_str = Icon::Close.codepoint().encode_utf8(&mut close_buf);
        let shaped_close = text_cache
            .shape(
                renderer.fonts_mut(),
                close_str,
                UiFont::Icon,
                close_icon_sz,
                400,
                None,
            )
            .clone();
        let cx = close_slot.x + ((close_slot.w - shaped_close.width) * 0.5).floor();
        let cy = close_slot.y + ((close_slot.h - shaped_close.height) * 0.5).floor();
        let close_color = lerp_color(muted, fg, close_hover);
        renderer.emit_ui_text(&shaped_close, [cx, cy], close_color, card.clip_array(), out);

        // Message lines in the remaining space.
        let text_area = row.remaining_rect();
        let text_top = text_area.y + ((text_area.h - lines_h) * 0.5).floor();
        let shaped_l1 = text_cache
            .shape(
                renderer.fonts_mut(),
                &line1,
                UiFont::Sans,
                font_size,
                400,
                Some(text_area.w),
            )
            .clone();
        renderer.emit_ui_text(
            &shaped_l1,
            [text_area.x, text_top],
            fg,
            card.clip_array(),
            out,
        );

        if let Some(l2) = &line2 {
            let shaped_l2 = text_cache
                .shape(
                    renderer.fonts_mut(),
                    l2,
                    UiFont::Sans,
                    font_size,
                    400,
                    Some(text_area.w),
                )
                .clone();
            renderer.emit_ui_text(
                &shaped_l2,
                [text_area.x, text_top + line_h],
                fg,
                card.clip_array(),
                out,
            );
        }

        hits.push(HitRegion {
            id: WidgetId::ToastBody(toast.id),
            rect: card,
            cursor: CursorIcon::Default,
            tooltip: None,
            enabled: false,
        });
        hits.push(HitRegion {
            id: close_id,
            rect: close_slot,
            cursor: CursorIcon::Pointer,
            tooltip: Some("Dismiss".into()),
            enabled: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stack_caps_at_max_toasts_evicting_oldest() {
        let mut mgr = ToastManager::new();
        let t0 = Instant::now();
        let mut ids = Vec::new();
        for i in 0..6 {
            ids.push(mgr.push(ToastKind::Info, format!("msg {i}"), t0));
        }
        assert_eq!(mgr.toasts().len(), MAX_TOASTS);
        assert_eq!(mgr.toasts()[0].id, ids[2]);
        assert_eq!(mgr.toasts()[3].id, ids[5]);
    }

    #[test]
    fn toast_expires_after_duration_and_pauses_on_hover() {
        let mut mgr = ToastManager::new();
        let t0 = Instant::now();
        let id = mgr.push(ToastKind::Warning, "config warning".into(), t0);

        // Hover at t0 + 3 s (2 s remaining).
        let t_hover = t0 + Duration::from_secs(3);
        mgr.set_hovered(Some(id), t_hover);
        assert!(!mgr.expire(t0 + Duration::from_secs(10)));
        assert_eq!(mgr.toasts().len(), 1);
        assert_eq!(mgr.next_expiry(), None);

        // Unhover at t0 + 10 s: should expire at t0 + 12 s.
        let t_leave = t0 + Duration::from_secs(10);
        mgr.set_hovered(None, t_leave);
        assert!(!mgr.expire(t_leave + Duration::from_secs(1)));
        assert!(mgr.expire(t_leave + Duration::from_secs(2)));
        assert!(mgr.is_empty());
    }

    #[test]
    fn manual_dismiss_removes_toast() {
        let mut mgr = ToastManager::new();
        let t0 = Instant::now();
        let id = mgr.push(ToastKind::Error, "syntax error".into(), t0);
        assert!(mgr.dismiss(id));
        assert!(!mgr.dismiss(id));
        assert!(mgr.is_empty());
    }
}
