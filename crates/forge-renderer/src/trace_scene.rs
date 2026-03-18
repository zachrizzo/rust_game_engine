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
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SurfaceCard {
    pub handle: SurfaceCardHandle,
    pub center: [f32; 3],
    pub normal: [f32; 3],
    pub extent: [f32; 2],
    pub source_entity_id: u64,
}

/// Shared surface-cache state for GI and reflections.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SurfaceCache {
    pub resolution: u32,
    pub cards: Vec<SurfaceCard>,
}

/// One radiance-cache clipmap level.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RadianceClipmap {
    pub level: u32,
    pub probe_resolution: u32,
    pub world_center: [f32; 3],
}

/// Shared radiance-cache state for indirect lighting.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RadianceCache {
    pub clipmaps: Vec<RadianceClipmap>,
    pub temporal_weight: f32,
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
                cards: vec![SurfaceCard {
                    handle: SurfaceCardHandle(7),
                    center: [0.0, 1.0, 2.0],
                    normal: [0.0, 1.0, 0.0],
                    extent: [2.0, 3.0],
                    source_entity_id: 42,
                }],
            },
            radiance_cache: RadianceCache {
                clipmaps: vec![RadianceClipmap {
                    level: 0,
                    probe_resolution: 24,
                    world_center: [0.0, 0.0, 0.0],
                }],
                temporal_weight: 0.9,
            },
        };

        let json = serde_json::to_string(&scene).expect("serialize trace scene");
        let restored: TraceScene = serde_json::from_str(&json).expect("deserialize trace scene");
        assert_eq!(scene, restored);
    }
}
