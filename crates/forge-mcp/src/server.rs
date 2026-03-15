//! Forge MCP server — exposes engine tools via the Model Context Protocol.

use std::sync::Arc;

use rmcp::model::{ServerCapabilities, Implementation};
use rmcp::schemars::{self, JsonSchema};
use rmcp::{ServerHandler, tool, tool_router, tool_handler};

use crate::bridge::{EngineCommand, McpBridge};

// ── Tool parameter types ──

#[derive(Debug, serde::Deserialize, JsonSchema)]
pub struct PathParam {
    /// File path for the scene (relative to project root).
    pub path: String,
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
pub struct SpawnEntityParam {
    /// Name for the new entity.
    pub name: String,
    /// Optional parent entity name.
    pub parent: Option<String>,
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
pub struct EntityParam {
    /// Entity name.
    pub name: String,
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
pub struct ComponentParam {
    /// Entity name.
    pub entity: String,
    /// Component type name.
    pub component: String,
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
pub struct SetComponentParam {
    /// Entity name.
    pub entity: String,
    /// Component type name.
    pub component: String,
    /// Component data as JSON.
    pub data: serde_json::Value,
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
pub struct LogsParam {
    /// Number of recent log lines to retrieve.
    pub count: Option<usize>,
}

#[derive(Debug, serde::Deserialize, JsonSchema)]
pub struct RhaiScriptParam {
    /// Rhai script source code to execute.
    pub script: String,
}

// ── Forge MCP Server ──

/// The Forge Engine MCP server, holding a bridge to the running engine.
pub struct ForgeMcpServer {
    bridge: Arc<McpBridge>,
    tool_router: rmcp::handler::server::tool::ToolRouter<Self>,
}

impl ForgeMcpServer {
    pub fn new(bridge: Arc<McpBridge>) -> Self {
        Self {
            bridge,
            tool_router: Self::tool_router(),
        }
    }

    fn send_cmd(&self, cmd: EngineCommand) -> Result<String, String> {
        let timeout = std::time::Duration::from_secs(10);
        let resp = self.bridge.send_request_timeout(cmd, timeout);
        if resp.success {
            Ok(serde_json::to_string_pretty(&resp.data).unwrap_or_default())
        } else {
            Err(resp.error.unwrap_or_else(|| "Unknown error".to_string()))
        }
    }
}

#[tool_router]
impl ForgeMcpServer {
    /// Load a scene from a RON file into the engine.
    #[tool(name = "forge_load_scene")]
    fn load_scene(&self, rmcp::handler::server::wrapper::Parameters(p): rmcp::handler::server::wrapper::Parameters<PathParam>) -> Result<String, String> {
        self.send_cmd(EngineCommand::LoadScene { path: p.path })
    }

    /// Save the current scene to a RON file.
    #[tool(name = "forge_save_scene")]
    fn save_scene(&self, rmcp::handler::server::wrapper::Parameters(p): rmcp::handler::server::wrapper::Parameters<PathParam>) -> Result<String, String> {
        self.send_cmd(EngineCommand::SaveScene { path: p.path })
    }

    /// Get the scene tree showing all entities and their hierarchy.
    #[tool(name = "forge_get_scene_tree")]
    fn get_scene_tree(&self) -> Result<String, String> {
        self.send_cmd(EngineCommand::GetSceneTree)
    }

    /// Spawn a new entity in the scene.
    #[tool(name = "forge_spawn_entity")]
    fn spawn_entity(&self, rmcp::handler::server::wrapper::Parameters(p): rmcp::handler::server::wrapper::Parameters<SpawnEntityParam>) -> Result<String, String> {
        self.send_cmd(EngineCommand::SpawnEntity {
            name: p.name,
            parent: p.parent,
        })
    }

    /// Remove an entity from the scene.
    #[tool(name = "forge_despawn_entity")]
    fn despawn_entity(&self, rmcp::handler::server::wrapper::Parameters(p): rmcp::handler::server::wrapper::Parameters<EntityParam>) -> Result<String, String> {
        self.send_cmd(EngineCommand::DespawnEntity { name: p.name })
    }

    /// List all entities in the current scene.
    #[tool(name = "forge_list_entities")]
    fn list_entities(&self) -> Result<String, String> {
        self.send_cmd(EngineCommand::ListEntities)
    }

    /// Get a component's data from an entity.
    #[tool(name = "forge_get_component")]
    fn get_component(&self, rmcp::handler::server::wrapper::Parameters(p): rmcp::handler::server::wrapper::Parameters<ComponentParam>) -> Result<String, String> {
        self.send_cmd(EngineCommand::GetComponent {
            entity: p.entity,
            component: p.component,
        })
    }

    /// Set (overwrite) a component's data on an entity.
    #[tool(name = "forge_set_component")]
    fn set_component(&self, rmcp::handler::server::wrapper::Parameters(p): rmcp::handler::server::wrapper::Parameters<SetComponentParam>) -> Result<String, String> {
        self.send_cmd(EngineCommand::SetComponent {
            entity: p.entity,
            component: p.component,
            data: p.data,
        })
    }

    /// Add a new component to an entity.
    #[tool(name = "forge_add_component")]
    fn add_component(&self, rmcp::handler::server::wrapper::Parameters(p): rmcp::handler::server::wrapper::Parameters<SetComponentParam>) -> Result<String, String> {
        self.send_cmd(EngineCommand::AddComponent {
            entity: p.entity,
            component: p.component,
            data: p.data,
        })
    }

    /// Remove a component from an entity.
    #[tool(name = "forge_remove_component")]
    fn remove_component(&self, rmcp::handler::server::wrapper::Parameters(p): rmcp::handler::server::wrapper::Parameters<ComponentParam>) -> Result<String, String> {
        self.send_cmd(EngineCommand::RemoveComponent {
            entity: p.entity,
            component: p.component,
        })
    }

    /// List all available component types.
    #[tool(name = "forge_list_component_types")]
    fn list_component_types(&self) -> Result<String, String> {
        self.send_cmd(EngineCommand::ListComponentTypes)
    }

    /// List all loaded assets.
    #[tool(name = "forge_list_assets")]
    fn list_assets(&self) -> Result<String, String> {
        self.send_cmd(EngineCommand::ListAssets)
    }

    /// Start playing/running the game.
    #[tool(name = "forge_play")]
    fn play(&self) -> Result<String, String> {
        self.send_cmd(EngineCommand::Play)
    }

    /// Stop the running game.
    #[tool(name = "forge_stop")]
    fn stop(&self) -> Result<String, String> {
        self.send_cmd(EngineCommand::Stop)
    }

    /// Take a screenshot of the current view.
    #[tool(name = "forge_screenshot")]
    fn screenshot(&self) -> Result<String, String> {
        self.send_cmd(EngineCommand::Screenshot)
    }

    /// Get recent engine log entries.
    #[tool(name = "forge_get_logs")]
    fn get_logs(&self, rmcp::handler::server::wrapper::Parameters(p): rmcp::handler::server::wrapper::Parameters<LogsParam>) -> Result<String, String> {
        self.send_cmd(EngineCommand::GetLogs {
            count: p.count.unwrap_or(50),
        })
    }

    /// Get engine performance metrics (FPS, frame time, memory).
    #[tool(name = "forge_get_performance")]
    fn get_performance(&self) -> Result<String, String> {
        self.send_cmd(EngineCommand::GetPerformance)
    }

    /// Execute a Rhai script in the engine.
    #[tool(name = "forge_run_rhai")]
    fn run_rhai(&self, rmcp::handler::server::wrapper::Parameters(p): rmcp::handler::server::wrapper::Parameters<RhaiScriptParam>) -> Result<String, String> {
        self.send_cmd(EngineCommand::RunRhai { script: p.script })
    }

    /// Get any Rhai script compilation or runtime errors.
    #[tool(name = "forge_get_script_errors")]
    fn get_script_errors(&self) -> Result<String, String> {
        self.send_cmd(EngineCommand::GetScriptErrors)
    }
}

#[tool_handler]
impl ServerHandler for ForgeMcpServer {
    fn get_info(&self) -> rmcp::model::ServerInfo {
        rmcp::model::InitializeResult::new(
            ServerCapabilities::builder().enable_tools().build()
        )
        .with_server_info(Implementation::new(
            "forge-engine",
            env!("CARGO_PKG_VERSION"),
        ))
        .with_instructions("Forge Engine MCP server. Use the forge_* tools to interact with the running game engine — load scenes, spawn entities, modify components, run scripts, and more.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_server_info() {
        let (bridge, _engine) = crate::bridge::create_bridge();
        let server = ForgeMcpServer::new(Arc::new(bridge));
        let info = server.get_info();
        assert_eq!(info.server_info.name, "forge-engine");
        assert!(info.capabilities.tools.is_some());
    }
}
