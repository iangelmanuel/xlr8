//! Built-in drawing characters (SPEC 11): box drawing, blocks, mosaics,
//! Braille and Powerline glyphs rasterized in code, sized exactly to the
//! cell, so neighbouring cells join without gaps.
//!
//! Every bitmap is `width × height` of the cell and is placed at its top-left
//! corner. Straight parts use whole pixels (coverage 0 or 255); partitions
//! cut at [`cut`] so neighbouring pieces share an exact edge.

mod agent;
mod blocks;
mod box_lines;
mod braille;
mod mosaic;
mod powerline;

use super::CellMetrics;

/// Drawing measures derived from [`CellMetrics`], in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DrawMetrics {
    pub width: u32,
    pub height: u32,
    /// Light stroke: the font's underline thickness.
    pub light: u32,
    /// Heavy stroke: `2 * light`.
    pub heavy: u32,
}

impl DrawMetrics {
    /// Cell of `width × height` px with a light stroke of `thickness` px,
    /// clamped to `[1, max(1, width / 4)]`.
    pub fn new(width: u32, height: u32, thickness: u32) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let light = thickness.clamp(1, (width / 4).max(1));
        Self {
            width,
            height,
            light,
            heavy: 2 * light,
        }
    }

    pub fn from_cell(cell: &CellMetrics) -> Self {
        Self::new(
            cell.width as u32,
            cell.height as u32,
            cell.underline_thickness as u32,
        )
    }
}

/// Coverage canvas of `width * height` bytes, row-major.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub coverage: Vec<u8>,
}

impl Canvas {
    /// Canvas of the cell, without ink.
    pub fn new(m: &DrawMetrics) -> Self {
        Self {
            width: m.width,
            height: m.height,
            coverage: vec![0; m.width as usize * m.height as usize],
        }
    }

    /// Fills the rectangle `[x0, x1) × [y0, y1)` (clipped to the canvas)
    /// with `value`.
    pub fn fill(&mut self, x0: u32, y0: u32, x1: u32, y1: u32, value: u8) {
        let x1 = x1.min(self.width);
        let y1 = y1.min(self.height);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let w = self.width as usize;
        for y in y0 as usize..y1 as usize {
            self.coverage[y * w + x0 as usize..y * w + x1 as usize].fill(value);
        }
    }

    /// Antialiased shape: each pixel gets the fraction of its 4×4 samples
    /// for which `inside(x, y)` holds (coordinates in pixels from the
    /// top-left corner), keeping the strongest coverage already there.
    pub fn supersample(&mut self, inside: impl Fn(f32, f32) -> bool) {
        const N: u32 = 4;
        let w = self.width as usize;
        for y in 0..self.height {
            for x in 0..self.width {
                let mut hits = 0;
                for sy in 0..N {
                    for sx in 0..N {
                        let px = x as f32 + (sx as f32 + 0.5) / N as f32;
                        let py = y as f32 + (sy as f32 + 0.5) / N as f32;
                        hits += u32::from(inside(px, py));
                    }
                }
                let v = ((hits * 255 + N * N / 2) / (N * N)) as u8;
                let px = &mut self.coverage[y as usize * w + x as usize];
                *px = (*px).max(v);
            }
        }
    }

    /// Whether no pixel has ink.
    pub fn is_blank(&self) -> bool {
        self.coverage.iter().all(|&c| c == 0)
    }
}

/// Edge `k` of `n` equal parts of `len` px: `round(len * k / n)`. Pieces
/// cut with the same `len` and `n` share edges exactly.
pub fn cut(len: u32, k: u32, n: u32) -> u32 {
    (2 * len * k + n) / (2 * n)
}

/// Whether `c` is drawn in code (when `font.builtin_box_drawing` is on).
pub fn is_builtin(c: char) -> bool {
    box_lines::covers(c)
        || blocks::covers(c)
        || mosaic::covers(c)
        || braille::covers(c)
        || powerline::covers(c)
        || agent::covers(c)
}

/// Bitmap of `c` sized to the cell; `None` if `c` is not built in. A built-in
/// character without ink (U+2800) gives a blank canvas.
pub fn rasterize(c: char, m: &DrawMetrics) -> Option<Canvas> {
    let mut canvas = Canvas::new(m);
    if box_lines::draw(c, m, &mut canvas)
        || blocks::draw(c, m, &mut canvas)
        || mosaic::draw(c, m, &mut canvas)
        || braille::draw(c, m, &mut canvas)
        || powerline::draw(c, m, &mut canvas)
        || agent::draw(c, m, &mut canvas)
    {
        return Some(canvas);
    }
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Cells of the acceptance criteria.
    pub const CELLS: [(u32, u32); 6] = [(7, 15), (8, 17), (9, 23), (10, 24), (17, 36), (20, 48)];

    pub fn metrics() -> impl Iterator<Item = DrawMetrics> {
        CELLS.into_iter().map(|(w, h)| DrawMetrics::new(w, h, 1))
    }

    /// Every code point of the built-in ranges.
    pub fn all_builtin() -> impl Iterator<Item = char> {
        (0x2500..=0x259F)
            .chain(0x2800..=0x28FF)
            .chain(0xE0B0..=0xE0BF)
            .chain(0x1FB00..=0x1FB8B)
            .chain(0x1CD00..=0x1CDE5)
            .filter_map(char::from_u32)
            .filter(|&c| is_builtin(c))
    }

    #[test]
    fn cut_rounds_half_up_and_shares_edges() {
        assert_eq!(cut(9, 1, 2), 5); // 4.5
        assert_eq!(cut(8, 1, 2), 4);
        assert_eq!(cut(17, 3, 8), 6); // 6.375
        assert_eq!(cut(17, 0, 8), 0);
        assert_eq!(cut(17, 8, 8), 17);
    }

    #[test]
    fn light_stroke_is_clamped() {
        assert_eq!(DrawMetrics::new(9, 18, 0).light, 1);
        assert_eq!(DrawMetrics::new(9, 18, 7).light, 2); // 9 / 4
        assert_eq!(DrawMetrics::new(3, 8, 2).light, 1);
        assert_eq!(DrawMetrics::new(20, 48, 2).heavy, 4);
    }

    #[test]
    fn canvas_is_exactly_the_cell() {
        for m in metrics() {
            for c in all_builtin() {
                let canvas = rasterize(c, &m).expect("built in");
                assert_eq!((canvas.width, canvas.height), (m.width, m.height), "{c:?}");
                assert_eq!(canvas.coverage.len(), (m.width * m.height) as usize);
            }
        }
    }

    #[test]
    fn builtin_ranges_are_exact() {
        let ranges = [
            0x2500..=0x259F,
            0x2800..=0x28FF,
            0xE0B0..=0xE0BF,
            0x1FB00..=0x1FB8B,
            0x1CD00..=0x1CDE5,
        ];
        // SPEC 12: the agents' status glyphs.
        let agent = [
            0x23FA, 0x25CF, 0x23BF, 0x273B, 0x2733, 0x2736, 0x2722, 0x273D,
        ];
        let inside = |cp: u32| ranges.iter().any(|r| r.contains(&cp)) || agent.contains(&cp);
        for cp in (0..=0x10FFFF).filter(|cp| !(0xD800..=0xDFFF).contains(cp)) {
            let c = char::from_u32(cp).expect("scalar value");
            assert_eq!(is_builtin(c), inside(cp), "U+{cp:04X}");
        }
        assert_eq!(all_builtin().count(), 160 + 256 + 16 + 140 + 230);
    }

    #[test]
    fn non_builtin_is_none() {
        let m = DrawMetrics::new(9, 18, 1);
        for c in ['a', ' ', '\u{24FF}', '\u{25A0}', '\u{E0C0}', '\u{1FB8C}'] {
            assert!(!is_builtin(c), "{c:?}");
            assert!(rasterize(c, &m).is_none(), "{c:?}");
        }
    }
}
