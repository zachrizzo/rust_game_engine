//! FPS Arena — playable demo for the Forge Engine.
//!
//! Controls: WASD move, Mouse look, Space jump, Left-click shoot.
//! Win: destroy all 3 target dummies.
//! Lose: 30 seconds pass with any dummy still alive.

use forge_app::{App, AppExit};
use forge_audio::AudioPlugin;
use forge_core::Time;
use forge_ecs::{Component, Entity, QueryState, World, stage_label};
use forge_gameplay::{
    DamageEvent, Health,
    controllers::fps::character_controller_system,
};
use forge_input::{InputMap, InputState, KeyCode, MouseButton, default_player_bindings};
use forge_math::Transform;
use forge_observe::events::{EventBuffer, GameplayEvent};
use forge_observe::Flags;
use forge_physics::{
    CameraMode, CharacterController, Collider, ColliderShape, PhysicsActive, PhysicsPlugin,
    PlayerClass, RigidBody, RigidBodyType, SpawnPlayerOpts, ground_detection_system,
    physics_update_system, spawn_player_entity,
};
use forge_renderer::{
    AmbientLight, Camera, DirectionalLight, GameCameraMode, GameCameraState, MeshRenderer,
    Projection, RenderPlugin, game_camera_system,
};
use forge_window::{WindowDescriptor, WindowMode, WinitRunner};
use glam::{Quat, Vec3};
use tracing::info;

// ── Marker component ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
struct TargetDummy;
impl Component for TargetDummy {}

// ── Arena state resource ─────────────────────────────────────────────────────

struct ArenaState {
    player: Option<Entity>,
    elapsed: f32,
    game_over: bool,
}

// ── Pending damage queue (simple Vec resource) ────────────────────────────────

struct DamageQueue(Vec<DamageEvent>);

// ─────────────────────────────────────────────────────────────────────────────

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter("forge=info,wgpu=warn,naga=warn")
        .init();

    info!("FPS Arena — WASD move | Mouse look | Space jump | Left-click shoot");
    info!("Destroy 3 dummies within 30 seconds to WIN");

    let mut app = App::new();

    app.insert_resource(WindowDescriptor {
        title: "Forge — FPS Arena".to_string(),
        width: 1280,
        height: 720,
        resizable: true,
        decorations: true,
        cursor_visible: false,
        mode: WindowMode::Windowed,
        present_mode: forge_window::PresentMode::Fifo,
    });

    app.insert_resource(InputState::new());
    app.insert_resource(default_player_bindings());

    {
        let physics_plugin = PhysicsPlugin;
        physics_plugin.build(app.world_mut());
    }
    app.insert_resource(PhysicsActive);
    app.insert_resource(GameCameraState::default());
    app.insert_resource(DamageQueue(Vec::new()));
    app.insert_resource(EventBuffer::new());
    app.insert_resource(Flags::default());
    app.insert_resource(ArenaState { player: None, elapsed: 0.0, game_over: false });

    app.add_plugin(RenderPlugin);
    app.add_plugin(AudioPlugin);

    // PRE_UPDATE
    app.add_system_to_stage(stage_label::PRE_UPDATE, input_update_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, character_controller_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, ground_detection_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, physics_update_system);

    // UPDATE
    app.add_system(sync_game_camera_state);
    app.add_system(game_camera_system);
    app.add_system(weapon_system);
    app.add_system(damage_application_system);
    app.add_system(win_lose_system);
    app.add_system(exit_on_escape);

    app.add_startup_system(setup);

    app.run_with(WinitRunner);
}

// ── Input forwarding ──────────────────────────────────────────────────────────

fn input_update_system(world: &mut World) {
    let Some(mut map) = world.remove_resource::<InputMap>() else { return };
    if let Some(input) = world.resource::<InputState>() {
        map.update(input);
    }
    world.insert_resource(map);
}

// ── Camera bridge ─────────────────────────────────────────────────────────────

fn sync_game_camera_state(world: &mut World) {
    let state = {
        let mut q = QueryState::<(&CharacterController, &Transform)>::new(world);
        let mut result: Option<GameCameraState> = None;
        q.for_each(world, |(cc, t)| {
            let mut cam_state = GameCameraState {
                active: true,
                mode: cc.camera_mode.into(),
                player_position: t.translation,
                yaw: cc.yaw,
                pitch: cc.pitch,
                eye_height: cc.eye_height,
                distance: cc.camera_distance,
                height_offset: cc.camera_height_offset,
                ..GameCameraState::default()
            };
            if cam_state.mode == GameCameraMode::TopDown {
                cam_state.top_down.pivot = t.translation;
                cam_state.top_down.height = cc.camera_height_offset.max(1.0);
            }
            result = Some(cam_state);
        });
        result
    };
    if let Some(s) = state { world.insert_resource(s); }
}

// ── Weapon: hitscan on left-click ─────────────────────────────────────────────

fn weapon_system(world: &mut World) {
    // Check game over
    if world.resource::<ArenaState>().map(|s| s.game_over).unwrap_or(true) {
        return;
    }

    // Check left-click pressed this frame
    let fire = world
        .resource::<InputState>()
        .map(|i| i.mouse_just_pressed(MouseButton::Left))
        .unwrap_or(false);
    if !fire { return; }

    // Get camera position and forward from GameCameraState
    let (cam_pos, yaw, pitch) = match world.resource::<GameCameraState>() {
        Some(s) => (s.player_position + Vec3::new(0.0, s.eye_height, 0.0), s.yaw, s.pitch),
        None => return,
    };

    // Compute forward direction from yaw + pitch (matches fps controller convention)
    let forward = Vec3::new(
        pitch.cos() * yaw.cos(),
        pitch.sin(),
        pitch.cos() * yaw.sin(),
    ).normalize_or_zero();

    // Collect dummy positions
    let targets: Vec<(Entity, Vec3)> = {
        let mut q = QueryState::<(Entity, &Transform, &TargetDummy)>::new(world);
        let mut v = Vec::new();
        q.for_each(world, |(e, t, _)| { v.push((e, t.translation)); });
        v
    };

    let player_entity = world.resource::<ArenaState>().and_then(|s| s.player);

    // Simple distance-along-ray test (hitscan sphere overlap, radius 0.8)
    const HIT_RADIUS: f32 = 0.8;
    const MAX_RANGE: f32 = 50.0;

    let mut closest: Option<(Entity, f32)> = None;
    for (entity, pos) in &targets {
        let to_target = *pos - cam_pos;
        let t = to_target.dot(forward);
        if t < 0.0 || t > MAX_RANGE { continue; }
        let closest_point = cam_pos + forward * t;
        let dist = (closest_point - *pos).length();
        if dist < HIT_RADIUS {
            if closest.map_or(true, |(_, best_t)| t < best_t) {
                closest = Some((*entity, t));
            }
        }
    }

    if let Some((hit_entity, _)) = closest {
        if let Some(mut q) = world.remove_resource::<DamageQueue>() {
            q.0.push(DamageEvent { target: hit_entity, amount: 1.0, source: player_entity });
            world.insert_resource(q);
        }
        info!("Hit target dummy {:?}", hit_entity);
    }
}

// ── Damage application ────────────────────────────────────────────────────────

fn damage_application_system(world: &mut World) {
    // Drain the queue
    let events: Vec<DamageEvent> = {
        let mut q = world.remove_resource::<DamageQueue>().unwrap_or(DamageQueue(Vec::new()));
        let v = std::mem::take(&mut q.0);
        world.insert_resource(q);
        v
    };
    if events.is_empty() { return; }

    let tick = world.resource::<Time>().map(|t| (t.elapsed_seconds() * 60.0) as u64).unwrap_or(0);

    let mut deaths: Vec<Entity> = Vec::new();

    for ev in &events {
        let is_dead = if let Some(health) = world.get_mut::<Health>(ev.target) {
            health.apply(ev.amount);
            health.is_dead()
        } else {
            false
        };

        {
            let mut buf = world.remove_resource::<EventBuffer>().unwrap_or_else(EventBuffer::new);
            buf.push(GameplayEvent::Damage {
                tick,
                target: ev.target.index(),
                amount: ev.amount,
                source: ev.source.map(|e| e.index()),
            });
            world.insert_resource(buf);
        }

        if is_dead { deaths.push(ev.target); }
    }

    for entity in deaths {
        {
            let mut buf = world.remove_resource::<EventBuffer>().unwrap_or_else(EventBuffer::new);
            buf.push(GameplayEvent::Death { tick, entity: entity.index() });
            world.insert_resource(buf);
        }
        info!("Target dummy {:?} destroyed!", entity);
        world.despawn(entity);
    }
}

// ── Win / Lose ────────────────────────────────────────────────────────────────

fn win_lose_system(world: &mut World) {
    let game_over = world.resource::<ArenaState>().map(|s| s.game_over).unwrap_or(true);
    if game_over { return; }

    let dt = world.resource::<Time>().map(|t| t.delta_seconds()).unwrap_or(1.0 / 60.0);

    // Count remaining dummies
    let dummy_count = {
        let mut q = QueryState::<(Entity, &TargetDummy)>::new(world);
        let mut count = 0usize;
        q.for_each(world, |_| { count += 1; });
        count
    };

    // Update elapsed and check conditions
    let elapsed = {
        if let Some(state) = world.resource_mut::<ArenaState>() {
            state.elapsed += dt;
            state.elapsed
        } else {
            return;
        }
    };

    let should_win = dummy_count == 0;
    let should_lose = elapsed >= 30.0 && dummy_count > 0;

    if should_win {
        println!("WIN! All dummies destroyed in {:.1}s", elapsed);
        let tick = world.resource::<Time>().map(|t| (t.elapsed_seconds() * 60.0) as u64).unwrap_or(0);
        let mut buf = world.remove_resource::<EventBuffer>().unwrap_or_else(EventBuffer::new);
        buf.push(GameplayEvent::Win { tick });
        world.insert_resource(buf);
        if let Some(flags) = world.resource_mut::<Flags>() {
            flags.win = true;
            flags.score = 3;
        }
        if let Some(state) = world.resource_mut::<ArenaState>() { state.game_over = true; }
        world.insert_resource(AppExit);
    } else if should_lose {
        println!("LOSE! Time expired — {} dummies remain", dummy_count);
        let tick = world.resource::<Time>().map(|t| (t.elapsed_seconds() * 60.0) as u64).unwrap_or(0);
        let mut buf = world.remove_resource::<EventBuffer>().unwrap_or_else(EventBuffer::new);
        buf.push(GameplayEvent::Lose { tick });
        world.insert_resource(buf);
        if let Some(flags) = world.resource_mut::<Flags>() {
            flags.lose = true;
            flags.score = 3 - dummy_count as i32;
        }
        if let Some(state) = world.resource_mut::<ArenaState>() { state.game_over = true; }
        world.insert_resource(AppExit);
    }
}

// ── Escape to quit ────────────────────────────────────────────────────────────

fn exit_on_escape(world: &mut World) {
    let pressed = world
        .resource::<InputState>()
        .map(|i| i.key_pressed(KeyCode::Escape))
        .unwrap_or(false);
    if pressed { world.insert_resource(AppExit); }
}

// ── World setup ───────────────────────────────────────────────────────────────

fn setup(world: &mut World) {
    // Floor
    world.spawn((
        Transform { translation: Vec3::new(0.0, -0.5, 0.0), rotation: Quat::IDENTITY, scale: Vec3::new(20.0, 1.0, 20.0) },
        MeshRenderer::new("cube"),
        RigidBody { body_type: RigidBodyType::Fixed, ..Default::default() },
        Collider { shape: ColliderShape::Box { half_extents: Vec3::new(10.0, 0.5, 10.0) }, ..Default::default() },
    ));

    // 4 walls
    let walls = [
        (Vec3::new(0.0,  1.0,  10.5), Vec3::new(20.0, 3.0, 1.0)),
        (Vec3::new(0.0,  1.0, -10.5), Vec3::new(20.0, 3.0, 1.0)),
        (Vec3::new( 10.5, 1.0, 0.0), Vec3::new(1.0, 3.0, 20.0)),
        (Vec3::new(-10.5, 1.0, 0.0), Vec3::new(1.0, 3.0, 20.0)),
    ];
    for (pos, size) in walls {
        world.spawn((
            Transform { translation: pos, rotation: Quat::IDENTITY, scale: size },
            MeshRenderer::new("cube"),
            RigidBody { body_type: RigidBodyType::Fixed, ..Default::default() },
            Collider { shape: ColliderShape::Box { half_extents: size * 0.5 }, ..Default::default() },
        ));
    }

    // 3 target dummies
    let dummy_positions = [
        Vec3::new(5.0, 1.0,  5.0),
        Vec3::new(-5.0, 1.0, 5.0),
        Vec3::new(0.0,  1.0, 8.0),
    ];
    for pos in dummy_positions {
        world.spawn((
            Transform { translation: pos, rotation: Quat::IDENTITY, scale: Vec3::splat(1.0) },
            MeshRenderer::new("cube"),
            RigidBody { body_type: RigidBodyType::Fixed, ..Default::default() },
            Collider { shape: ColliderShape::Box { half_extents: Vec3::splat(0.5) }, ..Default::default() },
            Health::new(3.0),
            TargetDummy,
        ));
    }

    // Lights
    world.spawn((
        Transform { translation: Vec3::ZERO, rotation: Quat::from_euler(glam::EulerRot::XYZ, -std::f32::consts::FRAC_PI_4, std::f32::consts::FRAC_PI_4, 0.0), scale: Vec3::ONE },
        DirectionalLight { color: [1.0, 0.95, 0.85], intensity: 3.0, shadows: true },
    ));
    world.spawn((
        Transform::default(),
        AmbientLight { color: [0.15, 0.2, 0.3], intensity: 0.4 },
    ));

    // Player
    let player_class = PlayerClass { camera_mode: CameraMode::FirstPerson, ..PlayerClass::default() };
    let player = spawn_player_entity(
        world,
        Vec3::new(0.0, 3.0, 0.0),
        &player_class,
        &SpawnPlayerOpts { camera_mode_override: Some(CameraMode::FirstPerson), yaw: 0.0 },
    );

    if let Some(cam) = world.get_mut::<Camera>(player) {
        cam.projection = Projection::Perspective { fov: 90.0_f32.to_radians(), near: 0.05, far: 500.0 };
        cam.clear_color = [0.36, 0.60, 0.85, 1.0];
    }

    // Store player entity in ArenaState
    if let Some(state) = world.resource_mut::<ArenaState>() {
        state.player = Some(player);
    }

    info!("FPS Arena ready — 3 target dummies spawned. Good luck!");
}
