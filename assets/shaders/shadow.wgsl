// Shadow depth pass — renders geometry from the light's perspective.
// One pass per cascade layer. Uses push constants or a uniform for the
// light-space view-projection matrix and cascade index.

struct ShadowPassUniforms {
    light_view_proj: mat4x4<f32>,
};

struct ObjectUniforms {
    model: mat4x4<f32>,
    normal_matrix: mat4x4<f32>,
    base_color: vec4<f32>,
    material_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> shadow_pass: ShadowPassUniforms;
@group(1) @binding(0) var<uniform> object: ObjectUniforms;

@vertex
fn vs_shadow(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) color: vec3<f32>, @location(4) material_id: u32) -> @builtin(position) vec4<f32> {
    return shadow_pass.light_view_proj * object.model * vec4<f32>(position, 1.0);
}
