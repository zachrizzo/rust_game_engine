// Terrain material blending shader — uses a splatmap to blend up to 4 texture layers.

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

// Splatmap: RGBA weights for 4 layers
@group(3) @binding(0)
var splatmap_texture: texture_2d<f32>;
@group(3) @binding(1)
var splatmap_sampler: sampler;

// Layer albedo textures
@group(3) @binding(2)
var layer0_texture: texture_2d<f32>;
@group(3) @binding(3)
var layer1_texture: texture_2d<f32>;
@group(3) @binding(4)
var layer2_texture: texture_2d<f32>;
@group(3) @binding(5)
var layer3_texture: texture_2d<f32>;
@group(3) @binding(6)
var layer_sampler: sampler;

struct TerrainMaterialUniform {
    // Tiling scale for each layer
    tile_scale: vec4<f32>,
    // Roughness for each layer
    roughness: vec4<f32>,
};

@group(3) @binding(7)
var<uniform> terrain_material: TerrainMaterialUniform;

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let N = normalize(input.world_normal);
    let L = normalize(-light.direction);

    // Sample splatmap weights
    let weights = textureSample(splatmap_texture, splatmap_sampler, input.uv);

    // Sample each layer with tiling
    let uv0 = input.uv * terrain_material.tile_scale.x;
    let uv1 = input.uv * terrain_material.tile_scale.y;
    let uv2 = input.uv * terrain_material.tile_scale.z;
    let uv3 = input.uv * terrain_material.tile_scale.w;

    let color0 = textureSample(layer0_texture, layer_sampler, uv0).rgb;
    let color1 = textureSample(layer1_texture, layer_sampler, uv1).rgb;
    let color2 = textureSample(layer2_texture, layer_sampler, uv2).rgb;
    let color3 = textureSample(layer3_texture, layer_sampler, uv3).rgb;

    // Blend layers by splatmap weights
    let base_color = color0 * weights.r
                   + color1 * weights.g
                   + color2 * weights.b
                   + color3 * weights.a;

    // Blend roughness
    let roughness = dot(terrain_material.roughness, weights);

    // Lambert diffuse
    let NdotL = max(dot(N, L), 0.0);
    let diffuse = light.color * light.intensity * NdotL;

    // Simple specular (Blinn-Phong)
    let V = normalize(camera.camera_pos - input.world_position);
    let H = normalize(L + V);
    let spec_power = mix(128.0, 8.0, roughness);
    let spec = pow(max(dot(N, H), 0.0), spec_power) * (1.0 - roughness) * 0.3;

    let final_color = base_color * (light.ambient + diffuse) + vec3<f32>(spec);
    return vec4<f32>(final_color, 1.0);
}
