//! Fixed color palette: ANSI 16 (GitHub Dark), the xterm 256-color table
//! and truecolor, plus the dim, inverse and hidden attributes.
//!
//! Colors are sRGB `u8` values with alpha 255; the surface is non-sRGB, so
//! they go to the GPU unchanged.

use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor};

/// Default foreground `#c9d1d9`.
pub const FOREGROUND: [u8; 3] = [0xc9, 0xd1, 0xd9];

/// Default background `#0d1117`.
pub const BACKGROUND: [u8; 3] = [0x0d, 0x11, 0x17];

/// Scrollbar thumb: `#8b949e` at 50 % alpha (sRGB, straight alpha).
pub const SCROLLBAR: [u8; 4] = [0x8b, 0x94, 0x9e, 0x80];

/// Selection background (`#264f78`); the foreground is unchanged.
pub const SELECTION_BG: [u8; 4] = [0x26, 0x4f, 0x78, 0xff];

/// Search matches in the viewport and the selected match.
pub const MATCH_BG: [u8; 4] = [0x9e, 0x6a, 0x03, 0xff];
pub const MATCH_FG: [u8; 4] = [0xff, 0xff, 0xff, 0xff];
pub const CURRENT_MATCH_BG: [u8; 4] = [0xf0, 0x88, 0x3e, 0xff];
pub const CURRENT_MATCH_FG: [u8; 4] = [0x0d, 0x11, 0x17, 0xff];

/// Overlay row (search bar, paste warning).
pub const BAR_BG: [u8; 4] = [0x16, 0x1b, 0x22, 0xff];
pub const BAR_FG: [u8; 4] = [0xc9, 0xd1, 0xd9, 0xff];
pub const BAR_ERROR_FG: [u8; 4] = [0xf8, 0x51, 0x49, 0xff];

/// Visual bell flash: white at 10 % alpha over the whole window.
pub const BELL_FLASH: [u8; 4] = [0xff, 0xff, 0xff, 0x1a];

/// Brightness factor applied by the dim attribute (SGR 2).
const DIM_FACTOR: f32 = 0.66;

/// ANSI 16-color palette (GitHub Dark), indexed 0..=15.
const ANSI_16: [[u8; 3]; 16] = [
    [0x48, 0x4f, 0x58], // black
    [0xff, 0x7b, 0x72], // red
    [0x3f, 0xb9, 0x50], // green
    [0xd2, 0x99, 0x22], // yellow
    [0x58, 0xa6, 0xff], // blue
    [0xbc, 0x8c, 0xff], // magenta
    [0x39, 0xc5, 0xcf], // cyan
    [0xb1, 0xba, 0xc4], // white
    [0x6e, 0x76, 0x81], // bright black
    [0xff, 0xa1, 0x98], // bright red
    [0x56, 0xd3, 0x64], // bright green
    [0xe3, 0xb3, 0x41], // bright yellow
    [0x79, 0xc0, 0xff], // bright blue
    [0xd2, 0xa8, 0xff], // bright magenta
    [0x56, 0xd4, 0xdd], // bright cyan
    [0xff, 0xff, 0xff], // bright white
];

/// Channel levels of the 6×6×6 color cube (indices 16..=231).
const CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

/// Color of the 256-color table entry `i`: ANSI 16, then the 6×6×6 cube,
/// then 24 grays from 8 to 238.
pub fn indexed(i: u8) -> [u8; 3] {
    match i {
        0..=15 => ANSI_16[usize::from(i)],
        16..=231 => {
            let i = usize::from(i - 16);
            [
                CUBE_LEVELS[i / 36],
                CUBE_LEVELS[(i / 6) % 6],
                CUBE_LEVELS[i % 6],
            ]
        }
        232..=255 => {
            let gray = 8 + (i - 232) * 10;
            [gray, gray, gray]
        }
    }
}

/// Foreground color of `cell`, after dim, inverse and hidden.
///
/// `_colors` holds the OSC 4/10/11 overrides of the terminal; they are not
/// applied yet (SPEC 04), only the fixed palette is used.
pub fn resolve_fg(cell: &Cell, _colors: &Colors) -> [u8; 4] {
    let mut fg = color(cell.fg);
    if cell.flags.contains(Flags::DIM) {
        fg = dim(fg);
    }
    let bg = color(cell.bg);
    let (fg, bg) = if cell.flags.contains(Flags::INVERSE) {
        (bg, fg)
    } else {
        (fg, bg)
    };
    let rgb = if cell.flags.contains(Flags::HIDDEN) {
        bg
    } else {
        fg
    };
    opaque(rgb)
}

/// Background color of `cell`, after inverse.
///
/// `_colors` is unused for now; see [`resolve_fg`].
pub fn resolve_bg(cell: &Cell, _colors: &Colors) -> [u8; 4] {
    let rgb = if cell.flags.contains(Flags::INVERSE) {
        let fg = color(cell.fg);
        if cell.flags.contains(Flags::DIM) {
            dim(fg)
        } else {
            fg
        }
    } else {
        color(cell.bg)
    };
    opaque(rgb)
}

/// Underline color of `cell`: the SGR 58 color if set (dimmed with the
/// text), else the resolved foreground. Strikethrough always uses the
/// foreground.
///
/// `_colors` is unused for now; see [`resolve_fg`].
pub fn resolve_underline(cell: &Cell, colors: &Colors) -> [u8; 4] {
    match cell.underline_color() {
        Some(underline) => {
            let rgb = color(underline);
            opaque(if cell.flags.contains(Flags::DIM) {
                dim(rgb)
            } else {
                rgb
            })
        }
        None => resolve_fg(cell, colors),
    }
}

/// Resolves a terminal color against the fixed palette.
fn color(color: Color) -> [u8; 3] {
    match color {
        Color::Spec(rgb) => [rgb.r, rgb.g, rgb.b],
        Color::Indexed(i) => indexed(i),
        Color::Named(named) => named_color(named),
    }
}

fn named_color(named: NamedColor) -> [u8; 3] {
    match named {
        NamedColor::Foreground | NamedColor::BrightForeground | NamedColor::Cursor => FOREGROUND,
        NamedColor::Background => BACKGROUND,
        NamedColor::DimForeground => dim(FOREGROUND),
        NamedColor::DimBlack => dim(ANSI_16[0]),
        NamedColor::DimRed => dim(ANSI_16[1]),
        NamedColor::DimGreen => dim(ANSI_16[2]),
        NamedColor::DimYellow => dim(ANSI_16[3]),
        NamedColor::DimBlue => dim(ANSI_16[4]),
        NamedColor::DimMagenta => dim(ANSI_16[5]),
        NamedColor::DimCyan => dim(ANSI_16[6]),
        NamedColor::DimWhite => dim(ANSI_16[7]),
        // The remaining variants are the 16 ANSI colors (discriminants 0..=15).
        other => ANSI_16[(other as usize) & 0x0f],
    }
}

fn dim(rgb: [u8; 3]) -> [u8; 3] {
    rgb.map(|c| (f32::from(c) * DIM_FACTOR).round() as u8)
}

fn opaque([r, g, b]: [u8; 3]) -> [u8; 4] {
    [r, g, b, 0xff]
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::vte::ansi::Rgb;

    fn cell(fg: Color, bg: Color, flags: Flags) -> Cell {
        Cell {
            fg,
            bg,
            flags,
            ..Cell::default()
        }
    }

    #[test]
    fn indexed_covers_cube_and_grays() {
        assert_eq!(indexed(1), ANSI_16[1]);
        assert_eq!(indexed(16), [0, 0, 0]);
        assert_eq!(indexed(231), [255, 255, 255]);
        assert_eq!(indexed(196), [255, 0, 0]);
        assert_eq!(indexed(232), [8, 8, 8]);
        assert_eq!(indexed(255), [238, 238, 238]);
    }

    #[test]
    fn named_colors_map_to_palette() {
        let colors = Colors::default();
        let red = cell(
            Color::Named(NamedColor::BrightRed),
            Color::Named(NamedColor::Background),
            Flags::empty(),
        );
        assert_eq!(resolve_fg(&red, &colors), opaque(ANSI_16[9]));
        assert_eq!(resolve_bg(&red, &colors), opaque(BACKGROUND));
    }

    #[test]
    fn truecolor_is_passed_through() {
        let colors = Colors::default();
        let c = cell(
            Color::Spec(Rgb { r: 1, g: 2, b: 3 }),
            Color::Spec(Rgb { r: 4, g: 5, b: 6 }),
            Flags::empty(),
        );
        assert_eq!(resolve_fg(&c, &colors), [1, 2, 3, 255]);
        assert_eq!(resolve_bg(&c, &colors), [4, 5, 6, 255]);
    }

    #[test]
    fn dim_darkens_foreground_only() {
        let colors = Colors::default();
        let c = cell(
            Color::Spec(Rgb {
                r: 200,
                g: 100,
                b: 0,
            }),
            Color::Spec(Rgb {
                r: 10,
                g: 10,
                b: 10,
            }),
            Flags::DIM,
        );
        assert_eq!(resolve_fg(&c, &colors), [132, 66, 0, 255]);
        assert_eq!(resolve_bg(&c, &colors), [10, 10, 10, 255]);
    }

    #[test]
    fn inverse_swaps_foreground_and_background() {
        let colors = Colors::default();
        let c = cell(
            Color::Named(NamedColor::Foreground),
            Color::Named(NamedColor::Background),
            Flags::INVERSE,
        );
        assert_eq!(resolve_fg(&c, &colors), opaque(BACKGROUND));
        assert_eq!(resolve_bg(&c, &colors), opaque(FOREGROUND));
    }

    #[test]
    fn underline_color_defaults_to_foreground() {
        let colors = Colors::default();
        let mut c = cell(Color::Indexed(2), Color::Indexed(0), Flags::UNDERLINE);
        assert_eq!(resolve_underline(&c, &colors), opaque(ANSI_16[2]));
        c.set_underline_color(Some(Color::Spec(Rgb { r: 255, g: 0, b: 0 })));
        assert_eq!(resolve_underline(&c, &colors), [255, 0, 0, 255]);
    }

    #[test]
    fn hidden_uses_background_as_foreground() {
        let colors = Colors::default();
        let c = cell(Color::Indexed(2), Color::Indexed(4), Flags::HIDDEN);
        assert_eq!(resolve_fg(&c, &colors), opaque(ANSI_16[4]));
        assert_eq!(resolve_bg(&c, &colors), opaque(ANSI_16[4]));
    }
}
