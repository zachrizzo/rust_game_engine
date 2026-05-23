//! Entity CRUD, transform, selection, placement, and duplication tools.

use crate::bridge::EngineCommand;
use crate::tools::{
    define_name_vec3_tool, define_no_param_tool, define_single_str_tool, f32_array3_schema,
    optional_str, require_f32_array3, require_str,
};

define_no_param_tool!(
    ListEntitiesTool,
    "forge_list_entities",
    "List all entities in the current scene.",
    EngineCommand::ListEntities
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

define_single_str_tool!(
    DespawnEntityTool,
    "forge_despawn_entity",
    "Remove an entity from the scene.",
    "name",
    "Entity name to remove",
    |name: String| Ok(EngineCommand::DespawnEntity { name })
);

define_single_str_tool!(
    SelectEntityTool,
    "forge_select_entity",
    "Select an entity by name in the editor (updates the inspector panel).",
    "name",
    "Entity name to select",
    |name: String| Ok(EngineCommand::SelectEntity { name })
);

// ── Name + vec3 transform tools ──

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

// ── Hand-written entity tools ──

pub struct SpawnEntityTool;
impl crate::tools::McpTool for SpawnEntityTool {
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

pub struct PlaceEntityTool;
impl crate::tools::McpTool for PlaceEntityTool {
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
impl crate::tools::McpTool for DuplicateEntityTool {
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
