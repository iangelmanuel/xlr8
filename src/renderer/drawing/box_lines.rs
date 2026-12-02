//! Box drawing U+2500–257F built from a table of arms: for each character,
//! the weight of its up, right, down and left arm.
//!
//! Every arm of a given weight sits at the same position at the cell edge
//! for every character of one cell size, so arms of neighbouring cells meet
//! pixel for pixel. Horizontal arms are drawn first; vertical arms are drawn
//! with the same code on the transposed canvas.

use super::{Canvas, DrawMetrics};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    None,
    Light,
    Heavy,
    Double,
}

/// Arms as `[up, right, down, left]`.
pub type Arms = [Weight; 4];

/// Arms of U+2500–257F as `up right down left`: `.` none, `l` light,
/// `h` heavy, `d` double. Empty: not a plain line (dashes, arcs, diagonals).
#[rustfmt::skip]
const TABLE: [&str; 128] = [
    // 2500
    ".l.l", ".h.h", "l.l.", "h.h.", "", "", "", "",
    "", "", "", "", ".ll.", ".hl.", ".lh.", ".hh.",
    // 2510
    "..ll", "..lh", "..hl", "..hh", "ll..", "lh..", "hl..", "hh..",
    "l..l", "l..h", "h..l", "h..h", "lll.", "lhl.", "hll.", "llh.",
    // 2520
    "hlh.", "hhl.", "lhh.", "hhh.", "l.ll", "l.lh", "h.ll", "l.hl",
    "h.hl", "h.lh", "l.hh", "h.hh", ".lll", ".llh", ".hll", ".hlh",
    // 2530
    ".lhl", ".lhh", ".hhl", ".hhh", "ll.l", "ll.h", "lh.l", "lh.h",
    "hl.l", "hl.h", "hh.l", "hh.h", "llll", "lllh", "lhll", "lhlh",
    // 2540
    "hlll", "llhl", "hlhl", "hllh", "hhll", "llhh", "lhhl", "hhlh",
    "lhhh", "hlhh", "hhhl", "hhhh", "", "", "", "",
    // 2550
    ".d.d", "d.d.", ".dl.", ".ld.", ".dd.", "..ld", "..dl", "..dd",
    "ld..", "dl..", "dd..", "l..d", "d..l", "d..d", "ldl.", "dld.",
    // 2560
    "ddd.", "l.ld", "d.dl", "d.dd", ".dld", ".ldl", ".ddd", "ld.d",
    "dl.l", "dd.d", "ldld", "dldl", "dddd", "", "", "",
    // 2570
    "", "", "", "", "...l", "l...", ".l..", "..l.",
    "...h", "h...", ".h..", "..h.", ".h.l", "l.h.", ".l.h", "h.l.",
];

/// Arms of `c`, if it is a plain line character.
pub fn arms(c: char) -> Option<Arms> {
    let i = (c as u32).checked_sub(0x2500)?;
    let spec = TABLE.get(i as usize)?.as_bytes();
    if spec.len() != 4 {
        return None;
    }
    let mut arms = [Weight::None; 4];
    for (arm, b) in arms.iter_mut().zip(spec) {
        *arm = match b {
            b'l' => Weight::Light,
            b'h' => Weight::Heavy,
            b'd' => Weight::Double,
            _ => Weight::None,
        };
    }
    Some(arms)
}

pub fn covers(c: char) -> bool {
    arms(c).is_some()
}

pub fn draw(c: char, m: &DrawMetrics, canvas: &mut Canvas) -> bool {
    let Some(arms) = arms(c) else {
        return false;
    };
    draw_arms(arms, m, canvas);
    true
}

/// Whether the cell is big enough for double lines; otherwise they fall back
/// to a centered heavy line.
pub fn doubles_fit(m: &DrawMetrics) -> bool {
    m.width >= 5 * m.light && m.height >= 5 * m.light
}

/// Draws the arms `[up, right, down, left]` into `canvas`.
pub fn draw_arms(arms: Arms, m: &DrawMetrics, canvas: &mut Canvas) {
    let arms = if doubles_fit(m) {
        arms
    } else {
        arms.map(|w| {
            if w == Weight::Double {
                Weight::Heavy
            } else {
                w
            }
        })
    };
    let [up, right, down, left] = arms;
    horizontal(canvas, m.light, left, right, up, down);
    // Vertical arms: the same rules on the transposed cell, where up/down
    // become left/right and left/right become up/down.
    let mut t = Canvas {
        width: canvas.height,
        height: canvas.width,
        coverage: vec![0; canvas.coverage.len()],
    };
    horizontal(&mut t, m.light, up, down, left, right);
    let (w, h) = (canvas.width as usize, canvas.height as usize);
    for y in 0..h {
        for x in 0..w {
            let v = t.coverage[x * h + y];
            let px = &mut canvas.coverage[y * w + x];
            *px = (*px).max(v);
        }
    }
}

/// Draws the left and right arms, joined to the perpendicular strokes `up`
/// and `down` (which this pass does not draw).
fn horizontal(canvas: &mut Canvas, t: u32, left: Weight, right: Weight, up: Weight, down: Weight) {
    let (w, h) = (canvas.width, canvas.height);
    let thick = |weight: Weight| if weight == Weight::Heavy { 2 * t } else { t };
    let row0 = |tw: u32| h.saturating_sub(tw) / 2;
    let col0 = |tw: u32| w.saturating_sub(tw) / 2;
    // Double lines: two light lines with a light gap between.
    let xd = w.saturating_sub(3 * t) / 2;
    let yd = h.saturating_sub(3 * t) / 2;
    let ud = up == Weight::Double;
    let dd = down == Weight::Double;
    // Widest single/heavy perpendicular stroke.
    let tv = [up, down]
        .into_iter()
        .filter(|&a| matches!(a, Weight::Light | Weight::Heavy))
        .map(thick)
        .max();

    if right != Weight::None {
        if right == Weight::Double {
            // Lines nearest to `up` (top) and `down` (bottom).
            for (y, near, far) in [(yd, ud, dd), (yd + 2 * t, dd, ud)] {
                let start = if near {
                    xd + 2 * t
                } else if left == Weight::Double {
                    0
                } else if far {
                    xd
                } else if let Some(tv) = tv {
                    col0(tv)
                } else {
                    xd
                };
                canvas.fill(start, y, w, y + t, 255);
            }
        } else {
            let tw = thick(right);
            let start = if ud && dd {
                // Crosses a continuous double line: stop at its right line,
                // or bridge the gap when the left arm continues.
                if left != Weight::None {
                    xd + t
                } else {
                    xd + 2 * t
                }
            } else if ud || dd {
                xd
            } else if let Some(tv) = tv {
                col0(tv)
            } else {
                col0(tw)
            };
            let y = row0(tw);
            canvas.fill(start, y, w, y + tw, 255);
        }
    }

    if left != Weight::None {
        if left == Weight::Double {
            for (y, near, far) in [(yd, ud, dd), (yd + 2 * t, dd, ud)] {
                let end = if near {
                    xd + t
                } else if right == Weight::Double {
                    w
                } else if far {
                    xd + 3 * t
                } else if let Some(tv) = tv {
                    col0(tv) + tv
                } else {
                    xd + 3 * t
                };
                canvas.fill(0, y, end, y + t, 255);
            }
        } else {
            let tw = thick(left);
            let end = if ud && dd {
                if right != Weight::None {
                    xd + 2 * t
                } else {
                    xd + t
                }
            } else if ud || dd {
                xd + 3 * t
            } else if let Some(tv) = tv {
                col0(tv) + tv
            } else {
                col0(tw) + tw
            };
            let y = row0(tw);
            canvas.fill(0, y, end, y + tw, 255);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::metrics;
    use super::super::{DrawMetrics, rasterize};
    use super::*;

    const UP: usize = 0;
    const RIGHT: usize = 1;
    const DOWN: usize = 2;
    const LEFT: usize = 3;

    fn line_chars() -> impl Iterator<Item = (char, Arms)> {
        ('\u{2500}'..='\u{257F}').filter_map(|c| arms(c).map(|a| (c, a)))
    }

    fn canvas(c: char, m: &DrawMetrics) -> Canvas {
        rasterize(c, m).expect("built in")
    }

    fn column(c: &Canvas, x: u32) -> Vec<bool> {
        (0..c.height)
            .map(|y| c.coverage[(y * c.width + x) as usize] > 0)
            .collect()
    }

    fn row(c: &Canvas, y: u32) -> Vec<bool> {
        (0..c.width)
            .map(|x| c.coverage[(y * c.width + x) as usize] > 0)
            .collect()
    }

    #[test]
    fn table_covers_the_plain_lines() {
        let count = line_chars().count();
        // 128 minus 8 + 4 dashes, 4 arcs and 3 diagonals.
        assert_eq!(count, 128 - 12 - 7);
        assert!(arms('\u{2504}').is_none());
        assert!(arms('\u{256D}').is_none());
        assert_eq!(
            arms('┼'),
            Some([Weight::Light, Weight::Light, Weight::Light, Weight::Light])
        );
        assert_eq!(
            arms('╒'),
            Some([Weight::None, Weight::Double, Weight::Light, Weight::None])
        );
    }

    #[test]
    fn lines_are_solid_pixels() {
        for m in metrics() {
            for (c, _) in line_chars() {
                assert!(
                    canvas(c, &m).coverage.iter().all(|&v| v == 0 || v == 255),
                    "{c:?}"
                );
            }
        }
    }

    #[test]
    fn seams_match_between_neighbours() {
        let mut light = metrics().collect::<Vec<_>>();
        light.extend([DrawMetrics::new(20, 48, 2), DrawMetrics::new(4, 9, 1)]);
        for m in light {
            let all: Vec<_> = line_chars().map(|(c, a)| (c, a, canvas(c, &m))).collect();
            for (a, arms_a, ca) in &all {
                let (a, arms_a) = (*a, *arms_a);
                for (b, arms_b, cb) in &all {
                    if arms_a[RIGHT] != Weight::None && arms_a[RIGHT] == arms_b[LEFT] {
                        assert_eq!(
                            column(ca, m.width - 1),
                            column(cb, 0),
                            "{a:?}|{b:?} at {m:?}"
                        );
                    }
                    if arms_a[DOWN] != Weight::None && arms_a[DOWN] == arms_b[UP] {
                        assert_eq!(
                            row(ca, m.height - 1),
                            row(cb, 0),
                            "{a:?} over {b:?} at {m:?}"
                        );
                    }
                }
                // No ink at an edge without an arm there.
                if arms_a[RIGHT] == Weight::None {
                    assert!(!column(ca, m.width - 1).contains(&true), "{a:?}");
                }
                if arms_a[UP] == Weight::None {
                    assert!(!row(ca, 0).contains(&true), "{a:?}");
                }
            }
        }
    }

    #[test]
    fn vertical_line_reaches_top_and_bottom() {
        // 15 px font, line heights 1.0 and 1.3.
        for h in [15, 20] {
            let m = DrawMetrics::new(9, h, 1);
            for c in ['│', '█'] {
                let cv = canvas(c, &m);
                assert!(row(&cv, 0).contains(&true), "{c:?}");
                assert!(row(&cv, h - 1).contains(&true), "{c:?}");
            }
        }
    }

    #[test]
    fn weights_have_their_thickness() {
        let m = DrawMetrics::new(10, 24, 2);
        let ink = |c: char| column(&canvas(c, &m), 0).iter().filter(|&&v| v).count();
        assert_eq!(ink('─'), 2);
        assert_eq!(ink('━'), 4);
        assert_eq!(ink('═'), 4); // two light lines
    }

    #[test]
    fn corners_mirror_when_centered() {
        // Lines center at (w - t) / 2 (integer): the bitmaps mirror when
        // that is exact (approved deviation, see the spec).
        let mirror = |c: &Canvas| -> Vec<u8> {
            c.coverage
                .chunks(c.width as usize)
                .flat_map(|r| r.iter().rev().copied())
                .collect()
        };
        for m in metrics() {
            let pairs: &[(char, char)] = if (m.width - m.light) % 2 == 0 {
                &[('┌', '┐'), ('└', '┘'), ('├', '┤')]
            } else {
                &[('┏', '┓'), ('┗', '┛')]
            };
            for &(a, b) in pairs {
                assert_eq!(mirror(&canvas(a, &m)), canvas(b, &m).coverage, "{a:?}");
            }
        }
    }

    #[test]
    fn doubles_fall_back_to_heavy_in_tiny_cells() {
        let m = DrawMetrics::new(4, 9, 1);
        assert!(!doubles_fit(&m));
        assert_eq!(canvas('═', &m), canvas('━', &m));
        assert_eq!(canvas('╬', &m), canvas('╋', &m));
    }

    #[test]
    fn double_corner_has_two_strokes() {
        // ╔ at 10×24, light 1: lines at x 3 and 5, y 10 and 12.
        let m = DrawMetrics::new(10, 24, 1);
        let c = canvas('╔', &m);
        assert_eq!(
            row(&c, 10),
            [
                false, false, false, true, true, true, true, true, true, true
            ]
        );
        assert_eq!(
            row(&c, 12),
            [
                false, false, false, true, false, true, true, true, true, true
            ]
        );
        assert!(row(&c, 11)[3]);
        assert!(!row(&c, 11)[4]);
    }
}
