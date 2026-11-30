//! Font discovery and cell metrics, on top of `cosmic-text` (fontdb + fallback)
//! and `swash`.

use std::borrow::{Borrow, Cow};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use cosmic_text::fontdb::{self, Family, Query, Stretch, Style, Weight};
use cosmic_text::{
    Attrs, Buffer, CacheKey, CacheKeyFlags, FontSystem, Metrics, Shaping, SwashCache, SwashContent,
};
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::{Angle, Format, Transform};

use super::CellMetrics;
use super::atlas::{AtlasEntry, GlyphAtlas, GlyphBitmap};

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
    /// Fallback cache: which font and glyph draw each cluster (`None` when no
    /// installed font has it).
    lookup: HashMap<ClusterKey, Option<GlyphKey>>,
    /// swash scaler state for synthetic bold, which `SwashCache` cannot do.
    scale_ctx: ScaleContext,
}

/// Weights at or above this count as bold when checking a matched face.
const BOLD_WEIGHT: u16 = 600;

/// Skew of synthetic italic, matching cosmic-text's `FAKE_ITALIC`.
const SYNTHETIC_ITALIC_DEGREES: f32 = 14.0;

/// Synthetic bold stroke growth, as a fraction of the font size.
const EMBOLDEN_FACTOR: f32 = 0.04;

/// Synthetic bold strength in pixels for `size_px` (0.6 px at 15 px).
fn embolden_strength(size_px: f32) -> f32 {
    (size_px * EMBOLDEN_FACTOR).max(0.5)
}

#[derive(Debug, Hash, Eq, PartialEq, Clone, Copy)]
pub enum FontStyle {
    Regular,
    Bold,
    Italic,
    BoldItalic,
}

impl FontStyle {
    /// Style for SGR bold (1) and italic (3).
    pub fn new(bold: bool, italic: bool) -> Self {
        match (bold, italic) {
            (false, false) => Self::Regular,
            (true, false) => Self::Bold,
            (false, true) => Self::Italic,
            (true, true) => Self::BoldItalic,
        }
    }

    fn is_bold(self) -> bool {
        matches!(self, Self::Bold | Self::BoldItalic)
    }

    fn is_italic(self) -> bool {
        matches!(self, Self::Italic | Self::BoldItalic)
    }
}

/// Text of one grid cell (base character + zero-width characters) in one
/// style.
#[derive(Debug, Hash, Eq, PartialEq, Clone)]
pub struct ClusterKey {
    text: Box<str>,
    style: FontStyle,
}

/// One rasterized glyph: font face, glyph, style and size.
#[derive(Debug, Hash, Eq, PartialEq, Clone, Copy)]
pub struct GlyphKey {
    font_id: fontdb::ID,
    glyph_id: u16,
    style: FontStyle,
    /// Synthetic bold or italic is applied (the face lacks the real one).
    synthetic: bool,
    /// `size_px.to_bits()`.
    size_bits: u32,
}

/// Borrowed form of [`ClusterKey`], so the fallback cache can be queried
/// with a `&str` without allocating.
trait ClusterRef {
    fn text(&self) -> &str;
    fn style(&self) -> FontStyle;
}

impl ClusterRef for ClusterKey {
    fn text(&self) -> &str {
        &self.text
    }

    fn style(&self) -> FontStyle {
        self.style
    }
}

impl ClusterRef for (&str, FontStyle) {
    fn text(&self) -> &str {
        self.0
    }

    fn style(&self) -> FontStyle {
        self.1
    }
}

impl<'a> Borrow<dyn ClusterRef + 'a> for ClusterKey {
    fn borrow(&self) -> &(dyn ClusterRef + 'a) {
        self
    }
}

// Hashes the same fields in the same order as the derived `Hash` of
// `ClusterKey` (`text`, then `style`), as `Borrow` requires.
impl Hash for dyn ClusterRef + '_ {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.text().hash(state);
        self.style().hash(state);
    }
}

impl PartialEq for dyn ClusterRef + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.text() == other.text() && self.style() == other.style()
    }
}

impl Eq for dyn ClusterRef + '_ {}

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
            lookup: HashMap::new(),
            scale_ctx: ScaleContext::new(),
        }
    }

    /// Atlas entry for `cluster` in `style`, rasterizing and uploading it on
    /// first use. `None` if no font has the glyph or the atlas is full.
    pub fn glyph(
        &mut self,
        atlas: &mut GlyphAtlas,
        queue: &wgpu::Queue,
        cluster: &str,
        style: FontStyle,
    ) -> Option<AtlasEntry> {
        let query: &dyn ClusterRef = &(cluster, style);
        let key = match self.lookup.get(query) {
            Some(key) => (*key)?,
            None => {
                let key = self.resolve(cluster, style);
                if key.is_none() {
                    log::debug!("no font has a glyph for {cluster:?}");
                }
                self.lookup.insert(
                    ClusterKey {
                        text: cluster.into(),
                        style,
                    },
                    key,
                );
                key?
            }
        };
        if let Some(entry) = atlas.get(&key) {
            return Some(entry);
        }
        let entry = self.rasterize(atlas, queue, key);
        if entry.is_none() {
            log::warn!("glyph atlas full, {cluster:?} not drawn");
        }
        entry
    }

    /// Picks the font and glyph for `cluster` with cosmic-text's fallback.
    fn resolve(&mut self, cluster: &str, style: FontStyle) -> Option<GlyphKey> {
        let attrs = Attrs::new()
            .family(Family::Name(&self.family))
            .weight(if style.is_bold() {
                Weight::BOLD
            } else {
                Weight::NORMAL
            })
            .style(if style.is_italic() {
                Style::Italic
            } else {
                Style::Normal
            });
        let mut buffer = Buffer::new_empty(Metrics::new(self.size_px, self.size_px));
        buffer.set_text(&mut self.system, cluster, &attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.system, false);
        let glyph = buffer
            .layout_runs()
            .flat_map(|run| run.glyphs.iter())
            .next()
            .filter(|glyph| glyph.glyph_id != 0)?;
        let (fake_bold, fake_italic) = self.synthetic(glyph.font_id, style);
        Some(GlyphKey {
            font_id: glyph.font_id,
            glyph_id: glyph.glyph_id,
            style,
            synthetic: fake_bold || fake_italic,
            size_bits: self.size_px.to_bits(),
        })
    }

    /// Whether `style` needs synthetic bold / italic on face `font_id`.
    fn synthetic(&self, font_id: fontdb::ID, style: FontStyle) -> (bool, bool) {
        let Some(face) = self.system.db().face(font_id) else {
            return (false, false);
        };
        (
            style.is_bold() && face.weight.0 < BOLD_WEIGHT,
            style.is_italic() && face.style == Style::Normal,
        )
    }

    fn rasterize(
        &mut self,
        atlas: &mut GlyphAtlas,
        queue: &wgpu::Queue,
        key: GlyphKey,
    ) -> Option<AtlasEntry> {
        let (fake_bold, fake_italic) = self.synthetic(key.font_id, key.style);
        let image = if fake_bold {
            // SwashCache can skew but not embolden: render with swash directly.
            let font = self.system.get_font(key.font_id)?;
            let mut scaler = self
                .scale_ctx
                .builder(font.as_swash())
                .size(self.size_px)
                .hint(true)
                .build();
            Render::new(&[
                Source::ColorOutline(0),
                Source::ColorBitmap(StrikeWith::BestFit),
                Source::Outline,
            ])
            .format(Format::Alpha)
            .embolden(embolden_strength(self.size_px))
            .transform(fake_italic.then(|| {
                Transform::skew(
                    Angle::from_degrees(SYNTHETIC_ITALIC_DEGREES),
                    Angle::from_degrees(0.0),
                )
            }))
            .render(&mut scaler, key.glyph_id)?
        } else {
            let flags = if fake_italic {
                CacheKeyFlags::FAKE_ITALIC
            } else {
                CacheKeyFlags::empty()
            };
            let (cache_key, _, _) =
                CacheKey::new(key.font_id, key.glyph_id, self.size_px, (0.0, 0.0), flags);
            self.swash.get_image_uncached(&mut self.system, cache_key)?
        };
        let alpha = alpha_mask(image.content, &image.data);
        atlas.insert(
            queue,
            key,
            &GlyphBitmap {
                width: image.placement.width,
                height: image.placement.height,
                left: image.placement.left,
                top: image.placement.top,
                alpha: &alpha,
            },
        )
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

/// Coverage bytes of a swash image. Color bitmaps (emoji) keep only their
/// alpha channel, so they draw as a mask tinted with the foreground color.
fn alpha_mask(content: SwashContent, data: &[u8]) -> Cow<'_, [u8]> {
    match content {
        SwashContent::Mask => Cow::Borrowed(data),
        SwashContent::Color => Cow::Owned(data.chunks_exact(4).map(|px| px[3]).collect()),
        // RGB coverage: keep the strongest channel.
        SwashContent::SubpixelMask => Cow::Owned(
            data.chunks_exact(4)
                .map(|px| px[0].max(px[1]).max(px[2]))
                .collect(),
        ),
    }
}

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
    fn cluster_lookup_by_str_matches_owned_key() {
        let mut lookup: HashMap<ClusterKey, u32> = HashMap::new();
        lookup.insert(
            ClusterKey {
                text: "e\u{301}".into(),
                style: FontStyle::Bold,
            },
            7,
        );
        let hit: &dyn ClusterRef = &("e\u{301}", FontStyle::Bold);
        let other_style: &dyn ClusterRef = &("e\u{301}", FontStyle::Regular);
        let other_text: &dyn ClusterRef = &("e", FontStyle::Bold);
        assert_eq!(lookup.get(hit), Some(&7));
        assert_eq!(lookup.get(other_style), None);
        assert_eq!(lookup.get(other_text), None);
    }

    #[test]
    fn glyph_key_distinguishes_style_and_size() {
        let key = GlyphKey {
            font_id: fontdb::ID::dummy(),
            glyph_id: 42,
            style: FontStyle::Regular,
            synthetic: false,
            size_bits: 15.0f32.to_bits(),
        };
        let mut set = std::collections::HashSet::new();
        set.insert(key);
        assert!(set.contains(&key));
        assert!(!set.contains(&GlyphKey {
            style: FontStyle::Italic,
            synthetic: true,
            ..key
        }));
        assert!(!set.contains(&GlyphKey {
            size_bits: 22.5f32.to_bits(),
            ..key
        }));
        assert!(!set.contains(&GlyphKey {
            glyph_id: 43,
            ..key
        }));
    }

    #[test]
    fn color_bitmaps_keep_alpha_only() {
        let rgba = [10, 20, 30, 40, 50, 60, 70, 80];
        assert_eq!(&*alpha_mask(SwashContent::Color, &rgba), &[40, 80]);
        assert_eq!(&*alpha_mask(SwashContent::Mask, &[1, 2, 3]), &[1, 2, 3]);
        assert_eq!(
            &*alpha_mask(SwashContent::SubpixelMask, &[1, 9, 3, 0]),
            &[9]
        );
    }

    #[test]
    fn style_from_bold_and_italic() {
        assert_eq!(FontStyle::new(false, false), FontStyle::Regular);
        assert_eq!(FontStyle::new(true, false), FontStyle::Bold);
        assert_eq!(FontStyle::new(false, true), FontStyle::Italic);
        assert_eq!(FontStyle::new(true, true), FontStyle::BoldItalic);
        assert!(FontStyle::BoldItalic.is_bold() && FontStyle::BoldItalic.is_italic());
    }

    #[test]
    fn embolden_scales_with_size() {
        assert!((embolden_strength(15.0) - 0.6).abs() < 1e-6);
        assert!((embolden_strength(22.5) - 0.9).abs() < 1e-6);
        assert_eq!(embolden_strength(5.0), 0.5);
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
