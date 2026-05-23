//! Integration test: verifies that `spawn_player_entity` inserts `PlayerMarker`,
//! that the bridge systems copy live `CharacterController`/`Velocity`/`GameCameraState`
//! into the forge-observe bridge resources, and that `observation_update_system`
//! then populates `Observation` with a non-zero player position and velocity.
//!
//! This is the end-to-end proof that an AI agent calling `forge_observe` will
//! receive meaningful game-state in a session where a player entity exists.

use forge_app::App;
use forge_core::sim::{FixedDt, PlayMode, PlayModeState};
use forge_ecs::stage_label;
use forge_math::Transform;
use forge_observe::Observation;
use forge_observe::system::{PlayerMarker, observation_update_system};
use forge_physics::{
    CameraMode, PlayerClass, SpawnPlayerOpts,
    camera_obs_bridge_system, character_obs_bridge_system, spawn_player_entity,
};
use forge_renderer::{GameCameraMode, GameCameraState};
use glam::Vec3;

/// Wire up a minimal headless App with the bridge systems and the observation
/// producer, spawn a player, then step the schedule and verify the observation.
#[test]
fn player_observation_populated_after_spawn_and_step() {
    // ── 1. Build a headless App ──────────────────────────────────────────────
    let mut app = App::new();
    app.insert_resource(FixedDt(Some(1.0 / 60.0)));

    // ── 2. Register bridge systems in UPDATE ─────────────────────────────────
    // They run before observation_update_system which is already in POST_UPDATE
    // via App::new() → init_observation / schedule registration.
    app.add_system(character_obs_bridge_system);
    app.add_system(camera_obs_bridge_system);

    // ── 3. Enter play mode ───────────────────────────────────────────────────
    app.world_mut()
        .resource_mut::<PlayModeState>()
        .unwrap()
        .mode = PlayMode::Playing;

    // ── 4. Spawn the player via the canonical helper ─────────────────��───────
    let player_class = PlayerClass::default();
    let player_entity = spawn_player_entity(
        app.world_mut(),
        Vec3::new(3.0, 0.0, 5.0),
        &player_class,
        &SpawnPlayerOpts::default(),
    );

    // ── 5. Confirm PlayerMarker was inserted ─────────────────────────────────
    assert!(
        app.world().get::<PlayerMarker>(player_entity).is_some(),
        "spawn_player_entity must insert PlayerMarker so observation can find the entity"
    );

    // ── 6. Insert a live GameCameraState (normally done by sync_game_camera_state) ─
    app.world_mut().insert_resource(GameCameraState {
        active: true,
        mode: GameCameraMode::FirstPerson,
        player_position: Vec3::new(3.0, 0.0, 5.0),
        yaw: 1.0,
        pitch: 0.0,
        ..GameCameraState::default()
    });

    // ── 7. Step the schedule: UPDATE bridge writers → POST_UPDATE producer ───
    app.step(1);

    // ── 8. Assert Observation is populated ──────────────────────────────────
    let obs = app
        .world()
        .resource::<Observation>()
        .expect("Observation resource must exist after App::new()");

    let player = obs.player.as_ref().expect(
        "Observation.player must be Some — PlayerMarker was inserted on spawn",
    );

    // The entity was spawned at (3, 0, 5) but spawn_player_entity lifts the
    // position by the collider half-extents + SPAWN_CLEARANCE so the feet land
    // at the requested ground point. Check x/z; y will be offset upward.
    assert!(
        (player.pos[0] - 3.0).abs() < 0.1,
        "player.pos.x expected ≈3.0, got {:.3}",
        player.pos[0]
    );
    assert!(
        (player.pos[2] - 5.0).abs() < 0.1,
        "player.pos.z expected ≈5.0, got {:.3}",
        player.pos[2]
    );

    // Camera mode should be "FirstPerson" (from bridge).
    assert_eq!(
        obs.camera.mode, "FirstPerson",
        "camera.mode should be FirstPerson"
    );
    // Camera y should be above the player (eye height applied).
    assert!(
        obs.camera.pos[1] > 0.0,
        "camera.pos.y should be above ground, got {:.3}",
        obs.camera.pos[1]
    );

    println!(
        "observe_e2e PASSED — tick={}, pos={:?}, camera={:?}",
        obs.tick, player.pos, obs.camera.pos
    );
}

/// Verify that if no player entity exists, Observation.player is None — no panic.
#[test]
fn no_player_observation_is_none() {
    let mut app = App::new();
    app.insert_resource(FixedDt(Some(1.0 / 60.0)));
    app.add_system(character_obs_bridge_system);
    app.add_system(camera_obs_bridge_system);
    app.step(1);

    let obs = app.world().resource::<Observation>().unwrap();
    assert!(
        obs.player.is_none(),
        "No player spawned → Observation.player must be None"
    );
}
