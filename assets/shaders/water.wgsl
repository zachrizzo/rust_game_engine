// Water surface shader with animated normals, fresnel, and depth-based coloring.

struct WaterUniforms {
    view_proj: mat4x4<f32>,
    model: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_direction: vec4<f32>,
    color_shallow: vec4<f32>,   // xyz = color, w = opacity
    color_deep: vec4<f32>,      // xyz = color, w = foam_threshold
    time: f32,
    wave_speed: f32,
    wave_scale: f32,
    _pad: f32,
};

@group(0) @binding(0) var<uniform> water: WaterUniforms;

struct VsIn {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

@vertex
fn vs(in: VsIn) -> VsOut {
    var out: VsOut;
    let world = water.model * vec4<f32>(in.position, 1.0);
    out.world_pos = world.xyz;
    out.clip_pos = water.view_proj * world;
    out.uv = in.uv;
    return out;
}

// Simple hash-based normal perturbation (replaces normal map texture)
fn wave_normal(uv: vec2<f32>, time: f32, speed: f32, scale: f32) -> vec3<f32> {
    let t = time * speed;

    // Two scrolling layers at different speeds and directions
    let uv1 = uv * scale + vec2<f32>(t * 0.8, t * 0.6);
    let uv2 = uv * scale * 0.7 + vec2<f32>(-t * 0.5, t * 0.9);

    // Simple procedural waves using sine combinations
    let wave1_x = sin(uv1.x * 6.28 + uv1.y * 3.14) * 0.5;
    let wave1_y = cos(uv1.y * 6.28 + uv1.x * 2.0) * 0.5;
    let wave2_x = sin(uv2.x * 4.5 + uv2.y * 5.0) * 0.3;
    let wave2_y = cos(uv2.y * 5.5 + uv2.x * 3.5) * 0.3;

    let nx = wave1_x + wave2_x;
    let nz = wave1_y + wave2_y;

    return normalize(vec3<f32>(nx * 0.15, 1.0, nz * 0.15));
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let normal = wave_normal(in.uv, water.time, water.wave_speed, water.wave_scale);

    // View direction
    let view_dir = normalize(water.camera_pos.xyz - in.world_pos);

    // --- Fresnel effect ---
    // More reflection at grazing angles
    let n_dot_v = max(dot(normal, view_dir), 0.0);
    let fresnel = pow(1.0 - n_dot_v, 4.0);
    let fresnel_factor = mix(0.04, 1.0, fresnel);

    // --- Depth-based color ---
    // Use a simple depth approximation based on view angle
    let depth_approx = n_dot_v;
    let water_color = mix(
        water.color_deep.xyz,
        water.color_shallow.xyz,
        clamp(depth_approx, 0.0, 1.0)
    );

    // --- Specular highlight from sun ---
    let sun_dir = normalize(water.sun_direction.xyz);
    let half_vec = normalize(view_dir + sun_dir);
    let spec = pow(max(dot(normal, half_vec), 0.0), 256.0);
    let specular = vec3<f32>(1.0, 0.95, 0.8) * spec * 2.0;

    // --- Sky reflection approximation ---
    let reflect_dir = reflect(-view_dir, normal);
    let sky_reflect = vec3<f32>(0.3, 0.5, 0.8) * max(reflect_dir.y, 0.0);

    // Combine: water color + reflection + specular
    var final_color = mix(water_color, sky_reflect, fresnel_factor * 0.6) + specular;

    // --- Foam ---
    let foam_threshold = water.color_deep.w;
    let foam = smoothstep(foam_threshold, foam_threshold * 0.5, depth_approx * 0.3);
    final_color = mix(final_color, vec3<f32>(0.9, 0.95, 1.0), foam * 0.4);

    let opacity = water.color_shallow.w;
    return vec4<f32>(final_color, mix(opacity, 1.0, fresnel_factor * 0.5));
}
