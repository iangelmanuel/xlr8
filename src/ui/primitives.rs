//! GPU UI primitives: instanced SDF rounded rectangles and free-positioned
//! glyphs sharing the terminal's glyph atlas.

use std::ops::Range;

use bytemuck::{Pod, Zeroable};

/// One SDF rounded rectangle with optional border, drop shadow, and clip rect.
/// All coordinates and radii are in physical pixels.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, PartialEq)]
pub struct RectInstance {
    /// Top-left corner in physical pixels.
    pub pos: [f32; 2],
    /// Width and height in physical pixels.
    pub size: [f32; 2],
    /// Fill color (normalized sRGB RGBA).
    pub color: [f32; 4],
    /// Border color (normalized sRGB RGBA).
    pub border_color: [f32; 4],
    /// Clip rectangle `[x, y, w, h]` in physical pixels (`w <= 0` or `h <= 0`
    /// disables clipping).
    pub clip: [f32; 4],
    /// Corner radii `[top-left, top-right, bottom-right, bottom-left]`, in
    /// physical pixels.
    pub radius: [f32; 4],
    /// Border thickness in physical pixels.
    pub border_width: f32,
    /// Soft shadow blur radius in physical pixels (`0.0` disables blur).
    pub shadow_blur: f32,
    /// Shadow offset `[dx, dy]` in physical pixels.
    pub shadow_offset: [f32; 2],
    /// Shadow color (normalized sRGB RGBA).
    pub shadow_color: [f32; 4],
}

impl RectInstance {
    // `border_width`, `shadow_blur` and `shadow_offset` are packed into a
    // single `Float32x4` attribute at location 6 (`stroke_shadow`).
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
        0 => Float32x2,
        1 => Float32x2,
        2 => Float32x4,
        3 => Float32x4,
        4 => Float32x4,
        5 => Float32x4,
        6 => Float32x4,
        7 => Float32x4,
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }

    /// Solid axis-aligned rectangle without radius, border, shadow or clip.
    #[allow(dead_code)] // Used by chrome bars and widgets in subsequent steps.
    pub fn solid(pos: [f32; 2], size: [f32; 2], color: [f32; 4]) -> Self {
        Self {
            pos,
            size,
            color,
            border_color: [0.0; 4],
            clip: [0.0; 4],
            radius: [0.0; 4],
            border_width: 0.0,
            shadow_blur: 0.0,
            shadow_offset: [0.0; 2],
            shadow_color: [0.0; 4],
        }
    }
}

/// One free-positioned UI glyph sampling the shared `R8Unorm` glyph atlas.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, PartialEq)]
pub struct UiGlyphInstance {
    /// Top-left corner in physical pixels.
    pub pos: [f32; 2],
    /// Width and height in physical pixels.
    pub size: [f32; 2],
    /// Atlas texel coordinates (top-left).
    pub uv_min: [f32; 2],
    /// Atlas texel coordinates (bottom-right).
    pub uv_max: [f32; 2],
    /// Glyph tint color (normalized sRGB RGBA).
    pub color: [f32; 4],
    /// Clip rectangle `[x, y, w, h]` in physical pixels (`w <= 0` or `h <= 0`
    /// disables clipping).
    pub clip: [f32; 4],
}

impl UiGlyphInstance {
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
        0 => Float32x2,
        1 => Float32x2,
        2 => Float32x2,
        3 => Float32x2,
        4 => Float32x4,
        5 => Float32x4,
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// One z-ordered layer in [`UiDrawList`]: its rects are drawn before its
/// glyphs, and later layers paint over earlier ones (e.g. chrome → toasts →
/// tooltips).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiLayer {
    pub rects: Range<u32>,
    pub glyphs: Range<u32>,
}

/// Primitives emitted for one UI frame, uploaded in two flat vertex buffers
/// and drawn layer by layer.
#[derive(Debug, Default)]
pub struct UiDrawList {
    pub rects: Vec<RectInstance>,
    pub glyphs: Vec<UiGlyphInstance>,
    layers: Vec<UiLayer>,
    layer_rect_start: u32,
    layer_glyph_start: u32,
}

impl UiDrawList {
    #[allow(dead_code)] // Used when App reuses a UiDrawList across frames.
    pub fn clear(&mut self) {
        self.rects.clear();
        self.glyphs.clear();
        self.layers.clear();
        self.layer_rect_start = 0;
        self.layer_glyph_start = 0;
    }

    #[allow(dead_code)] // Used by chrome bars, toasts and tooltips.
    pub fn push_rect(&mut self, rect: RectInstance) {
        self.rects.push(rect);
    }

    #[allow(dead_code)] // Used by UI text and icons.
    pub fn push_glyph(&mut self, glyph: UiGlyphInstance) {
        self.glyphs.push(glyph);
    }

    /// Closes the current z-layer so subsequent rects draw on top of the
    /// glyphs emitted so far.
    #[allow(dead_code)] // Used when separating chrome, toasts and tooltips.
    pub fn finish_layer(&mut self) {
        let rect_end = u32::try_from(self.rects.len()).unwrap_or(u32::MAX);
        let glyph_end = u32::try_from(self.glyphs.len()).unwrap_or(u32::MAX);
        if rect_end > self.layer_rect_start || glyph_end > self.layer_glyph_start {
            self.layers.push(UiLayer {
                rects: self.layer_rect_start..rect_end,
                glyphs: self.layer_glyph_start..glyph_end,
            });
            self.layer_rect_start = rect_end;
            self.layer_glyph_start = glyph_end;
        }
    }

    /// Finalizes any trailing primitives and returns the layers in draw order.
    pub fn layers(&mut self) -> &[UiLayer] {
        self.finish_layer();
        &self.layers
    }

    pub fn is_empty(&self) -> bool {
        self.rects.is_empty() && self.glyphs.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_instance_layout_matches_pod_size() {
        assert_eq!(std::mem::size_of::<RectInstance>(), 112);
        let layout = RectInstance::layout();
        assert_eq!(layout.array_stride, 112);
        assert_eq!(layout.attributes.len(), 8);
        assert_eq!(layout.attributes[0].offset, 0);
        assert_eq!(layout.attributes[1].offset, 8);
        assert_eq!(layout.attributes[2].offset, 16);
        assert_eq!(layout.attributes[3].offset, 32);
        assert_eq!(layout.attributes[4].offset, 48);
        assert_eq!(layout.attributes[5].offset, 64);
        assert_eq!(layout.attributes[6].offset, 80);
        assert_eq!(layout.attributes[7].offset, 96);
    }

    #[test]
    fn ui_glyph_instance_layout_matches_pod_size() {
        assert_eq!(std::mem::size_of::<UiGlyphInstance>(), 64);
        let layout = UiGlyphInstance::layout();
        assert_eq!(layout.array_stride, 64);
        assert_eq!(layout.attributes.len(), 6);
        assert_eq!(layout.attributes[0].offset, 0);
        assert_eq!(layout.attributes[1].offset, 8);
        assert_eq!(layout.attributes[2].offset, 16);
        assert_eq!(layout.attributes[3].offset, 24);
        assert_eq!(layout.attributes[4].offset, 32);
        assert_eq!(layout.attributes[5].offset, 48);
    }

    #[test]
    fn draw_list_splits_z_layers() {
        let mut list = UiDrawList::default();
        assert!(list.is_empty());

        list.push_rect(RectInstance::solid([0.0, 0.0], [100.0, 30.0], [1.0; 4]));
        list.push_glyph(UiGlyphInstance::zeroed());
        list.finish_layer();

        list.push_rect(RectInstance::solid([10.0, 10.0], [50.0, 20.0], [0.5; 4]));
        list.push_glyph(UiGlyphInstance::zeroed());
        list.push_glyph(UiGlyphInstance::zeroed());

        let layers = list.layers();
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].rects, 0..1);
        assert_eq!(layers[0].glyphs, 0..1);
        assert_eq!(layers[1].rects, 1..2);
        assert_eq!(layers[1].glyphs, 1..3);

        list.clear();
        assert!(list.is_empty());
        assert!(list.layers().is_empty());
    }
}
