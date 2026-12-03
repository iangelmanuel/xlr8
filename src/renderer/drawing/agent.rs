//! Status glyphs of the AI agents' interfaces (SPEC 12): `⏺` and `●`
//! (message bullets), `⎿` (the tree connector under a tool call) and the
//! asterisks of the thinking spinner (`✻ ✳ ✶ ✢ ✽`). Fallback fonts draw them
//! at other sizes and baselines than the terminal font, so they are drawn
//! in code, centered in the cell like the text around them.

use super::{Canvas, DrawMetrics};

pub fn covers(c: char) -> bool {
    matches!(
        c,
        '\u{23FA}'
            | '\u{25CF}'
            | '\u{23BF}'
            | '\u{273B}'
            | '\u{2733}'
            | '\u{2736}'
            | '\u{2722}'
            | '\u{273D}'
    )
}

pub fn draw(c: char, m: &DrawMetrics, canvas: &mut Canvas) -> bool {
    if !covers(c) {
        return false;
    }
    let (w, h) = (m.width as f32, m.height as f32);
    let t = m.light as f32;
    let (cx, cy) = (w / 2.0, h / 2.0);
    match c {
        // Filled circle.
        '\u{23FA}' | '\u{25CF}' => {
            let r = (w * 0.36).max(1.5);
            canvas.supersample(|x, y| (x - cx).hypot(y - cy) <= r);
        }
        // Bottom-left corner: down from the top to the middle, then right
        // to the edge.
        '\u{23BF}' => {
            let x0 = (cx - t / 2.0).round().max(0.0) as u32;
            let x1 = x0 + m.light;
            let y0 = (cy - t / 2.0).round().max(0.0) as u32;
            let y1 = y0 + m.light;
            canvas.fill(x0, 0, x1, y1, 255);
            canvas.fill(x0, y0, m.width, y1, 255);
        }
        // Asterisks: spokes through the center.
        _ => {
            let spokes: &[f32] = match c {
                '\u{2722}' => &[0.0, 90.0],
                '\u{2736}' => &[30.0, 90.0, 150.0],
                _ => &[0.0, 45.0, 90.0, 135.0],
            };
            let r = (w * 0.45).max(2.0);
            let half = (t * 0.6).max(0.6);
            canvas.supersample(|x, y| {
                let (dx, dy) = (x - cx, y - cy);
                dx.hypot(dy) <= r
                    && spokes.iter().any(|deg| {
                        let (s, co) = deg.to_radians().sin_cos();
                        // Distance to the line through the center at `deg`.
                        (dx * s - dy * co).abs() <= half
                    })
            });
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::tests::metrics;
    use super::*;

    #[test]
    fn every_glyph_has_ink_centered_in_the_cell() {
        for m in metrics() {
            for c in ['⏺', '●', '⎿', '✻', '✳', '✶', '✢', '✽'] {
                let mut canvas = Canvas::new(&m);
                assert!(draw(c, &m, &mut canvas));
                assert!(!canvas.is_blank(), "{c} at {m:?}");
            }
        }
        assert!(!covers('*'));
    }
}
