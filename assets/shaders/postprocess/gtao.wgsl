// Ground Truth Ambient Occlusion (GTAO) – compute shader
//
// Reads the depth and normal buffers and produces a single-channel AO texture
// using horizon-based integration.  Output values: 0 = fully occluded, 1 = no
// occlusion.

struct GtaoParams {
    // Projection matrix parameters for reconstructing view-space position.
    proj_info: vec4<f32>,        // (2/P[0][0], 2/P[1][1], -(1+P[0][2])/P[0][0], -(1+P[1][2])/P[1][1])
    resolution: vec2<f32>,       // render target size
    inv_resolution: vec2<f32>,   // 1 / render target size
    radius: f32,
    intensity: f32,
    slices: u32,
    steps: u32,
};

@group(0) @binding(0) var<uniform> params: GtaoParams;
@group(0) @binding(1) var depth_tex: texture_2d<f32>;
@group(0) @binding(2) var normal_tex: texture_2d<f32>;
@group(0) @binding(3) var ao_output: texture_storage_2d<r8unorm, write>;

const PI: f32 = 3.14159265359;

// Reconstruct view-space position from depth buffer value and screen UV.
fn reconstruct_view_pos(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let x = uv.x * params.proj_info.x + params.proj_info.z;
    let y = uv.y * params.proj_info.y + params.proj_info.w;
    // Assuming reversed-Z: linearize depth.
    let linear_z = params.proj_info.x / (depth * 2.0 - 1.0 + params.proj_info.z);
    return vec3<f32>(x * linear_z, y * linear_z, linear_z);
}

// Pseudo-random hash based on pixel coordinates (interleaved gradient noise).
fn interleaved_gradient_noise(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(0.06711056 * pixel.x + 0.00583715 * pixel.y));
}

// Sample depth at the given integer texel coordinate.
fn sample_depth(coord: vec2<i32>) -> f32 {
    return textureLoad(depth_tex, coord, 0).r;
}

// Sample view-space normal at the given integer texel coordinate.
fn sample_normal(coord: vec2<i32>) -> vec3<f32> {
    let n = textureLoad(normal_tex, coord, 0).xyz;
    return normalize(n * 2.0 - 1.0);
}

@compute @workgroup_size(8, 8, 1)
fn gtao_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let pixel = vec2<i32>(i32(gid.x), i32(gid.y));
    let dims = vec2<i32>(textureDimensions(depth_tex));

    if (pixel.x >= dims.x || pixel.y >= dims.y) {
        return;
    }

    let uv = (vec2<f32>(pixel) + 0.5) * params.inv_resolution;
    let center_depth = sample_depth(pixel);

    // Skip skybox / far-plane pixels.
    if (center_depth <= 0.0 || center_depth >= 1.0) {
        textureStore(ao_output, pixel, vec4<f32>(1.0));
        return;
    }

    let center_pos = reconstruct_view_pos(uv, center_depth);
    let center_normal = sample_normal(pixel);

    let noise = interleaved_gradient_noise(vec2<f32>(pixel));
    let slices_f = f32(params.slices);
    let steps_f = f32(params.steps);

    var occlusion = 0.0;

    // Horizon-based integration: for each angular slice find the maximum
    // horizon angle and integrate the visible solid angle.
    for (var s = 0u; s < params.slices; s = s + 1u) {
        let angle = PI * (f32(s) + noise) / slices_f;
        let dir = vec2<f32>(cos(angle), sin(angle));

        // Search in both +dir and -dir directions.
        var horizon_cos_pos = -1.0;
        var horizon_cos_neg = -1.0;

        for (var t = 1u; t <= params.steps; t = t + 1u) {
            let step_offset = dir * (f32(t) / steps_f) * params.radius;

            // Positive direction.
            let uv_pos = uv + step_offset * params.inv_resolution;
            if (uv_pos.x >= 0.0 && uv_pos.x <= 1.0 && uv_pos.y >= 0.0 && uv_pos.y <= 1.0) {
                let coord_pos = vec2<i32>(uv_pos * vec2<f32>(dims));
                let d_pos = sample_depth(coord_pos);
                let p_pos = reconstruct_view_pos(uv_pos, d_pos);
                let diff_pos = p_pos - center_pos;
                let dist_pos = length(diff_pos);
                if (dist_pos > 0.0001 && dist_pos < params.radius) {
                    let h = dot(normalize(diff_pos), center_normal);
                    horizon_cos_pos = max(horizon_cos_pos, h);
                }
            }

            // Negative direction.
            let uv_neg = uv - step_offset * params.inv_resolution;
            if (uv_neg.x >= 0.0 && uv_neg.x <= 1.0 && uv_neg.y >= 0.0 && uv_neg.y <= 1.0) {
                let coord_neg = vec2<i32>(uv_neg * vec2<f32>(dims));
                let d_neg = sample_depth(coord_neg);
                let p_neg = reconstruct_view_pos(uv_neg, d_neg);
                let diff_neg = p_neg - center_pos;
                let dist_neg = length(diff_neg);
                if (dist_neg > 0.0001 && dist_neg < params.radius) {
                    let h = dot(normalize(diff_neg), center_normal);
                    horizon_cos_neg = max(horizon_cos_neg, h);
                }
            }
        }

        // Integrate the unoccluded solid angle for this slice.
        // visibility ≈ (1 - max_horizon_cos) averaged over hemisphere
        let vis_pos = 1.0 - clamp(horizon_cos_pos, 0.0, 1.0);
        let vis_neg = 1.0 - clamp(horizon_cos_neg, 0.0, 1.0);
        occlusion += (vis_pos + vis_neg) * 0.5;
    }

    occlusion /= slices_f;

    // Apply intensity and output.
    let ao = clamp(pow(occlusion, params.intensity), 0.0, 1.0);
    textureStore(ao_output, pixel, vec4<f32>(ao, ao, ao, 1.0));
}
