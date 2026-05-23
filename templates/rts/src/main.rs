//! Forge Engine — RTS Demo
//!
//! Proof-of-concept RTS demonstrating:
//! - Top-down camera: WASD pan, scroll zoom, Q/E rotate.
//! - Unit selection: left-click picks, left-drag box-selects, Shift appends.
//! - Move orders: right-click issues A* pathfinding to clicked ground point.
//! - Groups: Ctrl+1-9 stores, 1-9 recalls a selection group.
//!
//! Controls
//! ────────
//!   W/A/S/D       Pan camera
//!   Scroll        Zoom in / out
//!   Q / E         Rotate camera CCW / CW
//!   LMB           Click-select unit; drag to box-select
//!   Shift+LMB     Append to selection
//!   RMB           Move selected units to clicked point
//!   Ctrl+1-9      Store selection group
//!   1-9           Recall selection group
//!   Escape        Quit

use forge_app::{App, AppExit};
use forge_audio::AudioPlugin;
use forge_ecs::{QueryState, World, stage_label};
use forge_gameplay::{
    CommandQueue, SelectionSet,
    controllers::rts::{
        RtsCameraController, RtsDragSelect, RtsSelectionGroups, RtsUnit,
        rts_camera_system, rts_command_system, rts_pathfind_system, rts_selection_system,
    },
    selection::Selectable,
};
use forge_input::{InputState, KeyCode};
use forge_math::Transform;
use forge_navigation::{NavAgent, WalkGrid};
use forge_physics::camera_obs_bridge_system;
use forge_renderer::{
    AmbientLight, Camera, DirectionalLight, GameCameraMode, GameCameraState, MeshRenderer,
    Projection, RenderPlugin, game_camera_system,
    game_camera::TopDownParams,
};
use forge_window::{WindowDescriptor, WindowMode, WinitRunner};
use glam::{Quat, Vec3};
use tracing::info;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter("forge=info,wgpu=warn,naga=warn")
        .init();

    info!("╔══════════════════════════════════════════════╗");
    info!("║  Forge Engine — RTS Demo                     ║");
    info!("║  WASD: pan  Scroll: zoom  Q/E: rotate        ║");
    info!("║  LMB: select (drag: box)  RMB: move          ║");
    info!("║  Shift+LMB: append  Ctrl+1..9: store group   ║");
    info!("║  1..9: recall group  Esc: quit                ║");
    info!("╚══════════════════════════════════════════════╝");

    let mut app = App::new();

    // ── Window ──────────────────────────────────────────────────────────────
    app.insert_resource(WindowDescriptor {
        title: "Forge Engine — RTS Demo".to_string(),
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

    // ── RTS resources ────────────────────────────────────────────────────────
    app.insert_resource(SelectionSet::new());
    app.insert_resource(RtsDragSelect::default());
    app.insert_resource(RtsSelectionGroups::default());

    // ── Camera state bridge ───────────────────────────────────────────────────
    app.insert_resource(GameCameraState {
        active: true,
        mode: GameCameraMode::TopDown,
        top_down: TopDownParams {
            pivot: Vec3::new(25.0, 0.0, 25.0),
            height: 40.0,
            pitch: -std::f32::consts::FRAC_PI_4,
            yaw: 0.0,
            pan_speed: 20.0,
            zoom_min: 8.0,
            zoom_max: 120.0,
            edge_pan: false,
        },
        ..GameCameraState::default()
    });

    // ── Rendering ────────────────────────────────────────────────────────────
    app.add_plugin(RenderPlugin);

    // ── Audio ────────────────────────────────────────────────────────────────
    app.add_plugin(AudioPlugin);

    // ── Systems ──────────────────────────────────────────────────────────────
    // PRE_UPDATE: input update
    app.add_system_to_stage(stage_label::PRE_UPDATE, input_update_system);
    // RTS gameplay systems
    app.add_system_to_stage(stage_label::PRE_UPDATE, rts_camera_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, rts_selection_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, rts_command_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, rts_pathfind_system);

    // UPDATE: sync RTS camera state → renderer, then run camera + exit
    app.add_system(sync_rts_camera_state);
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

// ── Systems ──────────────────────────────────────────────────────────────────

/// Pump InputState into a (trivial) map each frame.
fn input_update_system(world: &mut World) {
    // InputState is already up-to-date from the winit event pump.
    // We call begin_frame here to advance JustPressed → Pressed transitions.
    // (The winit runner calls process_event before each update, not begin_frame.)
    let _ = world; // no-op: frame advance is handled by the runner
}

/// Bridges `RtsCameraController` component → `GameCameraState` resource so the
/// renderer knows where to position the top-down camera.
fn sync_rts_camera_state(world: &mut World) {
    // Read the first RtsCameraController we find.
    let cam_data: Option<(Vec3, f32, f32)> = {
        let mut q = QueryState::<&RtsCameraController>::new(world);
        let mut result = None;
        q.for_each(world, |ctrl| {
            result = Some((ctrl.pivot, ctrl.altitude, ctrl.yaw));
        });
        result
    };

    if let Some((pivot, altitude, yaw)) = cam_data {
        if let Some(state) = world.resource_mut::<GameCameraState>() {
            state.active = true;
            state.mode = GameCameraMode::TopDown;
            state.top_down.pivot = pivot;
            state.top_down.height = altitude;
            state.top_down.yaw = yaw;
        }
    }
}

/// Press Escape to quit.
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
    // ── Ground plane (50×50) ─────────────────────────────────────────────────
    world.spawn((
        Transform {
            translation: Vec3::new(25.0, -0.5, 25.0),
            rotation: Quat::IDENTITY,
            scale: Vec3::new(50.0, 1.0, 50.0),
        },
        MeshRenderer::new("cube"),
    ));

    // ── WalkGrid (50×50, 1 m cells) ───────────────────────────────────────────
    let mut grid = WalkGrid::flat(50, 50, 1.0);

    // ── Obstacle cubes (block grid cells and render as scene objects) ─────────
    let obstacles: &[(f32, f32)] = &[
        (10.0, 10.0),
        (10.0, 30.0),
        (30.0, 10.0),
        (30.0, 30.0),
        (20.0, 15.0),
        (15.0, 35.0),
        (35.0, 20.0),
        (40.0, 40.0),
    ];
    for &(ox, oz) in obstacles {
        // Mark surrounding cells as non-walkable (2×2 footprint).
        for dx in 0..2u32 {
            for dz in 0..2u32 {
                let cx = ox as u32 + dx;
                let cz = oz as u32 + dz;
                grid.set_walkable((cx, cz), false);
            }
        }
        world.spawn((
            Transform {
                translation: Vec3::new(ox + 1.0, 1.0, oz + 1.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(2.0, 2.0, 2.0),
            },
            MeshRenderer::new("cube"),
        ));
    }

    // Insert the final grid as a resource.
    world.insert_resource(grid);

    // ── RTS camera controller entity ──────────────────────────────────────────
    world.spawn(RtsCameraController {
        pivot: Vec3::new(25.0, 0.0, 25.0),
        altitude: 40.0,
        yaw: 0.0,
        pan_speed: 20.0,
        zoom_speed: 4.0,
        zoom_min: 5.0,
        zoom_max: 120.0,
        rotate_speed: 1.5,
    });

    // ── Camera entity (for the renderer) ──────────────────────────────────────
    world.spawn((
        Transform::default(),
        Camera {
            is_active: true,
            projection: Projection::Perspective {
                fov: 60.0_f32.to_radians(),
                near: 0.1,
                far: 500.0,
            },
            clear_color: [0.25, 0.35, 0.5, 1.0], // sky grey-blue
            ..Camera::default()
        },
    ));

    // ── 8 units in 2 rows of 4 ───────────────────────────────────────────────
    let unit_positions = [
        // Row 1 (z = 20)
        Vec3::new(19.0, 0.5, 20.0),
        Vec3::new(21.0, 0.5, 20.0),
        Vec3::new(23.0, 0.5, 20.0),
        Vec3::new(25.0, 0.5, 20.0),
        // Row 2 (z = 23)
        Vec3::new(19.0, 0.5, 23.0),
        Vec3::new(21.0, 0.5, 23.0),
        Vec3::new(23.0, 0.5, 23.0),
        Vec3::new(25.0, 0.5, 23.0),
    ];

    for pos in &unit_positions {
        world.spawn((
            Transform::from_translation(*pos),
            MeshRenderer::new("sphere"),
            RtsUnit::default(),
            Selectable { radius: 0.75 },
            NavAgent::new(4.0, 0.4),
            CommandQueue::default(),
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

    info!(
        "RTS demo world ready — {} units, {} obstacles",
        unit_positions.len(),
        obstacles.len()
    );
}
