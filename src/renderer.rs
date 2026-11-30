//! GPU renderer: wgpu surface, device and queue, plus glyphon text.

use std::error::Error;
use std::ops::Range;
use std::sync::Arc;

use alacritty_terminal::Term;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color as AnsiColor, NamedColor};
use glyphon::{
    Attrs, Buffer, Cache, Color, Family, FontSystem, Metrics, Resolution, Shaping, SwashCache,
    TextArea, TextAtlas, TextBounds, TextRenderer, Viewport, Wrap,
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

/// ANSI 16-color palette (GitHub Dark), indexed by `NamedColor` 0..=15.
const ANSI_PALETTE: [Color; 16] = [
    Color::rgb(0x48, 0x4f, 0x58), // black
    Color::rgb(0xff, 0x7b, 0x72), // red
    Color::rgb(0x3f, 0xb9, 0x50), // green
    Color::rgb(0xd2, 0x99, 0x22), // yellow
    Color::rgb(0x58, 0xa6, 0xff), // blue
    Color::rgb(0xbc, 0x8c, 0xff), // magenta
    Color::rgb(0x39, 0xc5, 0xcf), // cyan
    Color::rgb(0xb1, 0xba, 0xc4), // white
    Color::rgb(0x6e, 0x76, 0x81), // bright black
    Color::rgb(0xff, 0xa1, 0x98), // bright red
    Color::rgb(0x56, 0xd3, 0x64), // bright green
    Color::rgb(0xe3, 0xb3, 0x41), // bright yellow
    Color::rgb(0x79, 0xc0, 0xff), // bright blue
    Color::rgb(0xd2, 0xa8, 0xff), // bright magenta
    Color::rgb(0x56, 0xd4, 0xdd), // bright cyan
    Color::rgb(0xff, 0xff, 0xff), // bright white
];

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

/// glyphon state: fonts, glyph cache, GPU atlas and one text buffer per
/// visible grid row.
struct TextState {
    font_system: FontSystem,
    swash_cache: SwashCache,
    viewport: Viewport,
    atlas: TextAtlas,
    renderer: TextRenderer,
    rows: Vec<Buffer>,
    metrics: Metrics,
    width: f32,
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
        self.text.set_width(size.width as f32);
    }

    /// Rebuilds the row buffers from the visible grid of `term`. Call with the
    /// terminal locked, then release the lock before [`Renderer::render`].
    pub fn update_grid<T>(&mut self, term: &Term<T>) {
        let grid = term.grid();
        let cols = grid.columns();
        let offset = grid.display_offset() as i32;
        self.text.ensure_rows(grid.screen_lines());

        let TextState {
            rows, font_system, ..
        } = &mut self.text;
        let mut line_text = String::with_capacity(cols);
        let mut runs: Vec<(Range<usize>, Color)> = Vec::new();
        for (row, buffer) in rows.iter_mut().enumerate() {
            line_text.clear();
            runs.clear();
            let line = &grid[Line(row as i32 - offset)];
            for col in 0..cols {
                let cell = &line[Column(col)];
                if cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                let start = line_text.len();
                if cell.flags.contains(Flags::HIDDEN) {
                    line_text.push(' ');
                } else {
                    line_text.push(cell.c);
                    if let Some(zerowidth) = cell.zerowidth() {
                        line_text.extend(zerowidth);
                    }
                }
                let color = ansi_color(cell.fg);
                match runs.last_mut() {
                    Some((range, run_color)) if *run_color == color => range.end = line_text.len(),
                    _ => runs.push((start..line_text.len(), color)),
                }
            }
            let spans = runs
                .iter()
                .map(|(range, color)| (&line_text[range.clone()], attrs().color(*color)));
            buffer.set_rich_text(font_system, spans, &attrs(), Shaping::Advanced, None);
            buffer.shape_until_scroll(font_system, false);
        }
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
        let bounds = TextBounds {
            left: 0,
            top: 0,
            right: self.config.width as i32,
            bottom: self.config.height as i32,
        };
        let cell_height = self.cell.height;
        let areas = text.rows.iter().enumerate().map(|(row, buffer)| TextArea {
            buffer,
            left: 0.0,
            top: row as f32 * cell_height,
            scale: 1.0,
            bounds,
            default_color: FOREGROUND,
            custom_glyphs: &[],
        });
        if let Err(err) = text.renderer.prepare(
            &self.device,
            &self.queue,
            &mut text.font_system,
            &mut text.atlas,
            &text.viewport,
            areas,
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

        let state = Self {
            font_system,
            swash_cache: SwashCache::new(),
            viewport,
            atlas,
            renderer,
            rows: Vec::new(),
            metrics,
            width: config.width as f32,
        };
        (state, cell)
    }

    /// Grows or shrinks the row buffers to `count`.
    fn ensure_rows(&mut self, count: usize) {
        self.rows.truncate(count);
        while self.rows.len() < count {
            let mut buffer = Buffer::new(&mut self.font_system, self.metrics);
            buffer.set_wrap(&mut self.font_system, Wrap::None);
            buffer.set_size(
                &mut self.font_system,
                Some(self.width),
                Some(self.metrics.line_height),
            );
            self.rows.push(buffer);
        }
    }

    fn set_width(&mut self, width: f32) {
        self.width = width;
        for buffer in &mut self.rows {
            buffer.set_size(
                &mut self.font_system,
                Some(width),
                Some(self.metrics.line_height),
            );
        }
    }
}

/// Maps a terminal color to the ANSI 16 palette. Default, dim and
/// out-of-range colors (256-color, truecolor) use the default foreground.
fn ansi_color(color: AnsiColor) -> Color {
    let index = match color {
        AnsiColor::Named(named) => match named {
            NamedColor::DimBlack => Some(0),
            NamedColor::DimRed => Some(1),
            NamedColor::DimGreen => Some(2),
            NamedColor::DimYellow => Some(3),
            NamedColor::DimBlue => Some(4),
            NamedColor::DimMagenta => Some(5),
            NamedColor::DimCyan => Some(6),
            NamedColor::DimWhite => Some(7),
            other => Some(other as usize),
        },
        AnsiColor::Indexed(index) => Some(usize::from(index)),
        AnsiColor::Spec(_) => None,
    };
    index
        .and_then(|index| ANSI_PALETTE.get(index).copied())
        .unwrap_or(FOREGROUND)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_colors_map_to_palette() {
        assert_eq!(
            ansi_color(AnsiColor::Named(NamedColor::Red)),
            ANSI_PALETTE[1]
        );
        assert_eq!(
            ansi_color(AnsiColor::Named(NamedColor::BrightRed)),
            ANSI_PALETTE[9]
        );
        assert_eq!(
            ansi_color(AnsiColor::Named(NamedColor::DimRed)),
            ANSI_PALETTE[1]
        );
    }

    #[test]
    fn default_and_extended_colors_use_foreground() {
        assert_eq!(
            ansi_color(AnsiColor::Named(NamedColor::Foreground)),
            FOREGROUND
        );
        assert_eq!(ansi_color(AnsiColor::Indexed(200)), FOREGROUND);
        assert_eq!(ansi_color(AnsiColor::Indexed(4)), ANSI_PALETTE[4]);
    }
}
