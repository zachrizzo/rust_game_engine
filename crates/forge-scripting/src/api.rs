//! Functions exposed to Rhai scripts.

use std::sync::{Arc, Mutex};

use rhai::Engine;

/// A deferred command produced by a script, to be applied to the World after script evaluation.
#[derive(Debug, Clone)]
pub enum ScriptCommand {
    SetTranslation {
        entity_id: i64,
        x: f64,
        y: f64,
        z: f64,
    },
    SetRotation {
        entity_id: i64,
        x: f64,
        y: f64,
        z: f64,
        w: f64,
    },
    ApplyImpulse {
        entity_id: i64,
        x: f64,
        y: f64,
        z: f64,
    },
    ApplyForce {
        entity_id: i64,
        x: f64,
        y: f64,
        z: f64,
    },
    SpawnEntity {
        name: String,
    },
    DespawnEntity {
        entity_id: i64,
    },
}

/// Shared command queue that scripts write to during evaluation.
/// The scripting system drains this after each script runs.
pub type CommandQueue = Arc<Mutex<Vec<ScriptCommand>>>;

/// Creates a new empty command queue.
pub fn new_command_queue() -> CommandQueue {
    Arc::new(Mutex::new(Vec::new()))
}

/// Registers all game API functions into the Rhai engine.
///
/// - `log(message)` writes to tracing immediately.
/// - `set_translation`, `set_rotation`, `apply_impulse`, `apply_force`,
///   `spawn_entity`, `despawn_entity` push deferred commands into the queue.
/// - `get_translation`, `get_rotation`, `is_key_pressed` return placeholder values
///   (real reads require world access which is not available inside Rhai closures).
pub fn register_api(engine: &mut Engine) {
    register_api_with_queue(engine, new_command_queue());
}

/// Registers the API with a specific command queue (used by the scripting system).
pub fn register_api_with_queue(engine: &mut Engine, queue: CommandQueue) {
    // log(message) — works immediately
    engine.register_fn("log", |message: &str| {
        tracing::info!(script_log = message, "Script log");
    });

    // get_translation(entity_id) -> [x, y, z]
    // Placeholder — real implementation needs world access per-call.
    engine.register_fn("get_translation", |entity_id: i64| -> rhai::Array {
        let _ = entity_id;
        vec![
            rhai::Dynamic::from_float(0.0),
            rhai::Dynamic::from_float(0.0),
            rhai::Dynamic::from_float(0.0),
        ]
    });

    // get_rotation(entity_id) -> [x, y, z, w]
    engine.register_fn("get_rotation", |entity_id: i64| -> rhai::Array {
        let _ = entity_id;
        vec![
            rhai::Dynamic::from_float(0.0),
            rhai::Dynamic::from_float(0.0),
            rhai::Dynamic::from_float(0.0),
            rhai::Dynamic::from_float(1.0),
        ]
    });

    // is_key_pressed(key_name) -> bool
    engine.register_fn("is_key_pressed", |key_name: &str| -> bool {
        let _ = key_name;
        false
    });

    // set_translation(entity_id, x, y, z) — deferred
    {
        let q = queue.clone();
        engine.register_fn(
            "set_translation",
            move |entity_id: i64, x: f64, y: f64, z: f64| {
                if let Ok(mut cmds) = q.lock() {
                    cmds.push(ScriptCommand::SetTranslation {
                        entity_id,
                        x,
                        y,
                        z,
                    });
                }
            },
        );
    }

    // set_rotation(entity_id, x, y, z, w) — deferred
    {
        let q = queue.clone();
        engine.register_fn(
            "set_rotation",
            move |entity_id: i64, x: f64, y: f64, z: f64, w: f64| {
                if let Ok(mut cmds) = q.lock() {
                    cmds.push(ScriptCommand::SetRotation {
                        entity_id,
                        x,
                        y,
                        z,
                        w,
                    });
                }
            },
        );
    }

    // apply_impulse(entity_id, x, y, z) — deferred
    {
        let q = queue.clone();
        engine.register_fn(
            "apply_impulse",
            move |entity_id: i64, x: f64, y: f64, z: f64| {
                if let Ok(mut cmds) = q.lock() {
                    cmds.push(ScriptCommand::ApplyImpulse {
                        entity_id,
                        x,
                        y,
                        z,
                    });
                }
            },
        );
    }

    // apply_force(entity_id, x, y, z) — deferred
    {
        let q = queue.clone();
        engine.register_fn(
            "apply_force",
            move |entity_id: i64, x: f64, y: f64, z: f64| {
                if let Ok(mut cmds) = q.lock() {
                    cmds.push(ScriptCommand::ApplyForce {
                        entity_id,
                        x,
                        y,
                        z,
                    });
                }
            },
        );
    }

    // spawn_entity(name) -> entity_id — deferred (returns -1, actual id resolved later)
    {
        let q = queue.clone();
        engine.register_fn("spawn_entity", move |name: &str| -> i64 {
            if let Ok(mut cmds) = q.lock() {
                cmds.push(ScriptCommand::SpawnEntity {
                    name: name.to_string(),
                });
            }
            -1 // placeholder — spawned entity ID will be available next frame
        });
    }

    // despawn_entity(entity_id) — deferred
    {
        let q = queue.clone();
        engine.register_fn("despawn_entity", move |entity_id: i64| {
            if let Ok(mut cmds) = q.lock() {
                cmds.push(ScriptCommand::DespawnEntity { entity_id });
            }
        });
    }
}
