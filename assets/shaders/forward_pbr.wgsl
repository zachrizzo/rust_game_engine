const PI: f32 = 3.14159265359;

struct FrameUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    light_color: vec4<f32>,
    ambient: vec4<f32>,
    light_view_proj: mat4x4<f32>,
    prev_view_proj: mat4x4<f32>,
};

struct ObjectUniforms {
    model: mat4x4<f32>,
    normal_matrix: mat4x4<f32>,
    base_color: vec4<f32>,
    // x = metallic, y = roughness, z = unused, w = unused
    material_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;
@group(1) @binding(0) var<uniform> object: ObjectUniforms;

// Voxel texture arrays (group 2) — declared for pipeline validation;
// actual sampling will be added in a future task.
@group(2) @binding(0) var albedo_array: texture_2d_array<f32>;
@group(2) @binding(1) var normal_array: texture_2d_array<f32>;
@group(2) @binding(2) var arm_array: texture_2d_array<f32>;
@group(2) @binding(3) var material_sampler: sampler;

struct GpuMaterialData {
    color: vec4<f32>,
    metallic: f32,
    roughness: f32,
    texture_scale: f32,
    packed_bits: u32,
    detail_fade_start: f32,
    detail_fade_end: f32,
    emissive_g: f32,
    emissive_b: f32,
};
@group(2) @binding(4) var<storage, read> materials: array<GpuMaterialData>;

const MATERIAL_TEXTURE_MASK: u32 = 0xFFu;
const MATERIAL_FLAG_CONTRIBUTES_GI: u32 = 1u;
const MATERIAL_FLAG_RECEIVES_GI: u32 = 2u;
const MATERIAL_FLAG_RECEIVES_REFLECTIONS: u32 = 4u;
const MATERIAL_FLAG_EMISSIVE: u32 = 8u;

fn material_texture_bits(mat: GpuMaterialData) -> u32 {
    return mat.packed_bits & MATERIAL_TEXTURE_MASK;
}

fn material_surface_flags(mat: GpuMaterialData) -> u32 {
    return mat.packed_bits >> 8u;
}

fn material_has_flag(mat: GpuMaterialData, flag: u32) -> bool {
    return (material_surface_flags(mat) & flag) != 0u;
}

fn material_emissive(mat: GpuMaterialData) -> vec3<f32> {
    return vec3<f32>(mat.color.a, mat.emissive_g, mat.emissive_b);
}

// IBL textures (group 2, bindings 5-8)
@group(2) @binding(5) var irradiance_map: texture_cube<f32>;
@group(2) @binding(6) var prefiltered_map: texture_cube<f32>;
@group(2) @binding(7) var brdf_lut: texture_2d<f32>;
@group(2) @binding(8) var ibl_sampler: sampler;

// Multi-light storage buffer (group 3)
struct GpuLightData {
    position_range: vec4<f32>,
    direction_type: vec4<f32>,
    color_intensity: vec4<f32>,
    spot_params: vec4<f32>,
};

struct LightBufferHeader {
    dir_count: u32,
    point_count: u32,
    spot_count: u32,
    total_count: u32,
};

struct LightBuffer {
    header: LightBufferHeader,
    lights: array<GpuLightData>,
};

@group(3) @binding(0) var<storage, read> light_buffer: LightBuffer;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec3<f32>,
    @location(4) material_id: u32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) vert_color: vec3<f32>,
    @location(4) @interpolate(flat) material_id: u32,
    @location(5) curr_ndc: vec4<f32>,
    @location(6) prev_ndc: vec4<f32>,
};

struct FragmentOutput {
    @location(0) color: vec4<f32>,
    @location(1) normal_roughness: vec4<f32>,
    @location(2) motion: vec2<f32>,
};

// GGX/Trowbridge-Reitz Normal Distribution Function
fn D_GGX(NdotH: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = NdotH * NdotH * (a2 - 1.0) + 1.0;
    return a2 / (PI * denom * denom);
}

// Schlick Fresnel approximation
fn F_Schlick(cosTheta: f32, F0: vec3<f32>) -> vec3<f32> {
    return F0 + (1.0 - F0) * pow(clamp(1.0 - cosTheta, 0.0, 1.0), 5.0);
}

// Smith GGX Geometry function (direct lighting)
fn G_SmithGGX(NdotV: f32, NdotL: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    let ggx1 = NdotV / (NdotV * (1.0 - k) + k);
    let ggx2 = NdotL / (NdotL * (1.0 - k) + k);
    return ggx1 * ggx2;
}

// Poisson disk samples for PCSS soft shadow sampling (16 taps)
const POISSON_16: array<vec2<f32>, 16> = array<vec2<f32>, 16>(
    vec2(-0.94201624, -0.39906216),
    vec2(0.94558609, -0.76890725),
    vec2(-0.09418410, -0.92938870),
    vec2(0.34495938, 0.29387760),
    vec2(-0.91588581, 0.45771432),
    vec2(-0.81544232, -0.87912464),
    vec2(-0.38277543, 0.27676845),
    vec2(0.97484398, 0.75648379),
    vec2(0.44323325, -0.97511554),
    vec2(0.53742981, -0.47373420),
    vec2(-0.26496911, -0.41893023),
    vec2(0.79197514, 0.19090188),
    vec2(-0.24188840, 0.99706507),
    vec2(-0.81409955, 0.91437590),
    vec2(0.19984126, 0.78641367),
    vec2(0.14383161, -0.14100790),
);

// PCSS soft shadow: 16-sample Poisson disk with distance-based filter radius.
// Shadows are sharp near contact and softer at distance from the occluder.
fn calc_shadow(world_pos: vec3<f32>) -> f32 {
    let light_clip = frame.light_view_proj * vec4<f32>(world_pos, 1.0);
    let light_ndc = light_clip.xyz / light_clip.w;
    // Convert from NDC [-1,1] to texture UV [0,1]
    let shadow_uv = vec2<f32>(light_ndc.x * 0.5 + 0.5, -light_ndc.y * 0.5 + 0.5);
    let depth = light_ndc.z; // already [0,1] in wgpu

    // Out-of-bounds check — no shadow outside the shadow map
    if shadow_uv.x < 0.0 || shadow_uv.x > 1.0 || shadow_uv.y < 0.0 || shadow_uv.y > 1.0 {
        return 1.0;
    }

    // Soft shadow radius scales with depth: larger depth = farther from
    // light = wider penumbra. light_size controls apparent source size.
    let light_size = 0.02;
    let filter_radius = light_size * max(depth, 0.001);
    let bias = 0.002;

    var shadow = 0.0;
    for (var i = 0; i < 16; i++) {
        let offset = POISSON_16[i] * filter_radius;
        shadow += textureSampleCompare(shadow_map, shadow_sampler, shadow_uv + offset, depth - bias);
    }
    return shadow / 16.0;
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let world_pos = (object.model * vec4<f32>(in.position, 1.0)).xyz;
    let world_normal = normalize((object.normal_matrix * vec4<f32>(in.normal, 0.0)).xyz);

    let curr_clip = frame.view_proj * vec4<f32>(world_pos, 1.0);
    let prev_clip = frame.prev_view_proj * vec4<f32>(world_pos, 1.0);

    var out: VertexOutput;
    out.clip_position = curr_clip;
    out.world_pos = world_pos;
    out.world_normal = world_normal;
    out.uv = in.uv;
    out.vert_color = in.color;
    out.material_id = in.material_id;
    out.curr_ndc = curr_clip;
    out.prev_ndc = prev_clip;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> FragmentOutput {
    let N = normalize(in.world_normal);
    let V = normalize(frame.camera_pos.xyz - in.world_pos);

    let metallic = object.material_params.x;
    let roughness = clamp(object.material_params.y, 0.04, 1.0);
    let albedo = select(object.base_color.rgb, in.vert_color, length(in.vert_color) > 0.01);

    let NdotV = max(dot(N, V), 0.001);

    // F0: dielectric = 0.04, metallic = albedo
    let F0 = mix(vec3<f32>(0.04), albedo, metallic);

    // Accumulated outgoing radiance from all lights
    var lo = vec3<f32>(0.0, 0.0, 0.0);

    // --- Directional light (from FrameUniforms, with shadow mapping) ---
    {
        let L = normalize(-frame.light_dir.xyz);
        let H = normalize(L + V);
        let NdotL = max(dot(N, L), 0.0);
        let NdotH = max(dot(N, H), 0.0);
        let HdotV = max(dot(H, V), 0.0);

        let D = D_GGX(NdotH, roughness);
        let F = F_Schlick(HdotV, F0);
        let G = G_SmithGGX(NdotV, NdotL, roughness);

        let numerator = D * G;
        let denominator = max(4.0 * NdotV * NdotL, 0.001);
        let specular_brdf = vec3<f32>(numerator / denominator) * F;

        let kD = (vec3<f32>(1.0) - F) * (1.0 - metallic);
        let diffuse_brdf = kD * albedo / PI;

        let shadow = calc_shadow(in.world_pos);
        let radiance = frame.light_color.rgb * frame.light_color.a;
        lo += (diffuse_brdf + specular_brdf) * radiance * NdotL * shadow;
    }

    // --- Point lights from storage buffer ---
    let dir_count = light_buffer.header.dir_count;
    let point_count = light_buffer.header.point_count;
    let spot_count = light_buffer.header.spot_count;

    for (var li: u32 = dir_count; li < dir_count + point_count; li++) {
        let light = light_buffer.lights[li];
        let light_vec = light.position_range.xyz - in.world_pos;
        let dist = length(light_vec);
        let range = light.position_range.w;
        if dist > range { continue; }

        let L = light_vec / dist;
        // Smooth distance attenuation (Unreal-style)
        let d_over_r = dist / range;
        let atten = saturate(1.0 - d_over_r * d_over_r * d_over_r * d_over_r);
        let attenuation = atten * atten * light.color_intensity.w;

        let H = normalize(L + V);
        let NdotL_p = max(dot(N, L), 0.0);
        let NdotH_p = max(dot(N, H), 0.0);
        let HdotV_p = max(dot(H, V), 0.0);

        let D_p = D_GGX(NdotH_p, roughness);
        let F_p = F_Schlick(HdotV_p, F0);
        let G_p = G_SmithGGX(NdotV, NdotL_p, roughness);
        let spec_p = vec3<f32>(D_p * G_p / max(4.0 * NdotV * NdotL_p, 0.001)) * F_p;
        let kD_p = (vec3<f32>(1.0) - F_p) * (1.0 - metallic);

        lo += (kD_p * albedo / PI + spec_p) * light.color_intensity.rgb * attenuation * NdotL_p;
    }

    // --- Spot lights from storage buffer ---
    for (var li: u32 = dir_count + point_count; li < dir_count + point_count + spot_count; li++) {
        let light = light_buffer.lights[li];
        let light_vec = light.position_range.xyz - in.world_pos;
        let dist = length(light_vec);
        let range = light.position_range.w;
        if dist > range { continue; }

        let L = light_vec / dist;
        let cos_angle = dot(-L, normalize(light.direction_type.xyz));
        let cone = smoothstep(light.spot_params.y, light.spot_params.x, cos_angle);
        if cone <= 0.0 { continue; }

        let d_over_r = dist / range;
        let atten = saturate(1.0 - d_over_r * d_over_r * d_over_r * d_over_r);
        let attenuation = atten * atten * cone * light.color_intensity.w;

        let H = normalize(L + V);
        let NdotL_s = max(dot(N, L), 0.0);
        let NdotH_s = max(dot(N, H), 0.0);
        let HdotV_s = max(dot(H, V), 0.0);

        let D_s = D_GGX(NdotH_s, roughness);
        let F_s = F_Schlick(HdotV_s, F0);
        let G_s = G_SmithGGX(NdotV, NdotL_s, roughness);
        let spec_s = vec3<f32>(D_s * G_s / max(4.0 * NdotV * NdotL_s, 0.001)) * F_s;
        let kD_s = (vec3<f32>(1.0) - F_s) * (1.0 - metallic);

        lo += (kD_s * albedo / PI + spec_s) * light.color_intensity.rgb * attenuation * NdotL_s;
    }

    // Ambient (not affected by shadow)
    let ambient_term = frame.ambient.rgb * frame.ambient.a * albedo;

    var color = ambient_term + lo;

    // Fog: fade distant objects to sky horizon color
    let dist = length(frame.camera_pos.xyz - in.world_pos);
    let fog_factor = 1.0 - exp(-dist * 0.005);
    let fog_color = vec3<f32>(0.5, 0.6, 0.8);
    color = mix(color, fog_color, clamp(fog_factor, 0.0, 1.0));

    // Motion vectors: difference in screen UV between current and previous frame
    let curr_uv = in.curr_ndc.xy / in.curr_ndc.w * 0.5 + 0.5;
    let prev_uv = in.prev_ndc.xy / in.prev_ndc.w * 0.5 + 0.5;
    let motion = curr_uv - prev_uv;

    var out: FragmentOutput;
    out.color = vec4<f32>(color, object.base_color.a);
    out.normal_roughness = vec4<f32>(N * 0.5 + 0.5, roughness);
    out.motion = motion;
    return out;
}
