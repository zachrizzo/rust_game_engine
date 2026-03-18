// Software ray tracing against mesh SDFs and terrain distance fields.
//
// Marches rays through a 3D SDF atlas to find surface intersections.
// On hit, looks up the surface cache for pre-lit radiance.
// Results feed the radiance cache (diffuse) and reflection pipeline (specular).
//
// Bind group 0:
//   binding 0: trace params uniform
//   binding 1: SDF atlas (3D texture, R32Float)
//   binding 2: SDF instance data (storage buffer)
//   binding 3: surface cache atlas (2D texture, Rgba16Float)
//   binding 4: surface card data (storage buffer)
//   binding 5: output radiance (storage texture, Rgba16Float)
//   binding 6: linear sampler

struct SdfInstance {
    // World transform (4x4 matrix, column-major)
    transform_0: vec4<f32>,
    transform_1: vec4<f32>,
    transform_2: vec4<f32>,
    transform_3: vec4<f32>,
    // Inverse transform (4x4 matrix, column-major)
    inv_transform_0: vec4<f32>,
    inv_transform_1: vec4<f32>,
    inv_transform_2: vec4<f32>,
    inv_transform_3: vec4<f32>,
    // SDF bounds in local space
    bounds_min: vec4<f32>,
    bounds_max: vec4<f32>,
    // SDF atlas offset (x,y,z) and resolution (w)
    atlas_offset_res: vec4<u32>,
};

struct SurfaceCardGpu {
    center_and_entity: vec4<f32>,
    normal_and_pad: vec4<f32>,
    tangent_and_extent_x: vec4<f32>,
    bitangent_and_extent_y: vec4<f32>,
    atlas_rect: vec4<u32>,
};

struct TraceParams {
    camera_pos: vec4<f32>,
    ray_dir_tl: vec4<f32>,
    ray_dir_tr: vec4<f32>,
    ray_dir_bl: vec4<f32>,
    ray_dir_br: vec4<f32>,
    resolution: vec2<f32>,
    max_steps: u32,
    max_distance: f32,
    num_instances: u32,
    num_cards: u32,
    sdf_atlas_res: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> params: TraceParams;
@group(0) @binding(1) var sdf_atlas: texture_3d<f32>;
@group(0) @binding(2) var<storage, read> instances: array<SdfInstance>;
@group(0) @binding(3) var surface_cache: texture_2d<f32>;
@group(0) @binding(4) var<storage, read> cards: array<SurfaceCardGpu>;
@group(0) @binding(5) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(6) var linear_sampler: sampler;

fn mat4_from_instance_transform(inst: SdfInstance) -> mat4x4<f32> {
    return mat4x4(inst.transform_0, inst.transform_1, inst.transform_2, inst.transform_3);
}

fn mat4_from_instance_inv(inst: SdfInstance) -> mat4x4<f32> {
    return mat4x4(inst.inv_transform_0, inst.inv_transform_1, inst.inv_transform_2, inst.inv_transform_3);
}

fn sample_sdf(local_pos: vec3<f32>, inst: SdfInstance) -> f32 {
    let bmin = inst.bounds_min.xyz;
    let bmax = inst.bounds_max.xyz;
    let range = bmax - bmin;

    // Normalize to [0, 1] within the SDF bounds
    let uvw = (local_pos - bmin) / range;
    if any(uvw < vec3(0.0)) || any(uvw > vec3(1.0)) {
        return 999.0; // Outside bounds
    }

    // Convert to atlas texel coordinates
    let offset = vec3<f32>(inst.atlas_offset_res.xyz);
    let res = f32(inst.atlas_offset_res.w);
    let texel = offset + uvw * (res - 1.0);

    return textureSampleLevel(sdf_atlas, linear_sampler, texel / f32(params.sdf_atlas_res), 0.0).r;
}

fn trace_sdf(ray_origin: vec3<f32>, ray_dir: vec3<f32>) -> vec4<f32> {
    var t = 0.0;
    var hit_pos = vec3(0.0);
    var hit = false;

    for (var step: u32 = 0u; step < params.max_steps; step++) {
        let pos = ray_origin + ray_dir * t;

        var min_dist = params.max_distance;

        // Test all SDF instances
        for (var i: u32 = 0u; i < params.num_instances; i++) {
            let inst = instances[i];
            let inv_mat = mat4_from_instance_inv(inst);
            let local_pos = (inv_mat * vec4(pos, 1.0)).xyz;
            let d = sample_sdf(local_pos, inst);
            min_dist = min(min_dist, d);
        }

        if min_dist < 0.001 {
            hit = true;
            hit_pos = pos;
            break;
        }

        t += max(min_dist, 0.01);
        if t > params.max_distance {
            break;
        }
    }

    if !hit {
        return vec4(0.0);
    }

    // Find the closest surface card for hit lighting
    var best_dist = 999.0;
    var best_card: u32 = 0u;
    var found_card = false;

    for (var c: u32 = 0u; c < params.num_cards; c++) {
        let card = cards[c];
        let card_center = card.center_and_entity.xyz;
        let d = length(hit_pos - card_center);
        if d < best_dist {
            best_dist = d;
            best_card = c;
            found_card = true;
        }
    }

    if !found_card || best_dist > 5.0 {
        // No nearby card — return default ambient
        return vec4(0.05, 0.05, 0.06, 1.0);
    }

    // Sample surface cache at the card's atlas location
    let card = cards[best_card];
    let card_center = card.center_and_entity.xyz;
    let card_normal = card.normal_and_pad.xyz;
    let tangent = card.tangent_and_extent_x.xyz;
    let bitangent = card.bitangent_and_extent_y.xyz;
    let extent_x = card.tangent_and_extent_x.w;
    let extent_y = card.bitangent_and_extent_y.w;

    // Project hit onto card plane
    let delta = hit_pos - card_center;
    let u_coord = dot(delta, tangent) / max(extent_x, 0.001) * 0.5 + 0.5;
    let v_coord = dot(delta, bitangent) / max(extent_y, 0.001) * 0.5 + 0.5;

    let atlas_rect = card.atlas_rect;
    let atlas_dims = vec2<f32>(textureDimensions(surface_cache));
    let sample_uv = (vec2<f32>(atlas_rect.xy) + vec2(
        clamp(u_coord, 0.0, 1.0) * f32(atlas_rect.z),
        clamp(v_coord, 0.0, 1.0) * f32(atlas_rect.w)
    )) / atlas_dims;

    let cached_radiance = textureSampleLevel(surface_cache, linear_sampler, sample_uv, 0.0).rgb;
    return vec4(cached_radiance, 1.0);
}

@compute @workgroup_size(8, 8)
fn sdf_trace_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = vec2<u32>(params.resolution);
    if gid.x >= dims.x || gid.y >= dims.y { return; }

    let uv = (vec2<f32>(gid.xy) + 0.5) / params.resolution;

    // Bilinear interpolation of corner ray directions for this pixel
    let dir_top = mix(params.ray_dir_tl.xyz, params.ray_dir_tr.xyz, uv.x);
    let dir_bot = mix(params.ray_dir_bl.xyz, params.ray_dir_br.xyz, uv.x);
    let ray_dir = normalize(mix(dir_top, dir_bot, uv.y));

    let result = trace_sdf(params.camera_pos.xyz, ray_dir);
    textureStore(output_tex, vec2<i32>(gid.xy), result);
}
