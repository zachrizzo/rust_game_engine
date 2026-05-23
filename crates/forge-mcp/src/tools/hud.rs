//! MCP tool definition for `forge_set_hud`.
//!
//! Replaces the engine's `HudState` element list with the supplied elements.
//! Useful for AI-driven overlays, debug text, score readouts, etc.

use crate::bridge::EngineCommand;
use crate::tools::McpTool;

/// `forge_set_hud` — replace the HUD element list.
///
/// Input JSON:
/// ```json
/// {
///   "elements": [
///     { "kind": "text", "id": "score", "text": "Score: 42",
///       "x": 20, "y": 20, "size": 18, "color": [255,255,255,255] },
///     { "kind": "bar", "id": "health", "value": 75, "max": 100,
///       "x": 20, "y": 50, "width": 200, "height": 18,
///       "color": [255,0,0,255], "background": [64,0,0,255] },
///     { "kind": "image", "id": "logo", "asset": "textures/logo.png",
///       "x": 10, "y": 10, "width": 64, "height": 64 }
///   ]
/// }
/// ```
pub struct SetHudTool;

impl McpTool for SetHudTool {
    fn name(&self) -> &str {
        "forge_set_hud"
    }

    fn description(&self) -> &str {
        "Replace the in-game HUD element list. Supports text labels, progress \
         bars, and image elements. Useful for injecting debug overlays, score \
         readouts, or AI-driven status displays."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "elements": {
                    "type": "array",
                    "description": "Array of HUD elements to display. Each element must have a \
                                    'kind' field ('text', 'bar', or 'image') and the corresponding \
                                    fields for that kind.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "kind": {
                                "type": "string",
                                "enum": ["text", "bar", "image"],
                                "description": "Element type"
                            },
                            "id": { "type": "string", "description": "Unique element identifier" },
                            "text": { "type": "string", "description": "(text) Content to display" },
                            "x": { "type": "number", "description": "X position in logical pixels" },
                            "y": { "type": "number", "description": "Y position in logical pixels" },
                            "size": { "type": "number", "description": "(text) Font size in points" },
                            "color": {
                                "type": "array",
                                "items": { "type": "integer" },
                                "minItems": 4,
                                "maxItems": 4,
                                "description": "RGBA colour bytes [r, g, b, a]"
                            },
                            "value": { "type": "number", "description": "(bar) Current value" },
                            "max": { "type": "number", "description": "(bar) Maximum value" },
                            "width": { "type": "number", "description": "(bar/image) Width in logical pixels" },
                            "height": { "type": "number", "description": "(bar/image) Height in logical pixels" },
                            "background": {
                                "type": "array",
                                "items": { "type": "integer" },
                                "minItems": 4,
                                "maxItems": 4,
                                "description": "(bar) Background RGBA bytes"
                            },
                            "asset": { "type": "string", "description": "(image) Asset path" }
                        },
                        "required": ["kind", "id"]
                    }
                }
            },
            "required": ["elements"]
        })
    }

    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let elements = input
            .get("elements")
            .and_then(|v| v.as_array())
            .ok_or_else(|| "Missing required parameter: elements".to_string())?
            .clone();
        Ok(EngineCommand::SetHud { elements })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::EngineCommand;

    #[test]
    fn build_command_returns_set_hud() {
        let tool = SetHudTool;
        let input = serde_json::json!({
            "elements": [
                { "kind": "text", "id": "score", "text": "0", "x": 10.0, "y": 10.0, "size": 14.0 }
            ]
        });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::SetHud { elements } => {
                assert_eq!(elements.len(), 1);
                assert_eq!(elements[0]["id"], "score");
            }
            _ => panic!("Expected SetHud"),
        }
    }

    #[test]
    fn build_command_missing_elements_errors() {
        let tool = SetHudTool;
        let result = tool.build_command(serde_json::json!({}));
        assert!(result.is_err());
    }

    #[test]
    fn schema_is_valid_object() {
        let tool = SetHudTool;
        let schema = tool.input_schema();
        assert_eq!(schema["type"], "object");
        assert!(schema.get("properties").is_some());
    }
}
