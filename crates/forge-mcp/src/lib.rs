//! Forge Engine MCP server (AI-first interface).
//!
//! Provides an MCP (Model Context Protocol) server that exposes engine tools
//! for AI agents: scene management, entity manipulation, component editing,
//! asset listing, play/stop controls, scripting, and diagnostics.

pub mod bridge;
pub mod server;

pub use bridge::{
    create_bridge, EngineCommand, EngineBridgeHandle, EngineRequest, EngineResponse, McpBridge,
};
pub use server::ForgeMcpServer;
