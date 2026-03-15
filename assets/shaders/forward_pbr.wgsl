// Forward PBR shader — Lambert diffuse + Blinn-Phong specular + ambient.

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
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let world_pos = (object.model * vec4<f32>(in.position, 1.0)).xyz;
    let world_normal = normalize((object.normal_matrix * vec4<f32>(in.normal, 0.0)).xyz);

    var out: VertexOutput;
    out.clip_position = frame.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    out.world_normal = world_normal;
    out.uv = in.uv;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let N = normalize(in.world_normal);
    let L = normalize(-frame.light_dir.xyz);
    let V = normalize(frame.camera_pos.xyz - in.world_pos);
    let H = normalize(L + V);

    // Lambert diffuse
    let NdotL = max(dot(N, L), 0.0);
    let diffuse = frame.light_color.rgb * frame.light_color.a * NdotL;

    // Blinn-Phong specular
    let NdotH = max(dot(N, H), 0.0);
    let specular = frame.light_color.rgb * frame.light_color.a * pow(NdotH, 64.0);

    // Ambient
    let ambient = frame.ambient.rgb * frame.ambient.a;

    let color = object.base_color.rgb * (diffuse + ambient) + specular * 0.3;
    return vec4<f32>(color, object.base_color.a);
}
