//! Rhai script execution executor.

use forge_ecs::World;
use forge_scripting::ScriptEngine;

use crate::bridge::EngineResponse;

pub(super) fn execute_run_rhai(world: &mut World, code: &str) -> EngineResponse {
    if world.resource::<ScriptEngine>().is_none() {
        world.insert_resource(ScriptEngine::new());
    }

    let (result, commands) = {
        let engine = world
            .resource::<ScriptEngine>()
            .expect("ScriptEngine resource should exist");
        let ast = match engine.compile(code) {
            Ok(ast) => ast,
            Err(e) => return EngineResponse::error("SCRIPT_COMPILE_ERROR", e.to_string()),
        };

        let mut scope = rhai::Scope::new();
        let result = engine.eval_ast_with_scope(&mut scope, &ast);
        let commands = forge_scripting::systems::drain_script_commands(engine);
        (result, commands)
    };

    match result {
        Ok(result) => {
            forge_scripting::systems::apply_script_commands(world, &commands);
            EngineResponse::success(serde_json::json!({
                "result": format!("{:?}", result),
            }))
        }
        Err(e) => EngineResponse::error("SCRIPT_ERROR", e.to_string()),
    }
}
