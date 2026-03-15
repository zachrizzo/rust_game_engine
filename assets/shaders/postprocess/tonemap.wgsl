// Tone mapping shader – converts HDR linear framebuffer to SDR output.
//
// Supports multiple operators selectable via uniform.

struct ToneMapParams {
    exposure: f32,
    gamma: f32,
    // Operator index: 0 = ACES Filmic, 1 = Reinhard, 2 = AgX, 3 = None
    operator: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> params: ToneMapParams;
@group(0) @binding(1) var hdr_texture: texture_2d<f32>;
@group(0) @binding(2) var hdr_sampler: sampler;

// ── Tone-map operators ───────────────────────────────────────────────────

// ACES Filmic tone mapping (Narkowicz 2015 fit)
fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Reinhard global operator
fn reinhard(x: vec3<f32>) -> vec3<f32> {
    return x / (x + vec3<f32>(1.0));
}

// AgX base curve (attempt at Blender AgX look)
fn agx_base(x: vec3<f32>) -> vec3<f32> {
    // Log-domain encoding
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    let clamped = clamp(x, vec3<f32>(exp2(min_ev)), vec3<f32>(exp2(max_ev)));
    let log_val = (log2(clamped) - min_ev) / (max_ev - min_ev);
    // Sigmoid-like curve via polynomial approximation
    let t = clamp(log_val, vec3<f32>(0.0), vec3<f32>(1.0));
    return t * t * (3.0 - 2.0 * t); // smoothstep
}

fn apply_tonemap(color: vec3<f32>) -> vec3<f32> {
    switch (params.operator) {
        case 0u: { return aces_filmic(color); }
        case 1u: { return reinhard(color); }
        case 2u: { return agx_base(color); }
        default: { return color; }
    }
}

// ── Vertex shader (fullscreen triangle) ──────────────────────────────────

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VertexOutput {
    // Fullscreen triangle: 3 vertices cover the screen without a vertex buffer.
    var out: VertexOutput;
    let x = f32(i32(vid & 1u)) * 4.0 - 1.0;
    let y = f32(i32(vid >> 1u)) * 4.0 - 1.0;
    out.position = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, 1.0 - (y + 1.0) * 0.5);
    return out;
}

// ── Fragment shader ──────────────────────────────────────────────────────

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    var color = textureSample(hdr_texture, hdr_sampler, in.uv).rgb;

    // Exposure adjustment in linear space.
    color *= params.exposure;

    // Tone map.
    color = apply_tonemap(color);

    // Gamma correction.
    let inv_gamma = 1.0 / params.gamma;
    color = pow(color, vec3<f32>(inv_gamma));

    return vec4<f32>(color, 1.0);
}
