// Volumetric fog via ray marching with shadow-aware light scattering.
// Produces inscattered light and transmittance per pixel.

struct VolumetricFogParams {
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    light_color: vec4<f32>,
    light_view_proj: mat4x4<f32>,
    fog_color: vec4<f32>,
    // x=density, y=height_falloff, z=scattering, w=phase_g
    fog_params: vec4<f32>,
    // x=step_count, y=max_distance, z=near, w=far
    ray_params: vec4<f32>,
    resolution: vec2<f32>,
    frame_index: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> params: VolumetricFogParams;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_map: texture_depth_2d;
@group(0) @binding(3) var shadow_sampler: sampler_comparison;
@group(0) @binding(4) var output_tex: texture_storage_2d<rgba16float, write>;

// Henyey-Greenstein phase function
fn phase_hg(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = 1.0 + g2 - 2.0 * g * cos_theta;
    return (1.0 - g2) / (4.0 * 3.14159265 * pow(denom, 1.5));
}

// Exponential height fog density
fn fog_density(world_pos: vec3<f32>) -> f32 {
    let base_density = params.fog_params.x;
    let height_falloff = params.fog_params.y;
    return base_density * exp(-height_falloff * max(world_pos.y, 0.0));
}

// Check shadow at world position
fn sample_shadow(world_pos: vec3<f32>) -> f32 {
    let light_clip = params.light_view_proj * vec4(world_pos, 1.0);
    let light_ndc = light_clip.xyz / light_clip.w;
    let shadow_uv = vec2(light_ndc.x * 0.5 + 0.5, -light_ndc.y * 0.5 + 0.5);
    let shadow_depth = light_ndc.z;

    if shadow_uv.x < 0.0 || shadow_uv.x > 1.0 || shadow_uv.y < 0.0 || shadow_uv.y > 1.0 {
        return 1.0;
    }

    return textureSampleCompare(shadow_map, shadow_sampler, shadow_uv, shadow_depth - 0.003);
}

fn reconstruct_world_pos(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec4(uv * 2.0 - 1.0, depth, 1.0);
    let world = params.inv_view_proj * ndc;
    return world.xyz / world.w;
}

@compute @workgroup_size(8, 8)
fn volumetric_fog_march(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = vec2<u32>(params.resolution);
    if gid.x >= dims.x || gid.y >= dims.y { return; }

    let texel = vec2<i32>(gid.xy);
    let uv = (vec2<f32>(gid.xy) + 0.5) / params.resolution;

    // Read scene depth
    let scene_depth = textureLoad(depth_tex, texel, 0);
    let scene_world = reconstruct_world_pos(uv, scene_depth);

    let camera_pos = params.camera_pos.xyz;
    let ray_dir = normalize(scene_world - camera_pos);
    let ray_length = min(length(scene_world - camera_pos), params.ray_params.y);

    let step_count = u32(params.ray_params.x);
    let step_size = ray_length / f32(step_count);

    // Temporal jitter: offset ray start by a fraction of step size
    let jitter = fract(f32(params.frame_index) * 0.618033988749895);

    let light_dir = normalize(-params.light_dir.xyz);
    let scattering = params.fog_params.z;
    let phase_g = params.fog_params.w;

    var inscattered = vec3(0.0);
    var transmittance = 1.0;

    for (var i: u32 = 0u; i < step_count; i++) {
        let t = (f32(i) + jitter) * step_size;
        let sample_pos = camera_pos + ray_dir * t;

        // Fog density at this position
        let density = fog_density(sample_pos);
        if density < 0.0001 { continue; }

        // Extinction for this step
        let extinction = density * step_size;
        let step_transmittance = exp(-extinction);

        // In-scattering: how much light reaches this point
        let shadow = sample_shadow(sample_pos);
        let cos_theta = dot(ray_dir, light_dir);
        let phase = phase_hg(cos_theta, phase_g);

        let light_contribution = params.light_color.rgb * params.light_color.w * shadow * phase * scattering;
        let ambient_contribution = params.fog_color.rgb * 0.1;

        // Integrate: inscattered light attenuated by remaining transmittance
        let step_light = (light_contribution + ambient_contribution) * density * step_size;
        inscattered += transmittance * step_light;
        transmittance *= step_transmittance;

        // Early termination
        if transmittance < 0.01 { break; }
    }

    // Output: RGB = inscattered light, A = transmittance
    textureStore(output_tex, texel, vec4(inscattered, transmittance));
}

// Composite pass: blend volumetric fog over the scene
// final_color = scene_color * transmittance + inscattered_light
@compute @workgroup_size(8, 8)
fn volumetric_fog_composite(@builtin(global_invocation_id) gid: vec3<u32>) {
    // This would read the fog result and the scene HDR, and composite.
    // For now, this entry point documents the intended composite logic.
    return;
}
