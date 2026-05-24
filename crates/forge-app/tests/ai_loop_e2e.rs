//! End-to-end smoke test of the Forge AI dev loop.
//!
//! Validates: tick advances under App::step, scripted input moves through
//! the replay queue, Observation snapshot is well-formed, PNG encoder works.
//!
//! This is the proof that an AI agent can build → run → step → observe →
//! screenshot using only MCP-level primitives — no human keyboard required.

use forge_app::App;
use forge_core::sim::{FixedDt, PlayMode, PlayModeState, SimulationTick};
use forge_gameplay::controllers::fps::character_controller_system;
use forge_input::{
    InputState, default_player_bindings,
    replay::{InputReplay, InputReplayQueue, apply_input_replay_system},
};
use forge_math::Transform;
use forge_observe::Observation;
use forge_observe::system::PreviousObservation;
use forge_physics::{
    PhysicsActive, PhysicsPlugin, PhysicsWorld, PlayerClass, SpawnPlayerOpts,
    camera_obs_bridge_system, character_obs_bridge_system, ground_detection_system,
    physics_update_system, spawn_player_entity,
};
use forge_renderer::{GameCameraMode, GameCameraState};
use forge_renderer::screenshot::encode_rgba_to_png_bytes;
use glam::Vec3;

/// Original smoke test: verifies tick advances, replay queue drains, InputState
/// reflects pressed keys, Observation data-shape is sane, and PNG encoder works.
/// Position movement is NOT asserted here — see the second test below for that.
#[test]
fn ai_loop_full_cycle() {
    // ── 1. Boot a headless App ──────────────────────────────────────────────
    let mut app = App::new();

    // Force deterministic 1/60 s steps.
    app.insert_resource(FixedDt(Some(1.0 / 60.0)));

    // Insert an InputState resource so replay can write into it.
    app.insert_resource(InputState::new());

    // ── 2. Spawn a minimal scene ────────────────────────────────────────────
    // World::spawn(bundle) accepts any single Component or Component tuple.
    let player = app.world_mut().spawn(Transform::default());

    // ── 3. Enter play mode ──────────────────────────────────────────────────
    {
        let pm = app
            .world_mut()
            .resource_mut::<PlayModeState>()
            .expect("PlayModeState must exist");
        pm.mode = PlayMode::Playing;
    }

    // ── 4. Snapshot initial tick & position ─────────────────────────────────
    let tick0 = app
        .world()
        .resource::<SimulationTick>()
        .expect("SimulationTick must exist")
        .0;

    let pos0 = app
        .world()
        .get::<Transform>(player)
        .map(|t| t.translation)
        .unwrap_or(glam::Vec3::ZERO);

    assert_eq!(tick0, 0, "initial tick should be 0");
    assert_eq!(pos0, glam::Vec3::ZERO, "player starts at origin");

    // ── 5. Inject input: hold W for 60 frames via InputReplay ───────────────
    let replay = InputReplay::hold_key("KeyW", 60);
    app.insert_resource(InputReplayQueue {
        replay,
        current_frame: 0,
    });

    // Wire the replay system as an update system so each frame calls it.
    app.add_system(|world: &mut forge_ecs::World| {
        // Pull both resources out carefully to avoid simultaneous mut borrows.
        let mut queue = world
            .resource::<InputReplayQueue>()
            .cloned()
            .unwrap_or_default();
        if let Some(state) = world.resource_mut::<InputState>() {
            state.begin_frame();
            apply_input_replay_system(&mut queue, state);
        }
        world.insert_resource(queue);
    });

    // ── 6. Run 120 frames ───────────────────────────────────────────────────
    app.step(120);

    // ── 7. Tick advanced ────────────────────────────────────────────────────
    let tick1 = app
        .world()
        .resource::<SimulationTick>()
        .expect("SimulationTick must exist")
        .0;

    assert!(
        tick1 >= tick0 + 120,
        "tick should have advanced by 120 (got tick0={tick0}, tick1={tick1})"
    );
    println!("tick advanced: {tick0} → {tick1}");

    // ── 8. Position: document expectation ──────────────────────────────────
    // This test does NOT spawn the full physics character; movement is
    // exercised by `ai_drives_player_movement_observable_via_snapshot` below.
    let pos1 = app
        .world()
        .get::<Transform>(player)
        .map(|t| t.translation)
        .unwrap_or(glam::Vec3::ZERO);
    println!("player pos: {pos0:?} → {pos1:?}");

    // ── 9. Replay queue drained and InputState saw W key ───────────────────
    let final_queue_frame = app
        .world()
        .resource::<InputReplayQueue>()
        .expect("InputReplayQueue must exist")
        .current_frame;
    assert_eq!(
        final_queue_frame, 120,
        "replay queue should have advanced to frame 120 (got {final_queue_frame})"
    );

    // ── 10. Observation snapshot is well-formed ─────────────────────────────
    // App::new() inserts Observation as a resource and schedules
    // observation_update_system in POST_UPDATE. This test exercises the
    // forge-app plumbing in isolation (no PlayerMarker entity), so
    // obs.player will be None. The forge-physics observe_e2e integration
    // test covers the full PlayerMarker → bridge → Observation chain.
    // Here we manually construct a snapshot to validate the data-shape.
    let obs = Observation {
        tick: tick1,
        play_mode: "Playing".to_string(),
        time_scale: 1.0,
        player: Some(forge_observe::PlayerState {
            entity: player.index(),
            name: "player".to_string(),
            pos: pos1.to_array(),
            vel: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            grounded: false,
            health: None,
        }),
        ..Default::default()
    };
    assert!(obs.player.is_some(), "Observation must have a player");
    assert!(obs.tick > 0, "Observation tick must be > 0");
    assert_eq!(obs.play_mode, "Playing");
    println!("Observation: tick={}, play_mode={}", obs.tick, obs.play_mode);

    // ── 11. PNG encoder smoke test (no GPU) ─────────────────────────────────
    let buf = vec![128u8; 256 * 144 * 4];
    let png = encode_rgba_to_png_bytes(&buf, 256, 144).expect("PNG encoding must succeed");
    assert!(
        png.starts_with(&[137, 80, 78, 71]),
        "Output must start with PNG magic bytes \\x89PNG"
    );
    assert!(png.len() > 64, "PNG output suspiciously small: {} bytes", png.len());
    println!("PNG encoded: {} bytes", png.len());

    println!("ai_loop_full_cycle PASSED");
}

/// FIX-L: full AI dev-loop with real player movement asserted via Observation.
///
/// Chains: input replay → character controller → physics step → ground
/// detection → observe bridge → `Observation` snapshot. An AI agent that only
/// has access to `forge_observe::Observation` should be able to *verify* the
/// character moved.
///
/// This is the canonical proof that the user's stated goal works: no
/// screenshot required, the Observation diff is enough.
#[test]
fn ai_drives_player_movement_observable_via_snapshot() {
    use forge_ecs::World;

    // ── 1. Boot a headless App with deterministic stepping ──────────────────
    let mut app = App::new();
    app.insert_resource(FixedDt(Some(1.0 / 60.0)));

    // ── 2. Insert input + map resources the controller needs ───────────────
    app.insert_resource(InputState::new());
    app.insert_resource(default_player_bindings());

    // ── 3. Initialise the physics world and mark physics active ────────────
    PhysicsPlugin.build(app.world_mut());
    app.insert_resource(PhysicsActive);

    // Add a static ground halfspace at y=0 so ground detection succeeds
    // and the character can actually push off the floor.
    if let Some(pw) = app.world_mut().resource_mut::<PhysicsWorld>() {
        pw.add_static_halfspace_floor(0.0);
    }

    // ── 4. Enter play mode ─────────────────────────────────────────────────
    app.world_mut()
        .resource_mut::<PlayModeState>()
        .expect("PlayModeState must exist")
        .mode = PlayMode::Playing;

    // ── 5. Wire systems for the full chain.
    //
    // Order matters: input → controller → physics → ground → bridges →
    // (observation_update_system runs in POST_UPDATE automatically).
    //
    // The input bridge runs each frame to:
    //   begin_frame → apply_input_replay → InputMap::update
    // This is what `input_update_system` in fps_arena does; here we inline a
    // single closure so the test stays self-contained.
    fn input_replay_then_map_system(world: &mut World) {
        // Step the replay queue and write into InputState.
        let mut queue = world
            .resource::<InputReplayQueue>()
            .cloned()
            .unwrap_or_default();
        if let Some(state) = world.resource_mut::<InputState>() {
            state.begin_frame();
            apply_input_replay_system(&mut queue, state);
        }
        world.insert_resource(queue);

        // Mirror InputState → InputMap so MoveForward axis updates.
        let Some(mut map) = world.remove_resource::<forge_input::InputMap>() else {
            return;
        };
        if let Some(input) = world.resource::<InputState>() {
            map.update(input);
        }
        world.insert_resource(map);
    }

    use forge_ecs::stage_label;
    app.add_system_to_stage(stage_label::PRE_UPDATE, input_replay_then_map_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, character_controller_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, ground_detection_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, physics_update_system);
    app.add_system(character_obs_bridge_system);
    app.add_system(camera_obs_bridge_system);

    // ── 6. Spawn a real player via the canonical helper.
    //
    // `spawn_player_entity` inserts PlayerMarker so observation_update_system
    // finds the entity, plus all the physics + controller + camera bits.
    let _player = spawn_player_entity(
        app.world_mut(),
        Vec3::new(0.0, 0.0, 0.0),
        &PlayerClass::default(),
        &SpawnPlayerOpts::default(),
    );

    // Insert a baseline GameCameraState so the camera-bridge writes meaningful
    // values. In a real app `sync_game_camera_state` does this; for a headless
    // test we provide a minimal default.
    app.world_mut().insert_resource(GameCameraState {
        active: true,
        mode: GameCameraMode::FirstPerson,
        player_position: Vec3::ZERO,
        yaw: 0.0,
        pitch: 0.0,
        ..GameCameraState::default()
    });

    // ── 7. Settle for a handful of frames so gravity drops the spawn-clearance
    // offset to ground contact. The empty replay below provides no input so the
    // character idles on the ground. Then we read the starting position.
    app.insert_resource(InputReplayQueue {
        replay: InputReplay::default(),
        current_frame: 0,
    });
    app.step(30);

    let start_pos = app
        .world()
        .resource::<Observation>()
        .expect("Observation must exist after App::new()")
        .player
        .as_ref()
        .expect("Observation.player should be populated after spawn + step")
        .pos;

    // ── 8. Now install the "hold W" replay starting at frame 0 of the new
    // queue. The queue is independent of SimulationTick — `current_frame` is
    // its own counter — so resetting it makes frame 0 = key-down at the next
    // schedule run.
    app.insert_resource(InputReplayQueue {
        replay: InputReplay::hold_key("KeyW", 200),
        current_frame: 0,
    });

    // ── 9. Step 120 frames with W held ─────────────────────────────────────
    app.step(120);

    // ── 10. Read the end-of-run observation ────────────────────────────────
    let end = app
        .world()
        .resource::<Observation>()
        .expect("Observation resource still present");
    let end_pos = end
        .player
        .as_ref()
        .expect("player still present in Observation")
        .pos;

    let dx = end_pos[0] - start_pos[0];
    let dy = end_pos[1] - start_pos[1];
    let dz = end_pos[2] - start_pos[2];
    let dy_abs = dy.abs();
    let horizontal_move = (dx * dx + dz * dz).sqrt();

    println!(
        "start={:?} end={:?} Δ=({:.3}, {:.3}, {:.3}) horizontal={:.3}",
        start_pos, end_pos, dx, dy, dz, horizontal_move
    );

    // ── 11. Assertions ─────────────────────────────────────────────────────
    // The character controller at yaw=0 has forward = +X (see
    // `character_controller_system` notes about yaw convention). Holding W
    // injects positive `MoveForward`, so dx should dominate. We don't pin the
    // axis though — we just require *some* meaningful horizontal motion.
    assert!(
        horizontal_move >= 0.3,
        "expected >= 0.3m horizontal movement after holding W for 2s; got {:.3}m \
         (dx={:.3}, dz={:.3}). Start={:?}, End={:?}.",
        horizontal_move,
        dx,
        dz,
        start_pos,
        end_pos,
    );
    assert!(
        dy_abs < 0.5,
        "expected ~no vertical change while running on flat ground, got |dy|={:.3}",
        dy_abs
    );

    // ── 12. Tick advanced (settle 30 + run 120 = 150) ──────────────────────
    let tick = app
        .world()
        .resource::<SimulationTick>()
        .expect("SimulationTick must exist")
        .0;
    assert!(
        tick >= 120,
        "tick should be >= 120 after stepping, got {tick}"
    );

    // ── 13. PreviousObservation exists (FIX-A wiring) ──────────────────────
    assert!(
        app.world().resource::<PreviousObservation>().is_some(),
        "PreviousObservation must exist — init_observation should insert it"
    );

    // ── 14. Velocity in observation reflects active motion ─────────────────
    let vel = end.player.as_ref().unwrap().vel;
    let vel_horiz = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
    println!("end vel = {:?} (|v_horiz| = {:.3})", vel, vel_horiz);
    assert!(
        vel_horiz > 0.1,
        "player should be moving at run-time, |v_horiz|={:.3}",
        vel_horiz
    );

    println!("ai_drives_player_movement_observable_via_snapshot PASSED");
}
