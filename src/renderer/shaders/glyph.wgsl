// Glyph pass: one instanced quad per grid cell, textured from the R8 atlas.
// Positions and UVs are whole physical pixels, so the atlas is read with
// textureLoad (no filtering, no sampler).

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
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;

// Bit 15 of `size.y`: built-in drawing character, drawn without the
// coverage correction (BUILTIN_FLAG in grid.rs).
const BUILTIN_FLAG: u32 = 0x8000u;

struct Instance {
    @location(0) pos: vec2<f32>,  // top-left of the bitmap, physical px
    @location(1) uv: vec2<u32>,   // top-left in the atlas, px
    @location(2) size: vec2<u32>, // bitmap size, px (0 = empty slot)
    @location(3) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) builtin: u32,
};

// DirectWrite-style grayscale correction (src/renderer/text_gamma.rs):
// enhanced contrast for dark text, then the gamma ratios weighted by the
// text luminance. f(0) = 0 and f(1) = 1.
fn correct_coverage(coverage: f32, color: vec3<f32>) -> f32 {
    let luma = dot(color, vec3<f32>(0.30, 0.59, 0.11));
    let k = globals.text_contrast * saturate(4.0 * (0.75 - luma));
    let a = coverage * (k + 1.0) / (coverage * k + 1.0);
    let g = globals.text_gamma;
    return saturate(a + a * (1.0 - a) * ((g.x * luma + g.y) * a + (g.z * luma + g.w)));
}


@vertex
fn vs_main(
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) slot: u32,
    inst: Instance,
) -> VertexOut {
    var out: VertexOut;
    let builtin = inst.size.y & BUILTIN_FLAG;
    let size_px = vec2<u32>(inst.size.x, inst.size.y & ~BUILTIN_FLAG);
    if (size_px.x == 0u || size_px.y == 0u) {
        // Empty slot: collapse every vertex to one point outside the screen.
        out.position = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        out.uv = vec2<f32>(0.0);
        out.color = vec4<f32>(0.0);
        out.builtin = 0u;
        return out;
    }
    out.builtin = builtin;
    let corner = vec2<f32>(f32(vertex & 1u), f32((vertex >> 1u) & 1u));
    let size = vec2<f32>(size_px);
    let px = inst.pos + corner * size + vec2<f32>(0.0, globals.scroll_dy);
    out.position = vec4<f32>(
        px.x / globals.screen.x * 2.0 - 1.0,
        1.0 - px.y / globals.screen.y * 2.0,
        0.0,
        1.0,
    );
    out.uv = vec2<f32>(inst.uv) + corner * size;
    // Slots are row-major, so the slot index gives the cell. The glyph under
    // a block cursor takes the cursor text color; the grid never changes for
    // the cursor.
    let cell = vec2<i32>(i32(slot % globals.cols), i32(slot / globals.cols));
    if (all(cell == globals.cursor)) {
        out.color = globals.cursor_text;
    } else {
        out.color = inst.color;
    }
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    var coverage = textureLoad(atlas_tex, vec2<i32>(floor(in.uv)), 0).r;
    if (in.builtin == 0u) {
        coverage = correct_coverage(coverage, in.color.rgb);
    }
    return vec4<f32>(in.color.rgb, in.color.a * coverage);
}
