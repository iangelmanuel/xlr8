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
    ('\u{2500}'..='\u{257F}').contains(&c)
}

pub fn draw(c: char, m: &DrawMetrics, canvas: &mut Canvas) -> bool {
    if let Some(arms) = arms(c) {
        draw_arms(arms, m, canvas);
    } else if let Some((n, heavy, vertical)) = dashes(c) {
        draw_dashes(n, heavy, vertical, m, canvas);
    } else if let Some((right, down)) = arc(c) {
        draw_arc(right, down, m, canvas);
    } else {
        match c {
            '╱' => diagonal(true, m, canvas),
            '╲' => diagonal(false, m, canvas),
            '╳' => {
                diagonal(true, m, canvas);
                diagonal(false, m, canvas);
            }
            _ => return false,
        }
    }
    true
}

/// Dashed lines: `(dashes, heavy, vertical)`.
fn dashes(c: char) -> Option<(u32, bool, bool)> {
    Some(match c as u32 {
        0x2504..=0x250B => {
            let i = c as u32 - 0x2504;
            (if i < 4 { 3 } else { 4 }, i % 2 == 1, i % 4 >= 2)
        }
        0x254C..=0x254F => {
            let i = c as u32 - 0x254C;
            (2, i % 2 == 1, i >= 2)
        }
        _ => return None,
    })
}

/// `[start, end)` of each of `n` dashes along `len` px. Every dash owns an
/// equal slot (cut at [`super::cut`]) and leaves a gap split around it, so
/// the pattern repeats from cell to cell.
pub fn dash_segments(len: u32, n: u32) -> Vec<(u32, u32)> {
    let gap = (len / (2 * n)).max(1);
    (0..n)
        .map(|k| {
            let a = super::cut(len, k, n);
            let b = super::cut(len, k + 1, n);
            let gap = gap.min((b - a).saturating_sub(1));
            (a + gap / 2, b - (gap - gap / 2))
        })
        .collect()
}

fn draw_dashes(n: u32, heavy: bool, vertical: bool, m: &DrawMetrics, canvas: &mut Canvas) {
    let tw = if heavy { m.heavy } else { m.light };
    if vertical {
        let x = m.width.saturating_sub(tw) / 2;
        for (a, b) in dash_segments(m.height, n) {
            canvas.fill(x, a, x + tw, b, 255);
        }
    } else {
        let y = m.height.saturating_sub(tw) / 2;
        for (a, b) in dash_segments(m.width, n) {
            canvas.fill(a, y, b, y + tw, 255);
        }
    }
}

/// Rounded corners: `(right arm, down arm)`.
fn arc(c: char) -> Option<(bool, bool)> {
    Some(match c {
        '╭' => (true, true),
        '╮' => (false, true),
        '╯' => (false, false),
        '╰' => (true, false),
        _ => return None,
    })
}

/// Rounded corner joining a light horizontal arm (right or left) and a
/// light vertical arm (down or up). The arms are the same bands as `─` and
/// `│`; between them a quarter circle, antialiased. The radius leaves the
/// edge pixels on the straight part so the arms meet their neighbours
/// exactly.
fn draw_arc(right: bool, down: bool, m: &DrawMetrics, canvas: &mut Canvas) {
    let t = m.light as f32;
    let (w, h) = (m.width as f32, m.height as f32);
    // Centre lines of `│` and `─`.
    let xc = (m.width.saturating_sub(m.light) / 2) as f32 + t / 2.0;
    let yc = (m.height.saturating_sub(m.light) / 2) as f32 + t / 2.0;
    let r = (w - 1.0 - xc)
        .min(xc - 1.0)
        .min(h - 1.0 - yc)
        .min(yc - 1.0)
        .max(0.0);
    let sx = if right { 1.0 } else { -1.0 };
    let sy = if down { 1.0 } else { -1.0 };
    let (cx, cy) = (xc + sx * r, yc + sy * r);
    canvas.supersample(|px, py| {
        let a = (px - cx) * sx; // >= 0: beside the horizontal arm
        let b = (py - cy) * sy; // >= 0: beside the vertical arm
        let mut d = f32::INFINITY;
        if a >= 0.0 {
            d = d.min((py - yc).abs());
        }
        if b >= 0.0 {
            d = d.min((px - xc).abs());
        }
        if a < 0.0 && b < 0.0 {
            d = d.min(((px - cx).hypot(py - cy) - r).abs());
        }
        d <= t / 2.0
    });
}

/// Light diagonal between opposite corners: `rising` is `╱`.
pub fn diagonal(rising: bool, m: &DrawMetrics, canvas: &mut Canvas) {
    let (w, h) = (m.width as f32, m.height as f32);
    let half = m.light as f32 / 2.0;
    let len = w.hypot(h);
    canvas.supersample(|px, py| {
        let x = if rising { w - px } else { px };
        (h * x - w * py).abs() / len <= half
    });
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

    /// Arms at the cell edges of plain lines and rounded corners.
    fn edge_arms(c: char) -> Option<Arms> {
        use Weight::{Light as L, None as N};
        arms(c).or(match c {
            '╭' => Some([N, L, L, N]),
            '╮' => Some([N, N, L, L]),
            '╯' => Some([L, N, N, L]),
            '╰' => Some([L, L, N, N]),
            _ => None,
        })
    }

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
            let all: Vec<_> = ('\u{2500}'..='\u{257F}')
                .filter_map(|c| edge_arms(c).map(|a| (c, a, canvas(c, &m))))
                .collect();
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
    fn whole_range_is_built_in() {
        let m = DrawMetrics::new(9, 18, 1);
        for c in '\u{2500}'..='\u{257F}' {
            assert!(!canvas(c, &m).is_blank(), "{c:?}");
        }
    }

    #[test]
    fn dashes_split_the_line_evenly() {
        for len in [7, 9, 17, 24, 48] {
            for n in [2, 3, 4] {
                let segs = dash_segments(len, n);
                assert_eq!(segs.len(), n as usize);
                assert!(segs.iter().all(|&(a, b)| a < b && b <= len), "{segs:?}");
                // Disjoint; in very small cells a slot may be too short for a gap.
                assert!(segs.windows(2).all(|w| w[0].1 <= w[1].0), "{segs:?}");
            }
        }
        // Dashes sit on the band of the solid line.
        for m in metrics() {
            let dash = canvas('┄', &m);
            let solid = canvas('─', &m);
            let x = dash_segments(m.width, 3)[0].0;
            assert_eq!(column(&dash, x), column(&solid, x));
            assert!(dash.coverage.iter().all(|&v| v == 0 || v == 255));
            assert_eq!(column(&canvas('┇', &m), 0), column(&canvas('┃', &m), 0));
        }
    }

    #[test]
    fn arcs_meet_straight_lines_exactly() {
        let col = |c: &Canvas, x: u32| -> Vec<u8> {
            (0..c.height)
                .map(|y| c.coverage[(y * c.width + x) as usize])
                .collect()
        };
        let line = |c: &Canvas, y: u32| -> Vec<u8> {
            c.coverage[(y * c.width) as usize..((y + 1) * c.width) as usize].to_vec()
        };
        for m in metrics().chain([DrawMetrics::new(20, 48, 2)]) {
            let (h, v) = (canvas('─', &m), canvas('│', &m));
            let (w1, h1) = (m.width - 1, m.height - 1);
            assert_eq!(col(&canvas('╭', &m), w1), col(&h, 0), "{m:?}");
            assert_eq!(line(&canvas('╭', &m), h1), line(&v, 0), "{m:?}");
            assert_eq!(col(&canvas('╮', &m), 0), col(&h, w1), "{m:?}");
            assert_eq!(line(&canvas('╯', &m), 0), line(&v, h1), "{m:?}");
            assert_eq!(col(&canvas('╰', &m), w1), col(&h, 0), "{m:?}");
        }
    }

    #[test]
    fn arcs_and_diagonals_mirror() {
        let mirror = |c: &Canvas| -> Vec<u8> {
            c.coverage
                .chunks(c.width as usize)
                .flat_map(|r| r.iter().rev().copied())
                .collect()
        };
        for m in metrics() {
            assert_eq!(mirror(&canvas('╱', &m)), canvas('╲', &m).coverage);
            if (m.width - m.light) % 2 == 0 {
                assert_eq!(mirror(&canvas('╭', &m)), canvas('╮', &m).coverage);
                assert_eq!(mirror(&canvas('╰', &m)), canvas('╯', &m).coverage);
            }
        }
    }

    #[test]
    fn diagonals_reach_their_corners() {
        for m in metrics() {
            let d = canvas('╲', &m);
            assert!(d.coverage[0] > 0);
            assert!(*d.coverage.last().expect("pixels") > 0);
            let x = canvas('╳', &m);
            assert!(x.coverage[(m.width - 1) as usize] > 0);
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
