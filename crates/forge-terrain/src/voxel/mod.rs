pub mod chunk;
pub mod config;
pub mod generation;
pub mod lod;
pub mod meshing_blocky;
pub mod meshing_marching_cubes;
pub mod physics;
pub mod settings;
pub mod tree;
pub mod world;

pub use physics::{
    VoxelPhysicsConfig, VoxelPhysicsProperties, VoxelPhysicsState,
    default_physics_for,
};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
pub struct VoxelMaterialId(pub u16);

impl VoxelMaterialId {
    pub const AIR: Self = Self(0);
    pub const STONE: Self = Self(1);
    pub const DIRT: Self = Self(2);
    pub const GRASS: Self = Self(3);
    pub const SAND: Self = Self(4);
    pub const WATER: Self = Self(5);
    pub const IRON_ORE: Self = Self(6);
    pub const GOLD_ORE: Self = Self(7);
    pub const DIAMOND: Self = Self(8);
    pub const WOOD: Self = Self(9);
    pub const LEAVES: Self = Self(10);
    pub const LAVA: Self = Self(11);
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
pub struct Voxel {
    pub material: VoxelMaterialId,
    pub density: f32,
}

impl Voxel {
    pub fn air() -> Self {
        Self {
            material: VoxelMaterialId::AIR,
            density: 0.0,
        }
    }

    pub fn solid(mat: VoxelMaterialId) -> Self {
        Self {
            material: mat,
            density: 1.0,
        }
    }

    pub fn is_air(&self) -> bool {
        self.material == VoxelMaterialId::AIR || self.density <= 0.0
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct VoxelMaterial {
    pub id: VoxelMaterialId,
    pub name: String,
    pub color: [f32; 3],
    pub hardness: f32,
    pub rarity: f32,
    pub emissive: bool,
    pub transparent: bool,
}

pub fn default_materials() -> Vec<VoxelMaterial> {
    vec![
        VoxelMaterial {
            id: VoxelMaterialId::AIR,
            name: "Air".into(),
            color: [0.0; 3],
            hardness: 0.0,
            rarity: 0.0,
            emissive: false,
            transparent: true,
        },
        VoxelMaterial {
            id: VoxelMaterialId::STONE,
            name: "Stone".into(),
            color: [0.5, 0.5, 0.5],
            hardness: 5.0,
            rarity: 0.0,
            emissive: false,
            transparent: false,
        },
        VoxelMaterial {
            id: VoxelMaterialId::DIRT,
            name: "Dirt".into(),
            color: [0.45, 0.3, 0.15],
            hardness: 1.5,
            rarity: 0.0,
            emissive: false,
            transparent: false,
        },
        VoxelMaterial {
            id: VoxelMaterialId::GRASS,
            name: "Grass".into(),
            color: [0.2, 0.6, 0.15],
            hardness: 1.0,
            rarity: 0.0,
            emissive: false,
            transparent: false,
        },
        VoxelMaterial {
            id: VoxelMaterialId::SAND,
            name: "Sand".into(),
            color: [0.85, 0.75, 0.5],
            hardness: 0.5,
            rarity: 0.0,
            emissive: false,
            transparent: false,
        },
        VoxelMaterial {
            id: VoxelMaterialId::WATER,
            name: "Water".into(),
            color: [0.1, 0.3, 0.8],
            hardness: 0.0,
            rarity: 0.0,
            emissive: false,
            transparent: true,
        },
        VoxelMaterial {
            id: VoxelMaterialId::IRON_ORE,
            name: "Iron Ore".into(),
            color: [0.6, 0.45, 0.35],
            hardness: 6.0,
            rarity: 0.3,
            emissive: false,
            transparent: false,
        },
        VoxelMaterial {
            id: VoxelMaterialId::GOLD_ORE,
            name: "Gold Ore".into(),
            color: [0.9, 0.75, 0.2],
            hardness: 4.0,
            rarity: 0.7,
            emissive: false,
            transparent: false,
        },
        VoxelMaterial {
            id: VoxelMaterialId::DIAMOND,
            name: "Diamond".into(),
            color: [0.5, 0.9, 0.95],
            hardness: 10.0,
            rarity: 0.95,
            emissive: true,
            transparent: false,
        },
        VoxelMaterial {
            id: VoxelMaterialId::WOOD,
            name: "Wood".into(),
            color: [0.55, 0.35, 0.15],
            hardness: 2.0,
            rarity: 0.0,
            emissive: false,
            transparent: false,
        },
        VoxelMaterial {
            id: VoxelMaterialId::LEAVES,
            name: "Leaves".into(),
            color: [0.15, 0.5, 0.1],
            hardness: 0.3,
            rarity: 0.0,
            emissive: false,
            transparent: true,
        },
        VoxelMaterial {
            id: VoxelMaterialId::LAVA,
            name: "Lava".into(),
            color: [1.0, 0.3, 0.0],
            hardness: 0.0,
            rarity: 0.0,
            emissive: true,
            transparent: false,
        },
    ]
}
