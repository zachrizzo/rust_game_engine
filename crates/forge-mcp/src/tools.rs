//! MCP tool definitions — each tool maps JSON input to an EngineCommand.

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

/// Returns all built-in MCP tools.
pub fn all_tools() -> Vec<Box<dyn McpTool>> {
    vec![
        Box::new(LoadSceneTool),
        Box::new(SaveSceneTool),
        Box::new(GetSceneTreeTool),
        Box::new(SpawnEntityTool),
        Box::new(DespawnEntityTool),
        Box::new(ListEntitiesTool),
        Box::new(GetComponentTool),
        Box::new(SetComponentTool),
        Box::new(AddComponentTool),
        Box::new(RemoveComponentTool),
        Box::new(ListComponentTypesTool),
        Box::new(ListAssetsTool),
        Box::new(PlayTool),
        Box::new(StopTool),
        Box::new(ScreenshotTool),
        Box::new(GetLogsTool),
        Box::new(RunRhaiTool),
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
