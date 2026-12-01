//! `Tab` completion popup of the input editor (SPEC 09): anchored above the
//! editor cursor, at most [`MAX_VISIBLE_ROWS`] rows with scroll, each row
//! with its label and a source tag in `ui.text_muted`.

use winit::window::CursorIcon;

use crate::config::theme::Theme;
use crate::editor::CompletionItem;
use crate::event::TabId;
use crate::renderer::Renderer;

use super::layout::{Rect, rgba};
use super::primitives::{RectInstance, UiDrawList};
use super::state::{HitRegion, UiState, WidgetId};
use super::text::{TextCache, UiFont};

/// Rows shown at once; the list scrolls with the selection.
pub const MAX_VISIBLE_ROWS: usize = 10;
const ROW_HEIGHT_LOGICAL: f32 = 24.0;
const MIN_WIDTH_LOGICAL: f32 = 220.0;
const MAX_WIDTH_LOGICAL: f32 = 560.0;

/// Open popup: candidates of one tab's editor.
#[derive(Debug, Clone)]
pub struct CompletionPopup {
    pub tab: TabId,
    pub items: Vec<CompletionItem>,
    pub selected: usize,
    /// First visible row.
    pub scroll: usize,
    /// Byte where the completed token starts: deleting before it closes
    /// the popup.
    pub token_start: usize,
    /// Last drawn rectangle (clicks outside close it).
    pub rect: Rect,
}

impl CompletionPopup {
    pub fn new(tab: TabId, items: Vec<CompletionItem>, token_start: usize) -> Self {
        Self {
            tab,
            items,
            selected: 0,
            scroll: 0,
            token_start,
            rect: Rect::default(),
        }
    }

    pub fn selected_item(&self) -> Option<&CompletionItem> {
        self.items.get(self.selected)
    }

    /// Next candidate (wraps around).
    pub fn next(&mut self) {
        if !self.items.is_empty() {
            self.selected = (self.selected + 1) % self.items.len();
            self.follow_selection();
        }
    }

    /// Previous candidate (wraps around).
    pub fn prev(&mut self) {
        if !self.items.is_empty() {
            self.selected = (self.selected + self.items.len() - 1) % self.items.len();
            self.follow_selection();
        }
    }

    /// New candidates after typing: keeps the selected one when it is still
    /// there, otherwise selects the first.
    pub fn set_items(&mut self, items: Vec<CompletionItem>) {
        let keep = self
            .selected_item()
            .map(|i| (i.insert_text.clone(), i.kind));
        self.items = items;
        self.selected = keep
            .and_then(|(text, kind)| {
                self.items
                    .iter()
                    .position(|i| i.insert_text == text && i.kind == kind)
            })
            .unwrap_or(0);
        self.follow_selection();
    }

    /// Scrolls so the selected row is visible.
    fn follow_selection(&mut self) {
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + MAX_VISIBLE_ROWS {
            self.scroll = self.selected + 1 - MAX_VISIBLE_ROWS;
        }
        let max_scroll = self.items.len().saturating_sub(MAX_VISIBLE_ROWS);
        self.scroll = self.scroll.min(max_scroll);
    }

    /// Candidate index of a visible row.
    pub fn index_of_row(&self, row: usize) -> usize {
        self.scroll + row
    }
}

/// Draws `popup` above `anchor` (the editor cursor rectangle), kept inside
/// `bounds`, and registers one hit region per visible row.
#[allow(clippy::too_many_arguments)]
pub fn render_completion_popup(
    popup: &mut CompletionPopup,
    anchor: Rect,
    bounds: Rect,
    ui_state: &UiState,
    theme: &Theme,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    if popup.items.is_empty() || bounds.w <= 0.0 || bounds.h <= 0.0 {
        popup.rect = Rect::default();
        return;
    }
    out.finish_layer();

    let border_w = (1.0 * scale).round().max(1.0);
    let row_h = (ROW_HEIGHT_LOGICAL * scale).round();
    let pad = (4.0 * scale).round();
    let text_pad = (10.0 * scale).round();
    let gap = (12.0 * scale).round();
    let label_font = (13.0 * scale).round().max(9.0);
    let tag_font = (11.0 * scale).round().max(8.0);

    // Width: the widest visible label + tag, within limits.
    let visible = popup.items.len().min(MAX_VISIBLE_ROWS);
    let mut content_w: f32 = 0.0;
    for item in popup.items.iter().skip(popup.scroll).take(visible) {
        let label = text_cache
            .shape(
                renderer.fonts_mut(),
                &item.label,
                UiFont::Mono,
                label_font,
                400,
                None,
            )
            .width;
        let tag = text_cache
            .shape(
                renderer.fonts_mut(),
                item.kind.tag(),
                UiFont::Sans,
                tag_font,
                400,
                None,
            )
            .width;
        content_w = content_w.max(label + gap + tag);
    }
    let max_w = (MAX_WIDTH_LOGICAL * scale).round().min(bounds.w);
    let w = (content_w + text_pad * 2.0 + pad * 2.0)
        .ceil()
        .clamp((MIN_WIDTH_LOGICAL * scale).round().min(max_w), max_w);
    let h = (visible as f32 * row_h + pad * 2.0).min(bounds.h);

    // Above the cursor; below it only when there is no room above.
    let x = anchor.x.min(bounds.right() - w).max(bounds.x).round();
    let above = anchor.y - h - pad;
    let y = if above >= bounds.y {
        above
    } else {
        (anchor.bottom() + pad).min(bounds.bottom() - h)
    }
    .round();
    let rect = Rect::new(x, y, w, h);
    popup.rect = rect;

    let radius = (6.0 * scale).round();
    out.push_rect(RectInstance {
        pos: [rect.x, rect.y],
        size: [rect.w, rect.h],
        color: rgba(theme.ui.surface_elevated, 0.99),
        border_color: rgba(theme.ui.border, 1.0),
        clip: [0.0; 4],
        radius: [radius; 4],
        border_width: border_w,
        shadow_blur: (16.0 * scale).round(),
        shadow_offset: [0.0, (6.0 * scale).round()],
        shadow_color: [0.0, 0.0, 0.0, 0.40],
    });

    let clip = rect.clip_array();
    for row in 0..visible {
        let index = popup.index_of_row(row);
        let Some(item) = popup.items.get(index) else {
            break;
        };
        let row_rect = Rect::new(
            rect.x + pad,
            rect.y + pad + row as f32 * row_h,
            (rect.w - pad * 2.0).max(0.0),
            row_h,
        );
        let id = WidgetId::CompletionItem(row);
        let highlighted = index == popup.selected || ui_state.hovered == Some(id);
        if highlighted {
            out.push_rect(RectInstance {
                pos: [row_rect.x, row_rect.y],
                size: [row_rect.w, row_rect.h],
                color: rgba(
                    theme.ui.accent,
                    if index == popup.selected { 0.22 } else { 0.12 },
                ),
                border_color: [0.0; 4],
                clip,
                radius: [(4.0 * scale).round(); 4],
                border_width: 0.0,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
        }

        let tag = text_cache
            .shape(
                renderer.fonts_mut(),
                item.kind.tag(),
                UiFont::Sans,
                tag_font,
                400,
                None,
            )
            .clone();
        let tag_x = row_rect.right() - text_pad - tag.width;
        let label_w = (tag_x - gap - row_rect.x - text_pad).max(8.0);
        let label = text_cache
            .shape(
                renderer.fonts_mut(),
                &item.label,
                UiFont::Mono,
                label_font,
                400,
                Some(label_w),
            )
            .clone();
        let label_clip = Rect::new(row_rect.x, row_rect.y, label_w + text_pad, row_rect.h)
            .intersect(rect)
            .clip_array();
        renderer.emit_ui_text(
            &label,
            [
                row_rect.x + text_pad,
                row_rect.y + ((row_h - label.height) * 0.5).floor(),
            ],
            rgba(theme.foreground, 1.0),
            label_clip,
            out,
        );
        renderer.emit_ui_text(
            &tag,
            [tag_x, row_rect.y + ((row_h - tag.height) * 0.5).floor()],
            rgba(theme.ui.text_muted, 1.0),
            clip,
            out,
        );
        hits.push(HitRegion {
            id,
            rect: row_rect,
            cursor: CursorIcon::Pointer,
            tooltip: None,
            enabled: true,
        });
    }

    // Scroll indicator when more rows exist.
    if popup.items.len() > MAX_VISIBLE_ROWS {
        let track_h = rect.h - pad * 2.0;
        let thumb_h =
            (track_h * MAX_VISIBLE_ROWS as f32 / popup.items.len() as f32).max(row_h * 0.5);
        let max_scroll = (popup.items.len() - MAX_VISIBLE_ROWS) as f32;
        let thumb_y = rect.y + pad + (track_h - thumb_h) * (popup.scroll as f32 / max_scroll);
        let bar_w = (3.0 * scale).round().max(2.0);
        out.push_rect(RectInstance {
            pos: [rect.right() - bar_w - border_w * 2.0, thumb_y],
            size: [bar_w, thumb_h],
            color: rgba(theme.ui.text_muted, 0.45),
            border_color: [0.0; 4],
            clip,
            radius: [bar_w * 0.5; 4],
            border_width: 0.0,
            shadow_blur: 0.0,
            shadow_offset: [0.0; 2],
            shadow_color: [0.0; 4],
        });
    }
    out.finish_layer();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::CompletionKind;

    fn items(n: usize) -> Vec<CompletionItem> {
        (0..n)
            .map(|i| CompletionItem {
                label: format!("c{i}"),
                insert_text: format!("c{i}"),
                detail: None,
                kind: CompletionKind::File,
                replace: 0..1,
            })
            .collect()
    }

    #[test]
    fn navigation_wraps_and_scrolls() {
        let mut p = CompletionPopup::new(TabId(1), items(15), 0);
        p.prev();
        assert_eq!((p.selected, p.scroll), (14, 5));
        p.next();
        assert_eq!((p.selected, p.scroll), (0, 0));
        for _ in 0..10 {
            p.next();
        }
        assert_eq!((p.selected, p.scroll), (10, 1));
        assert_eq!(p.index_of_row(0), 1);
    }

    #[test]
    fn refilter_keeps_the_selection() {
        let mut p = CompletionPopup::new(TabId(1), items(5), 0);
        p.next();
        p.next();
        assert_eq!(p.selected_item().map(|i| i.label.as_str()), Some("c2"));
        let mut fewer = items(5);
        fewer.remove(0);
        p.set_items(fewer);
        assert_eq!(p.selected_item().map(|i| i.label.as_str()), Some("c2"));
        p.set_items(items(1));
        assert_eq!(p.selected, 0);
    }
}
