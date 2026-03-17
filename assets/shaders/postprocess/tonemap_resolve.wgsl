@group(0) @binding(0) var hdr_texture: texture_2d<f32>;
@group(0) @binding(1) var hdr_sampler: sampler;

struct TonemapParams {
    exposure: f32,
    gamma: f32,
    tone_op: u32,  // 0=ACES, 1=Reinhard, 2=None
    _pad: u32,
};
@group(0) @binding(2) var<uniform> params: TonemapParams;

// ACES Filmic (Narkowicz 2015)
fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3(0.0), vec3(1.0));
}

@vertex
fn vs_tonemap(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    // Fullscreen triangle
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_tonemap(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy / vec2<f32>(textureDimensions(hdr_texture));
    var color = textureSample(hdr_texture, hdr_sampler, uv).rgb;

    // Exposure
    color = color * params.exposure;

    // Tone map
    if params.tone_op == 0u {
        color = aces_filmic(color);
    } else if params.tone_op == 1u {
        color = color / (color + vec3(1.0));  // Reinhard
    }

    // Gamma (sRGB approximation)
    color = pow(color, vec3(1.0 / params.gamma));

    return vec4<f32>(color, 1.0);
}
