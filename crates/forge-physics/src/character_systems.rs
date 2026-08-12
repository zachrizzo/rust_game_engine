//! Character controller movement systems.
//!
//! These systems run each frame during play mode, **before** the physics step.
//! They read the current [`InputState`](forge_input::InputState) and
//! [`InputMap`](forge_input::InputMap) resources and translate player input
//! into velocity and rotation changes on entities that carry a
//! [`CharacterController`] component.

use forge_ecs::{QueryState, World};
use forge_math::Transform;

use crate::character_controller::{CameraMode, CharacterController};
use crate::components::{RigidBody, RigidBodyType, Velocity};

/// Snapshot of the input values needed by the character controller.
///
/// We extract these from the `InputState` and `InputMap` resources *before*
/// entering the mutable query so the world borrow is released.
struct InputSnapshot {
    mouse_dx: f64,
    mouse_dy: f64,
    move_forward: f32,
    move_right: f32,
    sprint_pressed: bool,
    crouch_pressed: bool,
    jump_just_pressed: bool,
    toggle_camera_just_pressed: bool,
}

/// Run the character controller movement system.
///
/// Call this each frame during play mode, **before** the physics step.
/// Reads `InputState` and `InputMap` resources, then updates every entity
/// that has `CharacterController`, `Transform`, and `Velocity`.
pub fn character_controller_system(world: &mut World) {
    // ── 1. Read resources and snapshot input (immutable borrow) ──────────
    let snapshot = {
        let input = match world.resource::<forge_input::InputState>() {
            Some(i) => i,
            None => return,
        };
        let map = match world.resource::<forge_input::InputMap>() {
            Some(m) => m,
            None => return,
        };

        let (mouse_dx, mouse_dy) = input.mouse_delta();

        InputSnapshot {
            mouse_dx,
            mouse_dy,
            move_forward: map.axis_value("MoveForward"),
            move_right: map.axis_value("MoveRight"),
            sprint_pressed: map.action_pressed("Sprint"),
            crouch_pressed: map.action_pressed("Crouch"),
            jump_just_pressed: map.action_just_pressed("Jump"),
            toggle_camera_just_pressed: map.action_just_pressed("ToggleCamera"),
        }
    };

    let dt = world
        .resource::<forge_core::Time>()
        .map(|t| t.delta_seconds())
        .unwrap_or(1.0 / 60.0);
    let gravity = world
        .resource::<crate::game_mode::GameModeConfig>()
        .map(|config| config.gravity)
        .unwrap_or(glam::Vec3::new(0.0, -9.81, 0.0));

    // ── 2. Collect entity data we need to mutate ─────────────────────────
    // We collect entity IDs first, then apply changes per-entity, following
    // the same borrow-safe pattern used by `physics_update_system`.
    let entities: Vec<forge_ecs::Entity> = {
        let mut q = QueryState::<(
            forge_ecs::Entity,
            &CharacterController,
            &Transform,
            &Velocity,
        )>::new(world);
        let mut ids = Vec::new();
        q.for_each(world, |(e, _cc, _t, _v)| {
            ids.push(e);
        });
        ids
    };

    // ── 3. Update each character controller ──────────────────────────────
    for entity in entities {
        // Mouse look
        if let Some(controller) = world.get_mut::<CharacterController>(entity) {
            controller.yaw -= snapshot.mouse_dx as f32 * controller.mouse_sensitivity;
            controller.pitch -= snapshot.mouse_dy as f32 * controller.mouse_sensitivity;
            let pmin = controller.pitch_min;
            let pmax = controller.pitch_max;
            controller.pitch = controller.pitch.clamp(pmin, pmax);

            // Sprint / crouch
            controller.is_sprinting = snapshot.sprint_pressed;
            controller.is_crouching = snapshot.crouch_pressed;

            // Camera toggle
            if snapshot.toggle_camera_just_pressed {
                controller.camera_mode = match controller.camera_mode {
                    CameraMode::FirstPerson => CameraMode::ThirdPerson,
                    CameraMode::ThirdPerson => CameraMode::FirstPerson,
                };
            }
        }

        // Read back controller values we need for velocity / transform math.
        let (
            yaw,
            move_speed,
            sprint_mult,
            crouch_mult,
            air_control,
            is_grounded,
            is_sprinting,
            is_crouching,
            jump_force,
            body_type,
        ) = {
            let body_type = world.get::<RigidBody>(entity).map(|rb| rb.body_type);
            match world.get::<CharacterController>(entity) {
                Some(c) => (
                    c.yaw,
                    c.move_speed,
                    c.sprint_multiplier,
                    c.crouch_multiplier,
                    c.air_control,
                    c.is_grounded,
                    c.is_sprinting,
                    c.is_crouching,
                    c.jump_force,
                    body_type,
                ),
                None => continue,
            }
        };

        // Compute movement direction relative to yaw
        let forward = glam::Vec3::new(yaw.cos(), 0.0, yaw.sin()).normalize_or_zero();
        let right = forward.cross(glam::Vec3::Y).normalize_or_zero();

        let mut move_dir = forward * snapshot.move_forward + right * snapshot.move_right;
        if move_dir.length_squared() > 0.001 {
            move_dir = move_dir.normalize();
        }

        let speed_mult = if is_sprinting {
            sprint_mult
        } else if is_crouching {
            crouch_mult
        } else {
            1.0
        };

        let control_factor = if is_grounded { 1.0 } else { air_control };
        let target_horizontal = move_dir * move_speed * speed_mult * control_factor;

        // Apply velocity
        if let Some(velocity) = world.get_mut::<Velocity>(entity) {
            velocity.linear.x = target_horizontal.x;
            velocity.linear.z = target_horizontal.z;

            // Kinematic velocity bodies need gravity applied manually.
            if matches!(
                body_type,
                Some(RigidBodyType::KinematicVelocityBased) | None
            ) {
                if !is_grounded {
                    velocity.linear += gravity * dt;
                    // Terminal velocity cap: prevent unbounded fall speed.
                    let gravity_dir = gravity.normalize_or_zero();
                    let fall_speed = velocity.linear.dot(gravity_dir);
                    let terminal_velocity = 50.0; // ~180 km/h
                    if fall_speed > terminal_velocity {
                        velocity.linear -= gravity_dir * (fall_speed - terminal_velocity);
                    }
                } else {
                    let gravity_dir = gravity.normalize_or_zero();
                    let downward_speed = velocity.linear.dot(gravity_dir);
                    if downward_speed > 0.0 {
                        velocity.linear -= gravity_dir * downward_speed;
                    }
                }
            }

            // Jump
            if is_grounded && snapshot.jump_just_pressed {
                let jump_dir = (-gravity).normalize_or_zero();
                if jump_dir.length_squared() > 0.0 {
                    velocity.linear += jump_dir * jump_force;
                } else {
                    velocity.linear.y = jump_force;
                }
            }
        }

        // Update transform rotation (yaw only; pitch is camera-only)
        if let Some(transform) = world.get_mut::<Transform>(entity) {
            transform.rotation = glam::Quat::from_rotation_arc(glam::Vec3::NEG_Z, forward);
        }

        // Write GameCameraState so the renderer camera system knows where to place the camera.
        let cam_state = {
            let position = world
                .get::<Transform>(entity)
                .map(|t| t.translation)
                .unwrap_or(glam::Vec3::ZERO);
            let controller = world.get::<CharacterController>(entity);
            controller.map(|c| forge_renderer::GameCameraState {
                active: true,
                mode: c.camera_mode.clone().into(),
                player_position: position,
                yaw: c.yaw,
                pitch: c.pitch,
                eye_height: c.eye_height,
                distance: c.camera_distance,
                height_offset: c.camera_height_offset,
            })
        };
        if let Some(state) = cam_state {
            world.insert_resource(state);
        }
    }
}

/// Gravity-direction-aware ground detection based on velocity projection.
///
/// Projects the character's velocity onto the gravity direction and treats
/// the character as grounded when the speed along that axis is near zero.
/// This correctly handles custom gravity directions (not just -Y) and uses
/// a slightly wider threshold (0.15) to reduce false negatives at the apex
/// of small bumps.
///
/// A future improvement could use Rapier raycasts once terrain has colliders.
pub fn ground_detection_system(world: &mut World) {
    // Read the gravity direction from GameModeConfig, falling back to -Y.
    let gravity_dir = world
        .resource::<crate::game_mode::GameModeConfig>()
        .map(|config| config.gravity.normalize_or_zero())
        .unwrap_or(glam::Vec3::NEG_Y);

    // Collect grounded status for each character controller entity.
    let updates: Vec<(forge_ecs::Entity, bool)> = {
        let mut q =
            QueryState::<(forge_ecs::Entity, &CharacterController, &Velocity)>::new(world);
        let mut results = Vec::new();
        q.for_each(world, |(entity, _cc, velocity)| {
            // Project velocity onto gravity direction. A positive dot product
            // means the entity is moving *with* gravity (falling); negative
            // means against (jumping). Near-zero means effectively on the
            // ground.
            let speed_along_gravity = velocity.linear.dot(gravity_dir);
            let grounded = speed_along_gravity.abs() < 0.15;
            results.push((entity, grounded));
        });
        results
    };

    for (entity, grounded) in updates {
        if let Some(controller) = world.get_mut::<CharacterController>(entity) {
            controller.is_grounded = grounded;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_controller_system_no_panic_on_empty_world() {
        let mut world = World::new();
        character_controller_system(&mut world);
    }

    #[test]
    fn ground_detection_system_no_panic_on_empty_world() {
        let mut world = World::new();
        ground_detection_system(&mut world);
    }

    #[test]
    fn character_controller_system_no_panic_with_resources_but_no_entities() {
        let mut world = World::new();
        world.insert_resource(forge_input::InputState::new());
        world.insert_resource(forge_input::default_player_bindings());
        world.insert_resource(forge_core::Time::new());

        character_controller_system(&mut world);
    }

    #[test]
    fn ground_detection_sets_grounded_when_gravity_axis_velocity_near_zero() {
        let mut world = World::new();

        let entity = world.spawn((
            CharacterController::default(),
            Velocity {
                linear: glam::Vec3::new(1.0, 0.0, 0.0),
                angular: glam::Vec3::ZERO,
            },
        ));

        ground_detection_system(&mut world);

        let cc = world.get::<CharacterController>(entity).unwrap();
        assert!(
            cc.is_grounded,
            "should be grounded when velocity along gravity is ~0"
        );
    }

    #[test]
    fn ground_detection_clears_grounded_when_falling() {
        let mut world = World::new();

        let entity = world.spawn((
            CharacterController::default(),
            Velocity {
                linear: glam::Vec3::new(0.0, -5.0, 0.0),
                angular: glam::Vec3::ZERO,
            },
        ));

        ground_detection_system(&mut world);

        let cc = world.get::<CharacterController>(entity).unwrap();
        assert!(
            !cc.is_grounded,
            "should not be grounded when falling (velocity along gravity = 5)"
        );
    }

    #[test]
    fn ground_detection_uses_custom_gravity_direction() {
        let mut world = World::new();

        // Gravity along -X instead of -Y.
        world.insert_resource(crate::game_mode::GameModeConfig {
            gravity: glam::Vec3::new(-9.81, 0.0, 0.0),
            ..Default::default()
        });

        // Moving along Y and Z (not X), so velocity projected onto gravity (-X) is ~0.
        let grounded_entity = world.spawn((
            CharacterController::default(),
            Velocity {
                linear: glam::Vec3::new(0.0, 3.0, 2.0),
                angular: glam::Vec3::ZERO,
            },
        ));

        // Moving along -X (with gravity), so velocity along gravity is large.
        let falling_entity = world.spawn((
            CharacterController::default(),
            Velocity {
                linear: glam::Vec3::new(-5.0, 0.0, 0.0),
                angular: glam::Vec3::ZERO,
            },
        ));

        ground_detection_system(&mut world);

        let grounded_cc = world.get::<CharacterController>(grounded_entity).unwrap();
        assert!(
            grounded_cc.is_grounded,
            "should be grounded when velocity has no component along custom gravity (-X)"
        );

        let falling_cc = world.get::<CharacterController>(falling_entity).unwrap();
        assert!(
            !falling_cc.is_grounded,
            "should not be grounded when velocity is along custom gravity direction (-X)"
        );
    }

    #[test]
    fn character_controller_system_updates_velocity_from_input() {
        let mut world = World::new();

        // Set up resources.
        let mut input = forge_input::InputState::new();
        let mut map = forge_input::default_player_bindings();

        // Press W to move forward.
        input.process_event(&forge_input::state::RawInputEvent::KeyPressed(
            forge_input::KeyCode::W,
        ));
        map.update(&input);

        world.insert_resource(input);
        world.insert_resource(map);
        world.insert_resource(forge_core::Time::new());

        let entity = world.spawn((
            CharacterController {
                is_grounded: true,
                ..Default::default()
            },
            Transform::default(),
            Velocity::default(),
        ));

        character_controller_system(&mut world);

        let vel = world.get::<Velocity>(entity).unwrap();
        assert!(
            vel.linear.x > 0.0 && vel.linear.z.abs() < 1e-5,
            "velocity should follow the camera-facing +X axis at yaw=0: {:?}",
            vel.linear
        );
    }

    #[test]
    fn character_controller_system_jump_sets_vertical_velocity() {
        let mut world = World::new();

        let mut input = forge_input::InputState::new();
        let mut map = forge_input::default_player_bindings();

        // Press Space to jump.
        input.process_event(&forge_input::state::RawInputEvent::KeyPressed(
            forge_input::KeyCode::Space,
        ));
        map.update(&input);

        world.insert_resource(input);
        world.insert_resource(map);
        world.insert_resource(forge_core::Time::new());

        let entity = world.spawn((
            CharacterController {
                is_grounded: true,
                ..Default::default()
            },
            Transform::default(),
            Velocity::default(),
        ));

        character_controller_system(&mut world);

        let vel = world.get::<Velocity>(entity).unwrap();
        assert!(
            vel.linear.y > 0.0,
            "jump should set positive y-velocity, got {}",
            vel.linear.y
        );
    }

    #[test]
    fn character_controller_system_no_jump_when_airborne() {
        let mut world = World::new();

        let mut input = forge_input::InputState::new();
        let mut map = forge_input::default_player_bindings();

        input.process_event(&forge_input::state::RawInputEvent::KeyPressed(
            forge_input::KeyCode::Space,
        ));
        map.update(&input);

        world.insert_resource(input);
        world.insert_resource(map);
        world.insert_resource(forge_core::Time::new());

        let entity = world.spawn((
            CharacterController {
                is_grounded: false,
                ..Default::default()
            },
            Transform::default(),
            Velocity::default(),
        ));

        character_controller_system(&mut world);

        let vel = world.get::<Velocity>(entity).unwrap();
        // Gravity pulls y negative; jump should NOT fire when airborne.
        assert!(
            vel.linear.y <= 0.0,
            "should not jump when airborne, got y={}",
            vel.linear.y
        );
    }

    #[test]
    fn character_controller_system_uses_game_mode_gravity_for_kinematic_players() {
        let mut world = World::new();
        world.insert_resource(forge_input::InputState::new());
        world.insert_resource(forge_input::default_player_bindings());
        world.insert_resource(crate::game_mode::GameModeConfig {
            gravity: glam::Vec3::new(0.0, -20.0, 0.0),
            ..Default::default()
        });

        let entity = world.spawn((
            CharacterController {
                is_grounded: false,
                ..Default::default()
            },
            crate::components::RigidBody {
                body_type: crate::components::RigidBodyType::KinematicVelocityBased,
                ..Default::default()
            },
            Transform::default(),
            Velocity::default(),
        ));

        character_controller_system(&mut world);

        let vel = world.get::<Velocity>(entity).unwrap();
        assert!(
            vel.linear.y < -0.3,
            "custom gravity should affect the kinematic player, got y={}",
            vel.linear.y
        );
    }
}
