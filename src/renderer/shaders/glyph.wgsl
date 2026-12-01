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
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;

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
};

@vertex
fn vs_main(
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) slot: u32,
    inst: Instance,
) -> VertexOut {
    var out: VertexOut;
    if (inst.size.x == 0u || inst.size.y == 0u) {
        // Empty slot: collapse every vertex to one point outside the screen.
        out.position = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        out.uv = vec2<f32>(0.0);
        out.color = vec4<f32>(0.0);
        return out;
    }
    let corner = vec2<f32>(f32(vertex & 1u), f32((vertex >> 1u) & 1u));
    let size = vec2<f32>(inst.size);
    let px = inst.pos + corner * size;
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
    let coverage = textureLoad(atlas_tex, vec2<i32>(floor(in.uv)), 0).r;
    return vec4<f32>(in.color.rgb, in.color.a * coverage);
}
