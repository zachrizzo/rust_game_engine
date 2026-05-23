//! Material management tools: create, edit, delete, list materials.

use crate::bridge::EngineCommand;
use crate::tools::{
    define_no_param_tool, define_single_str_tool, optional_bool, optional_f32, optional_f32_array3,
    optional_str, require_str,
};

define_no_param_tool!(
    GetMaterialsTool,
    "forge_get_materials",
    "List all voxel materials with full PBR properties (color, roughness, metallic, textures).",
    EngineCommand::GetMaterials
);

define_single_str_tool!(
    DeleteMaterialTool,
    "forge_delete_material",
    "Delete a voxel material by name.",
    "name",
    "Name of the material to delete",
    |name: String| Ok(EngineCommand::DeleteMaterial { name })
);

pub struct CreateMaterialTool;
impl crate::tools::McpTool for CreateMaterialTool {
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
impl crate::tools::McpTool for EditMaterialTool {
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
