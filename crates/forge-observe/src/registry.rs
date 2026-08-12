//! Generic component-state registry → `WorldObservation`.
//!
//! Allows any crate (without a dependency on forge-observe internals) to register
//! its `Component + Serialize` types for inclusion in per-frame world snapshots.
//! The registry is **additive** — registrations survive the full lifetime of the
//! world resource.
//!
//! # Usage
//! ```rust,ignore
//! // Inside a plugin or startup system:
//! use forge_observe::ObserveRegistry;
//! let reg = world.resource_mut::<ObserveRegistry>().unwrap();
//! reg.register::<MyComponent>("MyComponent");
//! ```

use std::collections::BTreeMap;

use forge_core::SimulationTick;
use forge_ecs::{Component, Entity, QueryState, World};
use serde::Serialize;
use serde_json::Value;

// ── Component collector ───────────────────────────────────────────────────────

/// A single registered component observer. Holds the component name and a
/// closure that queries the world for all entities bearing this component,
/// returning their indices and JSON-serialized component values.
pub struct ComponentObserver {
    /// Human-readable name used as the key in `WorldObservation::entities`.
    pub name: &'static str,
    /// Closure: queries the world and returns `(entity_index, json_value)` pairs.
    pub collect: Box<dyn Fn(&World) -> Vec<(Entity, Value)> + Send + Sync>,
}

// ── ObserveRegistry ───────────────────────────────────────────────────────────

/// Resource that holds per-component collectors used to build [`WorldObservation`].
///
/// Insert into the world (via [`ForgeObservePlugin`] or manually) then call
/// [`ObserveRegistry::register`] for each component type you want observed.
pub struct ObserveRegistry {
    pub(crate) observers: Vec<ComponentObserver>,
}

impl Default for ObserveRegistry {
    fn default() -> Self {
        Self {
            observers: Vec::new(),
        }
    }
}

impl ObserveRegistry {
    /// Registers a component type by its Rust type parameter.
    ///
    /// The collector will query `(Entity, &T)` each frame and serialize each
    /// component via `serde_json::to_value`. Serialization failures produce
    /// `Value::Null` for that entity.
    ///
    /// # Example
    /// ```rust,ignore
    /// reg.register::<Transform>("Transform");
    /// ```
    pub fn register<T: Component + Serialize>(&mut self, name: &'static str) {
        self.observers.push(ComponentObserver {
            name,
            collect: Box::new(|world: &World| {
                let mut q = QueryState::<(Entity, &T)>::new(world);
                q.collect(world)
                    .into_iter()
                    .map(|(entity, component)| {
                        let value = serde_json::to_value(component).unwrap_or(Value::Null);
                        (entity, value)
                    })
                    .collect()
            }),
        });
    }

    /// Registers a custom collector function for cases where `Serialize` is
    /// unavailable or a custom/curated JSON shape is desired.
    pub fn register_with(
        &mut self,
        name: &'static str,
        collect_fn: impl Fn(&World) -> Vec<(Entity, Value)> + Send + Sync + 'static,
    ) {
        self.observers.push(ComponentObserver {
            name,
            collect: Box::new(collect_fn),
        });
    }
}

// ── WorldObservation ──────────────────────────────────────────────────────────

/// A full per-tick snapshot of all registered components across all entities.
///
/// `entities` maps `entity_index → component_name → JSON value`.  Only entities
/// that appear in at least one registered collector are included.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct WorldObservation {
    /// The simulation tick at which this snapshot was captured.
    pub tick: u64,
    /// `entity_index → { component_name → JSON value }`
    pub entities: BTreeMap<u32, BTreeMap<String, Value>>,
}

/// Holds the `WorldObservation` from the previous frame for diff computation.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PreviousWorldObservation(pub WorldObservation);

/// Builds a [`WorldObservation`] by running every registered collector.
///
/// This reads (shared) the `ObserveRegistry` resource; callers must ensure the
/// registry is inserted before calling.  Missing registry is handled gracefully
/// (returns an empty observation at tick 0).
pub fn build_world_observation(world: &World) -> WorldObservation {
    let tick = world.resource::<SimulationTick>().map(|t| t.0).unwrap_or(0);

    let Some(registry) = world.resource::<ObserveRegistry>() else {
        return WorldObservation {
            tick,
            entities: BTreeMap::new(),
        };
    };

    let mut entities: BTreeMap<u32, BTreeMap<String, Value>> = BTreeMap::new();

    for observer in &registry.observers {
        let pairs = (observer.collect)(world);
        for (entity, value) in pairs {
            entities
                .entry(entity.index())
                .or_default()
                .insert(observer.name.to_string(), value);
        }
    }

    WorldObservation { tick, entities }
}

// ── System ────────────────────────────────────────────────────────────────────

/// POST_UPDATE system: snapshot the previous `WorldObservation` into
/// `PreviousWorldObservation`, then write the fresh `WorldObservation`.
///
/// Scheduled once by `add_forge_observe_systems` (which `forge_app::App::new`
/// already calls) — scheduling it a second time makes the diff always empty.
pub fn world_observation_update_system(world: &mut World) {
    // Build the fresh snapshot first so all borrows are released before we
    // mutably touch the stored resources.
    let fresh = build_world_observation(world);

    // Rotate WorldObservation → PreviousWorldObservation by moving it out —
    // this runs every frame, so a deep clone of the snapshot map would be
    // O(entities × components) heap churn for nothing.
    let old = world
        .resource_mut::<WorldObservation>()
        .map(|obs| std::mem::replace(&mut *obs, fresh));
    if let (Some(prev), Some(old)) = (world.resource_mut::<PreviousWorldObservation>(), old) {
        prev.0 = old;
    }
}

// ── Diff ──────────────────────────────────────────────────────────────────────

/// Token-efficient delta between two [`WorldObservation`] snapshots.
///
/// Only entities/components whose JSON changed are included. This is the
/// preferred channel for AI agents polling at high frequency.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct WorldObservationDiff {
    /// Tick of the `prev` snapshot.
    pub prior_tick: u64,
    /// Tick of the `cur` snapshot.
    pub tick: u64,
    /// Entities that appear in `cur` but not in `prev` (newly spawned / first observed).
    pub added: BTreeMap<u32, BTreeMap<String, Value>>,
    /// Entities present in both, with only the *changed* component keys.
    pub changed: BTreeMap<u32, BTreeMap<String, Value>>,
    /// Entity indices present in `prev` but absent in `cur` (despawned / no longer observed).
    pub removed_entities: Vec<u32>,
}

/// Computes the delta between two [`WorldObservation`] snapshots.
///
/// Only truly changed component values are included in `changed`. Structural
/// changes (added/removed entities) are reported separately.
pub fn diff_world(prev: &WorldObservation, cur: &WorldObservation) -> WorldObservationDiff {
    let mut added: BTreeMap<u32, BTreeMap<String, Value>> = BTreeMap::new();
    let mut changed: BTreeMap<u32, BTreeMap<String, Value>> = BTreeMap::new();
    let mut removed_entities: Vec<u32> = Vec::new();

    // Check all entities in the new snapshot.
    for (entity_idx, cur_components) in &cur.entities {
        match prev.entities.get(entity_idx) {
            None => {
                // Entity is new.
                added.insert(*entity_idx, cur_components.clone());
            }
            Some(prev_components) => {
                // Entity existed; find per-component changes.
                let mut component_changes: BTreeMap<String, Value> = BTreeMap::new();
                for (comp_name, cur_val) in cur_components {
                    let prev_val = prev_components.get(comp_name);
                    if prev_val != Some(cur_val) {
                        component_changes.insert(comp_name.clone(), cur_val.clone());
                    }
                }
                // Also detect components that were removed from an entity.
                for (comp_name, prev_val) in prev_components {
                    if !cur_components.contains_key(comp_name) {
                        component_changes.insert(comp_name.clone(), Value::Null);
                        let _ = prev_val; // suppress unused warning
                    }
                }
                if !component_changes.is_empty() {
                    changed.insert(*entity_idx, component_changes);
                }
            }
        }
    }

    // Check for entities that were removed entirely.
    for entity_idx in prev.entities.keys() {
        if !cur.entities.contains_key(entity_idx) {
            removed_entities.push(*entity_idx);
        }
    }

    WorldObservationDiff {
        prior_tick: prev.tick,
        tick: cur.tick,
        added,
        changed,
        removed_entities,
    }
}

// ── observe_dump ──────────────────────────────────────────────────────────────

/// Convert a [`crate::events::GameplayEvent`] to the flat `{tick, kind, data}`
/// JSON shape understood by AI agents.
fn event_to_json(ev: &crate::events::GameplayEvent) -> serde_json::Value {
    use crate::events::GameplayEvent;
    match ev {
        GameplayEvent::Collision { tick, a, b } =>
            serde_json::json!({ "tick": tick, "kind": "Collision", "data": { "a": a, "b": b } }),
        GameplayEvent::Damage { tick, target, amount, source } =>
            serde_json::json!({ "tick": tick, "kind": "Damage",
                "data": { "target": target, "amount": amount, "source": source } }),
        GameplayEvent::Death { tick, entity } =>
            serde_json::json!({ "tick": tick, "kind": "Death", "data": { "entity": entity } }),
        GameplayEvent::Spawn { tick, entity, archetype } =>
            serde_json::json!({ "tick": tick, "kind": "Spawn",
                "data": { "entity": entity, "archetype": archetype } }),
        GameplayEvent::Despawn { tick, entity } =>
            serde_json::json!({ "tick": tick, "kind": "Despawn", "data": { "entity": entity } }),
        GameplayEvent::Score { tick, value } =>
            serde_json::json!({ "tick": tick, "kind": "Score", "data": { "value": value } }),
        GameplayEvent::Win { tick } =>
            serde_json::json!({ "tick": tick, "kind": "Win", "data": {} }),
        GameplayEvent::Lose { tick } =>
            serde_json::json!({ "tick": tick, "kind": "Lose", "data": {} }),
        GameplayEvent::SceneLoad { tick, path } =>
            serde_json::json!({ "tick": tick, "kind": "SceneLoad", "data": { "path": path } }),
        GameplayEvent::AssetReload { tick, path } =>
            serde_json::json!({ "tick": tick, "kind": "AssetReload", "data": { "path": path } }),
        GameplayEvent::Detail { tick, kind, data } =>
            serde_json::json!({ "tick": tick, "kind": kind, "data": data }),
    }
}

/// Bundle the full agent-readable picture of the world into a single JSON object.
///
/// Shape:
/// ```json
/// {
///   "tick": N,
///   "world": { /* WorldObservation — all entities + components including oriented Transform */ },
///   "diff":  { /* WorldObservationDiff vs PreviousWorldObservation */ },
///   "events": [ { "tick": N, "kind": "...", "data": {...} }, ... ],
///   "manifests": [ { "entity": N, "label": "...", "parts": [...], ... }, ... ]
/// }
/// ```
///
/// Builds the world snapshot **fresh** (via `build_world_observation`) so it
/// works regardless of whether `add_forge_observe_systems` is scheduled.
///
/// Returns all buffered events; agents polling repeatedly should prefer
/// [`observe_dump_since`] to receive only events newer than their last-seen
/// tick.
pub fn observe_dump(world: &World) -> serde_json::Value {
    observe_dump_since(world, 0)
}

/// Same as [`observe_dump`], but only includes events with `tick > since_tick`
/// so high-frequency pollers are not re-sent the entire ring buffer each call.
pub fn observe_dump_since(world: &World, since_tick: u64) -> serde_json::Value {
    // Build current snapshot fresh.
    let cur = build_world_observation(world);
    let tick = cur.tick;

    // Diff against PreviousWorldObservation (or a default empty snapshot).
    let prev = world
        .resource::<PreviousWorldObservation>()
        .map(|p| p.0.clone())
        .unwrap_or_default();
    let diff = diff_world(&prev, &cur);

    let events: Vec<serde_json::Value> = world
        .resource::<crate::events::EventBuffer>()
        .map(|buf| {
            buf.since_tick(since_tick)
                .iter()
                .map(event_to_json)
                .collect()
        })
        .unwrap_or_default();

    // Visual manifests from ManifestRegistry.
    let manifests: Vec<serde_json::Value> = world
        .resource::<crate::visual::ManifestRegistry>()
        .map(|reg| {
            reg.build_all(world)
                .iter()
                .map(|m| serde_json::to_value(m).unwrap_or(serde_json::Value::Null))
                .collect()
        })
        .unwrap_or_default();

    serde_json::json!({
        "tick": tick,
        "world": serde_json::to_value(&cur).unwrap_or(serde_json::Value::Null),
        "diff": serde_json::to_value(&diff).unwrap_or(serde_json::Value::Null),
        "events": events,
        "manifests": manifests
    })
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::SimulationTick;
    use forge_ecs::World;
    use forge_math::Transform;
    use glam::Vec3;
    use serde::{Deserialize, Serialize};

    #[test]
    fn world_observation_is_json_serializable() {
        let mut obs = WorldObservation::default();
        obs.tick = 42;
        let mut comp = BTreeMap::new();
        comp.insert("health".to_string(), serde_json::json!(100.0));
        obs.entities.insert(1, comp);

        let v = serde_json::to_value(&obs).expect("WorldObservation must serialize");
        assert_eq!(v["tick"].as_u64().unwrap(), 42);
        assert!(v["entities"]["1"]["health"].as_f64().is_some());
    }

    #[test]
    fn world_observation_diff_is_json_serializable() {
        let diff = WorldObservationDiff {
            prior_tick: 5,
            tick: 10,
            added: BTreeMap::new(),
            changed: BTreeMap::new(),
            removed_entities: vec![7],
        };
        let v = serde_json::to_value(&diff).expect("WorldObservationDiff must serialize");
        assert_eq!(v["prior_tick"].as_u64().unwrap(), 5);
        assert_eq!(v["tick"].as_u64().unwrap(), 10);
        assert!(v["removed_entities"][0].as_u64().is_some());
    }

    /// Minimal component for testing registry registration.
    #[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
    struct Pos {
        x: f32,
        y: f32,
        z: f32,
    }
    impl forge_ecs::Component for Pos {}

    fn make_test_world() -> World {
        let mut world = World::new();
        world.insert_resource(SimulationTick(1));
        world.insert_resource(WorldObservation::default());
        world.insert_resource(PreviousWorldObservation::default());

        let mut reg = ObserveRegistry::default();
        reg.register::<Pos>("Pos");
        world.insert_resource(reg);
        world
    }

    #[test]
    fn register_and_build_includes_both_entities() {
        let mut world = make_test_world();

        let e1 = world.spawn(Pos {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        });
        let e2 = world.spawn(Pos {
            x: 4.0,
            y: 5.0,
            z: 6.0,
        });

        let snap = build_world_observation(&world);

        assert_eq!(snap.tick, 1);
        assert!(
            snap.entities.contains_key(&e1.index()),
            "entity 1 should appear"
        );
        assert!(
            snap.entities.contains_key(&e2.index()),
            "entity 2 should appear"
        );

        let e1_pos = &snap.entities[&e1.index()]["Pos"];
        assert_eq!(e1_pos["x"].as_f64().unwrap(), 1.0);
        let e2_pos = &snap.entities[&e2.index()]["Pos"];
        assert_eq!(e2_pos["x"].as_f64().unwrap(), 4.0);
    }

    #[test]
    fn diff_only_shows_changed_entity() {
        let mut world = make_test_world();

        let e1 = world.spawn(Pos {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        });
        let e2 = world.spawn(Pos {
            x: 2.0,
            y: 0.0,
            z: 0.0,
        });

        let snap1 = build_world_observation(&world);

        // Move only entity 1.
        if let Some(pos) = world.get_mut::<Pos>(e1) {
            pos.x = 99.0;
        }

        let snap2 = build_world_observation(&world);
        let diff = diff_world(&snap1, &snap2);

        // Only e1 should appear in changed.
        assert!(
            diff.changed.contains_key(&e1.index()),
            "e1 should be in changed"
        );
        assert!(
            !diff.changed.contains_key(&e2.index()),
            "e2 should NOT be in changed"
        );
        assert!(diff.added.is_empty());
        assert!(diff.removed_entities.is_empty());
    }

    #[test]
    fn diff_detects_added_and_removed_entities() {
        let mut world = make_test_world();

        let e1 = world.spawn(Pos {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        });
        let snap1 = build_world_observation(&world);

        // Spawn a second entity.
        let e2 = world.spawn(Pos {
            x: 2.0,
            y: 0.0,
            z: 0.0,
        });
        let snap2 = build_world_observation(&world);
        let diff = diff_world(&snap1, &snap2);

        assert!(diff.added.contains_key(&e2.index()), "e2 should be added");
        assert!(diff.changed.is_empty() || !diff.changed.contains_key(&e1.index()));
        assert!(diff.removed_entities.is_empty());

        // Now despawn e1.
        world.despawn(e1);
        let snap3 = build_world_observation(&world);
        let diff2 = diff_world(&snap2, &snap3);

        assert!(
            diff2.removed_entities.contains(&e1.index()),
            "e1 should be removed"
        );
    }

    #[test]
    fn world_observation_update_system_works() {
        let mut world = make_test_world();

        world.resource_mut::<SimulationTick>().unwrap().0 = 10;
        let _e = world.spawn(Pos {
            x: 5.0,
            y: 0.0,
            z: 0.0,
        });

        world_observation_update_system(&mut world);

        let snap = world.resource::<WorldObservation>().unwrap();
        assert_eq!(snap.tick, 10);
        assert!(!snap.entities.is_empty());
    }

    #[test]
    fn register_transform_works() {
        let mut world = World::new();
        world.insert_resource(SimulationTick(1));
        world.insert_resource(WorldObservation::default());
        world.insert_resource(PreviousWorldObservation::default());

        let mut reg = ObserveRegistry::default();
        reg.register::<Transform>("Transform");
        world.insert_resource(reg);

        let e = world.spawn(Transform::from_translation(Vec3::new(1.0, 2.0, 3.0)));
        let snap = build_world_observation(&world);

        assert!(snap.entities.contains_key(&e.index()));
        let t = &snap.entities[&e.index()]["Transform"];
        assert!(t.get("translation").is_some());
    }

    /// Verify that the ForgeObservePlugin custom Transform collector emits
    /// `euler_deg` and `forward` with expected values for a 90° Y-rotation.
    ///
    /// Quat::from_rotation_y(90°) → forward ≈ (-1, 0, 0), yaw ≈ +90°.
    #[test]
    fn plugin_transform_observer_emits_euler_and_forward() {
        use crate::plugin::ForgeObservePlugin;
        use glam::Quat;

        let mut world = World::new();
        world.insert_resource(SimulationTick(1));
        world.insert_resource(WorldObservation::default());
        world.insert_resource(PreviousWorldObservation::default());
        ForgeObservePlugin.build(&mut world);

        let rot = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2); // 90°
        let t = Transform {
            translation: Vec3::new(1.0, 2.0, 3.0),
            rotation: rot,
            scale: Vec3::ONE,
        };
        let e = world.spawn(t);
        let snap = build_world_observation(&world);

        assert!(snap.entities.contains_key(&e.index()), "entity must appear in snapshot");
        let tv = &snap.entities[&e.index()]["Transform"];

        // pos
        assert!((tv["pos"][0].as_f64().unwrap() - 1.0).abs() < 1e-3, "pos.x");
        assert!((tv["pos"][1].as_f64().unwrap() - 2.0).abs() < 1e-3, "pos.y");
        assert!((tv["pos"][2].as_f64().unwrap() - 3.0).abs() < 1e-3, "pos.z");

        // euler_deg: yaw ≈ ±90, pitch ≈ 0, roll ≈ 0
        let yaw = tv["euler_deg"]["yaw"].as_f64().unwrap() as f32;
        assert!(
            (yaw.abs() - 90.0).abs() < 1.0,
            "yaw should be ≈ ±90°, got {yaw}"
        );
        let pitch = tv["euler_deg"]["pitch"].as_f64().unwrap() as f32;
        assert!(pitch.abs() < 1.0, "pitch should be ≈ 0°, got {pitch}");

        // forward: rotation * NEG_Z ≈ (-1, 0, 0)  (or (+1,0,0) at -90°)
        let fx = tv["forward"][0].as_f64().unwrap() as f32;
        let fz = tv["forward"][2].as_f64().unwrap() as f32;
        assert!(
            fx.abs() > 0.99,
            "forward.x should be ≈ ±1 for a pure Y rotation, got {fx}"
        );
        assert!(
            fz.abs() < 0.01,
            "forward.z should be ≈ 0 for a pure Y rotation, got {fz}"
        );
    }

    /// Verify that `observe_dump` returns an object containing `world`, `diff`,
    /// `events`, and `manifests` top-level keys.
    #[test]
    fn observe_dump_has_required_keys() {
        use crate::plugin::ForgeObservePlugin;
        use crate::visual::ManifestRegistry;
        use crate::events::EventBuffer;

        let mut world = World::new();
        world.insert_resource(SimulationTick(5));
        world.insert_resource(WorldObservation::default());
        world.insert_resource(PreviousWorldObservation::default());
        world.insert_resource(ManifestRegistry::default());
        world.insert_resource(EventBuffer::new());
        ForgeObservePlugin.build(&mut world);

        let _ = world.spawn(Transform::from_translation(Vec3::new(1.0, 2.0, 3.0)));

        let dump = observe_dump(&world);
        assert!(dump.get("tick").is_some(), "missing 'tick'");
        assert!(dump.get("world").is_some(), "missing 'world'");
        assert!(dump.get("diff").is_some(), "missing 'diff'");
        assert!(dump.get("events").is_some(), "missing 'events'");
        assert!(dump.get("manifests").is_some(), "missing 'manifests'");

        // world must have entities
        let world_obj = &dump["world"];
        assert!(world_obj.get("entities").is_some(), "world.entities missing");
        assert_eq!(dump["tick"].as_u64().unwrap(), 5);
    }
}
