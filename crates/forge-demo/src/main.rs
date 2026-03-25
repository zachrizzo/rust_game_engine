//! Forge Engine — Playable Demo
//!
//! A first-person 3D demo that exercises the full Forge stack:
//! - forge-app   : App builder + plugin system
//! - forge-window: winit window + GPU context
//! - forge-renderer: PBR forward rendering pipeline
//! - forge-physics: Rapier3D rigid bodies + character controller
//! - forge-input : WASD + mouse look
//! - forge-audio : Kira audio backend (initialised, no clip loaded in demo)
//! - forge-ecs   : Custom archetype ECS
//!
//! Controls
//! ─────────
//!   W/A/S/D      Move
//!   Mouse        Look around
//!   Space        Jump
//!   Shift        Sprint
//!   F5           Toggle first/third person
//!   Escape       Quit

use forge_app::{App, AppExit};
#[allow(unused_imports)]
use forge_window::WindowMode;
use forge_audio::AudioPlugin;
use forge_ecs::{QueryState, World, stage_label};
use forge_input::{InputMap, InputState, KeyCode, default_player_bindings};
use forge_math::Transform;
use forge_physics::{
    CameraMode, CharacterController, Collider, ColliderShape, PhysicsActive, PhysicsPlugin,
    PlayerClass, RigidBody, RigidBodyType, SpawnPlayerOpts, physics_update_system,
    character_controller_system, ground_detection_system, spawn_player_entity,
};
use forge_renderer::{
    AmbientLight, Camera, DirectionalLight, GameCameraMode, GameCameraState, MeshRenderer,
    Projection, RenderPlugin, game_camera_system,
};
use forge_window::{WinitRunner, WindowDescriptor};
use glam::{Quat, Vec3};
use tracing::info;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter("forge=info,wgpu=warn,naga=warn")
        .init();

    info!("╔══════════════════════════════════════╗");
    info!("║   Forge Engine — Playable Demo        ║");
    info!("║   W/A/S/D: move  Mouse: look          ║");
    info!("║   Space: jump  Shift: sprint           ║");
    info!("║   F5: toggle camera  Esc: quit         ║");
    info!("╚══════════════════════════════════════╝");

    let mut app = App::new();

    // ── Window ──────────────────────────────────────────────────────────────
    app.insert_resource(WindowDescriptor {
        title: "Forge Engine — Demo".to_string(),
        width: 1280,
        height: 720,
        resizable: true,
        decorations: true,
        cursor_visible: false,
        mode: WindowMode::Windowed,
        present_mode: forge_window::PresentMode::Fifo,
    });

    // ── Input ────────────────────────────────────────────────────────────────
    app.insert_resource(InputState::new());
    app.insert_resource(default_player_bindings());

    // ── Physics ──────────────────────────────────────────────────────────────
    {
        let physics_plugin = PhysicsPlugin;
        physics_plugin.build(app.world_mut()); // inserts PhysicsWorld
    }
    app.insert_resource(PhysicsActive); // enable simulation

    // ── Camera state bridge ───────────────────────────────────────────────────
    app.insert_resource(GameCameraState::default());

    // ── Rendering ────────────────────────────────────────────────────────────
    app.add_plugin(RenderPlugin);

    // ── Audio ────────────────────────────────────────────────────────────────
    app.add_plugin(AudioPlugin);

    // ── Systems ──────────────────────────────────────────────────────────────
    // PRE_UPDATE: input → physics (order matters)
    app.add_system_to_stage(stage_label::PRE_UPDATE, input_update_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, character_controller_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, ground_detection_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, physics_update_system);

    // UPDATE: camera and exit
    app.add_system(sync_game_camera_state);
    app.add_system(game_camera_system);
    app.add_system(exit_on_escape);

    // ── Startup ──────────────────────────────────────────────────────────────
    app.add_startup_system(setup_world);

    // ── Run ──────────────────────────────────────────────────────────────────
    app.run_with(WinitRunner);
}

// ── Systems ──────────────────────────────────────────────────────────────────

/// Updates the InputMap from the current InputState (must run before character controller).
fn input_update_system(world: &mut World) {
    let Some(mut map) = world.remove_resource::<InputMap>() else {
        return;
    };
    if let Some(input) = world.resource::<InputState>() {
        map.update(input);
    }
    world.insert_resource(map);
}

/// Bridges CharacterController component state → GameCameraState resource so
/// that `game_camera_system` (in forge-renderer) can position the camera.
fn sync_game_camera_state(world: &mut World) {
    let state = {
        let mut q = QueryState::<(&CharacterController, &Transform)>::new(world);
        let mut result: Option<GameCameraState> = None;
        q.for_each(world, |(cc, t)| {
            result = Some(GameCameraState {
                active: true,
                mode: match cc.camera_mode {
                    CameraMode::FirstPerson => GameCameraMode::FirstPerson,
                    CameraMode::ThirdPerson => GameCameraMode::ThirdPerson,
                },
                player_position: t.translation,
                yaw: cc.yaw,
                pitch: cc.pitch,
                eye_height: cc.eye_height,
                distance: cc.camera_distance,
                height_offset: cc.camera_height_offset,
            });
        });
        result
    };

    if let Some(state) = state {
        world.insert_resource(state);
    }
}

/// Press Escape to exit the application.
fn exit_on_escape(world: &mut World) {
    let pressed = world
        .resource::<InputState>()
        .map(|input| input.key_pressed(KeyCode::Escape))
        .unwrap_or(false);
    if pressed {
        world.insert_resource(AppExit);
    }
}

// ── World setup ───────────────────────────────────────────────────────────────

fn setup_world(world: &mut World) {
    // ── Ground plane ─────────────────────────────────────────────────────────
    world.spawn((
        Transform {
            translation: Vec3::new(0.0, -0.5, 0.0),
            rotation: Quat::IDENTITY,
            scale: Vec3::new(50.0, 1.0, 50.0),
        },
        MeshRenderer::new("cube"),
        RigidBody {
            body_type: RigidBodyType::Fixed,
            ..Default::default()
        },
        Collider {
            shape: ColliderShape::Box {
                half_extents: Vec3::new(25.0, 0.5, 25.0),
            },
            ..Default::default()
        },
    ));

    // ── Obstacle cubes ────────────────────────────────────────────────────────
    let colors = [
        Vec3::new(1.0, 0.3, 0.3),
        Vec3::new(0.3, 1.0, 0.3),
        Vec3::new(0.3, 0.3, 1.0),
        Vec3::new(1.0, 1.0, 0.3),
        Vec3::new(1.0, 0.3, 1.0),
        Vec3::new(0.3, 1.0, 1.0),
        Vec3::new(1.0, 0.6, 0.2),
        Vec3::new(0.6, 0.2, 1.0),
    ];
    for (i, _color) in colors.iter().enumerate() {
        let x = (i as f32 - 3.5) * 5.0;
        let height = 0.5 + (i as f32 * 0.3) % 2.0;
        world.spawn((
            Transform {
                translation: Vec3::new(x, height, -10.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::splat(height * 2.0),
            },
            MeshRenderer::new("cube"),
            RigidBody {
                body_type: RigidBodyType::Fixed,
                ..Default::default()
            },
            Collider {
                shape: ColliderShape::Box {
                    half_extents: Vec3::splat(height),
                },
                ..Default::default()
            },
        ));
    }

    // ── Spheres to jump onto ──────────────────────────────────────────────────
    for i in 0..4 {
        let x = (i as f32 - 1.5) * 6.0;
        world.spawn((
            Transform {
                translation: Vec3::new(x, 0.8, 8.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::splat(1.6),
            },
            MeshRenderer::new("sphere"),
        ));
    }

    // ── Directional light (sun) ───────────────────────────────────────────────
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

    // ── Ambient light ─────────────────────────────────────────────────────────
    world.spawn((
        Transform::default(),
        AmbientLight {
            color: [0.15, 0.2, 0.3],
            intensity: 0.4,
        },
    ));

    // ── Player ────────────────────────────────────────────────────────────────
    let player_class = PlayerClass {
        camera_mode: CameraMode::ThirdPerson,
        ..PlayerClass::default()
    };
    let player = spawn_player_entity(
        world,
        Vec3::new(0.0, 3.0, 0.0),
        &player_class,
        &SpawnPlayerOpts {
            camera_mode_override: Some(CameraMode::ThirdPerson),
            yaw: 0.0,
        },
    );

    // Override camera to have a wider FOV for third-person feel
    if let Some(cam) = world.get_mut::<Camera>(player) {
        cam.projection = Projection::Perspective {
            fov: 75.0_f32.to_radians(),
            near: 0.05,
            far: 1000.0,
        };
        cam.clear_color = [0.05, 0.07, 0.15, 1.0]; // dark sky blue
    }

    info!("World ready — player spawned at (0, 3, 0)");
}
