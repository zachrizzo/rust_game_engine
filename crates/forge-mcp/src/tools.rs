//! MCP tool definitions — each tool maps JSON input to an EngineCommand.

use crate::bridge::EngineCommand;
use forge_terrain::VoxelWorldSettings;

/// Trait for MCP tool definitions.
pub trait McpTool: Send + Sync {
    /// The tool name exposed via MCP (e.g. "forge_load_scene").
    fn name(&self) -> &str;
    /// A human-readable description of what this tool does.
    fn description(&self) -> &str;
    /// The JSON Schema for this tool's input parameters.
    fn input_schema(&self) -> serde_json::Value;
    /// Build an EngineCommand from the JSON input.
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String>;
}

// ── Tool implementations ──

pub struct LoadSceneTool;
impl McpTool for LoadSceneTool {
    fn name(&self) -> &str {
        "forge_load_scene"
    }
    fn description(&self) -> &str {
        "Load a scene from a RON file into the engine."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Path to the .scene.ron file" }
            },
            "required": ["path"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let path = input
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: path")?;
        Ok(EngineCommand::LoadScene {
            path: path.to_string(),
        })
    }
}

pub struct SaveSceneTool;
impl McpTool for SaveSceneTool {
    fn name(&self) -> &str {
        "forge_save_scene"
    }
    fn description(&self) -> &str {
        "Save the current scene to a RON file."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Output path for the scene file" }
            },
            "required": ["path"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let path = input
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: path")?;
        Ok(EngineCommand::SaveScene {
            path: path.to_string(),
        })
    }
}

pub struct GetSceneTreeTool;
impl McpTool for GetSceneTreeTool {
    fn name(&self) -> &str {
        "forge_get_scene_tree"
    }
    fn description(&self) -> &str {
        "Get the scene tree showing all entities and their hierarchy."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::GetSceneTree)
    }
}

pub struct SpawnEntityTool;
impl McpTool for SpawnEntityTool {
    fn name(&self) -> &str {
        "forge_spawn_entity"
    }
    fn description(&self) -> &str {
        "Spawn a new entity in the scene with optional components."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Entity name" },
                "components": {
                    "type": "array",
                    "description": "Array of component JSON objects to attach",
                    "items": { "type": "object" }
                }
            },
            "required": ["name"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?;
        let components = input
            .get("components")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(EngineCommand::SpawnEntity {
            name: name.to_string(),
            components,
        })
    }
}

pub struct DespawnEntityTool;
impl McpTool for DespawnEntityTool {
    fn name(&self) -> &str {
        "forge_despawn_entity"
    }
    fn description(&self) -> &str {
        "Remove an entity from the scene."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Entity name to remove" }
            },
            "required": ["name"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?;
        Ok(EngineCommand::DespawnEntity {
            name: name.to_string(),
        })
    }
}

pub struct ListEntitiesTool;
impl McpTool for ListEntitiesTool {
    fn name(&self) -> &str {
        "forge_list_entities"
    }
    fn description(&self) -> &str {
        "List all entities in the current scene."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::ListEntities)
    }
}

pub struct GetComponentTool;
impl McpTool for GetComponentTool {
    fn name(&self) -> &str {
        "forge_get_component"
    }
    fn description(&self) -> &str {
        "Get a component's data from an entity."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "entity": { "type": "string", "description": "Entity name" },
                "component": { "type": "string", "description": "Component type name" }
            },
            "required": ["entity", "component"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let entity = input
            .get("entity")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: entity")?;
        let component = input
            .get("component")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: component")?;
        Ok(EngineCommand::GetComponent {
            entity: entity.to_string(),
            component: component.to_string(),
        })
    }
}

pub struct SetComponentTool;
impl McpTool for SetComponentTool {
    fn name(&self) -> &str {
        "forge_set_component"
    }
    fn description(&self) -> &str {
        "Set (overwrite) a component's data on an entity."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "entity": { "type": "string", "description": "Entity name" },
                "component": { "type": "string", "description": "Component type name" },
                "data": { "type": "object", "description": "Component data as JSON" }
            },
            "required": ["entity", "component", "data"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let entity = input
            .get("entity")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: entity")?;
        let component = input
            .get("component")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: component")?;
        let data = input
            .get("data")
            .cloned()
            .ok_or("Missing required parameter: data")?;
        Ok(EngineCommand::SetComponent {
            entity: entity.to_string(),
            component: component.to_string(),
            data,
        })
    }
}

pub struct AddComponentTool;
impl McpTool for AddComponentTool {
    fn name(&self) -> &str {
        "forge_add_component"
    }
    fn description(&self) -> &str {
        "Add a new component to an entity."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "entity": { "type": "string", "description": "Entity name" },
                "component": { "type": "string", "description": "Component type name" },
                "data": { "type": "object", "description": "Component data as JSON" }
            },
            "required": ["entity", "component", "data"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let entity = input
            .get("entity")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: entity")?;
        let component = input
            .get("component")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: component")?;
        let data = input
            .get("data")
            .cloned()
            .ok_or("Missing required parameter: data")?;
        Ok(EngineCommand::AddComponent {
            entity: entity.to_string(),
            component: component.to_string(),
            data,
        })
    }
}

pub struct RemoveComponentTool;
impl McpTool for RemoveComponentTool {
    fn name(&self) -> &str {
        "forge_remove_component"
    }
    fn description(&self) -> &str {
        "Remove a component from an entity."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "entity": { "type": "string", "description": "Entity name" },
                "component": { "type": "string", "description": "Component type name" }
            },
            "required": ["entity", "component"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let entity = input
            .get("entity")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: entity")?;
        let component = input
            .get("component")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: component")?;
        Ok(EngineCommand::RemoveComponent {
            entity: entity.to_string(),
            component: component.to_string(),
        })
    }
}

pub struct ListComponentTypesTool;
impl McpTool for ListComponentTypesTool {
    fn name(&self) -> &str {
        "forge_list_component_types"
    }
    fn description(&self) -> &str {
        "List all available component types."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::ListComponentTypes)
    }
}

pub struct ListAssetsTool;
impl McpTool for ListAssetsTool {
    fn name(&self) -> &str {
        "forge_list_assets"
    }
    fn description(&self) -> &str {
        "List all loaded assets, optionally filtered by type."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "asset_type": { "type": "string", "description": "Optional asset type filter (e.g. 'texture', 'mesh')" }
            }
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let asset_type = input
            .get("asset_type")
            .and_then(|v| v.as_str())
            .map(String::from);
        Ok(EngineCommand::ListAssets { asset_type })
    }
}

pub struct PlayTool;
impl McpTool for PlayTool {
    fn name(&self) -> &str {
        "forge_play"
    }
    fn description(&self) -> &str {
        "Start playing/running the game."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::Play)
    }
}

pub struct StopTool;
impl McpTool for StopTool {
    fn name(&self) -> &str {
        "forge_stop"
    }
    fn description(&self) -> &str {
        "Stop the running game."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::Stop)
    }
}

pub struct ScreenshotTool;
impl McpTool for ScreenshotTool {
    fn name(&self) -> &str {
        "forge_screenshot"
    }
    fn description(&self) -> &str {
        "Take a screenshot of the current view."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "output_path": { "type": "string", "description": "File path to save the screenshot" }
            },
            "required": ["output_path"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let output_path = input
            .get("output_path")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: output_path")?;
        Ok(EngineCommand::Screenshot {
            output_path: output_path.to_string(),
        })
    }
}

pub struct GetLogsTool;
impl McpTool for GetLogsTool {
    fn name(&self) -> &str {
        "forge_get_logs"
    }
    fn description(&self) -> &str {
        "Get recent engine log entries."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "count": { "type": "integer", "description": "Number of log lines to retrieve", "default": 50 }
            }
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let count = input.get("count").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
        Ok(EngineCommand::GetLogs { count })
    }
}

pub struct RunRhaiTool;
impl McpTool for RunRhaiTool {
    fn name(&self) -> &str {
        "forge_run_rhai"
    }
    fn description(&self) -> &str {
        "Execute a Rhai script in the engine."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "code": { "type": "string", "description": "Rhai script source code to execute" }
            },
            "required": ["code"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let code = input
            .get("code")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: code")?;
        Ok(EngineCommand::RunRhai {
            code: code.to_string(),
        })
    }
}

// ── Voxel tools ──

pub struct CreateVoxelWorldTool;
impl McpTool for CreateVoxelWorldTool {
    fn name(&self) -> &str {
        "forge_create_voxel_world"
    }
    fn description(&self) -> &str {
        "Create a new voxel world from a full serialized voxel settings object."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "settings": {
                    "type": "object",
                    "description": "Serialized voxel world settings (includes world_gen, materials, and edits)."
                }
            },
            "required": ["settings"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let settings_value = input
            .get("settings")
            .cloned()
            .ok_or("Missing required parameter: settings")?;
        let settings = serde_json::from_value::<VoxelWorldSettings>(settings_value)
            .map_err(|err| format!("Invalid voxel settings: {err}"))?;
        Ok(EngineCommand::CreateVoxelWorld { settings })
    }
}

pub struct GetVoxelWorldTool;
impl McpTool for GetVoxelWorldTool {
    fn name(&self) -> &str {
        "forge_get_voxel_world"
    }
    fn description(&self) -> &str {
        "Get the current serialized voxel world settings and persisted edit log."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {}
        })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::GetVoxelWorld)
    }
}

pub struct UpdateVoxelWorldTool;
impl McpTool for UpdateVoxelWorldTool {
    fn name(&self) -> &str {
        "forge_update_voxel_world"
    }
    fn description(&self) -> &str {
        "Update the current voxel world settings with a full serialized settings object."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "settings": {
                    "type": "object",
                    "description": "Serialized voxel world settings (includes world_gen, materials, and edits)."
                }
            },
            "required": ["settings"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let settings_value = input
            .get("settings")
            .cloned()
            .ok_or("Missing required parameter: settings")?;
        let settings = serde_json::from_value::<VoxelWorldSettings>(settings_value)
            .map_err(|err| format!("Invalid voxel settings: {err}"))?;
        Ok(EngineCommand::UpdateVoxelWorld { settings })
    }
}

pub struct RegenerateVoxelWorldTool;
impl McpTool for RegenerateVoxelWorldTool {
    fn name(&self) -> &str {
        "forge_regenerate_voxel_world"
    }
    fn description(&self) -> &str {
        "Regenerate the voxel world from current settings and persisted edits."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {}
        })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::RegenerateVoxelWorld)
    }
}

pub struct SetVoxelTool;
impl McpTool for SetVoxelTool {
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
                "pos": {
                    "type": "array",
                    "items": { "type": "integer" },
                    "minItems": 3,
                    "maxItems": 3,
                    "description": "Voxel position [x, y, z]"
                },
                "material": { "type": "string", "description": "Material name (e.g. 'Stone', 'Dirt')" },
                "density": { "type": "number", "description": "Voxel density (0.0-1.0)", "default": 1.0 }
            },
            "required": ["pos", "material"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let pos_arr = input
            .get("pos")
            .and_then(|v| v.as_array())
            .ok_or("Missing required parameter: pos")?;
        if pos_arr.len() != 3 {
            return Err("pos must be an array of 3 integers".to_string());
        }
        let pos = [
            pos_arr[0].as_i64().ok_or("pos[0] must be integer")? as i32,
            pos_arr[1].as_i64().ok_or("pos[1] must be integer")? as i32,
            pos_arr[2].as_i64().ok_or("pos[2] must be integer")? as i32,
        ];
        let material = input
            .get("material")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: material")?
            .to_string();
        let density = input.get("density").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
        Ok(EngineCommand::SetVoxel {
            pos,
            material,
            density,
        })
    }
}

pub struct FillRegionTool;
impl McpTool for FillRegionTool {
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
                "min": {
                    "type": "array",
                    "items": { "type": "integer" },
                    "minItems": 3,
                    "maxItems": 3,
                    "description": "Minimum corner [x, y, z]"
                },
                "max": {
                    "type": "array",
                    "items": { "type": "integer" },
                    "minItems": 3,
                    "maxItems": 3,
                    "description": "Maximum corner [x, y, z]"
                },
                "material": { "type": "string", "description": "Material name" },
                "density": { "type": "number", "description": "Voxel density (0.0-1.0)", "default": 1.0 }
            },
            "required": ["min", "max", "material"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let min_arr = input
            .get("min")
            .and_then(|v| v.as_array())
            .ok_or("Missing required parameter: min")?;
        let max_arr = input
            .get("max")
            .and_then(|v| v.as_array())
            .ok_or("Missing required parameter: max")?;
        if min_arr.len() != 3 || max_arr.len() != 3 {
            return Err("min and max must be arrays of 3 integers".to_string());
        }
        let min = [
            min_arr[0].as_i64().ok_or("min[0] must be integer")? as i32,
            min_arr[1].as_i64().ok_or("min[1] must be integer")? as i32,
            min_arr[2].as_i64().ok_or("min[2] must be integer")? as i32,
        ];
        let max = [
            max_arr[0].as_i64().ok_or("max[0] must be integer")? as i32,
            max_arr[1].as_i64().ok_or("max[1] must be integer")? as i32,
            max_arr[2].as_i64().ok_or("max[2] must be integer")? as i32,
        ];
        let material = input
            .get("material")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: material")?
            .to_string();
        let density = input.get("density").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
        Ok(EngineCommand::FillRegion {
            min,
            max,
            material,
            density,
        })
    }
}

pub struct SculptSphereTool;
impl McpTool for SculptSphereTool {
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
                "center": {
                    "type": "array",
                    "items": { "type": "number" },
                    "minItems": 3,
                    "maxItems": 3,
                    "description": "Center position [x, y, z]"
                },
                "radius": { "type": "number", "description": "Sphere radius" },
                "material": { "type": "string", "description": "Material name to fill with" },
                "density": { "type": "number", "description": "Voxel density (0.0-1.0)", "default": 1.0 }
            },
            "required": ["center", "radius", "material"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let center_arr = input
            .get("center")
            .and_then(|v| v.as_array())
            .ok_or("Missing required parameter: center")?;
        if center_arr.len() != 3 {
            return Err("center must be an array of 3 numbers".to_string());
        }
        let center = [
            center_arr[0].as_f64().ok_or("center[0] must be number")? as f32,
            center_arr[1].as_f64().ok_or("center[1] must be number")? as f32,
            center_arr[2].as_f64().ok_or("center[2] must be number")? as f32,
        ];
        let radius = input
            .get("radius")
            .and_then(|v| v.as_f64())
            .ok_or("Missing required parameter: radius")? as f32;
        let material = input
            .get("material")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: material")?
            .to_string();
        let density = input.get("density").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
        Ok(EngineCommand::SculptSphere {
            center,
            radius,
            material,
            density,
        })
    }
}

pub struct AddVoxelMaterialTool;
impl McpTool for AddVoxelMaterialTool {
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
                "color": {
                    "type": "array",
                    "items": { "type": "number" },
                    "minItems": 3,
                    "maxItems": 3,
                    "description": "RGB color [0.0-1.0, 0.0-1.0, 0.0-1.0]"
                },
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
        let name = input
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?
            .to_string();
        let color_arr = input
            .get("color")
            .and_then(|v| v.as_array())
            .ok_or("Missing required parameter: color")?;
        if color_arr.len() != 3 {
            return Err("color must be an array of 3 numbers".to_string());
        }
        let color = [
            color_arr[0].as_f64().ok_or("color[0] must be number")? as f32,
            color_arr[1].as_f64().ok_or("color[1] must be number")? as f32,
            color_arr[2].as_f64().ok_or("color[2] must be number")? as f32,
        ];
        let hardness = input
            .get("hardness")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0) as f32;
        let rarity = input.get("rarity").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32;
        let emissive = input
            .get("emissive")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let roughness = input
            .get("roughness")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let metallic = input
            .get("metallic")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let texture_scale = input
            .get("texture_scale")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let albedo_texture = input
            .get("albedo_texture")
            .and_then(|v| v.as_str())
            .map(String::from);
        let normal_texture = input
            .get("normal_texture")
            .and_then(|v| v.as_str())
            .map(String::from);
        let roughness_metallic_texture = input
            .get("roughness_metallic_texture")
            .and_then(|v| v.as_str())
            .map(String::from);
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
impl McpTool for UpdateVoxelMaterialTool {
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
                "color": {
                    "type": "array",
                    "items": { "type": "number" },
                    "minItems": 3,
                    "maxItems": 3,
                    "description": "RGB color [0.0-1.0, 0.0-1.0, 0.0-1.0]"
                },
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
        let name = input
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?
            .to_string();
        let color = if let Some(arr) = input.get("color").and_then(|v| v.as_array()) {
            if arr.len() != 3 {
                return Err("color must be an array of 3 numbers".to_string());
            }
            Some([
                arr[0].as_f64().ok_or("color[0] must be number")? as f32,
                arr[1].as_f64().ok_or("color[1] must be number")? as f32,
                arr[2].as_f64().ok_or("color[2] must be number")? as f32,
            ])
        } else {
            None
        };
        let roughness = input
            .get("roughness")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let metallic = input
            .get("metallic")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let texture_scale = input
            .get("texture_scale")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let albedo_texture = input
            .get("albedo_texture")
            .and_then(|v| v.as_str())
            .map(String::from);
        let normal_texture = input
            .get("normal_texture")
            .and_then(|v| v.as_str())
            .map(String::from);
        let roughness_metallic_texture = input
            .get("roughness_metallic_texture")
            .and_then(|v| v.as_str())
            .map(String::from);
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
impl McpTool for SetMeshingModeTool {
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
        let mode = input
            .get("mode")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: mode")?
            .to_string();
        let smoothness = input
            .get("smoothness")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.5) as f32;
        Ok(EngineCommand::SetMeshingMode { mode, smoothness })
    }
}

pub struct SetVoxelPhysicsTool;
impl McpTool for SetVoxelPhysicsTool {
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
        let enabled = input
            .get("enabled")
            .and_then(|v| v.as_bool())
            .ok_or("Missing required parameter: enabled")?;
        let max_evaluations = input
            .get("max_evaluations_per_tick")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize);
        let max_collapses = input
            .get("max_collapses_per_tick")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize);
        let tick_interval = input
            .get("tick_interval")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32);
        Ok(EngineCommand::SetVoxelPhysics {
            enabled,
            max_evaluations_per_tick: max_evaluations,
            max_collapses_per_tick: max_collapses,
            tick_interval,
        })
    }
}

// ── Character / Play-mode tools ──

pub struct SpawnPlayerTool;
impl McpTool for SpawnPlayerTool {
    fn name(&self) -> &str {
        "forge_spawn_player"
    }
    fn description(&self) -> &str {
        "Spawn a playable character entity with CharacterController, RigidBody, Capsule Collider, and Camera at a position."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "position": {
                    "type": "array",
                    "items": { "type": "number" },
                    "minItems": 3,
                    "maxItems": 3,
                    "description": "Spawn position [x, y, z]"
                },
                "name": { "type": "string", "description": "Entity name (default: 'Player')" },
                "camera_mode": { "type": "string", "description": "Camera mode: 'first_person' or 'third_person' (default: first_person)" }
            },
            "required": ["position"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let pos_arr = input
            .get("position")
            .and_then(|v| v.as_array())
            .ok_or("Missing required parameter: position")?;
        if pos_arr.len() != 3 {
            return Err("position must be an array of 3 numbers".to_string());
        }
        let position = [
            pos_arr[0].as_f64().ok_or("position[0] must be number")? as f32,
            pos_arr[1].as_f64().ok_or("position[1] must be number")? as f32,
            pos_arr[2].as_f64().ok_or("position[2] must be number")? as f32,
        ];
        let name = input.get("name").and_then(|v| v.as_str()).map(String::from);
        let camera_mode = input
            .get("camera_mode")
            .and_then(|v| v.as_str())
            .map(String::from);
        Ok(EngineCommand::SpawnPlayer {
            position,
            name,
            camera_mode,
        })
    }
}

pub struct TeleportPlayerTool;
impl McpTool for TeleportPlayerTool {
    fn name(&self) -> &str {
        "forge_teleport_player"
    }
    fn description(&self) -> &str {
        "Teleport a player entity to a new position."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Entity name of the player to teleport" },
                "position": {
                    "type": "array",
                    "items": { "type": "number" },
                    "minItems": 3,
                    "maxItems": 3,
                    "description": "Target position [x, y, z]"
                }
            },
            "required": ["name", "position"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?
            .to_string();
        let pos_arr = input
            .get("position")
            .and_then(|v| v.as_array())
            .ok_or("Missing required parameter: position")?;
        if pos_arr.len() != 3 {
            return Err("position must be an array of 3 numbers".to_string());
        }
        let position = [
            pos_arr[0].as_f64().ok_or("position[0] must be number")? as f32,
            pos_arr[1].as_f64().ok_or("position[1] must be number")? as f32,
            pos_arr[2].as_f64().ok_or("position[2] must be number")? as f32,
        ];
        Ok(EngineCommand::TeleportPlayer { name, position })
    }
}

pub struct SetCharacterPropertyTool;
impl McpTool for SetCharacterPropertyTool {
    fn name(&self) -> &str {
        "forge_set_character_property"
    }
    fn description(&self) -> &str {
        "Update a CharacterController field by entity name. Properties: move_speed, sprint_multiplier, crouch_multiplier, jump_force, air_control, mouse_sensitivity, camera_mode, camera_distance, camera_height_offset."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Entity name" },
                "property": { "type": "string", "description": "CharacterController field name" },
                "value": { "description": "New value for the property (number, string, or bool)" }
            },
            "required": ["name", "property", "value"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?
            .to_string();
        let property = input
            .get("property")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: property")?
            .to_string();
        let value = input
            .get("value")
            .cloned()
            .ok_or("Missing required parameter: value")?;
        Ok(EngineCommand::SetCharacterProperty {
            name,
            property,
            value,
        })
    }
}

pub struct EnterPlayModeTool;
impl McpTool for EnterPlayModeTool {
    fn name(&self) -> &str {
        "forge_enter_play_mode"
    }
    fn description(&self) -> &str {
        "Enter play mode: activate physics, scripting, and character controllers."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::EnterPlayMode)
    }
}

pub struct ExitPlayModeTool;
impl McpTool for ExitPlayModeTool {
    fn name(&self) -> &str {
        "forge_exit_play_mode"
    }
    fn description(&self) -> &str {
        "Exit play mode: deactivate physics, scripting, and character controllers."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::ExitPlayMode)
    }
}

// ── Game Mode tools ──

pub struct SetGameModeTool;
impl McpTool for SetGameModeTool {
    fn name(&self) -> &str {
        "forge_set_game_mode"
    }
    fn description(&self) -> &str {
        "Set a GameModeConfig property. Properties: gravity ([x,y,z]), default_camera_mode (first_person|third_person), spawn_behavior (at_editor_camera|at_spawn_point|at_origin), cursor_lock_on_play (bool), show_crosshair (bool), player_move_speed (number), player_jump_force (number), player_sprint_multiplier (number)."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "property": { "type": "string", "description": "GameModeConfig field name" },
                "value": { "description": "New value for the property (number, string, bool, or array)" }
            },
            "required": ["property", "value"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let property = input
            .get("property")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: property")?
            .to_string();
        let value = input
            .get("value")
            .cloned()
            .ok_or("Missing required parameter: value")?;
        Ok(EngineCommand::SetGameMode { property, value })
    }
}

pub struct GetGameModeTool;
impl McpTool for GetGameModeTool {
    fn name(&self) -> &str {
        "forge_get_game_mode"
    }
    fn description(&self) -> &str {
        "Return the current GameModeConfig as JSON, including gravity, camera mode, spawn behavior, and player movement settings."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::GetGameMode)
    }
}

pub struct AddSpawnPointTool;
impl McpTool for AddSpawnPointTool {
    fn name(&self) -> &str {
        "forge_add_spawn_point"
    }
    fn description(&self) -> &str {
        "Create a SpawnPoint entity at a position with a label. Used by SpawnBehavior::AtSpawnPoint to determine where players spawn."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "position": {
                    "type": "array",
                    "items": { "type": "number" },
                    "minItems": 3,
                    "maxItems": 3,
                    "description": "Spawn point position [x, y, z]"
                },
                "label": { "type": "string", "description": "Human-readable label for the spawn point" },
                "is_default": { "type": "boolean", "description": "Whether this is the default spawn point (default: true)" }
            },
            "required": ["position", "label"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let pos_arr = input
            .get("position")
            .and_then(|v| v.as_array())
            .ok_or("Missing required parameter: position")?;
        if pos_arr.len() != 3 {
            return Err("position must be an array of 3 numbers".to_string());
        }
        let position = [
            pos_arr[0].as_f64().ok_or("position[0] must be number")? as f32,
            pos_arr[1].as_f64().ok_or("position[1] must be number")? as f32,
            pos_arr[2].as_f64().ok_or("position[2] must be number")? as f32,
        ];
        let label = input
            .get("label")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: label")?
            .to_string();
        let is_default = input
            .get("is_default")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        Ok(EngineCommand::AddSpawnPoint {
            position,
            label,
            is_default,
        })
    }
}

// ── Material Management Tools ──

pub struct GetMaterialsTool;
impl McpTool for GetMaterialsTool {
    fn name(&self) -> &str {
        "forge_get_materials"
    }
    fn description(&self) -> &str {
        "List all voxel materials with full PBR properties (color, roughness, metallic, textures)."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {}
        })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::GetMaterials)
    }
}

pub struct CreateMaterialTool;
impl McpTool for CreateMaterialTool {
    fn name(&self) -> &str {
        "forge_create_material"
    }
    fn description(&self) -> &str {
        "Create a new material. Specify PBR properties or use ai_prompt to generate from a text description (e.g. 'polished gold', 'rough stone')."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Material name" },
                "color": { "type": "array", "items": { "type": "number" }, "description": "[r, g, b] 0.0-1.0" },
                "roughness": { "type": "number", "description": "Surface roughness 0.0-1.0 (default: 0.5)" },
                "metallic": { "type": "number", "description": "Metallic factor 0.0-1.0 (default: 0.0)" },
                "emissive": { "type": "boolean", "description": "Whether this material emits light (default: false)" },
                "transparent": { "type": "boolean", "description": "Whether this material is transparent (default: false)" },
                "hardness": { "type": "number", "description": "Material hardness for voxel destruction (default: 5.0)" },
                "ai_prompt": { "type": "string", "description": "If provided, auto-generate PBR properties from this text description (e.g. 'wet sand', 'rusty iron')" }
            },
            "required": ["name"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?
            .to_string();
        let color = input.get("color").and_then(|v| {
            let arr = v.as_array()?;
            if arr.len() == 3 {
                Some([
                    arr[0].as_f64()? as f32,
                    arr[1].as_f64()? as f32,
                    arr[2].as_f64()? as f32,
                ])
            } else {
                None
            }
        });
        let roughness = input.get("roughness").and_then(|v| v.as_f64()).map(|v| v as f32);
        let metallic = input.get("metallic").and_then(|v| v.as_f64()).map(|v| v as f32);
        let emissive = input.get("emissive").and_then(|v| v.as_bool());
        let transparent = input.get("transparent").and_then(|v| v.as_bool());
        let hardness = input.get("hardness").and_then(|v| v.as_f64()).map(|v| v as f32);
        let ai_prompt = input.get("ai_prompt").and_then(|v| v.as_str()).map(|s| s.to_string());
        Ok(EngineCommand::CreateMaterial {
            name,
            color,
            roughness,
            metallic,
            emissive,
            transparent,
            hardness,
            ai_prompt,
        })
    }
}

pub struct EditMaterialTool;
impl McpTool for EditMaterialTool {
    fn name(&self) -> &str {
        "forge_edit_material"
    }
    fn description(&self) -> &str {
        "Edit an existing material's PBR properties by name."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Material name to edit" },
                "color": { "type": "array", "items": { "type": "number" }, "description": "[r, g, b] 0.0-1.0" },
                "roughness": { "type": "number", "description": "Surface roughness 0.0-1.0" },
                "metallic": { "type": "number", "description": "Metallic factor 0.0-1.0" }
            },
            "required": ["name"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?
            .to_string();
        let color = input.get("color").and_then(|v| {
            let arr = v.as_array()?;
            if arr.len() == 3 {
                Some([
                    arr[0].as_f64()? as f32,
                    arr[1].as_f64()? as f32,
                    arr[2].as_f64()? as f32,
                ])
            } else {
                None
            }
        });
        let roughness = input.get("roughness").and_then(|v| v.as_f64()).map(|v| v as f32);
        let metallic = input.get("metallic").and_then(|v| v.as_f64()).map(|v| v as f32);
        Ok(EngineCommand::EditMaterial {
            name,
            color,
            roughness,
            metallic,
        })
    }
}

pub struct DeleteMaterialTool;
impl McpTool for DeleteMaterialTool {
    fn name(&self) -> &str {
        "forge_delete_material"
    }
    fn description(&self) -> &str {
        "Delete a voxel material by name."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Name of the material to delete" }
            },
            "required": ["name"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?
            .to_string();
        Ok(EngineCommand::DeleteMaterial { name })
    }
}

// ── Renderer Settings Tools ──

pub struct GetRendererSettingsTool;
impl McpTool for GetRendererSettingsTool {
    fn name(&self) -> &str {
        "forge_get_renderer_settings"
    }
    fn description(&self) -> &str {
        "Get current renderer settings: shadow quality, post-processing config, meshing mode, etc."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {}
        })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::GetRendererSettings)
    }
}

pub struct SetRendererSettingsTool;
impl McpTool for SetRendererSettingsTool {
    fn name(&self) -> &str {
        "forge_set_renderer_settings"
    }
    fn description(&self) -> &str {
        "Change renderer settings. Supported keys: shadow_resolution (512-8192), shadow_bias (float), fog_density (float), ambient_color ([r,g,b]), ambient_intensity (float)."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "shadow_resolution": { "type": "integer", "description": "Shadow map resolution (512, 1024, 2048, 4096, 8192)" },
                "shadow_bias": { "type": "number", "description": "Shadow depth bias" },
                "fog_density": { "type": "number", "description": "Fog density factor" },
                "ambient_color": { "type": "array", "items": { "type": "number" }, "description": "Ambient light color [r, g, b]" },
                "ambient_intensity": { "type": "number", "description": "Ambient light intensity" }
            }
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::SetRendererSettings { data: input })
    }
}

// ── Entity Placement / Transform Tools ──

pub struct PlaceEntityTool;
impl McpTool for PlaceEntityTool {
    fn name(&self) -> &str {
        "forge_place_entity"
    }
    fn description(&self) -> &str {
        "Spawn an entity at a specific world position with optional mesh and material. More powerful than forge_spawn_entity: sets transform, mesh, and material in one call."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Entity name" },
                "position": {
                    "type": "array", "items": { "type": "number" },
                    "minItems": 3, "maxItems": 3,
                    "description": "World position [x, y, z]"
                },
                "mesh": { "type": "string", "description": "Mesh type: cube, sphere, plane, cylinder, cone (default: cube)" },
                "material": { "type": "string", "description": "Material name to assign" },
                "components": { "type": "object", "description": "Additional component data as JSON (e.g. {\"RigidBody\": {\"body_type\": \"Dynamic\"}})" }
            },
            "required": ["name", "position"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input.get("name").and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?.to_string();
        let pos_arr = input.get("position").and_then(|v| v.as_array())
            .ok_or("Missing required parameter: position")?;
        if pos_arr.len() != 3 {
            return Err("position must be [x, y, z]".to_string());
        }
        let position = [
            pos_arr[0].as_f64().ok_or("position[0] must be number")? as f32,
            pos_arr[1].as_f64().ok_or("position[1] must be number")? as f32,
            pos_arr[2].as_f64().ok_or("position[2] must be number")? as f32,
        ];
        let mesh = input.get("mesh").and_then(|v| v.as_str()).map(|s| s.to_string());
        let material = input.get("material").and_then(|v| v.as_str()).map(|s| s.to_string());
        let components = input.get("components").cloned();
        Ok(EngineCommand::PlaceEntity {
            name,
            position,
            mesh,
            material,
            components,
        })
    }
}

pub struct MoveEntityTool;
impl McpTool for MoveEntityTool {
    fn name(&self) -> &str {
        "forge_move_entity"
    }
    fn description(&self) -> &str {
        "Move an entity to a new world position."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Entity name" },
                "position": {
                    "type": "array", "items": { "type": "number" },
                    "minItems": 3, "maxItems": 3,
                    "description": "New world position [x, y, z]"
                }
            },
            "required": ["name", "position"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input.get("name").and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?.to_string();
        let pos_arr = input.get("position").and_then(|v| v.as_array())
            .ok_or("Missing required parameter: position")?;
        if pos_arr.len() != 3 {
            return Err("position must be [x, y, z]".to_string());
        }
        let position = [
            pos_arr[0].as_f64().ok_or("position[0] must be number")? as f32,
            pos_arr[1].as_f64().ok_or("position[1] must be number")? as f32,
            pos_arr[2].as_f64().ok_or("position[2] must be number")? as f32,
        ];
        Ok(EngineCommand::MoveEntity { name, position })
    }
}

pub struct RotateEntityTool;
impl McpTool for RotateEntityTool {
    fn name(&self) -> &str {
        "forge_rotate_entity"
    }
    fn description(&self) -> &str {
        "Set an entity's rotation using Euler angles in degrees."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Entity name" },
                "rotation": {
                    "type": "array", "items": { "type": "number" },
                    "minItems": 3, "maxItems": 3,
                    "description": "Euler angles in degrees [pitch, yaw, roll]"
                }
            },
            "required": ["name", "rotation"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input.get("name").and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?.to_string();
        let rot_arr = input.get("rotation").and_then(|v| v.as_array())
            .ok_or("Missing required parameter: rotation")?;
        if rot_arr.len() != 3 {
            return Err("rotation must be [pitch, yaw, roll] in degrees".to_string());
        }
        let rotation = [
            rot_arr[0].as_f64().ok_or("rotation[0] must be number")? as f32,
            rot_arr[1].as_f64().ok_or("rotation[1] must be number")? as f32,
            rot_arr[2].as_f64().ok_or("rotation[2] must be number")? as f32,
        ];
        Ok(EngineCommand::RotateEntity { name, rotation })
    }
}

pub struct ScaleEntityTool;
impl McpTool for ScaleEntityTool {
    fn name(&self) -> &str {
        "forge_scale_entity"
    }
    fn description(&self) -> &str {
        "Set an entity's scale."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Entity name" },
                "scale": {
                    "type": "array", "items": { "type": "number" },
                    "minItems": 3, "maxItems": 3,
                    "description": "Scale factors [x, y, z]"
                }
            },
            "required": ["name", "scale"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input.get("name").and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?.to_string();
        let sc_arr = input.get("scale").and_then(|v| v.as_array())
            .ok_or("Missing required parameter: scale")?;
        if sc_arr.len() != 3 {
            return Err("scale must be [x, y, z]".to_string());
        }
        let scale = [
            sc_arr[0].as_f64().ok_or("scale[0] must be number")? as f32,
            sc_arr[1].as_f64().ok_or("scale[1] must be number")? as f32,
            sc_arr[2].as_f64().ok_or("scale[2] must be number")? as f32,
        ];
        Ok(EngineCommand::ScaleEntity { name, scale })
    }
}

pub struct DuplicateEntityTool;
impl McpTool for DuplicateEntityTool {
    fn name(&self) -> &str {
        "forge_duplicate_entity"
    }
    fn description(&self) -> &str {
        "Duplicate an entity with all its components. The new entity gets a unique name."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Name of the entity to duplicate" },
                "new_name": { "type": "string", "description": "Name for the duplicate (auto-generated if omitted)" }
            },
            "required": ["name"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input.get("name").and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?.to_string();
        let new_name = input.get("new_name").and_then(|v| v.as_str()).map(|s| s.to_string());
        Ok(EngineCommand::DuplicateEntity { name, new_name })
    }
}

// ── Selection Tools ──

pub struct SelectEntityTool;
impl McpTool for SelectEntityTool {
    fn name(&self) -> &str {
        "forge_select_entity"
    }
    fn description(&self) -> &str {
        "Select an entity by name in the editor (updates the inspector panel)."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Entity name to select" }
            },
            "required": ["name"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input.get("name").and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?.to_string();
        Ok(EngineCommand::SelectEntity { name })
    }
}

pub struct GetSelectionTool;
impl McpTool for GetSelectionTool {
    fn name(&self) -> &str {
        "forge_get_selection"
    }
    fn description(&self) -> &str {
        "Get the currently selected entities in the editor."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {}
        })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::GetSelection)
    }
}

pub struct ClearSelectionTool;
impl McpTool for ClearSelectionTool {
    fn name(&self) -> &str {
        "forge_clear_selection"
    }
    fn description(&self) -> &str {
        "Clear the current entity selection in the editor."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {}
        })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::ClearSelection)
    }
}

// ── Scene Info Tools ──

pub struct GetEntityInfoTool;
impl McpTool for GetEntityInfoTool {
    fn name(&self) -> &str {
        "forge_get_entity_info"
    }
    fn description(&self) -> &str {
        "Get all components and their data for a named entity. Returns Transform, MeshRenderer, Camera, lights, physics, and script components."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Entity name" }
            },
            "required": ["name"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = input.get("name").and_then(|v| v.as_str())
            .ok_or("Missing required parameter: name")?.to_string();
        Ok(EngineCommand::GetEntityInfo { name })
    }
}

pub struct FindEntitiesByTypeTool;
impl McpTool for FindEntitiesByTypeTool {
    fn name(&self) -> &str {
        "forge_find_entities_by_type"
    }
    fn description(&self) -> &str {
        "Find all entities that have a specific component type. Returns entity names and IDs."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "component": {
                    "type": "string",
                    "description": "Component type to search for: Transform, Camera, MeshRenderer, DirectionalLight, PointLight, SpotLight, RigidBody, Collider, CharacterController, Script"
                }
            },
            "required": ["component"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let component = input.get("component").and_then(|v| v.as_str())
            .ok_or("Missing required parameter: component")?.to_string();
        Ok(EngineCommand::FindEntitiesByType { component })
    }
}

/// Returns all built-in MCP tools.
pub fn all_tools() -> Vec<Box<dyn McpTool>> {
    vec![
        // Scene management
        Box::new(LoadSceneTool),
        Box::new(SaveSceneTool),
        Box::new(GetSceneTreeTool),
        // Entity CRUD
        Box::new(SpawnEntityTool),
        Box::new(DespawnEntityTool),
        Box::new(ListEntitiesTool),
        // Component management
        Box::new(GetComponentTool),
        Box::new(SetComponentTool),
        Box::new(AddComponentTool),
        Box::new(RemoveComponentTool),
        Box::new(ListComponentTypesTool),
        // Assets
        Box::new(ListAssetsTool),
        // Play/Stop
        Box::new(PlayTool),
        Box::new(StopTool),
        Box::new(ScreenshotTool),
        Box::new(GetLogsTool),
        Box::new(RunRhaiTool),
        // Voxel world
        Box::new(CreateVoxelWorldTool),
        Box::new(GetVoxelWorldTool),
        Box::new(UpdateVoxelWorldTool),
        Box::new(RegenerateVoxelWorldTool),
        Box::new(SetVoxelTool),
        Box::new(FillRegionTool),
        Box::new(SculptSphereTool),
        Box::new(AddVoxelMaterialTool),
        Box::new(UpdateVoxelMaterialTool),
        Box::new(SetMeshingModeTool),
        Box::new(SetVoxelPhysicsTool),
        // Player / Character
        Box::new(SpawnPlayerTool),
        Box::new(TeleportPlayerTool),
        Box::new(SetCharacterPropertyTool),
        Box::new(EnterPlayModeTool),
        Box::new(ExitPlayModeTool),
        Box::new(SetGameModeTool),
        Box::new(GetGameModeTool),
        Box::new(AddSpawnPointTool),
        // Material management (NEW)
        Box::new(GetMaterialsTool),
        Box::new(CreateMaterialTool),
        Box::new(EditMaterialTool),
        Box::new(DeleteMaterialTool),
        // Renderer settings (NEW)
        Box::new(GetRendererSettingsTool),
        Box::new(SetRendererSettingsTool),
        // Entity placement / transform (NEW)
        Box::new(PlaceEntityTool),
        Box::new(MoveEntityTool),
        Box::new(RotateEntityTool),
        Box::new(ScaleEntityTool),
        Box::new(DuplicateEntityTool),
        // Selection (NEW)
        Box::new(SelectEntityTool),
        Box::new(GetSelectionTool),
        Box::new(ClearSelectionTool),
        // Scene info (NEW)
        Box::new(GetEntityInfoTool),
        Box::new(FindEntitiesByTypeTool),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_tools_have_unique_names() {
        let tools = all_tools();
        let mut names: Vec<&str> = tools.iter().map(|t| t.name()).collect();
        let original_len = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), original_len, "Tool names must be unique");
    }

    #[test]
    fn test_all_tools_have_valid_schemas() {
        for tool in all_tools() {
            let schema = tool.input_schema();
            assert_eq!(
                schema.get("type").and_then(|v| v.as_str()),
                Some("object"),
                "Tool {} schema must have type 'object'",
                tool.name()
            );
            assert!(
                schema.get("properties").is_some(),
                "Tool {} schema must have 'properties'",
                tool.name()
            );
        }
    }

    #[test]
    fn test_spawn_entity_tool_build_command() {
        let tool = SpawnEntityTool;
        let input = serde_json::json!({
            "name": "Player",
            "components": [
                {"type": "Transform", "x": 0.0, "y": 1.0, "z": 0.0}
            ]
        });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::SpawnEntity { name, components } => {
                assert_eq!(name, "Player");
                assert_eq!(components.len(), 1);
            }
            _ => panic!("Expected SpawnEntity command"),
        }
    }

    #[test]
    fn test_spawn_entity_tool_missing_name() {
        let tool = SpawnEntityTool;
        let input = serde_json::json!({});
        let result = tool.build_command(input);
        assert!(result.is_err());
    }

    #[test]
    fn test_load_scene_tool_build_command() {
        let tool = LoadSceneTool;
        let input = serde_json::json!({ "path": "scenes/main.scene.ron" });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::LoadScene { path } => assert_eq!(path, "scenes/main.scene.ron"),
            _ => panic!("Expected LoadScene command"),
        }
    }

    #[test]
    fn test_run_rhai_tool_build_command() {
        let tool = RunRhaiTool;
        let input = serde_json::json!({ "code": "print(\"hello\");" });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::RunRhai { code } => assert_eq!(code, "print(\"hello\");"),
            _ => panic!("Expected RunRhai command"),
        }
    }

    #[test]
    fn test_create_voxel_world_tool_build_command() {
        let tool = CreateVoxelWorldTool;
        let input = serde_json::json!({
            "settings": {
                "chunk_load_radius": 6,
                "world_gen": { "seed": 99 }
            }
        });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::CreateVoxelWorld { settings } => {
                assert_eq!(settings.chunk_load_radius, 6);
                assert_eq!(settings.world_gen.seed, 99);
            }
            _ => panic!("Expected CreateVoxelWorld command"),
        }
    }

    #[test]
    fn test_list_assets_tool_with_filter() {
        let tool = ListAssetsTool;
        let input = serde_json::json!({ "asset_type": "texture" });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::ListAssets { asset_type } => {
                assert_eq!(asset_type.as_deref(), Some("texture"));
            }
            _ => panic!("Expected ListAssets command"),
        }
    }

    #[test]
    fn test_screenshot_tool_build_command() {
        let tool = ScreenshotTool;
        let input = serde_json::json!({ "output_path": "/tmp/screenshot.png" });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::Screenshot { output_path } => {
                assert_eq!(output_path, "/tmp/screenshot.png");
            }
            _ => panic!("Expected Screenshot command"),
        }
    }
}
