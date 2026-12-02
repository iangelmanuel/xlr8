//! Powerline separators U+E0B0–E0BF: solid and thin triangles, solid and
//! outlined half circles, and diagonals. Every shape is antialiased and
//! spans the whole cell, so it meets the neighbouring cell's background.

use super::box_lines::diagonal;
use super::{Canvas, DrawMetrics};

pub fn covers(c: char) -> bool {
    ('\u{E0B0}'..='\u{E0BF}').contains(&c)
}

pub fn draw(c: char, m: &DrawMetrics, canvas: &mut Canvas) -> bool {
    if !covers(c) {
        return false;
    }
    let (w, h) = (m.width as f32, m.height as f32);
    let t = m.light as f32;
    let mid = h / 2.0;
    // `x` measured from the flat side: left for right-pointing shapes.
    let flip = |px: f32, left_pointing: bool| if left_pointing { w - px } else { px };
    match c as u32 {
        // Solid triangle pointing right / left.
        0xE0B0 | 0xE0B2 => {
            let left = c as u32 == 0xE0B2;
            canvas.supersample(|px, py| flip(px, left) <= w * (1.0 - (py - mid).abs() / mid));
        }
        // Thin arrow pointing right / left: two strokes meeting at the
        // middle of the far edge.
        0xE0B1 | 0xE0B3 => {
            let left = c as u32 == 0xE0B3;
            let len = w.hypot(mid);
            canvas.supersample(|px, py| {
                let x = flip(px, left);
                // Distance to the line from (0, 0) or (0, h) to (w, mid).
                let dy = (py - mid).abs();
                (mid * x + w * dy - w * mid).abs() / len <= t / 2.0
            });
        }
        // Solid half circle bulging right / left.
        0xE0B4 | 0xE0B6 => {
            let left = c as u32 == 0xE0B6;
            canvas.supersample(|px, py| {
                let x = flip(px, left) / w;
                let y = (py - mid) / mid;
                x * x + y * y <= 1.0
            });
        }
        // Outlined half circle bulging right / left.
        0xE0B5 | 0xE0B7 => {
            let left = c as u32 == 0xE0B7;
            let (a, b) = ((w - t / 2.0).max(0.5), (mid - t / 2.0).max(0.5));
            canvas.supersample(|px, py| {
                let x = flip(px, left);
                let y = py - mid;
                let f = (x / a).powi(2) + (y / b).powi(2) - 1.0;
                let grad = (2.0 * x / (a * a)).hypot(2.0 * y / (b * b));
                // First-order distance to the ellipse.
                grad > 0.0 && (f / grad).abs() <= t / 2.0
            });
        }
        // Lower-left / upper-right of the falling diagonal.
        0xE0B8 => canvas.supersample(|px, py| py * w >= px * h),
        0xE0BE => canvas.supersample(|px, py| py * w < px * h),
        // Lower-right / upper-left of the rising diagonal.
        0xE0BA => canvas.supersample(|px, py| py * w >= (w - px) * h),
        0xE0BC => canvas.supersample(|px, py| py * w < (w - px) * h),
        // Backslash and slash separators.
        0xE0B9 | 0xE0BF => diagonal(false, m, canvas),
        _ => diagonal(true, m, canvas), // E0BB, E0BD
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::rasterize;
    use super::super::tests::metrics;
    use super::*;

    fn bitmap(c: char, m: &DrawMetrics) -> Canvas {
        rasterize(c, m).expect("built in")
    }

    fn mirror(c: &Canvas) -> Vec<u8> {
        c.coverage
            .chunks(c.width as usize)
            .flat_map(|r| r.iter().rev().copied())
            .collect()
    }

    #[test]
    fn left_and_right_shapes_mirror() {
        for m in metrics() {
            for (a, b) in [
                ('\u{E0B0}', '\u{E0B2}'),
                ('\u{E0B1}', '\u{E0B3}'),
                ('\u{E0B4}', '\u{E0B6}'),
                ('\u{E0B5}', '\u{E0B7}'),
                ('\u{E0B8}', '\u{E0BA}'),
                ('\u{E0BC}', '\u{E0BE}'),
                ('\u{E0B9}', '\u{E0BB}'),
            ] {
                assert_eq!(mirror(&bitmap(a, &m)), bitmap(b, &m).coverage, "{a:?}");
            }
        }
    }

    #[test]
    fn every_separator_has_ink() {
        for m in metrics() {
            for c in '\u{E0B0}'..='\u{E0BF}' {
                assert!(!bitmap(c, &m).is_blank(), "{c:?}");
            }
        }
    }

    #[test]
    fn solid_triangle_spans_the_cell() {
        for m in metrics() {
            let tri = bitmap('\u{E0B0}', &m);
            let at = |x: u32, y: u32| tri.coverage[(y * m.width + x) as usize];
            // Flat side fills the left column away from the tips; the apex
            // reaches the right edge at mid height.
            assert_eq!(at(0, m.height / 2), 255);
            assert!(at(m.width - 1, m.height / 2) > 0);
            assert_eq!(at(m.width - 1, 0), 0);
        }
    }

    #[test]
    fn corner_triangles_are_complementary() {
        for m in metrics() {
            for (a, b) in [('\u{E0B8}', '\u{E0BE}'), ('\u{E0BA}', '\u{E0BC}')] {
                let (ca, cb) = (bitmap(a, &m), bitmap(b, &m));
                for (x, y) in ca.coverage.iter().zip(&cb.coverage) {
                    let sum = u32::from(*x) + u32::from(*y);
                    assert!((254..=256).contains(&sum), "{a:?}: {x} + {y}");
                }
            }
        }
    }
}
