// UI glyph pass: free-positioned instanced quads sampling the shared R8
// glyph atlas with per-instance clip rects.

struct Globals {
    screen: vec2<f32>,
    cell: vec2<f32>,
    origin: vec2<f32>,
    cursor: vec2<i32>,
    cursor_text: vec4<f32>,
    cols: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;

struct Instance {
    @location(0) pos: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) uv_min: vec2<f32>, // atlas texel coords (top-left)
    @location(3) uv_max: vec2<f32>, // atlas texel coords (bottom-right)
    @location(4) color: vec4<f32>,
    @location(5) clip: vec4<f32>,   // [x, y, w, h]; w/h <= 0 disables clip
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) px: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) clip: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, inst: Instance) -> VertexOut {
    var out: VertexOut;
    if (inst.size.x <= 0.0 || inst.size.y <= 0.0) {
        out.position = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return out;
    }
    let corner = vec2<f32>(f32(vertex & 1u), f32((vertex >> 1u) & 1u));
    let px = inst.pos + corner * inst.size;
    out.position = vec4<f32>(
        px.x / globals.screen.x * 2.0 - 1.0,
        1.0 - px.y / globals.screen.y * 2.0,
        0.0,
        1.0,
    );
    out.px = px;
    out.uv = mix(inst.uv_min, inst.uv_max, corner);
    out.color = inst.color;
    out.clip = inst.clip;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    if (in.clip.z > 0.0 && in.clip.w > 0.0) {
        if (
            in.px.x < in.clip.x ||
            in.px.y < in.clip.y ||
            in.px.x >= in.clip.x + in.clip.z ||
            in.px.y >= in.clip.y + in.clip.w
        ) {
            discard;
        }
    }
    let coverage = textureLoad(atlas_tex, vec2<i32>(floor(in.uv)), 0).r;
    return vec4<f32>(in.color.rgb, in.color.a * coverage);
}
