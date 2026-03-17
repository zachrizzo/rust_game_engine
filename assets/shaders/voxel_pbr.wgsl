// Voxel PBR shader with triplanar texture projection.
// Samples albedo, normal, and ARM (AO/Roughness/Metallic) texture arrays
// using the per-vertex material_id, then applies Cook-Torrance BRDF with
// shadow mapping.  Outputs linear HDR (Rgba16Float).

const PI: f32 = 3.14159265359;

// ---- Bind group 0: Frame uniforms + shadow map ----------------------------
struct FrameUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    light_color: vec4<f32>,
    ambient: vec4<f32>,
    light_view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;

// ---- Bind group 1: Object uniforms ----------------------------------------
struct ObjectUniforms {
    model: mat4x4<f32>,
    normal_matrix: mat4x4<f32>,
    base_color: vec4<f32>,
    material_params: vec4<f32>,
};

@group(1) @binding(0) var<uniform> object: ObjectUniforms;

// ---- Bind group 2: Voxel texture arrays -----------------------------------
@group(2) @binding(0) var albedo_array: texture_2d_array<f32>;
@group(2) @binding(1) var normal_array: texture_2d_array<f32>;
@group(2) @binding(2) var arm_array: texture_2d_array<f32>;
@group(2) @binding(3) var material_sampler: sampler;

struct GpuMaterialData {
    color: vec4<f32>,
    metallic: f32,
    roughness: f32,
    texture_scale: f32,
    has_textures: u32,
};
@group(2) @binding(4) var<storage, read> materials: array<GpuMaterialData>;

// ---- Vertex I/O -----------------------------------------------------------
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
};

// ---- Triplanar sampling ---------------------------------------------------

fn triplanar_sample(
    tex: texture_2d_array<f32>,
    tex_sampler: sampler,
    world_pos: vec3<f32>,
    normal: vec3<f32>,
    layer: i32,
    scale: f32,
) -> vec4<f32> {
    let blend = pow(abs(normal), vec3(4.0));
    let b = blend / (blend.x + blend.y + blend.z + 1e-6);

    let col_x = textureSample(tex, tex_sampler, world_pos.yz * scale, layer);
    let col_y = textureSample(tex, tex_sampler, world_pos.xz * scale, layer);
    let col_z = textureSample(tex, tex_sampler, world_pos.xy * scale, layer);

    return col_x * b.x + col_y * b.y + col_z * b.z;
}

fn triplanar_normal(
    tex: texture_2d_array<f32>,
    tex_sampler: sampler,
    world_pos: vec3<f32>,
    normal: vec3<f32>,
    layer: i32,
    scale: f32,
) -> vec3<f32> {
    let blend = pow(abs(normal), vec3(4.0));
    let b = blend / (blend.x + blend.y + blend.z + 1e-6);

    // Sample tangent-space normals per axis
    let tn_x = textureSample(tex, tex_sampler, world_pos.yz * scale, layer).xyz * 2.0 - 1.0;
    let tn_y = textureSample(tex, tex_sampler, world_pos.xz * scale, layer).xyz * 2.0 - 1.0;
    let tn_z = textureSample(tex, tex_sampler, world_pos.xy * scale, layer).xyz * 2.0 - 1.0;

    // Whiteout blending: swizzle tangent normals into world space per axis
    let n_x = vec3(tn_x.z * sign(normal.x), tn_x.y, tn_x.x);
    let n_y = vec3(tn_y.x, tn_y.z * sign(normal.y), tn_y.y);
    let n_z = vec3(tn_z.x, tn_z.y, tn_z.z * sign(normal.z));

    return normalize(n_x * b.x + n_y * b.y + n_z * b.z);
}

// ---- BRDF helpers (Cook-Torrance) -----------------------------------------

fn D_GGX(NdotH: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = NdotH * NdotH * (a2 - 1.0) + 1.0;
    return a2 / (PI * denom * denom);
}

fn F_Schlick(cosTheta: f32, F0: vec3<f32>) -> vec3<f32> {
    return F0 + (1.0 - F0) * pow(clamp(1.0 - cosTheta, 0.0, 1.0), 5.0);
}

fn G_SmithGGX(NdotV: f32, NdotL: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    let ggx1 = NdotV / (NdotV * (1.0 - k) + k);
    let ggx2 = NdotL / (NdotL * (1.0 - k) + k);
    return ggx1 * ggx2;
}

// ---- Shadow ---------------------------------------------------------------

fn calc_shadow(world_pos: vec3<f32>) -> f32 {
    let light_clip = frame.light_view_proj * vec4<f32>(world_pos, 1.0);
    let light_ndc = light_clip.xyz / light_clip.w;
    let shadow_uv = vec2<f32>(light_ndc.x * 0.5 + 0.5, -light_ndc.y * 0.5 + 0.5);
    let shadow_depth = light_ndc.z;

    if shadow_uv.x < 0.0 || shadow_uv.x > 1.0 || shadow_uv.y < 0.0 || shadow_uv.y > 1.0 {
        return 1.0;
    }

    let texel_size = 1.0 / 1024.0;
    let bias = 0.002;
    var shadow = 0.0;
    shadow += textureSampleCompare(shadow_map, shadow_sampler, shadow_uv + vec2<f32>(-texel_size, -texel_size), shadow_depth - bias);
    shadow += textureSampleCompare(shadow_map, shadow_sampler, shadow_uv + vec2<f32>( texel_size, -texel_size), shadow_depth - bias);
    shadow += textureSampleCompare(shadow_map, shadow_sampler, shadow_uv + vec2<f32>(-texel_size,  texel_size), shadow_depth - bias);
    shadow += textureSampleCompare(shadow_map, shadow_sampler, shadow_uv + vec2<f32>( texel_size,  texel_size), shadow_depth - bias);
    return shadow / 4.0;
}

// ---- Vertex shader --------------------------------------------------------

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let world_pos = (object.model * vec4<f32>(in.position, 1.0)).xyz;
    let world_normal = normalize((object.normal_matrix * vec4<f32>(in.normal, 0.0)).xyz);

    var out: VertexOutput;
    out.clip_position = frame.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    out.world_normal = world_normal;
    out.uv = in.uv;
    out.vert_color = in.color;
    out.material_id = in.material_id;
    return out;
}

// ---- Fragment shader ------------------------------------------------------

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let N_geom = normalize(in.world_normal);
    let V = normalize(frame.camera_pos.xyz - in.world_pos);
    let L = normalize(-frame.light_dir.xyz);
    let H = normalize(L + V);
    let mat = materials[in.material_id];

    // --- Sample PBR textures via triplanar projection ----------------------
    var albedo: vec3<f32>;
    var N: vec3<f32>;
    var metallic: f32;
    var roughness: f32;

    if (mat.has_textures & 1u) != 0u {
        albedo = triplanar_sample(albedo_array, material_sampler, in.world_pos, N_geom, i32(in.material_id), mat.texture_scale).rgb;
    } else {
        let vc = in.vert_color;
        albedo = select(mat.color.rgb, vc, length(vc) > 0.01);
    }

    if (mat.has_textures & 2u) != 0u {
        N = triplanar_normal(normal_array, material_sampler, in.world_pos, N_geom, i32(in.material_id), mat.texture_scale);
    } else {
        N = N_geom;
    }

    if (mat.has_textures & 4u) != 0u {
        let arm = triplanar_sample(arm_array, material_sampler, in.world_pos, N_geom, i32(in.material_id), mat.texture_scale);
        roughness = arm.g;
        metallic = arm.b;
    } else {
        roughness = mat.roughness;
        metallic = mat.metallic;
    }

    roughness = clamp(roughness, 0.04, 1.0);

    // --- Cook-Torrance BRDF ------------------------------------------------
    let NdotL = max(dot(N, L), 0.0);
    let NdotV = max(dot(N, V), 0.001);
    let NdotH = max(dot(N, H), 0.0);
    let HdotV = max(dot(H, V), 0.0);

    let F0 = mix(vec3<f32>(0.04), albedo, metallic);

    let D = D_GGX(NdotH, roughness);
    let F = F_Schlick(HdotV, F0);
    let G = G_SmithGGX(NdotV, NdotL, roughness);

    let numerator = D * G;
    let denominator = max(4.0 * NdotV * NdotL, 0.001);
    let specular_brdf = vec3<f32>(numerator / denominator) * F;

    let kD = (vec3<f32>(1.0) - F) * (1.0 - metallic);
    let diffuse_brdf = kD * albedo / PI;

    // --- Shadow ------------------------------------------------------------
    let shadow = calc_shadow(in.world_pos);

    // --- Direct lighting (modulated by shadow) -----------------------------
    let radiance = frame.light_color.rgb * frame.light_color.a;
    let direct = (diffuse_brdf + specular_brdf) * radiance * NdotL * shadow;

    // --- Ambient (not affected by shadow) ----------------------------------
    let ambient_color = frame.ambient.rgb * frame.ambient.a * albedo;

    var color = direct + ambient_color;

    // --- Fog ---------------------------------------------------------------
    let dist = length(frame.camera_pos.xyz - in.world_pos);
    let fog_factor = 1.0 - exp(-dist * 0.005);
    let fog_color = vec3<f32>(0.5, 0.6, 0.8);
    color = mix(color, fog_color, clamp(fog_factor, 0.0, 1.0));

    return vec4<f32>(color, 1.0);
}
