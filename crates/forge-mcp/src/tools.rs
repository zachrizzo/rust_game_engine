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

// ── JSON input extraction helpers ──

/// Extract a required string parameter from JSON input.
fn require_str(input: &serde_json::Value, key: &str) -> Result<String, String> {
    input
        .get(key)
        .and_then(|v| v.as_str())
        .map(String::from)
        .ok_or_else(|| format!("Missing required parameter: {key}"))
}

/// Extract an optional string parameter from JSON input.
fn optional_str(input: &serde_json::Value, key: &str) -> Option<String> {
    input.get(key).and_then(|v| v.as_str()).map(String::from)
}

/// Extract a required f32 parameter from JSON input.
/// (DRY FIX #6: extracted from inline `.get().and_then().ok_or()? as f32` in SculptSphereTool)
fn require_f32(input: &serde_json::Value, key: &str) -> Result<f32, String> {
    input
        .get(key)
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .ok_or_else(|| format!("Missing required parameter: {key}"))
}

/// Extract an optional f32 parameter from JSON input.
fn optional_f32(input: &serde_json::Value, key: &str) -> Option<f32> {
    input.get(key).and_then(|v| v.as_f64()).map(|v| v as f32)
}

/// Extract an optional bool parameter from JSON input.
/// (DRY FIX #7: extracted from repeated `.get(key).and_then(|v| v.as_bool())` in 5+ tools)
fn optional_bool(input: &serde_json::Value, key: &str) -> Option<bool> {
    input.get(key).and_then(|v| v.as_bool())
}

/// Extract an optional usize parameter from JSON input.
/// (DRY FIX #8: extracted from repeated `.get(key).and_then(|v| v.as_u64()).map(|v| v as usize)`)
fn optional_usize(input: &serde_json::Value, key: &str) -> Option<usize> {
    input.get(key).and_then(|v| v.as_u64()).map(|v| v as usize)
}

/// Extract an optional u32 parameter from JSON input.
fn optional_u32(input: &serde_json::Value, key: &str) -> Option<u32> {
    input.get(key).and_then(|v| v.as_u64()).map(|v| v as u32)
}

/// Extract a required JSON value parameter from JSON input (for opaque/untyped fields).
/// (DRY FIX #9: extracted from repeated `.get(key).cloned().ok_or(...)` in 6+ tools)
fn require_json_value(input: &serde_json::Value, key: &str) -> Result<serde_json::Value, String> {
    input
        .get(key)
        .cloned()
        .ok_or_else(|| format!("Missing required parameter: {key}"))
}

/// Parse a JSON array into `[f32; 3]`, used by both required and optional array helpers.
/// (DRY FIX #5: deduplicate the identical element-wise parsing in require_f32_array3 and optional_color3)
fn parse_f32_array3(arr: &[serde_json::Value], key: &str) -> Result<[f32; 3], String> {
    if arr.len() != 3 {
        return Err(format!("{key} must be an array of 3 numbers"));
    }
    Ok([
        arr[0]
            .as_f64()
            .ok_or_else(|| format!("{key}[0] must be number"))? as f32,
        arr[1]
            .as_f64()
            .ok_or_else(|| format!("{key}[1] must be number"))? as f32,
        arr[2]
            .as_f64()
            .ok_or_else(|| format!("{key}[2] must be number"))? as f32,
    ])
}

/// Extract a required `[f32; 3]` array parameter from JSON input.
fn require_f32_array3(input: &serde_json::Value, key: &str) -> Result<[f32; 3], String> {
    let arr = input
        .get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("Missing required parameter: {key}"))?;
    parse_f32_array3(arr, key)
}

/// Extract a required `[i32; 3]` array parameter from JSON input.
fn require_i32_array3(input: &serde_json::Value, key: &str) -> Result<[i32; 3], String> {
    let arr = input
        .get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("Missing required parameter: {key}"))?;
    if arr.len() != 3 {
        return Err(format!("{key} must be an array of 3 integers"));
    }
    Ok([
        arr[0]
            .as_i64()
            .ok_or_else(|| format!("{key}[0] must be integer"))? as i32,
        arr[1]
            .as_i64()
            .ok_or_else(|| format!("{key}[1] must be integer"))? as i32,
        arr[2]
            .as_i64()
            .ok_or_else(|| format!("{key}[2] must be integer"))? as i32,
    ])
}

/// Extract an optional `[f32; 3]` array from JSON input (e.g. color arrays).
fn optional_f32_array3(input: &serde_json::Value, key: &str) -> Result<Option<[f32; 3]>, String> {
    match input.get(key).and_then(|v| v.as_array()) {
        Some(arr) => parse_f32_array3(arr, key).map(Some),
        None => Ok(None),
    }
}

// ── JSON schema builder helpers ──
// (DRY FIX #10: extract repeated vec3/ivec3 array schema definitions into reusable helpers)

/// Build a JSON Schema property for a `[number; 3]` array (positions, rotations, scales, colors).
fn f32_array3_schema(description: &str) -> serde_json::Value {
    serde_json::json!({
        "type": "array",
        "items": { "type": "number" },
        "minItems": 3,
        "maxItems": 3,
        "description": description
    })
}

/// Build a JSON Schema property for an `[integer; 3]` array (voxel coordinates).
fn i32_array3_schema(description: &str) -> serde_json::Value {
    serde_json::json!({
        "type": "array",
        "items": { "type": "integer" },
        "minItems": 3,
        "maxItems": 3,
        "description": description
    })
}

// ── Macro for no-parameter tools ──

macro_rules! define_no_param_tool {
    ($struct_name:ident, $tool_name:expr, $description:expr, $command:expr) => {
        pub struct $struct_name;
        impl McpTool for $struct_name {
            fn name(&self) -> &str {
                $tool_name
            }
            fn description(&self) -> &str {
                $description
            }
            fn input_schema(&self) -> serde_json::Value {
                serde_json::json!({ "type": "object", "properties": {} })
            }
            fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
                Ok($command)
            }
        }
    };
}

// ── Macro for tools with a single required string parameter ──

macro_rules! define_single_str_tool {
    ($struct_name:ident, $tool_name:expr, $description:expr, $param:expr, $param_desc:expr, $build:expr) => {
        pub struct $struct_name;
        impl McpTool for $struct_name {
            fn name(&self) -> &str {
                $tool_name
            }
            fn description(&self) -> &str {
                $description
            }
            fn input_schema(&self) -> serde_json::Value {
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        $param: { "type": "string", "description": $param_desc }
                    },
                    "required": [$param]
                })
            }
            fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
                let value = require_str(&input, $param)?;
                #[allow(clippy::redundant_closure_call)]
                ($build)(value)
            }
        }
    };
}

// ── Macro for entity + component two-string-param tools ──
// (DRY FIX #2: GetComponent and RemoveComponent share identical schema/build_command)

macro_rules! define_entity_component_tool {
    ($struct_name:ident, $tool_name:expr, $description:expr, $command:ident) => {
        pub struct $struct_name;
        impl McpTool for $struct_name {
            fn name(&self) -> &str {
                $tool_name
            }
            fn description(&self) -> &str {
                $description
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
                let entity = require_str(&input, "entity")?;
                let component = require_str(&input, "component")?;
                Ok(EngineCommand::$command { entity, component })
            }
        }
    };
}

// ── Macro for entity + component + data three-param tools ──
// (DRY FIX #3: SetComponent and AddComponent share identical schema/build_command)

macro_rules! define_entity_component_data_tool {
    ($struct_name:ident, $tool_name:expr, $description:expr, $command:ident) => {
        pub struct $struct_name;
        impl McpTool for $struct_name {
            fn name(&self) -> &str {
                $tool_name
            }
            fn description(&self) -> &str {
                $description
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
                let entity = require_str(&input, "entity")?;
                let component = require_str(&input, "component")?;
                let data = require_json_value(&input, "data")?;
                Ok(EngineCommand::$command {
                    entity,
                    component,
                    data,
                })
            }
        }
    };
}

// ── Macro for name + vec3 array tools ──
// (DRY FIX #1: MoveEntity, RotateEntity, ScaleEntity, TeleportPlayer share identical schema pattern)

macro_rules! define_name_vec3_tool {
    ($struct_name:ident, $tool_name:expr, $description:expr, $vec3_param:expr, $vec3_desc:expr, $command:ident, $vec3_field:ident) => {
        pub struct $struct_name;
        impl McpTool for $struct_name {
            fn name(&self) -> &str {
                $tool_name
            }
            fn description(&self) -> &str {
                $description
            }
            fn input_schema(&self) -> serde_json::Value {
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "Entity name" },
                        $vec3_param: f32_array3_schema($vec3_desc)
                    },
                    "required": ["name", $vec3_param]
                })
            }
            fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
                let name = require_str(&input, "name")?;
                let $vec3_field = require_f32_array3(&input, $vec3_param)?;
                Ok(EngineCommand::$command { name, $vec3_field })
            }
        }
    };
}

// ── Macro for VoxelWorldSettings tools ──
// (DRY FIX #4: CreateVoxelWorld and UpdateVoxelWorld share identical schema/parsing)

macro_rules! define_voxel_settings_tool {
    ($struct_name:ident, $tool_name:expr, $description:expr, $command:ident) => {
        pub struct $struct_name;
        impl McpTool for $struct_name {
            fn name(&self) -> &str {
                $tool_name
            }
            fn description(&self) -> &str {
                $description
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
                let settings_value = require_json_value(&input, "settings")?;
                let settings = serde_json::from_value::<VoxelWorldSettings>(settings_value)
                    .map_err(|err| format!("Invalid voxel settings: {err}"))?;
                Ok(EngineCommand::$command { settings })
            }
        }
    };
}

// ── No-parameter tool definitions ──

define_no_param_tool!(
    GetSceneTreeTool,
    "forge_get_scene_tree",
    "Get the scene tree showing all entities and their hierarchy.",
    EngineCommand::GetSceneTree
);

define_no_param_tool!(
    ListEntitiesTool,
    "forge_list_entities",
    "List all entities in the current scene.",
    EngineCommand::ListEntities
);

define_no_param_tool!(
    ListComponentTypesTool,
    "forge_list_component_types",
    "List all available component types.",
    EngineCommand::ListComponentTypes
);

define_no_param_tool!(
    PlayTool,
    "forge_play",
    "Start playing/running the game.",
    EngineCommand::Play
);

define_no_param_tool!(
    StopTool,
    "forge_stop",
    "Stop the running game.",
    EngineCommand::Stop
);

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

define_no_param_tool!(
    EnterPlayModeTool,
    "forge_enter_play_mode",
    "Enter play mode: activate physics, scripting, and character controllers.",
    EngineCommand::EnterPlayMode
);

define_no_param_tool!(
    ExitPlayModeTool,
    "forge_exit_play_mode",
    "Exit play mode: deactivate physics, scripting, and character controllers.",
    EngineCommand::ExitPlayMode
);

define_no_param_tool!(
    GetGameModeTool,
    "forge_get_game_mode",
    "Return the current GameModeConfig as JSON, including gravity, camera mode, spawn behavior, and player movement settings.",
    EngineCommand::GetGameMode
);

define_no_param_tool!(
    GetMaterialsTool,
    "forge_get_materials",
    "List all voxel materials with full PBR properties (color, roughness, metallic, textures).",
    EngineCommand::GetMaterials
);

define_no_param_tool!(
    GetRendererSettingsTool,
    "forge_get_renderer_settings",
    "Get current renderer settings: shadow quality, post-processing config, meshing mode, etc.",
    EngineCommand::GetRendererSettings
);

define_no_param_tool!(
    GetSelectionTool,
    "forge_get_selection",
    "Get the currently selected entities in the editor.",
    EngineCommand::GetSelection
);

define_no_param_tool!(
    ClearSelectionTool,
    "forge_clear_selection",
    "Clear the current entity selection in the editor.",
    EngineCommand::ClearSelection
);

// ── Single-string-parameter tool definitions ──

define_single_str_tool!(
    LoadSceneTool,
    "forge_load_scene",
    "Load a scene from a RON file into the engine.",
    "path",
    "Path to the .scene.ron file",
    |path: String| Ok(EngineCommand::LoadScene { path })
);

define_single_str_tool!(
    SaveSceneTool,
    "forge_save_scene",
    "Save the current scene to a RON file.",
    "path",
    "Output path for the scene file",
    |path: String| Ok(EngineCommand::SaveScene { path })
);

define_single_str_tool!(
    DespawnEntityTool,
    "forge_despawn_entity",
    "Remove an entity from the scene.",
    "name",
    "Entity name to remove",
    |name: String| Ok(EngineCommand::DespawnEntity { name })
);

define_single_str_tool!(
    ScreenshotTool,
    "forge_screenshot",
    "Take a screenshot of the current view.",
    "output_path",
    "File path to save the screenshot",
    |output_path: String| Ok(EngineCommand::Screenshot { output_path })
);

define_single_str_tool!(
    RunRhaiTool,
    "forge_run_rhai",
    "Execute a Rhai script in the engine.",
    "code",
    "Rhai script source code to execute",
    |code: String| Ok(EngineCommand::RunRhai { code })
);

define_single_str_tool!(
    DeleteMaterialTool,
    "forge_delete_material",
    "Delete a voxel material by name.",
    "name",
    "Name of the material to delete",
    |name: String| Ok(EngineCommand::DeleteMaterial { name })
);

define_single_str_tool!(
    SelectEntityTool,
    "forge_select_entity",
    "Select an entity by name in the editor (updates the inspector panel).",
    "name",
    "Entity name to select",
    |name: String| Ok(EngineCommand::SelectEntity { name })
);

define_single_str_tool!(
    GetEntityInfoTool,
    "forge_get_entity_info",
    "Get all components and their data for a named entity. Returns Transform, MeshRenderer, Camera, lights, physics, and script components.",
    "name",
    "Entity name",
    |name: String| Ok(EngineCommand::GetEntityInfo { name })
);

define_single_str_tool!(
    FindEntitiesByTypeTool,
    "forge_find_entities_by_type",
    "Find all entities that have a specific component type. Returns entity names and IDs.",
    "component",
    "Component type to search for: Transform, Camera, MeshRenderer, DirectionalLight, PointLight, SpotLight, RigidBody, Collider, CharacterController, Script",
    |component: String| Ok(EngineCommand::FindEntitiesByType { component })
);

// ── Entity + component tools (DRY FIX #2) ──

define_entity_component_tool!(
    GetComponentTool,
    "forge_get_component",
    "Get a component's data from an entity.",
    GetComponent
);

define_entity_component_tool!(
    RemoveComponentTool,
    "forge_remove_component",
    "Remove a component from an entity.",
    RemoveComponent
);

// ── Entity + component + data tools (DRY FIX #3) ──

define_entity_component_data_tool!(
    SetComponentTool,
    "forge_set_component",
    "Set (overwrite) a component's data on an entity.",
    SetComponent
);

define_entity_component_data_tool!(
    AddComponentTool,
    "forge_add_component",
    "Add a new component to an entity.",
    AddComponent
);

// ── Name + vec3 transform tools (DRY FIX #1) ──

define_name_vec3_tool!(
    MoveEntityTool,
    "forge_move_entity",
    "Move an entity to a new world position.",
    "position",
    "New world position [x, y, z]",
    MoveEntity,
    position
);

define_name_vec3_tool!(
    RotateEntityTool,
    "forge_rotate_entity",
    "Set an entity's rotation using Euler angles in degrees.",
    "rotation",
    "Euler angles in degrees [pitch, yaw, roll]",
    RotateEntity,
    rotation
);

define_name_vec3_tool!(
    ScaleEntityTool,
    "forge_scale_entity",
    "Set an entity's scale.",
    "scale",
    "Scale factors [x, y, z]",
    ScaleEntity,
    scale
);

define_name_vec3_tool!(
    TeleportPlayerTool,
    "forge_teleport_player",
    "Teleport a player entity to a new position.",
    "position",
    "Target position [x, y, z]",
    TeleportPlayer,
    position
);

// ── Voxel world settings tools (DRY FIX #4) ──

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

// ── Remaining hand-written tools ──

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
        let name = require_str(&input, "name")?;
        let components = input
            .get("components")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(EngineCommand::SpawnEntity { name, components })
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
        let asset_type = optional_str(&input, "asset_type");
        Ok(EngineCommand::ListAssets { asset_type })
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

// ── Voxel tools ──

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
        let mode = require_str(&input, "mode")?;
        let smoothness = optional_f32(&input, "smoothness").unwrap_or(0.5);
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
                "position": f32_array3_schema("Spawn position [x, y, z]"),
                "name": { "type": "string", "description": "Entity name (default: 'Player')" },
                "camera_mode": { "type": "string", "description": "Camera mode: 'first_person' or 'third_person' (default: first_person)" }
            },
            "required": ["position"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let position = require_f32_array3(&input, "position")?;
        let name = optional_str(&input, "name");
        let camera_mode = optional_str(&input, "camera_mode");
        Ok(EngineCommand::SpawnPlayer {
            position,
            name,
            camera_mode,
        })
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
        let name = require_str(&input, "name")?;
        let property = require_str(&input, "property")?;
        let value = require_json_value(&input, "value")?;
        Ok(EngineCommand::SetCharacterProperty {
            name,
            property,
            value,
        })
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
        let property = require_str(&input, "property")?;
        let value = require_json_value(&input, "value")?;
        Ok(EngineCommand::SetGameMode { property, value })
    }
}

pub struct AddSpawnPointTool;
impl McpTool for AddSpawnPointTool {
    fn name(&self) -> &str {
        "forge_add_spawn_point"
    }
    fn description(&self) -> &str {
        "Create a Spawn Point entity at a position with a label. Used by SpawnBehavior::AtSpawnPoint to determine where players spawn."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "position": f32_array3_schema("Spawn point position [x, y, z]"),
                "label": { "type": "string", "description": "Human-readable label for the spawn point" },
                "is_default": { "type": "boolean", "description": "Whether this is the default spawn point (default: true)" }
            },
            "required": ["position", "label"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let position = require_f32_array3(&input, "position")?;
        let label = require_str(&input, "label")?;
        let is_default = optional_bool(&input, "is_default").unwrap_or(true);
        Ok(EngineCommand::AddSpawnPoint {
            position,
            label,
            is_default,
        })
    }
}

// ── Material Management Tools ──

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
        let name = require_str(&input, "name")?;
        let color = optional_f32_array3(&input, "color")?;
        let roughness = optional_f32(&input, "roughness");
        let metallic = optional_f32(&input, "metallic");
        let emissive = optional_bool(&input, "emissive");
        let transparent = optional_bool(&input, "transparent");
        let hardness = optional_f32(&input, "hardness");
        let ai_prompt = optional_str(&input, "ai_prompt");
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
        let name = require_str(&input, "name")?;
        let color = optional_f32_array3(&input, "color")?;
        let roughness = optional_f32(&input, "roughness");
        let metallic = optional_f32(&input, "metallic");
        Ok(EngineCommand::EditMaterial {
            name,
            color,
            roughness,
            metallic,
        })
    }
}

// ── Renderer Settings Tools ──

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
                "position": f32_array3_schema("World position [x, y, z]"),
                "mesh": { "type": "string", "description": "Mesh type: cube, sphere, plane, cylinder, cone (default: cube)" },
                "material": { "type": "string", "description": "Material name to assign" },
                "components": { "type": "object", "description": "Additional component data as JSON (e.g. {\"RigidBody\": {\"body_type\": \"Dynamic\"}})" }
            },
            "required": ["name", "position"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = require_str(&input, "name")?;
        let position = require_f32_array3(&input, "position")?;
        let mesh = optional_str(&input, "mesh");
        let material = optional_str(&input, "material");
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
        let name = require_str(&input, "name")?;
        let new_name = optional_str(&input, "new_name");
        Ok(EngineCommand::DuplicateEntity { name, new_name })
    }
}

/// Returns all built-in MCP tools.
pub fn stable_tools() -> Vec<Box<dyn McpTool>> {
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
        // Play/Stop
        Box::new(PlayTool),
        Box::new(StopTool),
        Box::new(GetLogsTool),
        Box::new(RunRhaiTool),
    ]
}

fn experimental_tools() -> Vec<Box<dyn McpTool>> {
    vec![
        // Assets
        Box::new(ListAssetsTool),
        Box::new(ScreenshotTool),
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
        // Material management
        Box::new(GetMaterialsTool),
        Box::new(CreateMaterialTool),
        Box::new(EditMaterialTool),
        Box::new(DeleteMaterialTool),
        // Renderer settings
        Box::new(GetRendererSettingsTool),
        Box::new(SetRendererSettingsTool),
        // Entity placement / transform
        Box::new(PlaceEntityTool),
        Box::new(MoveEntityTool),
        Box::new(RotateEntityTool),
        Box::new(ScaleEntityTool),
        Box::new(DuplicateEntityTool),
        // Selection
        Box::new(SelectEntityTool),
        Box::new(GetSelectionTool),
        Box::new(ClearSelectionTool),
        // Scene info
        Box::new(GetEntityInfoTool),
        Box::new(FindEntitiesByTypeTool),
    ]
}

/// Returns all built-in MCP tools, including experimental ones.
pub fn all_tools() -> Vec<Box<dyn McpTool>> {
    let mut tools = stable_tools();
    tools.extend(experimental_tools());
    tools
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
