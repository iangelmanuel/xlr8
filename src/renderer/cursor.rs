//! Terminal cursor: DECSCUSR shape, focus and visibility. The cursor is drawn
//! from its own instances, outside `GridInstances`, so moving it never
//! damages a line.

use alacritty_terminal::Term;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::CursorShape as TermShape;
use bytemuck::Zeroable;

use super::grid::{BgInstance, DecoInstance, DecoKind, GridLayout, cell_u16};

/// Shape actually drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Beam,
    Underline,
    /// Block outline, shown while the window is unfocused.
    HollowBlock,
    Hidden,
}

/// Beam width as a fraction of the cell width (at least 1 px).
const BEAM_FACTOR: f32 = 0.12;

/// Underline cursor height as a fraction of the cell height (at least 1 px).
const UNDERLINE_FACTOR: f32 = 0.1;

/// Cursor color (the default foreground).
const COLOR: [u8; 4] = {
    let [r, g, b] = super::palette::FOREGROUND;
    [r, g, b, 0xff]
};

pub struct CursorState {
    /// Column and row in the viewport; `None` when scrolled out of view.
    point: Option<(usize, usize)>,
    /// Cells covered: 2 on a wide character.
    width: usize,
    /// Shape requested by the terminal (DECSCUSR, `SHOW_CURSOR`).
    term_shape: TermShape,
    focused: bool,
}

/// Instances that draw the cursor this frame.
#[derive(Debug, Default, PartialEq)]
pub struct CursorInstances {
    /// Block cursor fill, drawn over the grid backgrounds.
    pub bg: Option<BgInstance>,
    /// Beam, underline or hollow-block strokes, drawn over the glyphs.
    pub deco: Vec<DecoInstance>,
}

impl CursorState {
    pub fn new() -> Self {
        Self {
            point: None,
            width: 1,
            term_shape: TermShape::Block,
            focused: true,
        }
    }

    /// Reads position and shape from `term`.
    pub fn update<T: EventListener>(&mut self, term: &Term<T>) {
        let content = term.renderable_content();
        self.term_shape = content.cursor.shape;
        let point = content.cursor.point;
        let row = usize::try_from(point.line.0 + content.display_offset as i32)
            .ok()
            .filter(|&row| row < term.screen_lines());
        self.point = row.map(|row| (point.column.0, row));
        self.width = if term.grid()[point].flags.contains(Flags::WIDE_CHAR) {
            2
        } else {
            1
        };
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn shape(&self) -> CursorShape {
        resolve_shape(self.term_shape, self.focused)
    }

    /// Cell under a block cursor, whose glyph takes the background color.
    pub fn block_cell(&self) -> Option<(usize, usize)> {
        (self.shape() == CursorShape::Block)
            .then_some(self.point)
            .flatten()
    }

    pub fn instances(&self, layout: GridLayout) -> CursorInstances {
        match self.point {
            Some((col, row)) => instances(self.shape(), col, row, self.width, layout),
            None => CursorInstances::default(),
        }
    }
}

/// Shape to draw for the terminal's requested shape: hidden stays hidden,
/// anything else becomes a hollow block without focus.
pub fn resolve_shape(term_shape: TermShape, focused: bool) -> CursorShape {
    match term_shape {
        TermShape::Hidden => CursorShape::Hidden,
        _ if !focused => CursorShape::HollowBlock,
        TermShape::Block => CursorShape::Block,
        TermShape::Beam => CursorShape::Beam,
        TermShape::Underline => CursorShape::Underline,
        TermShape::HollowBlock => CursorShape::HollowBlock,
    }
}

/// Cursor instances for `shape` at cell (`col`, `row`), `width` cells wide.
fn instances(
    shape: CursorShape,
    col: usize,
    row: usize,
    width: usize,
    layout: GridLayout,
) -> CursorInstances {
    let cell = layout.cell;
    let x = layout.padding + col as f32 * cell.width;
    let y = layout.padding + row as f32 * cell.height;
    let w = width as f32 * cell.width;
    let h = cell.height;
    let rect = |rect: [f32; 4]| DecoInstance {
        rect,
        color: COLOR,
        kind: DecoKind::Solid as u32,
    };
    match shape {
        CursorShape::Hidden => CursorInstances::default(),
        CursorShape::Block => CursorInstances {
            bg: Some(BgInstance {
                cell: [cell_u16(col), cell_u16(row)],
                span: cell_u16(width),
                _pad: 0,
                color: COLOR,
            }),
            deco: Vec::new(),
        },
        CursorShape::Beam => {
            let beam = (cell.width * BEAM_FACTOR).round().max(1.0);
            CursorInstances {
                bg: None,
                deco: vec![rect([x, y, beam, h])],
            }
        }
        CursorShape::Underline => {
            let thick = (h * UNDERLINE_FACTOR).round().max(1.0);
            CursorInstances {
                bg: None,
                deco: vec![rect([x, y + h - thick, w, thick])],
            }
        }
        CursorShape::HollowBlock => {
            let t = cell.underline_thickness.max(1.0);
            CursorInstances {
                bg: None,
                deco: vec![
                    rect([x, y, w, t]),
                    rect([x, y + h - t, w, t]),
                    rect([x, y + t, t, h - 2.0 * t]),
                    rect([x + w - t, y + t, t, h - 2.0 * t]),
                ],
            }
        }
    }
}

/// Most cursor stroke instances ever drawn (hollow block: 4 sides).
pub const MAX_DECO: usize = 4;

/// `deco` padded with empty instances to [`MAX_DECO`], for a fixed buffer.
pub fn padded_deco(deco: &[DecoInstance]) -> [DecoInstance; MAX_DECO] {
    let mut out = [DecoInstance::zeroed(); MAX_DECO];
    for (slot, d) in out.iter_mut().zip(deco) {
        *slot = *d;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::CellMetrics;

    const LAYOUT: GridLayout = GridLayout {
        cell: CellMetrics {
            width: 9.0,
            height: 18.0,
            baseline: 14.0,
            underline_pos: 16.0,
            underline_thickness: 1.0,
            strikeout_pos: 10.0,
        },
        padding: 4.0,
    };

    #[test]
    fn shape_follows_decscusr_and_focus() {
        assert_eq!(resolve_shape(TermShape::Beam, true), CursorShape::Beam);
        assert_eq!(
            resolve_shape(TermShape::Underline, true),
            CursorShape::Underline
        );
        assert_eq!(resolve_shape(TermShape::Block, true), CursorShape::Block);
        assert_eq!(
            resolve_shape(TermShape::Beam, false),
            CursorShape::HollowBlock
        );
        assert_eq!(resolve_shape(TermShape::Hidden, false), CursorShape::Hidden);
    }

    #[test]
    fn block_fills_cell_and_inverts_glyph() {
        let out = instances(CursorShape::Block, 2, 1, 1, LAYOUT);
        assert_eq!(out.bg.map(|bg| (bg.cell, bg.span)), Some(([2, 1], 1)));
        assert!(out.deco.is_empty());
    }

    #[test]
    fn beam_is_a_thin_left_bar() {
        let out = instances(CursorShape::Beam, 2, 1, 1, LAYOUT);
        assert_eq!(out.bg, None);
        assert_eq!(out.deco[0].rect, [4.0 + 18.0, 4.0 + 18.0, 1.0, 18.0]);
    }

    #[test]
    fn underline_sits_at_cell_bottom() {
        let out = instances(CursorShape::Underline, 0, 0, 2, LAYOUT);
        assert_eq!(out.deco[0].rect, [4.0, 4.0 + 16.0, 18.0, 2.0]);
    }

    #[test]
    fn hollow_block_draws_four_sides() {
        let out = instances(CursorShape::HollowBlock, 0, 0, 1, LAYOUT);
        assert_eq!(out.bg, None);
        assert_eq!(out.deco.len(), MAX_DECO);
        assert_eq!(out.deco[3].rect, [4.0 + 8.0, 5.0, 1.0, 16.0]);
    }

    #[test]
    fn hidden_draws_nothing() {
        assert_eq!(
            instances(CursorShape::Hidden, 0, 0, 1, LAYOUT),
            CursorInstances::default()
        );
    }
}
