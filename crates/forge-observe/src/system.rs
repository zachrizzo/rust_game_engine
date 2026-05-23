//! Observation producer system — populates `Observation` from the live ECS World.
//!
//! This module only imports `forge-math` (for `Transform`) and `forge-ecs` / `forge-core`
//! to avoid creating circular crate dependencies.  Higher-level state (camera mode,
//! velocity, grounded flag) is fed through lightweight "bridge resources" that
//! gameplay / physics crates write each frame:
//!
//! | Resource             | Written by                       | Status |
//! |----------------------|----------------------------------|--------|
//! | `PlayerVelocityObs`  | forge-physics character system   | TODO   |
//! | `CameraObsState`     | forge-renderer game-camera system| TODO   |
//!
//! What IS populated today:
//! - tick, sim_time, play_mode, time_scale (from forge-core resources)
//! - player.pos  — from a `Transform` on the entity with `PlayerMarker`
//! - player.name — from the `ObservedPlayerName` resource or "Player"
//! - player.vel  — from `PlayerVelocityObs` if present (else [0,0,0])
//! - player.yaw/pitch/grounded — from `PlayerCharacterObs` if present
//! - camera      — from `CameraObsState` if present (else default)
//! - recent_events — from `EventBuffer`
//! - flags       — from `Flags` resource
//!
//! # Quickstart
//!
//! ```rust,ignore
//! // In your App setup:
//! use forge_observe::system::{init_observation, observation_update_system, PlayerMarker};
//! use forge_ecs::stage_label;
//!
//! // 1. Tag the player entity
//! world.insert(player_entity, PlayerMarker);
//!
//! // 2. App::new() calls init_observation() automatically.
//! //    It also schedules observation_update_system in POST_UPDATE.
//! ```

use forge_core::{PlayMode, PlayModeState, SimulationTick, Time, TimeScale};
use forge_ecs::{Component, Entity, QueryState, World};
use forge_math::Transform;

use crate::events::EventBuffer;
use crate::snapshot::{CameraState, Flags, Observation, PlayerState};

// ── Marker components & bridge resources ──────────────────────────────────────

/// Attach to any entity to mark it as the observable player.
/// The observation system will read `Transform` from this entity.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerMarker;
impl Component for PlayerMarker {}

/// Optional: set this resource to name-match player entities as a fallback
/// when no `PlayerMarker` is present (e.g. look up by "Player" name from
/// EntityName component in forge-scene).  Defaults to "Player".
#[derive(Clone, Debug)]
pub struct ObservedPlayerName(pub String);

impl Default for ObservedPlayerName {
    fn default() -> Self {
        Self("Player".to_string())
    }
}

/// Bridge resource written by the physics / character-controller system.
/// This avoids a direct forge-observe → forge-physics dependency.
#[derive(Clone, Debug, Default)]
pub struct PlayerVelocityObs {
    pub linear: [f32; 3],
}

/// Bridge resource written by the character-controller system.
#[derive(Clone, Debug, Default)]
pub struct PlayerCharacterObs {
    pub yaw: f32,
    pub pitch: f32,
    pub grounded: bool,
    pub health: Option<f32>,
}

/// Bridge resource written by the game-camera system.
/// Avoids forge-observe → forge-renderer dependency.
#[derive(Clone, Debug, Default)]
pub struct CameraObsState {
    pub pos: [f32; 3],
    pub fwd: [f32; 3],
    pub mode: String, // "FirstPerson"|"ThirdPerson"|"TopDown"
}

// ── Lifecycle helpers ─────────────────────────────────────────────────────────

/// Insert default `Observation` and `PreviousObservation` resources.
/// Call once on App startup. (App::new() does this automatically.)
pub fn init_observation(world: &mut World) {
    world.insert_resource(Observation::default());
    world.insert_resource(PreviousObservation(Observation::default()));
}

/// Holds the observation from the previous frame for diff computation.
#[derive(Clone)]
pub struct PreviousObservation(pub Observation);

// ── Producer system ───────────────────────────────────────────────────────────

/// Populate `Observation` from current world state.
///
/// Scheduled in POST_UPDATE by `App::new()`.
pub fn observation_update_system(world: &mut World) {
    // ── Simulation tick + time ──
    let tick = world
        .resource::<SimulationTick>()
        .map(|t| t.0)
        .unwrap_or(0);

    let sim_time = world
        .resource::<Time>()
        .map(|t| t.elapsed_seconds() as f32)
        .unwrap_or(0.0);

    let play_mode = world
        .resource::<PlayModeState>()
        .map(|s| match s.mode {
            PlayMode::Editing => "Editing",
            PlayMode::Playing => "Playing",
            PlayMode::Paused => "Paused",
        })
        .unwrap_or("Editing")
        .to_string();

    let time_scale = world
        .resource::<TimeScale>()
        .map(|t| t.0)
        .unwrap_or(1.0);

    // ── Player state ──
    //
    // Priority 1: Any entity with `PlayerMarker` component.
    // Priority 2: (fallback) check not possible without forge-scene dep;
    //             leave player = None.
    //
    // Callers that use forge-scene should insert `PlayerMarker` on spawn.
    let player = {
        // Query for (Entity, &Transform) on PlayerMarker entities.
        let mut q = QueryState::<(Entity, &Transform)>::new(world);
        let mut marker_q = QueryState::<(Entity, &PlayerMarker)>::new(world);

        // Find any entity with PlayerMarker
        let player_entity: Option<Entity> = marker_q
            .collect(world)
            .into_iter()
            .next()
            .map(|(e, _)| e);

        player_entity.and_then(|entity| {
            let transform = q
                .collect(world)
                .into_iter()
                .find(|(e, _)| *e == entity)
                .map(|(_, t)| *t)?;

            let pos = [
                transform.translation.x,
                transform.translation.y,
                transform.translation.z,
            ];

            let vel = world
                .resource::<PlayerVelocityObs>()
                .map(|v| v.linear)
                .unwrap_or([0.0; 3]);

            let (yaw, pitch, grounded, health) = world
                .resource::<PlayerCharacterObs>()
                .map(|c| (c.yaw, c.pitch, c.grounded, c.health))
                .unwrap_or((0.0, 0.0, false, None));

            let name = world
                .resource::<ObservedPlayerName>()
                .map(|n| n.0.clone())
                .unwrap_or_else(|| "Player".to_string());

            Some(PlayerState {
                entity: entity.index(),
                name,
                pos,
                vel,
                yaw,
                pitch,
                grounded,
                health,
            })
        })
    };

    // ── Camera state ──
    let camera = world
        .resource::<CameraObsState>()
        .map(|c| CameraState {
            pos: c.pos,
            fwd: c.fwd,
            mode: c.mode.clone(),
        })
        .unwrap_or_default();

    // ── Flags ──
    let flags = world
        .resource::<Flags>()
        .cloned()
        .unwrap_or_default();

    // ── Event count ──
    let recent_events = world
        .resource::<EventBuffer>()
        .map(|b| b.len() as u32)
        .unwrap_or(0);

    // Snapshot current observation into PreviousObservation before overwriting.
    // Clone first to avoid simultaneous mutable + immutable borrow.
    let current_snapshot = world.resource::<Observation>().cloned();
    if let (Some(prev), Some(snap)) = (world.resource_mut::<PreviousObservation>(), current_snapshot) {
        prev.0 = snap;
    }

    // ── Write the new observation ──
    if let Some(obs) = world.resource_mut::<Observation>() {
        *obs = Observation {
            tick,
            sim_time,
            real_time: 0.0, // TODO: wall-clock time via a dedicated resource
            play_mode,
            time_scale,
            player,
            camera,
            selection: Vec::new(), // TODO: wire from McpSelection resource
            entities_visible: 0,   // TODO: count rendered entities
            recent_events,
            flags,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_ecs::World;
    use forge_math::Transform;

    fn make_world_with_marked_player(pos: [f32; 3]) -> World {
        let mut world = World::new();
        world.insert_resource(SimulationTick::default());
        world.insert_resource(PlayModeState::default());
        world.insert_resource(TimeScale::default());
        init_observation(&mut world);
        let player = world.spawn(PlayerMarker);
        world.insert(
            player,
            Transform::from_translation(glam::Vec3::new(pos[0], pos[1], pos[2])),
        );
        world
    }

    #[test]
    fn player_pos_flows_into_observation() {
        let mut world = make_world_with_marked_player([1.0, 2.0, 3.0]);
        observation_update_system(&mut world);
        let obs = world.resource::<Observation>().expect("Observation resource");
        let player = obs.player.as_ref().expect("player should be populated");
        assert_eq!(player.pos, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn observation_tick_matches_simulation_tick() {
        let mut world = make_world_with_marked_player([0.0; 3]);
        world.resource_mut::<SimulationTick>().unwrap().0 = 42;
        observation_update_system(&mut world);
        let obs = world.resource::<Observation>().unwrap();
        assert_eq!(obs.tick, 42);
    }

    #[test]
    fn no_player_marker_yields_none() {
        let mut world = World::new();
        world.insert_resource(SimulationTick::default());
        world.insert_resource(PlayModeState::default());
        world.insert_resource(TimeScale::default());
        init_observation(&mut world);
        observation_update_system(&mut world);
        let obs = world.resource::<Observation>().unwrap();
        assert!(obs.player.is_none());
    }

    #[test]
    fn previous_observation_updated_on_second_frame() {
        let mut world = make_world_with_marked_player([0.0, 0.0, 0.0]);
        observation_update_system(&mut world);
        // Move the player
        let player_entity = {
            let mut q = QueryState::<(Entity, &PlayerMarker)>::new(&world);
            q.collect(&world).into_iter().next().map(|(e, _)| e)
        };
        if let Some(entity) = player_entity {
            if let Some(t) = world.get_mut::<Transform>(entity) {
                t.translation = glam::Vec3::new(5.0, 0.0, 0.0);
            }
        }
        observation_update_system(&mut world);
        let prev = world.resource::<PreviousObservation>().unwrap().0.clone();
        let current = world.resource::<Observation>().unwrap().clone();
        let prev_pos = prev.player.as_ref().map(|p| p.pos).unwrap_or_default();
        let cur_pos = current.player.as_ref().map(|p| p.pos).unwrap_or_default();
        assert_eq!(prev_pos, [0.0, 0.0, 0.0]);
        assert_eq!(cur_pos, [5.0, 0.0, 0.0]);
    }

    #[test]
    fn velocity_from_bridge_resource() {
        let mut world = make_world_with_marked_player([0.0; 3]);
        world.insert_resource(PlayerVelocityObs { linear: [1.0, 2.0, 3.0] });
        observation_update_system(&mut world);
        let obs = world.resource::<Observation>().unwrap();
        let player = obs.player.as_ref().unwrap();
        assert_eq!(player.vel, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn play_mode_flows_into_observation() {
        let mut world = make_world_with_marked_player([0.0; 3]);
        world.resource_mut::<PlayModeState>().unwrap().mode = PlayMode::Playing;
        observation_update_system(&mut world);
        let obs = world.resource::<Observation>().unwrap();
        assert_eq!(obs.play_mode, "Playing");
    }
}
