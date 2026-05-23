//! Forge Engine — Third-Person Demo
//!
//! Controls
//! ─────────
//!   W/A/S/D          Move (camera-relative)
//!   Right-mouse drag Orbit camera
//!   Scroll wheel     Zoom
//!   Space            Jump
//!   Escape           Quit

use forge_app::{App, AppExit};
use forge_audio::AudioPlugin;
use forge_ecs::{QueryState, World, stage_label};
use forge_input::{InputMap, InputState, KeyCode};
use forge_math::Transform;
use forge_gameplay::controllers::tps::{
    ThirdPersonController, TpsCameraOrbit, third_person_movement_system, tps_orbit_input_system,
};
use forge_physics::{
    Collider, ColliderShape, PhysicsActive, PhysicsPlugin, RigidBody, RigidBodyType,
    camera_obs_bridge_system,
};
use forge_renderer::{
    AmbientLight, Camera, DirectionalLight, GameCameraMode, GameCameraState, MeshRenderer,
    Projection, RenderPlugin, game_camera_system,
};
use forge_window::{WindowDescriptor, WindowMode, WinitRunner};
use glam::{Quat, Vec3};
use tracing::info;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter("forge=info,wgpu=warn,naga=warn")
        .init();

    info!("╔══════════════════════════════════════╗");
    info!("║   Forge Engine — TPS Demo             ║");
    info!("║   W/A/S/D: move  RMB+drag: orbit      ║");
    info!("║   Scroll: zoom   Space: jump  Esc: quit║");
    info!("╚══════════════════════════════════════╝");

    let mut app = App::new();

    // ── Window ──────────────────────────────────────────────────────────────
    app.insert_resource(WindowDescriptor {
        title: "Forge Engine — TPS Demo".to_string(),
        width: 1280,
        height: 720,
        resizable: true,
        decorations: true,
        cursor_visible: true,
        mode: WindowMode::Windowed,
        present_mode: forge_window::PresentMode::Fifo,
    });

    // ── Input ────────────────────────────────────────────────────────────────
    app.insert_resource(InputState::new());
    app.insert_resource(tps_input_map());

    // ── TPS camera orbit resource ─────────────────────────────────────────────
    app.insert_resource(TpsCameraOrbit::default());

    // ── Physics ──────────────────────────────────────────────────────────────
    {
        let physics_plugin = PhysicsPlugin;
        physics_plugin.build(app.world_mut());
    }
    app.insert_resource(PhysicsActive);

    // ── Camera state ─────────────────────────────────────────────────────────
    app.insert_resource(GameCameraState {
        active: true,
        mode: GameCameraMode::ThirdPerson,
        ..GameCameraState::default()
    });

    // ── Rendering ────────────────────────────────────────────────────────────
    app.add_plugin(RenderPlugin);

    // ── Audio ────────────────────────────────────────────────────────────────
    app.add_plugin(AudioPlugin);

    // ── Systems ──────────────────────────────────────────────────────────────
    // PRE_UPDATE: input processing
    app.add_system_to_stage(stage_label::PRE_UPDATE, input_update_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, tps_orbit_input_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, third_person_movement_system);

    // UPDATE: sync camera state for renderer, run renderer camera, exit
    app.add_system(sync_tps_camera_state);
    app.add_system(game_camera_system);
    // Bridge camera state into forge-observe so observation_update_system
    // (POST_UPDATE) can report live camera data to AI agents.
    app.add_system(camera_obs_bridge_system);
    app.add_system(exit_on_escape);

    // ── Startup ──────────────────────────────────────────────────────────────
    app.add_startup_system(setup_world);

    // ── Run ──────────────────────────────────────────────────────────────────
    app.run_with(WinitRunner);
}

// ── Input map ────────────────────────────────────────────────────────────────

fn tps_input_map() -> InputMap {
    use forge_input::ActionBinding;
    let mut map = InputMap::new();

    // Axes — each key contributes ±1 to the axis value.
    map.bind_key_axis("tps.move_forward", KeyCode::S, KeyCode::W); // S=−1 W=+1
    map.bind_key_axis("tps.move_back",    KeyCode::W, KeyCode::S); // W=−1 S=+1 (used if any)
    map.bind_key_axis("tps.strafe_right", KeyCode::A, KeyCode::D); // A=−1 D=+1
    map.bind_key_axis("tps.strafe_left",  KeyCode::D, KeyCode::A); // D=−1 A=+1

    // Actions
    map.bind_key_action("tps.jump", KeyCode::Space);
    map.bind_action("tps.quit", ActionBinding::Key(KeyCode::Escape));

    map
}

// ── Systems ───────────────────────────────────────────────────────────────────

/// Pump `InputMap` from current `InputState` (must run before any controller).
fn input_update_system(world: &mut World) {
    let Some(mut map) = world.remove_resource::<InputMap>() else {
        return;
    };
    if let Some(input) = world.resource::<InputState>() {
        map.update(input);
    }
    world.insert_resource(map);
}

/// Bridge ThirdPersonController + TpsCameraOrbit → GameCameraState for the renderer.
fn sync_tps_camera_state(world: &mut World) {
    let orbit = world
        .resource::<TpsCameraOrbit>()
        .copied()
        .unwrap_or_default();

    let entity_data: Option<(Vec3, f32, f32)> = {
        let mut q = QueryState::<(&ThirdPersonController, &Transform)>::new(world);
        let mut result = None;
        q.for_each(world, |(ctrl, t)| {
            result = Some((t.translation, ctrl.camera_distance, ctrl.camera_height));
        });
        result
    };

    if let Some((player_pos, distance, height_offset)) = entity_data {
        let state = GameCameraState {
            active: true,
            mode: GameCameraMode::ThirdPerson,
            player_position: player_pos,
            yaw: orbit.yaw,
            pitch: orbit.pitch,
            eye_height: 1.6,
            distance,
            height_offset,
            ..GameCameraState::default()
        };
        world.insert_resource(state);
    }
}

/// Quit on Escape.
fn exit_on_escape(world: &mut World) {
    let pressed = world
        .resource::<InputState>()
        .map(|i| i.key_pressed(KeyCode::Escape))
        .unwrap_or(false);
    if pressed {
        world.insert_resource(AppExit);
    }
}

// ── World setup ───────────────────────────────────────────────────────────────

fn setup_world(world: &mut World) {
    let spawn_box = |world: &mut World, center: Vec3, size: Vec3| {
        world.spawn((
            Transform {
                translation: center,
                rotation: Quat::IDENTITY,
                scale: size,
            },
            MeshRenderer::new("cube"),
            RigidBody {
                body_type: RigidBodyType::Fixed,
                ..Default::default()
            },
            Collider {
                shape: ColliderShape::Box {
                    half_extents: size * 0.5,
                },
                ..Default::default()
            },
        ));
    };

    // ── Ground ────────────────────────────────────────────────────────────────
    spawn_box(
        world,
        Vec3::new(0.0, -0.5, 0.0),
        Vec3::new(200.0, 1.0, 200.0),
    );

    // ── Decorative cubes ──────────────────────────────────────────────────────
    let cube_positions: &[(f32, f32, f32)] = &[
        (-5.0, 0.5, -5.0),
        (5.0, 0.5, -5.0),
        (-5.0, 0.5, 5.0),
        (5.0, 0.5, 5.0),
        (0.0, 0.5, -10.0),
        (10.0, 0.5, 0.0),
        (-10.0, 0.5, 0.0),
    ];
    for &(x, y, z) in cube_positions {
        spawn_box(world, Vec3::new(x, y, z), Vec3::splat(1.0));
    }

    // ── Sun ───────────────────────────────────────────────────────────────────
    world.spawn((
        Transform {
            translation: Vec3::ZERO,
            rotation: Quat::from_euler(
                glam::EulerRot::XYZ,
                -std::f32::consts::FRAC_PI_4,
                std::f32::consts::FRAC_PI_4,
                0.0,
            ),
            scale: Vec3::ONE,
        },
        DirectionalLight {
            color: [1.0, 0.95, 0.85],
            intensity: 3.0,
            shadows: true,
        },
    ));

    // ── Ambient ───────────────────────────────────────────────────────────────
    world.spawn((
        Transform::default(),
        AmbientLight {
            color: [0.15, 0.2, 0.3],
            intensity: 0.4,
        },
    ));

    // ── Player ────────────────────────────────────────────────────────────────
    // A capsule-shaped entity with ThirdPersonController + Camera.
    let player = world.spawn((
        Transform {
            translation: Vec3::new(0.0, 1.0, 0.0),
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        },
        MeshRenderer::new("capsule"),
        ThirdPersonController::default(),
        forge_physics::Velocity::default(),
        RigidBody {
            body_type: RigidBodyType::KinematicVelocityBased,
            ..Default::default()
        },
        Collider {
            shape: ColliderShape::Capsule {
                half_height: 0.5,
                radius: 0.3,
            },
            ..Default::default()
        },
        Camera {
            projection: Projection::Perspective {
                fov: 70.0_f32.to_radians(),
                near: 0.05,
                far: 1000.0,
            },
            clear_color: [0.36, 0.60, 0.85, 1.0],
            is_active: true,
        },
    ));

    info!("TPS demo ready — player spawned at (0, 1, 0)  entity={player:?}");
}
