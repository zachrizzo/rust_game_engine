//! Infinite editor grid renderer.
//!
//! Renders an anti-aliased XZ-plane grid with major/minor lines and colored axes.
//! Uses the shader at `assets/shaders/editor/grid.wgsl`.

use glam::{Mat4, Vec4};

/// Uniform data sent to the grid shader (must match GridUniforms in grid.wgsl).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GridUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub camera_pos: [f32; 4],
    /// x: grid_size (spacing of minor lines)
    /// y: fade_distance (how far grid extends before fading)
    /// z: major_every (every Nth line is a major line)
    /// w: unused
    pub params: [f32; 4],
}

/// Configuration for the editor grid.
pub struct GridConfig {
    pub grid_size: f32,
    pub fade_distance: f32,
    pub major_every: f32,
}

impl Default for GridConfig {
    fn default() -> Self {
        Self {
            grid_size: 1.0,
            fade_distance: 100.0,
            major_every: 10.0,
        }
    }
}

impl GridConfig {
    pub fn uniforms(&self, view_proj: Mat4, camera_pos: Vec4) -> GridUniforms {
        GridUniforms {
            view_proj: view_proj.to_cols_array_2d(),
            camera_pos: camera_pos.to_array(),
            params: [self.grid_size, self.fade_distance, self.major_every, 0.0],
        }
    }
}

/// WGSL shader source for the grid (embedded for convenience).
pub const GRID_SHADER_SOURCE: &str = include_str!("../../../assets/shaders/editor/grid.wgsl");
