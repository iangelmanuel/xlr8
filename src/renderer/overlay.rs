//! Overlay drawn on top of the grid with its own instance buffers, so it
//! never damages grid lines: the scrollbar indicator (and, in later steps,
//! the bell flash and the overlay row).

use super::grid::{DecoInstance, DecoKind};
use super::palette;

/// Scrollbar width in logical pixels.
pub const SCROLLBAR_WIDTH: f32 = 3.0;
/// Thumb never shorter than this many cell heights.
const SCROLLBAR_MIN_CELLS: f32 = 2.0;

/// Deco instances the overlay buffer holds.
pub const MAX_DECO: usize = 4;

/// Vertical placement of the scrollbar thumb, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarGeom {
    pub y: f32,
    pub height: f32,
}

/// Thumb for a viewport of `rows` lines, `display_offset` lines above the
/// bottom of `history` lines of scrollback, in a track `height_px` tall.
/// The thumb is at least `min_height_px` tall.
pub fn scrollbar_geom(
    display_offset: usize,
    history: usize,
    rows: usize,
    height_px: f32,
    min_height_px: f32,
) -> ScrollbarGeom {
    let total = (history + rows).max(1) as f32;
    let height = (height_px * rows as f32 / total)
        .max(min_height_px)
        .min(height_px);
    let track = height_px - height;
    // Fraction of the history above the viewport's top line.
    let above = if history == 0 {
        1.0
    } else {
        (history - display_offset.min(history)) as f32 / history as f32
    };
    ScrollbarGeom {
        y: track * above,
        height,
    }
}

#[derive(Debug, Default)]
pub struct Overlay {
    scrollbar: Option<ScrollbarGeom>,
    /// Visual bell flash over the whole window.
    bell: bool,
}

impl Overlay {
    pub fn set_scrollbar(&mut self, geom: Option<ScrollbarGeom>) {
        self.scrollbar = geom;
    }

    pub fn set_bell(&mut self, on: bool) {
        self.bell = on;
    }

    /// Deco instances to draw this frame, for a `width_px`x`height_px`
    /// surface at window scale `scale`.
    pub fn deco(&self, width_px: f32, height_px: f32, scale: f32) -> Vec<DecoInstance> {
        // `Vec::new` does not allocate: frames without overlay cost nothing.
        let mut out = Vec::new();
        if let Some(geom) = self.scrollbar {
            let width = (SCROLLBAR_WIDTH * scale).round().max(1.0);
            out.push(DecoInstance {
                rect: [width_px - width, geom.y, width, geom.height],
                color: palette::SCROLLBAR,
                kind: DecoKind::Solid as u32,
            });
        }
        if self.bell {
            out.push(DecoInstance {
                rect: [0.0, 0.0, width_px, height_px],
                color: palette::BELL_FLASH,
                kind: DecoKind::Solid as u32,
            });
        }
        out
    }
}

/// Minimum thumb height for a cell height.
pub fn min_thumb(cell_height: f32) -> f32 {
    SCROLLBAR_MIN_CELLS * cell_height
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_history_fills_the_track() {
        let geom = scrollbar_geom(0, 0, 30, 600.0, 36.0);
        assert_eq!(
            geom,
            ScrollbarGeom {
                y: 0.0,
                height: 600.0
            }
        );
    }

    #[test]
    fn bottom_and_top_of_history() {
        // 90 lines of history + 30 rows: the thumb is a quarter of the track.
        let bottom = scrollbar_geom(0, 90, 30, 600.0, 36.0);
        assert_eq!(
            bottom,
            ScrollbarGeom {
                y: 450.0,
                height: 150.0
            }
        );
        let top = scrollbar_geom(90, 90, 30, 600.0, 36.0);
        assert_eq!(
            top,
            ScrollbarGeom {
                y: 0.0,
                height: 150.0
            }
        );
        let middle = scrollbar_geom(45, 90, 30, 600.0, 36.0);
        assert_eq!(
            middle,
            ScrollbarGeom {
                y: 225.0,
                height: 150.0
            }
        );
    }

    #[test]
    fn thumb_has_a_minimum_height() {
        let geom = scrollbar_geom(0, 10_000, 30, 600.0, 36.0);
        assert_eq!(geom.height, 36.0);
        assert_eq!(geom.y, 564.0);
    }

    #[test]
    fn offset_beyond_history_is_clamped() {
        let geom = scrollbar_geom(500, 90, 30, 600.0, 36.0);
        assert_eq!(geom.y, 0.0);
    }

    #[test]
    fn deco_is_a_thin_quad_on_the_right_edge() {
        let mut overlay = Overlay::default();
        assert!(overlay.deco(800.0, 600.0, 1.0).is_empty());
        overlay.set_scrollbar(Some(ScrollbarGeom {
            y: 10.0,
            height: 50.0,
        }));
        let deco = overlay.deco(800.0, 600.0, 2.0);
        assert_eq!(deco.len(), 1);
        assert_eq!(deco[0].rect, [794.0, 10.0, 6.0, 50.0]);
        assert_eq!(deco[0].color, palette::SCROLLBAR);
    }

    #[test]
    fn bell_covers_the_window_on_top() {
        let mut overlay = Overlay::default();
        overlay.set_scrollbar(Some(ScrollbarGeom {
            y: 0.0,
            height: 10.0,
        }));
        overlay.set_bell(true);
        let deco = overlay.deco(800.0, 600.0, 1.0);
        assert_eq!(deco.len(), 2);
        assert_eq!(deco[1].rect, [0.0, 0.0, 800.0, 600.0]);
        assert_eq!(deco[1].color, palette::BELL_FLASH);
    }
}
