const PI: f32 = 3.14159265359;

struct FrameUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    light_color: vec4<f32>,
    ambient: vec4<f32>,
    light_view_proj: mat4x4<f32>,
    prev_view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
};

struct ObjectUniforms {
    model: mat4x4<f32>,
    normal_matrix: mat4x4<f32>,
    base_color: vec4<f32>,
    // x = metallic, y = roughness, z = unused, w = unused
    material_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(1) @binding(0) var<uniform> object: ObjectUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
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
    out.vert_color = vec3<f32>(0.0);
    out.material_id = 0u;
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

    // --- Directional light (from FrameUniforms) ---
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

    let radiance = frame.light_color.rgb * frame.light_color.a;
    let lo = (diffuse_brdf + specular_brdf) * radiance * NdotL;

    // Ambient (not affected by shadow)
    let ambient_term = frame.ambient.rgb * frame.ambient.a * albedo;

    var color = ambient_term + lo;

    // Fog: fade distant objects to sky horizon color
    let dist = length(frame.camera_pos.xyz - in.world_pos);
    let fog_factor = 1.0 - exp(-dist * 0.0015);
    let fog_color = vec3<f32>(0.32, 0.38, 0.48);
    color = mix(color, fog_color, clamp(fog_factor, 0.0, 1.0));

    // Motion vectors: difference in screen UV between current and previous frame
    let curr_uv = in.curr_ndc.xy / in.curr_ndc.w * 0.5 + 0.5;
    let prev_uv = in.prev_ndc.xy / in.prev_ndc.w * 0.5 + 0.5;
    let motion = curr_uv - prev_uv;

    var out: FragmentOutput;
    out.color = vec4<f32>(color, object.base_color.a);
    let view_normal = normalize((frame.view * vec4<f32>(N, 0.0)).xyz);
    out.normal_roughness = vec4<f32>(view_normal * 0.5 + 0.5, roughness);
    out.motion = motion;
    return out;
}
