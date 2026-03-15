// Terrain rendering shader — transforms terrain patch vertices and computes lighting.

struct CameraUniform {
    view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    camera_pos: vec3<f32>,
    _pad: f32,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

struct ModelUniform {
    model: mat4x4<f32>,
    normal_matrix: mat4x4<f32>,
};

@group(1) @binding(0)
var<uniform> model: ModelUniform;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let world_pos = model.model * vec4<f32>(input.position, 1.0);
    out.clip_position = camera.view_proj * world_pos;
    out.world_position = world_pos.xyz;
    out.world_normal = normalize((model.normal_matrix * vec4<f32>(input.normal, 0.0)).xyz);
    out.uv = input.uv;
    return out;
}

struct LightUniform {
    direction: vec3<f32>,
    _pad0: f32,
    color: vec3<f32>,
    intensity: f32,
    ambient: vec3<f32>,
    _pad1: f32,
};

@group(2) @binding(0)
var<uniform> light: LightUniform;

@group(3) @binding(0)
var heightmap_texture: texture_2d<f32>;
@group(3) @binding(1)
var heightmap_sampler: sampler;

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let N = normalize(input.world_normal);
    let L = normalize(-light.direction);

    // Basic Lambert diffuse
    let NdotL = max(dot(N, L), 0.0);
    let diffuse = light.color * light.intensity * NdotL;

    // Simple height-based coloring as fallback when no splatmap is bound
    let height_norm = clamp(input.world_position.y / 500.0, 0.0, 1.0);
    let grass = vec3<f32>(0.2, 0.5, 0.1);
    let rock = vec3<f32>(0.5, 0.45, 0.4);
    let snow = vec3<f32>(0.9, 0.9, 0.95);

    var base_color: vec3<f32>;
    if height_norm < 0.4 {
        base_color = mix(grass, rock, height_norm / 0.4);
    } else if height_norm < 0.8 {
        base_color = mix(rock, snow, (height_norm - 0.4) / 0.4);
    } else {
        base_color = snow;
    }

    let final_color = base_color * (light.ambient + diffuse);
    return vec4<f32>(final_color, 1.0);
}
