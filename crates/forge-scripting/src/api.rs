//! Functions exposed to Rhai scripts.

use std::sync::{Arc, Mutex, MutexGuard};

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

// ---------------------------------------------------------------------------
// FIX #4: Generic poison-recovering mutex lock used by both api.rs and
// systems.rs, eliminating the duplicated `unwrap_or_else(|e| e.into_inner())`
// pattern.
// ---------------------------------------------------------------------------

/// Locks a mutex, recovering from poisoning.
///
/// This is the single source of truth for poison-recovering locks throughout
/// the scripting crate.
pub fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Pushes a command into a shared queue, recovering from mutex poisoning.
fn push_command(queue: &CommandQueue, cmd: ScriptCommand) {
    lock_or_recover(queue).push(cmd);
}

// ---------------------------------------------------------------------------
// FIX #2: Shared helpers for converting f64 tuples to Rhai arrays, removing
// the duplicated `rhai::Dynamic::from_float` construction in get_translation
// and get_rotation.
// ---------------------------------------------------------------------------

/// Converts three f64 values into a Rhai array of Dynamic floats.
fn floats_to_rhai_array_3(x: f64, y: f64, z: f64) -> rhai::Array {
    vec![
        rhai::Dynamic::from_float(x),
        rhai::Dynamic::from_float(y),
        rhai::Dynamic::from_float(z),
    ]
}

/// Converts four f64 values into a Rhai array of Dynamic floats.
fn floats_to_rhai_array_4(x: f64, y: f64, z: f64, w: f64) -> rhai::Array {
    vec![
        rhai::Dynamic::from_float(x),
        rhai::Dynamic::from_float(y),
        rhai::Dynamic::from_float(z),
        rhai::Dynamic::from_float(w),
    ]
}

// ---------------------------------------------------------------------------
// FIX #1: Macro for registering deferred entity+xyz commands. Eliminates the
// clone-queue + register_fn boilerplate repeated for set_translation,
// apply_impulse, and apply_force.
// ---------------------------------------------------------------------------

/// Registers a deferred command function that takes `(entity_id, x, y, z)`.
macro_rules! register_entity_xyz_command {
    ($engine:expr, $queue:expr, $fn_name:expr, $variant:ident) => {{
        let q = $queue.clone();
        $engine.register_fn(
            $fn_name,
            move |entity_id: i64, x: f64, y: f64, z: f64| {
                push_command(&q, ScriptCommand::$variant { entity_id, x, y, z });
            },
        );
    }};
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
    // log(message) -- works immediately
    engine.register_fn("log", |message: &str| {
        tracing::info!(script_log = message, "Script log");
    });

    // -----------------------------------------------------------------------
    // FIX #3: Snapshot-reading registrations use a shared closure pattern
    // instead of duplicating clone + lock_snapshot + lookup in each function.
    // -----------------------------------------------------------------------

    // get_translation(entity_id) -> [x, y, z]
    {
        let snap = snapshot.clone();
        engine.register_fn("get_translation", move |entity_id: i64| -> rhai::Array {
            let guard = lock_or_recover(&snap);
            let (x, y, z) = guard
                .translations
                .get(&entity_id)
                .copied()
                .unwrap_or((0.0, 0.0, 0.0));
            floats_to_rhai_array_3(x, y, z)
        });
    }

    // get_rotation(entity_id) -> [x, y, z, w]
    {
        let snap = snapshot.clone();
        engine.register_fn("get_rotation", move |entity_id: i64| -> rhai::Array {
            let guard = lock_or_recover(&snap);
            let (x, y, z, w) = guard
                .rotations
                .get(&entity_id)
                .copied()
                .unwrap_or((0.0, 0.0, 0.0, 1.0));
            floats_to_rhai_array_4(x, y, z, w)
        });
    }

    // is_key_pressed(key_name) -> bool
    {
        let snap = snapshot.clone();
        engine.register_fn("is_key_pressed", move |key_name: &str| -> bool {
            let guard = lock_or_recover(&snap);
            guard.pressed_keys.contains(&key_name.to_lowercase())
        });
    }

    // Deferred entity+xyz commands (FIX #1 applied via macro).
    register_entity_xyz_command!(engine, queue, "set_translation", SetTranslation);
    register_entity_xyz_command!(engine, queue, "apply_impulse", ApplyImpulse);
    register_entity_xyz_command!(engine, queue, "apply_force", ApplyForce);

    // set_rotation(entity_id, x, y, z, w) -- deferred (5 params, cannot use the xyz macro)
    {
        let q = queue.clone();
        engine.register_fn(
            "set_rotation",
            move |entity_id: i64, x: f64, y: f64, z: f64, w: f64| {
                push_command(
                    &q,
                    ScriptCommand::SetRotation {
                        entity_id,
                        x,
                        y,
                        z,
                        w,
                    },
                );
            },
        );
    }

    // spawn_entity(name) -> entity_id -- deferred (returns -1, actual id resolved later)
    {
        let q = queue.clone();
        engine.register_fn("spawn_entity", move |name: &str| -> i64 {
            push_command(
                &q,
                ScriptCommand::SpawnEntity {
                    name: name.to_string(),
                },
            );
            -1 // placeholder -- spawned entity ID will be available next frame
        });
    }

    // despawn_entity(entity_id) -- deferred
    {
        let q = queue.clone();
        engine.register_fn("despawn_entity", move |entity_id: i64| {
            push_command(&q, ScriptCommand::DespawnEntity { entity_id });
        });
    }
}
