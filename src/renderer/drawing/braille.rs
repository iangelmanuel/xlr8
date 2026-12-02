//! Braille patterns U+2800–28FF: 2 × 4 square dots, each centered in its
//! part of the cell.

use super::{Canvas, DrawMetrics, cut};

/// `(column, row)` of dots 1–8, which are bits 0–7 of the code point.
const DOTS: [(u32, u32); 8] = [
    (0, 0),
    (0, 1),
    (0, 2),
    (1, 0),
    (1, 1),
    (1, 2),
    (0, 3),
    (1, 3),
];

pub fn covers(c: char) -> bool {
    ('\u{2800}'..='\u{28FF}').contains(&c)
}

/// Side of a dot: `max(1, round(min(width / 4, height / 8)))`.
pub fn dot_side(m: &DrawMetrics) -> u32 {
    let side = (m.width as f32 / 4.0).min(m.height as f32 / 8.0).round() as u32;
    side.max(1)
}

pub fn draw(c: char, m: &DrawMetrics, canvas: &mut Canvas) -> bool {
    if !covers(c) {
        return false;
    }
    let bits = c as u32 - 0x2800;
    let s = dot_side(m);
    for (i, &(col, row)) in DOTS.iter().enumerate() {
        if bits & (1 << i) == 0 {
            continue;
        }
        let (x0, x1) = (cut(m.width, col, 2), cut(m.width, col + 1, 2));
        let (y0, y1) = (cut(m.height, row, 4), cut(m.height, row + 1, 4));
        let x = x0 + (x1 - x0).saturating_sub(s) / 2;
        let y = y0 + (y1 - y0).saturating_sub(s) / 2;
        canvas.fill(x, y, x + s, y + s, 255);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::rasterize;
    use super::super::tests::metrics;
    use super::*;

    fn ink(c: char, m: &DrawMetrics) -> usize {
        rasterize(c, m)
            .expect("built in")
            .coverage
            .iter()
            .filter(|&&v| v == 255)
            .count()
    }

    #[test]
    fn dot_side_follows_the_cell() {
        assert_eq!(dot_side(&DrawMetrics::new(9, 18, 1)), 2); // min(2.25, 2.25)
        assert_eq!(dot_side(&DrawMetrics::new(7, 15, 1)), 2); // min(1.75, 1.875)
        assert_eq!(dot_side(&DrawMetrics::new(3, 6, 1)), 1);
        assert_eq!(dot_side(&DrawMetrics::new(20, 48, 2)), 5);
    }

    #[test]
    fn every_pattern_has_its_dots() {
        for m in metrics() {
            let s = dot_side(&m) as usize;
            assert!(rasterize('\u{2800}', &m).expect("built in").is_blank());
            for bits in 0u32..256 {
                let c = char::from_u32(0x2800 + bits).expect("braille");
                assert_eq!(ink(c, &m), bits.count_ones() as usize * s * s, "{c:?}");
            }
        }
    }

    #[test]
    fn dots_are_in_their_places() {
        for m in metrics() {
            let cv = |c: char| rasterize(c, &m).expect("built in");
            let ink_at = |c: &Canvas, x: u32, y: u32| c.coverage[(y * c.width + x) as usize] == 255;
            let first = |c: &Canvas| {
                (0..c.height)
                    .flat_map(|y| (0..c.width).map(move |x| (x, y)))
                    .find(|&(x, y)| ink_at(c, x, y))
                    .expect("ink")
            };
            // Dot 1 top-left, dot 4 top-right, dot 7 bottom-left, dot 8
            // bottom-right.
            let (x1, y1) = first(&cv('\u{2801}'));
            let (x4, y4) = first(&cv('\u{2808}'));
            let (x7, y7) = first(&cv('\u{2840}'));
            let (x8, y8) = first(&cv('\u{2880}'));
            assert!(x1 < m.width / 2 && y1 < m.height / 4);
            assert!(x4 >= m.width / 2 && y4 == y1);
            assert!(x7 == x1 && y7 >= m.height * 3 / 4 - 1);
            assert!(x8 == x4 && y8 == y7);
        }
    }
}
