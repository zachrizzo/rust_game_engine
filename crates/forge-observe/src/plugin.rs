//! `ForgeObservePlugin` — wires all observability resources into a World.
//!
//! Because `forge-observe` must not depend on `forge-app` (it is a transitive
//! dependency of forge-app), this plugin follows the same pattern used by
//! `forge-physics` and `forge-scripting`: it provides a `build(&self, world)`
//! method rather than implementing `forge_app::Plugin` directly.
//!
//! To wire system scheduling an app-level adapter is needed.  The free function
//! [`add_forge_observe_systems`] accepts a `forge_ecs::Schedule` so that game
//! code can call it without introducing a circular dependency here.
//!
//! # Typical usage
//!
//! **`forge_app::App::new()` already calls `build()` and
//! `add_forge_observe_systems()`** — games built on `App` get observability for
//! free and must NOT call either again (a second `add_forge_observe_systems`
//! schedules the snapshot system twice, which makes the observation diff
//! permanently empty). Just register additional component observers:
//!
//! ```rust,ignore
//! let reg = app.world_mut().resource_mut::<forge_observe::ObserveRegistry>().unwrap();
//! reg.register::<MyComponent>("MyComponent");
//! ```
//!
//! Manual wiring is only needed for hand-rolled `World`s without `App`:
//!
//! ```rust,ignore
//! ForgeObservePlugin.build(&mut world);
//! add_forge_observe_systems(&mut schedule);
//! ```

use forge_ecs::{stage_label, QueryState, Schedule, World};
use forge_math::Transform;
use glam::EulerRot;

use crate::events::EventBuffer;
use crate::registry::{
    world_observation_update_system, ObserveRegistry, PreviousWorldObservation, WorldObservation,
};
use crate::visual::ManifestRegistry;

/// Plugin that inserts all engine-wide observability resources.
///
/// **Inserts:**
/// - [`ObserveRegistry`] with `Transform` pre-registered (rich orientation shape).
/// - [`WorldObservation`] and [`PreviousWorldObservation`] defaults.
/// - [`ManifestRegistry`] (empty — games register their own builders).
/// - [`EventBuffer`] if one is not already present.
///
/// **Does NOT schedule systems** — call [`add_forge_observe_systems`] on the
/// `Schedule` (or wrap this in an `App`-level plugin adapter).
pub struct ForgeObservePlugin;

impl ForgeObservePlugin {
    /// Inserts all observability resources into `world`.
    ///
    /// Idempotent: existing resources are never overwritten, so a redundant
    /// `build()` (e.g. after `App::new()` already ran one) cannot wipe
    /// component observers or manifest builders registered by other plugins
    /// in between.
    pub fn build(&self, world: &mut World) {
        if !world.has_resource::<ObserveRegistry>() {
            // Pre-register Transform with a custom collector that emits a rich
            // orientation shape: pos, scale, rot_quat, euler_deg, forward.
            // Forward convention: quat * NEG_Z  (matches Transform::forward() in forge-math).
            let mut reg = ObserveRegistry::default();
            reg.register_with("Transform", |world: &World| {
                use forge_ecs::Entity;
                let mut q = QueryState::<(Entity, &Transform)>::new(world);
                q.collect(world)
                    .into_iter()
                    .map(|(entity, t)| {
                        // Euler: to_euler(YXZ) → (yaw, pitch, roll) radians.
                        let (yaw_rad, pitch_rad, roll_rad) = t.rotation.to_euler(EulerRot::YXZ);
                        let forward = t.forward(); // rotation * NEG_Z
                        let value = serde_json::json!({
                            "pos": [t.translation.x, t.translation.y, t.translation.z],
                            "scale": [t.scale.x, t.scale.y, t.scale.z],
                            "rot_quat": [t.rotation.x, t.rotation.y, t.rotation.z, t.rotation.w],
                            "euler_deg": {
                                "yaw":   yaw_rad.to_degrees(),
                                "pitch": pitch_rad.to_degrees(),
                                "roll":  roll_rad.to_degrees()
                            },
                            "forward": [forward.x, forward.y, forward.z]
                        });
                        (entity, value)
                    })
                    .collect()
            });
            world.insert_resource(reg);
        }

        if !world.has_resource::<WorldObservation>() {
            world.insert_resource(WorldObservation::default());
        }
        if !world.has_resource::<PreviousWorldObservation>() {
            world.insert_resource(PreviousWorldObservation::default());
        }
        if !world.has_resource::<ManifestRegistry>() {
            world.insert_resource(ManifestRegistry::default());
        }
        if !world.has_resource::<EventBuffer>() {
            world.insert_resource(EventBuffer::new());
        }
    }
}

/// Registers `world_observation_update_system` in the `POST_UPDATE` stage.
///
/// `forge_app::App::new()` already calls this — call it yourself only for
/// hand-rolled `World`/`Schedule` setups, and at most once: scheduling the
/// system twice snapshots the world twice per tick, so the previous/current
/// observations are always equal and the diff is permanently empty.
pub fn add_forge_observe_systems(schedule: &mut Schedule) {
    schedule.add_system_to_stage(stage_label::POST_UPDATE, world_observation_update_system);
}
