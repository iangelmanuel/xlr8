//! Side panels (v0.16.0): Sessions, Files and Changes are panels docked at
//! the left or right edge of the window, each opened from the top bar,
//! several at once, side by side. Each panel keeps its side and its width;
//! the order on a side runs from the window edge inward.
//!
//! Saved in `session.json` with the rest of the layout.

use serde::{Deserialize, Serialize};

use crate::config::SIDEBAR_WIDTH_RANGE;

use super::sidebar::SidebarSection;

/// Edge of the window a panel docks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockSide {
    #[default]
    Left,
    Right,
}

impl DockSide {
    pub fn other(self) -> Self {
        match self {
            DockSide::Left => DockSide::Right,
            DockSide::Right => DockSide::Left,
        }
    }
}

/// One side panel.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockPanel {
    pub section: SidebarSection,
    pub side: DockSide,
    pub open: bool,
    /// Logical pixels.
    pub width: f32,
}

impl Default for DockPanel {
    fn default() -> Self {
        Self {
            section: SidebarSection::Sessions,
            side: DockSide::Left,
            open: false,
            width: DEFAULT_WIDTH,
        }
    }
}

/// Width of a panel that was never resized, logical pixels.
pub const DEFAULT_WIDTH: f32 = 260.0;
/// Width of the tools panel that was never resized (room for a page).
pub const TOOLS_WIDTH: f32 = 380.0;
/// The tools panel may be wider than the others (a page needs room).
const TOOLS_MAX_WIDTH: f32 = 960.0;

/// Width range of `section`'s panel, logical pixels.
fn width_range(section: SidebarSection) -> (f32, f32) {
    let (min, max) = SIDEBAR_WIDTH_RANGE;
    match section {
        SidebarSection::Files => (min, TOOLS_MAX_WIDTH),
        _ => (min, max),
    }
}
/// The panels together take at most this fraction of the window width
/// (80 % since v0.17.0: the mosaic keeps the rest).
const MAX_TOTAL_FRACTION: f32 = 0.8;

/// The side panels, in order from the window edge inward on each side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockLayout {
    pub panels: Vec<DockPanel>,
}

impl Default for DockLayout {
    fn default() -> Self {
        Self::new(true, DEFAULT_WIDTH)
    }
}

impl DockLayout {
    /// Sessions at the left (open or not, `width` wide), Files beside it and
    /// Changes beside Files, both closed.
    pub fn new(sessions_open: bool, width: f32) -> Self {
        let mut layout = Self {
            panels: vec![
                DockPanel {
                    section: SidebarSection::Sessions,
                    side: DockSide::Left,
                    open: sessions_open,
                    width,
                },
                DockPanel {
                    section: SidebarSection::Files,
                    side: DockSide::Right,
                    open: false,
                    width: TOOLS_WIDTH,
                },
            ],
        };
        layout.normalize();
        layout
    }

    /// Sessions and the tools panel (kept under `Files`) exactly once,
    /// widths in range (a saved layout may be from another version or
    /// edited by hand). Since v0.17.0 Changes is a tab of the tools panel:
    /// an open Changes panel opens it.
    pub fn normalize(&mut self) {
        if self
            .panels
            .iter()
            .any(|p| p.section == SidebarSection::Changes && p.open)
            && let Some(files) = self
                .panels
                .iter_mut()
                .find(|p| p.section == SidebarSection::Files)
        {
            files.open = true;
        }
        self.panels.retain(|p| p.section != SidebarSection::Changes);
        let mut seen = Vec::new();
        self.panels.retain(|p| {
            let fresh = !seen.contains(&p.section);
            seen.push(p.section);
            fresh
        });
        for section in [SidebarSection::Sessions, SidebarSection::Files] {
            if !self.panels.iter().any(|p| p.section == section) {
                self.panels.push(DockPanel {
                    section,
                    ..DockPanel::default()
                });
            }
        }
        for p in &mut self.panels {
            let (min, max) = width_range(p.section);
            p.width = if p.width.is_finite() {
                p.width.clamp(min, max)
            } else {
                DEFAULT_WIDTH
            };
        }
    }

    pub fn get(&self, section: SidebarSection) -> Option<&DockPanel> {
        self.panels.iter().find(|p| p.section == section)
    }

    fn get_mut(&mut self, section: SidebarSection) -> Option<&mut DockPanel> {
        self.panels.iter_mut().find(|p| p.section == section)
    }

    pub fn is_open(&self, section: SidebarSection) -> bool {
        self.get(section).is_some_and(|p| p.open)
    }

    pub fn set_open(&mut self, section: SidebarSection, open: bool) {
        if let Some(p) = self.get_mut(section) {
            p.open = open;
        }
    }

    pub fn side_of(&self, section: SidebarSection) -> DockSide {
        self.get(section).map_or(DockSide::Left, |p| p.side)
    }

    /// Moves a panel to the other side, innermost there (next to the
    /// terminal).
    pub fn move_to_other_side(&mut self, section: SidebarSection) {
        let Some(i) = self.panels.iter().position(|p| p.section == section) else {
            return;
        };
        let mut panel = self.panels.remove(i);
        panel.side = panel.side.other();
        self.panels.push(panel);
    }

    pub fn set_width(&mut self, section: SidebarSection, width: f32) {
        let (min, max) = width_range(section);
        if let Some(p) = self.get_mut(section) {
            p.width = width.clamp(min, max);
        }
    }

    pub fn width(&self, section: SidebarSection) -> f32 {
        self.get(section).map_or(DEFAULT_WIDTH, |p| p.width)
    }

    /// The panels shown on `side`, from the window edge inward, with their
    /// widths in logical pixels. `shown` says which sections may show
    /// (Sessions hides in `layout.mode: "tabs"`, Files and Changes while
    /// they float). The widths shrink together when the panels would take
    /// more than 70 % of `window_w` (logical).
    pub fn visible(
        &self,
        side: DockSide,
        window_w: f32,
        shown: impl Fn(SidebarSection) -> bool,
    ) -> Vec<(SidebarSection, f32)> {
        let open: Vec<&DockPanel> = self
            .panels
            .iter()
            .filter(|p| p.open && shown(p.section))
            .collect();
        let total: f32 = open.iter().map(|p| p.width).sum();
        let cap = (window_w * MAX_TOTAL_FRACTION).max(0.0);
        let factor = if total > cap && total > 0.0 {
            cap / total
        } else {
            1.0
        };
        open.into_iter()
            .filter(|p| p.side == side)
            .map(|p| (p.section, (p.width * factor).floor()))
            .collect()
    }

    /// Total width of `side` (see [`DockLayout::visible`]).
    pub fn side_width(
        &self,
        side: DockSide,
        window_w: f32,
        shown: impl Fn(SidebarSection) -> bool,
    ) -> f32 {
        self.visible(side, window_w, shown)
            .iter()
            .map(|(_, w)| w)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_sessions_open_at_the_left() {
        let d = DockLayout::default();
        assert!(d.is_open(SidebarSection::Sessions));
        assert!(!d.is_open(SidebarSection::Files));
        assert_eq!(d.side_of(SidebarSection::Files), DockSide::Right);
        assert_eq!(d.panels.len(), 2);
    }

    #[test]
    fn an_open_changes_panel_opens_the_tools_panel() {
        let mut d = DockLayout {
            panels: vec![DockPanel {
                section: SidebarSection::Changes,
                open: true,
                ..DockPanel::default()
            }],
        };
        d.normalize();
        assert_eq!(d.panels.len(), 2);
        assert!(d.get(SidebarSection::Changes).is_none());
        // Files was missing: added closed (nothing to open).
        assert!(!d.is_open(SidebarSection::Files));
    }

    #[test]
    fn panels_open_side_by_side_and_move_sides() {
        let mut d = DockLayout::default();
        d.set_open(SidebarSection::Files, true);
        d.move_to_other_side(SidebarSection::Files);
        let left = d.visible(DockSide::Left, 2000.0, |_| true);
        assert_eq!(
            left.iter().map(|(s, _)| *s).collect::<Vec<_>>(),
            [SidebarSection::Sessions, SidebarSection::Files]
        );
        d.move_to_other_side(SidebarSection::Files);
        assert_eq!(d.side_of(SidebarSection::Files), DockSide::Right);
        assert_eq!(d.visible(DockSide::Left, 2000.0, |_| true).len(), 1);
        assert_eq!(
            d.side_width(DockSide::Right, 2000.0, |_| true),
            d.width(SidebarSection::Files)
        );
        // Hidden sections take no room.
        assert_eq!(
            d.side_width(DockSide::Right, 2000.0, |s| s != SidebarSection::Files),
            0.0
        );
    }

    #[test]
    fn widths_shrink_to_fit_the_window() {
        let mut d = DockLayout::default();
        d.set_open(SidebarSection::Files, true);
        d.move_to_other_side(SidebarSection::Files);
        let total = d.side_width(DockSide::Left, 800.0, |_| true);
        assert!(total <= 640.0, "{total}");
    }

    #[test]
    fn normalize_repairs_saved_layouts() {
        let mut d = DockLayout {
            panels: vec![
                DockPanel {
                    section: SidebarSection::Files,
                    width: 9999.0,
                    ..DockPanel::default()
                },
                DockPanel {
                    section: SidebarSection::Files,
                    ..DockPanel::default()
                },
            ],
        };
        d.normalize();
        assert_eq!(d.panels.len(), 2);
        assert_eq!(d.width(SidebarSection::Files), TOOLS_MAX_WIDTH);
    }
}
