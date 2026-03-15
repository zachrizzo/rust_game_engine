// Infinite editor grid shader — renders an XZ plane grid with major/minor lines
// and axis-colored center lines (red=X, blue=Z).

struct GridUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    // x: grid_size (spacing of minor lines), y: fade_distance, z: major_every (e.g. 10), w: unused
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> grid: GridUniforms;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
};

// Full-screen quad vertices — the grid is drawn as a large quad on the XZ plane.
// We use 6 vertices for 2 triangles forming a very large quad.
@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VertexOutput {
    // Large quad centered on camera XZ position
    let size = grid.params.y; // fade distance as quad half-size
    let cam_x = grid.camera_pos.x;
    let cam_z = grid.camera_pos.z;

    var positions = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );

    let pos2d = positions[vertex_index];
    let world_pos = vec3<f32>(
        cam_x + pos2d.x * size,
        0.0,
        cam_z + pos2d.y * size,
    );

    var out: VertexOutput;
    out.clip_position = grid.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let grid_size = grid.params.x;
    let fade_dist = grid.params.y;
    let major_every = grid.params.z;

    let world_x = in.world_pos.x;
    let world_z = in.world_pos.z;

    // Distance from camera for fade
    let dx = in.world_pos.x - grid.camera_pos.x;
    let dz = in.world_pos.z - grid.camera_pos.z;
    let dist = sqrt(dx * dx + dz * dz);
    let fade = 1.0 - smoothstep(fade_dist * 0.5, fade_dist, dist);

    if fade < 0.001 {
        discard;
    }

    // Grid line detection using screen-space derivatives for anti-aliasing
    let coord = vec2<f32>(world_x, world_z) / grid_size;
    let grid_deriv = fwidth(coord);
    let grid_frac = abs(fract(coord - 0.5) - 0.5);
    let line = grid_frac / grid_deriv;
    let min_line = min(line.x, line.y);
    let minor_alpha = 1.0 - min(min_line, 1.0);

    // Major lines (every N minor lines)
    let major_coord = coord / major_every;
    let major_deriv = fwidth(major_coord);
    let major_frac = abs(fract(major_coord - 0.5) - 0.5);
    let major_line = major_frac / major_deriv;
    let min_major = min(major_line.x, major_line.y);
    let major_alpha = 1.0 - min(min_major, 1.0);

    // Axis lines: red for X (z~0), blue for Z (x~0)
    let axis_width = grid_deriv * 1.5;
    let x_axis = smoothstep(axis_width.y, 0.0, abs(coord.y * grid_size)); // Z coord near 0 = X axis
    let z_axis = smoothstep(axis_width.x, 0.0, abs(coord.x * grid_size)); // X coord near 0 = Z axis

    // Compose color
    var color = vec3<f32>(0.3, 0.3, 0.3); // minor line color
    var alpha = minor_alpha * 0.3;

    // Major lines are brighter
    let major_contrib = major_alpha * 0.5;
    if major_contrib > alpha {
        color = vec3<f32>(0.5, 0.5, 0.5);
        alpha = major_contrib;
    }

    // X axis = red
    if x_axis > 0.01 {
        color = vec3<f32>(0.8, 0.2, 0.2);
        alpha = max(alpha, x_axis * 0.8);
    }

    // Z axis = blue
    if z_axis > 0.01 {
        color = vec3<f32>(0.2, 0.2, 0.8);
        alpha = max(alpha, z_axis * 0.8);
    }

    alpha = alpha * fade;

    if alpha < 0.001 {
        discard;
    }

    return vec4<f32>(color, alpha);
}
