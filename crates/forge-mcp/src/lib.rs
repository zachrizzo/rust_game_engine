//! Forge Engine MCP server (AI-first interface).
//!
//! Provides an MCP (Model Context Protocol) server that exposes engine tools
//! for AI agents: scene management, entity manipulation, component editing,
//! asset listing, play/stop controls, scripting, and diagnostics.

pub mod bridge;
pub mod executor;
pub mod server;
pub mod tools;

pub use bridge::{EngineBridgeHandle, EngineCommand, EngineResponse, McpBridge, create_bridge};
pub use executor::{LogBuffer, execute_command};
pub use server::{ForgeServer, ServerInfo};
pub use tools::McpTool;
