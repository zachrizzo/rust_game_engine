//! Botanical tree generation system.
//!
//! Provides configurable, species-based tree generation that produces an
//! intermediate [`TreeBlueprint`] representation (wood segments + leaf clusters)
//! which can then be stamped into a [`VoxelChunk`].

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::chunk::VoxelChunk;
use super::{Voxel, VoxelMaterialId};

// ---------------------------------------------------------------------------
// B1 — TreeSpecies, TreeConfig, SeededRng
// ---------------------------------------------------------------------------

/// Tree species presets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TreeSpecies {
    Oak,
    Pine,
    Birch,
    Willow,
    Custom,
}

impl Default for TreeSpecies {
    fn default() -> Self {
        Self::Oak
    }
}

/// Full configuration for procedural tree generation.
///
/// Every numeric range is `[min, max]`. All lengths are in world units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TreeConfig {
    pub species: TreeSpecies,

    // Trunk
    /// Min/max trunk height in world units.
    pub trunk_height: [f32; 2],
    /// Radius at the base of the trunk.
    pub trunk_base_radius: f32,
    /// Radius at the tip of the trunk.
    pub trunk_tip_radius: f32,
    /// Extra radius added at the root flare.
    pub root_flare_radius: f32,
    /// Height of the root flare section.
    pub root_flare_height: f32,

    // Branching
    /// Min/max count of primary branches.
    pub primary_branch_count: [u32; 2],
    /// Fraction (0..1) of trunk height where branching starts.
    pub first_branch_height_frac: f32,
    /// Angle from vertical (degrees) `[min, max]`.
    pub branch_angle: [f32; 2],
    /// Branch length `[min, max]` world units.
    pub branch_length: [f32; 2],
    /// Radius of primary branches.
    pub branch_radius: f32,
    /// Min/max sub-branch count per branch.
    pub sub_branch_count: [u32; 2],
    /// Sub-branch length as fraction of parent length.
    pub sub_branch_length_factor: f32,
    /// Sub-branch radius as fraction of parent radius.
    pub sub_branch_radius_factor: f32,
    /// Maximum recursion depth for sub-branches.
    pub max_branch_depth: u32,

    // Leaves
    /// Radius of a single leaf cluster sphere.
    pub leaf_cluster_radius: f32,
    /// Min/max leaf clusters placed at each branch endpoint.
    pub leaf_clusters_per_endpoint: [u32; 2],
    /// Scale factor for leaf voxels (independent of world voxel size).
    pub leaf_voxel_scale: f32,
    /// Density value written into leaf voxels (0..1).
    pub leaf_density: f32,

    // Scale
    /// Overall scale multiplier range `[min, max]`.
    pub scale_range: [f32; 2],
}

impl Default for TreeConfig {
    fn default() -> Self {
        Self::oak()
    }
}

impl TreeConfig {
    /// Oak preset — broad canopy, medium trunk.
    pub fn oak() -> Self {
        Self {
            species: TreeSpecies::Oak,
            trunk_height: [5.0, 8.0],
            trunk_base_radius: 0.6,
            trunk_tip_radius: 0.2,
            root_flare_radius: 0.3,
            root_flare_height: 1.0,
            primary_branch_count: [3, 5],
            first_branch_height_frac: 0.35,
            branch_angle: [30.0, 55.0],
            branch_length: [2.0, 4.0],
            branch_radius: 0.15,
            sub_branch_count: [1, 3],
            sub_branch_length_factor: 0.5,
            sub_branch_radius_factor: 0.5,
            max_branch_depth: 2,
            leaf_cluster_radius: 1.8,
            leaf_clusters_per_endpoint: [1, 3],
            leaf_voxel_scale: 0.25,
            leaf_density: 0.8,
            scale_range: [0.8, 1.2],
        }
    }

    /// Pine preset — tall, narrow, many short branches.
    pub fn pine() -> Self {
        Self {
            species: TreeSpecies::Pine,
            trunk_height: [8.0, 14.0],
            trunk_base_radius: 0.4,
            trunk_tip_radius: 0.15,
            root_flare_radius: 0.2,
            root_flare_height: 0.8,
            primary_branch_count: [6, 10],
            first_branch_height_frac: 0.25,
            branch_angle: [15.0, 30.0],
            branch_length: [1.5, 3.0],
            branch_radius: 0.1,
            sub_branch_count: [0, 2],
            sub_branch_length_factor: 0.4,
            sub_branch_radius_factor: 0.5,
            max_branch_depth: 1,
            leaf_cluster_radius: 0.8,
            leaf_clusters_per_endpoint: [1, 2],
            leaf_voxel_scale: 0.25,
            leaf_density: 0.85,
            scale_range: [0.8, 1.2],
        }
    }

    /// Birch preset — slender, white-bark aesthetic.
    pub fn birch() -> Self {
        Self {
            species: TreeSpecies::Birch,
            trunk_height: [6.0, 10.0],
            trunk_base_radius: 0.3,
            trunk_tip_radius: 0.12,
            root_flare_radius: 0.15,
            root_flare_height: 0.6,
            primary_branch_count: [3, 5],
            first_branch_height_frac: 0.4,
            branch_angle: [25.0, 45.0],
            branch_length: [1.5, 3.0],
            branch_radius: 0.08,
            sub_branch_count: [1, 3],
            sub_branch_length_factor: 0.5,
            sub_branch_radius_factor: 0.5,
            max_branch_depth: 2,
            leaf_cluster_radius: 1.2,
            leaf_clusters_per_endpoint: [1, 3],
            leaf_voxel_scale: 0.25,
            leaf_density: 0.75,
            scale_range: [0.8, 1.2],
        }
    }

    /// Willow preset — drooping branches, deep canopy.
    pub fn willow() -> Self {
        Self {
            species: TreeSpecies::Willow,
            trunk_height: [4.0, 7.0],
            trunk_base_radius: 0.5,
            trunk_tip_radius: 0.2,
            root_flare_radius: 0.25,
            root_flare_height: 0.8,
            primary_branch_count: [4, 7],
            first_branch_height_frac: 0.3,
            branch_angle: [50.0, 80.0],
            branch_length: [2.5, 5.0],
            branch_radius: 0.12,
            sub_branch_count: [2, 4],
            sub_branch_length_factor: 0.6,
            sub_branch_radius_factor: 0.4,
            max_branch_depth: 3,
            leaf_cluster_radius: 1.0,
            leaf_clusters_per_endpoint: [1, 3],
            leaf_voxel_scale: 0.25,
            leaf_density: 0.7,
            scale_range: [0.8, 1.2],
        }
    }
}

// ---------------------------------------------------------------------------
// SeededRng — deterministic, no-dep PRNG (LCG)
// ---------------------------------------------------------------------------

/// Simple deterministic LCG pseudo-random number generator.
///
/// Uses the same constants as `generation.rs:build_perm_table`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeededRng {
    state: u64,
}

impl SeededRng {
    /// Create a new PRNG with the given seed.
    pub fn new(seed: u64) -> Self {
        // Advance once so that seed=0 does not start at 0.
        let state = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        Self { state }
    }

    /// Produce the next raw `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self
            .state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.state
    }

    /// Uniform `f32` in `[0, 1)`.
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform `f32` in `[min, max]`.
    pub fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        min + self.next_f32() * (max - min)
    }

    /// Uniform `u32` in `[min, max]` (inclusive).
    pub fn range_u32(&mut self, min: u32, max: u32) -> u32 {
        if min >= max {
            return min;
        }
        let range = (max - min + 1) as u64;
        min + (self.next_u64() % range) as u32
    }
}

// ---------------------------------------------------------------------------
// B2 — TreeBlueprint intermediate representation
// ---------------------------------------------------------------------------

/// A tapered cylinder segment representing wood (trunk or branch).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WoodSegment {
    pub start: Vec3,
    pub end: Vec3,
    pub start_radius: f32,
    pub end_radius: f32,
}

/// A spherical cluster of leaf voxels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LeafCluster {
    pub center: Vec3,
    pub radius: f32,
    pub density: f32,
}

/// Resolution-independent tree representation that can be stamped into any
/// voxel chunk at any resolution.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TreeBlueprint {
    pub origin: Vec3,
    pub wood_segments: Vec<WoodSegment>,
    pub leaf_clusters: Vec<LeafCluster>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
}

// ---------------------------------------------------------------------------
// B3 — Tree generation algorithm
// ---------------------------------------------------------------------------

/// Generate a full tree blueprint from configuration, origin, and seed.
pub fn generate_tree(config: &TreeConfig, origin: Vec3, seed: u64) -> TreeBlueprint {
    let mut rng = SeededRng::new(seed);

    let scale = rng.range_f32(config.scale_range[0], config.scale_range[1]);
    let trunk_height = rng.range_f32(config.trunk_height[0], config.trunk_height[1]) * scale;

    let mut wood_segments: Vec<WoodSegment> = Vec::new();
    let mut leaf_clusters: Vec<LeafCluster> = Vec::new();

    // Root flare segment
    let root_flare_height = config.root_flare_height * scale;
    let root_flare_top = origin + Vec3::Y * root_flare_height;
    wood_segments.push(WoodSegment {
        start: origin,
        end: root_flare_top,
        start_radius: (config.trunk_base_radius + config.root_flare_radius) * scale,
        end_radius: config.trunk_base_radius * scale,
    });

    // Main trunk segment
    let trunk_top = origin + Vec3::Y * trunk_height;
    wood_segments.push(WoodSegment {
        start: root_flare_top,
        end: trunk_top,
        start_radius: config.trunk_base_radius * scale,
        end_radius: config.trunk_tip_radius * scale,
    });

    // Primary branches
    let branch_count = rng.range_u32(
        config.primary_branch_count[0],
        config.primary_branch_count[1],
    );

    let base_azimuth = rng.range_f32(0.0, std::f32::consts::TAU);

    for i in 0..branch_count {
        let frac = if branch_count <= 1 {
            config.first_branch_height_frac
        } else {
            config.first_branch_height_frac
                + (1.0 - config.first_branch_height_frac) * (i as f32 / (branch_count - 1) as f32)
        };

        let attach_y = origin.y + trunk_height * frac;
        let attach_point = Vec3::new(origin.x, attach_y, origin.z);

        // Evenly-spaced azimuth with jitter
        let azimuth = base_azimuth
            + std::f32::consts::TAU * (i as f32 / branch_count as f32)
            + rng.range_f32(-0.3, 0.3);

        generate_branch(
            config,
            &mut rng,
            &mut wood_segments,
            &mut leaf_clusters,
            attach_point,
            azimuth,
            scale,
            config.branch_radius * scale,
            0,
        );
    }

    // Compute bounding box
    let mut bounds_min = origin;
    let mut bounds_max = origin;

    for seg in &wood_segments {
        let max_r = seg.start_radius.max(seg.end_radius);
        expand_bounds(&mut bounds_min, &mut bounds_max, seg.start, max_r);
        expand_bounds(&mut bounds_min, &mut bounds_max, seg.end, max_r);
    }
    for cluster in &leaf_clusters {
        expand_bounds(
            &mut bounds_min,
            &mut bounds_max,
            cluster.center,
            cluster.radius,
        );
    }

    TreeBlueprint {
        origin,
        wood_segments,
        leaf_clusters,
        bounds_min,
        bounds_max,
    }
}

/// Recursively generate a branch (wood segment + leaf clusters + sub-branches).
fn generate_branch(
    config: &TreeConfig,
    rng: &mut SeededRng,
    wood_segments: &mut Vec<WoodSegment>,
    leaf_clusters: &mut Vec<LeafCluster>,
    attach_point: Vec3,
    azimuth: f32,
    scale: f32,
    radius: f32,
    depth: u32,
) {
    let angle_deg = rng.range_f32(config.branch_angle[0], config.branch_angle[1]);
    let angle_rad = angle_deg.to_radians();

    // Direction: angle from vertical (Y-up), rotated around Y by azimuth
    let dir = Vec3::new(
        angle_rad.sin() * azimuth.cos(),
        angle_rad.cos(),
        angle_rad.sin() * azimuth.sin(),
    )
    .normalize();

    let length = rng.range_f32(config.branch_length[0], config.branch_length[1])
        * scale
        * config.sub_branch_length_factor.powi(depth as i32);

    let end_point = attach_point + dir * length;
    let end_radius = radius * 0.6; // taper toward tip

    wood_segments.push(WoodSegment {
        start: attach_point,
        end: end_point,
        start_radius: radius,
        end_radius,
    });

    // Leaf clusters at the endpoint
    let cluster_count = rng.range_u32(
        config.leaf_clusters_per_endpoint[0],
        config.leaf_clusters_per_endpoint[1],
    );
    for _ in 0..cluster_count {
        let offset = Vec3::new(
            rng.range_f32(-0.5, 0.5) * config.leaf_cluster_radius * scale,
            rng.range_f32(-0.3, 0.5) * config.leaf_cluster_radius * scale,
            rng.range_f32(-0.5, 0.5) * config.leaf_cluster_radius * scale,
        );
        leaf_clusters.push(LeafCluster {
            center: end_point + offset,
            radius: config.leaf_cluster_radius * scale,
            density: config.leaf_density,
        });
    }

    // Recurse for sub-branches
    if depth < config.max_branch_depth {
        let sub_count = rng.range_u32(config.sub_branch_count[0], config.sub_branch_count[1]);
        for j in 0..sub_count {
            let sub_azimuth = azimuth
                + std::f32::consts::TAU * (j as f32 / sub_count.max(1) as f32)
                + rng.range_f32(-0.5, 0.5);
            let sub_radius = radius * config.sub_branch_radius_factor;
            generate_branch(
                config,
                rng,
                wood_segments,
                leaf_clusters,
                end_point,
                sub_azimuth,
                scale,
                sub_radius,
                depth + 1,
            );
        }
    }
}

/// Expand axis-aligned bounding box to include a point ± radius.
fn expand_bounds(bounds_min: &mut Vec3, bounds_max: &mut Vec3, point: Vec3, radius: f32) {
    let r = Vec3::splat(radius);
    *bounds_min = bounds_min.min(point - r);
    *bounds_max = bounds_max.max(point + r);
}

// ---------------------------------------------------------------------------
// Voxel stamping
// ---------------------------------------------------------------------------

/// Stamp wood segments into a voxel chunk.
///
/// For each segment, voxels within its tapered cylinder are set to `WOOD` with
/// density based on distance from the segment centreline (1.0 at centre,
/// smooth fall-off at the surface).
pub fn stamp_wood_segments(
    chunk: &mut VoxelChunk,
    chunk_origin: Vec3,
    resolution: usize,
    voxel_scale: f32,
    segments: &[WoodSegment],
) {
    let voxel_scale = voxel_scale.max(1e-4);

    for seg in segments {
        let max_radius = seg.start_radius.max(seg.end_radius);

        // AABB of the segment in world space, padded by max radius.
        let seg_min = seg.start.min(seg.end) - Vec3::splat(max_radius);
        let seg_max = seg.start.max(seg.end) + Vec3::splat(max_radius);

        // Convert to local voxel indices (clamped to chunk).
        let lx_min = world_to_local_clamped(seg_min.x, chunk_origin.x, voxel_scale, resolution);
        let lx_max = world_to_local_clamped(seg_max.x, chunk_origin.x, voxel_scale, resolution);
        let ly_min = world_to_local_clamped(seg_min.y, chunk_origin.y, voxel_scale, resolution);
        let ly_max = world_to_local_clamped(seg_max.y, chunk_origin.y, voxel_scale, resolution);
        let lz_min = world_to_local_clamped(seg_min.z, chunk_origin.z, voxel_scale, resolution);
        let lz_max = world_to_local_clamped(seg_max.z, chunk_origin.z, voxel_scale, resolution);

        let seg_dir = seg.end - seg.start;
        let seg_len_sq = seg_dir.length_squared();

        for lx in lx_min..=lx_max {
            for ly in ly_min..=ly_max {
                for lz in lz_min..=lz_max {
                    let world_pos = Vec3::new(
                        chunk_origin.x + lx as f32 * voxel_scale,
                        chunk_origin.y + ly as f32 * voxel_scale,
                        chunk_origin.z + lz as f32 * voxel_scale,
                    );

                    // Closest point on segment + interpolation parameter t.
                    let t = if seg_len_sq < 1e-8 {
                        0.0
                    } else {
                        ((world_pos - seg.start).dot(seg_dir) / seg_len_sq).clamp(0.0, 1.0)
                    };

                    let closest = seg.start + seg_dir * t;
                    let dist = (world_pos - closest).length();

                    let radius_at_t = seg.start_radius + (seg.end_radius - seg.start_radius) * t;

                    if dist <= radius_at_t {
                        // Density: 1.0 at centreline, smooth fall-off at surface.
                        let density = if radius_at_t > 1e-6 {
                            (1.0 - (dist / radius_at_t)).clamp(0.0, 1.0)
                        } else {
                            1.0
                        };

                        // Only overwrite if new density is higher (avoid erasing
                        // existing wood written by an overlapping segment).
                        let existing = chunk.get_voxel(lx, ly, lz);
                        if existing.is_air() || density > existing.density {
                            chunk.set_voxel(
                                lx,
                                ly,
                                lz,
                                Voxel {
                                    material: VoxelMaterialId::WOOD,
                                    density,
                                },
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Stamp leaf clusters into a voxel chunk.
///
/// Fills spherical regions with `LEAVES` voxels, skipping voxels that already
/// contain wood.
pub fn stamp_leaf_clusters(
    chunk: &mut VoxelChunk,
    chunk_origin: Vec3,
    resolution: usize,
    voxel_scale: f32,
    clusters: &[LeafCluster],
) {
    let voxel_scale = voxel_scale.max(1e-4);

    for cluster in clusters {
        let c_min = cluster.center - Vec3::splat(cluster.radius);
        let c_max = cluster.center + Vec3::splat(cluster.radius);

        let lx_min = world_to_local_clamped(c_min.x, chunk_origin.x, voxel_scale, resolution);
        let lx_max = world_to_local_clamped(c_max.x, chunk_origin.x, voxel_scale, resolution);
        let ly_min = world_to_local_clamped(c_min.y, chunk_origin.y, voxel_scale, resolution);
        let ly_max = world_to_local_clamped(c_max.y, chunk_origin.y, voxel_scale, resolution);
        let lz_min = world_to_local_clamped(c_min.z, chunk_origin.z, voxel_scale, resolution);
        let lz_max = world_to_local_clamped(c_max.z, chunk_origin.z, voxel_scale, resolution);

        let radius_sq = cluster.radius * cluster.radius;

        for lx in lx_min..=lx_max {
            for ly in ly_min..=ly_max {
                for lz in lz_min..=lz_max {
                    let world_pos = Vec3::new(
                        chunk_origin.x + lx as f32 * voxel_scale,
                        chunk_origin.y + ly as f32 * voxel_scale,
                        chunk_origin.z + lz as f32 * voxel_scale,
                    );
                    let dist_sq = (world_pos - cluster.center).length_squared();
                    if dist_sq <= radius_sq {
                        let existing = chunk.get_voxel(lx, ly, lz);
                        // Don't overwrite wood
                        if existing.material != VoxelMaterialId::WOOD {
                            let density = cluster.density
                                * (1.0 - (dist_sq / radius_sq).sqrt()).clamp(0.0, 1.0);
                            if density > 0.01 {
                                chunk.set_voxel(
                                    lx,
                                    ly,
                                    lz,
                                    Voxel {
                                        material: VoxelMaterialId::LEAVES,
                                        density,
                                    },
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Convert a world-space coordinate to a local voxel index, clamped to
/// `[0, resolution-1]`.
fn world_to_local_clamped(world: f32, origin: f32, voxel_scale: f32, resolution: usize) -> usize {
    let local = ((world - origin) / voxel_scale).floor() as i64;
    local.clamp(0, resolution as i64 - 1) as usize
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // -- SeededRng ---------------------------------------------------------

    #[test]
    fn test_seeded_rng_determinism() {
        let mut a = SeededRng::new(42);
        let mut b = SeededRng::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn test_seeded_rng_different_seeds_differ() {
        let mut a = SeededRng::new(1);
        let mut b = SeededRng::new(2);
        // At least one of the first 10 values should differ.
        let differs = (0..10).any(|_| a.next_u64() != b.next_u64());
        assert!(differs);
    }

    #[test]
    fn test_seeded_rng_f32_range() {
        let mut rng = SeededRng::new(99);
        for _ in 0..200 {
            let v = rng.next_f32();
            assert!((0.0..1.0).contains(&v), "next_f32 out of range: {v}");
        }
    }

    #[test]
    fn test_seeded_rng_range_f32() {
        let mut rng = SeededRng::new(77);
        for _ in 0..200 {
            let v = rng.range_f32(2.0, 5.0);
            assert!((2.0..=5.0).contains(&v), "range_f32 out of range: {v}");
        }
    }

    #[test]
    fn test_seeded_rng_range_u32() {
        let mut rng = SeededRng::new(123);
        for _ in 0..200 {
            let v = rng.range_u32(3, 7);
            assert!((3..=7).contains(&v), "range_u32 out of range: {v}");
        }
    }

    #[test]
    fn test_seeded_rng_range_u32_same_min_max() {
        let mut rng = SeededRng::new(1);
        assert_eq!(rng.range_u32(5, 5), 5);
    }

    // -- Species presets ---------------------------------------------------

    #[test]
    fn test_species_presets_valid() {
        let presets = [
            TreeConfig::oak(),
            TreeConfig::pine(),
            TreeConfig::birch(),
            TreeConfig::willow(),
        ];
        for cfg in &presets {
            assert!(cfg.trunk_height[0] > 0.0);
            assert!(cfg.trunk_height[1] >= cfg.trunk_height[0]);
            assert!(cfg.trunk_base_radius > 0.0);
            assert!(cfg.primary_branch_count[1] >= cfg.primary_branch_count[0]);
            assert!(cfg.branch_angle[1] >= cfg.branch_angle[0]);
            assert!(cfg.leaf_cluster_radius > 0.0);
            assert!(cfg.scale_range[0] > 0.0);
            assert!(cfg.scale_range[1] >= cfg.scale_range[0]);
        }
    }

    // -- TreeBlueprint generation ------------------------------------------

    #[test]
    fn test_generate_tree_non_empty() {
        let bp = generate_tree(&TreeConfig::oak(), Vec3::ZERO, 42);
        assert!(
            !bp.wood_segments.is_empty(),
            "expected at least one wood segment"
        );
        assert!(
            !bp.leaf_clusters.is_empty(),
            "expected at least one leaf cluster"
        );
    }

    #[test]
    fn test_generate_tree_deterministic() {
        let a = generate_tree(&TreeConfig::pine(), Vec3::new(10.0, 0.0, 10.0), 999);
        let b = generate_tree(&TreeConfig::pine(), Vec3::new(10.0, 0.0, 10.0), 999);
        assert_eq!(a.wood_segments.len(), b.wood_segments.len());
        assert_eq!(a.leaf_clusters.len(), b.leaf_clusters.len());
        assert_eq!(a.bounds_min, b.bounds_min);
        assert_eq!(a.bounds_max, b.bounds_max);
    }

    #[test]
    fn test_generate_tree_bounds_contain_geometry() {
        let bp = generate_tree(&TreeConfig::birch(), Vec3::new(5.0, 0.0, 5.0), 7);
        for seg in &bp.wood_segments {
            assert!(
                seg.start.cmpge(bp.bounds_min).all(),
                "segment start below bounds_min"
            );
            assert!(
                seg.start.cmple(bp.bounds_max).all(),
                "segment start above bounds_max"
            );
            assert!(
                seg.end.cmpge(bp.bounds_min).all(),
                "segment end below bounds_min"
            );
            assert!(
                seg.end.cmple(bp.bounds_max).all(),
                "segment end above bounds_max"
            );
        }
        for cluster in &bp.leaf_clusters {
            let c_min = cluster.center - Vec3::splat(cluster.radius);
            let c_max = cluster.center + Vec3::splat(cluster.radius);
            assert!(
                c_min.cmpge(bp.bounds_min).all(),
                "cluster min below bounds_min"
            );
            assert!(
                c_max.cmple(bp.bounds_max).all(),
                "cluster max above bounds_max"
            );
        }
    }

    #[test]
    fn test_generate_tree_trunk_starts_at_origin() {
        let origin = Vec3::new(3.0, 1.0, 7.0);
        let bp = generate_tree(&TreeConfig::oak(), origin, 55);
        // First segment (root flare) should start at origin.
        assert_eq!(bp.wood_segments[0].start, origin);
    }

    #[test]
    fn test_generate_tree_all_species() {
        // Ensure every preset can generate without panic.
        for cfg in &[
            TreeConfig::oak(),
            TreeConfig::pine(),
            TreeConfig::birch(),
            TreeConfig::willow(),
        ] {
            let bp = generate_tree(cfg, Vec3::ZERO, 0);
            assert!(!bp.wood_segments.is_empty());
        }
    }

    // -- stamp_wood_segments -----------------------------------------------

    #[test]
    fn test_stamp_wood_segments_places_wood() {
        let mut chunk = VoxelChunk::with_resolution(glam::IVec3::ZERO, 32);
        let voxel_scale = 0.5;
        let chunk_origin = Vec3::ZERO;

        // Vertical segment in the middle of the chunk.
        let segments = vec![WoodSegment {
            start: Vec3::new(8.0, 0.0, 8.0),
            end: Vec3::new(8.0, 4.0, 8.0),
            start_radius: 0.8,
            end_radius: 0.4,
        }];

        stamp_wood_segments(&mut chunk, chunk_origin, 32, voxel_scale, &segments);

        // Expect wood at the column (16, ?, 16) in local space (8.0/0.5 = 16).
        let mut found_wood = false;
        for ly in 0..32 {
            let v = chunk.get_voxel(16, ly, 16);
            if v.material == VoxelMaterialId::WOOD {
                found_wood = true;
                assert!(v.density > 0.0, "wood density should be positive");
                break;
            }
        }
        assert!(found_wood, "expected at least one WOOD voxel");
    }

    #[test]
    fn test_stamp_wood_segments_center_density_is_one() {
        let mut chunk = VoxelChunk::with_resolution(glam::IVec3::ZERO, 32);
        let voxel_scale = 0.5;

        // Thick vertical segment exactly on a voxel centre.
        let segments = vec![WoodSegment {
            start: Vec3::new(4.0, 0.0, 4.0),
            end: Vec3::new(4.0, 4.0, 4.0),
            start_radius: 2.0,
            end_radius: 2.0,
        }];

        stamp_wood_segments(&mut chunk, Vec3::ZERO, 32, voxel_scale, &segments);

        // Voxel at the exact centre of the cylinder (local 8,4,8).
        let v = chunk.get_voxel(8, 4, 8);
        assert_eq!(v.material, VoxelMaterialId::WOOD);
        assert!(
            (v.density - 1.0).abs() < 0.01,
            "expected density ~1.0 at centre, got {}",
            v.density,
        );
    }

    #[test]
    fn test_stamp_wood_segments_outside_is_air() {
        let mut chunk = VoxelChunk::with_resolution(glam::IVec3::ZERO, 16);
        let voxel_scale = 1.0;

        // Thin segment far from chunk corner.
        let segments = vec![WoodSegment {
            start: Vec3::new(8.0, 0.0, 8.0),
            end: Vec3::new(8.0, 8.0, 8.0),
            start_radius: 0.3,
            end_radius: 0.3,
        }];

        stamp_wood_segments(&mut chunk, Vec3::ZERO, 16, voxel_scale, &segments);

        // Corner voxel should still be air.
        assert!(chunk.get_voxel(0, 0, 0).is_air());
    }
}
