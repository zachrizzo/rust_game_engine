//! Renderer settings tools: get and set renderer configuration.

use crate::bridge::EngineCommand;
use crate::tools::define_no_param_tool;

define_no_param_tool!(
    GetRendererSettingsTool,
    "forge_get_renderer_settings",
    "Get current renderer settings: shadow quality, post-processing config, meshing mode, etc.",
    EngineCommand::GetRendererSettings
);

pub struct SetRendererSettingsTool;
impl crate::tools::McpTool for SetRendererSettingsTool {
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
