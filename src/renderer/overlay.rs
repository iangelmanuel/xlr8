//! Overlay drawn on top of the grid with its own instance buffers, so it
//! never damages grid lines: the overlay row (search bar, paste warning),
//! the scrollbar indicator and the bell flash.

use bytemuck::Zeroable;

use super::fonts::FontStyle;
use super::grid::{
    BgInstance, DecoInstance, DecoKind, GlyphInstance, GlyphSource, GridLayout, ViewportInsets,
    glyph_instance,
};
use super::palette::Palette;

/// Text color of the overlay row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarStyle {
    Normal,
    /// Invalid input (a bad regex): red text.
    Error,
}

/// One row of text drawn over the last row of the viewport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayBar {
    pub text: String,
    pub style: BarStyle,
}

/// Instances of the overlay row: one background quad spanning the row and
/// a glyph per column (empty slots are discarded by the shader).
pub struct BarInstances {
    pub row: usize,
    pub bg: BgInstance,
    pub glyphs: Vec<GlyphInstance>,
}

/// Builds the overlay row for `bar` on viewport row `row` of a grid `cols`
/// wide. One character per cell; text past the last column is cut.
pub fn bar_instances(
    bar: &OverlayBar,
    cols: usize,
    row: usize,
    layout: GridLayout,
    glyphs: &mut impl GlyphSource,
    palette: &Palette,
) -> BarInstances {
    let color = match bar.style {
        BarStyle::Normal => palette.bar_fg,
        BarStyle::Error => palette.bar_error_fg,
    };
    let mut instances = vec![GlyphInstance::zeroed(); cols];
    let mut cluster = String::new();
    for (col, c) in bar.text.chars().take(cols).enumerate() {
        if c == ' ' || c.is_control() {
            continue;
        }
        cluster.clear();
        cluster.push(c);
        let Some(entry) = glyphs.glyph(&cluster, FontStyle::new(false, false)) else {
            continue;
        };
        if entry.size[0] == 0 || entry.size[1] == 0 {
            continue;
        }
        instances[col] = glyph_instance(entry, col, row, layout, color);
    }
    let to_u16 = |value: usize| u16::try_from(value).unwrap_or(u16::MAX);
    BarInstances {
        row,
        bg: BgInstance {
            cell: [0, to_u16(row)],
            span: to_u16(cols),
            _pad: 0,
            color: palette.bar_bg,
        },
        glyphs: instances,
    }
}

/// Deco instances the overlay buffer holds.
pub const MAX_DECO: usize = 4;

#[derive(Debug, Default)]
pub struct Overlay {
    /// Visual bell flash over the whole window.
    bell: bool,
    /// Overlay row, if shown.
    bar: Option<OverlayBar>,
}

impl Overlay {
    pub fn set_bar(&mut self, bar: Option<OverlayBar>) {
        self.bar = bar;
    }

    pub fn bar(&self) -> Option<&OverlayBar> {
        self.bar.as_ref()
    }

    pub fn set_bell(&mut self, on: bool) {
        self.bell = on;
    }

    /// Deco instances to draw this frame, for a `width_px`x`height_px`
    /// surface, in the colors of `palette`, bounded by `insets`.
    pub fn deco(
        &self,
        width_px: f32,
        height_px: f32,
        insets: ViewportInsets,
        palette: &Palette,
    ) -> Vec<DecoInstance> {
        // `Vec::new` does not allocate: frames without overlay cost nothing.
        let mut out = Vec::new();
        if self.bell {
            let w = (width_px - insets.left - insets.right).max(0.0);
            let h = (height_px - insets.top - insets.bottom).max(0.0);
            out.push(DecoInstance {
                rect: [insets.left, insets.top, w, h],
                color: palette.bell_flash,
                kind: DecoKind::Solid as u32,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bell_covers_the_window_on_top() {
        let mut overlay = Overlay::default();
        assert!(
            overlay
                .deco(800.0, 600.0, ViewportInsets::default(), &Palette::default())
                .is_empty()
        );
        overlay.set_bell(true);
        let deco = overlay.deco(
            800.0,
            600.0,
            ViewportInsets {
                left: 240.0,
                top: 34.0,
                bottom: 26.0,
                right: 0.0,
            },
            &Palette::default(),
        );
        assert_eq!(deco.len(), 1);
        assert_eq!(deco[0].rect, [240.0, 34.0, 560.0, 540.0]);
        assert_eq!(deco[0].color, Palette::default().bell_flash);
    }

    struct OneGlyph;

    impl GlyphSource for OneGlyph {
        fn glyph(
            &mut self,
            cluster: &str,
            _style: FontStyle,
        ) -> Option<super::super::atlas::AtlasEntry> {
            let c = cluster.chars().next()?;
            Some(super::super::atlas::AtlasEntry {
                uv: [c as u16, 0],
                size: [5, 7],
                offset: [1, 7],
                builtin: false,
            })
        }
    }

    const LAYOUT: GridLayout = GridLayout {
        cell: super::super::CellMetrics {
            width: 10.0,
            height: 20.0,
            baseline: 15.0,
            underline_pos: 18.0,
            underline_thickness: 1.0,
            strikeout_pos: 10.0,
        },
        origin: [0.0, 0.0],
    };

    #[test]
    fn bar_spans_the_row_with_one_glyph_per_char() {
        let bar = OverlayBar {
            text: "Find: ab".into(),
            style: BarStyle::Normal,
        };
        let inst = bar_instances(&bar, 6, 9, LAYOUT, &mut OneGlyph, &Palette::default());
        assert_eq!(inst.bg.cell, [0, 9]);
        assert_eq!(inst.bg.span, 6);
        assert_eq!(inst.bg.color, Palette::default().bar_bg);
        assert_eq!(inst.glyphs.len(), 6);
        assert_eq!(inst.glyphs[0].uv, ['F' as u16, 0]);
        assert_eq!(inst.glyphs[0].color, Palette::default().bar_fg);
        // The space after ':' is empty; text past column 6 is cut.
        assert_eq!(inst.glyphs[5].size, [0, 0]);
        // Glyphs sit on row 9: baseline 9 * 20 + 15, 7 px above it.
        assert_eq!(inst.glyphs[0].pos, [1.0, 188.0]);
    }

    #[test]
    fn error_bar_is_red() {
        let bar = OverlayBar {
            text: "x".into(),
            style: BarStyle::Error,
        };
        let inst = bar_instances(&bar, 4, 0, LAYOUT, &mut OneGlyph, &Palette::default());
        assert_eq!(inst.glyphs[0].color, Palette::default().bar_error_fg);
    }
}
