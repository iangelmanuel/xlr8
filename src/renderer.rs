//! GPU renderer: wgpu surface, device and queue, plus glyphon text.

use std::error::Error;
use std::sync::Arc;

use glyphon::{
    Attrs, Buffer, Cache, Color, Family, FontSystem, Metrics, Resolution, Shaping, SwashCache,
    TextArea, TextAtlas, TextBounds, TextRenderer, Viewport,
};
use winit::dpi::PhysicalSize;
use winit::window::Window;

/// Background color `#0d1117` as sRGB components.
const BACKGROUND_SRGB: [f64; 3] = [
    0x0d as f64 / 255.0,
    0x11 as f64 / 255.0,
    0x17 as f64 / 255.0,
];

/// Default foreground color `#c9d1d9`.
const FOREGROUND: Color = Color::rgb(0xc9, 0xd1, 0xd9);

/// Font size in logical pixels; scaled by the window scale factor.
const FONT_SIZE: f32 = 15.0;

/// Line height as a multiple of the font size.
const LINE_HEIGHT_FACTOR: f32 = 1.2;

/// Outcome of a render attempt that the caller must react to.
#[derive(Debug, PartialEq, Eq)]
pub enum RenderError {
    /// The GPU ran out of memory; the app cannot continue.
    OutOfMemory,
}

/// Size of one terminal cell, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellMetrics {
    pub width: f32,
    pub height: f32,
}

/// glyphon state: fonts, glyph cache, GPU atlas and the text buffer.
struct TextState {
    font_system: FontSystem,
    swash_cache: SwashCache,
    viewport: Viewport,
    atlas: TextAtlas,
    renderer: TextRenderer,
    buffer: Buffer,
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    clear_color: wgpu::Color,
    text: TextState,
    cell: CellMetrics,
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
        let format = caps
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .or_else(|| caps.formats.first().copied())
            .ok_or("surface reports no supported texture formats")?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: Vec::new(),
        };
        surface.configure(&device, &config);
        log::info!(
            "renderer ready: {} ({:?}), format {format:?}",
            adapter.get_info().name,
            adapter.get_info().backend
        );

        let (text, cell) = TextState::new(&device, &queue, format, scale, &config);
        log::info!("cell size: {:.2}x{:.2} px", cell.width, cell.height);

        Ok(Self {
            surface,
            device,
            queue,
            clear_color: background_color(format.is_srgb()),
            config,
            text,
            cell,
        })
    }

    /// Size of one terminal cell, in physical pixels.
    pub fn cell(&self) -> CellMetrics {
        self.cell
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
        self.text.set_size(size.width as f32, size.height as f32);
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

        let text = &mut self.text;
        text.viewport.update(
            &self.queue,
            Resolution {
                width: self.config.width,
                height: self.config.height,
            },
        );
        let area = TextArea {
            buffer: &text.buffer,
            left: 0.0,
            top: 0.0,
            scale: 1.0,
            bounds: TextBounds {
                left: 0,
                top: 0,
                right: self.config.width as i32,
                bottom: self.config.height as i32,
            },
            default_color: FOREGROUND,
            custom_glyphs: &[],
        };
        if let Err(err) = text.renderer.prepare(
            &self.device,
            &self.queue,
            &mut text.font_system,
            &mut text.atlas,
            &text.viewport,
            [area],
            &mut text.swash_cache,
        ) {
            log::warn!("text prepare failed: {err}");
        }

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
            if let Err(err) = text.renderer.render(&text.atlas, &text.viewport, &mut pass) {
                log::warn!("text render failed: {err}");
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        text.atlas.trim();
        Ok(())
    }
}

impl TextState {
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        scale: f32,
        config: &wgpu::SurfaceConfiguration,
    ) -> (Self, CellMetrics) {
        let mut font_system = FontSystem::new();
        let cache = Cache::new(device);
        let viewport = Viewport::new(device, &cache);
        let mut atlas = TextAtlas::new(device, queue, &cache, format);
        let renderer =
            TextRenderer::new(&mut atlas, device, wgpu::MultisampleState::default(), None);

        let font_size = FONT_SIZE * scale;
        let line_height = (font_size * LINE_HEIGHT_FACTOR).round();
        let metrics = Metrics::new(font_size, line_height);
        let cell = CellMetrics {
            width: measure_cell_width(&mut font_system, metrics),
            height: line_height,
        };

        let mut buffer = Buffer::new(&mut font_system, metrics);
        buffer.set_size(
            &mut font_system,
            Some(config.width as f32),
            Some(config.height as f32),
        );
        buffer.set_text(&mut font_system, "xlr8 ready", &attrs(), Shaping::Advanced);
        buffer.shape_until_scroll(&mut font_system, false);

        let state = Self {
            font_system,
            swash_cache: SwashCache::new(),
            viewport,
            atlas,
            renderer,
            buffer,
        };
        (state, cell)
    }

    fn set_size(&mut self, width: f32, height: f32) {
        self.buffer
            .set_size(&mut self.font_system, Some(width), Some(height));
        self.buffer.shape_until_scroll(&mut self.font_system, false);
    }
}

fn attrs() -> Attrs<'static> {
    Attrs::new().family(Family::Monospace)
}

/// Advance width of one monospace glyph, in physical pixels. Falls back to
/// 0.6 × font size if shaping yields no glyph.
fn measure_cell_width(font_system: &mut FontSystem, metrics: Metrics) -> f32 {
    let mut probe = Buffer::new(font_system, metrics);
    probe.set_text(font_system, "M", &attrs(), Shaping::Advanced);
    probe.shape_until_scroll(font_system, false);
    probe
        .layout_runs()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| glyph.w)
        .next()
        .filter(|w| *w > 0.0)
        .unwrap_or(metrics.font_size * 0.6)
}

/// Background clear color. sRGB surfaces expect linear values, so the sRGB
/// components are linearized in that case.
fn background_color(srgb_surface: bool) -> wgpu::Color {
    let c = if srgb_surface {
        BACKGROUND_SRGB.map(srgb_to_linear)
    } else {
        BACKGROUND_SRGB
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
