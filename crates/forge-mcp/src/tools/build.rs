//! Cargo build / test / clippy MCP tools.
//!
//! These tools let an AI agent run cargo commands and get structured results,
//! closing the AI dev loop by allowing the agent to verify its own code
//! compiles and tests pass.

use crate::bridge::{BuildParams, ClippyParams, EngineCommand, TestParams};
use crate::tools::{McpTool, optional_bool, optional_str};

// ─────────────────────────────────────────────────────────────────────────────
// BuildTool
// ─────────────────────────────────────────────────────────────────────────────

pub struct BuildTool;

impl McpTool for BuildTool {
    fn name(&self) -> &str {
        "forge_build"
    }

    fn description(&self) -> &str {
        "Run `cargo build` on the current project (or a specific package) and \
         return structured warnings/errors. Useful for verifying that code \
         written by an AI agent actually compiles."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "package": {
                    "type": "string",
                    "description": "Optional: limit to a specific cargo package (--package flag)"
                },
                "release": {
                    "type": "boolean",
                    "description": "Optional: build in release mode (--release flag)"
                },
                "manifest_path": {
                    "type": "string",
                    "description": "Optional: path to Cargo.toml. Defaults to the cwd."
                }
            }
        })
    }

    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::Build(BuildParams {
            package: optional_str(&input, "package"),
            release: optional_bool(&input, "release").unwrap_or(false),
            manifest_path: optional_str(&input, "manifest_path"),
        }))
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// TestTool
// ─────────────────────────────────────────────────────────────────────────────

pub struct TestTool;

impl McpTool for TestTool {
    fn name(&self) -> &str {
        "forge_test"
    }

    fn description(&self) -> &str {
        "Run `cargo test` on the current project (or a specific package) and \
         return a structured summary of passed/failed/ignored counts plus a \
         list of failing test names."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "package": {
                    "type": "string",
                    "description": "Optional: limit to a specific cargo package (--package flag)"
                },
                "test_name": {
                    "type": "string",
                    "description": "Optional: run only tests matching this name substring"
                },
                "manifest_path": {
                    "type": "string",
                    "description": "Optional: path to Cargo.toml. Defaults to the cwd."
                }
            }
        })
    }

    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::Test(TestParams {
            package: optional_str(&input, "package"),
            test_name: optional_str(&input, "test_name"),
            manifest_path: optional_str(&input, "manifest_path"),
        }))
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// ClippyTool
// ─────────────────────────────────────────────────────────────────────────────

pub struct ClippyTool;

impl McpTool for ClippyTool {
    fn name(&self) -> &str {
        "forge_clippy"
    }

    fn description(&self) -> &str {
        "Run `cargo clippy -- -D warnings` on the current project (or a \
         specific package) and return structured lint diagnostics. Any \
         clippy warning causes ok=false."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "package": {
                    "type": "string",
                    "description": "Optional: limit to a specific cargo package (--package flag)"
                },
                "manifest_path": {
                    "type": "string",
                    "description": "Optional: path to Cargo.toml. Defaults to the cwd."
                }
            }
        })
    }

    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::Clippy(ClippyParams {
            package: optional_str(&input, "package"),
            manifest_path: optional_str(&input, "manifest_path"),
        }))
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Unit tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_tool_schema_type() {
        let schema = BuildTool.input_schema();
        assert_eq!(schema["type"], "object");
        assert!(schema.get("properties").is_some());
    }

    #[test]
    fn test_build_tool_no_params() {
        let cmd = BuildTool.build_command(serde_json::json!({})).unwrap();
        match cmd {
            EngineCommand::Build(p) => {
                assert!(p.package.is_none());
                assert!(!p.release);
                assert!(p.manifest_path.is_none());
            }
            _ => panic!("expected Build"),
        }
    }

    #[test]
    fn test_build_tool_with_params() {
        let cmd = BuildTool
            .build_command(serde_json::json!({
                "package": "forge-mcp",
                "release": true,
                "manifest_path": "/tmp/Cargo.toml"
            }))
            .unwrap();
        match cmd {
            EngineCommand::Build(p) => {
                assert_eq!(p.package.as_deref(), Some("forge-mcp"));
                assert!(p.release);
                assert_eq!(p.manifest_path.as_deref(), Some("/tmp/Cargo.toml"));
            }
            _ => panic!("expected Build"),
        }
    }

    #[test]
    fn test_test_tool_schema_type() {
        let schema = TestTool.input_schema();
        assert_eq!(schema["type"], "object");
        assert!(schema.get("properties").is_some());
    }

    #[test]
    fn test_test_tool_with_name() {
        let cmd = TestTool
            .build_command(serde_json::json!({ "test_name": "test_bridge_roundtrip" }))
            .unwrap();
        match cmd {
            EngineCommand::Test(p) => {
                assert_eq!(p.test_name.as_deref(), Some("test_bridge_roundtrip"));
                assert!(p.package.is_none());
            }
            _ => panic!("expected Test"),
        }
    }

    #[test]
    fn test_clippy_tool_schema_type() {
        let schema = ClippyTool.input_schema();
        assert_eq!(schema["type"], "object");
        assert!(schema.get("properties").is_some());
    }

    #[test]
    fn test_clippy_tool_with_package() {
        let cmd = ClippyTool
            .build_command(serde_json::json!({ "package": "forge-ecs" }))
            .unwrap();
        match cmd {
            EngineCommand::Clippy(p) => {
                assert_eq!(p.package.as_deref(), Some("forge-ecs"));
            }
            _ => panic!("expected Clippy"),
        }
    }
}
