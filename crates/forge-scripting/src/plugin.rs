//! Scripting plugin for Forge Engine.

use forge_ecs::World;

use crate::engine::ScriptEngine;

/// Plugin that initializes the scripting engine and manages script execution.
pub struct ScriptingPlugin;

impl ScriptingPlugin {
    /// Initializes the scripting engine resource.
    pub fn build(&self, world: &mut World) {
        if !world.has_resource::<ScriptEngine>() {
            world.insert_resource(ScriptEngine::new());
        }
    }
}
