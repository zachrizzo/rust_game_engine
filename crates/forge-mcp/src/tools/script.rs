//! Scripting tools: execute Rhai code in the engine.

use crate::bridge::EngineCommand;
use crate::tools::define_single_str_tool;

define_single_str_tool!(
    RunRhaiTool,
    "forge_run_rhai",
    "Execute a Rhai script in the engine.",
    "code",
    "Rhai script source code to execute",
    |code: String| Ok(EngineCommand::RunRhai { code })
);
