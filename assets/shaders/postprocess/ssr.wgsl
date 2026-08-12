// Screen-Space Reflections via Hi-Z ray marching
//
// Bind group 0:
//   binding 0: SSR params uniform
//   binding 1: Hi-Z depth texture (with mip levels)
//   binding 2: Normal+Roughness texture (rgba16float, xyz=normal, w=roughness)
//   binding 3: HDR color texture (to sample reflected color)
//   binding 4: SSR output (storage texture, rgba16float)
//   binding 5: linear sampler

struct SsrParams {
    inv_proj: mat4x4<f32>,
    proj: mat4x4<f32>,
    resolution: vec2<f32>,
    max_steps: u32,
    max_distance: f32,
    thickness: f32,
    stride: f32,
    roughness_threshold: f32,
    _pad: f32,
};

@group(0) @binding(0) var<uniform> params: SsrParams;
@group(0) @binding(1) var depth_tex: texture_2d<f32>;
@group(0) @binding(2) var normal_roughness_tex: texture_2d<f32>;
@group(0) @binding(3) var color_tex: texture_2d<f32>;
@group(0) @binding(4) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(5) var linear_sampler: sampler;

fn reconstruct_view_pos(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    // NDC y is up while texture v is down, so uv -> ndc must flip Y
    // (the inverse of project_to_screen below).
    let ndc = vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    let view = params.inv_proj * ndc;
    return view.xyz / view.w;
}

fn project_to_screen(view_pos: vec3<f32>) -> vec3<f32> {
    let clip = params.proj * vec4(view_pos, 1.0);
    let ndc = clip.xyz / clip.w;
    return vec3(
        (ndc.x * 0.5 + 0.5) * params.resolution.x,
        (1.0 - (ndc.y * 0.5 + 0.5)) * params.resolution.y,
        ndc.z
    );
}

@compute @workgroup_size(8, 8)
fn ssr_trace(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = vec2<u32>(params.resolution);
    if gid.x >= dims.x || gid.y >= dims.y { return; }

    let texel = vec2<i32>(gid.xy);
    let uv = (vec2<f32>(gid.xy) + 0.5) / params.resolution;

    // Read normal and roughness
    let nr = textureLoad(normal_roughness_tex, texel, 0);
    let normal = normalize(nr.xyz * 2.0 - 1.0);
    let roughness = nr.w;

    // Skip rough surfaces
    if roughness > params.roughness_threshold {
        textureStore(output_tex, texel, vec4(0.0));
        return;
    }

    // Read depth and reconstruct view position
    let depth = textureLoad(depth_tex, texel, 0).r;
    if depth >= 1.0 {
        textureStore(output_tex, texel, vec4(0.0));
        return;
    }

    let view_pos = reconstruct_view_pos(uv, depth);
    let view_normal = normal; // Already in view space from G-buffer

    // Reflect view direction
    let view_dir = normalize(view_pos);
    let reflect_dir = reflect(view_dir, view_normal);

    // Ray march in screen space
    let ray_start = project_to_screen(view_pos);
    let ray_end = project_to_screen(view_pos + reflect_dir * params.max_distance);

    var ray_pos = ray_start;
    let ray_dir = normalize(ray_end - ray_start);
    let step_size = params.stride;

    var hit = false;
    var hit_uv = vec2(0.0);

    for (var i: u32 = 0u; i < params.max_steps; i++) {
        ray_pos += ray_dir * step_size;

        // Check screen bounds
        if ray_pos.x < 0.0 || ray_pos.x >= params.resolution.x ||
           ray_pos.y < 0.0 || ray_pos.y >= params.resolution.y {
            break;
        }

        let sample_texel = vec2<i32>(ray_pos.xy);
        let sample_depth = textureLoad(depth_tex, sample_texel, 0).r;
        let sample_view = reconstruct_view_pos(ray_pos.xy / params.resolution, sample_depth);

        let ray_view = reconstruct_view_pos(ray_pos.xy / params.resolution, ray_pos.z);

        // View space is right-handed (visible z negative, farther = more
        // negative): the ray has passed behind the surface when its z is
        // *smaller* than the depth-buffer sample's.
        if ray_view.z < sample_view.z && sample_view.z - ray_view.z < params.thickness {
            hit = true;
            hit_uv = ray_pos.xy / params.resolution;
            break;
        }
    }

    if hit {
        let reflected_color = textureSampleLevel(color_tex, linear_sampler, hit_uv, 0.0).rgb;
        // Confidence based on edge proximity and roughness
        let edge_fade = 1.0 - max(
            smoothstep(0.8, 1.0, abs(hit_uv.x * 2.0 - 1.0)),
            smoothstep(0.8, 1.0, abs(hit_uv.y * 2.0 - 1.0))
        );
        let confidence = edge_fade * (1.0 - roughness / params.roughness_threshold);
        textureStore(output_tex, texel, vec4(reflected_color, confidence));
    } else {
        textureStore(output_tex, texel, vec4(0.0));
    }
}
