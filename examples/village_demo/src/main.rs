//! Forge Engine — Village Demo
//!
//! A procedurally generated village with first-person exploration.
//! Controls: WASD move, Mouse look, Space jump, Shift sprint, ESC release cursor.

use glam::{Mat4, Vec2, Vec3};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;
use wgpu::util::DeviceExt;
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, ElementState, KeyEvent, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};

// ─────────────────────────────────────────────────────────────────────────────
// Vertex & Uniform types
// ─────────────────────────────────────────────────────────────────────────────

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 3],
    _pad: f32,
}

impl Vertex {
    fn new(pos: Vec3, normal: Vec3, color: [f32; 3]) -> Self {
        Self {
            position: pos.to_array(),
            normal: normal.to_array(),
            color,
            _pad: 0.0,
        }
    }

    const ATTRS: [wgpu::VertexAttribute; 3] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3];

    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    sun_dir: [f32; 3],
    time: f32,
    sun_color: [f32; 3],
    ambient_strength: f32,
    sky_color: [f32; 3],
    fog_end: f32,
    view_pos: [f32; 3],
    fog_start: f32,
}

// ─────────────────────────────────────────────────────────────────────────────
// Simple deterministic RNG (xorshift64)
// ─────────────────────────────────────────────────────────────────────────────

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    /// Returns a value in [0, 1)
    fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 33) as f32 / (u32::MAX as f32)
    }
    /// Returns a value in [lo, hi)
    fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        lo + self.next_f32() * (hi - lo)
    }
    fn range_i32(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next_u64() as i32).unsigned_abs() as i32 % (hi - lo)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Geometry builders — all produce world-space vertices
// ─────────────────────────────────────────────────────────────────────────────


fn push_quad(
    verts: &mut Vec<Vertex>,
    idxs: &mut Vec<u32>,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    d: Vec3,
    normal: Vec3,
    color: [f32; 3],
) {
    let base = verts.len() as u32;
    verts.push(Vertex::new(a, normal, color));
    verts.push(Vertex::new(b, normal, color));
    verts.push(Vertex::new(c, normal, color));
    verts.push(Vertex::new(d, normal, color));
    idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn push_tri(
    verts: &mut Vec<Vertex>,
    idxs: &mut Vec<u32>,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    color: [f32; 3],
) {
    let n = (b - a).cross(c - a).normalize_or_zero();
    let base = verts.len() as u32;
    verts.push(Vertex::new(a, n, color));
    verts.push(Vertex::new(b, n, color));
    verts.push(Vertex::new(c, n, color));
    idxs.extend_from_slice(&[base, base + 1, base + 2]);
}

/// Axis-aligned box from min to max with per-face normals
fn build_box(verts: &mut Vec<Vertex>, idxs: &mut Vec<u32>, min: Vec3, max: Vec3, color: [f32; 3]) {
    let (x0, y0, z0) = (min.x, min.y, min.z);
    let (x1, y1, z1) = (max.x, max.y, max.z);
    // +Y top
    push_quad(verts, idxs, Vec3::new(x0,y1,z0), Vec3::new(x1,y1,z0), Vec3::new(x1,y1,z1), Vec3::new(x0,y1,z1), Vec3::Y, color);
    // -Y bottom
    push_quad(verts, idxs, Vec3::new(x0,y0,z1), Vec3::new(x1,y0,z1), Vec3::new(x1,y0,z0), Vec3::new(x0,y0,z0), Vec3::NEG_Y, color);
    // +Z front
    push_quad(verts, idxs, Vec3::new(x0,y0,z1), Vec3::new(x1,y0,z1), Vec3::new(x1,y1,z1), Vec3::new(x0,y1,z1), Vec3::Z, color);
    // -Z back
    push_quad(verts, idxs, Vec3::new(x1,y0,z0), Vec3::new(x0,y0,z0), Vec3::new(x0,y1,z0), Vec3::new(x1,y1,z0), Vec3::NEG_Z, color);
    // +X right
    push_quad(verts, idxs, Vec3::new(x1,y0,z1), Vec3::new(x1,y0,z0), Vec3::new(x1,y1,z0), Vec3::new(x1,y1,z1), Vec3::X, color);
    // -X left
    push_quad(verts, idxs, Vec3::new(x0,y0,z0), Vec3::new(x0,y0,z1), Vec3::new(x0,y1,z1), Vec3::new(x0,y1,z0), Vec3::NEG_X, color);
}

/// Gable roof: a triangular prism spanning (x0..x1, z0..z1) from base_y to peak_y
fn build_gable_roof(
    verts: &mut Vec<Vertex>,
    idxs: &mut Vec<u32>,
    x0: f32, x1: f32, z0: f32, z1: f32,
    base_y: f32, peak_y: f32,
    color: [f32; 3],
) {
    let mx = (x0 + x1) * 0.5;
    // Left slope face (two tris)
    let n_left = Vec3::new(-1.0, (x1 - x0) * 0.5 / (peak_y - base_y), 0.0).normalize_or_zero();
    let n_right = Vec3::new(1.0, (x1 - x0) * 0.5 / (peak_y - base_y), 0.0).normalize_or_zero();

    // Left slope
    push_quad(verts, idxs,
        Vec3::new(x0, base_y, z0), Vec3::new(mx, peak_y, z0),
        Vec3::new(mx, peak_y, z1), Vec3::new(x0, base_y, z1),
        n_left, color);
    // Right slope
    push_quad(verts, idxs,
        Vec3::new(mx, peak_y, z0), Vec3::new(x1, base_y, z0),
        Vec3::new(x1, base_y, z1), Vec3::new(mx, peak_y, z1),
        n_right, color);
    // Front gable triangle
    push_tri(verts, idxs,
        Vec3::new(x0, base_y, z1), Vec3::new(x1, base_y, z1), Vec3::new(mx, peak_y, z1),
        color);
    // Back gable triangle
    push_tri(verts, idxs,
        Vec3::new(x1, base_y, z0), Vec3::new(x0, base_y, z0), Vec3::new(mx, peak_y, z0),
        color);
}

/// Simple cylinder (sides only) for tree trunks
fn build_cylinder(
    verts: &mut Vec<Vertex>, idxs: &mut Vec<u32>,
    cx: f32, cz: f32, y0: f32, y1: f32,
    radius: f32, segments: u32, color: [f32; 3],
) {
    for i in 0..segments {
        let a0 = (i as f32 / segments as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segments as f32) * std::f32::consts::TAU;
        let (s0, c0) = (a0.sin(), a0.cos());
        let (s1, c1) = (a1.sin(), a1.cos());
        let p00 = Vec3::new(cx + c0 * radius, y0, cz + s0 * radius);
        let p10 = Vec3::new(cx + c1 * radius, y0, cz + s1 * radius);
        let p01 = Vec3::new(cx + c0 * radius, y1, cz + s0 * radius);
        let p11 = Vec3::new(cx + c1 * radius, y1, cz + s1 * radius);
        let n = Vec3::new((c0 + c1) * 0.5, 0.0, (s0 + s1) * 0.5).normalize_or_zero();
        push_quad(verts, idxs, p00, p10, p11, p01, n, color);
    }
}

/// Cone for tree canopies
fn build_cone(
    verts: &mut Vec<Vertex>, idxs: &mut Vec<u32>,
    cx: f32, cz: f32, base_y: f32, tip_y: f32,
    radius: f32, segments: u32, color: [f32; 3],
) {
    let tip = Vec3::new(cx, tip_y, cz);
    for i in 0..segments {
        let a0 = (i as f32 / segments as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segments as f32) * std::f32::consts::TAU;
        let p0 = Vec3::new(cx + a0.cos() * radius, base_y, cz + a0.sin() * radius);
        let p1 = Vec3::new(cx + a1.cos() * radius, base_y, cz + a1.sin() * radius);
        push_tri(verts, idxs, p0, p1, tip, color);
    }
}

/// Large ground plane subdivided into quads with color variation
fn build_ground(verts: &mut Vec<Vertex>, idxs: &mut Vec<u32>, rng: &mut Rng, size: f32, subdivs: u32) {
    let step = size / subdivs as f32;
    let half = size * 0.5;
    for zi in 0..subdivs {
        for xi in 0..subdivs {
            let x0 = -half + xi as f32 * step;
            let z0 = -half + zi as f32 * step;
            let x1 = x0 + step;
            let z1 = z0 + step;
            // Slight color variation for visual interest
            let g = 0.32 + rng.next_f32() * 0.08;
            let r = 0.10 + rng.next_f32() * 0.06;
            let color = [r, g, 0.08 + rng.next_f32() * 0.04];
            push_quad(
                verts, idxs,
                Vec3::new(x0, 0.0, z0), Vec3::new(x1, 0.0, z0),
                Vec3::new(x1, 0.0, z1), Vec3::new(x0, 0.0, z1),
                Vec3::Y, color,
            );
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// House colors
// ─────────────────────────────────────────────────────────────────────────────

const WALL_COLORS: &[[f32; 3]] = &[
    [0.85, 0.78, 0.60], // sandstone
    [0.75, 0.65, 0.50], // tan
    [0.90, 0.85, 0.75], // cream
    [0.70, 0.75, 0.80], // slate blue
    [0.80, 0.70, 0.65], // dusty rose
    [0.65, 0.72, 0.60], // sage
];

const ROOF_COLORS: &[[f32; 3]] = &[
    [0.45, 0.22, 0.10], // terracotta
    [0.30, 0.30, 0.35], // dark slate
    [0.55, 0.35, 0.20], // brown
    [0.25, 0.35, 0.25], // dark green
    [0.60, 0.25, 0.20], // brick red
];

// ─────────────────────────────────────────────────────────────────────────────
// Village generation
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone)]
struct Building {
    /// World-space AABB (for collision)
    min: Vec3,
    max: Vec3,
}

fn generate_village(rng: &mut Rng) -> (Vec<Vertex>, Vec<u32>, Vec<Building>, Vec<Vec2>) {
    let mut verts: Vec<Vertex> = Vec::new();
    let mut idxs: Vec<u32> = Vec::new();
    let mut buildings: Vec<Building> = Vec::new();
    let mut tree_positions: Vec<Vec2> = Vec::new();

    build_ground(&mut verts, &mut idxs, rng, 120.0, 30);

    // ── Houses ────────────────────────────────────────────────────────────
    let num_houses = 14;
    let spread = 38.0_f32;

    // Place houses on a loose grid with jitter
    let grid = 4; // 4×4 slots
    let cell = spread * 2.0 / grid as f32;
    let mut placed = 0;

    'outer: for gz in 0..grid {
        for gx in 0..grid {
            if placed >= num_houses {
                break 'outer;
            }
            // Center of grid cell with jitter
            let base_x = -spread + (gx as f32 + 0.5) * cell + rng.range_f32(-cell * 0.25, cell * 0.25);
            let base_z = -spread + (gz as f32 + 0.5) * cell + rng.range_f32(-cell * 0.25, cell * 0.25);

            let w = rng.range_f32(3.5, 7.0);
            let d = rng.range_f32(3.5, 6.0);
            let h = rng.range_f32(2.5, 4.2);
            let roof_extra = rng.range_f32(0.8, 1.8);

            let x0 = base_x - w * 0.5;
            let x1 = base_x + w * 0.5;
            let z0 = base_z - d * 0.5;
            let z1 = base_z + d * 0.5;

            let wi = rng.range_i32(0, WALL_COLORS.len() as i32) as usize;
            let ri = rng.range_i32(0, ROOF_COLORS.len() as i32) as usize;
            let wall_color = WALL_COLORS[wi];
            let roof_color = ROOF_COLORS[ri];

            // Walls
            build_box(&mut verts, &mut idxs, Vec3::new(x0, 0.0, z0), Vec3::new(x1, h, z1), wall_color);

            // Door (slightly darker panel on front face)
            {
                let door_w = 0.8;
                let door_h = 1.8;
                let door_x = base_x - door_w * 0.5;
                let door_color = [wall_color[0] * 0.55, wall_color[1] * 0.40, wall_color[2] * 0.30];
                let eps = 0.01;
                push_quad(
                    &mut verts, &mut idxs,
                    Vec3::new(door_x, 0.0, z1 + eps),
                    Vec3::new(door_x + door_w, 0.0, z1 + eps),
                    Vec3::new(door_x + door_w, door_h, z1 + eps),
                    Vec3::new(door_x, door_h, z1 + eps),
                    Vec3::Z, door_color,
                );
            }

            // Windows (2 per side)
            {
                let win_color = [0.55, 0.75, 0.90];
                let eps = 0.01;
                let win_w = 0.7;
                let win_h = 0.7;
                let win_y = h * 0.55;
                for side in 0..2 {
                    let wx = base_x + if side == 0 { -w * 0.28 } else { w * 0.28 };
                    // Front
                    push_quad(&mut verts, &mut idxs,
                        Vec3::new(wx - win_w*0.5, win_y, z1+eps),
                        Vec3::new(wx + win_w*0.5, win_y, z1+eps),
                        Vec3::new(wx + win_w*0.5, win_y+win_h, z1+eps),
                        Vec3::new(wx - win_w*0.5, win_y+win_h, z1+eps),
                        Vec3::Z, win_color);
                    // Back
                    push_quad(&mut verts, &mut idxs,
                        Vec3::new(wx + win_w*0.5, win_y, z0-eps),
                        Vec3::new(wx - win_w*0.5, win_y, z0-eps),
                        Vec3::new(wx - win_w*0.5, win_y+win_h, z0-eps),
                        Vec3::new(wx + win_w*0.5, win_y+win_h, z0-eps),
                        Vec3::NEG_Z, win_color);
                }
            }

            // Roof
            build_gable_roof(
                &mut verts, &mut idxs,
                x0 - 0.15, x1 + 0.15, z0 - 0.05, z1 + 0.05,
                h, h + roof_extra,
                roof_color,
            );

            // Stone foundation strip
            {
                let found_color = [0.50, 0.50, 0.50];
                build_box(&mut verts, &mut idxs,
                    Vec3::new(x0 - 0.05, 0.0, z0 - 0.05),
                    Vec3::new(x1 + 0.05, 0.25, z1 + 0.05),
                    found_color);
            }

            buildings.push(Building {
                min: Vec3::new(x0 - 0.3, 0.0, z0 - 0.3),
                max: Vec3::new(x1 + 0.3, h + roof_extra + 0.5, z1 + 0.3),
            });

            placed += 1;
        }
    }

    // ── Trees ─────────────────────────────────────────────────────────────
    for _ in 0..35 {
        let tx = rng.range_f32(-55.0, 55.0);
        let tz = rng.range_f32(-55.0, 55.0);

        // Skip if too close to a building
        let too_close = buildings.iter().any(|b| {
            tx > b.min.x - 1.5 && tx < b.max.x + 1.5
                && tz > b.min.z - 1.5 && tz < b.max.z + 1.5
        });
        if too_close {
            continue;
        }

        let trunk_h = rng.range_f32(1.2, 2.5);
        let trunk_r = rng.range_f32(0.12, 0.22);
        let canopy_h = rng.range_f32(1.8, 3.5);
        let canopy_r = rng.range_f32(0.9, 1.8);
        let trunk_color = [0.35 + rng.next_f32() * 0.1, 0.22 + rng.next_f32() * 0.05, 0.10];
        let leaf_g = 0.40 + rng.next_f32() * 0.25;
        let canopy_color = [0.05 + rng.next_f32() * 0.08, leaf_g, 0.05 + rng.next_f32() * 0.05];

        build_cylinder(&mut verts, &mut idxs, tx, tz, 0.0, trunk_h, trunk_r, 7, trunk_color);
        // Two stacked cones for a richer canopy
        build_cone(&mut verts, &mut idxs, tx, tz, trunk_h, trunk_h + canopy_h, canopy_r, 9, canopy_color);
        build_cone(&mut verts, &mut idxs, tx, tz, trunk_h + canopy_h * 0.4, trunk_h + canopy_h * 1.15, canopy_r * 0.7, 9,
            [canopy_color[0] * 1.1, canopy_color[1] * 1.15, canopy_color[2] * 1.1]);

        tree_positions.push(Vec2::new(tx, tz));
    }

    // ── Village well at center ────────────────────────────────────────────
    {
        let wc = [0.55, 0.55, 0.55];
        for i in 0..8u32 {
            let a = i as f32 / 8.0 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / 8.0 * std::f32::consts::TAU;
            let r = 0.8;
            let p0 = Vec3::new(a.cos() * r, 0.0, a.sin() * r);
            let p1 = Vec3::new(a1.cos() * r, 0.0, a1.sin() * r);
            let p2 = p1 + Vec3::Y * 0.9;
            let p3 = p0 + Vec3::Y * 0.9;
            let n = Vec3::new((a.cos() + a1.cos()) * 0.5, 0.0, (a.sin() + a1.sin()) * 0.5).normalize_or_zero();
            push_quad(&mut verts, &mut idxs, p0, p1, p2, p3, n, wc);
        }
    }

    // ── Road paths between houses (flat grey strips) ───────────────────────
    {
        let road_color = [0.50, 0.48, 0.45];
        // Main crossroads
        push_quad(&mut verts, &mut idxs,
            Vec3::new(-1.5, 0.01, -55.0), Vec3::new(1.5, 0.01, -55.0),
            Vec3::new(1.5, 0.01, 55.0), Vec3::new(-1.5, 0.01, 55.0),
            Vec3::Y, road_color);
        push_quad(&mut verts, &mut idxs,
            Vec3::new(-55.0, 0.01, -1.5), Vec3::new(55.0, 0.01, -1.5),
            Vec3::new(55.0, 0.01, 1.5), Vec3::new(-55.0, 0.01, 1.5),
            Vec3::Y, road_color);
    }

    (verts, idxs, buildings, tree_positions)
}

// ─────────────────────────────────────────────────────────────────────────────
// WGSL shader
// ─────────────────────────────────────────────────────────────────────────────

const SHADER_SRC: &str = r#"
struct Uniforms {
    view_proj: mat4x4<f32>,
    sun_dir: vec3<f32>,
    time: f32,
    sun_color: vec3<f32>,
    ambient_strength: f32,
    sky_color: vec3<f32>,
    fog_end: f32,
    view_pos: vec3<f32>,
    fog_start: f32,
};
@group(0) @binding(0) var<uniform> u: Uniforms;

struct VertIn {
    @location(0) position: vec3<f32>,
    @location(1) normal:   vec3<f32>,
    @location(2) color:    vec3<f32>,
};

struct VertOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal:    vec3<f32>,
    @location(2) color:     vec3<f32>,
};

@vertex
fn vs_main(v: VertIn) -> VertOut {
    var out: VertOut;
    out.clip_pos  = u.view_proj * vec4<f32>(v.position, 1.0);
    out.world_pos = v.position;
    out.normal    = v.normal;
    out.color     = v.color;
    return out;
}

@fragment
fn fs_main(in: VertOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let sun = normalize(u.sun_dir);

    // Diffuse
    let diffuse = max(dot(n, sun), 0.0);

    // Specular (Blinn-Phong, subtle)
    let view_dir = normalize(u.view_pos - in.world_pos);
    let half_vec = normalize(sun + view_dir);
    let spec = pow(max(dot(n, half_vec), 0.0), 32.0) * 0.15;

    let ambient = u.ambient_strength * in.color;
    let lit = ambient + in.color * diffuse * u.sun_color + vec3<f32>(spec);

    // Distance fog
    let dist = length(in.world_pos.xz - u.view_pos.xz);
    let fog_t = clamp((dist - u.fog_start) / (u.fog_end - u.fog_start), 0.0, 1.0);
    let final_color = mix(lit, u.sky_color, fog_t * fog_t);

    return vec4<f32>(final_color, 1.0);
}
"#;

// ─────────────────────────────────────────────────────────────────────────────
// Crosshair shader (2-D overlay, no depth test)
// ─────────────────────────────────────────────────────────────────────────────

const CROSSHAIR_SHADER: &str = r#"
struct VertOut {
    @builtin(position) pos: vec4<f32>,
};
@vertex
fn vs_main(@location(0) pos: vec2<f32>) -> VertOut {
    var out: VertOut;
    out.pos = vec4<f32>(pos, 0.0, 1.0);
    return out;
}
@fragment
fn fs_main(_: VertOut) -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 1.0, 1.0, 0.75);
}
"#;

// ─────────────────────────────────────────────────────────────────────────────
// Player
// ─────────────────────────────────────────────────────────────────────────────

struct Player {
    pos: Vec3,
    yaw: f32,
    pitch: f32,
    vel: Vec3,
    on_ground: bool,
    keys: HashSet<KeyCode>,
    cursor_grabbed: bool,
}

impl Player {
    fn new() -> Self {
        Self {
            pos: Vec3::new(0.0, 1.75, 18.0),
            yaw: std::f32::consts::PI, // face the village
            pitch: -0.05,
            vel: Vec3::ZERO,
            on_ground: false,
            keys: HashSet::new(),
            cursor_grabbed: false,
        }
    }

    fn update(&mut self, dt: f32, buildings: &[Building]) {
        let speed = if self.keys.contains(&KeyCode::ShiftLeft) { 10.0_f32 } else { 5.5 };
        let (sin_y, cos_y) = (self.yaw.sin(), self.yaw.cos());
        let forward = Vec3::new(sin_y, 0.0, cos_y);
        let right = Vec3::new(cos_y, 0.0, -sin_y);

        let mut move_dir = Vec3::ZERO;
        if self.keys.contains(&KeyCode::KeyW) { move_dir += forward; }
        if self.keys.contains(&KeyCode::KeyS) { move_dir -= forward; }
        if self.keys.contains(&KeyCode::KeyA) { move_dir -= right; }
        if self.keys.contains(&KeyCode::KeyD) { move_dir += right; }

        if move_dir.length_squared() > 0.001 {
            move_dir = move_dir.normalize();
        }

        self.vel.x = move_dir.x * speed;
        self.vel.z = move_dir.z * speed;

        // Gravity
        if !self.on_ground {
            self.vel.y -= 16.0 * dt;
        }

        // Jump
        if self.keys.contains(&KeyCode::Space) && self.on_ground {
            self.vel.y = 6.5;
        }

        self.pos += self.vel * dt;

        // Ground collision
        let eye_h = 1.75;
        if self.pos.y < eye_h {
            self.pos.y = eye_h;
            self.vel.y = 0.0;
            self.on_ground = true;
        } else {
            self.on_ground = false;
        }

        // Simple building collision (push player out of AABB)
        let r = 0.4; // player radius
        for b in buildings {
            if self.pos.x + r > b.min.x && self.pos.x - r < b.max.x
                && self.pos.y > b.min.y && self.pos.y - eye_h < b.max.y
                && self.pos.z + r > b.min.z && self.pos.z - r < b.max.z
            {
                // Find shallowest penetration axis
                let ox = (b.max.x - (self.pos.x - r)).min((self.pos.x + r) - b.min.x);
                let oz = (b.max.z - (self.pos.z - r)).min((self.pos.z + r) - b.min.z);
                if ox < oz { self.pos.x += if self.pos.x < (b.min.x + b.max.x) * 0.5 { -ox } else { ox }; }
                else        { self.pos.z += if self.pos.z < (b.min.z + b.max.z) * 0.5 { -oz } else { oz }; }
            }
        }

        // World bounds
        self.pos.x = self.pos.x.clamp(-58.0, 58.0);
        self.pos.z = self.pos.z.clamp(-58.0, 58.0);
    }

    fn view_matrix(&self) -> Mat4 {
        let eye = self.pos;
        let (sp, cp) = (self.pitch.sin(), self.pitch.cos());
        let (sy, cy) = (self.yaw.sin(), self.yaw.cos());
        let forward = Vec3::new(sy * cp, sp, cy * cp).normalize();
        Mat4::look_at_rh(eye, eye + forward, Vec3::Y)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// GPU State
// ─────────────────────────────────────────────────────────────────────────────

struct GpuState {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    crosshair_pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    crosshair_vb: wgpu::Buffer,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    depth_view: wgpu::TextureView,
    num_indices: u32,
    buildings: Vec<Building>,
    start: Instant,
    last_frame: Instant,
    frame_count: u32,
    fps_timer: f32,
    fps: f32,
}

impl GpuState {
    async fn new(window: Arc<Window>) -> Self {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });
        let surface = instance.create_surface(window.clone()).unwrap();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .expect("no GPU adapter found");

        println!("GPU: {}", adapter.get_info().name);

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("forge-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                ..Default::default()
            })
            .await
            .expect("device creation failed");

        let caps = surface.get_capabilities(&adapter);
        let format = caps.formats.iter().find(|f| f.is_srgb()).copied().unwrap_or(caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        // ── Scene geometry ────────────────────────────────────────────────
        let mut rng = Rng::new(42);
        let (verts, idxs, buildings, _trees) = generate_village(&mut rng);

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vb"),
            contents: bytemuck::cast_slice(&verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ib"),
            contents: bytemuck::cast_slice(&idxs),
            usage: wgpu::BufferUsages::INDEX,
        });
        let num_indices = idxs.len() as u32;

        // ── Crosshair geometry (NDC coords, pre-triangulated) ────────────
        let s = 0.025_f32;
        let t = 0.003_f32;
        // Two quads as 12 vertices (TriangleList, no index buffer)
        let crosshair_verts: &[f32] = &[
            // Horizontal bar (6 verts)
            -s,-t,  s,-t,  s,t,   -s,-t,  s,t,  -s,t,
            // Vertical bar (6 verts)
            -t,-s,  t,-s,  t,s,   -t,-s,  t,s,  -t,s,
        ];
        let crosshair_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("crosshair_vb"),
            contents: bytemuck::cast_slice(crosshair_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });

        // ── Uniforms ──────────────────────────────────────────────────────
        let initial_uniforms = Uniforms {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            sun_dir: [0.4, 0.8, 0.3],
            time: 0.0,
            sun_color: [1.0, 0.95, 0.85],
            ambient_strength: 0.35,
            sky_color: [0.45, 0.68, 0.95],
            fog_end: 90.0,
            view_pos: [0.0, 1.75, 18.0],
            fog_start: 40.0,
        };
        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("uniforms"),
            contents: bytemuck::cast_slice(&[initial_uniforms]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform_buffer.as_entire_binding() }],
            label: None,
        });
        let pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&bgl],
            immediate_size: 0,
        });

        // ── Main scene pipeline ───────────────────────────────────────────
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene_shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER_SRC.into()),
        });
        let depth_view = Self::make_depth(&device, &config);

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scene_pipeline"),
            layout: Some(&pl_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Vertex::layout()],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        // ── Crosshair pipeline (no depth, alpha blend) ────────────────────
        let ch_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("crosshair_shader"),
            source: wgpu::ShaderSource::Wgsl(CROSSHAIR_SHADER.into()),
        });
        let ch_vb_layout = wgpu::VertexBufferLayout {
            array_stride: 8, // 2 × f32
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2],
        };
        let ch_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let crosshair_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("crosshair_pipeline"),
            layout: Some(&ch_pl_layout),
            vertex: wgpu::VertexState {
                module: &ch_shader,
                entry_point: Some("vs_main"),
                buffers: &[ch_vb_layout],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &ch_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::SrcAlpha,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent::OVER,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        Self {
            surface, device, queue, config,
            pipeline, crosshair_pipeline,
            vertex_buffer, index_buffer, crosshair_vb: crosshair_vb,
            uniform_buffer, bind_group, depth_view,
            num_indices,
            buildings,
            start: Instant::now(),
            last_frame: Instant::now(),
            frame_count: 0,
            fps_timer: 0.0,
            fps: 0.0,
        }
    }

    fn make_depth(device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> wgpu::TextureView {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d { width: config.width.max(1), height: config.height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        }).create_view(&Default::default())
    }

    fn resize(&mut self, w: u32, h: u32) {
        if w > 0 && h > 0 {
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&self.device, &self.config);
            self.depth_view = Self::make_depth(&self.device, &self.config);
        }
    }

    fn render(&mut self, player: &Player, window: &Window) -> Result<(), wgpu::SurfaceError> {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        let t = self.start.elapsed().as_secs_f32();

        // FPS tracking
        self.frame_count += 1;
        self.fps_timer += dt;
        if self.fps_timer >= 0.5 {
            self.fps = self.frame_count as f32 / self.fps_timer;
            self.frame_count = 0;
            self.fps_timer = 0.0;
        }

        // ── Day/Night cycle (90-second full cycle) ────────────────────────
        let day_angle = t * std::f32::consts::TAU / 90.0;
        let sun_elevation = day_angle.sin();
        let sun_x = day_angle.cos();

        // Sky color blends from night -> dawn -> day -> dusk -> night
        let day_sky  = Vec3::new(0.45, 0.68, 0.95);
        let dawn_sky = Vec3::new(0.85, 0.45, 0.25);
        let night_sky = Vec3::new(0.04, 0.05, 0.12);
        let sky_color = if sun_elevation > 0.0 {
            let t_day = sun_elevation.min(1.0);
            let dawn_blend = 1.0 - (t_day * 2.0).min(1.0);
            dawn_sky.lerp(day_sky, 1.0 - dawn_blend).lerp(night_sky, 0.0) * t_day + night_sky * (1.0 - t_day)
        } else {
            night_sky
        };

        let sun_strength = sun_elevation.max(0.0);
        let sun_color = Vec3::new(1.0, 0.9 + sun_elevation * 0.1, 0.75 + sun_elevation * 0.15) * sun_strength;
        let ambient = 0.08 + sun_strength * 0.28;

        let sun_dir = Vec3::new(sun_x * 0.4, sun_elevation, 0.3).normalize_or_zero();

        // ── Update uniforms ───────────────────────────────────────────────
        let aspect = self.config.width as f32 / self.config.height as f32;
        let proj = Mat4::perspective_rh(70.0_f32.to_radians(), aspect, 0.05, 200.0);
        let view = player.view_matrix();
        let view_proj = proj * view;

        let uniforms = Uniforms {
            view_proj: view_proj.to_cols_array_2d(),
            sun_dir: sun_dir.to_array(),
            time: t,
            sun_color: sun_color.to_array(),
            ambient_strength: ambient,
            sky_color: sky_color.to_array(),
            fog_end: 95.0,
            view_pos: player.pos.to_array(),
            fog_start: 45.0,
        };
        self.queue.write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&[uniforms]));

        // ── Render ────────────────────────────────────────────────────────
        let output = self.surface.get_current_texture()?;
        let view_tex = output.texture.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());

        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view_tex,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: sky_color.x as f64,
                            g: sky_color.y as f64,
                            b: sky_color.z as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            rp.set_pipeline(&self.pipeline);
            rp.set_bind_group(0, &self.bind_group, &[]);
            rp.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            rp.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            rp.draw_indexed(0..self.num_indices, 0, 0..1);
        }

        // Crosshair overlay (only when cursor is grabbed)
        if player.cursor_grabbed {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view_tex,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_pipeline(&self.crosshair_pipeline);
            rp.set_vertex_buffer(0, self.crosshair_vb.slice(..));
            rp.draw(0..12, 0..1); // 2 quads × 6 verts (TriangleList, pre-triangulated)
        }

        self.queue.submit(std::iter::once(enc.finish()));
        output.present();

        // Window title HUD
        let p = player.pos;
        window.set_title(&format!(
            "Forge Engine — Village Demo  |  FPS: {:.0}  |  X: {:.1}  Y: {:.1}  Z: {:.1}  |  {}",
            self.fps, p.x, p.y - 1.75, p.z,
            if player.cursor_grabbed { "Click to unlock mouse" } else { "Click window to look around" }
        ));

        Ok(())
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// App
// ─────────────────────────────────────────────────────────────────────────────

struct App {
    window: Option<Arc<Window>>,
    gpu: Option<GpuState>,
    player: Player,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Forge Engine — Village Demo")
            .with_inner_size(winit::dpi::LogicalSize::new(1280u32, 720u32));
        let window = Arc::new(event_loop.create_window(attrs).unwrap());
        let gpu = pollster::block_on(GpuState::new(window.clone()));
        self.window = Some(window);
        self.gpu = Some(gpu);
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _id: winit::event::DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if self.player.cursor_grabbed {
                self.player.yaw += delta.0 as f32 * 0.002;
                self.player.pitch -= delta.1 as f32 * 0.002;
                self.player.pitch = self.player.pitch.clamp(-1.45, 1.45);
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),

            WindowEvent::Resized(sz) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(sz.width, sz.height);
                }
            }

            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(code), state, .. },
                ..
            } => {
                match state {
                    ElementState::Pressed => {
                        self.player.keys.insert(code);
                        if code == KeyCode::Escape {
                            self.player.cursor_grabbed = false;
                            if let Some(w) = &self.window {
                                let _ = w.set_cursor_grab(CursorGrabMode::None);
                                w.set_cursor_visible(true);
                            }
                        }
                    }
                    ElementState::Released => {
                        self.player.keys.remove(&code);
                    }
                }
            }

            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                if let Some(window) = &self.window {
                    self.player.cursor_grabbed = true;
                    let _ = window.set_cursor_grab(CursorGrabMode::Confined)
                        .or_else(|_| window.set_cursor_grab(CursorGrabMode::Locked));
                    window.set_cursor_visible(false);
                }
            }

            WindowEvent::RedrawRequested => {
                // Update player physics
                let dt = if let Some(gpu) = &self.gpu {
                    gpu.last_frame.elapsed().as_secs_f32().min(0.05)
                } else {
                    1.0 / 60.0
                };

                let buildings: Vec<Building> = self.gpu.as_ref()
                    .map(|g| g.buildings.clone())
                    .unwrap_or_default();
                self.player.update(dt, &buildings);

                if let (Some(gpu), Some(window)) = (&mut self.gpu, &self.window) {
                    match gpu.render(&self.player, window) {
                        Ok(_) => {}
                        Err(wgpu::SurfaceError::Lost) => {
                            let (w, h) = (gpu.config.width, gpu.config.height);
                            gpu.resize(w, h);
                        }
                        Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
                        Err(e) => eprintln!("render error: {e:?}"),
                    }
                    window.request_redraw();
                }
            }

            _ => {}
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Entry point
// ─────────────────────────────────────────────────────────────────────────────

fn main() {
    println!("╔══════════════════════════════════════════╗");
    println!("║   Forge Engine — Village Demo             ║");
    println!("║                                           ║");
    println!("║   Click window to capture mouse           ║");
    println!("║   WASD: move   Mouse: look                ║");
    println!("║   Space: jump  Shift: sprint              ║");
    println!("║   ESC: release cursor                     ║");
    println!("╚══════════════════════════════════════════╝");

    let event_loop = EventLoop::new().unwrap();
    let mut app = App {
        window: None,
        gpu: None,
        player: Player::new(),
    };
    event_loop.run_app(&mut app).unwrap();
}
