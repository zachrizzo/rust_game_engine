// Screen-Space Diffuse Global Illumination (SSGI)
//
// Casts short-range rays in screen space to gather nearby indirect diffuse
// lighting. Uses the same Hi-Z depth infrastructure as SSR.
//
// Bind group 0:
//   binding 0: SSGI params uniform
//   binding 1: Hi-Z depth texture (mip 0)
//   binding 2: Normal+Roughness texture (rgba16float, xyz=normal, w=roughness)
//   binding 3: HDR color texture (to sample bounced light)
//   binding 4: SSGI output (storage texture, rgba16float)
//   binding 5: linear sampler

struct SsgiParams {
    inv_proj: mat4x4<f32>,
    proj: mat4x4<f32>,
    resolution: vec2<f32>,
    max_steps: u32,
    max_distance: f32,
    thickness: f32,
    num_directions: u32,
    intensity: f32,
    frame_index: u32,
};

@group(0) @binding(0) var<uniform> params: SsgiParams;
@group(0) @binding(1) var depth_tex: texture_2d<f32>;
@group(0) @binding(2) var normal_roughness_tex: texture_2d<f32>;
@group(0) @binding(3) var color_tex: texture_2d<f32>;
@group(0) @binding(4) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(5) var linear_sampler: sampler;

const PI: f32 = 3.14159265359;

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

// Simple hash for per-pixel random rotation
fn hash_u32(x: u32) -> f32 {
    var h = x;
    h = h ^ (h >> 16u);
    h = h * 0x45d9f3bu;
    h = h ^ (h >> 16u);
    return f32(h & 0xFFFFu) / 65535.0;
}

@compute @workgroup_size(8, 8)
fn ssgi_trace(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = vec2<u32>(params.resolution);
    if gid.x >= dims.x || gid.y >= dims.y { return; }

    let texel = vec2<i32>(gid.xy);
    let uv = (vec2<f32>(gid.xy) + 0.5) / params.resolution;

    // Read normal
    let nr = textureLoad(normal_roughness_tex, texel, 0);
    let normal = normalize(nr.xyz * 2.0 - 1.0);

    // Read depth
    let depth = textureLoad(depth_tex, texel, 0).r;
    if depth >= 1.0 {
        textureStore(output_tex, texel, vec4(0.0));
        return;
    }

    let view_pos = reconstruct_view_pos(uv, depth);

    // Per-pixel random rotation based on position and frame
    let pixel_hash = hash_u32(gid.x + gid.y * dims.x + params.frame_index * 7919u);
    let angle_offset = pixel_hash * 2.0 * PI;

    var accumulated = vec3(0.0);
    var weight_sum = 0.0;

    let num_dirs = params.num_directions;
    for (var d: u32 = 0u; d < num_dirs; d++) {
        // Evenly spaced directions around the hemisphere, rotated per pixel
        let angle = (f32(d) / f32(num_dirs)) * 2.0 * PI + angle_offset;
        let dir_2d = vec2(cos(angle), sin(angle));

        // Create a 3D direction: hemisphere around the normal
        // Use the 2D direction to create a tangent-space ray
        let ray_dir_view = normalize(vec3(dir_2d * 0.5, -0.5));

        let ray_start = project_to_screen(view_pos);
        let ray_end = project_to_screen(view_pos + ray_dir_view * params.max_distance);
        let ray_step = normalize(ray_end - ray_start) * 2.0;

        var ray_pos = ray_start;
        var hit = false;
        var hit_color = vec3(0.0);

        for (var s: u32 = 0u; s < params.max_steps; s++) {
            ray_pos += ray_step;

            if ray_pos.x < 0.0 || ray_pos.x >= params.resolution.x ||
               ray_pos.y < 0.0 || ray_pos.y >= params.resolution.y {
                break;
            }

            let sample_texel = vec2<i32>(ray_pos.xy);
            let sample_depth = textureLoad(depth_tex, sample_texel, 0).r;
            let sample_view = reconstruct_view_pos(ray_pos.xy / params.resolution, sample_depth);
            let ray_view = reconstruct_view_pos(ray_pos.xy / params.resolution, ray_pos.z);

            // Right-handed view space: ray passes behind the surface when its
            // z is smaller (more negative) than the depth sample's.
            if ray_view.z < sample_view.z && sample_view.z - ray_view.z < params.thickness {
                let hit_uv = ray_pos.xy / params.resolution;
                hit_color = textureSampleLevel(color_tex, linear_sampler, hit_uv, 0.0).rgb;

                // Weight by cosine of angle between normal and direction to hit
                let hit_view_pos = sample_view;
                let dir_to_hit = normalize(hit_view_pos - view_pos);
                let cos_theta = max(dot(normal, dir_to_hit), 0.0);
                let dist = length(hit_view_pos - view_pos);
                let falloff = 1.0 / (1.0 + dist * dist);

                accumulated += hit_color * cos_theta * falloff;
                weight_sum += 1.0;
                hit = true;
                break;
            }
        }
    }

    var result = vec3(0.0);
    if weight_sum > 0.0 {
        result = accumulated / weight_sum * params.intensity;
    }

    textureStore(output_tex, texel, vec4(result, 1.0));
}
