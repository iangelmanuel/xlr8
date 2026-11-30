//! Per-cell GPU instances of the visible grid, in fixed slots: the instance
//! of cell (`row`, `col`) is always at index `row * cols + col`.

use alacritty_terminal::Term;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors;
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

/// One underline or strikethrough rectangle. An empty slot has a zero
/// `rect` size and is discarded by the vertex shader.
#[repr(C)]
#[derive(Debug, Pod, Zeroable, Clone, Copy, PartialEq)]
pub struct DecoInstance {
    /// x, y, width, height in physical pixels.
    pub rect: [f32; 4],
    /// sRGB, straight alpha.
    pub color: [u8; 4],
    /// A [`DecoKind`].
    pub kind: u32,
}

impl DecoInstance {
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 3] =
        wgpu::vertex_attr_array![0 => Float32x4, 1 => Unorm8x4, 2 => Uint32];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// Decoration style; values match the constants in `deco.wgsl`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecoKind {
    Solid = 0,
    Double = 1,
    Curly = 2,
    Dotted = 3,
    Dashed = 4,
}

/// Height of a curly underline as a fraction of the cell height (at least
/// three strokes).
const CURLY_HEIGHT_FACTOR: f32 = 0.2;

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
    /// Two slots per cell: underline at `2 * slot`, strikethrough at
    /// `2 * slot + 1`.
    deco: Vec<DecoInstance>,
    /// GPU copies of the slots; created on first upload, recreated when the
    /// grid size changes.
    bg_buf: Option<wgpu::Buffer>,
    glyph_buf: Option<wgpu::Buffer>,
    deco_buf: Option<wgpu::Buffer>,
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
            deco: Vec::new(),
            bg_buf: None,
            glyph_buf: None,
            deco_buf: None,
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

    /// Decoration buffer; holds `2 * len()` instances.
    pub fn deco_buffer(&self) -> Option<&wgpu::Buffer> {
        self.deco_buf.as_ref()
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
            for col in 0..cols {
                let slot = row * cols + col;
                let cell = &line[Column(col)];

                // The second half of a wide character is drawn by its first
                // cell, which spans both.
                if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                    self.bg[slot] = BgInstance::zeroed();
                    self.deco[2 * slot..2 * slot + 2].fill(DecoInstance::zeroed());
                    self.glyphs[slot] = GlyphInstance::zeroed();
                    continue;
                }
                let span = if cell.flags.contains(Flags::WIDE_CHAR) {
                    2
                } else {
                    1
                };

                let bg = palette::resolve_bg(cell, colors);
                self.bg[slot] = if bg == default_bg {
                    BgInstance::zeroed()
                } else {
                    BgInstance {
                        cell: [cell_u16(col), cell_u16(row)],
                        span,
                        _pad: 0,
                        color: bg,
                    }
                };

                self.deco[2 * slot..2 * slot + 2]
                    .copy_from_slice(&decorations(cell, col, row, span, layout, colors));

                let glyph_slot = &mut self.glyphs[slot];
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
        upload_slots(
            device,
            queue,
            &mut self.deco_buf,
            bytemuck::cast_slice(&self.deco),
            "xlr8 deco instances",
        );
    }

    fn set_size(&mut self, cols: usize, rows: usize) {
        if (cols, rows) != (self.cols, self.rows) {
            self.cols = cols;
            self.rows = rows;
            self.bg = vec![BgInstance::zeroed(); cols * rows];
            self.glyphs = vec![GlyphInstance::zeroed(); cols * rows];
            self.deco = vec![DecoInstance::zeroed(); cols * rows * 2];
        }
    }
}

/// Underline and strikethrough instances of a cell `span` cells wide (empty
/// when unset or hidden).
fn decorations(
    cell: &Cell,
    col: usize,
    row: usize,
    span: u16,
    layout: GridLayout,
    colors: &Colors,
) -> [DecoInstance; 2] {
    let mut out = [DecoInstance::zeroed(); 2];
    let flags = cell.flags;
    if flags.contains(Flags::HIDDEN) {
        return out;
    }
    let metrics = layout.cell;
    let x = layout.padding + col as f32 * metrics.width;
    let width = f32::from(span) * metrics.width;
    let top = layout.padding + row as f32 * metrics.height;
    let t = metrics.underline_thickness;
    let underline = if flags.contains(Flags::DOUBLE_UNDERLINE) {
        Some((DecoKind::Double, metrics.underline_pos, 3.0 * t))
    } else if flags.contains(Flags::UNDERCURL) {
        let height = (metrics.height * CURLY_HEIGHT_FACTOR).round().max(3.0 * t);
        Some((DecoKind::Curly, metrics.underline_pos - t, height))
    } else if flags.contains(Flags::DOTTED_UNDERLINE) {
        Some((DecoKind::Dotted, metrics.underline_pos, t))
    } else if flags.contains(Flags::DASHED_UNDERLINE) {
        Some((DecoKind::Dashed, metrics.underline_pos, t))
    } else if flags.contains(Flags::UNDERLINE) {
        Some((DecoKind::Solid, metrics.underline_pos, t))
    } else {
        None
    };
    if let Some((kind, y, height)) = underline {
        // Keep the whole decoration inside its cell.
        let y = y.min(metrics.height - height).max(0.0);
        out[0] = DecoInstance {
            rect: [x, top + y, width, height],
            color: palette::resolve_underline(cell, colors),
            kind: kind as u32,
        };
    }
    if flags.contains(Flags::STRIKEOUT) {
        out[1] = DecoInstance {
            rect: [x, top + metrics.strikeout_pos, width, t],
            color: palette::resolve_fg(cell, colors),
            kind: DecoKind::Solid as u32,
        };
    }
    out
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
    fn underline_styles_and_strikethrough() {
        // 4:1 single, 4:2 double, 4:3 curly, 4:4 dotted, 4:5 dashed, 9 strike.
        let input = b"\x1b[4:1ma\x1b[4:2mb\x1b[4:3mc\x1b[4:4md\x1b[4:5me\x1b[0;9mf";
        let grid = rebuilt(&term_with(6, 1, input));
        let kinds: Vec<u32> = (0..5).map(|slot| grid.deco[2 * slot].kind).collect();
        assert_eq!(
            kinds,
            [
                DecoKind::Solid,
                DecoKind::Double,
                DecoKind::Curly,
                DecoKind::Dotted,
                DecoKind::Dashed,
            ]
            .map(|k| k as u32)
        );
        // Single underline: one stroke at underline_pos, full cell width.
        assert_eq!(grid.deco[0].rect, [4.0, 4.0 + 16.0, 9.0, 1.0]);
        // Double: three strokes high, pulled up to stay inside the cell.
        assert_eq!(grid.deco[2].rect, [13.0, 4.0 + 15.0, 9.0, 3.0]);
        // Strikethrough on 'f' only, at strikeout_pos.
        assert_eq!(grid.deco[2 * 5].rect[2], 0.0);
        assert_eq!(grid.deco[2 * 5 + 1].rect, [49.0, 4.0 + 10.0, 9.0, 1.0]);
        assert_eq!(grid.deco[1].rect[2], 0.0);
    }

    #[test]
    fn curly_red_underline_uses_sgr_58() {
        let grid = rebuilt(&term_with(2, 1, b"\x1b[4:3m\x1b[58;2;255;0;0mx"));
        assert_eq!(grid.deco[0].kind, DecoKind::Curly as u32);
        assert_eq!(grid.deco[0].color, [255, 0, 0, 255]);
        let rect = grid.deco[0].rect;
        assert!(rect[1] + rect[3] <= 4.0 + 18.0, "curly stays in the cell");
    }

    #[test]
    fn wide_char_spans_two_cells_and_spacer_is_empty() {
        // Blue background, underlined; then a narrow 'x'.
        let grid = rebuilt(&term_with(4, 1, "\x1b[44;4m日\x1b[0mx".as_bytes()));
        // Cell 0: glyph at its pen, background and underline 2 cells wide.
        assert_eq!(grid.glyphs[0].uv, ['日' as u16, 0]);
        assert_eq!(grid.bg[0].span, 2);
        assert_eq!(grid.deco[0].rect[2], 18.0);
        // Cell 1 (spacer): nothing at all.
        assert_eq!(grid.glyphs[1], GlyphInstance::zeroed());
        assert_eq!(grid.bg[1], BgInstance::zeroed());
        assert_eq!(grid.deco[2], DecoInstance::zeroed());
        // 'x' lands in cell 2.
        assert_eq!(grid.glyphs[2].uv, ['x' as u16, 0]);
        assert_eq!(grid.glyphs[2].pos[0], 4.0 + 2.0 * 9.0 + 1.0);
    }

    #[test]
    fn three_cjk_chars_take_six_cells() {
        let grid = rebuilt(&term_with(8, 1, "日本語".as_bytes()));
        let drawn: Vec<usize> = (0..8).filter(|&i| grid.glyphs[i].size[0] > 0).collect();
        assert_eq!(drawn, [0, 2, 4]);
    }

    #[test]
    fn combining_marks_reach_the_glyph_source() {
        struct Recording(Vec<String>);
        impl GlyphSource for Recording {
            fn glyph(&mut self, cluster: &str, _style: FontStyle) -> Option<AtlasEntry> {
                self.0.push(cluster.to_owned());
                None
            }
        }
        let term = term_with(4, 1, "e\u{301}a".as_bytes());
        let mut source = Recording(Vec::new());
        GridInstances::new().rebuild(&term, &mut source, LAYOUT);
        assert_eq!(source.0, ["e\u{301}", "a"]);
    }

    #[test]
    fn inverse_uses_foreground_as_background() {
        let grid = rebuilt(&term_with(4, 1, b"\x1b[7mx"));
        assert_eq!(grid.bg[0].color, opaque(palette::FOREGROUND));
        assert_eq!(grid.glyphs[0].color, opaque(palette::BACKGROUND));
    }
}
