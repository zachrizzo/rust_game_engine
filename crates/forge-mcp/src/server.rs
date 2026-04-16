//! Forge MCP server — exposes engine tools via structured tool definitions.
//!
//! This module provides the `ForgeServer` which manages all MCP tool definitions
//! and dispatches calls to the engine via the `McpBridge`.

use std::sync::Arc;

use crate::bridge::{EngineResponse, McpBridge};
use crate::tools::{self, McpTool};

/// The Forge Engine MCP server, holding tools and a bridge to the running engine.
pub struct ForgeServer {
    bridge: Arc<McpBridge>,
    tools: Vec<Box<dyn McpTool>>,
}

impl ForgeServer {
    pub fn new(bridge: Arc<McpBridge>) -> Self {
        Self {
            bridge,
            tools: tools::stable_tools(),
        }
    }

    pub fn new_with_all_tools(bridge: Arc<McpBridge>) -> Self {
        Self {
            bridge,
            tools: tools::all_tools(),
        }
    }

    /// Get server info.
    pub fn get_info(&self) -> ServerInfo {
        ServerInfo {
            name: "forge-engine".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            description: "Forge Engine MCP server. Use the forge_* tools to interact with the \
                running game engine — load scenes, inspect entities, edit common components, \
                control play state, and read diagnostics."
                .to_string(),
        }
    }

    /// List all tool names, descriptions, and schemas.
    pub fn list_tools_info(&self) -> Vec<serde_json::Value> {
        self.tools
            .iter()
            .map(|t| {
                serde_json::json!({
                    "name": t.name(),
                    "description": t.description(),
                    "inputSchema": t.input_schema(),
                })
            })
            .collect()
    }

    /// Dispatch a tool call by name with JSON input.
    pub fn call_tool_by_name(
        &self,
        name: &str,
        input: serde_json::Value,
    ) -> Result<EngineResponse, String> {
        let tool = self
            .tools
            .iter()
            .find(|t| t.name() == name)
            .ok_or_else(|| format!("Unknown tool: {}", name))?;
        let cmd = tool.build_command(input)?;
        Ok(self.bridge.send(cmd))
    }
}

/// Basic server info.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
    pub description: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::EngineCommand;

    #[test]
    fn test_server_info() {
        let (bridge, _engine) = crate::bridge::create_bridge();
        let server = ForgeServer::new(Arc::new(bridge));
        let info = server.get_info();
        assert_eq!(info.name, "forge-engine");
    }

    #[test]
    fn test_list_tools_info() {
        let (bridge, _engine) = crate::bridge::create_bridge();
        let server = ForgeServer::new(Arc::new(bridge));
        let tools = server.list_tools_info();
        assert!(tools.len() >= 12);
        for tool in &tools {
            assert!(tool.get("name").is_some());
            assert!(tool.get("description").is_some());
            assert!(tool.get("inputSchema").is_some());
        }
    }

    #[test]
    fn test_new_with_all_tools_exposes_more_than_stable_subset() {
        let (bridge, _engine) = crate::bridge::create_bridge();
        let stable = ForgeServer::new(Arc::new(bridge));
        let (bridge, _engine) = crate::bridge::create_bridge();
        let full = ForgeServer::new_with_all_tools(Arc::new(bridge));
        assert!(full.list_tools_info().len() > stable.list_tools_info().len());
    }

    #[test]
    fn test_call_tool_by_name() {
        let (bridge, engine) = crate::bridge::create_bridge();

        let handle = std::thread::spawn(move || {
            let (cmd, resp_tx) = engine.recv().unwrap();
            match cmd {
                EngineCommand::ListEntities => {
                    resp_tx
                        .send(EngineResponse::success(serde_json::json!(["A", "B"])))
                        .unwrap();
                }
                _ => panic!("Unexpected command"),
            }
        });

        let server = ForgeServer::new(Arc::new(bridge));
        let result = server.call_tool_by_name("forge_list_entities", serde_json::json!({}));
        assert!(result.is_ok());
        let resp = result.unwrap();
        assert!(resp.is_success());
        handle.join().unwrap();
    }

    #[test]
    fn test_call_unknown_tool() {
        let (bridge, _engine) = crate::bridge::create_bridge();
        let server = ForgeServer::new(Arc::new(bridge));
        let result = server.call_tool_by_name("nonexistent_tool", serde_json::json!({}));
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Unknown tool"));
    }
}
