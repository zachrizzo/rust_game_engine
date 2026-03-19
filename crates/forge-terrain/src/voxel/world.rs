use std::collections::HashMap;

use rayon::prelude::*;

use super::chunk::{ChunkMesh, VoxelChunk};
use super::config::{MeshingMode, VoxelWorldConfig};
use super::generation::{
    chunk_world_origin, generate_chunk_with_resolution, replay_fill_region_edit,
    replay_sculpt_sphere_edit, replay_set_voxel_edit,
};
use super::settings::{VoxelEditOp, VoxelWorldSettings};
use super::{Voxel, VoxelMaterial, default_materials};

pub struct VoxelWorld {
    pub chunks: HashMap<glam::IVec3, VoxelChunk>,
    pub config: VoxelWorldConfig,
    pub materials: Vec<VoxelMaterial>,
}

impl VoxelWorld {
    pub fn new(config: VoxelWorldConfig) -> Self {
        Self {
            chunks: HashMap::new(),
            config,
            materials: default_materials(),
        }
    }

    pub fn from_settings(settings: &VoxelWorldSettings) -> Self {
        let mut world = Self::new(settings.as_world_config());
        world.rebuild_from_settings(settings);
        world
    }

    fn world_to_chunk(&self, coord: i32) -> (i32, usize) {
        let cs = self.config.chunk_resolution() as i32;
        let chunk = coord.div_euclid(cs);
        let local = coord.rem_euclid(cs) as usize;
        (chunk, local)
    }

    fn ensure_chunk(&mut self, chunk_pos: glam::IVec3) -> &mut VoxelChunk {
        let resolution = self.config.chunk_resolution();
        self.chunks
            .entry(chunk_pos)
            .or_insert_with(|| VoxelChunk::with_resolution(chunk_pos, resolution))
    }

    fn vertical_chunk_count(&self) -> i32 {
        let terrain_top = (self.config.world_gen.base_height
            + self.config.world_gen.height_amplitude)
            .max(self.config.world_gen.sea_level) as f32;
        let headroom = 14.0;
        ((terrain_top + headroom) / self.config.chunk_world_span())
            .ceil()
            .max(1.0) as i32
    }

    pub fn get_voxel(&self, world_x: i32, world_y: i32, world_z: i32) -> Voxel {
        let (cx, lx) = self.world_to_chunk(world_x);
        let (cy, ly) = self.world_to_chunk(world_y);
        let (cz, lz) = self.world_to_chunk(world_z);
        let chunk_pos = glam::IVec3::new(cx, cy, cz);

        match self.chunks.get(&chunk_pos) {
            Some(chunk) => chunk.get_voxel(lx, ly, lz),
            None => Voxel::air(),
        }
    }

    pub fn set_voxel(&mut self, world_x: i32, world_y: i32, world_z: i32, voxel: Voxel) {
        let (cx, lx) = self.world_to_chunk(world_x);
        let (cy, ly) = self.world_to_chunk(world_y);
        let (cz, lz) = self.world_to_chunk(world_z);
        let chunk_pos = glam::IVec3::new(cx, cy, cz);

        let chunk = self.ensure_chunk(chunk_pos);
        chunk.set_voxel(lx, ly, lz, voxel);
    }

    pub fn generate_terrain(&mut self) {
        self.chunks.clear();
        let resolution = self.config.chunk_resolution();
        let voxel_scale = self.config.effective_voxel_scale();
        let effective_radius = self.config.chunk_load_radius as i32;
        let y_chunks = self.vertical_chunk_count();
        let gen_config = self.config.world_gen.clone();

        let mut positions = Vec::new();
        for cx in -effective_radius..=effective_radius {
            for cy in 0..y_chunks {
                for cz in -effective_radius..=effective_radius {
                    positions.push(glam::IVec3::new(cx, cy, cz));
                }
            }
        }

        let chunks: Vec<_> = positions
            .par_iter()
            .map(|&pos| {
                let chunk =
                    generate_chunk_with_resolution(pos, &gen_config, resolution, voxel_scale);
                (pos, chunk)
            })
            .collect();

        self.chunks = chunks.into_iter().collect();
    }

    pub fn rebuild_from_settings(&mut self, settings: &VoxelWorldSettings) {
        self.config = settings.as_world_config();
        self.materials = if settings.materials.is_empty() {
            default_materials()
        } else {
            settings.materials.clone()
        };
        self.generate_terrain();
        self.apply_edits(&settings.edits);
    }

    fn material_id_by_name(&self, name: &str) -> super::VoxelMaterialId {
        self.materials
            .iter()
            .find(|material| material.name.eq_ignore_ascii_case(name))
            .map(|material| material.id)
            .unwrap_or_else(|| match name.to_ascii_lowercase().as_str() {
                "air" => super::VoxelMaterialId::AIR,
                "stone" => super::VoxelMaterialId::STONE,
                "dirt" => super::VoxelMaterialId::DIRT,
                "grass" => super::VoxelMaterialId::GRASS,
                "sand" => super::VoxelMaterialId::SAND,
                "water" => super::VoxelMaterialId::WATER,
                "iron ore" | "iron_ore" => super::VoxelMaterialId::IRON_ORE,
                "gold ore" | "gold_ore" => super::VoxelMaterialId::GOLD_ORE,
                "diamond" => super::VoxelMaterialId::DIAMOND,
                "wood" => super::VoxelMaterialId::WOOD,
                "leaves" => super::VoxelMaterialId::LEAVES,
                "lava" => super::VoxelMaterialId::LAVA,
                _ => super::VoxelMaterialId::STONE,
            })
    }

    fn apply_edits(&mut self, edits: &[VoxelEditOp]) {
        let chunk_resolution = self.config.chunk_resolution();
        let voxel_scale = self.config.effective_voxel_scale();

        for edit in edits {
            match edit {
                VoxelEditOp::SetVoxel {
                    pos,
                    material,
                    density,
                } => {
                    let material_id = self.material_id_by_name(material);
                    for (chunk_pos, chunk) in &mut self.chunks {
                        replay_set_voxel_edit(
                            chunk,
                            chunk_world_origin(*chunk_pos),
                            chunk_resolution,
                            voxel_scale,
                            *pos,
                            material_id,
                            *density,
                        );
                    }
                }
                VoxelEditOp::FillRegion {
                    min,
                    max,
                    material,
                    density,
                } => {
                    let material_id = self.material_id_by_name(material);
                    for (chunk_pos, chunk) in &mut self.chunks {
                        replay_fill_region_edit(
                            chunk,
                            chunk_world_origin(*chunk_pos),
                            chunk_resolution,
                            voxel_scale,
                            *min,
                            *max,
                            material_id,
                            *density,
                        );
                    }
                }
                VoxelEditOp::SculptSphere {
                    center,
                    radius,
                    material,
                    density,
                } => {
                    let material_id = self.material_id_by_name(material);
                    for (chunk_pos, chunk) in &mut self.chunks {
                        replay_sculpt_sphere_edit(
                            chunk,
                            chunk_world_origin(*chunk_pos),
                            chunk_resolution,
                            voxel_scale,
                            *center,
                            *radius,
                            material_id,
                            *density,
                        );
                    }
                }
            }
        }
    }

    pub fn mesh_chunk(&self, chunk_pos: &glam::IVec3) -> Option<ChunkMesh> {
        let chunk = self.chunks.get(chunk_pos)?;
        let vs = self.config.effective_voxel_scale();
        let orig_res = self.config.chunk_resolution();
        let mesh = match self.config.meshing_mode {
            MeshingMode::Blocky => super::meshing_blocky::mesh_chunk_blocky_with_neighbors(
                chunk,
                &self.materials,
                |wx, wy, wz| self.get_voxel(wx, wy, wz),
                vs,
                orig_res,
            ),
            MeshingMode::MarchingCubes => {
                super::meshing_marching_cubes::mesh_chunk_marching_cubes_with_neighbors(
                    chunk,
                    &self.materials,
                    |wx, wy, wz| self.get_voxel(wx, wy, wz),
                    vs,
                    orig_res,
                )
            }
        };

        Some(mesh)
    }

    /// Mesh a chunk at a reduced level of detail. `lod_divisor` of 1 means full
    /// resolution (equivalent to `mesh_chunk`), 2 means half, 4 means quarter, etc.
    pub fn mesh_chunk_lod(&self, chunk_pos: &glam::IVec3, lod_divisor: u32) -> Option<ChunkMesh> {
        let chunk = self.chunks.get(chunk_pos)?;
        if lod_divisor <= 1 {
            return self.mesh_chunk(chunk_pos);
        }

        let downsampled = chunk.downsample(lod_divisor as usize);
        let vs = self.config.effective_voxel_scale() * lod_divisor as f32;
        // Pass the ORIGINAL chunk resolution so world-space base coordinates
        // are computed correctly despite the downsampled chunk having fewer voxels.
        let orig_res = self.config.chunk_resolution();
        let mesh = match self.config.meshing_mode {
            MeshingMode::Blocky => super::meshing_blocky::mesh_chunk_blocky_with_neighbors(
                &downsampled,
                &self.materials,
                |wx, wy, wz| self.get_voxel(wx, wy, wz),
                vs,
                orig_res,
            ),
            MeshingMode::MarchingCubes => {
                super::meshing_marching_cubes::mesh_chunk_marching_cubes_with_neighbors(
                    &downsampled,
                    &self.materials,
                    |wx, wy, wz| self.get_voxel(wx, wy, wz),
                    vs,
                    orig_res,
                )
            }
        };
        Some(mesh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VoxelEditOp;
    use crate::VoxelWorldSettings;
    use crate::voxel::config::{MeshingMode, VoxelWorldConfig};
    use crate::voxel::{Voxel, VoxelMaterialId};

    #[test]
    fn test_world_set_get_voxel() {
        let mut world = VoxelWorld::new(VoxelWorldConfig::default());
        let stone = Voxel::solid(VoxelMaterialId::STONE);
        world.set_voxel(10, 20, 30, stone);
        let v = world.get_voxel(10, 20, 30);
        assert_eq!(v.material, VoxelMaterialId::STONE);
    }

    #[test]
    fn test_world_negative_coords() {
        let mut world = VoxelWorld::new(VoxelWorldConfig::default());
        let dirt = Voxel::solid(VoxelMaterialId::DIRT);
        world.set_voxel(-5, -10, -3, dirt);
        let v = world.get_voxel(-5, -10, -3);
        assert_eq!(v.material, VoxelMaterialId::DIRT);
    }

    #[test]
    fn test_world_unloaded_chunk_returns_air() {
        let world = VoxelWorld::new(VoxelWorldConfig::default());
        assert!(world.get_voxel(999, 999, 999).is_air());
    }

    #[test]
    fn test_generate_terrain_creates_chunks() {
        let config = VoxelWorldConfig {
            chunk_load_radius: 1,
            ..Default::default()
        };
        let mut world = VoxelWorld::new(config);
        world.generate_terrain();
        assert!(!world.chunks.is_empty());
        assert_eq!(
            world.chunks.len(),
            9 * world.vertical_chunk_count() as usize
        );
    }

    #[test]
    fn test_generated_terrain_has_grass_surface() {
        let config = VoxelWorldConfig {
            chunk_load_radius: 2,
            ..Default::default()
        };
        let mut world = VoxelWorld::new(config);
        world.generate_terrain();

        // Scan multiple columns to find at least one grass surface voxel.
        // Some columns may be caves at the surface, so check many.
        let mut found_grass = false;
        'outer: for x in -16..16 {
            for z in -16..16 {
                for y in (0..128).rev() {
                    let v = world.get_voxel(x, y, z);
                    if !v.is_air() {
                        if v.material == VoxelMaterialId::GRASS {
                            found_grass = true;
                            break 'outer;
                        }
                        break;
                    }
                }
            }
        }
        assert!(found_grass, "At least one surface voxel should be grass");
    }

    #[test]
    fn test_generate_terrain_chunk_count_is_scale_invariant() {
        let coarse = VoxelWorld::new(VoxelWorldConfig {
            chunk_load_radius: 1,
            voxel_scale: 1.0,
            ..Default::default()
        });
        let fine = VoxelWorld::new(VoxelWorldConfig {
            chunk_load_radius: 1,
            voxel_scale: 0.25,
            ..Default::default()
        });

        assert_eq!(coarse.vertical_chunk_count(), fine.vertical_chunk_count());
    }

    #[test]
    fn test_mesh_chunk_blocky_has_vertices() {
        let config = VoxelWorldConfig {
            chunk_load_radius: 0,
            meshing_mode: MeshingMode::Blocky,
            ..Default::default()
        };
        let mut world = VoxelWorld::new(config);
        world.generate_terrain();

        let mut meshed = false;
        for pos in world.chunks.keys() {
            if let Some(mesh) = world.mesh_chunk(pos) {
                if !mesh.vertices.is_empty() {
                    meshed = true;
                    assert!(!mesh.indices.is_empty());
                    break;
                }
            }
        }
        assert!(
            meshed,
            "At least one chunk should produce a non-empty blocky mesh"
        );
    }

    #[test]
    fn test_mesh_chunk_marching_cubes_has_vertices() {
        let config = VoxelWorldConfig {
            chunk_load_radius: 0,
            meshing_mode: MeshingMode::MarchingCubes,
            ..Default::default()
        };
        let mut world = VoxelWorld::new(config);
        world.generate_terrain();

        let mut meshed = false;
        for pos in world.chunks.keys() {
            if let Some(mesh) = world.mesh_chunk(pos) {
                if !mesh.vertices.is_empty() {
                    meshed = true;
                    assert!(!mesh.indices.is_empty());
                    break;
                }
            }
        }
        assert!(
            meshed,
            "At least one chunk should produce a non-empty marching cubes mesh"
        );
    }

    #[test]
    fn test_rebuild_from_settings_applies_edit_log() {
        let mut settings = VoxelWorldSettings::default();
        settings.edits.push(VoxelEditOp::SetVoxel {
            pos: [1, 2, 3],
            material: "Lava".into(),
            density: 1.0,
        });

        let world = VoxelWorld::from_settings(&settings);
        let voxel = world.get_voxel(1, 2, 3);
        assert_eq!(voxel.material, VoxelMaterialId::LAVA);
    }

    #[test]
    fn test_mesh_chunk_lod_1_same_as_mesh_chunk() {
        let config = VoxelWorldConfig {
            chunk_load_radius: 0,
            meshing_mode: MeshingMode::Blocky,
            ..Default::default()
        };
        let mut world = VoxelWorld::new(config);
        world.generate_terrain();

        for pos in world.chunks.keys().cloned().collect::<Vec<_>>() {
            let mesh_regular = world.mesh_chunk(&pos);
            let mesh_lod1 = world.mesh_chunk_lod(&pos, 1);
            match (mesh_regular, mesh_lod1) {
                (Some(a), Some(b)) => {
                    assert_eq!(a.vertices.len(), b.vertices.len());
                    assert_eq!(a.indices.len(), b.indices.len());
                }
                (None, None) => {}
                _ => {
                    panic!("mesh_chunk and mesh_chunk_lod(1) should return the same Option variant")
                }
            }
        }
    }

    #[test]
    fn test_mesh_chunk_lod_2_produces_fewer_total_vertices() {
        let config = VoxelWorldConfig {
            chunk_load_radius: 1,
            meshing_mode: MeshingMode::Blocky,
            ..Default::default()
        };
        let mut world = VoxelWorld::new(config);
        world.generate_terrain();

        let mut total_full: usize = 0;
        let mut total_lod2: usize = 0;
        let positions: Vec<_> = world.chunks.keys().cloned().collect();
        for pos in &positions {
            if let Some(mesh_full) = world.mesh_chunk_lod(pos, 1) {
                total_full += mesh_full.vertices.len();
            }
            if let Some(mesh_lod2) = world.mesh_chunk_lod(pos, 2) {
                total_lod2 += mesh_lod2.vertices.len();
            }
        }
        assert!(total_full > 0, "Full LOD should produce some vertices");
        assert!(total_lod2 > 0, "LOD 2 should produce some vertices");
        assert!(
            total_lod2 < total_full,
            "Total LOD 2 vertices ({}) should be fewer than full LOD ({})",
            total_lod2,
            total_full
        );
    }
}
