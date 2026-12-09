//! Floating panels in the app (SPEC 14): Files/Changes leaving the
//! sidebar, the browser leaving its dock, and moving and resizing either
//! by its frame.

use super::{App, Prompt};
use crate::ui::float::{DragOp, FloatDrag, FloatPart, FloatRect, PanelKind, PanelMode};
use crate::ui::sidebar::SidebarSection;
use crate::ui::statusbar;
use crate::ui::topbar;

/// Default floating explorer size, logical pixels.
const EXPLORER_SIZE: (f32, f32) = (340.0, 560.0);

impl App {
    /// Where floating panels may go, logical pixels: under the top bar,
    /// above the status line.
    pub(super) fn float_area_logical(&self) -> FloatRect {
        let (w, h) = self.renderer.as_ref().map_or((1024.0, 640.0), |r| {
            let [w, h] = r.surface_size();
            (w as f32, h as f32)
        });
        let eff = self.effective_ui_scale().max(0.1);
        let top = topbar::height_px(eff) / eff;
        let bottom = statusbar::height_px(eff) / eff;
        FloatRect {
            x: 0.0,
            y: top,
            w: w / eff,
            h: (h / eff - top - bottom).max(1.0),
        }
    }

    /// Files and Changes float and show.
    pub(super) fn explorer_floating(&self) -> bool {
        self.explorer_mode == PanelMode::Floating && self.explorer_float_open
    }

    /// The sidebar's float button and the floating explorer's dock button.
    pub(super) fn toggle_explorer_float(&mut self) {
        // Since v0.17.0 Files and Changes stay in the tools panel.
        if self.explorer_mode == PanelMode::Docked {
            let tab = if self.sidebar.section == SidebarSection::Changes {
                crate::ui::sidebar::ToolsTab::Changes
            } else {
                crate::ui::sidebar::ToolsTab::Files
            };
            self.open_tools(tab);
            return;
        }
        match self.explorer_mode {
            PanelMode::Docked => {
                if self.explorer_float.is_none() {
                    let area = self.float_area_logical();
                    let mut r = FloatRect::place_in(area, EXPLORER_SIZE.0, EXPLORER_SIZE.1);
                    // Near the left, where the sidebar was.
                    r.x = area.x + crate::ui::design::SPACE[5];
                    self.explorer_float = Some(r.clamp_into(area));
                }
                if self.sidebar.section == SidebarSection::Sessions {
                    self.sidebar.section = SidebarSection::Files;
                }
                self.explorer_mode = PanelMode::Floating;
                self.explorer_float_open = true;
                self.float_front = PanelKind::Explorer;
                if matches!(self.prompt, Prompt::SidebarSearch) {
                    self.prompt = Prompt::None;
                }
            }
            PanelMode::Floating => {
                self.explorer_mode = PanelMode::Docked;
                self.explorer_float_open = false;
                // Back in its panel, open.
                let section = if self.sidebar.section == SidebarSection::Sessions {
                    SidebarSection::Files
                } else {
                    self.sidebar.section
                };
                self.dock.set_open(section, true);
                if matches!(self.prompt, Prompt::FloatSearch) {
                    self.prompt = Prompt::None;
                }
            }
        }
        self.float_drag = None;
        self.session_meta_dirty = true;
        self.sync_files_root(false);
        self.request_changes();
        self.sync_watch();
        self.sync_layout_anims();
        self.schedule_redraw();
    }

    /// Hides the floating explorer (it stays floating for next time).
    pub(super) fn close_explorer_float(&mut self) {
        self.explorer_float_open = false;
        if matches!(
            self.prompt,
            Prompt::FilesTree | Prompt::ScmList | Prompt::ScmMessage | Prompt::FloatSearch
        ) {
            self.prompt = Prompt::None;
        }
        self.float_drag = None;
        self.session_meta_dirty = true;
        self.sync_watch();
        self.schedule_redraw();
    }

    fn float_rect_mut(&mut self, kind: PanelKind) -> &mut Option<FloatRect> {
        match kind {
            PanelKind::Explorer => &mut self.explorer_float,
            PanelKind::Browser => &mut self.browser.float_rect,
        }
    }

    /// A press on a floating panel's frame.
    pub(super) fn float_press(&mut self, kind: PanelKind, part: FloatPart, pos: [f32; 2]) {
        self.float_front = kind;
        let start = *self.float_rect_mut(kind);
        let op = match part {
            FloatPart::Header => Some(DragOp::Move),
            FloatPart::Resize(edge) => Some(DragOp::Resize(edge)),
            FloatPart::Body | FloatPart::Dock | FloatPart::Close => None,
        };
        if let (Some(op), Some(start)) = (op, start) {
            self.float_drag = Some(FloatDrag {
                kind,
                op,
                origin: pos,
                start,
            });
        }
        self.schedule_redraw();
    }

    /// A click (press and release) on a floating panel's button.
    pub(super) fn float_click(&mut self, kind: PanelKind, part: FloatPart) {
        match (kind, part) {
            (PanelKind::Explorer, FloatPart::Dock) => self.toggle_explorer_float(),
            (PanelKind::Explorer, FloatPart::Close) => self.close_explorer_float(),
            (PanelKind::Browser, FloatPart::Dock) => self.toggle_browser_float(),
            (PanelKind::Browser, FloatPart::Close) => self.close_browser_panel(),
            _ => {}
        }
    }

    /// The pointer moved during a drag; returns whether one is running.
    pub(super) fn float_drag_to(&mut self, pos: [f32; 2]) -> bool {
        let Some(drag) = self.float_drag else {
            return false;
        };
        let eff = self.effective_ui_scale().max(0.1);
        let dx = (pos[0] - drag.origin[0]) / eff;
        let dy = (pos[1] - drag.origin[1]) / eff;
        let area = self.float_area_logical();
        let next = FloatRect::dragged(drag.start, drag.op, dx, dy, area);
        *self.float_rect_mut(drag.kind) = Some(next);
        self.schedule_redraw();
        true
    }

    /// The press ended; returns whether a drag ended.
    pub(super) fn float_release(&mut self) -> bool {
        if self.float_drag.take().is_some() {
            self.session_meta_dirty = true;
            self.schedule_redraw();
            return true;
        }
        false
    }

    /// The floating rectangle of `kind` in physical pixels, kept inside
    /// the window (it may have shrunk).
    pub(super) fn float_rect_px(&mut self, kind: PanelKind) -> Option<crate::ui::layout::Rect> {
        let eff = self.effective_ui_scale().max(0.1);
        let area = self.float_area_logical();
        let slot = self.float_rect_mut(kind);
        let r = slot.map(|r| r.clamp_into(area))?;
        *slot = Some(r);
        Some(r.to_px(eff))
    }

    /// Whether `pos` is over a shown floating panel (the terminal below
    /// does not get its wheel).
    pub(super) fn over_float(&self, pos: [f32; 2]) -> bool {
        let over_browser = self.browser.open
            && self.browser.mode == PanelMode::Floating
            && self.browser_layout.panel.contains(pos[0], pos[1]);
        let over_explorer =
            self.explorer_floating() && self.explorer_float_rect.contains(pos[0], pos[1]);
        over_browser || over_explorer
    }
}
