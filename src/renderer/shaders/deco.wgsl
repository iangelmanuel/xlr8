// Decoration pass: underlines (5 styles) and strikethrough, drawn over the
// glyphs. Two slots per cell: underline, then strikethrough.

struct Globals {
    screen: vec2<f32>,      // surface size, physical px
    cell: vec2<f32>,        // cell size, physical px
    origin: vec2<f32>,      // grid top-left offset, physical px
    cursor: vec2<i32>,      // block cursor cell (col, row); -1 = none
    cursor_text: vec4<f32>, // glyph color under the block cursor
    cols: u32,              // grid columns
    text_contrast: f32,     // enhanced contrast (SPEC 11)
    scroll_dy: f32,         // smooth scroll offset of the grid passes, px
    _pad2: u32,
    text_gamma: vec4<f32>,  // gamma correction ratios (SPEC 11)
};

@group(0) @binding(0) var<uniform> globals: Globals;

const SOLID: u32 = 0u;
const DOUBLE: u32 = 1u;
const CURLY: u32 = 2u;
const DOTTED: u32 = 3u;
const DASHED: u32 = 4u;

const PI: f32 = 3.14159265;

struct Instance {
    @location(0) rect: vec4<f32>, // x, y, width, height in physical px
    @location(1) color: vec4<f32>,
    @location(2) kind: u32,
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) px: vec2<f32>,    // absolute pixel position
    @location(1) local: vec2<f32>, // position inside the rect
    @location(2) size: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) @interpolate(flat) kind: u32,
};

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, inst: Instance) -> VertexOut {
    var out: VertexOut;
    if (inst.rect.z <= 0.0 || inst.rect.w <= 0.0) {
        out.position = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return out;
    }
    let corner = vec2<f32>(f32(vertex & 1u), f32((vertex >> 1u) & 1u));
    let local = corner * inst.rect.zw;
    let px = inst.rect.xy + local + vec2<f32>(0.0, globals.scroll_dy);
    out.position = vec4<f32>(
        px.x / globals.screen.x * 2.0 - 1.0,
        1.0 - px.y / globals.screen.y * 2.0,
        0.0,
        1.0,
    );
    out.px = px;
    out.local = local;
    out.size = inst.rect.zw;
    out.color = inst.color;
    out.kind = inst.kind;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    var coverage = 1.0;
    switch in.kind {
        case DOUBLE: {
            // Two strokes of a third of the rect each, with a gap between.
            let third = in.size.y / 3.0;
            if (in.local.y >= third && in.local.y < 2.0 * third) {
                coverage = 0.0;
            }
        }
        case CURLY: {
            // One sine period per cell, continuous across cells. The stroke
            // is a third of the rect high; the wave fills the rest.
            let stroke = max(in.size.y / 3.0, 1.0);
            let amplitude = (in.size.y - stroke) * 0.5;
            let phase = in.px.x / globals.cell.x * 2.0 * PI;
            let center = in.size.y * 0.5 - amplitude * sin(phase);
            let dist = abs(in.local.y - center);
            coverage = clamp(stroke * 0.5 + 0.5 - dist, 0.0, 1.0);
        }
        case DOTTED: {
            // Dots as long as the stroke is thick, equal gaps.
            let dot = max(in.size.y, 1.0);
            if (u32(floor(in.px.x / dot)) % 2u == 1u) {
                coverage = 0.0;
            }
        }
        case DASHED: {
            // Two dashes per cell, each 60 % of its half.
            let half = globals.cell.x * 0.5;
            if (fract(in.px.x / half) >= 0.6) {
                coverage = 0.0;
            }
        }
        default: {}
    }
    return vec4<f32>(in.color.rgb, in.color.a * coverage);
}
