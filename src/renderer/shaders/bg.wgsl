// Background pass: one instanced quad per grid cell, filled with its color.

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

struct Instance {
    @location(0) cell: vec2<u32>,     // col, row
    @location(1) span: vec2<u32>,     // x = cells covered (0 = empty slot)
    @location(2) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, inst: Instance) -> VertexOut {
    var out: VertexOut;
    if (inst.span.x == 0u) {
        out.position = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        out.color = vec4<f32>(0.0);
        return out;
    }
    let corner = vec2<f32>(f32(vertex & 1u), f32((vertex >> 1u) & 1u));
    let origin = globals.origin + vec2<f32>(inst.cell) * globals.cell;
    let size = vec2<f32>(f32(inst.span.x) * globals.cell.x, globals.cell.y);
    let px = origin + corner * size + vec2<f32>(0.0, globals.scroll_dy);
    out.position = vec4<f32>(
        px.x / globals.screen.x * 2.0 - 1.0,
        1.0 - px.y / globals.screen.y * 2.0,
        0.0,
        1.0,
    );
    out.color = inst.color;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return in.color;
}
