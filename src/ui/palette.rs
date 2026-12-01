//! Command palette modal (`Ctrl+Shift+P` / `Cmd+Shift+P`) with fuzzy search
//! across actions, open tabs, shell profiles, and themes (SPEC 07).

use winit::window::CursorIcon;

use crate::bindings::Action;
use crate::config::theme::{Rgb, Theme};
use crate::event::TabId;
use crate::renderer::Renderer;

use super::icons::Icon;
use super::layout::{Align, Padding, Rect, Row, rgba};
use super::primitives::{RectInstance, UiDrawList};
use super::settings::fields::SettingsPage;
use super::state::{HitRegion, UiState, WidgetId};
use super::text::{TextCache, UiFont};

const MODAL_WIDTH_LOGICAL: f32 = 520.0;
const INPUT_HEIGHT_LOGICAL: f32 = 42.0;
const ROW_HEIGHT_LOGICAL: f32 = 34.0;
const MAX_VISIBLE_ROWS: usize = 10;

/// Kind of item executable from the command palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteKind {
    Action(Action),
    Tab(TabId),
    Profile(String),
    Theme(String),
    /// Opens the settings screen on a page (SPEC 10).
    SettingsPage(SettingsPage),
}

/// One searchable entry in the command palette.
#[derive(Debug, Clone)]
pub struct PaletteEntry {
    pub kind: PaletteKind,
    pub category: &'static str,
    pub title: String,
    pub shortcut: Option<String>,
    pub icon: Icon,
}

/// Fuzzy subsequence match score (higher is better; `None` if not a match).
///
/// Rewards consecutive matches, word-boundary starts, and prefix matches while
/// mildly penalizing gaps and extra length so tighter matches rank first.
pub fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    FuzzyQuery::new(query).score(text, &mut Vec::new())
}

/// A query prepared once for scoring many texts ([`fuzzy_score`] without
/// per-text allocations: the caller lends a reusable buffer). Texts that are
/// not even a subsequence are rejected before any work.
#[derive(Debug, Clone)]
pub struct FuzzyQuery {
    q: Vec<char>,
}

impl FuzzyQuery {
    pub fn new(query: &str) -> Self {
        Self {
            q: query
                .trim()
                .chars()
                .filter(|c| !c.is_whitespace())
                .flat_map(char::to_lowercase)
                .collect(),
        }
    }

    /// Same score as [`fuzzy_score`]; `buf` is scratch space.
    pub fn score(&self, text: &str, buf: &mut Vec<char>) -> Option<i32> {
        let q = &self.q;
        if q.is_empty() {
            return Some(0);
        }
        // Cheap rejection: a match (subsequence or substring) needs every
        // query char in order.
        // ASCII text (the common case for commands) lowercases byte by byte,
        // with the same result as `char::to_lowercase`.
        let ascii = text.is_ascii();
        let mut qi = 0;
        let mut step = |c: char| {
            if c == q[qi] {
                qi += 1;
            }
            qi == q.len()
        };
        let found = if ascii {
            text.bytes()
                .any(|b| step(char::from(b.to_ascii_lowercase())))
        } else {
            text.chars().flat_map(char::to_lowercase).any(step)
        };
        if !found {
            return None;
        }
        buf.clear();
        if ascii {
            buf.extend(text.bytes().map(|b| char::from(b.to_ascii_lowercase())));
        } else {
            buf.extend(text.chars().flat_map(char::to_lowercase));
        }
        let t: &[char] = buf;
        if q.len() > t.len() {
            return None;
        }

        let is_boundary = |idx: usize| -> bool {
            idx == 0 || matches!(t[idx - 1], ' ' | '-' | '_' | '/' | '\\' | ':' | '.')
        };
        let mut best_sub: Option<i32> = None;
        for start in 0..=t.len() - q.len() {
            if t[start] == q[0] && t[start..start + q.len()] == q[..] {
                let mut s: i32 = if start == 0 {
                    (q.len() as i32) * 24 + 65
                } else if is_boundary(start) {
                    (q.len() as i32) * 24 + 45
                } else {
                    (q.len() as i32) * 12 + 8
                };
                s -= (start as i32).min(16);
                s -= (t.len() as i32) / 8;
                best_sub = Some(best_sub.map_or(s, |cur| cur.max(s)));
            }
        }

        let mut score: i32 = 0;
        let mut qi = 0;
        let mut streak: i32 = 0;
        let mut prev_match: Option<usize> = None;

        for (ti, &tc) in t.iter().enumerate() {
            if qi < q.len() && tc == q[qi] {
                score += 10;
                if ti == 0 {
                    score += 24;
                } else if is_boundary(ti) {
                    score += 20;
                }
                if prev_match.is_some_and(|p| p + 1 == ti) {
                    streak += 1;
                    score += 10 + streak * 2;
                } else {
                    if let Some(p) = prev_match {
                        score -= ((ti - p - 1) as i32).min(8);
                    }
                    streak = 0;
                }
                prev_match = Some(ti);
                qi += 1;
            }
        }

        if qi != q.len() {
            return best_sub;
        }
        score -= (t.len() as i32) / 8;
        Some(best_sub.map_or(score, |sub| sub.max(score)))
    }
}

/// Interactive state of the open command palette.
#[derive(Debug, Clone)]
pub struct PaletteState {
    pub query: String,
    pub entries: Vec<PaletteEntry>,
    pub filtered: Vec<usize>,
    pub selected: usize,
    pub scroll: usize,
    pub modal_rect: Rect,
    pub list_rect: Rect,
    /// Entry waiting for its second `Enter` (SPEC 09 two-step actions) and
    /// its original title.
    confirming: Option<(usize, String)>,
}

impl PaletteState {
    pub fn new(entries: Vec<PaletteEntry>) -> Self {
        let mut state = Self {
            query: String::new(),
            entries,
            filtered: Vec::new(),
            selected: 0,
            scroll: 0,
            modal_rect: Rect::default(),
            list_rect: Rect::default(),
            confirming: None,
        };
        state.refilter();
        state
    }

    /// Recomputes `filtered` using [`fuzzy_score`] over `category` + `title`.
    pub fn refilter(&mut self) {
        self.cancel_confirm();
        if self.query.trim().is_empty() {
            self.filtered = (0..self.entries.len()).collect();
        } else {
            let mut scored: Vec<(i32, usize)> = self
                .entries
                .iter()
                .enumerate()
                .filter_map(|(idx, e)| {
                    let title_score = fuzzy_score(&self.query, &e.title);
                    let combined = format!("{} {}", e.category, e.title);
                    let combined_score = fuzzy_score(&self.query, &combined).map(|s| s - 4);
                    let best = match (title_score, combined_score) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        (Some(a), None) => Some(a),
                        (None, Some(b)) => Some(b),
                        (None, None) => None,
                    }?;
                    Some((best, idx))
                })
                .collect();
            scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            self.filtered = scored.into_iter().map(|(_, idx)| idx).collect();
        }
        self.selected = 0;
        self.scroll = 0;
    }

    pub fn move_up(&mut self) {
        self.cancel_confirm();
        if self.filtered.is_empty() {
            return;
        }
        self.selected = if self.selected == 0 {
            self.filtered.len() - 1
        } else {
            self.selected - 1
        };
        self.ensure_selected_visible();
    }

    pub fn move_down(&mut self) {
        self.cancel_confirm();
        if self.filtered.is_empty() {
            return;
        }
        self.selected = (self.selected + 1) % self.filtered.len();
        self.ensure_selected_visible();
    }

    pub fn scroll_by(&mut self, delta_rows: isize) -> bool {
        let max_scroll = self.filtered.len().saturating_sub(MAX_VISIBLE_ROWS);
        let next = (self.scroll as isize + delta_rows).clamp(0, max_scroll as isize) as usize;
        if next == self.scroll {
            return false;
        }
        self.scroll = next;
        true
    }

    /// Selects the `filtered_idx`-th visible entry (a click); a different
    /// entry cancels a pending confirmation.
    pub fn select(&mut self, filtered_idx: usize) {
        if filtered_idx < self.filtered.len() && filtered_idx != self.selected {
            self.cancel_confirm();
            self.selected = filtered_idx;
            self.ensure_selected_visible();
        }
    }

    /// Whether the selected entry already asked for confirmation.
    pub fn confirming_selected(&self) -> bool {
        let selected = self.filtered.get(self.selected).copied();
        self.confirming
            .as_ref()
            .is_some_and(|(idx, _)| Some(*idx) == selected)
    }

    /// First step of a two-step action: the selected row shows `text` and
    /// the palette stays open until a second `Enter`.
    pub fn ask_confirm(&mut self, text: String) {
        self.cancel_confirm();
        let Some(&idx) = self.filtered.get(self.selected) else {
            return;
        };
        if let Some(entry) = self.entries.get_mut(idx) {
            let original = std::mem::replace(&mut entry.title, text);
            self.confirming = Some((idx, original));
        }
    }

    /// Moving the selection (or typing) cancels a pending confirmation.
    fn cancel_confirm(&mut self) {
        if let Some((idx, title)) = self.confirming.take()
            && let Some(entry) = self.entries.get_mut(idx)
        {
            entry.title = title;
        }
    }

    pub fn selected_entry(&self) -> Option<&PaletteEntry> {
        let &entry_idx = self.filtered.get(self.selected)?;
        self.entries.get(entry_idx)
    }

    pub fn entry_at_filtered(&self, filtered_idx: usize) -> Option<&PaletteEntry> {
        let &entry_idx = self.filtered.get(filtered_idx)?;
        self.entries.get(entry_idx)
    }

    fn ensure_selected_visible(&mut self) {
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + MAX_VISIBLE_ROWS {
            self.scroll = self.selected + 1 - MAX_VISIBLE_ROWS;
        }
    }
}

/// Renders the command palette modal on its own topmost layer in `out`.
#[allow(clippy::too_many_arguments)]
pub fn render_palette(
    state: &mut PaletteState,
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
    if alpha <= 0.01 || viewport.w <= 0.0 || viewport.h <= 0.0 {
        state.modal_rect = Rect::default();
        state.list_rect = Rect::default();
        return;
    }

    out.finish_layer();

    // Subtle full-window backdrop scrim.
    out.push_rect(RectInstance::solid(
        [viewport.x, viewport.y],
        [viewport.w, viewport.h],
        rgba(Rgb(0, 0, 0), 0.35 * alpha),
    ));

    let border_w = (1.0 * scale).round().max(1.0);
    let modal_w = (MODAL_WIDTH_LOGICAL * scale)
        .round()
        .min((viewport.w - (32.0 * scale).round()).max(220.0));
    let input_h = (INPUT_HEIGHT_LOGICAL * scale).round();
    let row_h = (ROW_HEIGHT_LOGICAL * scale).round();
    let list_pad = (6.0 * scale).round();
    let visible_rows = state.filtered.len().clamp(1, MAX_VISIBLE_ROWS);
    let list_h = visible_rows as f32 * row_h + list_pad * 2.0;
    let modal_h =
        (input_h + border_w + list_h).min((viewport.h - (32.0 * scale).round()).max(120.0));

    let modal_x = (viewport.x + (viewport.w - modal_w) * 0.5).round();
    let modal_y = (viewport.y + (viewport.h * 0.14).max(44.0 * scale))
        .min((viewport.bottom() - modal_h - (16.0 * scale).round()).max(viewport.y + 8.0))
        .round();
    let modal = Rect::new(modal_x, modal_y, modal_w, modal_h);
    state.modal_rect = modal;

    let radius = (10.0 * scale).round();
    out.push_rect(RectInstance {
        pos: [modal.x, modal.y],
        size: [modal.w, modal.h],
        color: rgba(theme.ui.surface_elevated, 0.99 * alpha),
        border_color: rgba(theme.ui.border, alpha),
        clip: [0.0; 4],
        radius: [radius; 4],
        border_width: border_w,
        shadow_blur: (24.0 * scale).round(),
        shadow_offset: [0.0, (10.0 * scale).round()],
        shadow_color: [0.0, 0.0, 0.0, 0.45 * alpha],
    });

    // Search input row.
    let input_rect = Rect::new(modal.x, modal.y, modal.w, input_h);
    let input_inner = input_rect.inset(Padding::xy((14.0 * scale).round(), 0.0));
    let mut irow = Row::new(input_inner, (10.0 * scale).round(), Align::Center);

    let search_icon_sz = (15.0 * scale).round().max(10.0);
    let icon_slot = irow.next(search_icon_sz, search_icon_sz);
    emit_icon(
        Icon::Search,
        icon_slot,
        search_icon_sz,
        rgba(theme.ui.accent, alpha),
        input_rect.clip_array(),
        renderer,
        text_cache,
        out,
    );

    let text_area = irow.remaining_rect();
    let input_font = (14.0 * scale).round().max(10.0);
    let (display_str, display_color) = if state.query.is_empty() {
        (
            "Type a command, tab, profile, or theme...".to_owned(),
            rgba(theme.ui.text_muted, 0.70 * alpha),
        )
    } else {
        (format!("{}|", state.query), rgba(theme.foreground, alpha))
    };
    let shaped = text_cache
        .shape(
            renderer.fonts_mut(),
            &display_str,
            UiFont::Sans,
            input_font,
            400,
            Some(text_area.w.max(8.0)),
        )
        .clone();
    let ty = text_area.y + ((text_area.h - shaped.height) * 0.5).floor();
    renderer.emit_ui_text(
        &shaped,
        [text_area.x, ty],
        display_color,
        text_area.intersect(modal).clip_array(),
        out,
    );

    // Separator between input and results list.
    let sep_y = input_rect.bottom();
    out.push_rect(RectInstance::solid(
        [modal.x + border_w, sep_y],
        [(modal.w - border_w * 2.0).max(0.0), border_w],
        rgba(theme.ui.border, alpha),
    ));

    // Results list.
    let list_y = sep_y + border_w;
    let list_rect = Rect::new(modal.x, list_y, modal.w, (modal.bottom() - list_y).max(0.0));
    state.list_rect = list_rect;

    if state.filtered.is_empty() {
        let empty = text_cache
            .shape(
                renderer.fonts_mut(),
                "No matching commands",
                UiFont::Sans,
                (12.5 * scale).round().max(9.0),
                400,
                Some(list_rect.w - (28.0 * scale).round()),
            )
            .clone();
        let ex = list_rect.x + ((list_rect.w - empty.width) * 0.5).floor();
        let ey = list_rect.y + ((list_rect.h - empty.height) * 0.5).floor();
        renderer.emit_ui_text(
            &empty,
            [ex, ey],
            rgba(theme.ui.text_muted, 0.80 * alpha),
            list_rect.clip_array(),
            out,
        );
        return;
    }

    let item_pad_x = (6.0 * scale).round();
    let item_radius = (6.0 * scale).round();
    let icon_sz = (13.0 * scale).round().max(9.0);
    let title_font = (13.0 * scale).round().max(9.0);
    let badge_font = (11.0 * scale).round().max(8.0);
    let cat_font = (11.0 * scale).round().max(8.0);

    let max_scroll = state.filtered.len().saturating_sub(MAX_VISIBLE_ROWS);
    state.scroll = state.scroll.min(max_scroll);

    for (vis_i, &entry_idx) in state
        .filtered
        .iter()
        .enumerate()
        .skip(state.scroll)
        .take(MAX_VISIBLE_ROWS)
    {
        let Some(entry) = state.entries.get(entry_idx) else {
            continue;
        };
        let row_y = list_rect.y + list_pad + (vis_i - state.scroll) as f32 * row_h;
        if row_y + row_h > list_rect.bottom() + 1.0 {
            break;
        }
        let row_rect = Rect::new(
            list_rect.x + item_pad_x,
            row_y,
            (list_rect.w - item_pad_x * 2.0).max(0.0),
            row_h,
        );
        let id = WidgetId::PaletteItem(vis_i);
        let is_selected = vis_i == state.selected || ui_state.hovered == Some(id);

        if is_selected {
            out.push_rect(RectInstance {
                pos: [row_rect.x, row_rect.y],
                size: [row_rect.w, row_rect.h],
                color: rgba(theme.ui.accent, 0.18 * alpha),
                border_color: [0.0; 4],
                clip: list_rect.clip_array(),
                radius: [item_radius; 4],
                border_width: 0.0,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
        }

        let inner = row_rect.inset(Padding::xy((10.0 * scale).round(), 0.0));
        let mut rrow = Row::new(inner, (8.0 * scale).round(), Align::Center);

        // Left icon.
        let icon_slot = rrow.next(icon_sz, icon_sz);
        emit_icon(
            entry.icon,
            icon_slot,
            icon_sz,
            if is_selected {
                rgba(theme.ui.accent, alpha)
            } else {
                rgba(theme.ui.text_muted, 0.85 * alpha)
            },
            row_rect.clip_array(),
            renderer,
            text_cache,
            out,
        );

        // Right shortcut badge (if present).
        if let Some(shortcut) = &entry.shortcut {
            let shaped_kb = text_cache
                .shape(
                    renderer.fonts_mut(),
                    shortcut,
                    UiFont::Sans,
                    badge_font,
                    500,
                    None,
                )
                .clone();
            let bpad_x = (6.0 * scale).round();
            let bpad_y = (2.0 * scale).round();
            let bw = shaped_kb.width.ceil() + bpad_x * 2.0;
            let bh = (shaped_kb.height.ceil() + bpad_y * 2.0).min(inner.h - 4.0);
            let bslot = rrow.next_right(bw, bh);
            out.push_rect(RectInstance {
                pos: [bslot.x, bslot.y],
                size: [bslot.w, bslot.h],
                color: rgba(theme.ui.surface, 0.9 * alpha),
                border_color: rgba(theme.ui.border, 0.8 * alpha),
                clip: row_rect.clip_array(),
                radius: [(4.0 * scale).round(); 4],
                border_width: border_w,
                shadow_blur: 0.0,
                shadow_offset: [0.0; 2],
                shadow_color: [0.0; 4],
            });
            let bx = bslot.x + ((bslot.w - shaped_kb.width) * 0.5).floor();
            let by = bslot.y + ((bslot.h - shaped_kb.height) * 0.5).floor();
            renderer.emit_ui_text(
                &shaped_kb,
                [bx, by],
                rgba(theme.ui.text_muted, 0.95 * alpha),
                bslot.clip_array(),
                out,
            );
        }

        // Category label (muted) before title.
        let shaped_cat = text_cache
            .shape(
                renderer.fonts_mut(),
                entry.category,
                UiFont::Sans,
                cat_font,
                500,
                None,
            )
            .clone();
        let cat_slot = rrow.next(shaped_cat.width.ceil(), inner.h);
        let cy = cat_slot.y + ((cat_slot.h - shaped_cat.height) * 0.5).floor();
        renderer.emit_ui_text(
            &shaped_cat,
            [cat_slot.x, cy],
            rgba(theme.ui.text_muted, 0.75 * alpha),
            row_rect.clip_array(),
            out,
        );

        // Title.
        let title_area = rrow.remaining_rect();
        if title_area.w > 4.0 {
            let shaped_title = text_cache
                .shape(
                    renderer.fonts_mut(),
                    &entry.title,
                    UiFont::Sans,
                    title_font,
                    if is_selected { 500 } else { 400 },
                    Some(title_area.w),
                )
                .clone();
            let ty = title_area.y + ((title_area.h - shaped_title.height) * 0.5).floor();
            renderer.emit_ui_text(
                &shaped_title,
                [title_area.x, ty],
                rgba(theme.foreground, alpha),
                title_area.intersect(row_rect).clip_array(),
                out,
            );
        }

        hits.push(HitRegion {
            id,
            rect: row_rect,
            cursor: CursorIcon::Pointer,
            tooltip: None,
            enabled: true,
        });
    }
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
    fn fuzzy_score_empty_query_matches_everything() {
        assert_eq!(fuzzy_score("", "New Tab"), Some(0));
        assert_eq!(fuzzy_score("   ", "Toggle Sidebar"), Some(0));
    }

    #[test]
    fn fuzzy_score_ranks_prefix_and_word_boundaries_higher() {
        let exact = fuzzy_score("new", "New Tab").expect("prefix match");
        let mid = fuzzy_score("new", "Open New Tab").expect("word match");
        let scattered = fuzzy_score("new", "N_e_w_something_long").expect("scattered match");
        assert!(exact > mid, "exact={exact}, mid={mid}");
        assert!(mid > scattered, "mid={mid}, scattered={scattered}");

        let boundary = fuzzy_score("nt", "New Tab").expect("boundary");
        let inside = fuzzy_score("nt", "Current").expect("inside");
        assert!(boundary > inside, "boundary={boundary}, inside={inside}");
    }

    #[test]
    fn fuzzy_score_rejects_non_subsequences_and_is_case_insensitive() {
        assert_eq!(fuzzy_score("xyz", "New Tab"), None);
        assert_eq!(fuzzy_score("bat", "Tab"), None);
        assert!(fuzzy_score("TOGGLE", "toggle sidebar").is_some());
    }

    #[test]
    fn palette_filters_and_navigates() {
        let entries = vec![
            PaletteEntry {
                kind: PaletteKind::Action(Action::NewTab),
                category: "Action",
                title: "New Tab".to_owned(),
                shortcut: Some("Ctrl+Shift+T".to_owned()),
                icon: Icon::Plus,
            },
            PaletteEntry {
                kind: PaletteKind::Theme("Tokyo Night".to_owned()),
                category: "Theme",
                title: "Tokyo Night".to_owned(),
                shortcut: None,
                icon: Icon::Settings,
            },
            PaletteEntry {
                kind: PaletteKind::Profile("PowerShell".to_owned()),
                category: "Profile",
                title: "PowerShell".to_owned(),
                shortcut: None,
                icon: Icon::SquareTerminal,
            },
        ];
        let mut p = PaletteState::new(entries);
        assert_eq!(p.filtered.len(), 3);
        p.move_down();
        assert_eq!(p.selected, 1);
        p.move_up();
        assert_eq!(p.selected, 0);
        p.move_up();
        assert_eq!(p.selected, 2);

        p.query = "tokyo".to_owned();
        p.refilter();
        assert_eq!(p.filtered.len(), 1);
        assert_eq!(
            p.selected_entry().map(|e| &e.kind),
            Some(&PaletteKind::Theme("Tokyo Night".to_owned()))
        );
    }

    #[test]
    fn two_step_confirmation_and_cancel() {
        let entry = |title: &str| PaletteEntry {
            kind: PaletteKind::Theme(title.to_owned()),
            category: "Action",
            title: title.to_owned(),
            shortcut: None,
            icon: Icon::Terminal,
        };
        let mut p = PaletteState::new(vec![entry("Clear history"), entry("Other")]);
        assert!(!p.confirming_selected());
        p.ask_confirm("Confirm: clear 3 entries?".to_owned());
        assert!(p.confirming_selected());
        assert_eq!(
            p.selected_entry().map(|e| e.title.as_str()),
            Some("Confirm: clear 3 entries?")
        );
        // Moving the selection cancels and restores the title.
        p.move_down();
        p.move_up();
        assert!(!p.confirming_selected());
        assert_eq!(
            p.selected_entry().map(|e| e.title.as_str()),
            Some("Clear history")
        );
        // Typing cancels too.
        p.ask_confirm("Confirm?".to_owned());
        p.query.push('c');
        p.refilter();
        assert!(!p.confirming_selected());
        assert!(p.entries.iter().all(|e| !e.title.starts_with("Confirm")));
    }
}
