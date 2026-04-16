//! Shared scene-representation contracts for GI and reflection tracing.

use serde::{Deserialize, Serialize};

/// Stable handle for one mesh SDF inside the shared atlas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MeshSdfHandle(pub u32);

/// Stable handle for one terrain distance volume.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TerrainDistanceFieldHandle(pub u32);

/// Stable handle for one surface-cache card.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SurfaceCardHandle(pub u32);

/// One mesh SDF instance registered with the trace scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshSdfInstance {
    pub entity_id: u64,
    pub handle: MeshSdfHandle,
    pub transform: [[f32; 4]; 4],
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
}

/// Residency and capacity information for the mesh SDF atlas.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MeshSdfAtlas {
    pub resolution: u32,
    pub capacity: u32,
    pub resident_meshes: Vec<MeshSdfHandle>,
}

/// Distance-field representation for voxel terrain chunks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TerrainDistanceField {
    pub handle: TerrainDistanceFieldHandle,
    pub chunk_resolution: u32,
    pub clipmap_levels: u32,
    pub chunk_positions: Vec<[i32; 3]>,
}

/// One surface-cache card used for hit-lighting reuse.
///
/// Each card represents a small rectangular patch on a mesh surface.
/// Cards cache pre-lit radiance (direct + indirect) in a shared atlas
/// texture so that ray-traced hits can quickly look up lighting without
/// re-shading.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SurfaceCard {
    pub handle: SurfaceCardHandle,
    /// World-space center of the card.
    pub center: [f32; 3],
    /// World-space normal of the card face.
    pub normal: [f32; 3],
    /// Half-extent of the card in tangent/bitangent directions.
    pub extent: [f32; 2],
    /// Entity that owns this card.
    pub source_entity_id: u64,
    /// Tangent vector (together with normal and bitangent forms the card frame).
    pub tangent: [f32; 3],
    /// Bitangent vector.
    pub bitangent: [f32; 3],
    /// Texel region in the shared atlas: (x, y, w, h) in texels.
    pub atlas_rect: [u32; 4],
    /// Whether the card's lighting is stale and needs re-rendering.
    pub dirty: bool,
    /// Number of frames since the card was last updated.
    pub age: u32,
}

/// Shared surface-cache state for GI and reflections.
///
/// The surface cache stores pre-lit cards on mesh surfaces. Each frame a
/// subset of cards is re-lit with direct and indirect illumination. When a
/// ray hits a surface during GI or reflection tracing, the closest card is
/// looked up and its cached radiance returned instead of performing a full
/// shade.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SurfaceCache {
    /// Atlas resolution (square, e.g. 1024 means 1024x1024).
    pub resolution: u32,
    /// Per-card texel resolution (each card occupies card_texels x card_texels in the atlas).
    pub card_texels: u32,
    /// All registered surface cards.
    pub cards: Vec<SurfaceCard>,
    /// Maximum number of cards to re-light per frame.
    pub max_updates_per_frame: u32,
    /// Next card index to update (round-robin cursor).
    pub update_cursor: u32,
}

impl SurfaceCache {
    /// Create a surface cache with the given atlas resolution and per-card texel size.
    pub fn with_resolution(resolution: u32, card_texels: u32) -> Self {
        Self {
            resolution,
            card_texels: card_texels.max(1),
            cards: Vec::new(),
            max_updates_per_frame: 32,
            update_cursor: 0,
        }
    }

    /// Maximum number of cards that fit in the atlas.
    pub fn capacity(&self) -> u32 {
        if self.card_texels == 0 {
            return 0;
        }
        let cols = self.resolution / self.card_texels;
        let rows = self.resolution / self.card_texels;
        cols * rows
    }

    /// Add a card and assign it an atlas rect. Returns `None` if the atlas is full.
    pub fn add_card(&mut self, mut card: SurfaceCard) -> Option<SurfaceCardHandle> {
        let ct = self.card_texels.max(1);
        let cols = self.resolution / ct;
        let idx = self.cards.len() as u32;
        if cols == 0 || idx >= self.capacity() {
            return None;
        }
        let col = idx % cols;
        let row = idx / cols;
        card.atlas_rect = [col * ct, row * ct, ct, ct];
        card.handle = SurfaceCardHandle(idx);
        card.dirty = true;
        let handle = card.handle;
        self.cards.push(card);
        Some(handle)
    }

    /// Return the next batch of card indices that need relighting this frame.
    pub fn cards_to_update(&mut self) -> Vec<u32> {
        if self.cards.is_empty() {
            return Vec::new();
        }
        let count = self.max_updates_per_frame.min(self.cards.len() as u32);
        let mut indices = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let idx = self.update_cursor % self.cards.len() as u32;
            indices.push(idx);
            self.update_cursor = self.update_cursor.wrapping_add(1);
        }
        // Prioritize dirty cards
        indices.sort_by(|a, b| {
            let da = self.cards[*a as usize].dirty;
            let db = self.cards[*b as usize].dirty;
            db.cmp(&da)
        });
        indices
    }
}

/// Snap a 3-component position to a grid with the given cell size.
fn snap_to_grid(pos: [f32; 3], cell_size: f32) -> [f32; 3] {
    let mut result = [0.0f32; 3];
    for axis in 0..3 {
        result[axis] = (pos[axis] / cell_size).round() * cell_size;
    }
    result
}

/// One radiance-cache clipmap level.
///
/// Each level is a 3D grid of irradiance probes centered on the camera.
/// Outer levels cover more world space with coarser spacing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RadianceClipmap {
    /// Cascade index (0 = finest, highest detail).
    pub level: u32,
    /// Number of probes per axis (cube grid: resolution^3 probes total).
    pub probe_resolution: u32,
    /// World-space center of this clipmap (snapped to probe grid).
    pub world_center: [f32; 3],
    /// World-space extent of one cell at this level.
    pub cell_size: f32,
    /// Number of SH coefficients per probe (e.g. 9 for L2 SH).
    pub sh_order: u32,
    /// Total probes = probe_resolution^3.
    pub total_probes: u32,
    /// Flat buffer offset into the shared irradiance data.
    pub data_offset: u32,
}

impl RadianceClipmap {
    /// Create a clipmap level with the given parameters.
    pub fn new(level: u32, probe_resolution: u32, cell_size: f32, center: [f32; 3]) -> Self {
        let total = probe_resolution * probe_resolution * probe_resolution;
        Self {
            level,
            probe_resolution,
            world_center: center,
            cell_size,
            sh_order: 9, // L2 spherical harmonics
            total_probes: total,
            data_offset: 0,
        }
    }

    /// World-space half-extent of this clipmap level.
    pub fn half_extent(&self) -> f32 {
        self.cell_size * self.probe_resolution as f32 * 0.5
    }

    /// Snap the center to the probe grid to avoid swimming artifacts.
    pub fn snap_center(&mut self, camera_pos: [f32; 3]) {
        if self.cell_size <= 0.0 {
            return;
        }
        self.world_center = snap_to_grid(camera_pos, self.cell_size);
    }

    /// Convert a world position to a probe grid index (i, j, k), or `None` if out of bounds.
    pub fn world_to_probe(&self, world_pos: [f32; 3]) -> Option<[u32; 3]> {
        let he = self.half_extent();
        let res = self.probe_resolution;
        let cs = self.cell_size;
        if cs <= 0.0 || res == 0 {
            return None;
        }

        let mut idx = [0u32; 3];
        for axis in 0..3 {
            let local = world_pos[axis] - (self.world_center[axis] - he);
            let i = (local / cs) as i32;
            if i < 0 || i >= res as i32 {
                return None;
            }
            idx[axis] = i as u32;
        }
        Some(idx)
    }

    /// Flat index from 3D probe coordinates.
    pub fn probe_flat_index(&self, ijk: [u32; 3]) -> u32 {
        let r = self.probe_resolution;
        ijk[2] * r * r + ijk[1] * r + ijk[0]
    }
}

/// Shared radiance-cache state for indirect lighting.
///
/// Camera-centered clipmapped radiance probes for diffuse GI.
/// Each frame, a subset of probes is traced against SDFs to accumulate
/// irradiance stored as L2 spherical harmonics.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RadianceCache {
    /// Cascade levels (finest first).
    pub clipmaps: Vec<RadianceClipmap>,
    /// Blend weight for temporal accumulation (0..1). Higher = more history reuse.
    pub temporal_weight: f32,
    /// Maximum probes to trace per frame across all levels.
    pub max_probes_per_frame: u32,
    /// Number of rays per probe per update.
    pub rays_per_probe: u32,
    /// Round-robin cursor for probe updates.
    pub update_cursor: u32,
}

impl RadianceCache {
    /// Create a radiance cache with the given number of cascade levels.
    ///
    /// Each level doubles the cell size from the previous one.
    /// `base_cell_size` is the finest level's cell spacing.
    /// `probe_resolution` is probes-per-axis for each level.
    pub fn new(
        num_levels: u32,
        probe_resolution: u32,
        base_cell_size: f32,
        center: [f32; 3],
    ) -> Self {
        let mut clipmaps = Vec::with_capacity(num_levels as usize);
        let mut offset = 0u32;
        for level in 0..num_levels {
            let cell_size = base_cell_size * (1 << level) as f32;
            let mut cm = RadianceClipmap::new(level, probe_resolution, cell_size, center);
            cm.data_offset = offset;
            offset += cm.total_probes * cm.sh_order;
            clipmaps.push(cm);
        }
        Self {
            clipmaps,
            temporal_weight: 0.95,
            max_probes_per_frame: 256,
            rays_per_probe: 64,
            update_cursor: 0,
        }
    }

    /// Total SH coefficient count across all levels.
    pub fn total_sh_coefficients(&self) -> u32 {
        self.clipmaps
            .iter()
            .map(|cm| cm.total_probes * cm.sh_order)
            .sum()
    }

    /// Snap all clipmap centers to the camera position.
    pub fn snap_to_camera(&mut self, camera_pos: [f32; 3]) {
        for cm in &mut self.clipmaps {
            cm.snap_center(camera_pos);
        }
    }

    /// Return indices of probes to update this frame (round-robin across all levels).
    pub fn probes_to_update(&mut self) -> Vec<(u32, u32)> {
        let total: u32 = self.clipmaps.iter().map(|cm| cm.total_probes).sum();
        if total == 0 {
            return Vec::new();
        }
        let count = self.max_probes_per_frame.min(total);
        let mut result = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let global_idx = self.update_cursor % total;
            // Find which level this probe belongs to
            let mut running = 0u32;
            for cm in &self.clipmaps {
                if global_idx < running + cm.total_probes {
                    let local_idx = global_idx - running;
                    result.push((cm.level, local_idx));
                    break;
                }
                running += cm.total_probes;
            }
            self.update_cursor = self.update_cursor.wrapping_add(1);
        }
        result
    }
}

/// Aggregated trace-scene contract shared by screen, software, and hardware tracing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TraceScene {
    pub mesh_sdf_atlas: MeshSdfAtlas,
    pub mesh_instances: Vec<MeshSdfInstance>,
    pub terrain_fields: Vec<TerrainDistanceField>,
    pub surface_cache: SurfaceCache,
    pub radiance_cache: RadianceCache,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_scene_defaults_are_empty() {
        let scene = TraceScene::default();
        assert_eq!(scene.mesh_sdf_atlas.capacity, 0);
        assert!(scene.mesh_instances.is_empty());
        assert!(scene.terrain_fields.is_empty());
        assert!(scene.surface_cache.cards.is_empty());
        assert!(scene.radiance_cache.clipmaps.is_empty());
    }

    #[test]
    fn trace_scene_serde_roundtrip() {
        let scene = TraceScene {
            mesh_sdf_atlas: MeshSdfAtlas {
                resolution: 64,
                capacity: 8,
                resident_meshes: vec![MeshSdfHandle(1)],
            },
            mesh_instances: vec![MeshSdfInstance {
                entity_id: 42,
                handle: MeshSdfHandle(1),
                transform: glam::Mat4::IDENTITY.to_cols_array_2d(),
                bounds_min: [-1.0, -1.0, -1.0],
                bounds_max: [1.0, 1.0, 1.0],
            }],
            terrain_fields: vec![TerrainDistanceField {
                handle: TerrainDistanceFieldHandle(2),
                chunk_resolution: 32,
                clipmap_levels: 3,
                chunk_positions: vec![[0, 0, 0]],
            }],
            surface_cache: SurfaceCache {
                resolution: 128,
                card_texels: 8,
                cards: vec![SurfaceCard {
                    handle: SurfaceCardHandle(7),
                    center: [0.0, 1.0, 2.0],
                    normal: [0.0, 1.0, 0.0],
                    extent: [2.0, 3.0],
                    source_entity_id: 42,
                    tangent: [1.0, 0.0, 0.0],
                    bitangent: [0.0, 0.0, 1.0],
                    atlas_rect: [0, 0, 8, 8],
                    dirty: true,
                    age: 0,
                }],
                max_updates_per_frame: 32,
                update_cursor: 0,
            },
            radiance_cache: RadianceCache {
                clipmaps: vec![RadianceClipmap {
                    level: 0,
                    probe_resolution: 24,
                    world_center: [0.0, 0.0, 0.0],
                    cell_size: 1.0,
                    sh_order: 9,
                    total_probes: 24 * 24 * 24,
                    data_offset: 0,
                }],
                temporal_weight: 0.9,
                max_probes_per_frame: 256,
                rays_per_probe: 64,
                update_cursor: 0,
            },
        };

        use crate::test_utils::assert_json_roundtrip;
        assert_json_roundtrip!(scene, TraceScene);
    }
}
