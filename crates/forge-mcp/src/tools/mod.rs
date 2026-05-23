//! MCP tool definitions — each tool maps JSON input to an EngineCommand.
//!
//! Organized into per-topic submodules:
//! - [`scene`]    — scene load/save/tree
//! - [`entity`]   — entity CRUD and transforms
//! - [`component`] — component get/set/add/remove
//! - [`playmode`] — play, stop, enter/exit play mode, game mode config
//! - [`voxel`]    — voxel world, edits, materials, meshing, physics
//! - [`material`] — non-voxel material management
//! - [`renderer`] — renderer settings
//! - [`script`]   — Rhai scripting
//! - [`logs`]     — log retrieval
//! - [`assets`]   — asset listing, screenshot
//! - [`audio`]    — audio clip playback

pub mod assets;
pub mod audio;
pub mod build;
pub mod component;
pub mod entity;
pub mod hud;
pub mod input;
pub mod logs;
pub mod material;
pub mod observe;
pub mod playmode;
pub mod renderer;
pub mod scene;
pub mod script;
pub mod voxel;

use crate::bridge::EngineCommand;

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
pub(crate) fn require_str(input: &serde_json::Value, key: &str) -> Result<String, String> {
    input
        .get(key)
        .and_then(|v| v.as_str())
        .map(String::from)
        .ok_or_else(|| format!("Missing required parameter: {key}"))
}

/// Extract an optional string parameter from JSON input.
pub(crate) fn optional_str(input: &serde_json::Value, key: &str) -> Option<String> {
    input.get(key).and_then(|v| v.as_str()).map(String::from)
}

/// Extract a required f32 parameter from JSON input.
pub(crate) fn require_f32(input: &serde_json::Value, key: &str) -> Result<f32, String> {
    input
        .get(key)
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .ok_or_else(|| format!("Missing required parameter: {key}"))
}

/// Extract an optional f32 parameter from JSON input.
pub(crate) fn optional_f32(input: &serde_json::Value, key: &str) -> Option<f32> {
    input.get(key).and_then(|v| v.as_f64()).map(|v| v as f32)
}

/// Extract an optional bool parameter from JSON input.
pub(crate) fn optional_bool(input: &serde_json::Value, key: &str) -> Option<bool> {
    input.get(key).and_then(|v| v.as_bool())
}

/// Extract an optional usize parameter from JSON input.
pub(crate) fn optional_usize(input: &serde_json::Value, key: &str) -> Option<usize> {
    input.get(key).and_then(|v| v.as_u64()).map(|v| v as usize)
}

/// Extract an optional u32 parameter from JSON input.
pub(crate) fn optional_u32(input: &serde_json::Value, key: &str) -> Option<u32> {
    input.get(key).and_then(|v| v.as_u64()).map(|v| v as u32)
}

/// Extract a required JSON value parameter from JSON input.
pub(crate) fn require_json_value(
    input: &serde_json::Value,
    key: &str,
) -> Result<serde_json::Value, String> {
    input
        .get(key)
        .cloned()
        .ok_or_else(|| format!("Missing required parameter: {key}"))
}

/// Parse a JSON array into `[f32; 3]`.
pub(crate) fn parse_f32_array3(arr: &[serde_json::Value], key: &str) -> Result<[f32; 3], String> {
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
pub(crate) fn require_f32_array3(
    input: &serde_json::Value,
    key: &str,
) -> Result<[f32; 3], String> {
    let arr = input
        .get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("Missing required parameter: {key}"))?;
    parse_f32_array3(arr, key)
}

/// Extract a required `[i32; 3]` array parameter from JSON input.
pub(crate) fn require_i32_array3(
    input: &serde_json::Value,
    key: &str,
) -> Result<[i32; 3], String> {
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

/// Extract an optional `[f32; 3]` array from JSON input.
pub(crate) fn optional_f32_array3(
    input: &serde_json::Value,
    key: &str,
) -> Result<Option<[f32; 3]>, String> {
    match input.get(key).and_then(|v| v.as_array()) {
        Some(arr) => parse_f32_array3(arr, key).map(Some),
        None => Ok(None),
    }
}

// ── JSON schema builder helpers ──

/// Build a JSON Schema property for a `[number; 3]` array.
pub(crate) fn f32_array3_schema(description: &str) -> serde_json::Value {
    serde_json::json!({
        "type": "array",
        "items": { "type": "number" },
        "minItems": 3,
        "maxItems": 3,
        "description": description
    })
}

/// Build a JSON Schema property for an `[integer; 3]` array.
pub(crate) fn i32_array3_schema(description: &str) -> serde_json::Value {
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
        impl $crate::tools::McpTool for $struct_name {
            fn name(&self) -> &str {
                $tool_name
            }
            fn description(&self) -> &str {
                $description
            }
            fn input_schema(&self) -> serde_json::Value {
                serde_json::json!({ "type": "object", "properties": {} })
            }
            fn build_command(
                &self,
                _input: serde_json::Value,
            ) -> Result<$crate::bridge::EngineCommand, String> {
                Ok($command)
            }
        }
    };
}
pub(crate) use define_no_param_tool;

// ── Macro for tools with a single required string parameter ──

macro_rules! define_single_str_tool {
    ($struct_name:ident, $tool_name:expr, $description:expr, $param:expr, $param_desc:expr, $build:expr) => {
        pub struct $struct_name;
        impl $crate::tools::McpTool for $struct_name {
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
            fn build_command(
                &self,
                input: serde_json::Value,
            ) -> Result<$crate::bridge::EngineCommand, String> {
                let value = $crate::tools::require_str(&input, $param)?;
                #[allow(clippy::redundant_closure_call)]
                ($build)(value)
            }
        }
    };
}
pub(crate) use define_single_str_tool;

// ── Macro for entity + component two-string-param tools ──

macro_rules! define_entity_component_tool {
    ($struct_name:ident, $tool_name:expr, $description:expr, $command:ident) => {
        pub struct $struct_name;
        impl $crate::tools::McpTool for $struct_name {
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
            fn build_command(
                &self,
                input: serde_json::Value,
            ) -> Result<$crate::bridge::EngineCommand, String> {
                let entity = $crate::tools::require_str(&input, "entity")?;
                let component = $crate::tools::require_str(&input, "component")?;
                Ok($crate::bridge::EngineCommand::$command { entity, component })
            }
        }
    };
}
pub(crate) use define_entity_component_tool;

// ── Macro for entity + component + data three-param tools ──

macro_rules! define_entity_component_data_tool {
    ($struct_name:ident, $tool_name:expr, $description:expr, $command:ident) => {
        pub struct $struct_name;
        impl $crate::tools::McpTool for $struct_name {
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
            fn build_command(
                &self,
                input: serde_json::Value,
            ) -> Result<$crate::bridge::EngineCommand, String> {
                let entity = $crate::tools::require_str(&input, "entity")?;
                let component = $crate::tools::require_str(&input, "component")?;
                let data = $crate::tools::require_json_value(&input, "data")?;
                Ok($crate::bridge::EngineCommand::$command {
                    entity,
                    component,
                    data,
                })
            }
        }
    };
}
pub(crate) use define_entity_component_data_tool;

// ── Macro for name + vec3 array tools ──

macro_rules! define_name_vec3_tool {
    ($struct_name:ident, $tool_name:expr, $description:expr, $vec3_param:expr, $vec3_desc:expr, $command:ident, $vec3_field:ident) => {
        pub struct $struct_name;
        impl $crate::tools::McpTool for $struct_name {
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
                        $vec3_param: $crate::tools::f32_array3_schema($vec3_desc)
                    },
                    "required": ["name", $vec3_param]
                })
            }
            fn build_command(
                &self,
                input: serde_json::Value,
            ) -> Result<$crate::bridge::EngineCommand, String> {
                let name = $crate::tools::require_str(&input, "name")?;
                let $vec3_field = $crate::tools::require_f32_array3(&input, $vec3_param)?;
                Ok($crate::bridge::EngineCommand::$command { name, $vec3_field })
            }
        }
    };
}
pub(crate) use define_name_vec3_tool;

// ── Macro for VoxelWorldSettings tools ──

macro_rules! define_voxel_settings_tool {
    ($struct_name:ident, $tool_name:expr, $description:expr, $command:ident) => {
        pub struct $struct_name;
        impl $crate::tools::McpTool for $struct_name {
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
            fn build_command(
                &self,
                input: serde_json::Value,
            ) -> Result<$crate::bridge::EngineCommand, String> {
                let settings_value = $crate::tools::require_json_value(&input, "settings")?;
                let settings =
                    serde_json::from_value::<forge_terrain::VoxelWorldSettings>(settings_value)
                        .map_err(|err| format!("Invalid voxel settings: {err}"))?;
                Ok($crate::bridge::EngineCommand::$command { settings })
            }
        }
    };
}
pub(crate) use define_voxel_settings_tool;

// ── Tool registries ──

/// Returns all stable (production-ready) MCP tools.
pub fn stable_tools() -> Vec<Box<dyn McpTool>> {
    vec![
        // Scene management
        Box::new(scene::LoadSceneTool),
        Box::new(scene::SaveSceneTool),
        Box::new(scene::GetSceneTreeTool),
        // Entity CRUD
        Box::new(entity::SpawnEntityTool),
        Box::new(entity::DespawnEntityTool),
        Box::new(entity::ListEntitiesTool),
        // Component management
        Box::new(component::GetComponentTool),
        Box::new(component::SetComponentTool),
        Box::new(component::AddComponentTool),
        Box::new(component::RemoveComponentTool),
        Box::new(component::ListComponentTypesTool),
        // Play/Stop
        Box::new(playmode::PlayTool),
        Box::new(playmode::StopTool),
        Box::new(logs::GetLogsTool),
        Box::new(script::RunRhaiTool),
    ]
}

fn experimental_tools() -> Vec<Box<dyn McpTool>> {
    vec![
        // Assets
        Box::new(assets::ListAssetsTool),
        Box::new(assets::ScreenshotTool),
        // Voxel world
        Box::new(voxel::CreateVoxelWorldTool),
        Box::new(voxel::GetVoxelWorldTool),
        Box::new(voxel::UpdateVoxelWorldTool),
        Box::new(voxel::RegenerateVoxelWorldTool),
        Box::new(voxel::SetVoxelTool),
        Box::new(voxel::FillRegionTool),
        Box::new(voxel::SculptSphereTool),
        Box::new(voxel::AddVoxelMaterialTool),
        Box::new(voxel::UpdateVoxelMaterialTool),
        Box::new(voxel::SetMeshingModeTool),
        Box::new(voxel::SetVoxelPhysicsTool),
        // Player / Character
        Box::new(playmode::SpawnPlayerTool),
        Box::new(playmode::TeleportPlayerTool),
        Box::new(playmode::SetCharacterPropertyTool),
        Box::new(playmode::EnterPlayModeTool),
        Box::new(playmode::ExitPlayModeTool),
        Box::new(playmode::SetGameModeTool),
        Box::new(playmode::GetGameModeTool),
        Box::new(playmode::AddSpawnPointTool),
        // Material management
        Box::new(material::GetMaterialsTool),
        Box::new(material::CreateMaterialTool),
        Box::new(material::EditMaterialTool),
        Box::new(material::DeleteMaterialTool),
        // Renderer settings
        Box::new(renderer::GetRendererSettingsTool),
        Box::new(renderer::SetRendererSettingsTool),
        // Entity placement / transform
        Box::new(entity::PlaceEntityTool),
        Box::new(entity::MoveEntityTool),
        Box::new(entity::RotateEntityTool),
        Box::new(entity::ScaleEntityTool),
        Box::new(entity::DuplicateEntityTool),
        // Selection
        Box::new(entity::SelectEntityTool),
        Box::new(entity::GetSelectionTool),
        Box::new(entity::ClearSelectionTool),
        // Scene info
        Box::new(scene::GetEntityInfoTool),
        Box::new(scene::FindEntitiesByTypeTool),
        // Audio
        Box::new(audio::PlaySoundTool),
        // Input replay (W5)
        Box::new(input::InjectInputTool),
    ]
}

/// Returns all built-in MCP tools, including experimental ones.
pub fn all_tools() -> Vec<Box<dyn McpTool>> {
    let mut tools = stable_tools();
    tools.extend(experimental_tools());
    // HUD tool
    tools.push(Box::new(hud::SetHudTool));
    // ── AI Dev Loop: Cargo tooling (W9) ──
    tools.push(Box::new(build::BuildTool));
    tools.push(Box::new(build::TestTool));
    tools.push(Box::new(build::ClippyTool));
    // ── Frame-control / AI dev loop (FIX-B) ──
    tools.push(Box::new(playmode::StepTool));
    tools.push(Box::new(playmode::PauseTool));
    tools.push(Box::new(playmode::ResumeTool));
    tools.push(Box::new(playmode::SetTimeScaleTool));
    tools.push(Box::new(observe::GetEventsTool));
    tools.push(Box::new(scene::ValidateSceneTool));
    // ── Observation (FIX-A) ──
    tools.push(Box::new(observe::ObserveTool));
    tools.push(Box::new(observe::ObserveDiffTool));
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
        use crate::bridge::EngineCommand;
        let tool = entity::SpawnEntityTool;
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
        let tool = entity::SpawnEntityTool;
        let input = serde_json::json!({});
        let result = tool.build_command(input);
        assert!(result.is_err());
    }

    #[test]
    fn test_load_scene_tool_build_command() {
        use crate::bridge::EngineCommand;
        let tool = scene::LoadSceneTool;
        let input = serde_json::json!({ "path": "scenes/main.scene.ron" });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::LoadScene { path } => assert_eq!(path, "scenes/main.scene.ron"),
            _ => panic!("Expected LoadScene command"),
        }
    }

    #[test]
    fn test_run_rhai_tool_build_command() {
        use crate::bridge::EngineCommand;
        let tool = script::RunRhaiTool;
        let input = serde_json::json!({ "code": "print(\"hello\");" });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::RunRhai { code } => assert_eq!(code, "print(\"hello\");"),
            _ => panic!("Expected RunRhai command"),
        }
    }

    #[test]
    fn test_create_voxel_world_tool_build_command() {
        use crate::bridge::EngineCommand;
        let tool = voxel::CreateVoxelWorldTool;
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
        use crate::bridge::EngineCommand;
        let tool = assets::ListAssetsTool;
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
        use crate::bridge::EngineCommand;
        let tool = assets::ScreenshotTool;
        // With explicit path and dimensions.
        let input = serde_json::json!({
            "path": "/tmp/screenshot.png",
            "width": 512,
            "height": 288
        });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::Screenshot { path, width, height } => {
                assert_eq!(path.as_deref(), Some("/tmp/screenshot.png"));
                assert_eq!(width, Some(512));
                assert_eq!(height, Some(288));
            }
            _ => panic!("Expected Screenshot command"),
        }
    }

    #[test]
    fn test_screenshot_tool_defaults() {
        use crate::bridge::EngineCommand;
        let tool = assets::ScreenshotTool;
        // All fields omitted → None values (executor will apply defaults).
        let cmd = tool.build_command(serde_json::json!({})).unwrap();
        match cmd {
            EngineCommand::Screenshot { path, width, height } => {
                assert!(path.is_none());
                assert!(width.is_none());
                assert!(height.is_none());
            }
            _ => panic!("Expected Screenshot command"),
        }
    }
}
