//! GPU glyph atlas: one `R8Unorm` texture packed with `etagere`.
//!
//! Entries are addressed in whole pixels, so the UVs stay valid when the
//! texture grows (SPEC 02 step 19).

use std::collections::HashMap;

use etagere::{AtlasAllocator, size2};

use super::fonts::{ClusterKey, ClusterRef, GlyphKey};

/// Side of the atlas texture when created.
pub const INITIAL_SIZE: u32 = 1024;

/// Largest atlas side xlr8 ever asks for.
const MAX_SIZE: u32 = 8192;

/// Empty pixels kept between packed glyphs so sampling never bleeds.
const GUTTER: i32 = 1;

/// Where a glyph lives in the atlas and how to place it, in pixels.
///
/// `offset` is the bitmap's left edge relative to the pen position and its
/// top edge above the baseline (swash placement). An entry with zero `size`
/// has no bitmap (spaces) and draws nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AtlasEntry {
    pub uv: [u16; 2],
    pub size: [u16; 2],
    pub offset: [i16; 2],
}

/// Alpha-mask bitmap of one rasterized glyph.
pub struct GlyphBitmap<'a> {
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    /// `width * height` coverage bytes, row-major.
    pub alpha: &'a [u8],
}

#[expect(
    dead_code,
    reason = "size and max_size drive atlas growth in SPEC 02 step 19"
)]
pub struct GlyphAtlas {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    size: u32,
    max_size: u32,
    packer: AtlasAllocator,
    entries: HashMap<GlyphKey, AtlasEntry>,
    /// Composed clusters (base + combining marks), which have no single
    /// [`GlyphKey`].
    clusters: HashMap<ClusterKey, AtlasEntry>,
}

impl GlyphAtlas {
    pub fn new(device: &wgpu::Device) -> Self {
        let max_size = MAX_SIZE.min(device.limits().max_texture_dimension_2d);
        let size = INITIAL_SIZE.min(max_size);
        let texture = create_texture(device, size);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            texture,
            view,
            size,
            max_size,
            packer: AtlasAllocator::new(size2(side(size), side(size))),
            entries: HashMap::new(),
            clusters: HashMap::new(),
        }
    }

    /// Forgets every entry and frees all space. The texture keeps its size
    /// and stale pixels, which nothing references any more.
    pub fn clear(&mut self) {
        self.packer.clear();
        self.entries.clear();
        self.clusters.clear();
    }

    /// Texture view for the glyph pass bind group.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    #[expect(dead_code, reason = "atlas growth, SPEC 02 step 19")]
    /// Current side of the (square) atlas texture.
    pub fn size(&self) -> u32 {
        self.size
    }

    #[expect(dead_code, reason = "atlas growth, SPEC 02 step 19")]
    /// Largest side this atlas may grow to.
    pub fn max_size(&self) -> u32 {
        self.max_size
    }

    pub fn get(&self, key: &GlyphKey) -> Option<AtlasEntry> {
        self.entries.get(key).copied()
    }

    /// Entry of a composed cluster (base + combining marks).
    pub fn get_cluster(&self, key: &dyn ClusterRef) -> Option<AtlasEntry> {
        self.clusters.get(key).copied()
    }

    /// Packs and uploads `bitmap` under `key`. Returns `None` if the atlas is
    /// full; the caller decides whether to grow or reset it.
    pub fn insert(
        &mut self,
        queue: &wgpu::Queue,
        key: GlyphKey,
        bitmap: &GlyphBitmap<'_>,
    ) -> Option<AtlasEntry> {
        let entry = self.pack(queue, bitmap)?;
        self.entries.insert(key, entry);
        Some(entry)
    }

    /// Like [`GlyphAtlas::insert`], for a composed cluster.
    pub fn insert_cluster(
        &mut self,
        queue: &wgpu::Queue,
        key: ClusterKey,
        bitmap: &GlyphBitmap<'_>,
    ) -> Option<AtlasEntry> {
        let entry = self.pack(queue, bitmap)?;
        self.clusters.insert(key, entry);
        Some(entry)
    }

    /// Allocates space for `bitmap` and uploads it. Empty bitmaps take no
    /// space.
    fn pack(&mut self, queue: &wgpu::Queue, bitmap: &GlyphBitmap<'_>) -> Option<AtlasEntry> {
        let offset = [clamp_i16(bitmap.left), clamp_i16(bitmap.top)];
        if bitmap.width == 0 || bitmap.height == 0 {
            return Some(AtlasEntry {
                offset,
                ..AtlasEntry::default()
            });
        }
        let (w, h) = (
            u16::try_from(bitmap.width).ok()?,
            u16::try_from(bitmap.height).ok()?,
        );
        let alloc = self
            .packer
            .allocate(size2(i32::from(w) + GUTTER, i32::from(h) + GUTTER))?;
        let origin = alloc.rectangle.min;
        let (x, y) = (u16::try_from(origin.x).ok()?, u16::try_from(origin.y).ok()?);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: u32::from(x),
                    y: u32::from(y),
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            bitmap.alpha,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bitmap.width),
                rows_per_image: Some(bitmap.height),
            },
            wgpu::Extent3d {
                width: bitmap.width,
                height: bitmap.height,
                depth_or_array_layers: 1,
            },
        );
        Some(AtlasEntry {
            uv: [x, y],
            size: [w, h],
            offset,
        })
    }
}

fn create_texture(device: &wgpu::Device, size: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("xlr8 glyph atlas"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn side(size: u32) -> i32 {
    i32::try_from(size).unwrap_or(i32::MAX)
}

fn clamp_i16(v: i32) -> i16 {
    i16::try_from(v).unwrap_or(if v < 0 { i16::MIN } else { i16::MAX })
}
