use glam::{IVec3, Vec3};
use serde::{Deserialize, Serialize};

/// A single LOD level definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LodLevel {
    /// Distance from camera (in world units) at which this LOD activates.
    pub distance: f32,
    /// Resolution divisor. 1 = full res, 2 = half res, 4 = quarter, etc.
    pub divisor: u32,
}

/// Configuration for the voxel LOD system.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoxelLodConfig {
    pub enabled: bool,
    pub levels: Vec<LodLevel>,
}

impl Default for VoxelLodConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            levels: vec![
                LodLevel {
                    distance: 0.0,
                    divisor: 1,
                },
                LodLevel {
                    distance: 64.0,
                    divisor: 2,
                },
                LodLevel {
                    distance: 128.0,
                    divisor: 4,
                },
                LodLevel {
                    distance: 256.0,
                    divisor: 8,
                },
            ],
        }
    }
}

impl VoxelLodConfig {
    /// Determine the LOD divisor for a chunk at the given distance from camera.
    pub fn divisor_for_distance(&self, distance: f32) -> u32 {
        if !self.enabled {
            return 1;
        }
        let mut divisor = 1;
        for level in &self.levels {
            if distance >= level.distance {
                divisor = level.divisor;
            }
        }
        divisor
    }
}

/// Compute the distance from a chunk center to the camera position.
pub fn chunk_distance_to_camera(chunk_pos: IVec3, chunk_world_span: f32, camera_pos: Vec3) -> f32 {
    let chunk_center = Vec3::new(
        chunk_pos.x as f32 * chunk_world_span + chunk_world_span * 0.5,
        chunk_pos.y as f32 * chunk_world_span + chunk_world_span * 0.5,
        chunk_pos.z as f32 * chunk_world_span + chunk_world_span * 0.5,
    );
    chunk_center.distance(camera_pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config_has_four_levels() {
        let config = VoxelLodConfig::default();
        assert_eq!(config.levels.len(), 4);
    }

    #[test]
    fn test_divisor_for_distance_when_disabled() {
        let config = VoxelLodConfig {
            enabled: false,
            ..Default::default()
        };
        assert_eq!(config.divisor_for_distance(0.0), 1);
        assert_eq!(config.divisor_for_distance(100.0), 1);
        assert_eq!(config.divisor_for_distance(500.0), 1);
    }

    #[test]
    fn test_divisor_for_distance_returns_correct_divisor() {
        let config = VoxelLodConfig {
            enabled: true,
            ..Default::default()
        };
        // At distance 0, the first level (divisor=1) applies
        assert_eq!(config.divisor_for_distance(0.0), 1);
        // At distance 30, still within first level range
        assert_eq!(config.divisor_for_distance(30.0), 1);
        // At distance 64, second level (divisor=2) kicks in
        assert_eq!(config.divisor_for_distance(64.0), 2);
        // At distance 100, still within second level range
        assert_eq!(config.divisor_for_distance(100.0), 2);
        // At distance 128, third level (divisor=4) kicks in
        assert_eq!(config.divisor_for_distance(128.0), 4);
        // At distance 200, still within third level range
        assert_eq!(config.divisor_for_distance(200.0), 4);
        // At distance 256, fourth level (divisor=8) kicks in
        assert_eq!(config.divisor_for_distance(256.0), 8);
        // At distance 999, still highest level
        assert_eq!(config.divisor_for_distance(999.0), 8);
    }

    #[test]
    fn test_chunk_distance_to_camera_at_origin() {
        let chunk_pos = IVec3::ZERO;
        let chunk_world_span = 16.0;
        // Camera at chunk center => distance = 0
        let camera_pos = Vec3::new(8.0, 8.0, 8.0);
        let dist = chunk_distance_to_camera(chunk_pos, chunk_world_span, camera_pos);
        assert!(dist.abs() < 1e-6, "Expected ~0, got {}", dist);
    }

    #[test]
    fn test_chunk_distance_to_camera_one_chunk_away() {
        let chunk_pos = IVec3::new(1, 0, 0);
        let chunk_world_span = 16.0;
        // Center of chunk (1,0,0) is at (24, 8, 8)
        // Camera at (8, 8, 8) which is center of chunk (0,0,0)
        let camera_pos = Vec3::new(8.0, 8.0, 8.0);
        let dist = chunk_distance_to_camera(chunk_pos, chunk_world_span, camera_pos);
        // Distance should be 16.0 (one chunk span apart on x axis)
        assert!(
            (dist - 16.0).abs() < 1e-4,
            "Expected ~16.0, got {}",
            dist
        );
    }

    #[test]
    fn test_chunk_distance_to_camera_negative_chunk() {
        let chunk_pos = IVec3::new(-1, 0, 0);
        let chunk_world_span = 16.0;
        // Center of chunk (-1,0,0) is at (-8, 8, 8)
        let camera_pos = Vec3::new(8.0, 8.0, 8.0);
        let dist = chunk_distance_to_camera(chunk_pos, chunk_world_span, camera_pos);
        // Distance should be 16.0
        assert!(
            (dist - 16.0).abs() < 1e-4,
            "Expected ~16.0, got {}",
            dist
        );
    }
}
