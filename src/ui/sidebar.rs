//! Resizable and collapsible left sidebar with extensible sections
//! (`Sessions` in SPEC 07; `Files` and `Changes` in SPEC 13).

use std::time::Instant;

use winit::window::CursorIcon;

use crate::config::SIDEBAR_WIDTH_RANGE;
use crate::config::theme::Theme;
use crate::event::TabId;
use crate::renderer::Renderer;
use crate::tabs::TabActivity;

use super::anim::{AnimKey, BASE};
use super::brands::Brand;
use super::design::{
    ACTIVITY_DOT, CAPTION, CONTROL_H, ICON_MD, ICON_SM, INDICATOR, LABEL, RADIUS_MD, RADIUS_SM,
    SIDEBAR_ITEM_H, SPACE, StateAlpha,
};
use super::files::changes::{self, ChangesPanel, ChangesView};
use super::files::panel::{self, FilesPanel};
use super::icons::Icon;
use super::layout::{Align, Padding, Rect, Row, rgba};
use super::primitives::UiDrawList;
use super::state::{HitRegion, UiState, WidgetId};
use super::text::TextCache;
use super::text::UiFont;
use super::topbar::activity_color;
use super::widgets::{self, EditView, Painter};
#[allow(unused_imports)]
use crate::ui::design::*;

/// Maximum fraction of the window width the sidebar may occupy.
const MAX_WIDTH_FRACTION: f32 = 0.45;

/// Gap between session rows, in logical pixels.
const ITEM_GAP: f32 = SPACE[1];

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

/// Section shown in the sidebar (SPEC 13). Saved in `session.json`
/// (SPEC 14) as `"sessions"`, `"files"` or `"changes"`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum SidebarSection {
    #[default]
    Sessions,
    Files,
    Changes,
}

impl SidebarSection {
    pub fn title(self) -> &'static str {
        match self {
            SidebarSection::Sessions => "Sessions",
            SidebarSection::Files => "Files",
            SidebarSection::Changes => "Changes",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            SidebarSection::Sessions => Icon::SquareTerminal,
            SidebarSection::Files => Icon::ListTree,
            SidebarSection::Changes => Icon::GitCompare,
        }
    }
}

/// Persistent UI state of the sidebar (filter, vertical scroll, hit rects).
#[derive(Debug, Default)]
pub struct SidebarState {
    /// Active section.
    pub section: SidebarSection,
    /// The Files section (SPEC 13).
    pub files: FilesPanel,
    /// The Changes section (SPEC 13).
    pub changes: ChangesPanel,
    /// Text of the search field while Changes is the active section.
    pub changes_filter: String,
    /// Text of the search field in Sessions: sessions whose title, cwd or
    /// branch contain it (case ignored) are listed.
    pub filter: String,
    pub scroll_y: f32,
    pub max_scroll: f32,
    pub panel_rect: Rect,
    pub list_rect: Rect,
    /// Slots of the session rows (drop targets), not where they slide.
    pub item_rects: Vec<(TabId, Rect)>,
    /// Sessions drawn last frame: a new one appears at its slot at once.
    pub seen: Vec<TabId>,
}

impl SidebarState {
    /// Forgets last frame's rectangles; the panels drawn this frame set
    /// them again.
    pub fn begin_frame(&mut self) {
        self.item_rects.clear();
        self.panel_rect = Rect::default();
        self.list_rect = Rect::default();
        self.files.list_rect = Rect::default();
        self.changes.list_rect = Rect::default();
    }

    /// The search text of the active section (each section keeps its own).
    pub fn active_filter_mut(&mut self) -> &mut String {
        self.filter_mut_for(self.section)
    }

    pub fn active_filter(&self) -> &str {
        self.filter_for(self.section)
    }

    /// The search text of `section`.
    pub fn filter_mut_for(&mut self, section: SidebarSection) -> &mut String {
        match section {
            SidebarSection::Files => &mut self.files.filter,
            SidebarSection::Changes => &mut self.changes_filter,
            SidebarSection::Sessions => &mut self.filter,
        }
    }

    pub fn filter_for(&self, section: SidebarSection) -> &str {
        match section {
            SidebarSection::Files => &self.files.filter,
            SidebarSection::Changes => &self.changes_filter,
            SidebarSection::Sessions => &self.filter,
        }
    }

    /// Whether a session matches the search field.
    pub fn matches(&self, title: &str, cwd: Option<&str>, branch: Option<&str>) -> bool {
        let needle = self.filter.trim().to_lowercase();
        needle.is_empty()
            || [Some(title), cwd, branch]
                .into_iter()
                .flatten()
                .any(|h| h.to_lowercase().contains(&needle))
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
        let item_h = (SIDEBAR_ITEM_H * scale).round();
        let gap = (ITEM_GAP * scale).round();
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
    /// Logo of what runs in the session (SPEC 12); `None`: `icon`.
    pub brand: Option<Brand>,
    pub activity: TabActivity,
    /// A notification is waiting (SPEC 14): an `accent` dot.
    pub attention: bool,
    pub active: bool,
    pub renaming: Option<&'a str>,
}

/// Parameters for rendering one side panel (v0.16.0).
pub struct SidebarParams<'a> {
    pub tabs: &'a [SidebarTabItem<'a>],
    /// The panel's section.
    pub section: SidebarSection,
    /// Where the panel is drawn, physical pixels.
    pub rect: Rect,
    /// The side it docks to: its inner edge (border, resize handle) faces
    /// the terminal.
    pub side: super::dock::DockSide,
    /// Clip of the side (the panels' animated width).
    pub clip: Rect,
    pub resizing: bool,
    pub dragging_tab: Option<TabId>,
    /// The search field has the keyboard.
    pub search_focused: bool,
    /// Sections offered by the floating explorer's switcher.
    pub sections: &'a [SidebarSection],
    /// The Files tree has the keyboard.
    pub files_focused: bool,
    /// What the Changes section shows.
    pub changes: ChangesView<'a>,
    /// Changed files: the badge of the Changes switcher icon.
    pub changes_count: usize,
    pub now: Instant,
}

/// Renders one side panel (Sessions, Files or Changes) into `out`: a
/// header with its icon, title and buttons (`+` on Sessions, move to the
/// other side, float for Files and Changes, close), the search field and
/// the section. Updates `state` and appends hit regions to `hits`.
#[allow(clippy::too_many_arguments)]
pub fn render_panel(
    params: &SidebarParams<'_>,
    state: &mut SidebarState,
    ui_state: &mut UiState,
    theme: &Theme,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
) {
    use super::dock::DockSide;
    let section = params.section;
    let panel = params.rect;
    let clip = panel.intersect(params.clip);
    if clip.is_empty() {
        return;
    }
    if section == SidebarSection::Sessions {
        state.panel_rect = panel;
    }
    let mut painter = Painter::new(renderer, text_cache, out, theme, scale);
    let p = &mut painter;
    let t = *p.tokens();
    let now = params.now;
    let border_w = p.hairline();

    // Pure chrome surface; a hairline on the inner edge (accent while its
    // resize handle is hovered or dragged).
    p.rect(panel, rgba(t.chrome, 1.0), None, 0.0, clip);
    let resize_id = WidgetId::PanelResize(section);
    let handle_hovered = ui_state.hovered == Some(resize_id) || params.resizing;
    let (sep_w, sep_color) = if handle_hovered {
        (p.s(INDICATOR).max(2.0), rgba(t.accent, 1.0))
    } else {
        (border_w, rgba(t.border, 1.0))
    };
    let inner_edge = match params.side {
        DockSide::Left => panel.right() - sep_w,
        DockSide::Right => panel.x,
    };
    p.rect(
        Rect::new(inner_edge, panel.y, sep_w, panel.h),
        sep_color,
        None,
        0.0,
        clip,
    );
    let handle_w = p.s(SPACE[3]).max(4.0);
    let handle_rect = match params.side {
        DockSide::Left => Rect::new(panel.right() - handle_w * 0.5, panel.y, handle_w, panel.h),
        DockSide::Right => Rect::new(panel.x - handle_w * 0.5, panel.y, handle_w, panel.h),
    };
    let content = match params.side {
        DockSide::Left => Rect::new(panel.x, panel.y, (panel.w - border_w).max(0.0), panel.h),
        DockSide::Right => Rect::new(
            panel.x + border_w,
            panel.y,
            (panel.w - border_w).max(0.0),
            panel.h,
        ),
    };
    let pad_x = p.s(SPACE[3]);

    // Header: icon and title, the buttons at the right.
    let header = Rect::new(
        content.x + pad_x,
        content.y + p.s(SPACE[2]),
        (content.w - pad_x * 2.0).max(0.0),
        p.s(CONTROL_H),
    );
    let mut hrow = Row::new(header, p.s(SPACE[1]), Align::Center);
    let btn = p.s(CONTROL_H).min(header.h);
    let icon_px = p.s(ICON_SM);
    let close = hrow.next_right(btn, btn);
    widgets::bar_button(
        p,
        ui_state,
        hits,
        close,
        Icon::Close,
        icon_px,
        WidgetId::PanelClose(section),
        false,
        Some(format!("Close {}", section.title())),
        clip,
    );
    let other = params.side.other();
    let mv = hrow.next_right(btn, btn);
    widgets::bar_button(
        p,
        ui_state,
        hits,
        mv,
        match other {
            DockSide::Left => Icon::PanelLeft,
            DockSide::Right => Icon::PanelRight,
        },
        icon_px,
        WidgetId::PanelMove(section),
        false,
        Some(match other {
            DockSide::Left => "Move to the left".to_owned(),
            DockSide::Right => "Move to the right".to_owned(),
        }),
        clip,
    );
    if section != SidebarSection::Sessions {
        let detach = hrow.next_right(btn, btn);
        widgets::bar_button(
            p,
            ui_state,
            hits,
            detach,
            Icon::PictureInPicture,
            icon_px,
            WidgetId::SidebarDetach,
            false,
            Some("Float Files and Changes".to_owned()),
            clip,
        );
    } else {
        // `+` opens the menu of every terminal profile.
        let plus = hrow.next_right(btn, btn);
        let plus_px = p.s(ICON_MD);
        widgets::bar_button(
            p,
            ui_state,
            hits,
            plus,
            Icon::Plus,
            plus_px,
            WidgetId::NewTab,
            false,
            Some("New Tab".to_owned()),
            clip,
        );
    }
    let title_area = hrow.remaining_rect();
    let title_icon = Rect::new(title_area.x, title_area.y, icon_px, title_area.h);
    p.icon(
        section.icon(),
        title_icon,
        icon_px,
        rgba(t.text_muted, 1.0),
        clip,
    );
    let title_x = title_icon.right() + p.s(SPACE[2]);
    let title = p.styled(
        section.title(),
        LABEL_STRONG,
        Some((title_area.right() - title_x).max(8.0)),
    );
    let fg = p.fg(1.0);
    p.emit_centered_y(&title, title_x, title_area.y, title_area.h, fg, clip);
    if section == SidebarSection::Changes && params.changes_count > 0 {
        let text = if params.changes_count > 99 {
            "99+".to_owned()
        } else {
            params.changes_count.to_string()
        };
        let shaped = p.styled(&text, CAPTION, None);
        let h = p.s(CAPTION.line_height);
        let w = (shaped.width + p.s(SPACE[3])).max(h);
        let x = title_x + title.width + p.s(SPACE[2]);
        if x + w < title_area.right() {
            let pill = Rect::new(x, title_area.y + ((title_area.h - h) * 0.5).floor(), w, h);
            p.rect(pill, rgba(t.accent_soft, 1.0), None, h * 0.5, clip);
            let c = p.fg(0.9);
            p.emit_centered_y(
                &shaped,
                pill.x + ((pill.w - shaped.width) * 0.5).floor(),
                pill.y,
                pill.h,
                c,
                clip,
            );
        }
    }

    // The search field.
    let search_rect = Rect::new(
        header.x,
        header.bottom() + p.s(SPACE[2]),
        header.w,
        p.s(CONTROL_H),
    );
    let filter = state.filter_for(section).to_owned();
    if search_rect.w > p.s(SPACE[7]) {
        let edit = params.search_focused.then_some(EditView {
            text: &filter,
            cursor: filter.len(),
            all_selected: false,
        });
        let icon_w = icon_px + p.s(SPACE[2]);
        widgets::field_box(p, search_rect, params.search_focused, false, clip);
        let icon_slot = Rect::new(
            search_rect.x + p.s(SPACE[3]),
            search_rect.y,
            icon_px,
            search_rect.h,
        );
        let muted = rgba(t.text_muted, 1.0);
        p.icon(Icon::Search, icon_slot, icon_px, muted, clip);
        let text_rect = Rect::new(
            search_rect.x + icon_w + p.s(SPACE[2]),
            search_rect.y,
            (search_rect.w - icon_w - p.s(SPACE[2])).max(0.0),
            search_rect.h,
        );
        let placeholder = match section {
            SidebarSection::Sessions => "Search sessions",
            SidebarSection::Files => "Filter files",
            SidebarSection::Changes => "Filter changes",
        };
        widgets::field_text(
            p,
            text_rect,
            &filter,
            edit,
            placeholder,
            UiFont::Sans,
            search_rect.intersect(clip),
        );
        hits.push(HitRegion {
            id: WidgetId::PanelSearch(section),
            rect: search_rect.intersect(clip),
            cursor: CursorIcon::Text,
            tooltip: None,
            enabled: true,
        });
    }

    let list_top = search_rect.bottom() + p.s(SPACE[3]);
    let area = Rect::new(
        content.x,
        list_top,
        content.w,
        (content.bottom() - list_top - p.s(SPACE[2])).max(0.0),
    );
    match section {
        SidebarSection::Sessions => {
            render_sessions(p, params, state, ui_state, area, clip, hits);
        }
        SidebarSection::Changes => {
            changes::render_changes(
                p,
                &mut state.changes,
                params.changes,
                &state.changes_filter,
                ui_state,
                area.intersect(clip),
                now,
                hits,
            );
        }
        SidebarSection::Files => {
            panel::render_files(
                p,
                &mut state.files,
                ui_state,
                area.intersect(clip),
                params.files_focused,
                now,
                hits,
            );
        }
    }

    // Resize handle last, so it wins along the inner edge.
    hits.push(HitRegion {
        id: resize_id,
        rect: handle_rect.intersect(params.clip),
        cursor: CursorIcon::ColResize,
        tooltip: None,
        enabled: true,
    });
}

/// Files and Changes floating over the terminal (SPEC 14): the frame of
/// `ui::float`, the Files/Changes switcher, the search field and the
/// section. `params.sections` is `[Files, Changes]`.
#[allow(clippy::too_many_arguments)]
pub fn render_explorer_float(
    params: &SidebarParams<'_>,
    state: &mut SidebarState,
    ui_state: &mut UiState,
    theme: &Theme,
    scale: f32,
    renderer: &mut Renderer,
    text_cache: &mut TextCache,
    out: &mut UiDrawList,
    hits: &mut Vec<HitRegion>,
    rect: Rect,
    clip: Rect,
) {
    use super::float::{self, PanelKind};
    state.files.list_rect = Rect::default();
    state.changes.list_rect = Rect::default();
    let mut painter = Painter::new(renderer, text_cache, out, theme, scale);
    let p = &mut painter;
    let t = *p.tokens();
    let now = params.now;
    let title = state.section.title();
    let content = float::render_frame(
        p,
        ui_state,
        hits,
        PanelKind::Explorer,
        rect,
        state.section.icon(),
        title,
        "Dock in the sidebar",
        clip,
    );
    let panel = content.intersect(clip);
    let pad_x = p.s(SPACE[3]);
    let bar = Rect::new(
        content.x + pad_x,
        content.y + p.s(SPACE[3]),
        (content.w - pad_x * 2.0).max(0.0),
        p.s(CONTROL_H),
    );
    render_section_switcher(p, params, state.section, ui_state, bar, panel, hits);
    let search_rect = Rect::new(bar.x, bar.bottom() + p.s(SPACE[2]), bar.w, p.s(CONTROL_H));
    let filter = state.active_filter().to_owned();
    if search_rect.w > p.s(SPACE[7]) {
        let edit = params.search_focused.then_some(EditView {
            text: &filter,
            cursor: filter.len(),
            all_selected: false,
        });
        widgets::field_box(p, search_rect, params.search_focused, false, panel);
        let icon_px = p.s(ICON_SM);
        let icon_w = icon_px + p.s(SPACE[2]);
        let icon_slot = Rect::new(
            search_rect.x + p.s(SPACE[3]),
            search_rect.y,
            icon_px,
            search_rect.h,
        );
        let muted = rgba(t.text_muted, 1.0);
        p.icon(Icon::Search, icon_slot, icon_px, muted, panel);
        let text_rect = Rect::new(
            search_rect.x + icon_w,
            search_rect.y,
            (search_rect.w - icon_w).max(0.0),
            search_rect.h,
        );
        let placeholder = if state.section == SidebarSection::Changes {
            "Filter changes"
        } else {
            "Filter files"
        };
        widgets::field_text(
            p,
            text_rect,
            &filter,
            edit,
            placeholder,
            UiFont::Sans,
            search_rect.intersect(panel),
        );
        hits.push(HitRegion {
            id: WidgetId::FloatSearch,
            rect: search_rect.intersect(panel),
            cursor: CursorIcon::Text,
            tooltip: None,
            enabled: true,
        });
    }
    let top = search_rect.bottom() + p.s(SPACE[3]);
    let area = Rect::new(
        content.x,
        top,
        content.w,
        (content.bottom() - top - p.s(SPACE[2])).max(0.0),
    );
    if state.section == SidebarSection::Changes {
        changes::render_changes(
            p,
            &mut state.changes,
            params.changes,
            &state.changes_filter,
            ui_state,
            area,
            now,
            hits,
        );
    } else {
        panel::render_files(
            p,
            &mut state.files,
            ui_state,
            area,
            params.files_focused,
            now,
            hits,
        );
    }
    float::push_edges(p, hits, PanelKind::Explorer, rect);
}

/// The segmented section switcher: icon and name per section (the name
/// only when it fits), the active one raised.
fn render_section_switcher(
    p: &mut Painter,
    params: &SidebarParams<'_>,
    active: SidebarSection,
    ui_state: &UiState,
    bar: Rect,
    panel: Rect,
    hits: &mut Vec<HitRegion>,
) {
    let t = *p.tokens();
    let radius = p.s(RADIUS_MD);
    p.rect(bar, p.fg(0.04), None, radius, panel);
    let n = params.sections.len().max(1) as f32;
    let inset = p.s(SPACE[1]);
    let seg_w = ((bar.w - inset * 2.0) / n).floor();
    let icon_px = p.s(ICON_SM);
    for (i, &section) in params.sections.iter().enumerate() {
        let seg = Rect::new(
            bar.x + inset + i as f32 * seg_w,
            bar.y + inset,
            seg_w,
            (bar.h - inset * 2.0).max(0.0),
        );
        let id = WidgetId::SidebarSectionTab(section);
        let is_active = section == active;
        if is_active {
            p.rect(
                seg,
                rgba(t.surface_elevated, 1.0),
                Some(rgba(t.border, 1.0)),
                p.s(RADIUS_SM),
                panel,
            );
        } else {
            let hover = ui_state.hover_t(id, params.now);
            if hover > 0.001 {
                let tint = p.fg(StateAlpha::HOVER * hover);
                p.rect(seg, tint, None, p.s(RADIUS_SM), panel);
            }
        }
        let fg = if is_active || ui_state.hovered == Some(id) {
            p.fg(1.0)
        } else {
            rgba(t.text_muted, 1.0)
        };
        let label = p.styled(section.title(), CAPTION, None);
        let gap = p.s(SPACE[2]);
        let with_label = icon_px + gap + label.width + p.s(SPACE[3]) <= seg.w;
        let content_w = if with_label {
            icon_px + gap + label.width
        } else {
            icon_px
        };
        let x = seg.x + ((seg.w - content_w) * 0.5).floor();
        p.icon(
            section.icon(),
            Rect::new(x, seg.y, icon_px, seg.h),
            icon_px,
            fg,
            panel,
        );
        if with_label {
            p.emit_centered_y(
                &label,
                x + icon_px + gap,
                seg.y,
                seg.h,
                fg,
                seg.intersect(panel),
            );
        }
        // The number of changed files on the Changes icon.
        if section == SidebarSection::Changes && params.changes_count > 0 {
            let text = if params.changes_count > 99 {
                "99+".to_owned()
            } else {
                params.changes_count.to_string()
            };
            let shaped = p.styled(&text, CAPTION, None);
            let h = shaped.height.max(p.s(ICON_SM) * 0.8);
            let w = (shaped.width + p.s(SPACE[2])).max(h);
            let pill = Rect::new(x + icon_px - w * 0.35, seg.y + p.s(SPACE[1]), w, h);
            p.rect(pill, rgba(t.accent, 1.0), None, h * 0.5, panel);
            p.emit_centered_y(
                &shaped,
                pill.x + ((pill.w - shaped.width) * 0.5).floor(),
                pill.y,
                pill.h,
                rgba(t.on_accent, 1.0),
                panel,
            );
        }
        hits.push(HitRegion {
            id,
            rect: seg.intersect(panel),
            cursor: CursorIcon::Pointer,
            tooltip: (!with_label).then(|| section.title().to_owned()),
            enabled: true,
        });
    }
}

/// The session rows: the active one on `accent_soft` with a sliding
/// 2 px `accent` indicator on its left, activity dots, close on hover or on
/// the active row, and rows that slide when the list reorders.
#[allow(clippy::too_many_arguments)]
fn render_sessions(
    p: &mut Painter,
    params: &SidebarParams<'_>,
    state: &mut SidebarState,
    ui_state: &mut UiState,
    area: Rect,
    clip: Rect,
    hits: &mut Vec<HitRegion>,
) {
    let t = *p.tokens();
    let now = params.now;
    let list_rect = area.intersect(clip);
    state.list_rect = list_rect;

    let item_h = p.s(SIDEBAR_ITEM_H);
    let item_gap = p.s(ITEM_GAP);
    let count = params.tabs.len();
    let total_h = if count == 0 {
        0.0
    } else {
        count as f32 * item_h + (count - 1) as f32 * item_gap
    };
    state.max_scroll = (total_h - list_rect.h).max(0.0);
    state.scroll_y = state.scroll_y.clamp(0.0, state.max_scroll);

    let item_pad_x = p.s(SPACE[2]);
    let radius = p.s(RADIUS_MD);
    let icon_px = p.s(ICON_SM);
    let close_size = p.s(LABEL.line_height + SPACE[1]);
    let row_w = (list_rect.w - item_pad_x * 2.0).max(0.0);

    let seen = std::mem::take(&mut state.seen);
    for (i, tab) in params.tabs.iter().enumerate() {
        let target = i as f32 * (item_h + item_gap);
        let snap = !seen.contains(&tab.id) || params.dragging_tab == Some(tab.id);
        let offset =
            ui_state
                .anims
                .slide(AnimKey::SidebarOffset(tab.id.0), target, BASE, snap, now);
        state.seen.push(tab.id);
        let slot = Rect::new(
            list_rect.x + item_pad_x,
            list_rect.y + target - state.scroll_y,
            row_w,
            item_h,
        );
        state.item_rects.push((tab.id, slot));

        let row_rect = Rect::new(slot.x, list_rect.y + offset - state.scroll_y, row_w, item_h);
        if row_rect.bottom() <= list_rect.y || row_rect.y >= list_rect.bottom() {
            continue;
        }
        let clip = row_rect.intersect(list_rect);
        if clip.is_empty() {
            continue;
        }

        let tab_widget = WidgetId::SidebarTab(tab.id);
        let close_widget = WidgetId::SidebarTabClose(tab.id);
        let hovered =
            ui_state.hovered == Some(tab_widget) || ui_state.hovered == Some(close_widget);
        let hover_t = ui_state.hover_t(tab_widget, now);
        let is_dragged = params.dragging_tab == Some(tab.id);

        if tab.active {
            p.rect(row_rect, rgba(t.accent_soft, 1.0), None, radius, list_rect);
        } else if hover_t > 0.001 || is_dragged {
            let a = if is_dragged {
                StateAlpha::SELECTED
            } else {
                StateAlpha::HOVER * hover_t
            };
            let tint = p.fg(a);
            p.rect(row_rect, tint, None, radius, list_rect);
        }
        hits.push(HitRegion {
            id: tab_widget,
            rect: clip,
            cursor: CursorIcon::Pointer,
            tooltip: None,
            enabled: true,
        });

        // The logo of what runs (its own colors), or the profile's icon;
        // no disc and no ring around it.
        let inner = row_rect.inset(Padding::xy(p.s(SPACE[3]), 0.0));
        let avatar = p.s(AVATAR);
        let avatar_rect = Rect::new(
            inner.x,
            inner.y + ((inner.h - avatar) * 0.5).floor(),
            avatar,
            avatar,
        );
        let logo_px = p.s(AVATAR_ICON);
        match tab.brand {
            Some(brand) => {
                let a = if tab.active || hovered { 1.0 } else { 0.85 };
                p.brand(brand, avatar_rect, logo_px, a, clip);
            }
            None => {
                let c = if tab.active { p.fg(1.0) } else { p.fg(0.7) };
                p.icon(tab.icon, avatar_rect, p.s(ICON_MD), c, clip);
            }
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
            let ring = p.s(SPACE[1]);
            let outer = dot + ring * 2.0;
            let at = Rect::new(
                avatar_rect.right() - outer + ring,
                avatar_rect.bottom() - outer + ring,
                outer,
                outer,
            );
            let under = if tab.active { t.accent_soft } else { t.chrome };
            p.rect(at, rgba(under, 1.0), None, outer * 0.5, clip);
            let dot_rect = Rect::new(at.x + ring, at.y + ring, dot, dot);
            p.rect(dot_rect, rgba(color, 1.0), None, dot * 0.5, clip);
        }

        // Title over a sublegend (the branch, else the cwd).
        let text_x = avatar_rect.right() + p.s(SPACE[3]);
        let mut text_right = inner.right();
        if tab.active || hovered {
            let close_slot = Rect::new(
                inner.right() - close_size,
                inner.y + ((inner.h - close_size) * 0.5).floor(),
                close_size,
                close_size,
            );
            text_right = close_slot.x - p.s(SPACE[2]);
            let close_clipped = close_slot.intersect(list_rect);
            if !close_clipped.is_empty() {
                let close_hover = ui_state.hovered == Some(close_widget);
                if close_hover {
                    let tint = p.fg(StateAlpha::SELECTED);
                    let r = p.s(RADIUS_SM);
                    p.rect(close_slot, tint, None, r, clip);
                }
                let fg = widgets::state_color(p, close_hover, false);
                p.icon(Icon::Close, close_slot, icon_px, fg, clip);
                hits.push(HitRegion {
                    id: close_widget,
                    rect: close_clipped,
                    cursor: CursorIcon::Pointer,
                    tooltip: Some("Close Tab".to_owned()),
                    enabled: true,
                });
            }
        }
        let text_w = (text_right - text_x).max(0.0);
        let top_h = p.s(LABEL.line_height);
        let sub_h = p.s(CAPTION.line_height);
        let text_y = inner.y + ((inner.h - top_h - sub_h) * 0.5).floor();
        let top_rect = Rect::new(text_x, text_y, text_w, top_h);
        let bot_rect = Rect::new(text_x, text_y + top_h, text_w, sub_h);

        if top_rect.w > 4.0 {
            if let Some(editing) = tab.renaming {
                widgets::field_box(p, top_rect, true, false, clip);
                widgets::field_text(
                    p,
                    top_rect,
                    editing,
                    Some(EditView {
                        text: editing,
                        cursor: editing.len(),
                        all_selected: false,
                    }),
                    "",
                    UiFont::Sans,
                    top_rect.intersect(list_rect),
                );
            } else {
                let style = if tab.active { LABEL_STRONG } else { LABEL };
                let shaped = p.styled(tab.title, style, Some(top_rect.w));
                let fg = if tab.active { p.fg(1.0) } else { p.fg(0.86) };
                p.emit_centered_y(
                    &shaped,
                    top_rect.x,
                    top_rect.y,
                    top_rect.h,
                    fg,
                    top_rect.intersect(list_rect),
                );
            }
        }

        if bot_rect.w > 8.0 {
            let mut brow = Row::new(bot_rect, p.s(SPACE[1]), Align::Center);
            let (icon, text, color) = match tab.git_branch {
                Some(branch) => {
                    let label = if tab.git_dirty {
                        format!("{branch}*")
                    } else {
                        branch.to_owned()
                    };
                    let color = if tab.git_dirty {
                        t.warning
                    } else {
                        t.chip_branch
                    };
                    (Some(Icon::GitBranch), label, color)
                }
                None => (None, tab.cwd.unwrap_or_default().to_owned(), t.text_muted),
            };
            if let Some(icon) = icon {
                let slot = brow.next(icon_px, icon_px);
                p.icon(icon, slot, icon_px, rgba(color, 1.0), clip);
            }
            let area = brow.remaining_rect();
            if !text.is_empty() && area.w > 4.0 {
                let shaped = p.styled(&text, CAPTION, Some(area.w));
                p.emit_centered_y(
                    &shaped,
                    area.x,
                    area.y,
                    area.h,
                    rgba(color, 1.0),
                    area.intersect(list_rect),
                );
            }
        }
    }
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
    fn filter_matches_title_cwd_or_branch() {
        let mut state = SidebarState::default();
        assert!(state.matches("Bash", None, None));
        state.filter = "PNPM".to_owned();
        assert!(state.matches("pnpm dev", None, None));
        assert!(!state.matches("Bash", Some("~/dev"), Some("main")));
        state.filter = "feat".to_owned();
        assert!(state.matches("Bash", Some("~/dev"), Some("feat/stats")));
    }
}
