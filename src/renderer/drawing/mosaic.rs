//! Partition mosaics: sextants U+1FB00–1FB3B (2 × 3) and octants
//! U+1CD00–1CDE5 (2 × 4, Unicode 16).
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

pub fn covers(c: char) -> bool {
    let cp = c as u32;
    (SEXTANT_FIRST..=SEXTANT_LAST).contains(&cp) || (OCTANT_FIRST..=OCTANT_LAST).contains(&cp)
}

pub fn draw(c: char, m: &DrawMetrics, canvas: &mut Canvas) -> bool {
    if let Some(p) = sextant(c) {
        grid(p, 3, m, canvas);
    } else if let Some(p) = octant(c) {
        grid(p, 4, m, canvas);
    } else {
        return false;
    }
    true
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

    #[test]
    fn octant_halves_match_quadrants() {
        // Octant rows 1–2 are the upper quadrant row: same cut as `▘`.
        for m in metrics() {
            let quad = rasterize('▘', &m).expect("built in").coverage;
            assert_eq!(draw_pattern(0b0000_0101, 4, &m), quad);
        }
    }
}
