// GTAO Temporal Filter – compute shader
//
// Blends the current frame's AO with the previous frame's AO using
// neighborhood clamping to reject stale history samples.  This reduces
// temporal noise in the GTAO output without introducing excessive ghosting.
//
// Runs as a standalone compute dispatch after the main GTAO pass.  The
// output becomes the AO texture used for compositing *and* serves as the
// history input for the next frame.

@group(0) @binding(0) var current_ao: texture_2d<f32>;
@group(0) @binding(1) var history_ao: texture_2d<f32>;
@group(0) @binding(2) var depth_tex: texture_depth_2d;
@group(0) @binding(3) var ao_sampler: sampler;

struct GtaoTemporalParams {
    blend_factor: f32,
    resolution: vec2<f32>,
    _pad: f32,
};
@group(0) @binding(4) var<uniform> params: GtaoTemporalParams;

@group(0) @binding(5) var output_ao: texture_storage_2d<r8unorm, write>;

@compute @workgroup_size(8, 8)
fn gtao_temporal(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = vec2<u32>(textureDimensions(current_ao));
    if gid.x >= dims.x || gid.y >= dims.y { return; }

    let texel = vec2<i32>(gid.xy);
    let uv = (vec2<f32>(gid.xy) + 0.5) / params.resolution;

    let current = textureLoad(current_ao, texel, 0).r;
    let history = textureSample(history_ao, ao_sampler, uv).r;

    // Neighborhood clamping (3x3 min/max) – prevents ghosting by
    // restricting the history sample to the range of the current
    // frame's local neighborhood.
    var ao_min = current;
    var ao_max = current;
    for (var dy: i32 = -1; dy <= 1; dy++) {
        for (var dx: i32 = -1; dx <= 1; dx++) {
            let s = textureLoad(current_ao, texel + vec2(dx, dy), 0).r;
            ao_min = min(ao_min, s);
            ao_max = max(ao_max, s);
        }
    }

    let clamped_history = clamp(history, ao_min, ao_max);
    let result = mix(current, clamped_history, params.blend_factor);

    textureStore(output_ao, texel, vec4(result, 0.0, 0.0, 1.0));
}
