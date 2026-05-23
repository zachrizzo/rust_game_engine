//! Asset tools: list assets, take screenshots.

use crate::bridge::EngineCommand;
use crate::tools::{define_single_str_tool, optional_str};

define_single_str_tool!(
    ScreenshotTool,
    "forge_screenshot",
    "Take a screenshot of the current view.",
    "output_path",
    "File path to save the screenshot",
    |output_path: String| Ok(EngineCommand::Screenshot { output_path })
);

pub struct ListAssetsTool;
impl crate::tools::McpTool for ListAssetsTool {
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
