@group(0) @binding(0) var current_frame: texture_2d<f32>;
@group(0) @binding(1) var history_frame: texture_2d<f32>;
@group(0) @binding(2) var taa_sampler: sampler;

struct TaaParams {
    current_weight: f32,
    frame_index: u32,
    _pad0: u32,
    _pad1: u32,
};
@group(0) @binding(3) var<uniform> params: TaaParams;

// Convert RGB to YCoCg for better neighborhood clamping
fn rgb_to_ycocg(c: vec3<f32>) -> vec3<f32> {
    return vec3(
        0.25 * c.r + 0.5 * c.g + 0.25 * c.b,
        0.5 * c.r - 0.5 * c.b,
        -0.25 * c.r + 0.5 * c.g - 0.25 * c.b
    );
}

fn ycocg_to_rgb(c: vec3<f32>) -> vec3<f32> {
    return vec3(
        c.x + c.y - c.z,
        c.x + c.z,
        c.x - c.y - c.z
    );
}

@vertex
fn vs_taa(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_taa(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(current_frame));
    let uv = pos.xy / dims;
    let texel = vec2<i32>(pos.xy);

    let current = textureLoad(current_frame, texel, 0).rgb;
    let history = textureSample(history_frame, taa_sampler, uv).rgb;

    // Neighborhood clamping: compute min/max of 3x3 in YCoCg space
    var min_c = rgb_to_ycocg(current);
    var max_c = min_c;
    for (var dy: i32 = -1; dy <= 1; dy++) {
        for (var dx: i32 = -1; dx <= 1; dx++) {
            let s = textureLoad(current_frame, texel + vec2(dx, dy), 0).rgb;
            let ycocg = rgb_to_ycocg(s);
            min_c = min(min_c, ycocg);
            max_c = max(max_c, ycocg);
        }
    }

    // Clamp history to neighborhood to prevent ghosting
    let history_ycocg = rgb_to_ycocg(history);
    let clamped = ycocg_to_rgb(clamp(history_ycocg, min_c, max_c));

    // Blend: mix(clamped_history, current, weight)
    let result = mix(clamped, current, params.current_weight);
    return vec4(result, 1.0);
}
