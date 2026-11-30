//! Per-cell GPU instances of the visible grid, in fixed slots: the instance
//! of cell (`row`, `col`) is always at index `row * cols + col`.

use alacritty_terminal::Term;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use bytemuck::{Pod, Zeroable};

use super::CellMetrics;
use super::atlas::AtlasEntry;
use super::fonts::FontStyle;
use super::palette;

/// One glyph quad. An empty slot has `size == [0, 0]` and is discarded by
/// the vertex shader.
#[repr(C)]
#[derive(Debug, Pod, Zeroable, Clone, Copy, PartialEq)]
pub struct GlyphInstance {
    /// Top-left of the bitmap, in physical pixels.
    pub pos: [f32; 2],
    pub uv: [u16; 2],
    pub size: [u16; 2],
    /// sRGB, straight alpha.
    pub color: [u8; 4],
}

impl GlyphInstance {
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint16x2, 2 => Uint16x2, 3 => Unorm8x4];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// Supplies atlas entries for cell text: `FontSet` + `GlyphAtlas` in the
/// app, a fake in tests.
pub trait GlyphSource {
    fn glyph(&mut self, cluster: &str, style: FontStyle) -> Option<AtlasEntry>;
}

/// Where the grid sits on the surface, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridLayout {
    pub cell: CellMetrics,
    pub padding: f32,
}

pub struct GridInstances {
    cols: usize,
    rows: usize,
    glyphs: Vec<GlyphInstance>,
    /// GPU copy of `glyphs`; created on first upload, recreated when the
    /// grid size changes.
    glyph_buf: Option<wgpu::Buffer>,
    /// Scratch for the text of one cell (base + zero-width characters).
    cluster: String,
}

impl GridInstances {
    pub fn new() -> Self {
        Self {
            cols: 0,
            rows: 0,
            glyphs: Vec::new(),
            glyph_buf: None,
            cluster: String::new(),
        }
    }

    /// Number of slots (`rows * cols`); every pass draws this many instances.
    pub fn len(&self) -> usize {
        self.glyphs.len()
    }

    pub fn glyph_buffer(&self) -> Option<&wgpu::Buffer> {
        self.glyph_buf.as_ref()
    }

    /// Rebuilds every slot from the visible grid of `term`. The glyph of the
    /// cell under a block cursor (`cursor`, as col/row) takes the background
    /// color.
    pub fn rebuild<T: EventListener>(
        &mut self,
        term: &Term<T>,
        glyphs: &mut impl GlyphSource,
        layout: GridLayout,
        cursor: Option<(usize, usize)>,
    ) {
        let grid = term.grid();
        self.set_size(grid.columns(), grid.screen_lines());
        let colors = term.colors();
        let offset = grid.display_offset() as i32;
        let cols = self.cols;
        for row in 0..self.rows {
            let line = &grid[Line(row as i32 - offset)];
            let slots = &mut self.glyphs[row * cols..(row + 1) * cols];
            for (col, slot) in slots.iter_mut().enumerate() {
                *slot = GlyphInstance::zeroed();
                let cell = &line[Column(col)];
                if cell.flags.intersects(
                    Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER | Flags::HIDDEN,
                ) {
                    continue;
                }
                let zerowidth = cell.zerowidth();
                if zerowidth.is_none() && (cell.c == ' ' || cell.c == '\0') {
                    continue;
                }
                self.cluster.clear();
                self.cluster.push(cell.c);
                if let Some(zerowidth) = zerowidth {
                    self.cluster.extend(zerowidth);
                }
                let Some(entry) = glyphs.glyph(&self.cluster, FontStyle::Regular) else {
                    continue;
                };
                if entry.size[0] == 0 || entry.size[1] == 0 {
                    continue;
                }
                let color = if cursor == Some((col, row)) {
                    let [r, g, b] = palette::BACKGROUND;
                    [r, g, b, 0xff]
                } else {
                    palette::resolve_fg(cell, colors)
                };
                *slot = glyph_instance(entry, col, row, layout, color);
            }
        }
    }

    /// Uploads all slots, (re)creating the buffer if the grid size changed.
    pub fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let bytes: &[u8] = bytemuck::cast_slice(&self.glyphs);
        if bytes.is_empty() {
            return;
        }
        let size = bytes.len() as wgpu::BufferAddress;
        if self.glyph_buf.as_ref().is_none_or(|buf| buf.size() != size) {
            self.glyph_buf = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("xlr8 glyph instances"),
                size,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(buf) = &self.glyph_buf {
            queue.write_buffer(buf, 0, bytes);
        }
    }

    fn set_size(&mut self, cols: usize, rows: usize) {
        if (cols, rows) != (self.cols, self.rows) {
            self.cols = cols;
            self.rows = rows;
            self.glyphs = vec![GlyphInstance::zeroed(); cols * rows];
        }
    }
}

/// Instance for `entry` drawn in cell (`col`, `row`). The pen sits at the
/// cell's left edge on its baseline: `x = col * cell.width`, so shaping
/// never moves a glyph off its column.
fn glyph_instance(
    entry: AtlasEntry,
    col: usize,
    row: usize,
    layout: GridLayout,
    color: [u8; 4],
) -> GlyphInstance {
    let cell = layout.cell;
    let pen_x = layout.padding + col as f32 * cell.width;
    let baseline = layout.padding + row as f32 * cell.height + cell.baseline;
    GlyphInstance {
        pos: [
            pen_x + f32::from(entry.offset[0]),
            baseline - f32::from(entry.offset[1]),
        ],
        uv: entry.uv,
        size: entry.size,
        color,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

    use crate::session::TermSize;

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

    /// Every non-space cluster maps to a 5×7 bitmap at uv (char, 0), 1 px
    /// right of the pen and 7 px above the baseline.
    struct FakeGlyphs;

    impl GlyphSource for FakeGlyphs {
        fn glyph(&mut self, cluster: &str, _style: FontStyle) -> Option<AtlasEntry> {
            let c = cluster.chars().next()?;
            Some(AtlasEntry {
                uv: [c as u16, 0],
                size: [5, 7],
                offset: [1, 7],
            })
        }
    }

    fn term_with(cols: usize, rows: usize, input: &[u8]) -> Term<VoidListener> {
        let mut term = Term::new(Config::default(), &TermSize { cols, rows }, VoidListener);
        let mut parser: Processor<StdSyncHandler> = Processor::new();
        parser.advance(&mut term, input);
        term
    }

    #[test]
    fn slots_follow_row_major_cells() {
        let term = term_with(4, 2, b"ab\r\nc");
        let mut grid = GridInstances::new();
        grid.rebuild(&term, &mut FakeGlyphs, LAYOUT, None);
        assert_eq!(grid.len(), 8);
        assert_eq!(grid.glyphs[0].uv, ['a' as u16, 0]);
        assert_eq!(grid.glyphs[1].uv, ['b' as u16, 0]);
        assert_eq!(grid.glyphs[2].size, [0, 0]);
        assert_eq!(grid.glyphs[4].uv, ['c' as u16, 0]);
        assert_eq!(grid.glyphs[5].size, [0, 0]);
    }

    #[test]
    fn glyph_column_comes_from_the_grid() {
        let term = term_with(4, 2, b"\r\n ab");
        let mut grid = GridInstances::new();
        grid.rebuild(&term, &mut FakeGlyphs, LAYOUT, None);
        // Row 1, col 2 ('b'): x = 4 + 2 * 9 + 1, y = 4 + 18 + 14 - 7.
        assert_eq!(grid.glyphs[4 + 2].pos, [23.0, 29.0]);
        assert_eq!(grid.glyphs[4 + 1].pos, [14.0, 29.0]);
    }

    #[test]
    fn cursor_cell_glyph_uses_background() {
        let term = term_with(4, 1, b"ab");
        let mut grid = GridInstances::new();
        grid.rebuild(&term, &mut FakeGlyphs, LAYOUT, Some((1, 0)));
        let [r, g, b] = palette::BACKGROUND;
        assert_eq!(grid.glyphs[1].color, [r, g, b, 0xff]);
        assert_ne!(grid.glyphs[0].color, grid.glyphs[1].color);
    }
}
