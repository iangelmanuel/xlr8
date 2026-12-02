//! WCAG 2.x contrast between two sRGB colors (SPEC 12). The bundled themes'
//! interface text is checked against it (AA: at least 4.5:1).

use super::theme::Rgb;

/// WCAG 2.x relative luminance of `c`, in `0.0..=1.0`.
pub fn relative_luminance(c: Rgb) -> f32 {
    let channel = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(c.0) + 0.7152 * channel(c.1) + 0.0722 * channel(c.2)
}

/// `(L1 + 0.05) / (L2 + 0.05)`, with `L1` the lighter color: from 1 (same
/// luminance) to 21 (black and white).
pub fn contrast_ratio(a: Rgb, b: Rgb) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_and_white_is_21_and_a_color_with_itself_is_1() {
        let white = Rgb(0xff, 0xff, 0xff);
        let black = Rgb(0, 0, 0);
        assert!((contrast_ratio(white, black) - 21.0).abs() < 1e-4);
        assert!((contrast_ratio(black, white) - 21.0).abs() < 1e-4);
        for c in [white, black, Rgb(0x12, 0x34, 0x56), Rgb(0x80, 0x80, 0x80)] {
            assert!((contrast_ratio(c, c) - 1.0).abs() < 1e-6, "{c}");
        }
    }

    #[test]
    fn luminance_matches_known_values() {
        assert_eq!(relative_luminance(Rgb(0, 0, 0)), 0.0);
        assert!((relative_luminance(Rgb(0xff, 0xff, 0xff)) - 1.0).abs() < 1e-6);
        // Mid gray #777777 is the classic 4.48:1 against white.
        let gray = contrast_ratio(Rgb(0x77, 0x77, 0x77), Rgb(0xff, 0xff, 0xff));
        assert!((gray - 4.48).abs() < 0.01, "{gray}");
        // Pure green is much lighter than pure blue.
        assert!(relative_luminance(Rgb(0, 0xff, 0)) > relative_luminance(Rgb(0, 0, 0xff)));
    }
}
