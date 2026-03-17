//! GPU light buffer types for multi-light forward rendering.
//!
//! Packs up to [`MAX_LIGHTS`] lights (directional, point, spot) into a single
//! storage buffer that can be bound to the fragment shader.

use bytemuck::{Pod, Zeroable};

/// Maximum number of lights supported in a single frame.
pub const MAX_LIGHTS: usize = 64;

/// GPU-side light representation. Packed into vec4s for alignment.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct GpuLight {
    /// xyz = world position, w = range (0 for directional)
    pub position_range: [f32; 4],
    /// xyz = direction (normalized), w = type (0.0=directional, 1.0=point, 2.0=spot)
    pub direction_type: [f32; 4],
    /// rgb = color, a = intensity
    pub color_intensity: [f32; 4],
    /// x = cos(inner_angle), y = cos(outer_angle), z = shadow_index (-1=none), w = unused
    pub spot_params: [f32; 4],
}

/// Header for the light storage buffer.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct LightBufferHeader {
    pub directional_count: u32,
    pub point_count: u32,
    pub spot_count: u32,
    pub total_count: u32,
}

/// The full light buffer: header + lights array.
/// Total size: 16 bytes header + 64 bytes * MAX_LIGHTS
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct LightBufferData {
    pub header: LightBufferHeader,
    pub lights: [GpuLight; MAX_LIGHTS],
}

impl Default for LightBufferData {
    fn default() -> Self {
        Self {
            header: LightBufferHeader {
                directional_count: 0,
                point_count: 0,
                spot_count: 0,
                total_count: 0,
            },
            lights: [GpuLight {
                position_range: [0.0; 4],
                direction_type: [0.0; 4],
                color_intensity: [0.0; 4],
                spot_params: [0.0; 4],
            }; MAX_LIGHTS],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_buffer_data_default() {
        let data = LightBufferData::default();
        assert_eq!(data.header.directional_count, 0);
        assert_eq!(data.header.point_count, 0);
        assert_eq!(data.header.spot_count, 0);
        assert_eq!(data.header.total_count, 0);
    }

    #[test]
    fn gpu_light_size_is_64_bytes() {
        assert_eq!(std::mem::size_of::<GpuLight>(), 64);
    }

    #[test]
    fn light_buffer_header_size_is_16_bytes() {
        assert_eq!(std::mem::size_of::<LightBufferHeader>(), 16);
    }

    #[test]
    fn light_buffer_data_total_size() {
        // 16 bytes header + 64 * 64 bytes lights = 4112 bytes
        assert_eq!(
            std::mem::size_of::<LightBufferData>(),
            16 + 64 * MAX_LIGHTS,
        );
    }
}
