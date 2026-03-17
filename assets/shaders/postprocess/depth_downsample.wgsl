// Generates a Hi-Z mip chain by taking the max of 2x2 depth texels per level.
// Used for accelerated ray marching in SSR.

@group(0) @binding(0) var input_mip: texture_2d<f32>;
@group(0) @binding(1) var output_mip: texture_storage_2d<r32float, write>;

struct DownsampleParams {
    input_size: vec2<f32>,
    _pad: vec2<f32>,
};
@group(0) @binding(2) var<uniform> params: DownsampleParams;

@compute @workgroup_size(8, 8)
fn depth_downsample(@builtin(global_invocation_id) gid: vec3<u32>) {
    let output_size = vec2<u32>(vec2<u32>(params.input_size) / 2u);
    if gid.x >= output_size.x || gid.y >= output_size.y { return; }

    let base = vec2<i32>(gid.xy) * 2;

    // Max of 2x2 block (for Hi-Z, we want the farthest depth)
    let d00 = textureLoad(input_mip, base + vec2(0, 0), 0).r;
    let d10 = textureLoad(input_mip, base + vec2(1, 0), 0).r;
    let d01 = textureLoad(input_mip, base + vec2(0, 1), 0).r;
    let d11 = textureLoad(input_mip, base + vec2(1, 1), 0).r;

    let max_depth = max(max(d00, d10), max(d01, d11));

    textureStore(output_mip, vec2<i32>(gid.xy), vec4(max_depth, 0.0, 0.0, 1.0));
}
