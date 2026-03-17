// Forward PBR shader — Cook-Torrance BRDF + cascaded shadow maps.

const PI: f32 = 3.14159265359;
const MAX_CASCADES: u32 = 4u;

struct FrameUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    light_color: vec4<f32>,
    ambient: vec4<f32>,
};

struct ObjectUniforms {
    model: mat4x4<f32>,
    normal_matrix: mat4x4<f32>,
    base_color: vec4<f32>,
    // x = metallic, y = roughness, z = unused, w = unused
    material_params: vec4<f32>,
};

struct ShadowUniforms {
    cascade_view_proj: array<mat4x4<f32>, 4>,
    cascade_splits: vec4<f32>,
    shadow_params: vec4<f32>,  // x = cascade_count, y = bias, z = normal_bias, w = enabled
    shadow_params2: vec4<f32>, // x = light_size (PCSS), y = quality (0=Hard, 1=PCF, 2=PCSS), z = 0, w = 0
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(1) @binding(0) var<uniform> object: ObjectUniforms;

// Shadow bindings (group 2) — optional, only bound when shadows are enabled.
@group(2) @binding(0) var<uniform> shadow: ShadowUniforms;
@group(2) @binding(1) var shadow_map: texture_depth_2d_array;
@group(2) @binding(2) var shadow_sampler: sampler_comparison;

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

// ---------- Cook-Torrance BRDF ----------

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

// ---------- Vertex shader ----------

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

// ---------- Fragment shader ----------

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let N = normalize(in.world_normal);
    let V = normalize(frame.camera_pos.xyz - in.world_pos);
    let L = normalize(-frame.light_dir.xyz);
    let H = normalize(L + V);

    let metallic = object.material_params.x;
    let roughness = clamp(object.material_params.y, 0.04, 1.0);
    let albedo = select(object.base_color.rgb, in.vert_color, length(in.vert_color) > 0.01);

    let NdotL = max(dot(N, L), 0.0);
    let NdotV = max(dot(N, V), 0.001);
    let NdotH = max(dot(N, H), 0.0);
    let HdotV = max(dot(H, V), 0.0);

    // F0: dielectric = 0.04, metallic = albedo
    let F0 = mix(vec3<f32>(0.04), albedo, metallic);

    // Cook-Torrance specular BRDF
    let D = D_GGX(NdotH, roughness);
    let F = F_Schlick(HdotV, F0);
    let G = G_SmithGGX(NdotV, NdotL, roughness);

    let numerator = D * G;
    let denominator = max(4.0 * NdotV * NdotL, 0.001);
    let specular_brdf = vec3<f32>(numerator / denominator) * F;

    // Diffuse: energy conservation — metals have no diffuse
    let kD = (vec3<f32>(1.0) - F) * (1.0 - metallic);
    let diffuse_brdf = kD * albedo / PI;

    // Direct lighting
    let radiance = frame.light_color.rgb * frame.light_color.a;
    let direct = (diffuse_brdf + specular_brdf) * radiance * NdotL;

    // Ambient
    let ambient = frame.ambient.rgb * frame.ambient.a * albedo;

    let color = direct + ambient;
    return vec4<f32>(color, object.base_color.a);
}

// ---------- Fragment shader with shadows ----------

@fragment
fn fs_main_shadowed(in: VertexOutput) -> @location(0) vec4<f32> {
    let N = normalize(in.world_normal);
    let V = normalize(frame.camera_pos.xyz - in.world_pos);
    let L = normalize(-frame.light_dir.xyz);
    let H = normalize(L + V);

    let metallic = object.material_params.x;
    let roughness = clamp(object.material_params.y, 0.04, 1.0);
    let albedo = select(object.base_color.rgb, in.vert_color, length(in.vert_color) > 0.01);

    let NdotL = max(dot(N, L), 0.0);
    let NdotV = max(dot(N, V), 0.001);
    let NdotH = max(dot(N, H), 0.0);
    let HdotV = max(dot(H, V), 0.0);

    // F0: dielectric = 0.04, metallic = albedo
    let F0 = mix(vec3<f32>(0.04), albedo, metallic);

    // Cook-Torrance specular BRDF
    let D = D_GGX(NdotH, roughness);
    let F = F_Schlick(HdotV, F0);
    let G = G_SmithGGX(NdotV, NdotL, roughness);

    let numerator = D * G;
    let denominator = max(4.0 * NdotV * NdotL, 0.001);
    let specular_brdf = vec3<f32>(numerator / denominator) * F;

    // Diffuse: energy conservation
    let kD = (vec3<f32>(1.0) - F) * (1.0 - metallic);
    let diffuse_brdf = kD * albedo / PI;

    // Shadow factor
    let shadow_factor = calculate_shadow(in.world_pos, in.clip_position.z);

    // Direct lighting with shadow
    let radiance = frame.light_color.rgb * frame.light_color.a;
    let direct = (diffuse_brdf + specular_brdf) * radiance * NdotL * shadow_factor;

    // Ambient (not shadowed)
    let ambient = frame.ambient.rgb * frame.ambient.a * albedo;

    let color = direct + ambient;
    return vec4<f32>(color, object.base_color.a);
}

// ---------- Shadow sampling ----------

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

fn calculate_shadow(world_pos: vec3<f32>, frag_depth: f32) -> f32 {
    let cascade_count = u32(shadow.shadow_params.x);
    let bias = shadow.shadow_params.y;
    let light_size = shadow.shadow_params2.x;
    let quality = shadow.shadow_params2.y;

    // Select cascade based on fragment depth
    var cascade_index: u32 = 0u;
    for (var i: u32 = 0u; i < cascade_count; i = i + 1u) {
        if frag_depth > shadow.cascade_splits[i] {
            cascade_index = i + 1u;
        }
    }
    cascade_index = min(cascade_index, cascade_count - 1u);

    // Transform world position to light space for the selected cascade
    let light_space_pos = shadow.cascade_view_proj[cascade_index] * vec4<f32>(world_pos, 1.0);
    let proj_coords = light_space_pos.xyz / light_space_pos.w;

    // Convert from NDC [-1, 1] to texture coords [0, 1]
    let shadow_uv = vec2<f32>(
        proj_coords.x * 0.5 + 0.5,
        1.0 - (proj_coords.y * 0.5 + 0.5), // flip Y for texture space
    );
    let current_depth = proj_coords.z;

    // Out of bounds check
    if shadow_uv.x < 0.0 || shadow_uv.x > 1.0 || shadow_uv.y < 0.0 || shadow_uv.y > 1.0 || current_depth > 1.0 {
        return 1.0;
    }

    let texel_size = 1.0 / f32(textureDimensions(shadow_map).x);

    // Quality 0 = Hard shadows (single sample)
    if quality < 0.5 {
        return textureSampleCompareLevel(
            shadow_map,
            shadow_sampler,
            shadow_uv,
            i32(cascade_index),
            current_depth - bias,
        );
    }

    // Quality 1 = PCF (3x3 grid)
    if quality < 1.5 {
        var shadow_sum: f32 = 0.0;
        for (var x: i32 = -1; x <= 1; x = x + 1) {
            for (var y: i32 = -1; y <= 1; y = y + 1) {
                let offset = vec2<f32>(f32(x), f32(y)) * texel_size;
                shadow_sum += textureSampleCompareLevel(
                    shadow_map,
                    shadow_sampler,
                    shadow_uv + offset,
                    i32(cascade_index),
                    current_depth - bias,
                );
            }
        }
        return shadow_sum / 9.0;
    }

    // Quality 2 = PCSS: 16-sample Poisson disk with distance-based filter radius.
    // Shadows are sharp near contact and softer at distance from the occluder.
    let filter_radius = light_size * max(current_depth, 0.001);
    let min_radius = texel_size; // at least 1 texel
    let radius = max(filter_radius, min_radius);

    var shadow_sum: f32 = 0.0;
    for (var i = 0; i < 16; i++) {
        let offset = POISSON_16[i] * radius;
        shadow_sum += textureSampleCompareLevel(
            shadow_map,
            shadow_sampler,
            shadow_uv + offset,
            i32(cascade_index),
            current_depth - bias,
        );
    }
    return shadow_sum / 16.0;
}
