//! Functions exposed to Rhai scripts.

use std::sync::{Arc, Mutex};

use rustc_hash::{FxHashMap, FxHashSet};

use rhai::Engine;

/// A deferred command produced by a script, to be applied to the World after script evaluation.
#[derive(Debug, Clone)]
pub enum ScriptCommand {
    SetTranslation {
        /// Raw entity bits (index + generation) encoded in an i64.
        entity_id: i64,
        x: f64,
        y: f64,
        z: f64,
    },
    SetRotation {
        /// Raw entity bits (index + generation) encoded in an i64.
        entity_id: i64,
        x: f64,
        y: f64,
        z: f64,
        w: f64,
    },
    ApplyImpulse {
        /// Raw entity bits (index + generation) encoded in an i64.
        entity_id: i64,
        x: f64,
        y: f64,
        z: f64,
    },
    ApplyForce {
        /// Raw entity bits (index + generation) encoded in an i64.
        entity_id: i64,
        x: f64,
        y: f64,
        z: f64,
    },
    SpawnEntity {
        name: String,
    },
    DespawnEntity {
        /// Raw entity bits (index + generation) encoded in an i64.
        entity_id: i64,
    },
}

/// Pre-extracted snapshot of world state that Rhai scripts can read from.
/// Populated before script evaluation each frame so closures don't need world access.
#[derive(Default)]
pub struct ScriptWorldSnapshot {
    /// Entity translations: entity_id (as i64) -> (x, y, z).
    pub translations: FxHashMap<i64, (f64, f64, f64)>,
    /// Entity rotations: entity_id (as i64) -> (x, y, z, w) quaternion.
    pub rotations: FxHashMap<i64, (f64, f64, f64, f64)>,
    /// Set of key names (lowercase) that are currently pressed.
    pub pressed_keys: FxHashSet<String>,
}

/// Shared snapshot that is updated each frame before scripts run.
pub type SharedSnapshot = Arc<Mutex<ScriptWorldSnapshot>>;

/// Creates a new empty snapshot.
pub fn new_snapshot() -> SharedSnapshot {
    Arc::new(Mutex::new(ScriptWorldSnapshot::default()))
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
/// - `get_translation`, `get_rotation` read from the pre-extracted world snapshot.
/// - `is_key_pressed` reads from the pre-extracted input snapshot.
pub fn register_api(engine: &mut Engine) {
    register_api_with_queue(engine, new_command_queue(), new_snapshot());
}

/// Registers the API with a specific command queue and snapshot (used by the scripting system).
pub fn register_api_with_queue(engine: &mut Engine, queue: CommandQueue, snapshot: SharedSnapshot) {
    // log(message) — works immediately
    engine.register_fn("log", |message: &str| {
        tracing::info!(script_log = message, "Script log");
    });

    // get_translation(entity_id) -> [x, y, z]
    // Reads from pre-extracted world snapshot.
    {
        let snap = snapshot.clone();
        engine.register_fn("get_translation", move |entity_id: i64| -> rhai::Array {
            let guard = snap.lock().unwrap_or_else(|e| e.into_inner());
            let (x, y, z) = guard
                .translations
                .get(&entity_id)
                .copied()
                .unwrap_or((0.0, 0.0, 0.0));
            vec![
                rhai::Dynamic::from_float(x),
                rhai::Dynamic::from_float(y),
                rhai::Dynamic::from_float(z),
            ]
        });
    }

    // get_rotation(entity_id) -> [x, y, z, w]
    // Reads from pre-extracted world snapshot.
    {
        let snap = snapshot.clone();
        engine.register_fn("get_rotation", move |entity_id: i64| -> rhai::Array {
            let guard = snap.lock().unwrap_or_else(|e| e.into_inner());
            let (x, y, z, w) = guard
                .rotations
                .get(&entity_id)
                .copied()
                .unwrap_or((0.0, 0.0, 0.0, 1.0));
            vec![
                rhai::Dynamic::from_float(x),
                rhai::Dynamic::from_float(y),
                rhai::Dynamic::from_float(z),
                rhai::Dynamic::from_float(w),
            ]
        });
    }

    // is_key_pressed(key_name) -> bool
    // Reads from pre-extracted input snapshot.
    {
        let snap = snapshot.clone();
        engine.register_fn("is_key_pressed", move |key_name: &str| -> bool {
            let guard = snap.lock().unwrap_or_else(|e| e.into_inner());
            guard.pressed_keys.contains(&key_name.to_lowercase())
        });
    }

    // set_translation(entity_id, x, y, z) — deferred
    {
        let q = queue.clone();
        engine.register_fn(
            "set_translation",
            move |entity_id: i64, x: f64, y: f64, z: f64| {
                if let Ok(mut cmds) = q.lock() {
                    cmds.push(ScriptCommand::SetTranslation { entity_id, x, y, z });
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
                    cmds.push(ScriptCommand::ApplyImpulse { entity_id, x, y, z });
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
                    cmds.push(ScriptCommand::ApplyForce { entity_id, x, y, z });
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
