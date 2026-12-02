//! The design system (SPEC 12): spacing, radii, borders, state opacities,
//! elevation, type scale, icon sizes and chrome heights, in logical pixels.
//! Every surface reads its measures from here and its colors from
//! [`ResolvedUiTokens`]; `docs/design.md` describes them.

// The surfaces adopt these tokens one by one along SPEC 12's plan.
#![allow(dead_code)]

use crate::config::theme::ResolvedUiTokens;

use super::layout::rgba;
use super::text::UiFont;

/// Spacing in logical pixels (base 4). `SPACE[4]` is 12 px.
pub const SPACE: [f32; 8] = [0.0, 2.0, 4.0, 8.0, 12.0, 16.0, 24.0, 32.0];

pub const RADIUS_SM: f32 = 4.0;
pub const RADIUS_MD: f32 = 6.0;
pub const RADIUS_LG: f32 = 10.0;

/// Pill radius: half the height.
pub fn radius_pill(height: f32) -> f32 {
    height * 0.5
}

pub const BORDER_HAIRLINE: f32 = 1.0;
pub const FOCUS_RING: f32 = 2.0;

/// Opacity of `foreground` mixed over a surface for each state.
pub struct StateAlpha;

impl StateAlpha {
    pub const HOVER: f32 = 0.06;
    pub const PRESSED: f32 = 0.10;
    pub const SELECTED: f32 = 0.14;
    /// Opacity of disabled text.
    pub const DISABLED_TEXT: f32 = 0.38;
}

/// Elevation level over the grid background (level 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elevation {
    /// Level 0: the grid background; nothing is drawn.
    Base,
    /// Level 1 (`surface`): top bar, sidebar, status bar, selected block.
    /// No shadow; the hairline border only separates.
    Raised,
    /// Level 2 (`surface_elevated`): input editor, popups, menus, tooltips,
    /// toasts. Hairline border and a short shadow.
    Floating,
    /// Level 3 (`surface_overlay`): palette, statistics, welcome, settings
    /// dialogs. Hairline border, a long shadow and the scrim behind.
    Overlay,
}

/// Drop shadow, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub blur: f32,
    pub offset_y: f32,
    pub color: [f32; 4],
}

/// Short shadow of level 2, in logical pixels: blur, offset and opacity.
const SHADOW_SHORT: (f32, f32, f32) = (12.0, 4.0, 0.28);
/// Long shadow of level 3.
const SHADOW_LONG: (f32, f32, f32) = (32.0, 12.0, 0.40);
/// Opacity of the scrim behind level 3.
pub const SCRIM_ALPHA: f32 = 0.5;

/// Colors and shadow of one elevation level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ElevationStyle {
    pub surface: [f32; 4],
    pub border: [f32; 4],
    pub shadow: Option<Shadow>,
    pub scrim: Option<[f32; 4]>,
}

/// A step of the type scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypeStyle {
    pub font: UiFont,
    /// Size in logical pixels.
    pub size: f32,
    pub weight: u16,
    /// Line height in logical pixels (a multiple of 4).
    pub line_height: f32,
}

pub const WEIGHT_REGULAR: u16 = 400;
pub const WEIGHT_MEDIUM: u16 = 500;
pub const WEIGHT_SEMIBOLD: u16 = 600;

/// Titles of panels and dialogs.
pub const TITLE: TypeStyle = TypeStyle {
    font: UiFont::Sans,
    size: 15.0,
    weight: WEIGHT_SEMIBOLD,
    line_height: 20.0,
};
/// Rows, options, content.
pub const BODY: TypeStyle = TypeStyle {
    font: UiFont::Sans,
    size: 13.0,
    weight: WEIGHT_REGULAR,
    line_height: 20.0,
};
/// Tabs, buttons, block headers.
pub const LABEL: TypeStyle = TypeStyle {
    font: UiFont::Sans,
    size: 12.0,
    weight: WEIGHT_MEDIUM,
    line_height: 16.0,
};
/// Metadata, shortcuts, status bar.
pub const CAPTION: TypeStyle = TypeStyle {
    font: UiFont::Sans,
    size: 11.0,
    weight: WEIGHT_REGULAR,
    line_height: 16.0,
};
/// Page headings of full-window screens (settings).
pub const HEADING: TypeStyle = TypeStyle {
    font: UiFont::Sans,
    size: 20.0,
    weight: WEIGHT_SEMIBOLD,
    line_height: 28.0,
};
/// Commands, paths, values.
pub const MONO: TypeStyle = TypeStyle {
    font: UiFont::Mono,
    size: 13.0,
    weight: WEIGHT_REGULAR,
    line_height: 20.0,
};

/// Lucide icon sizes: chips and captions, buttons and rows, empty states.
pub const ICON_SM: f32 = 12.0;
pub const ICON_MD: f32 = 16.0;
pub const ICON_LG: f32 = 32.0;

/// Chrome heights.
pub const TITLEBAR_H: f32 = 40.0;
pub const STATUSBAR_H: f32 = 24.0;
pub const ROW_H: f32 = 32.0;
pub const ROW_COMPACT_H: f32 = 28.0;
pub const CONTROL_H: f32 = 28.0;
pub const INPUT_H: f32 = 32.0;

/// Tabs of the title bar: narrowest and widest.
pub const TAB_MIN_W: f32 = 112.0;
pub const TAB_MAX_W: f32 = 200.0;
/// Session row of the sidebar: a [`LABEL`] title and a [`CAPTION`] line
/// with 8 px above and below.
pub const SIDEBAR_ITEM_H: f32 = 48.0;
/// Header of a command block: 8 px, the metadata row (20), 4 px, the
/// command line (20) and 4 px.
pub const BLOCK_HEADER_H: f32 = 56.0;
/// Banner of a block whose output left the scrollback.
pub const BLOCK_BANNER_H: f32 = 24.0;

/// Icon button inside a floating actions capsule (block actions).
pub const ACTION_BUTTON: f32 = 24.0;

/// Active tab / session indicator thickness.
pub const INDICATOR: f32 = 2.0;
/// Background activity dot.
pub const ACTIVITY_DOT: f32 = 6.0;

/// The design system resolved for the active theme and scale; rebuilt when
/// either changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Design {
    /// Effective scale: `ui_scale` × the window's scale factor.
    pub scale: f32,
    pub tokens: ResolvedUiTokens,
}

impl Design {
    pub fn new(scale: f32, tokens: ResolvedUiTokens) -> Self {
        Self { scale, tokens }
    }

    /// `logical` in physical pixels.
    pub fn px(&self, logical: f32) -> f32 {
        logical * self.scale
    }

    /// Colors and shadow of elevation `e`, shadows in physical pixels.
    pub fn elevation(&self, e: Elevation) -> ElevationStyle {
        let t = &self.tokens;
        let shadow = |(blur, offset_y, alpha): (f32, f32, f32)| Shadow {
            blur: self.px(blur),
            offset_y: self.px(offset_y),
            color: rgba(t.shadow, alpha),
        };
        match e {
            Elevation::Base => ElevationStyle {
                surface: [0.0; 4],
                border: [0.0; 4],
                shadow: None,
                scrim: None,
            },
            Elevation::Raised => ElevationStyle {
                surface: rgba(t.surface, 1.0),
                border: rgba(t.border, 1.0),
                shadow: None,
                scrim: None,
            },
            Elevation::Floating => ElevationStyle {
                surface: rgba(t.surface_elevated, 1.0),
                border: rgba(t.border, 1.0),
                shadow: Some(shadow(SHADOW_SHORT)),
                scrim: None,
            },
            Elevation::Overlay => ElevationStyle {
                surface: rgba(t.surface_overlay, 1.0),
                border: rgba(t.border, 1.0),
                shadow: Some(shadow(SHADOW_LONG)),
                scrim: Some(rgba(t.scrim, SCRIM_ALPHA)),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::theme::{Theme, Variant, resolve_ui};

    fn design(scale: f32) -> Design {
        Design::new(scale, resolve_ui(&Theme::base(Variant::Dark)))
    }

    #[test]
    fn spacing_is_on_the_4_px_grid_and_line_heights_on_4() {
        assert!(SPACE[3..].iter().all(|s| s % 4.0 == 0.0));
        assert_eq!(SPACE[4], 12.0);
        for t in [TITLE, BODY, LABEL, CAPTION, MONO, HEADING] {
            assert_eq!(t.line_height % 4.0, 0.0, "{t:?}");
            assert!(t.line_height > t.size, "{t:?}");
        }
        assert_eq!(MONO.font, UiFont::Mono);
        assert_eq!(radius_pill(CONTROL_H), 14.0);
    }

    #[test]
    fn px_scales_logical_pixels() {
        assert_eq!(design(1.5).px(TITLEBAR_H), 60.0);
        assert_eq!(design(1.0).px(SPACE[3]), 8.0);
    }

    #[test]
    fn only_floating_and_overlay_cast_shadows_and_only_overlay_has_a_scrim() {
        let d = design(2.0);
        let t = d.tokens;
        let base = d.elevation(Elevation::Base);
        assert_eq!(base.surface[3], 0.0);
        assert!(base.shadow.is_none() && base.scrim.is_none());
        let raised = d.elevation(Elevation::Raised);
        assert_eq!(raised.surface, rgba(t.surface, 1.0));
        assert!(raised.shadow.is_none() && raised.scrim.is_none());
        let floating = d.elevation(Elevation::Floating);
        assert_eq!(floating.surface, rgba(t.surface_elevated, 1.0));
        assert!(floating.scrim.is_none());
        let overlay = d.elevation(Elevation::Overlay);
        assert_eq!(overlay.surface, rgba(t.surface_overlay, 1.0));
        assert_eq!(overlay.scrim, Some(rgba(t.scrim, SCRIM_ALPHA)));
        let (short, long) = (floating.shadow.unwrap(), overlay.shadow.unwrap());
        assert!(long.blur > short.blur && long.offset_y > short.offset_y);
        // Physical pixels.
        assert_eq!(short.blur, SHADOW_SHORT.0 * 2.0);
    }
}
