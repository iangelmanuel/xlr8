// Glyph pass: one instanced quad per grid cell, textured from the R8 atlas.
// Positions and UVs are whole physical pixels, so the atlas is read with
// textureLoad (no filtering, no sampler).

struct Globals {
    screen: vec2<f32>, // surface size in physical pixels
    _pad: vec2<f32>,   // uniform structs are padded to 16 bytes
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
fn vs_main(@builtin(vertex_index) vertex: u32, inst: Instance) -> VertexOut {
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
    out.color = inst.color;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let coverage = textureLoad(atlas_tex, vec2<i32>(floor(in.uv)), 0).r;
    return vec4<f32>(in.color.rgb, in.color.a * coverage);
}
