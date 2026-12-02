//! Partition mosaics: sextants U+1FB00–1FB3B (2 × 3) and octants
//! U+1CD00–1CDE5 (2 × 4, Unicode 16); smooth mosaics U+1FB3C–1FB6F, cut by
//! diagonals between points of the sextant grid and antialiased.
//!
//! Pieces are numbered row by row (1 top-left, 2 top-right, 3 next row
//! left, …); piece `n` is bit `n - 1` of the pattern. Both blocks list every
//! pattern in increasing order, skipping the ones another character already
//! draws.

use super::{Canvas, DrawMetrics, cut};

/// Sextant patterns already in U+2580–259F: empty, `▌`, `▐` and `█`.
const SEXTANT_SKIP: [u8; 4] = [0, 0b01_0101, 0b10_1010, 0b11_1111];

/// Octant patterns drawn by other characters: empty, full, halves,
/// quadrants (U+2580–259F), quarter and three-quarter rows (U+2582, U+2586,
/// U+1FB82, U+1FB85), middle quarters (U+1FBE6–7) and single corner octants
/// (U+1CEA0–1CEAB).
const OCTANT_SKIP: [u8; 26] = [
    0x00, 0xFF, 0x0F, 0xF0, 0x55, 0xAA, 0x05, 0x0A, 0x50, 0xA0, 0xA5, 0x5A, 0xF5, 0x5F, 0xAF, 0xFA,
    0x03, 0xC0, 0x3F, 0xFC, 0x14, 0x28, 0x01, 0x02, 0x40, 0x80,
];

const SEXTANT_FIRST: u32 = 0x1FB00;
const SEXTANT_LAST: u32 = 0x1FB3B;
const OCTANT_FIRST: u32 = 0x1CD00;
const OCTANT_LAST: u32 = 0x1CDE5;

/// The `index`-th pattern of `bits` pieces that is not in `skip`.
fn nth_pattern(index: u32, bits: u32, skip: &[u8]) -> Option<u8> {
    (0..1u32 << bits)
        .map(|p| p as u8)
        .filter(|p| !skip.contains(p))
        .nth(index as usize)
}

/// Sextant pattern of `c`.
pub fn sextant(c: char) -> Option<u8> {
    let cp = c as u32;
    (SEXTANT_FIRST..=SEXTANT_LAST)
        .contains(&cp)
        .then(|| nth_pattern(cp - SEXTANT_FIRST, 6, &SEXTANT_SKIP))
        .flatten()
}

/// Octant pattern of `c`.
pub fn octant(c: char) -> Option<u8> {
    let cp = c as u32;
    (OCTANT_FIRST..=OCTANT_LAST)
        .contains(&cp)
        .then(|| nth_pattern(cp - OCTANT_FIRST, 8, &OCTANT_SKIP))
        .flatten()
}

const SMOOTH_FIRST: u32 = 0x1FB3C;
const SMOOTH_LAST: u32 = 0x1FB6F;

pub fn covers(c: char) -> bool {
    let cp = c as u32;
    (SEXTANT_FIRST..=SEXTANT_LAST).contains(&cp)
        || (OCTANT_FIRST..=OCTANT_LAST).contains(&cp)
        || (SMOOTH_FIRST..=SMOOTH_LAST).contains(&cp)
}

pub fn draw(c: char, m: &DrawMetrics, canvas: &mut Canvas) -> bool {
    if let Some(p) = sextant(c) {
        grid(p, 3, m, canvas);
    } else if let Some(p) = octant(c) {
        grid(p, 4, m, canvas);
    } else if (SMOOTH_FIRST..=SMOOTH_LAST).contains(&(c as u32)) {
        smooth(c as u32 - SMOOTH_FIRST, m, canvas);
    } else {
        return false;
    }
    true
}

/// Points of the sextant grid: x in halves, y in thirds.
#[derive(Debug, Clone, Copy)]
enum X {
    Left,
    Centre,
    Right,
}

#[derive(Debug, Clone, Copy)]
enum Y {
    Upper,
    UpperMiddle,
    LowerMiddle,
    Lower,
}

/// Corner whose side of the diagonal is filled.
#[derive(Debug, Clone, Copy)]
enum Corner {
    LowerLeft,
    LowerRight,
}

use Corner::{LowerLeft as LL, LowerRight as LR};
use X::{Centre as XC, Left as XL, Right as XR};
use Y::{Lower as YL, LowerMiddle as YLM, Upper as YU, UpperMiddle as YUM};

/// Diagonal from the first point to the second; the side of `corner` is
/// filled.
type Diagonal = ((X, Y), (X, Y), Corner);

/// U+1FB3C–1FB51. U+1FB52–1FB67 are their complements, in the same order.
#[rustfmt::skip]
const DIAGONALS: [Diagonal; 22] = [
    ((XL, YLM), (XC, YL), LL),  // 1FB3C lower middle left → lower centre
    ((XL, YLM), (XR, YL), LL),  // 1FB3D lower middle left → lower right
    ((XL, YUM), (XC, YL), LL),  // 1FB3E upper middle left → lower centre
    ((XL, YUM), (XR, YL), LL),  // 1FB3F upper middle left → lower right
    ((XL, YU), (XC, YL), LL),   // 1FB40 upper left → lower centre
    ((XL, YUM), (XC, YU), LR),  // 1FB41 upper middle left → upper centre
    ((XL, YUM), (XR, YU), LR),  // 1FB42 upper middle left → upper right
    ((XL, YLM), (XC, YU), LR),  // 1FB43 lower middle left → upper centre
    ((XL, YLM), (XR, YU), LR),  // 1FB44 lower middle left → upper right
    ((XL, YL), (XC, YU), LR),   // 1FB45 lower left → upper centre
    ((XL, YLM), (XR, YUM), LR), // 1FB46 lower middle left → upper middle right
    ((XC, YL), (XR, YLM), LR),  // 1FB47 lower centre → lower middle right
    ((XL, YL), (XR, YLM), LR),  // 1FB48 lower left → lower middle right
    ((XC, YL), (XR, YUM), LR),  // 1FB49 lower centre → upper middle right
    ((XL, YL), (XR, YUM), LR),  // 1FB4A lower left → upper middle right
    ((XC, YL), (XR, YU), LR),   // 1FB4B lower centre → upper right
    ((XC, YU), (XR, YUM), LL),  // 1FB4C upper centre → upper middle right
    ((XL, YU), (XR, YUM), LL),  // 1FB4D upper left → upper middle right
    ((XC, YU), (XR, YLM), LL),  // 1FB4E upper centre → lower middle right
    ((XL, YU), (XR, YLM), LL),  // 1FB4F upper left → lower middle right
    ((XC, YU), (XR, YL), LL),   // 1FB50 upper centre → lower right
    ((XL, YUM), (XR, YLM), LL), // 1FB51 upper middle left → lower middle right
];

/// Smooth mosaic `index` (from U+1FB3C).
fn smooth(index: u32, m: &DrawMetrics, canvas: &mut Canvas) {
    let (w, h) = (m.width as f32, m.height as f32);
    let x = |x: X| match x {
        X::Left => 0.0,
        X::Centre => cut(m.width, 1, 2) as f32,
        X::Right => w,
    };
    let y = |y: Y| match y {
        Y::Upper => 0.0,
        Y::UpperMiddle => cut(m.height, 1, 3) as f32,
        Y::LowerMiddle => cut(m.height, 2, 3) as f32,
        Y::Lower => h,
    };
    let i = index as usize;
    if i < 2 * DIAGONALS.len() {
        let (a, b, corner) = DIAGONALS[i % DIAGONALS.len()];
        let (ax, ay, bx, by) = (x(a.0), y(a.1), x(b.0), y(b.1));
        let side = |px: f32, py: f32| (bx - ax) * (py - ay) - (by - ay) * (px - ax);
        let reference = match corner {
            Corner::LowerLeft => side(0.0, h),
            Corner::LowerRight => side(w, h),
        };
        let complement = i >= DIAGONALS.len();
        canvas.supersample(|px, py| (side(px, py) * reference > 0.0) != complement);
    } else {
        // U+1FB68–1FB6F: triangles from one edge to the cell centre. The
        // first four are three quarters (all but the triangle), the last
        // four one quarter.
        let (cx, cy) = (cut(m.width, 1, 2) as f32, cut(m.height, 1, 2) as f32);
        let j = i - 2 * DIAGONALS.len();
        // Missing triangle of 1FB68–6B, drawn triangle of 1FB6C–6F.
        let edge = [0, 1, 2, 3, 0, 1, 2, 3][j]; // left, upper, right, lower
        let quarter = j >= 4;
        let in_triangle = move |px: f32, py: f32| {
            // Normalized so the centre is at (1, 1) on each axis half.
            let u = if px <= cx {
                px / cx
            } else {
                2.0 - (w - px) / (w - cx)
            };
            let v = if py <= cy {
                py / cy
            } else {
                2.0 - (h - py) / (h - cy)
            };
            match edge {
                0 => u < v && u < 2.0 - v,
                1 => v < u && v < 2.0 - u,
                2 => 2.0 - u < v && 2.0 - u < 2.0 - v,
                _ => 2.0 - v < u && 2.0 - v < 2.0 - u,
            }
        };
        canvas.supersample(|px, py| in_triangle(px, py) == quarter);
    }
}

/// Fills the pieces of `pattern` on a 2 × `rows` grid cut at [`cut`].
pub fn grid(pattern: u8, rows: u32, m: &DrawMetrics, canvas: &mut Canvas) {
    let mx = cut(m.width, 1, 2);
    for row in 0..rows {
        let (y0, y1) = (cut(m.height, row, rows), cut(m.height, row + 1, rows));
        for (col, x0, x1) in [(0, 0, mx), (1, mx, m.width)] {
            if pattern & (1 << (row * 2 + col)) != 0 {
                canvas.fill(x0, y0, x1, y1, 255);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::rasterize;
    use super::super::tests::metrics;
    use super::*;

    fn draw_pattern(p: u8, rows: u32, m: &DrawMetrics) -> Vec<u8> {
        let mut c = Canvas::new(m);
        grid(p, rows, m, &mut c);
        c.coverage
    }

    fn assert_partition(pieces: &[Vec<u8>]) {
        let len = pieces[0].len();
        for i in 0..len {
            let sum: u32 = pieces.iter().map(|p| u32::from(p[i])).sum();
            assert_eq!(sum, 255, "pixel {i}");
        }
    }

    #[test]
    fn blocks_have_their_size() {
        let sextants = ('\u{1FB00}'..='\u{1FB3B}').filter_map(sextant).count();
        let octants = ('\u{1CD00}'..='\u{1CDE5}').filter_map(octant).count();
        assert_eq!(sextants, 60);
        assert_eq!(octants, 230);
        // No pattern twice, none skipped.
        let mut seen: Vec<u8> = ('\u{1CD00}'..='\u{1CDE5}').filter_map(octant).collect();
        seen.dedup();
        assert_eq!(seen.len(), 230);
        assert!(seen.iter().all(|p| !OCTANT_SKIP.contains(p)));
    }

    #[test]
    fn known_code_points() {
        assert_eq!(sextant('\u{1FB00}'), Some(0b00_0001)); // sextant-1
        assert_eq!(sextant('\u{1FB13}'), Some(0b01_0100)); // sextant-35
        assert_eq!(sextant('\u{1FB14}'), Some(0b01_0110)); // sextant-235 (21 skipped)
        assert_eq!(sextant('\u{1FB3B}'), Some(0b11_1110)); // sextant-23456
        assert_eq!(octant('\u{1CD00}'), Some(0b0000_0100)); // octant-3
        assert_eq!(octant('\u{1CDE5}'), Some(0b1111_1110)); // octant-2345678
    }

    #[test]
    fn single_pieces_partition_the_cell() {
        for m in metrics() {
            let six: Vec<_> = (0..6).map(|i| draw_pattern(1 << i, 3, &m)).collect();
            assert_partition(&six);
            let eight: Vec<_> = (0..8).map(|i| draw_pattern(1 << i, 4, &m)).collect();
            assert_partition(&eight);
            // Complementary characters, as drawn.
            let a = rasterize('\u{1FB00}', &m).expect("built in").coverage;
            let b = rasterize('\u{1FB3B}', &m).expect("built in").coverage;
            assert_partition(&[a, b]);
            let inverse = ('\u{1CD00}'..='\u{1CDE5}')
                .find(|&c| octant(c) == Some(!0b0000_0100))
                .expect("octant-1245678");
            let a = rasterize('\u{1CD00}', &m).expect("built in").coverage;
            let b = rasterize(inverse, &m).expect("built in").coverage;
            assert_partition(&[a, b]);
        }
    }

    fn smooth_chars() -> impl Iterator<Item = char> {
        ('\u{1FB3C}'..='\u{1FB6F}').filter(|&c| covers(c))
    }

    /// The two bitmaps add up to full coverage (±1 from rounding).
    fn assert_complement(a: &[u8], b: &[u8], what: &str) {
        for (x, y) in a.iter().zip(b) {
            let sum = u32::from(*x) + u32::from(*y);
            assert!((254..=256).contains(&sum), "{what}: {x} + {y}");
        }
    }

    #[test]
    fn smooth_mosaics_have_ink_and_their_complements() {
        for m in metrics() {
            assert_eq!(smooth_chars().count(), 52);
            for c in smooth_chars() {
                let cv = rasterize(c, &m).expect("built in");
                assert!(!cv.is_blank(), "{c:?}");
                assert!(cv.coverage.iter().any(|&v| v < 255), "{c:?} is full");
            }
            for i in 0..22 {
                let a = char::from_u32(0x1FB3C + i).expect("char");
                let b = char::from_u32(0x1FB52 + i).expect("char");
                let (ca, cb) = (rasterize(a, &m).expect("a"), rasterize(b, &m).expect("b"));
                assert_complement(&ca.coverage, &cb.coverage, &format!("{a:?}/{b:?}"));
            }
            for i in 0..4 {
                let a = char::from_u32(0x1FB68 + i).expect("char");
                let b = char::from_u32(0x1FB6C + i).expect("char");
                let (ca, cb) = (rasterize(a, &m).expect("a"), rasterize(b, &m).expect("b"));
                assert_complement(&ca.coverage, &cb.coverage, &format!("{a:?}/{b:?}"));
            }
        }
    }

    #[test]
    fn smooth_mosaics_fill_their_corner() {
        for m in metrics() {
            let px = |c: char, x: u32, y: u32| {
                rasterize(c, &m).expect("built in").coverage[(y * m.width + x) as usize]
            };
            let (r, b) = (m.width - 1, m.height - 1);
            // 1FB3D: lower left block, lower middle left → lower right.
            assert_eq!(px('\u{1FB3D}', 0, b), 255);
            assert_eq!(px('\u{1FB3D}', r, 0), 0);
            // 1FB4B: lower right block, lower centre → upper right.
            assert_eq!(px('\u{1FB4B}', r, b), 255);
            assert_eq!(px('\u{1FB4B}', 0, 0), 0);
            // 1FB57: upper left block (complement of 1FB41).
            assert_eq!(px('\u{1FB57}', 0, 0), 255);
            assert_eq!(px('\u{1FB57}', r, b), 0);
            // 1FB6C left triangle: left edge middle inked, right edge empty.
            assert_eq!(px('\u{1FB6C}', 0, m.height / 2), 255);
            assert_eq!(px('\u{1FB6C}', r, m.height / 2), 0);
            // 1FB6D upper triangle.
            assert_eq!(px('\u{1FB6D}', m.width / 2, 0), 255);
            assert_eq!(px('\u{1FB6D}', m.width / 2, b), 0);
        }
    }

    #[test]
    fn smooth_edges_meet_sextant_cuts() {
        // 1FB3C cuts the left edge at the lower-middle row: its left column
        // has ink on the same rows as sextant-5 (lower left piece); the
        // first of them is partly covered by the diagonal.
        for m in metrics() {
            let col0 = |c: char| -> Vec<bool> {
                let cv = rasterize(c, &m).expect("built in");
                (0..m.height)
                    .map(|y| cv.coverage[(y * m.width) as usize] > 0)
                    .collect()
            };
            let sextant5 = ('\u{1FB00}'..='\u{1FB3B}')
                .find(|&c| sextant(c) == Some(0b01_0000))
                .expect("sextant-5");
            assert_eq!(col0('\u{1FB3C}'), col0(sextant5), "{m:?}");
        }
    }

    #[test]
    fn octant_halves_match_quadrants() {
        // Octant rows 1–2 are the upper quadrant row: same cut as `▘`.
        for m in metrics() {
            let quad = rasterize('▘', &m).expect("built in").coverage;
            assert_eq!(draw_pattern(0b0000_0101, 4, &m), quad);
        }
    }
}
