//! Settings screen (SPEC 10): full-window overlay with categories, controls,
//! theme gallery, keybinding editor and `config.json` editor.
//!
//! Layout: a header (title, search box, `×`), the category column on the
//! left and the scrollable page on the right. The overlay is opaque
//! (`ui.surface`): while it is open the terminal underneath is not redrawn
//! for PTY output and no key or click reaches it. Closed, it costs nothing:
//! `App` holds `Option<SettingsState>` and drops it on close.

pub mod color_picker;
pub mod controls;
pub mod fields;
pub mod font_picker;
mod interact;
pub mod json_page;
pub mod keybindings;
mod pages;
pub mod profiles;
mod search;
pub mod theme_editor;
pub mod themes;
pub mod transfer;
pub mod worker;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use serde_json::Value;
use winit::window::CursorIcon;

use crate::bindings::Action;
use crate::config::patch::ConfigPatch;
use crate::config::theme::Theme;
use crate::renderer::Renderer;

use self::controls::{DropdownState, LineEdit};
use self::fields::SettingsPage;
use self::font_picker::FontPicker;
use super::icons::Icon;
use super::layout::{Rect, rgba};
use super::primitives::{RectInstance, UiDrawList};
use super::state::{HitRegion, UiState, WidgetId};
use super::text::{ShapedText, TextCache, UiFont};

const HEADER_HEIGHT_LOGICAL: f32 = 52.0;
const CATEGORY_WIDTH_LOGICAL: f32 = 200.0;
const CATEGORY_ROW_LOGICAL: f32 = 32.0;
const SEARCH_WIDTH_LOGICAL: f32 = 320.0;
const CONTENT_MAX_WIDTH_LOGICAL: f32 = 760.0;

/// Problem found in the config.json editor text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize, // 0-based
    pub col: usize,
    pub severity: Severity,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// Buttons of the settings screen that are not tied to a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsButton {
    Close,
    /// `Open theme gallery` under the theme dropdown.
    ThemeGallery,
    PauseHistory,
    ClearHistory,
    ResetStats,
    OpenStats,
    NewProfile,
    /// Operation on a row of the profile list.
    Profile(u16, profiles::ProfileOp),
    /// Operation on a row of the keybinding list.
    Key(Action, keybindings::KeyOp),
    /// Leaves the theme editor.
    ThemeBack,
    ExportSettings,
    ImportSettings,
    /// `Import` in the import summary.
    ConfirmImport,
    CancelImport,
    ImportTheme,
    OpenConfigFolder,
    ResetAll,
    JsonSave,
    JsonDiscard,
    JsonCancel,
    JsonReload,
    JsonKeepMine,
}

/// Destructive buttons waiting for their second click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmTarget {
    ClearHistory,
    ResetStats,
    /// Row of the profile list.
    DeleteProfile(u16),
    /// Card of the theme gallery.
    DeleteTheme(u16),
    ResetAll,
}

impl ConfirmTarget {
    /// The widget that confirms this target with its second click.
    pub fn widget(self) -> WidgetId {
        match self {
            ConfirmTarget::ClearHistory => WidgetId::SettingsButton(SettingsButton::ClearHistory),
            ConfirmTarget::ResetStats => WidgetId::SettingsButton(SettingsButton::ResetStats),
            ConfirmTarget::DeleteProfile(row) => {
                WidgetId::SettingsButton(SettingsButton::Profile(row, profiles::ProfileOp::Delete))
            }
            ConfirmTarget::ResetAll => WidgetId::SettingsButton(SettingsButton::ResetAll),
            ConfirmTarget::DeleteTheme(card) => {
                WidgetId::ThemeCardAction(card as usize, themes::ThemeAction::Delete)
            }
        }
    }
}

/// One card of the theme gallery.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeCard {
    pub theme: Arc<Theme>,
    pub bundled: bool,
    /// File of a user theme.
    pub file: Option<PathBuf>,
}

/// What the settings screen asks `App` to do.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsAction {
    /// Send to `settings-worker`.
    Patch(ConfigPatch),
    /// Run an existing action (history buttons).
    Perform(Action),
    /// Close the settings screen.
    Close,
    /// The font picker opened: fill `SettingsState::fonts` (once per run).
    NeedFonts,
    /// A theme file operation for `settings-worker`.
    ThemeFile(themes::ThemeFileOp),
    /// The edited theme is the active one: show it now, before its file
    /// is written.
    PreviewTheme(Box<Theme>),
    /// Open a native file dialog.
    Dialog(transfer::DialogKind),
    /// Import the inspected bundle.
    ImportBundle(PathBuf),
    OpenConfigFolder,
    /// Write the config.json page's text.
    SaveConfig(String),
    Toast {
        message: String,
        error: bool,
    },
    /// Put text on the clipboard.
    Copy(String),
    /// Paste the clipboard into the config.json page.
    Paste,
}

/// Result of an input event on the settings screen.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub redraw: bool,
    pub actions: Vec<SettingsAction>,
}

impl Outcome {
    fn redraw() -> Self {
        Self {
            redraw: true,
            actions: Vec::new(),
        }
    }
}

/// App data the pages show but do not own.
#[derive(Debug, Clone, Default)]
pub struct PageContext {
    /// Theme names for the theme dropdown.
    pub theme_names: Vec<String>,
    /// Visible shell profiles for `default_profile`.
    pub profile_names: Vec<String>,
    pub history_paused: bool,
    /// Profiles found on the system (SPEC 05).
    pub detected_profiles: Vec<profiles::DetectedProfile>,
    /// Detection finished.
    pub profiles_ready: bool,
    /// Command of the platform default profile (prefills `New profile`).
    pub default_command: String,
    /// `themes/` (where duplicated themes are written).
    pub themes_dir: Option<PathBuf>,
}

/// A slider being dragged: its value is shown live and written on release.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliderDrag {
    pub field: u16,
    pub track: Rect,
    pub value: f64,
}

/// State of the open settings screen.
#[derive(Debug)]
pub struct SettingsState {
    pub page: SettingsPage,
    pub search: String,
    /// Page scroll in physical pixels.
    pub scroll: f32,
    pub max_scroll: f32,
    pub focus: Option<WidgetId>,
    /// Scrollable page area of the last frame.
    pub content_rect: Rect,
    /// When the screen was opened, until its first frame is presented (for
    /// the `settings opened in N ms` log).
    pub opened_at: Option<Instant>,
    /// Effective configuration as JSON (refreshed on every reload; patched
    /// locally so a control shows its new value before the reload).
    pub values: Value,
    /// Text field being edited.
    pub edit: Option<(WidgetId, LineEdit)>,
    /// The edit does not parse (number fields): drawn in `ui.error`.
    pub edit_error: bool,
    /// Open dropdown and the JSON value of each option.
    pub dropdown: Option<(DropdownState, Vec<Value>)>,
    pub drag: Option<SliderDrag>,
    /// Slider tracks of the last frame, for clicks and drags.
    pub tracks: Vec<(u16, Rect)>,
    pub confirm: Option<ConfirmTarget>,
    /// Installed monospace families (cached by `FontSet` until restart).
    pub fonts: Option<Arc<[String]>>,
    pub font_picker: Option<FontPicker>,
    /// Profile selected in the `Profiles` page (by name, stable across
    /// reloads).
    pub profile_sel: Option<String>,
    /// Keybinding capture mode: the next key press binds this action.
    pub capture: Option<Action>,
    /// Message on the capturing row (`Add a modifier`).
    pub kb_notice: Option<(Action, &'static str)>,
    pub kb_conflict: Option<keybindings::Conflict>,
    pub kb_filter: String,
    /// `Apply to all platforms`: write `keybindings` instead of
    /// `keybindings.<os>`.
    pub kb_all: bool,
    /// Gallery cards, filled by `settings-worker` (`None` until then).
    pub themes: Option<Vec<ThemeCard>>,
    /// Theme files that could not be read.
    pub theme_warnings: Vec<String>,
    pub theme_editor: Option<theme_editor::ThemeEditor>,
    /// Export checkboxes (unchecked on every open and after each export).
    pub export_history: bool,
    pub export_stats: bool,
    /// Summary of the bundle picked for import, waiting for `Import`.
    pub import_preview: Option<(PathBuf, crate::config::transfer::ImportPreview)>,
    /// The config.json page (created when it is first shown).
    pub json: Option<json_page::JsonPage>,
}

impl SettingsState {
    pub fn new(page: SettingsPage, now: Instant, values: Value) -> Self {
        Self {
            page,
            search: String::new(),
            scroll: 0.0,
            max_scroll: 0.0,
            focus: None,
            content_rect: Rect::default(),
            opened_at: Some(now),
            values,
            edit: None,
            edit_error: false,
            dropdown: None,
            drag: None,
            tracks: Vec::new(),
            confirm: None,
            fonts: None,
            font_picker: None,
            profile_sel: None,
            capture: None,
            kb_notice: None,
            kb_conflict: None,
            kb_filter: String::new(),
            kb_all: false,
            themes: None,
            theme_warnings: Vec::new(),
            theme_editor: None,
            export_history: false,
            export_stats: false,
            import_preview: None,
            json: None,
        }
    }

    /// Shows `page` from its top. Returns whether anything changed.
    pub fn select_page(&mut self, page: SettingsPage) -> bool {
        self.dropdown = None;
        self.font_picker = None;
        self.confirm = None;
        self.capture = None;
        self.kb_conflict = None;
        if page != SettingsPage::Themes {
            self.theme_editor = None;
        }
        if self.page == page && self.scroll == 0.0 {
            return false;
        }
        self.page = page;
        self.scroll = 0.0;
        self.max_scroll = 0.0;
        true
    }

    /// Next (`delta = 1`) or previous (`-1`) category, wrapping around.
    pub fn cycle_page(&mut self, delta: isize) -> bool {
        let all = SettingsPage::ALL;
        let i = all.iter().position(|&p| p == self.page).unwrap_or(0) as isize;
        let n = all.len() as isize;
        self.go_to(all[(i + delta).rem_euclid(n) as usize])
    }

    /// Scrolls the page by `delta` pixels; returns whether it moved. An
    /// open dropdown closes (it hangs from a control that moved).
    pub fn scroll_by(&mut self, delta: f32) -> bool {
        self.dropdown = None;
        self.font_picker = None;
        let next = (self.scroll + delta).clamp(0.0, self.max_scroll);
        if (next - self.scroll).abs() < 0.5 {
            return false;
        }
        self.scroll = next;
        true
    }
}

/// Drawing helpers shared by the settings pages and controls.
pub(crate) struct Painter<'a> {
    pub renderer: &'a mut Renderer,
    pub text_cache: &'a mut TextCache,
    pub out: &'a mut UiDrawList,
    pub theme: &'a Theme,
    pub scale: f32,
}

impl Painter<'_> {
    /// Logical pixels to rounded physical pixels.
    pub fn s(&self, v: f32) -> f32 {
        (v * self.scale).round()
    }

    pub fn text(
        &mut self,
        text: &str,
        font: UiFont,
        size: f32,
        weight: u16,
        max_w: Option<f32>,
    ) -> ShapedText {
        let px = (size * self.scale).round().max(8.0);
        self.text_cache
            .shape(self.renderer.fonts_mut(), text, font, px, weight, max_w)
            .clone()
    }

    pub fn emit(&mut self, shaped: &ShapedText, x: f32, y: f32, color: [f32; 4], clip: Rect) {
        self.renderer.emit_ui_text(
            shaped,
            [x.round(), y.round()],
            color,
            clip.clip_array(),
            self.out,
        );
    }

    /// Filled (optionally bordered) rounded rectangle clipped to `clip`.
    pub fn rect(
        &mut self,
        rect: Rect,
        color: [f32; 4],
        border: Option<[f32; 4]>,
        radius: f32,
        clip: Rect,
    ) {
        let border_width = if border.is_some() {
            self.s(1.0).max(1.0)
        } else {
            0.0
        };
        self.out.push_rect(RectInstance {
            pos: [rect.x, rect.y],
            size: [rect.w, rect.h],
            color,
            border_color: border.unwrap_or([0.0; 4]),
            clip: clip.clip_array(),
            radius: [radius; 4],
            border_width,
            shadow_blur: 0.0,
            shadow_offset: [0.0; 2],
            shadow_color: [0.0; 4],
        });
    }

    /// Icon centered in `slot`.
    pub fn icon(&mut self, icon: Icon, slot: Rect, size: f32, color: [f32; 4], clip: Rect) {
        let mut buf = [0u8; 4];
        let glyph = icon.codepoint().encode_utf8(&mut buf);
        let shaped = self.text(glyph, UiFont::Icon, size, 400, None);
        let x = slot.x + ((slot.w - shaped.width) * 0.5).floor();
        let y = slot.y + ((slot.h - shaped.height) * 0.5).floor();
        self.emit(&shaped, x, y, color, clip);
    }
}

fn hit(hits: &mut Vec<HitRegion>, id: WidgetId, rect: Rect, cursor: CursorIcon) {
    hits.push(HitRegion {
        id,
        rect,
        cursor,
        tooltip: None,
        enabled: true,
    });
}

/// Draws the settings screen over the whole `viewport`.
#[allow(clippy::too_many_arguments)]
pub fn render_settings(
    state: &mut SettingsState,
    ctx: &PageContext,
    ui_state: &UiState,
    theme: &Theme,
    viewport: Rect,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    if viewport.w <= 0.0 || viewport.h <= 0.0 {
        state.content_rect = Rect::default();
        return;
    }
    out.finish_layer();
    let mut p = Painter {
        renderer,
        text_cache,
        out,
        theme,
        scale,
    };
    let border = rgba(theme.ui.border, 1.0);
    let line_w = p.s(1.0).max(1.0);
    p.rect(viewport, rgba(theme.ui.surface, 1.0), None, 0.0, viewport);

    // Header: title, search box, close button.
    let header = Rect::new(
        viewport.x,
        viewport.y,
        viewport.w,
        p.s(HEADER_HEIGHT_LOGICAL),
    );
    p.rect(
        Rect::new(header.x, header.bottom(), header.w, line_w),
        border,
        None,
        0.0,
        viewport,
    );
    let pad = p.s(20.0);
    let title = p.text("Settings", UiFont::Sans, 16.0, 600, None);
    p.emit(
        &title,
        header.x + pad,
        header.y + ((header.h - title.height) * 0.5).floor(),
        rgba(theme.foreground, 1.0),
        header,
    );

    let btn = p.s(28.0);
    let close = Rect::new(
        header.right() - pad - btn,
        header.y + ((header.h - btn) * 0.5).floor(),
        btn,
        btn,
    );
    let close_id = WidgetId::SettingsButton(SettingsButton::Close);
    if ui_state.hovered == Some(close_id) {
        p.rect(close, rgba(theme.foreground, 0.08), None, p.s(6.0), header);
    }
    let icon_size = p.s(16.0);
    p.icon(
        Icon::Close,
        close,
        icon_size,
        rgba(theme.foreground, 0.85),
        header,
    );
    hit(hits, close_id, close, CursorIcon::Pointer);

    let search_h = p.s(30.0);
    let search_w = p
        .s(SEARCH_WIDTH_LOGICAL)
        .min((close.x - header.x - title.width - pad * 3.0).max(0.0));
    if search_w > p.s(80.0) {
        let search = Rect::new(
            (header.x + (header.w - search_w) * 0.5)
                .max(header.x + pad * 2.0 + title.width)
                .round(),
            header.y + ((header.h - search_h) * 0.5).floor(),
            search_w,
            search_h,
        );
        let focused = state.focus == Some(WidgetId::SettingsSearch);
        let edge = if focused {
            rgba(theme.ui.accent, 1.0)
        } else {
            border
        };
        p.rect(
            search,
            rgba(theme.background, 1.0),
            Some(edge),
            p.s(6.0),
            header,
        );
        let icon_slot = Rect::new(search.x + p.s(4.0), search.y, search_h, search_h);
        let small_icon = p.s(14.0);
        p.icon(
            Icon::Search,
            icon_slot,
            small_icon,
            rgba(theme.ui.text_muted, 1.0),
            search,
        );
        let (label, color) = if state.search.is_empty() {
            ("Search settings", rgba(theme.ui.text_muted, 1.0))
        } else {
            (state.search.as_str(), rgba(theme.foreground, 1.0))
        };
        let text_x = icon_slot.right();
        let text = p.text(
            label,
            UiFont::Sans,
            13.0,
            400,
            Some((search.right() - text_x - p.s(8.0)).max(0.0)),
        );
        let ty = search.y + ((search.h - text.height) * 0.5).floor();
        p.emit(&text, text_x, ty, color, search);
        if focused {
            let cx = if state.search.is_empty() {
                text_x
            } else {
                text_x + text.width
            };
            let cw = p.s(1.0).max(1.0);
            p.rect(
                Rect::new(cx, ty, cw, text.height),
                rgba(theme.cursor, 1.0),
                None,
                0.0,
                search,
            );
        }
        hit(hits, WidgetId::SettingsSearch, search, CursorIcon::Text);
    }

    // Category column.
    let body_y = header.bottom() + line_w;
    let column = Rect::new(
        viewport.x,
        body_y,
        p.s(CATEGORY_WIDTH_LOGICAL).min(viewport.w * 0.4),
        (viewport.bottom() - body_y).max(0.0),
    );
    p.rect(
        Rect::new(column.right(), column.y, line_w, column.h),
        border,
        None,
        0.0,
        viewport,
    );
    let row_h = p.s(CATEGORY_ROW_LOGICAL);
    let inset = p.s(8.0);
    let mut y = column.y + p.s(12.0);
    for page in SettingsPage::ALL {
        let row = Rect::new(column.x + inset, y, column.w - inset * 2.0, row_h);
        let id = WidgetId::SettingsPage(page);
        let selected = state.page == page && state.search.is_empty();
        if selected {
            p.rect(row, rgba(theme.ui.accent, 0.18), None, p.s(6.0), column);
        } else if ui_state.hovered == Some(id) {
            p.rect(row, rgba(theme.foreground, 0.05), None, p.s(6.0), column);
        }
        let label = p.text(
            page.title(),
            UiFont::Sans,
            13.0,
            500,
            Some(row.w - p.s(20.0)),
        );
        let color = if selected {
            rgba(theme.foreground, 1.0)
        } else {
            rgba(theme.foreground, 0.75)
        };
        p.emit(
            &label,
            row.x + p.s(12.0),
            row.y + ((row.h - label.height) * 0.5).floor(),
            color,
            column,
        );
        hit(hits, id, row, CursorIcon::Pointer);
        y += row_h + p.s(2.0);
    }

    // Page content (scrollable).
    let content = Rect::new(
        column.right() + line_w,
        body_y,
        (viewport.right() - column.right() - line_w).max(0.0),
        (viewport.bottom() - body_y).max(0.0),
    );
    state.content_rect = content;
    let inner_w = p
        .s(CONTENT_MAX_WIDTH_LOGICAL)
        .min((content.w - pad * 2.0).max(0.0));
    let x0 = content.x + pad;
    let start_y = content.y + p.s(20.0) - state.scroll;
    let searching = !state.search.trim().is_empty();
    let title = if searching {
        "Search results".to_owned()
    } else {
        state.page.title().to_owned()
    };
    let heading = p.text(&title, UiFont::Sans, 20.0, 600, Some(inner_w));
    p.emit(&heading, x0, start_y, rgba(theme.foreground, 1.0), content);
    let page_y = start_y + heading.height + p.s(16.0);
    state.tracks.clear();
    let page_h = if searching {
        search::render(&mut p, ui_state, hits, state, x0, page_y, inner_w, content)
    } else {
        pages::render_page(
            &mut p,
            ui_state,
            hits,
            state,
            ctx,
            Rect::new(x0, page_y, inner_w, 0.0),
            content,
        )
    };
    let end_y = page_y + page_h;

    let content_h = end_y - start_y + p.s(20.0);
    state.max_scroll = (content_h - content.h).max(0.0);
    state.scroll = state.scroll.min(state.max_scroll);
    p.out.finish_layer();
    if let Some((dropdown, _)) = &mut state.dropdown {
        controls::draw_dropdown_menu(&mut p, ui_state, hits, dropdown, viewport);
    }
    if let (Some(picker), Some(fonts)) = (&mut state.font_picker, &state.fonts) {
        font_picker::draw_font_picker(&mut p, ui_state, hits, picker, fonts, viewport);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_and_cycle_pages_reset_scroll() {
        let mut s = SettingsState::new(SettingsPage::Appearance, Instant::now(), Value::Null);
        s.max_scroll = 100.0;
        assert!(s.scroll_by(40.0));
        assert!(!s.select_page(SettingsPage::Appearance) || s.scroll == 0.0);
        assert_eq!(s.scroll, 0.0);
        assert!(s.cycle_page(-1));
        assert_eq!(s.page, SettingsPage::Advanced, "wraps to the last page");
        assert!(s.cycle_page(1));
        assert_eq!(s.page, SettingsPage::Appearance);
    }

    #[test]
    fn scroll_is_clamped() {
        let mut s = SettingsState::new(SettingsPage::Terminal, Instant::now(), Value::Null);
        s.max_scroll = 50.0;
        assert!(s.scroll_by(80.0));
        assert_eq!(s.scroll, 50.0);
        assert!(!s.scroll_by(10.0));
        assert!(s.scroll_by(-500.0));
        assert_eq!(s.scroll, 0.0);
    }
}
