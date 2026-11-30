//! GPU renderer: wgpu surface, device and queue, and the instanced cell
//! passes that draw the terminal grid.

mod atlas;
mod fonts;
mod grid;
mod palette;

use std::error::Error;
use std::sync::Arc;

use alacritty_terminal::Term;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::CursorShape;
use bytemuck::{Pod, Zeroable};
use winit::dpi::PhysicalSize;
use winit::window::Window;

use self::atlas::{AtlasEntry, GlyphAtlas};
use self::fonts::{FontSet, FontStyle};
use self::grid::{GlyphInstance, GlyphSource, GridInstances, GridLayout};

/// Background color `#0d1117` as sRGB components.
const BACKGROUND_SRGB: [f64; 3] = [
    0x0d as f64 / 255.0,
    0x11 as f64 / 255.0,
    0x17 as f64 / 255.0,
];

/// Glyph pass shader.
const GLYPH_SHADER: &str = include_str!("shaders/glyph.wgsl");

/// Cursor color (same as the default foreground) as sRGB components.
const CURSOR_SRGB: [f64; 3] = [
    0xc9 as f64 / 255.0,
    0xd1 as f64 / 255.0,
    0xd9 as f64 / 255.0,
];

/// Solid-color rectangle shader used for the block cursor.
const RECT_SHADER: &str = r"
struct Rect {
    bounds: vec4<f32>, // x0, y0, x1, y1 in clip space
    color: vec4<f32>,
};
@group(0) @binding(0) var<uniform> rect: Rect;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = select(rect.bounds.x, rect.bounds.z, (i & 1u) == 1u);
    let y = select(rect.bounds.y, rect.bounds.w, (i & 2u) == 2u);
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return rect.color;
}
";

/// Inner padding on all four sides, in logical pixels.
pub const PADDING: f32 = 4.0;

/// Environment variable that forces a present mode: `mailbox`, `fifo` or
/// `immediate`.
const PRESENT_MODE_ENV: &str = "XLR8_PRESENT_MODE";

/// Outcome of a render attempt that the caller must react to.
#[derive(Debug, PartialEq, Eq)]
pub enum RenderError {
    /// The GPU ran out of memory; the app cannot continue.
    OutOfMemory,
}

/// Cell size and in-cell positions, in physical pixels. All values are
/// whole numbers; positions are measured from the top of the cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellMetrics {
    pub width: f32,
    pub height: f32,
    pub baseline: f32,
    pub underline_pos: f32,
    pub underline_thickness: f32,
    pub strikeout_pos: f32,
}

/// Uniforms shared by the cell passes.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Globals {
    /// Surface size in physical pixels.
    screen: [f32; 2],
    _pad: [f32; 2],
}

/// Render pipelines of the cell passes, with their bind groups and uniforms.
struct Pipelines {
    globals: wgpu::Buffer,
    glyph: wgpu::RenderPipeline,
    glyph_bind_group: wgpu::BindGroup,
}

/// [`GlyphSource`] backed by the real fonts and the GPU atlas.
struct AtlasGlyphs<'a> {
    fonts: &'a mut FontSet,
    atlas: &'a mut GlyphAtlas,
    queue: &'a wgpu::Queue,
}

impl GlyphSource for AtlasGlyphs<'_> {
    fn glyph(&mut self, cluster: &str, style: FontStyle) -> Option<AtlasEntry> {
        self.fonts.glyph(self.atlas, self.queue, cluster, style)
    }
}

/// Cursor position in grid cells, relative to the top-left of the viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CursorCell {
    col: usize,
    row: usize,
    /// 2 for wide characters, 1 otherwise.
    width: usize,
}

/// Pipeline that draws one solid rectangle (the block cursor).
struct RectPipeline {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    color: [f32; 4],
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    clear_color: wgpu::Color,
    fonts: FontSet,
    atlas: GlyphAtlas,
    grid: GridInstances,
    pipelines: Pipelines,
    cell: CellMetrics,
    /// Window scale factor.
    scale: f32,
    cursor_rect: RectPipeline,
    cursor: Option<CursorCell>,
}

impl Renderer {
    /// Creates the surface for `window` and the GPU device. Blocks until the
    /// adapter and device are ready (startup only).
    pub fn new(window: Arc<Window>) -> Result<Self, Box<dyn Error>> {
        let size = window.inner_size();
        let scale = window.scale_factor() as f32;
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance.create_surface(window)?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
        }))?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("xlr8 device"),
                ..Default::default()
            }))?;

        let caps = surface.get_capabilities(&adapter);
        let format =
            choose_format(&caps.formats).ok_or("surface reports no supported texture formats")?;
        let requested = std::env::var(PRESENT_MODE_ENV).ok();
        let (present_mode, warning) =
            choose_present_mode(&caps.present_modes, requested.as_deref());
        if let Some(warning) = warning {
            log::warn!("{warning}");
        }
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode,
            desired_maximum_frame_latency: 1,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: Vec::new(),
        };
        surface.configure(&device, &config);
        log::info!(
            "renderer ready: {} ({:?}), format {format:?}, present mode {present_mode:?}",
            adapter.get_info().name,
            adapter.get_info().backend
        );

        let mut fonts = FontSet::new(scale);
        let cell = fonts.cell_metrics();
        log::info!(
            "cell size: {}x{} px, baseline {}",
            cell.width,
            cell.height,
            cell.baseline
        );
        let atlas = GlyphAtlas::new(&device);
        let pipelines = Pipelines::new(&device, format, &atlas);
        let cursor_rect = RectPipeline::new(&device, format);

        Ok(Self {
            surface,
            device,
            queue,
            clear_color: wgpu_color(BACKGROUND_SRGB, format.is_srgb()),
            cursor_rect,
            config,
            fonts,
            atlas,
            grid: GridInstances::new(),
            pipelines,
            cell,
            cursor: None,
            scale,
        })
    }

    /// Size of one terminal cell, in physical pixels.
    pub fn cell(&self) -> CellMetrics {
        self.cell
    }

    /// Inner padding in physical pixels: [`PADDING`] scaled and rounded to
    /// whole pixels so the grid stays pixel-aligned.
    pub fn padding(&self) -> f32 {
        padding_px(self.scale)
    }

    /// Reconfigures the surface for the new window size. Zero sizes
    /// (minimized window) are ignored.
    pub fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
    }

    /// Rebuilds the cell instances from the visible grid of `term`. Call with
    /// the terminal locked, then release the lock before [`Renderer::render`].
    pub fn update_grid<T: EventListener>(&mut self, term: &Term<T>) {
        self.cursor = cursor_cell(term);
        let layout = GridLayout {
            cell: self.cell,
            padding: padding_px(self.scale),
        };
        let mut glyphs = AtlasGlyphs {
            fonts: &mut self.fonts,
            atlas: &mut self.atlas,
            queue: &self.queue,
        };
        let cursor = self.cursor.map(|cursor| (cursor.col, cursor.row));
        self.grid.rebuild(term, &mut glyphs, layout, cursor);
    }

    /// Draws one frame.
    pub fn render(&mut self) -> Result<(), RenderError> {
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            Err(wgpu::SurfaceError::OutOfMemory) => return Err(RenderError::OutOfMemory),
            Err(err) => {
                log::warn!("skipping frame: {err}");
                return Ok(());
            }
        };

        self.grid.upload(&self.device, &self.queue);
        let globals = Globals {
            screen: [self.config.width as f32, self.config.height as f32],
            _pad: [0.0; 2],
        };
        self.queue
            .write_buffer(&self.pipelines.globals, 0, bytemuck::bytes_of(&globals));

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("xlr8 frame"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("xlr8 main pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.clear_color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if let Some(cursor) = self.cursor {
                let bounds = cursor_bounds(
                    cursor,
                    self.cell,
                    padding_px(self.scale),
                    self.config.width as f32,
                    self.config.height as f32,
                );
                self.cursor_rect.draw(&self.queue, &mut pass, bounds);
            }
            if let Some(buf) = self.grid.glyph_buffer() {
                let instances = u32::try_from(self.grid.len()).unwrap_or(u32::MAX);
                pass.set_pipeline(&self.pipelines.glyph);
                pass.set_bind_group(0, &self.pipelines.glyph_bind_group, &[]);
                pass.set_vertex_buffer(0, buf.slice(..));
                pass.draw(0..4, 0..instances);
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        Ok(())
    }
}

impl Pipelines {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, atlas: &GlyphAtlas) -> Self {
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("xlr8 globals"),
            size: std::mem::size_of::<Globals>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let glyph_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("xlr8 glyph layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("xlr8 glyph shader"),
            source: wgpu::ShaderSource::Wgsl(GLYPH_SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("xlr8 glyph pipeline layout"),
            bind_group_layouts: &[&glyph_layout],
            push_constant_ranges: &[],
        });
        let glyph = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("xlr8 glyph pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[GlyphInstance::layout()],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        let glyph_bind_group = glyph_bind_group(device, &glyph_layout, &globals, atlas);
        Self {
            globals,
            glyph,
            glyph_bind_group,
        }
    }
}

/// Bind group of the glyph pass; rebuilt whenever the atlas texture changes.
fn glyph_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    atlas: &GlyphAtlas,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("xlr8 glyph bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(atlas.view()),
            },
        ],
    })
}

/// Surface format: a non-sRGB 8-bit format if available, so text blends in
/// gamma space like native rasterizers. Falls back to the first format.
fn choose_format(formats: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    use wgpu::TextureFormat::{Bgra8Unorm, Rgba8Unorm};
    formats
        .iter()
        .copied()
        .find(|f| matches!(f, Bgra8Unorm | Rgba8Unorm))
        .or_else(|| formats.iter().copied().find(|f| !f.is_srgb()))
        .or_else(|| formats.first().copied())
}

/// Picks the present mode: `Mailbox` if supported, else `Fifo`. `requested`
/// (the value of `XLR8_PRESENT_MODE`) forces `mailbox`, `fifo` or
/// `immediate`; an unknown or unsupported value is ignored and returned as a
/// warning message.
fn choose_present_mode(
    supported: &[wgpu::PresentMode],
    requested: Option<&str>,
) -> (wgpu::PresentMode, Option<String>) {
    use wgpu::PresentMode::{Fifo, Immediate, Mailbox};
    let default = if supported.contains(&Mailbox) {
        Mailbox
    } else {
        Fifo
    };
    let Some(requested) = requested.map(str::trim).filter(|r| !r.is_empty()) else {
        return (default, None);
    };
    let forced = match requested.to_ascii_lowercase().as_str() {
        "mailbox" => Some(Mailbox),
        "fifo" => Some(Fifo),
        "immediate" => Some(Immediate),
        _ => None,
    };
    match forced {
        Some(mode) if supported.contains(&mode) => (mode, None),
        Some(mode) => (
            default,
            Some(format!(
                "{PRESENT_MODE_ENV}={requested}: {mode:?} is not supported, using {default:?}"
            )),
        ),
        None => (
            default,
            Some(format!(
                "{PRESENT_MODE_ENV}={requested}: unknown value (expected mailbox, fifo or immediate), using {default:?}"
            )),
        ),
    }
}

/// Visible cursor cell, or `None` if the cursor is hidden or scrolled out.
fn cursor_cell<T: EventListener>(term: &Term<T>) -> Option<CursorCell> {
    let content = term.renderable_content();
    if content.cursor.shape == CursorShape::Hidden {
        return None;
    }
    let point = content.cursor.point;
    let row = usize::try_from(point.line.0 + content.display_offset as i32).ok()?;
    if row >= term.screen_lines() {
        return None;
    }
    let wide = term.grid()[point].flags.contains(Flags::WIDE_CHAR);
    Some(CursorCell {
        col: point.column.0,
        row,
        width: if wide { 2 } else { 1 },
    })
}

/// [`PADDING`] in physical pixels for `scale`, rounded to whole pixels.
fn padding_px(scale: f32) -> f32 {
    (PADDING * scale).round()
}

/// Cursor rectangle in clip space (`[x0, y0, x1, y1]`, y up) for a surface
/// of `width`×`height` physical pixels with `padding` px around the grid.
fn cursor_bounds(
    cursor: CursorCell,
    cell: CellMetrics,
    padding: f32,
    width: f32,
    height: f32,
) -> [f32; 4] {
    let left = padding + cursor.col as f32 * cell.width;
    let top = padding + cursor.row as f32 * cell.height;
    let right = left + cursor.width as f32 * cell.width;
    let bottom = top + cell.height;
    let to_x = |px: f32| px / width * 2.0 - 1.0;
    let to_y = |px: f32| 1.0 - px / height * 2.0;
    [to_x(left), to_y(top), to_x(right), to_y(bottom)]
}

impl RectPipeline {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("xlr8 rect shader"),
            source: wgpu::ShaderSource::Wgsl(RECT_SHADER.into()),
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("xlr8 rect uniform"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("xlr8 rect layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("xlr8 rect bind group"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("xlr8 rect pipeline layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("xlr8 rect pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        let c = wgpu_color(CURSOR_SRGB, format.is_srgb());
        Self {
            pipeline,
            uniform,
            bind_group,
            color: [c.r as f32, c.g as f32, c.b as f32, 1.0],
        }
    }

    /// Draws a rectangle with `bounds` in clip space.
    fn draw(&self, queue: &wgpu::Queue, pass: &mut wgpu::RenderPass<'_>, bounds: [f32; 4]) {
        let mut data = [0u8; 32];
        for (chunk, value) in data
            .chunks_exact_mut(4)
            .zip(bounds.iter().chain(self.color.iter()))
        {
            chunk.copy_from_slice(&value.to_ne_bytes());
        }
        queue.write_buffer(&self.uniform, 0, &data);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..4, 0..1);
    }
}

/// Converts sRGB components to a clear/uniform color. sRGB surfaces expect
/// linear values, so the components are linearized in that case.
fn wgpu_color(srgb: [f64; 3], srgb_surface: bool) -> wgpu::Color {
    let c = if srgb_surface {
        srgb.map(srgb_to_linear)
    } else {
        srgb
    };
    wgpu::Color {
        r: c[0],
        g: c[1],
        b: c[2],
        a: 1.0,
    }
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use wgpu::PresentMode::{AutoNoVsync, Fifo, FifoRelaxed, Immediate, Mailbox};
    use wgpu::TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgba8UnormSrgb, Rgba16Float};

    #[test]
    fn present_mode_prefers_mailbox_then_fifo() {
        assert_eq!(
            choose_present_mode(&[Fifo, Mailbox, Immediate], None),
            (Mailbox, None)
        );
        assert_eq!(
            choose_present_mode(&[Fifo, FifoRelaxed], None),
            (Fifo, None)
        );
        assert_eq!(
            choose_present_mode(&[Fifo, Mailbox], Some("")),
            (Mailbox, None)
        );
    }

    #[test]
    fn present_mode_override_is_honored_when_supported() {
        let supported = [Fifo, Mailbox, Immediate];
        assert_eq!(choose_present_mode(&supported, Some("fifo")), (Fifo, None));
        assert_eq!(
            choose_present_mode(&supported, Some(" Immediate ")),
            (Immediate, None)
        );
        assert_eq!(choose_present_mode(&[Fifo], Some("FIFO")), (Fifo, None));
    }

    #[test]
    fn present_mode_override_falls_back_with_warning() {
        let (mode, warning) = choose_present_mode(&[Fifo, Mailbox], Some("immediate"));
        assert_eq!(mode, Mailbox);
        assert!(warning.is_some());
        let (mode, warning) = choose_present_mode(&[Fifo, AutoNoVsync], Some("vsync"));
        assert_eq!(mode, Fifo);
        assert!(warning.is_some());
    }

    #[test]
    fn format_prefers_non_srgb() {
        assert_eq!(
            choose_format(&[Bgra8UnormSrgb, Bgra8Unorm]),
            Some(Bgra8Unorm)
        );
        assert_eq!(
            choose_format(&[Rgba8UnormSrgb, Rgba16Float]),
            Some(Rgba16Float)
        );
        assert_eq!(choose_format(&[Bgra8UnormSrgb]), Some(Bgra8UnormSrgb));
        assert_eq!(choose_format(&[]), None);
    }

    #[test]
    fn padding_scales_and_rounds() {
        assert_eq!(padding_px(1.0), 4.0);
        assert_eq!(padding_px(1.5), 6.0);
        assert_eq!(padding_px(1.25), 5.0);
    }

    fn assert_close(actual: [f32; 4], expected: [f32; 4]) {
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() < 1e-5, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn cursor_bounds_maps_cell_to_clip_space() {
        let cell = CellMetrics {
            width: 10.0,
            height: 20.0,
            baseline: 16.0,
            underline_pos: 18.0,
            underline_thickness: 1.0,
            strikeout_pos: 11.0,
        };
        let cursor = CursorCell {
            col: 0,
            row: 0,
            width: 1,
        };
        assert_close(
            cursor_bounds(cursor, cell, 0.0, 100.0, 100.0),
            [-1.0, 1.0, -0.8, 0.6],
        );
        let wide = CursorCell {
            col: 5,
            row: 4,
            width: 2,
        };
        assert_close(
            cursor_bounds(wide, cell, 0.0, 100.0, 100.0),
            [0.0, -0.6, 0.4, -1.0],
        );
        // 5 px of padding shifts the rectangle right and down.
        assert_close(
            cursor_bounds(cursor, cell, 5.0, 100.0, 100.0),
            [-0.9, 0.9, -0.7, 0.5],
        );
    }
}
