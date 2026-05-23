//! Bridges between `TerrainComponent` and the picking / navigation ground
//! sampling traits.
//!
//! Kept in a dedicated module so neither the picker nor the nav crate needs
//! a direct dependency on terrain — consumers opt in by depending on
//! `forge-terrain` and using these impls.

use forge_navigation::grid::GroundSampler;
use forge_renderer::picking::GroundHeight;

use crate::heightmap::TerrainComponent;

impl GroundHeight for TerrainComponent {
    fn height(&self, x: f32, z: f32) -> Option<f32> {
        self.height_at(x, z)
    }
}

impl GroundSampler for TerrainComponent {
    fn height(&self, x: f32, z: f32) -> Option<f32> {
        self.height_at(x, z)
    }

    fn slope(&self, x: f32, z: f32) -> Option<f32> {
        self.slope_at(x, z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heightmap::TerrainConfig;

    #[test]
    fn ground_height_trait_matches_height_at() {
        let mut terrain = TerrainComponent::new(
            TerrainConfig {
                size: 100.0,
                height_scale: 10.0,
                ..Default::default()
            },
            64,
            64,
        );
        for i in 0..terrain.heightmap.len() {
            terrain.heightmap[i] = 0.5;
        }
        let h_trait: Option<f32> = <TerrainComponent as GroundHeight>::height(&terrain, 0.0, 0.0);
        let h_direct = terrain.height_at(0.0, 0.0);
        assert_eq!(h_trait, h_direct);
        assert!((h_trait.unwrap() - 5.0).abs() < 0.5);
    }

    #[test]
    fn ground_sampler_trait_returns_slope() {
        let mut terrain = TerrainComponent::new(
            TerrainConfig {
                size: 100.0,
                height_scale: 10.0,
                ..Default::default()
            },
            64,
            64,
        );
        // Flat terrain: slope should be ~0.
        for i in 0..terrain.heightmap.len() {
            terrain.heightmap[i] = 0.3;
        }
        let s = <TerrainComponent as GroundSampler>::slope(&terrain, 0.0, 0.0).unwrap();
        assert!(s.abs() < 1e-3);
    }

    #[test]
    fn raycast_from_outside_footprint_still_hits() {
        // Regression for bug_017: a pick-ray cast from a camera outside the
        // terrain footprint must keep marching into the footprint instead of
        // aborting on the first out-of-bounds sample.
        let mut terrain = TerrainComponent::new(
            TerrainConfig {
                size: 100.0,
                height_scale: 10.0,
                ..Default::default()
            },
            64,
            64,
        );
        for i in 0..terrain.heightmap.len() {
            terrain.heightmap[i] = 0.0; // flat at y = 0
        }
        // Origin outside the footprint (|x| > 50), ray angles inward and down.
        let origin = glam::Vec3::new(-60.0, 20.0, 0.0);
        let dir = glam::Vec3::new(1.0, -0.3, 0.0);
        let hit = terrain
            .raycast(origin, dir, 200.0)
            .expect("ray entering footprint must hit");
        assert!(hit.y.abs() < 0.1, "got hit y = {}", hit.y);
        assert!(hit.x >= -50.0 && hit.x <= 50.0, "hit x = {}", hit.x);
    }

    #[test]
    fn raycast_straight_down_hits_surface() {
        let mut terrain = TerrainComponent::new(
            TerrainConfig {
                size: 100.0,
                height_scale: 10.0,
                ..Default::default()
            },
            64,
            64,
        );
        // Flat terrain at height 5.0 world-units.
        for i in 0..terrain.heightmap.len() {
            terrain.heightmap[i] = 0.5;
        }
        let origin = glam::Vec3::new(0.0, 50.0, 0.0);
        let dir = glam::Vec3::new(0.0, -1.0, 0.0);
        let hit = terrain.raycast(origin, dir, 100.0).expect("should hit");
        assert!((hit.y - 5.0).abs() < 0.05, "got {}", hit.y);
    }
}
