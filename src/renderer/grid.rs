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

/// One cell background. An empty slot has `span == 0` (the cell shows the
/// clear color) and is discarded by the vertex shader.
#[repr(C)]
#[derive(Debug, Pod, Zeroable, Clone, Copy, PartialEq)]
pub struct BgInstance {
    /// Column and row.
    pub cell: [u16; 2],
    /// Cells covered.
    pub span: u16,
    pub _pad: u16,
    /// sRGB, opaque.
    pub color: [u8; 4],
}

impl BgInstance {
    // `span` and `_pad` are read as one `Uint16x2`; the shader uses `.x`.
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 3] =
        wgpu::vertex_attr_array![0 => Uint16x2, 1 => Uint16x2, 2 => Unorm8x4];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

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
    bg: Vec<BgInstance>,
    glyphs: Vec<GlyphInstance>,
    /// GPU copies of `bg` and `glyphs`; created on first upload, recreated
    /// when the grid size changes.
    bg_buf: Option<wgpu::Buffer>,
    glyph_buf: Option<wgpu::Buffer>,
    /// Scratch for the text of one cell (base + zero-width characters).
    cluster: String,
}

impl GridInstances {
    pub fn new() -> Self {
        Self {
            cols: 0,
            rows: 0,
            bg: Vec::new(),
            glyphs: Vec::new(),
            bg_buf: None,
            glyph_buf: None,
            cluster: String::new(),
        }
    }

    /// Number of slots (`rows * cols`); every pass draws this many instances.
    pub fn len(&self) -> usize {
        self.glyphs.len()
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn bg_buffer(&self) -> Option<&wgpu::Buffer> {
        self.bg_buf.as_ref()
    }

    pub fn glyph_buffer(&self) -> Option<&wgpu::Buffer> {
        self.glyph_buf.as_ref()
    }

    /// Rebuilds every slot from the visible grid of `term`.
    pub fn rebuild<T: EventListener>(
        &mut self,
        term: &Term<T>,
        glyphs: &mut impl GlyphSource,
        layout: GridLayout,
    ) {
        let grid = term.grid();
        self.set_size(grid.columns(), grid.screen_lines());
        let colors = term.colors();
        let offset = grid.display_offset() as i32;
        let cols = self.cols;
        let default_bg = opaque(palette::BACKGROUND);
        for row in 0..self.rows {
            let line = &grid[Line(row as i32 - offset)];
            let range = row * cols..(row + 1) * cols;
            let bg_slots = &mut self.bg[range.clone()];
            let glyph_slots = &mut self.glyphs[range];
            for (col, (bg_slot, glyph_slot)) in
                bg_slots.iter_mut().zip(glyph_slots.iter_mut()).enumerate()
            {
                let cell = &line[Column(col)];

                let bg = palette::resolve_bg(cell, colors);
                *bg_slot = if bg == default_bg {
                    BgInstance::zeroed()
                } else {
                    BgInstance {
                        cell: [cell_u16(col), cell_u16(row)],
                        span: 1,
                        _pad: 0,
                        color: bg,
                    }
                };

                *glyph_slot = GlyphInstance::zeroed();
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
                let style = FontStyle::new(
                    cell.flags.contains(Flags::BOLD),
                    cell.flags.contains(Flags::ITALIC),
                );
                let Some(entry) = glyphs.glyph(&self.cluster, style) else {
                    continue;
                };
                if entry.size[0] == 0 || entry.size[1] == 0 {
                    continue;
                }
                let color = palette::resolve_fg(cell, colors);
                *glyph_slot = glyph_instance(entry, col, row, layout, color);
            }
        }
    }

    /// Uploads all slots, (re)creating the buffers if the grid size changed.
    pub fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        upload_slots(
            device,
            queue,
            &mut self.bg_buf,
            bytemuck::cast_slice(&self.bg),
            "xlr8 bg instances",
        );
        upload_slots(
            device,
            queue,
            &mut self.glyph_buf,
            bytemuck::cast_slice(&self.glyphs),
            "xlr8 glyph instances",
        );
    }

    fn set_size(&mut self, cols: usize, rows: usize) {
        if (cols, rows) != (self.cols, self.rows) {
            self.cols = cols;
            self.rows = rows;
            self.bg = vec![BgInstance::zeroed(); cols * rows];
            self.glyphs = vec![GlyphInstance::zeroed(); cols * rows];
        }
    }
}

/// Writes `bytes` to `buf`, (re)creating it when its size differs.
fn upload_slots(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buf: &mut Option<wgpu::Buffer>,
    bytes: &[u8],
    label: &str,
) {
    if bytes.is_empty() {
        return;
    }
    let size = bytes.len() as wgpu::BufferAddress;
    if buf.as_ref().is_none_or(|buf| buf.size() != size) {
        *buf = Some(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
    }
    if let Some(buf) = buf {
        queue.write_buffer(buf, 0, bytes);
    }
}

fn opaque([r, g, b]: [u8; 3]) -> [u8; 4] {
    [r, g, b, 0xff]
}

/// Grid coordinate as `u16` (grids never get near 65 535 cells per side).
pub fn cell_u16(v: usize) -> u16 {
    u16::try_from(v).unwrap_or(u16::MAX)
}

/// Instance for `entry` drawn in cell (`col`, `row`). The pen sits at the
/// left edge of the cell on its baseline: `x = col * cell.width`, so shaping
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

    /// Every non-space cluster maps to a 5×7 bitmap at uv (char, style), 1 px
    /// right of the pen and 7 px above the baseline.
    struct FakeGlyphs;

    impl GlyphSource for FakeGlyphs {
        fn glyph(&mut self, cluster: &str, style: FontStyle) -> Option<AtlasEntry> {
            let c = cluster.chars().next()?;
            Some(AtlasEntry {
                uv: [c as u16, style as u16],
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

    fn rebuilt(term: &Term<VoidListener>) -> GridInstances {
        let mut grid = GridInstances::new();
        grid.rebuild(term, &mut FakeGlyphs, LAYOUT);
        grid
    }

    #[test]
    fn slots_follow_row_major_cells() {
        let grid = rebuilt(&term_with(4, 2, b"ab\r\nc"));
        assert_eq!(grid.len(), 8);
        assert_eq!(grid.glyphs[0].uv, ['a' as u16, 0]);
        assert_eq!(grid.glyphs[1].uv, ['b' as u16, 0]);
        assert_eq!(grid.glyphs[2].size, [0, 0]);
        assert_eq!(grid.glyphs[4].uv, ['c' as u16, 0]);
        assert_eq!(grid.glyphs[5].size, [0, 0]);
    }

    #[test]
    fn glyph_column_comes_from_the_grid() {
        let grid = rebuilt(&term_with(4, 2, b"\r\n ab"));
        // Row 1, col 2 ('b'): x = 4 + 2 * 9 + 1, y = 4 + 18 + 14 - 7.
        assert_eq!(grid.glyphs[4 + 2].pos, [23.0, 29.0]);
        assert_eq!(grid.glyphs[4 + 1].pos, [14.0, 29.0]);
    }

    #[test]
    fn default_background_leaves_slot_empty() {
        let grid = rebuilt(&term_with(4, 1, b"ab"));
        assert!(grid.bg.iter().all(|bg| bg.span == 0));
    }

    #[test]
    fn colored_background_fills_its_cell() {
        // SGR 44 (blue background) on "x", then reset.
        let grid = rebuilt(&term_with(4, 2, b"\r\n \x1b[44mx\x1b[0my"));
        let blue = palette::indexed(4);
        assert_eq!(
            grid.bg[4 + 1],
            BgInstance {
                cell: [1, 1],
                span: 1,
                _pad: 0,
                color: opaque(blue),
            }
        );
        assert_eq!(grid.bg[4 + 2].span, 0);
    }

    #[test]
    fn sgr_bold_and_italic_pick_font_style() {
        // Regular, bold, bold+italic, italic only.
        let grid = rebuilt(&term_with(4, 1, b"r\x1b[1mb\x1b[3mx\x1b[22mi"));
        let styles: Vec<u16> = grid.glyphs.iter().map(|g| g.uv[1]).collect();
        assert_eq!(
            styles,
            [
                FontStyle::Regular as u16,
                FontStyle::Bold as u16,
                FontStyle::BoldItalic as u16,
                FontStyle::Italic as u16,
            ]
        );
    }

    #[test]
    fn dim_and_hidden() {
        let grid = rebuilt(&term_with(4, 1, b"a\x1b[2mb\x1b[22;8mc"));
        let [r, g, b] = palette::FOREGROUND;
        let dim = [r, g, b].map(|c| (f32::from(c) * 0.66).round() as u8);
        assert_eq!(grid.glyphs[0].color, opaque(palette::FOREGROUND));
        assert_eq!(grid.glyphs[1].color, opaque(dim));
        assert_eq!(grid.glyphs[2].size, [0, 0], "hidden draws no glyph");
    }

    #[test]
    fn inverse_uses_foreground_as_background() {
        let grid = rebuilt(&term_with(4, 1, b"\x1b[7mx"));
        assert_eq!(grid.bg[0].color, opaque(palette::FOREGROUND));
        assert_eq!(grid.glyphs[0].color, opaque(palette::BACKGROUND));
    }
}
