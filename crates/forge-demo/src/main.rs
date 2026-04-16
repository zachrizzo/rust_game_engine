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
            scale: Vec3::new(200.0, 1.0, 200.0),
        },
        MeshRenderer::new("cube"),
        RigidBody {
            body_type: RigidBodyType::Fixed,
            ..Default::default()
        },
        Collider {
            shape: ColliderShape::Box {
                half_extents: Vec3::new(100.0, 0.5, 100.0),
            },
            ..Default::default()
        },
    ));

    // ── Houses / Buildings ────────────────────────────────────────────────────
    // Each house = walls (cube) + roof (cylinder as tower or cone shape)
    let house_positions: &[(f32, f32, f32, f32)] = &[
        // (x, z, width, depth)
        (-20.0, -20.0, 6.0, 5.0),
        (20.0,  -20.0, 8.0, 6.0),
        (-20.0,  20.0, 5.0, 7.0),
        (20.0,   20.0, 7.0, 5.0),
        (0.0,   -30.0, 9.0, 6.0),
        (-35.0,   0.0, 6.0, 8.0),
        (35.0,    0.0, 7.0, 6.0),
    ];

    for &(hx, hz, hw, hd) in house_positions {
        let wall_h = 3.0f32;
        let hx = hx;
        let hz = hz;
        // Main body
        world.spawn((
            Transform {
                translation: Vec3::new(hx, wall_h * 0.5, hz),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(hw, wall_h, hd),
            },
            MeshRenderer::new("cube"),
            RigidBody { body_type: RigidBodyType::Fixed, ..Default::default() },
            Collider {
                shape: ColliderShape::Box {
                    half_extents: Vec3::new(hw * 0.5, wall_h * 0.5, hd * 0.5),
                },
                ..Default::default()
            },
        ));
        // Roof (flat slab slightly wider than walls)
        let roof_thick = 0.4f32;
        world.spawn((
            Transform {
                translation: Vec3::new(hx, wall_h + roof_thick * 0.5, hz),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(hw + 0.8, roof_thick, hd + 0.8),
            },
            MeshRenderer::new("cube"),
            RigidBody { body_type: RigidBodyType::Fixed, ..Default::default() },
            Collider {
                shape: ColliderShape::Box {
                    half_extents: Vec3::new((hw + 0.8) * 0.5, roof_thick * 0.5, (hd + 0.8) * 0.5),
                },
                ..Default::default()
            },
        ));
        // Chimney
        world.spawn((
            Transform {
                translation: Vec3::new(hx + hw * 0.25, wall_h + 1.0, hz + hd * 0.2),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(0.6, 2.0, 0.6),
            },
            MeshRenderer::new("cube"),
            RigidBody { body_type: RigidBodyType::Fixed, ..Default::default() },
            Collider {
                shape: ColliderShape::Box {
                    half_extents: Vec3::new(0.3, 1.0, 0.3),
                },
                ..Default::default()
            },
        ));
    }

    // ── Decorative trees (cylinder trunk + sphere canopy) ─────────────────────
    let tree_positions = [
        Vec3::new(-12.0, 0.0, -8.0),
        Vec3::new(12.0,  0.0, -8.0),
        Vec3::new(-8.0,  0.0, 15.0),
        Vec3::new(8.0,   0.0, 15.0),
        Vec3::new(-28.0, 0.0, 5.0),
        Vec3::new(28.0,  0.0, 5.0),
        Vec3::new(-5.0,  0.0, -35.0),
        Vec3::new(5.0,   0.0, -35.0),
    ];
    for pos in &tree_positions {
        // Trunk
        world.spawn((
            Transform {
                translation: Vec3::new(pos.x, 1.0, pos.z),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(0.4, 2.0, 0.4),
            },
            MeshRenderer::new("cylinder"),
        ));
        // Canopy
        world.spawn((
            Transform {
                translation: Vec3::new(pos.x, 3.5, pos.z),
                rotation: Quat::IDENTITY,
                scale: Vec3::splat(2.5),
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
        camera_mode: CameraMode::FirstPerson,
        ..PlayerClass::default()
    };
    let player = spawn_player_entity(
        world,
        Vec3::new(0.0, 3.0, 0.0),
        &player_class,
        &SpawnPlayerOpts {
            camera_mode_override: Some(CameraMode::FirstPerson),
            yaw: 0.0,
        },
    );

    // Override camera: first-person wide FOV + sky-blue clear color
    if let Some(cam) = world.get_mut::<Camera>(player) {
        cam.projection = Projection::Perspective {
            fov: 90.0_f32.to_radians(),
            near: 0.05,
            far: 1000.0,
        };
        cam.clear_color = [0.36, 0.60, 0.85, 1.0]; // sky blue
    }

    info!("World ready — player spawned at (0, 3, 0)");
}
