// Procedural sky shader with Rayleigh + Mie scattering.
// Renders a fullscreen triangle with atmospheric scattering model.

struct SkyUniforms {
    inv_view_proj: mat4x4<f32>,
    sun_direction: vec4<f32>,  // xyz = direction, w = unused
    sun_color: vec4<f32>,      // xyz = color, w = intensity
    rayleigh: f32,
    mie: f32,
    turbidity: f32,
    _pad: f32,
};

@group(0) @binding(0) var<uniform> sky: SkyUniforms;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// Fullscreen triangle trick: 3 vertices cover the entire screen
@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    var out: VsOut;
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    out.position = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    // Reconstruct view ray from UV using inverse view-projection
    let ndc = vec4<f32>(in.uv * 2.0 - 1.0, 1.0, 1.0);
    let world_pos = sky.inv_view_proj * ndc;
    let ray_dir = normalize(world_pos.xyz / world_pos.w);

    let sun_dir = normalize(sky.sun_direction.xyz);
    let sun_intensity = sky.sun_color.w;

    // Sun elevation factor (how high the sun is)
    let sun_height = max(sun_dir.y, -0.1);

    // --- Rayleigh scattering (blue sky) ---
    // Rayleigh scattering is stronger for shorter wavelengths (blue)
    let rayleigh_beta = vec3<f32>(5.5e-6, 13.0e-6, 22.4e-6) * sky.rayleigh * sky.turbidity;
    let cos_theta = dot(ray_dir, sun_dir);
    let rayleigh_phase = 0.75 * (1.0 + cos_theta * cos_theta);

    // Optical depth approximation based on ray elevation
    let ray_height = max(ray_dir.y, 0.0);
    let optical_depth = 1.0 / (ray_height + 0.1);

    let rayleigh_color = rayleigh_beta * rayleigh_phase * optical_depth;

    // --- Mie scattering (sun glow/haze) ---
    let mie_beta = vec3<f32>(sky.mie) * sky.turbidity;
    let g = 0.76; // Mie asymmetry factor
    let g2 = g * g;
    let mie_phase = (1.0 - g2) / (4.0 * 3.14159265 * pow(1.0 + g2 - 2.0 * g * cos_theta, 1.5));
    let mie_color = mie_beta * mie_phase * optical_depth;

    // --- Combined sky color ---
    let sun_col = sky.sun_color.xyz * sun_intensity;
    var sky_color = (rayleigh_color + mie_color) * sun_col;

    // Clamp and tone-map the scattering
    sky_color = sky_color / (sky_color + vec3<f32>(1.0));

    // --- Sun disk ---
    let sun_dot = dot(ray_dir, sun_dir);
    let sun_disk = smoothstep(0.9997, 0.9999, sun_dot);
    sky_color = sky_color + sky.sun_color.xyz * sun_disk * sun_intensity * 2.0;

    // --- Horizon blend ---
    // Fade to a warmer color at the horizon
    let horizon_factor = 1.0 - max(ray_dir.y, 0.0);
    let horizon_factor_sq = horizon_factor * horizon_factor;
    let horizon_color = mix(
        vec3<f32>(0.3, 0.5, 0.8),   // sky blue
        vec3<f32>(0.9, 0.6, 0.3),   // warm horizon
        clamp(1.0 - sun_height * 3.0, 0.0, 1.0)
    );
    sky_color = mix(sky_color, horizon_color * 0.5, horizon_factor_sq * 0.6);

    // --- Night sky ---
    // Darken when sun is below horizon
    let night_factor = clamp(-sun_dir.y * 3.0, 0.0, 1.0);
    let night_color = vec3<f32>(0.01, 0.01, 0.04);
    sky_color = mix(sky_color, night_color, night_factor);

    return vec4<f32>(sky_color, 1.0);
}
