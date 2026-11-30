//! Font discovery and cell metrics, on top of `cosmic-text` (fontdb + fallback)
//! and `swash`.

use cosmic_text::fontdb::{Family, Query, Stretch, Style, Weight};
use cosmic_text::{FontSystem, SwashCache};

use super::CellMetrics;

/// Font size in logical pixels; scaled by the window scale factor.
pub const FONT_SIZE: f32 = 15.0;

/// Line height as a multiple of the font size.
const LINE_HEIGHT_FACTOR: f32 = 1.2;

/// Primary font families, in order of preference. When none is installed,
/// fontdb's default monospace family is used (fontconfig's `monospace` on
/// Linux).
#[cfg(windows)]
const PREFERRED_FAMILIES: &[&str] = &["Cascadia Mono", "Consolas"];
#[cfg(target_os = "macos")]
const PREFERRED_FAMILIES: &[&str] = &["Menlo"];
#[cfg(not(any(windows, target_os = "macos")))]
const PREFERRED_FAMILIES: &[&str] = &[];

/// Fonts, glyph rasterizer cache and the resolved primary family.
pub struct FontSet {
    system: FontSystem,
    swash: SwashCache,
    /// Resolved primary family.
    family: String,
    /// `FONT_SIZE * scale`, in physical pixels.
    size_px: f32,
}

/// Face metrics in font units, as read from the primary face.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FaceMetrics {
    units_per_em: f32,
    /// Advance width of `'0'`.
    advance: f32,
    ascent: f32,
    descent: f32,
    /// Baseline to top of the underline (negative: below the baseline).
    underline_offset: f32,
    /// Baseline to top of the strikeout (positive: above the baseline).
    strikeout_offset: f32,
    stroke_size: f32,
}

impl FontSet {
    /// Loads the system fonts and resolves the primary family. Blocking
    /// (font scan); call at startup only.
    pub fn new(scale: f32) -> Self {
        let system = FontSystem::new();
        let db = system.db();
        let fallback = db.family_name(&Family::Monospace).to_owned();
        let family = pick_family(
            |name| {
                db.faces().any(|face| {
                    face.families
                        .iter()
                        .any(|(family, _)| family.eq_ignore_ascii_case(name))
                })
            },
            PREFERRED_FAMILIES,
            fallback,
        );
        log::info!("font: {family}");
        Self {
            system,
            swash: SwashCache::new(),
            family,
            size_px: FONT_SIZE * scale,
        }
    }

    /// Resolved primary family name.
    pub fn family(&self) -> &str {
        &self.family
    }

    /// Font size in physical pixels.
    pub fn size_px(&self) -> f32 {
        self.size_px
    }

    /// Font system and rasterizer cache, borrowed together.
    pub fn parts_mut(&mut self) -> (&mut FontSystem, &mut SwashCache) {
        (&mut self.system, &mut self.swash)
    }

    /// Integer cell metrics of the primary face at the current size.
    pub fn cell_metrics(&mut self) -> CellMetrics {
        let face = self.face_metrics().unwrap_or_else(|| {
            log::warn!("no regular face for {}, using default metrics", self.family);
            DEFAULT_FACE_METRICS
        });
        cell_metrics(face, self.size_px)
    }

    fn face_metrics(&mut self) -> Option<FaceMetrics> {
        let id = self.system.db().query(&Query {
            families: &[Family::Name(&self.family)],
            weight: Weight::NORMAL,
            stretch: Stretch::Normal,
            style: Style::Normal,
        })?;
        let font = self.system.get_font(id)?;
        let swash = font.as_swash();
        let metrics = swash.metrics(&[]);
        let glyph = swash.charmap().map('0');
        let advance = swash.glyph_metrics(&[]).advance_width(glyph);
        (metrics.units_per_em > 0 && advance > 0.0).then_some(FaceMetrics {
            units_per_em: f32::from(metrics.units_per_em),
            advance,
            ascent: metrics.ascent,
            descent: metrics.descent,
            underline_offset: metrics.underline_offset,
            strikeout_offset: metrics.strikeout_offset,
            stroke_size: metrics.stroke_size,
        })
    }
}

/// Metrics used when the primary face cannot be read (per 1000 units/em).
const DEFAULT_FACE_METRICS: FaceMetrics = FaceMetrics {
    units_per_em: 1000.0,
    advance: 600.0,
    ascent: 800.0,
    descent: 200.0,
    underline_offset: -100.0,
    strikeout_offset: 250.0,
    stroke_size: 50.0,
};

/// First preferred family that `installed` reports, else `fallback`.
fn pick_family(installed: impl Fn(&str) -> bool, preferred: &[&str], fallback: String) -> String {
    preferred
        .iter()
        .find(|name| installed(name))
        .map_or(fallback, |name| (*name).to_owned())
}

/// Integer cell metrics, in physical pixels: `width = round(advance of '0')`,
/// `height = round(size_px * 1.2)`, baseline centered vertically. Positions
/// are measured from the top of the cell.
fn cell_metrics(face: FaceMetrics, size_px: f32) -> CellMetrics {
    let scale = size_px / face.units_per_em;
    let width = (face.advance * scale).round().max(1.0);
    let height = (size_px * LINE_HEIGHT_FACTOR).round().max(1.0);
    let ascent = face.ascent * scale;
    let descent = face.descent.abs() * scale;
    let baseline = ((height - (ascent + descent)) / 2.0 + ascent).round();
    let thickness = (face.stroke_size * scale).round().max(1.0);
    let underline_pos = (baseline - face.underline_offset * scale)
        .round()
        .clamp(0.0, height - thickness);
    let strikeout_offset = if face.strikeout_offset > 0.0 {
        face.strikeout_offset * scale
    } else {
        ascent * 0.3
    };
    let strikeout_pos = (baseline - strikeout_offset)
        .round()
        .clamp(0.0, height - thickness);
    CellMetrics {
        width,
        height,
        baseline,
        underline_pos,
        underline_thickness: thickness,
        strikeout_pos,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_are_integers_with_centered_baseline() {
        // 2048 units/em, '0' advance 1200 (≈ Cascadia Mono), 15 px at 100 %.
        let face = FaceMetrics {
            units_per_em: 2048.0,
            advance: 1200.0,
            ascent: 1900.0,
            descent: 480.0,
            underline_offset: -260.0,
            strikeout_offset: 550.0,
            stroke_size: 100.0,
        };
        let cell = cell_metrics(face, 15.0);
        assert_eq!(cell.width, 9.0); // 8.79
        assert_eq!(cell.height, 18.0);
        // ascent 13.92 + descent 3.52 = 17.43 → (18 - 17.43) / 2 + 13.92
        assert_eq!(cell.baseline, 14.0);
        assert_eq!(cell.underline_thickness, 1.0);
        assert_eq!(cell.underline_pos, 16.0); // 14 + 1.9
        assert_eq!(cell.strikeout_pos, 10.0); // 14 - 4.03
        for v in [cell.width, cell.height, cell.baseline, cell.underline_pos] {
            assert_eq!(v, v.round());
        }
    }

    #[test]
    fn metrics_scale_with_size() {
        let cell = cell_metrics(DEFAULT_FACE_METRICS, 22.5);
        assert_eq!(cell.width, 14.0); // 13.5 rounds away from zero
        assert_eq!(cell.height, 27.0);
        assert!(cell.underline_pos + cell.underline_thickness <= cell.height);
    }

    #[test]
    fn underline_stays_inside_cell() {
        let face = FaceMetrics {
            underline_offset: -900.0,
            ..DEFAULT_FACE_METRICS
        };
        let cell = cell_metrics(face, 15.0);
        assert_eq!(cell.underline_pos, cell.height - cell.underline_thickness);
    }

    #[test]
    fn family_prefers_first_installed() {
        let installed = |name: &str| name == "Consolas";
        assert_eq!(
            pick_family(installed, &["Cascadia Mono", "Consolas"], "mono".into()),
            "Consolas"
        );
        assert_eq!(
            pick_family(|_| false, &["Cascadia Mono"], "mono".into()),
            "mono"
        );
        assert_eq!(pick_family(|_| true, &[], "mono".into()), "mono");
    }
}
