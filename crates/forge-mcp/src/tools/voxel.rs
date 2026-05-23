//! Voxel world tools: world CRUD, voxel edits, materials, meshing, physics.

use crate::bridge::EngineCommand;
use crate::tools::{
    define_no_param_tool, define_voxel_settings_tool, f32_array3_schema, i32_array3_schema,
    optional_bool, optional_f32, optional_f32_array3, optional_str, optional_u32, optional_usize,
    require_f32, require_f32_array3, require_i32_array3, require_str,
};

// ── No-param voxel tools ──

define_no_param_tool!(
    GetVoxelWorldTool,
    "forge_get_voxel_world",
    "Get the current serialized voxel world settings and persisted edit log.",
    EngineCommand::GetVoxelWorld
);

define_no_param_tool!(
    RegenerateVoxelWorldTool,
    "forge_regenerate_voxel_world",
    "Regenerate the voxel world from current settings and persisted edits.",
    EngineCommand::RegenerateVoxelWorld
);

// ── Voxel world settings tools ──

define_voxel_settings_tool!(
    CreateVoxelWorldTool,
    "forge_create_voxel_world",
    "Create a new voxel world from a full serialized voxel settings object.",
    CreateVoxelWorld
);

define_voxel_settings_tool!(
    UpdateVoxelWorldTool,
    "forge_update_voxel_world",
    "Update the current voxel world settings with a full serialized settings object.",
    UpdateVoxelWorld
);

// ── Voxel edit tools ──

pub struct SetVoxelTool;
impl crate::tools::McpTool for SetVoxelTool {
    fn name(&self) -> &str {
        "forge_set_voxel"
    }
    fn description(&self) -> &str {
        "Set a single voxel at the given coordinates to a material."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "pos": i32_array3_schema("Voxel position [x, y, z]"),
                "material": { "type": "string", "description": "Material name (e.g. 'Stone', 'Dirt')" },
                "density": { "type": "number", "description": "Voxel density (0.0-1.0)", "default": 1.0 }
            },
            "required": ["pos", "material"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let pos = require_i32_array3(&input, "pos")?;
        let material = require_str(&input, "material")?;
        let density = optional_f32(&input, "density").unwrap_or(1.0);
        Ok(EngineCommand::SetVoxel {
            pos,
            material,
            density,
        })
    }
}

pub struct FillRegionTool;
impl crate::tools::McpTool for FillRegionTool {
    fn name(&self) -> &str {
        "forge_fill_region"
    }
    fn description(&self) -> &str {
        "Fill a rectangular region with a material."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "min": i32_array3_schema("Minimum corner [x, y, z]"),
                "max": i32_array3_schema("Maximum corner [x, y, z]"),
                "material": { "type": "string", "description": "Material name" },
                "density": { "type": "number", "description": "Voxel density (0.0-1.0)", "default": 1.0 }
            },
            "required": ["min", "max", "material"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let min = require_i32_array3(&input, "min")?;
        let max = require_i32_array3(&input, "max")?;
        let material = require_str(&input, "material")?;
        let density = optional_f32(&input, "density").unwrap_or(1.0);
        Ok(EngineCommand::FillRegion {
            min,
            max,
            material,
            density,
        })
    }
}

pub struct SculptSphereTool;
impl crate::tools::McpTool for SculptSphereTool {
    fn name(&self) -> &str {
        "forge_sculpt_sphere"
    }
    fn description(&self) -> &str {
        "Sculpt a sphere of material at the given center and radius."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "center": f32_array3_schema("Center position [x, y, z]"),
                "radius": { "type": "number", "description": "Sphere radius" },
                "material": { "type": "string", "description": "Material name to fill with" },
                "density": { "type": "number", "description": "Voxel density (0.0-1.0)", "default": 1.0 }
            },
            "required": ["center", "radius", "material"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let center = require_f32_array3(&input, "center")?;
        let radius = require_f32(&input, "radius")?;
        let material = require_str(&input, "material")?;
        let density = optional_f32(&input, "density").unwrap_or(1.0);
        Ok(EngineCommand::SculptSphere {
            center,
            radius,
            material,
            density,
        })
    }
}

pub struct AddVoxelMaterialTool;
impl crate::tools::McpTool for AddVoxelMaterialTool {
    fn name(&self) -> &str {
        "forge_add_voxel_material"
    }
    fn description(&self) -> &str {
        "Add a new voxel material type to the world."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Material name" },
                "color": f32_array3_schema("RGB color [0.0-1.0, 0.0-1.0, 0.0-1.0]"),
                "hardness": { "type": "number", "description": "Mining hardness", "default": 1.0 },
                "rarity": { "type": "number", "description": "Generation rarity (0.0-1.0)", "default": 0.5 },
                "emissive": { "type": "boolean", "description": "Whether material emits light", "default": false },
                "roughness": { "type": "number", "description": "PBR roughness 0.0-1.0, default 0.8" },
                "metallic": { "type": "number", "description": "PBR metallic 0.0-1.0, default 0.0" },
                "texture_scale": { "type": "number", "description": "Triplanar texture tiling scale, default 1.0" },
                "albedo_texture": { "type": "string", "description": "Path to albedo texture image file" },
                "normal_texture": { "type": "string", "description": "Path to normal map image file" },
                "roughness_metallic_texture": { "type": "string", "description": "Path to AO/Roughness/Metallic packed texture" }
            },
            "required": ["name", "color"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = require_str(&input, "name")?;
        let color = require_f32_array3(&input, "color")?;
        let hardness = optional_f32(&input, "hardness").unwrap_or(1.0);
        let rarity = optional_f32(&input, "rarity").unwrap_or(0.5);
        let emissive = optional_bool(&input, "emissive").unwrap_or(false);
        let roughness = optional_f32(&input, "roughness");
        let metallic = optional_f32(&input, "metallic");
        let texture_scale = optional_f32(&input, "texture_scale");
        let albedo_texture = optional_str(&input, "albedo_texture");
        let normal_texture = optional_str(&input, "normal_texture");
        let roughness_metallic_texture = optional_str(&input, "roughness_metallic_texture");
        Ok(EngineCommand::AddVoxelMaterial {
            name,
            color,
            hardness,
            rarity,
            emissive,
            roughness,
            metallic,
            texture_scale,
            albedo_texture,
            normal_texture,
            roughness_metallic_texture,
        })
    }
}

pub struct UpdateVoxelMaterialTool;
impl crate::tools::McpTool for UpdateVoxelMaterialTool {
    fn name(&self) -> &str {
        "forge_update_voxel_material"
    }
    fn description(&self) -> &str {
        "Update an existing voxel material by name, changing any provided fields."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Name of material to update" },
                "color": f32_array3_schema("RGB color [0.0-1.0, 0.0-1.0, 0.0-1.0]"),
                "roughness": { "type": "number", "description": "PBR roughness 0.0-1.0" },
                "metallic": { "type": "number", "description": "PBR metallic 0.0-1.0" },
                "texture_scale": { "type": "number", "description": "Triplanar texture tiling scale" },
                "albedo_texture": { "type": "string", "description": "Path to albedo texture image file" },
                "normal_texture": { "type": "string", "description": "Path to normal map image file" },
                "roughness_metallic_texture": { "type": "string", "description": "Path to AO/Roughness/Metallic packed texture" }
            },
            "required": ["name"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = require_str(&input, "name")?;
        let color = optional_f32_array3(&input, "color")?;
        let roughness = optional_f32(&input, "roughness");
        let metallic = optional_f32(&input, "metallic");
        let texture_scale = optional_f32(&input, "texture_scale");
        let albedo_texture = optional_str(&input, "albedo_texture");
        let normal_texture = optional_str(&input, "normal_texture");
        let roughness_metallic_texture = optional_str(&input, "roughness_metallic_texture");
        Ok(EngineCommand::UpdateVoxelMaterial {
            name,
            color,
            roughness,
            metallic,
            texture_scale,
            albedo_texture,
            normal_texture,
            roughness_metallic_texture,
        })
    }
}

pub struct SetMeshingModeTool;
impl crate::tools::McpTool for SetMeshingModeTool {
    fn name(&self) -> &str {
        "forge_set_meshing_mode"
    }
    fn description(&self) -> &str {
        "Set the voxel meshing algorithm and smoothness."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "mode": { "type": "string", "description": "Meshing mode: blocky, marching_cubes, or surface_nets" },
                "smoothness": { "type": "number", "description": "Mesh smoothness (0.0-1.0)", "default": 0.5 }
            },
            "required": ["mode"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let mode = require_str(&input, "mode")?;
        let smoothness = optional_f32(&input, "smoothness").unwrap_or(0.5);
        Ok(EngineCommand::SetMeshingMode { mode, smoothness })
    }
}

pub struct SetVoxelPhysicsTool;
impl crate::tools::McpTool for SetVoxelPhysicsTool {
    fn name(&self) -> &str {
        "forge_set_voxel_physics"
    }
    fn description(&self) -> &str {
        "Enable or disable voxel physics simulation and configure parameters."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "enabled": { "type": "boolean", "description": "Enable or disable physics" },
                "max_evaluations_per_tick": { "type": "integer", "description": "Max voxel evaluations per tick" },
                "max_collapses_per_tick": { "type": "integer", "description": "Max collapses per tick" },
                "tick_interval": { "type": "integer", "description": "Frames between physics ticks" }
            },
            "required": ["enabled"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let enabled =
            optional_bool(&input, "enabled").ok_or("Missing required parameter: enabled")?;
        let max_evaluations_per_tick = optional_usize(&input, "max_evaluations_per_tick");
        let max_collapses_per_tick = optional_usize(&input, "max_collapses_per_tick");
        let tick_interval = optional_u32(&input, "tick_interval");
        Ok(EngineCommand::SetVoxelPhysics {
            enabled,
            max_evaluations_per_tick,
            max_collapses_per_tick,
            tick_interval,
        })
    }
}
