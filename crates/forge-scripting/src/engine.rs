//! Rhai script engine setup.

use rhai::Engine;

use crate::api::{CommandQueue, SharedSnapshot};

/// The script engine resource — wraps a configured Rhai engine.
pub struct ScriptEngine {
    pub engine: Engine,
    /// Shared command queue for deferred script commands.
    pub command_queue: CommandQueue,
    /// Shared world snapshot for read-access from scripts.
    pub snapshot: SharedSnapshot,
}

impl ScriptEngine {
    /// Creates a new ScriptEngine with all game API functions registered.
    pub fn new() -> Self {
        let mut engine = Engine::new();
        let queue = crate::api::new_command_queue();
        let snapshot = crate::api::new_snapshot();

        // Limit script execution to prevent infinite loops.
        engine.set_max_operations(100_000);
        engine.set_max_call_levels(32);

        // Register game API functions with the shared command queue and snapshot.
        crate::api::register_api_with_queue(&mut engine, queue.clone(), snapshot.clone());

        Self {
            engine,
            command_queue: queue,
            snapshot,
        }
    }

    /// Compiles a Rhai script from source, returning the AST.
    pub fn compile(&self, source: &str) -> Result<rhai::AST, rhai::ParseError> {
        self.engine.compile(source)
    }

    /// Compiles a Rhai script from a file, returning the AST.
    pub fn compile_file(
        &self,
        path: &std::path::Path,
    ) -> Result<rhai::AST, Box<rhai::EvalAltResult>> {
        let source = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read script file {:?}: {}", path, e))?;
        self.engine.compile(&source).map_err(|e| {
            Box::new(rhai::EvalAltResult::ErrorParsing(
                e.err_type().clone(),
                e.position(),
            ))
        })
    }

    /// Evaluates a script with the given scope.
    pub fn eval_ast_with_scope(
        &self,
        scope: &mut rhai::Scope,
        ast: &rhai::AST,
    ) -> Result<rhai::Dynamic, Box<rhai::EvalAltResult>> {
        self.engine.eval_ast_with_scope(scope, ast)
    }

    /// Calls a function in a compiled AST.
    pub fn call_fn<T: Clone + Send + Sync + 'static>(
        &self,
        scope: &mut rhai::Scope,
        ast: &rhai::AST,
        name: &str,
        args: impl rhai::FuncArgs,
    ) -> Result<T, Box<rhai::EvalAltResult>> {
        self.engine.call_fn(scope, ast, name, args)
    }
}

impl Default for ScriptEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_engine_basic_eval() {
        let engine = ScriptEngine::new();
        let ast = engine.compile("40 + 2").unwrap();
        let mut scope = rhai::Scope::new();
        let result: i64 = engine.engine.eval_ast_with_scope(&mut scope, &ast).unwrap();
        assert_eq!(result, 42);
    }

    #[test]
    fn script_engine_compile_function() {
        let engine = ScriptEngine::new();
        let ast = engine
            .compile(
                r#"
                fn greet(name) {
                    "Hello, " + name + "!"
                }
            "#,
            )
            .unwrap();
        let mut scope = rhai::Scope::new();
        let result: String = engine
            .call_fn(&mut scope, &ast, "greet", ("World",))
            .unwrap();
        assert_eq!(result, "Hello, World!");
    }

    #[test]
    fn script_engine_log_function() {
        let engine = ScriptEngine::new();
        // log function should not panic.
        let ast = engine.compile(r#"log("test message")"#).unwrap();
        let mut scope = rhai::Scope::new();
        let _ = engine
            .engine
            .eval_ast_with_scope::<rhai::Dynamic>(&mut scope, &ast)
            .unwrap();
    }

    #[test]
    fn script_engine_api_stubs_callable() {
        let engine = ScriptEngine::new();
        // All API stubs should be callable without panicking.
        let ast = engine
            .compile(
                r#"
                let pos = get_translation(1);
                set_translation(1, 1.0, 2.0, 3.0);
                let rot = get_rotation(1);
                set_rotation(1, 0.0, 0.0, 0.0, 1.0);
                let pressed = is_key_pressed("space");
                apply_impulse(1, 0.0, 5.0, 0.0);
                apply_force(1, 1.0, 0.0, 0.0);
                let id = spawn_entity("test");
                despawn_entity(id);
                log("all stubs work");
            "#,
            )
            .unwrap();
        let mut scope = rhai::Scope::new();
        let _ = engine
            .engine
            .eval_ast_with_scope::<rhai::Dynamic>(&mut scope, &ast)
            .unwrap();
    }
}
