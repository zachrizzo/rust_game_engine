//! Asset tools: list assets, take screenshots.

use crate::bridge::EngineCommand;
use crate::tools::optional_str;

/// MCP tool: `forge_screenshot`
///
/// Input schema:
/// ```json
/// { "width": 256, "height": 144, "path": "/tmp/frame.png" }
/// ```
/// All fields are optional.
///
/// - Default size: 256×144 thumbnail (~10 KB PNG).
/// - If `path` is omitted → returns `{ "png_base64": "...", "width": W, "height": H, "size_bytes": N }`.
/// - If `path` is given  → saves file and returns `{ "saved": path, "size_bytes": N }`.
pub struct ScreenshotTool;

impl crate::tools::McpTool for ScreenshotTool {
    fn name(&self) -> &str {
        "forge_screenshot"
    }

    fn description(&self) -> &str {
        "Capture a PNG screenshot of the current rendered frame. \
         Returns a base64-encoded thumbnail (default 256×144) or saves to a \
         file path when `path` is provided."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "width": {
                    "type": "integer",
                    "description": "Output image width in pixels (default: 256)",
                    "default": 256
                },
                "height": {
                    "type": "integer",
                    "description": "Output image height in pixels (default: 144)",
                    "default": 144
                },
                "path": {
                    "type": "string",
                    "description": "If provided, save the PNG to this file path and return saved metadata instead of base64 data"
                }
            }
        })
    }

    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let width = input
            .get("width")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32);
        let height = input
            .get("height")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32);
        let path = optional_str(&input, "path");
        Ok(EngineCommand::Screenshot {
            width,
            height,
            path,
        })
    }
}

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
