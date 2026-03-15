//! Script components for the ECS.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

/// A script component that references a Rhai script file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Script {
    /// Path to the .rhai script file.
    pub path: String,
}

impl Component for Script {}

/// Runtime state for a compiled script. Not serialized.
pub struct ScriptState {
    /// The compiled Rhai AST.
    pub ast: Option<rhai::AST>,
    /// The Rhai scope for this script instance.
    pub scope: rhai::Scope<'static>,
    /// Whether the script's `init()` function has been called.
    pub initialized: bool,
}

impl ScriptState {
    pub fn new() -> Self {
        Self {
            ast: None,
            scope: rhai::Scope::new(),
            initialized: false,
        }
    }
}

impl Default for ScriptState {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for ScriptState {}
