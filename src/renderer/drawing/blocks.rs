//! Block elements U+2580–259F (halves, lower and left eighths, quadrants,
//! the full block and the shades) and the eighth blocks of Symbols for
//! Legacy Computing U+1FB70–1FB8B.

use super::{Canvas, DrawMetrics, cut};

/// Quadrant bits.
const UL: u8 = 1;
const UR: u8 = 2;
const LL: u8 = 4;
const LR: u8 = 8;

/// Uniform coverage of `░ ▒ ▓`.
const SHADES: [u8; 3] = [64, 128, 191];

pub fn covers(c: char) -> bool {
    ('\u{2580}'..='\u{259F}').contains(&c) || ('\u{1FB70}'..='\u{1FB8B}').contains(&c)
}

/// Draws `c` into `canvas`; `false` if `c` is not a block element.
pub fn draw(c: char, m: &DrawMetrics, canvas: &mut Canvas) -> bool {
    let (w, h) = (m.width, m.height);
    let cp = c as u32;
    match cp {
        // ▀ upper half
        0x2580 => canvas.fill(0, 0, w, cut(h, 1, 2), 255),
        // ▁..▇ lower 1/8..7/8, █ full
        0x2581..=0x2588 => {
            let k = cp - 0x2580;
            canvas.fill(0, cut(h, 8 - k, 8), w, h, 255);
        }
        // ▉..▏ left 7/8..1/8
        0x2589..=0x258F => {
            let k = 0x2590 - cp;
            canvas.fill(0, 0, cut(w, k, 8), h, 255);
        }
        // ▐ right half
        0x2590 => canvas.fill(cut(w, 1, 2), 0, w, h, 255),
        // ░ ▒ ▓
        0x2591..=0x2593 => canvas.fill(0, 0, w, h, SHADES[(cp - 0x2591) as usize]),
        // ▔ upper 1/8
        0x2594 => canvas.fill(0, 0, w, cut(h, 1, 8), 255),
        // ▕ right 1/8
        0x2595 => canvas.fill(cut(w, 7, 8), 0, w, h, 255),
        0x2596..=0x259F => {
            let quads = [
                LL,
                LR,
                UL,
                UL | LL | LR,
                UL | LR,
                UL | UR | LL,
                UL | UR | LR,
                UR,
                UR | LL,
                UR | LL | LR,
            ][(cp - 0x2596) as usize];
            quadrants(quads, m, canvas);
        }
        0x1FB70..=0x1FB8B => eighths(cp, m, canvas),
        _ => return false,
    }
    true
}

/// U+1FB70–1FB8B: single eighth stripes, edge combinations and the upper
/// and right fractions missing from U+2580–259F.
fn eighths(cp: u32, m: &DrawMetrics, canvas: &mut Canvas) {
    let (w, h) = (m.width, m.height);
    // Column / row stripe `k` of 8 (0-based).
    let col = |canvas: &mut Canvas, k: u32| canvas.fill(cut(w, k, 8), 0, cut(w, k + 1, 8), h, 255);
    let row = |canvas: &mut Canvas, k: u32| canvas.fill(0, cut(h, k, 8), w, cut(h, k + 1, 8), 255);
    match cp {
        // Vertical one eighth block-2..7
        0x1FB70..=0x1FB75 => col(canvas, cp - 0x1FB70 + 1),
        // Horizontal one eighth block-2..7
        0x1FB76..=0x1FB7B => row(canvas, cp - 0x1FB76 + 1),
        // Left and lower / left and upper / right and upper / right and
        // lower one eighth
        0x1FB7C..=0x1FB7F => {
            let (c, r) = [(0, 7), (0, 0), (7, 0), (7, 7)][(cp - 0x1FB7C) as usize];
            col(canvas, c);
            row(canvas, r);
        }
        // Upper and lower one eighth
        0x1FB80 => {
            row(canvas, 0);
            row(canvas, 7);
        }
        // Horizontal one eighth block-1358
        0x1FB81 => {
            for k in [0, 2, 4, 7] {
                row(canvas, k);
            }
        }
        // Upper one quarter, three eighths, five eighths, three quarters,
        // seven eighths
        0x1FB82..=0x1FB86 => {
            let k = [2, 3, 5, 6, 7][(cp - 0x1FB82) as usize];
            canvas.fill(0, 0, w, cut(h, k, 8), 255);
        }
        // Right one quarter, three eighths, five eighths, three quarters,
        // seven eighths
        0x1FB87..=0x1FB8B => {
            let k = [2, 3, 5, 6, 7][(cp - 0x1FB87) as usize];
            canvas.fill(cut(w, 8 - k, 8), 0, w, h, 255);
        }
        _ => {}
    }
}

/// Fills the quadrants set in `quads`.
fn quadrants(quads: u8, m: &DrawMetrics, canvas: &mut Canvas) {
    let (w, h) = (m.width, m.height);
    let (mx, my) = (cut(w, 1, 2), cut(h, 1, 2));
    for (bit, x0, y0, x1, y1) in [
        (UL, 0, 0, mx, my),
        (UR, mx, 0, w, my),
        (LL, 0, my, mx, h),
        (LR, mx, my, w, h),
    ] {
        if quads & bit != 0 {
            canvas.fill(x0, y0, x1, y1, 255);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::metrics;
    use super::super::{DrawMetrics, rasterize};

    fn draw(c: char, m: &DrawMetrics) -> Vec<u8> {
        rasterize(c, m).expect("built in").coverage
    }

    /// The pieces cover every pixel exactly once, with full coverage.
    fn assert_partition(pieces: &[char], m: &DrawMetrics) {
        let mut sum = vec![0u32; (m.width * m.height) as usize];
        for &c in pieces {
            for (s, v) in sum.iter_mut().zip(draw(c, m)) {
                assert!(v == 0 || v == 255, "{c:?} has partial coverage");
                *s += u32::from(v);
            }
        }
        assert!(sum.iter().all(|&s| s == 255), "{pieces:?} at {m:?}");
    }

    fn mirror_x(bitmap: &[u8], m: &DrawMetrics) -> Vec<u8> {
        bitmap
            .chunks(m.width as usize)
            .flat_map(|row| row.iter().rev().copied())
            .collect()
    }

    #[test]
    fn full_block_covers_every_pixel() {
        for m in metrics() {
            assert!(draw('█', &m).iter().all(|&v| v == 255), "{m:?}");
        }
        // Line heights 1.0 and 1.3 of a 15 px font.
        for h in [15, 20] {
            let m = DrawMetrics::new(9, h, 1);
            assert!(draw('█', &m).iter().all(|&v| v == 255));
        }
    }

    #[test]
    fn halves_and_quadrants_partition_the_cell() {
        for m in metrics() {
            assert_partition(&['▀', '▄'], &m);
            assert_partition(&['▌', '▐'], &m);
            assert_partition(&['▘', '▝', '▖', '▗'], &m);
            assert_partition(&['▚', '▞'], &m);
            assert_partition(&['▙', '▝'], &m);
            assert_partition(&['▛', '▗'], &m);
            assert_partition(&['▜', '▖'], &m);
            assert_partition(&['▟', '▘'], &m);
        }
    }

    #[test]
    fn eighths_grow_monotonically() {
        for m in metrics() {
            let lower: Vec<_> = "▁▂▃▄▅▆▇█"
                .chars()
                .map(|c| draw(c, &m).iter().filter(|&&v| v == 255).count())
                .collect();
            assert!(lower.windows(2).all(|w| w[0] <= w[1]), "{lower:?}");
            let left: Vec<_> = "▏▎▍▌▋▊▉█"
                .chars()
                .map(|c| draw(c, &m).iter().filter(|&&v| v == 255).count())
                .collect();
            assert!(left.windows(2).all(|w| w[0] <= w[1]), "{left:?}");
        }
    }

    #[test]
    fn half_blocks_mirror_on_even_widths() {
        // Odd widths cut at round(w / 2): the halves are complementary
        // instead (approved deviation, see the spec).
        for m in metrics().filter(|m| m.width % 2 == 0) {
            assert_eq!(mirror_x(&draw('▌', &m), &m), draw('▐', &m), "{m:?}");
        }
    }

    #[test]
    fn eighth_stripes_partition_the_cell() {
        let col: Vec<char> = "▏\u{1FB70}\u{1FB71}\u{1FB72}\u{1FB73}\u{1FB74}\u{1FB75}▕"
            .chars()
            .collect();
        let row: Vec<char> = "▔\u{1FB76}\u{1FB77}\u{1FB78}\u{1FB79}\u{1FB7A}\u{1FB7B}▁"
            .chars()
            .collect();
        for m in metrics() {
            assert_partition(&col, &m);
            assert_partition(&row, &m);
            // Upper k/8 + lower (8-k)/8.
            assert_partition(&['\u{1FB82}', '▆'], &m);
            assert_partition(&['\u{1FB85}', '▂'], &m);
            assert_partition(&['\u{1FB86}', '▁'], &m);
            // Right k/8 + left (8-k)/8.
            assert_partition(&['\u{1FB87}', '▊'], &m);
            assert_partition(&['\u{1FB8B}', '▏'], &m);
        }
    }

    #[test]
    fn shades_are_uniform() {
        for m in metrics() {
            for (c, v) in [('░', 64), ('▒', 128), ('▓', 191)] {
                assert!(draw(c, &m).iter().all(|&x| x == v), "{c:?}");
            }
        }
    }
}
