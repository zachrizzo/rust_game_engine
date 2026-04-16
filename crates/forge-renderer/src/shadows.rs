//! Cascaded Shadow Map (CSM) implementation.
//!
//! Provides data structures and GPU resource creation for cascaded shadow
//! mapping with a directional light. Each cascade is a layer in a 2D array
//! depth texture, rendered from a tight orthographic projection.

use glam::{Mat4, Vec3, Vec4};
use serde::{Deserialize, Serialize};
use wgpu::util::DeviceExt;

use crate::picking::aabb_from_points;

/// Shadow filtering quality.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ShadowQuality {
    /// No filtering — hard shadow edges.
    Hard,
    /// Basic Percentage Closer Filtering (4-sample).
    PCF,
    /// Percentage Closer Soft Shadows — 16-sample Poisson disk with
    /// distance-based filter radius for contact-hardening effect.
    PCSS,
}

impl Default for ShadowQuality {
    fn default() -> Self {
        ShadowQuality::PCF
    }
}

impl ShadowQuality {
    /// Numeric flag for the GPU shader (0=Hard, 1=PCF, 2=PCSS).
    pub fn as_gpu_flag(&self) -> f32 {
        match self {
            ShadowQuality::Hard => 0.0,
            ShadowQuality::PCF => 1.0,
            ShadowQuality::PCSS => 2.0,
        }
    }
}

fn default_light_size() -> f32 {
    0.02
}

/// Configuration for the cascaded shadow map system.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShadowConfig {
    /// Number of cascades (1–4). Default: 4.
    pub cascade_count: u32,
    /// Resolution of each cascade layer in pixels (square). Default: 2048.
    pub resolution: u32,
    /// Maximum distance from the camera that receives shadows. Default: 200.0.
    pub max_distance: f32,
    /// Depth bias to reduce shadow acne. Default: 0.005.
    pub depth_bias: f32,
    /// Normal-direction bias. Default: 0.02.
    pub normal_bias: f32,
    /// Lambda for logarithmic/linear cascade split blending (0 = linear, 1 = log). Default: 0.75.
    pub split_lambda: f32,
    /// Shadow filtering quality. Default: PCF.
    #[serde(default)]
    pub quality: ShadowQuality,
    /// Light source apparent size for PCSS penumbra estimation. Default: 0.02.
    #[serde(default = "default_light_size")]
    pub light_size: f32,
}

impl Default for ShadowConfig {
    fn default() -> Self {
        Self {
            cascade_count: 4,
            resolution: 2048,
            max_distance: 200.0,
            depth_bias: 0.005,
            normal_bias: 0.02,
            split_lambda: 0.75,
            quality: ShadowQuality::default(),
            light_size: default_light_size(),
        }
    }
}

/// GPU-side uniform data for shadow sampling in the forward pass.
/// Must match the `ShadowUniforms` struct in `forward_pbr.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ShadowUniforms {
    /// Light-space view-projection matrix per cascade.
    pub cascade_view_proj: [[[f32; 4]; 4]; 4],
    /// Depth split values (clip-space Z) for each cascade boundary.
    pub cascade_splits: [f32; 4],
    /// x = cascade_count, y = bias, z = normal_bias, w = enabled (1.0 or 0.0).
    pub shadow_params: [f32; 4],
    /// x = light_size (PCSS), y = quality flag (0=Hard, 1=PCF, 2=PCSS), z = 0, w = 0.
    pub shadow_params2: [f32; 4],
}

impl ShadowUniforms {
    /// Build `ShadowUniforms` from cascade matrices, splits, and config.
    ///
    /// `cascade_vp` and `splits` are filled from the front; unused slots
    /// default to identity / 0.0.
    pub fn from_config(
        config: &ShadowConfig,
        cascade_vp: &[Mat4],
        splits: &[f32],
    ) -> Self {
        let cascade_count = config.cascade_count.clamp(1, 4);
        let mut vp_arrays = [Mat4::IDENTITY.to_cols_array_2d(); 4];
        let mut split_values = [0.0_f32; 4];
        for (i, mat) in cascade_vp.iter().enumerate().take(4) {
            vp_arrays[i] = mat.to_cols_array_2d();
        }
        for (i, &s) in splits.iter().enumerate().take(4) {
            split_values[i] = s;
        }
        Self {
            cascade_view_proj: vp_arrays,
            cascade_splits: split_values,
            shadow_params: [
                cascade_count as f32,
                config.depth_bias,
                config.normal_bias,
                1.0,
            ],
            shadow_params2: [config.light_size, config.quality.as_gpu_flag(), 0.0, 0.0],
        }
    }
}

/// GPU-side uniform for the shadow depth pass.
/// Must match `ShadowPassUniforms` in `shadow.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ShadowPassUniforms {
    pub light_view_proj: [[f32; 4]; 4],
}

/// Holds all GPU resources for cascaded shadow mapping.
pub struct CascadedShadowMap {
    /// The depth texture array (one layer per cascade).
    pub shadow_texture: wgpu::Texture,
    /// View of the entire texture array (for sampling in the forward pass).
    pub shadow_view: wgpu::TextureView,
    /// One view per cascade layer (for rendering the shadow depth pass).
    pub cascade_views: Vec<wgpu::TextureView>,
    /// Light-space view-projection matrix per cascade (CPU-side).
    pub cascade_matrices: Vec<Mat4>,
    /// Clip-space depth split distances.
    pub cascade_splits: Vec<f32>,
    /// Uniform buffer for shadow data consumed by the forward pass.
    pub shadow_uniform_buffer: wgpu::Buffer,
    /// Comparison sampler for PCF shadow sampling.
    pub shadow_sampler: wgpu::Sampler,
    /// Bind group layout for shadow resources (group 2 in forward_pbr.wgsl).
    pub bind_group_layout: wgpu::BindGroupLayout,
    /// Bind group for shadow resources.
    pub bind_group: wgpu::BindGroup,
    /// Configuration snapshot.
    pub config: ShadowConfig,
}

/// Shader source for the shadow depth pass, embedded at compile time.
pub const SHADOW_SHADER_SRC: &str = include_str!("../../../assets/shaders/shadow.wgsl");

impl CascadedShadowMap {
    /// Create a new cascaded shadow map with the given configuration.
    pub fn new(device: &wgpu::Device, config: &ShadowConfig) -> Self {
        let cascade_count = config.cascade_count.clamp(1, 4);
        let resolution = config.resolution;

        // Create depth texture array.
        let shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("csm_depth_texture"),
            size: wgpu::Extent3d {
                width: resolution,
                height: resolution,
                depth_or_array_layers: cascade_count,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });

        // Full array view for sampling in the forward pass.
        let shadow_view = shadow_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("csm_depth_array_view"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        // Per-cascade views for rendering.
        let cascade_views: Vec<wgpu::TextureView> = (0..cascade_count)
            .map(|i| {
                shadow_texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some(&format!("csm_cascade_{i}_view")),
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: i,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();

        // Comparison sampler for PCF.
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("csm_comparison_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });

        // Initial uniform data.
        let initial_matrices = vec![Mat4::IDENTITY; cascade_count as usize];
        let initial_splits = vec![0.0; cascade_count as usize];
        let shadow_uniforms = ShadowUniforms::from_config(config, &initial_matrices, &initial_splits);

        let shadow_uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("csm_uniform_buffer"),
            contents: bytemuck::cast_slice(&[shadow_uniforms]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        // Bind group layout matching group 2 in forward_pbr.wgsl.
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("csm_bind_group_layout"),
            entries: &[
                // binding 0: ShadowUniforms
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // binding 1: shadow depth texture array
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                // binding 2: comparison sampler
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("csm_bind_group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: shadow_uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
            ],
        });

        Self {
            shadow_texture,
            shadow_view,
            cascade_views,
            cascade_matrices: vec![Mat4::IDENTITY; cascade_count as usize],
            cascade_splits: vec![0.0; cascade_count as usize],
            shadow_uniform_buffer,
            shadow_sampler,
            bind_group_layout,
            bind_group,
            config: config.clone(),
        }
    }

    /// Compute cascade split distances using a logarithmic/linear blend.
    ///
    /// `near` and `far` are the camera frustum planes; `lambda` blends between
    /// linear (0) and logarithmic (1) partitioning.
    pub fn compute_cascade_splits(
        near: f32,
        far: f32,
        cascade_count: u32,
        lambda: f32,
    ) -> Vec<f32> {
        let count = cascade_count as usize;
        let mut splits = Vec::with_capacity(count);
        for i in 1..=count {
            let p = i as f32 / count as f32;
            let log_split = near * (far / near).powf(p);
            let lin_split = near + (far - near) * p;
            splits.push(lambda * log_split + (1.0 - lambda) * lin_split);
        }
        splits
    }

    /// Compute the light-space orthographic view-projection matrix for a single
    /// cascade, given the camera's inverse view-projection and the light direction.
    ///
    /// This computes a tight-fitting orthographic frustum that encloses the
    /// camera sub-frustum for the given cascade slice.
    pub fn compute_cascade_matrix(
        camera_inv_vp: Mat4,
        near_split: f32,
        far_split: f32,
        camera_near: f32,
        camera_far: f32,
        light_dir: Vec3,
    ) -> Mat4 {
        // Normalize split distances to [0, 1] range relative to the camera frustum.
        let near_ndc = (near_split - camera_near) / (camera_far - camera_near);
        let far_ndc = (far_split - camera_near) / (camera_far - camera_near);

        // NDC corners of the sub-frustum (clip Z mapped from near_ndc to far_ndc).
        let ndc_near_z = near_ndc * 2.0 - 1.0;
        let ndc_far_z = far_ndc * 2.0 - 1.0;

        let ndc_corners: [Vec4; 8] = [
            // Near plane
            Vec4::new(-1.0, -1.0, ndc_near_z, 1.0),
            Vec4::new(1.0, -1.0, ndc_near_z, 1.0),
            Vec4::new(-1.0, 1.0, ndc_near_z, 1.0),
            Vec4::new(1.0, 1.0, ndc_near_z, 1.0),
            // Far plane
            Vec4::new(-1.0, -1.0, ndc_far_z, 1.0),
            Vec4::new(1.0, -1.0, ndc_far_z, 1.0),
            Vec4::new(-1.0, 1.0, ndc_far_z, 1.0),
            Vec4::new(1.0, 1.0, ndc_far_z, 1.0),
        ];

        // Transform NDC corners to world space.
        let world_corners: Vec<Vec3> = ndc_corners
            .iter()
            .map(|c| {
                let wc = camera_inv_vp * *c;
                Vec3::new(wc.x / wc.w, wc.y / wc.w, wc.z / wc.w)
            })
            .collect();

        // Compute center of the sub-frustum.
        let center = world_corners.iter().copied().fold(Vec3::ZERO, |a, b| a + b) / 8.0;

        // Build light view matrix looking along the light direction.
        let light_dir_norm = light_dir.normalize();
        let light_view = Mat4::look_to_rh(center, light_dir_norm, Vec3::Y);

        // Find AABB in light space.
        let light_space_corners: Vec<Vec3> = world_corners
            .iter()
            .map(|corner| (light_view * Vec4::new(corner.x, corner.y, corner.z, 1.0)).truncate())
            .collect();
        let (mut min_ls, max_ls) = aabb_from_points(&light_space_corners);

        // Pad Z range to capture shadow casters behind the frustum.
        let z_pad = (max_ls.z - min_ls.z) * 2.0;
        min_ls.z -= z_pad;

        // Orthographic projection enclosing the AABB.
        let light_proj =
            Mat4::orthographic_rh(min_ls.x, max_ls.x, min_ls.y, max_ls.y, min_ls.z, max_ls.z);

        light_proj * light_view
    }

    /// Update cascade matrices and splits from the current camera and light.
    /// Call once per frame before the shadow render passes.
    pub fn update(
        &mut self,
        queue: &wgpu::Queue,
        camera_inv_vp: Mat4,
        camera_near: f32,
        camera_far: f32,
        light_dir: Vec3,
    ) {
        let cascade_count = self.config.cascade_count.clamp(1, 4);
        let max_dist = self.config.max_distance.min(camera_far);

        let splits = Self::compute_cascade_splits(
            camera_near,
            max_dist,
            cascade_count,
            self.config.split_lambda,
        );
        self.cascade_splits = splits.clone();

        for i in 0..cascade_count as usize {
            let near_split = if i == 0 { camera_near } else { splits[i - 1] };
            let far_split = splits[i];

            let matrix = Self::compute_cascade_matrix(
                camera_inv_vp,
                near_split,
                far_split,
                camera_near,
                camera_far,
                light_dir,
            );

            self.cascade_matrices[i] = matrix;
        }

        let uniforms = ShadowUniforms::from_config(
            &self.config,
            &self.cascade_matrices,
            &splits,
        );

        queue.write_buffer(
            &self.shadow_uniform_buffer,
            0,
            bytemuck::cast_slice(&[uniforms]),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shadow_config() {
        let config = ShadowConfig::default();
        assert_eq!(config.cascade_count, 4);
        assert_eq!(config.resolution, 2048);
        assert!((config.max_distance - 200.0).abs() < 1e-6);
    }

    #[test]
    fn cascade_splits_are_monotonically_increasing() {
        let splits = CascadedShadowMap::compute_cascade_splits(0.1, 200.0, 4, 0.75);
        assert_eq!(splits.len(), 4);
        for i in 1..splits.len() {
            assert!(
                splits[i] > splits[i - 1],
                "splits must be monotonically increasing"
            );
        }
        assert!(
            (splits[3] - 200.0).abs() < 1e-4,
            "last split must equal far distance"
        );
    }

    #[test]
    fn cascade_splits_linear() {
        // Use near > 0 (as a real camera would); with lambda=0 splits are purely linear.
        let splits = CascadedShadowMap::compute_cascade_splits(1.0, 101.0, 4, 0.0);
        // linear: near + (far - near) * (i / count)  →  1 + 100 * {0.25, 0.5, 0.75, 1.0}
        assert!((splits[0] - 26.0).abs() < 1e-4);
        assert!((splits[1] - 51.0).abs() < 1e-4);
        assert!((splits[2] - 76.0).abs() < 1e-4);
        assert!((splits[3] - 101.0).abs() < 1e-4);
    }

    #[test]
    fn cascade_matrix_produces_valid_transform() {
        let proj = Mat4::perspective_rh(std::f32::consts::FRAC_PI_4, 1.0, 0.1, 100.0);
        let view = Mat4::look_at_rh(Vec3::new(0.0, 5.0, 10.0), Vec3::ZERO, Vec3::Y);
        let vp = proj * view;
        let inv_vp = vp.inverse();

        let matrix = CascadedShadowMap::compute_cascade_matrix(
            inv_vp,
            0.1,
            50.0,
            0.1,
            100.0,
            Vec3::new(0.5, -1.0, 0.3),
        );

        // The matrix should be finite and non-zero.
        let cols = matrix.to_cols_array();
        assert!(cols.iter().all(|v| v.is_finite()), "matrix must be finite");
        assert!(
            cols.iter().any(|v| *v != 0.0),
            "matrix must not be all zeros"
        );
    }

    #[test]
    fn shadow_quality_gpu_flag_values() {
        assert!((ShadowQuality::Hard.as_gpu_flag() - 0.0).abs() < f32::EPSILON);
        assert!((ShadowQuality::PCF.as_gpu_flag() - 1.0).abs() < f32::EPSILON);
        assert!((ShadowQuality::PCSS.as_gpu_flag() - 2.0).abs() < f32::EPSILON);
    }

    #[test]
    fn shadow_config_serde_roundtrip() {
        use crate::test_utils::assert_json_roundtrip;
        assert_json_roundtrip!(
            ShadowConfig {
                cascade_count: 3,
                resolution: 1024,
                max_distance: 150.0,
                depth_bias: 0.002,
                normal_bias: 0.01,
                split_lambda: 0.5,
                quality: ShadowQuality::PCSS,
                light_size: 0.05,
            },
            ShadowConfig
        );
    }
}
