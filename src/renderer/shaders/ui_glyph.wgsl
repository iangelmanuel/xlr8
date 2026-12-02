// UI glyph pass: free-positioned instanced quads sampling the shared R8
// glyph atlas with per-instance clip rects.

struct Globals {
    screen: vec2<f32>,
    cell: vec2<f32>,
    origin: vec2<f32>,
    cursor: vec2<i32>,
    cursor_text: vec4<f32>,
    cols: u32,
    text_contrast: f32,     // enhanced contrast (SPEC 11)
    scroll_dy: f32,         // smooth scroll offset of the grid passes, px
    _pad2: u32,
    text_gamma: vec4<f32>,  // gamma correction ratios (SPEC 11)
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;

// Added to `uv_min.y` and `uv_max.y` of a built-in drawing character
// (atlas sides never exceed 8192): drawn without the coverage correction
// (UI_BUILTIN_UV_OFFSET in grid.rs).
const BUILTIN_UV_OFFSET: f32 = 65536.0;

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
    @location(4) @interpolate(flat) builtin: u32,
};

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, inst: Instance) -> VertexOut {
    var out: VertexOut;
    if (inst.size.x <= 0.0 || inst.size.y <= 0.0) {
        out.position = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        out.builtin = 0u;
        return out;
    }
    var uv_min = inst.uv_min;
    var uv_max = inst.uv_max;
    out.builtin = 0u;
    if (uv_min.y >= BUILTIN_UV_OFFSET) {
        uv_min.y -= BUILTIN_UV_OFFSET;
        uv_max.y -= BUILTIN_UV_OFFSET;
        out.builtin = 1u;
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
    out.uv = mix(uv_min, uv_max, corner);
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
    var coverage = textureLoad(atlas_tex, vec2<i32>(floor(in.uv)), 0).r;
    if (in.builtin == 0u) {
        coverage = correct_coverage(coverage, in.color.rgb);
    }
    return vec4<f32>(in.color.rgb, in.color.a * coverage);
}
