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
use crate::components::{Collider, ColliderShape, RigidBody, RigidBodyType, Velocity};
use crate::physics_world::{PhysicsWorld, DEFAULT_GRAVITY};

/// Read the gravity vector from the world's `GameModeConfig` resource,
/// falling back to [`DEFAULT_GRAVITY`] when the resource is absent.
fn read_gravity(world: &World) -> glam::Vec3 {
    world
        .resource::<crate::game_mode::GameModeConfig>()
        .map(|config| config.gravity)
        .unwrap_or(DEFAULT_GRAVITY)
}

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

/// Maximum fall speed along the gravity axis (~180 km/h).
const TERMINAL_VELOCITY: f32 = 50.0;

/// Clamp a velocity vector so its component along `gravity_dir` never exceeds
/// `TERMINAL_VELOCITY`. Velocity components perpendicular to gravity are
/// unaffected.
fn clamp_fall_speed(velocity: &mut glam::Vec3, gravity_dir: glam::Vec3) {
    let fall_speed = velocity.dot(gravity_dir);
    if fall_speed > TERMINAL_VELOCITY {
        *velocity -= gravity_dir * (fall_speed - TERMINAL_VELOCITY);
    }
}

/// Zero out any velocity component moving *with* gravity (i.e. the residual
/// downward drift when a character is grounded).
fn cancel_gravity_drift(velocity: &mut glam::Vec3, gravity_dir: glam::Vec3) {
    let downward_speed = velocity.dot(gravity_dir);
    if downward_speed > 0.0 {
        *velocity -= gravity_dir * downward_speed;
    }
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
    let gravity = read_gravity(world);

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
        let (move_speed, air_control, is_grounded, jump_force, speed_mult, forward, body_type) = {
            let body_type = world.get::<RigidBody>(entity).map(|rb| rb.body_type);
            match world.get::<CharacterController>(entity) {
                Some(c) => {
                    let (fwd, _) = c.facing_vectors();
                    (
                        c.move_speed,
                        c.air_control,
                        c.is_grounded,
                        c.jump_force,
                        c.speed_multiplier(),
                        fwd,
                        body_type,
                    )
                }
                None => continue,
            }
        };

        // Compute movement direction relative to yaw.
        let right = forward.cross(glam::Vec3::Y).normalize_or_zero();

        let mut move_dir = forward * snapshot.move_forward + right * snapshot.move_right;
        if move_dir.length_squared() > 0.001 {
            move_dir = move_dir.normalize();
        }

        let control_factor = if is_grounded { 1.0 } else { air_control };
        let target_horizontal = move_dir * move_speed * speed_mult * control_factor;

        // Apply velocity with acceleration smoothing so WASD doesn't feel binary.
        // Ground accel is higher than air accel (air control is reduced separately).
        if let Some(velocity) = world.get_mut::<Velocity>(entity) {
            let accel = if is_grounded { 30.0_f32 } else { 8.0_f32 };
            let blend = (accel * dt).min(1.0);
            velocity.linear.x += (target_horizontal.x - velocity.linear.x) * blend;
            velocity.linear.z += (target_horizontal.z - velocity.linear.z) * blend;

            // Kinematic velocity bodies need gravity applied manually.
            if matches!(
                body_type,
                Some(RigidBodyType::KinematicVelocityBased) | None
            ) {
                let gravity_dir = gravity.normalize_or_zero();
                if !is_grounded {
                    velocity.linear += gravity * dt;
                    clamp_fall_speed(&mut velocity.linear, gravity_dir);
                } else {
                    cancel_gravity_drift(&mut velocity.linear, gravity_dir);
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
    }
}

/// Raycast-based ground detection.
///
/// Casts a short ray downward (along the gravity direction) from just below
/// the character's collider bottom.  The ray start is offset by the collider's
/// half-extent along the gravity axis so it begins outside (below) the
/// character's own shape, avoiding self-intersection.  The player's own
/// rigid body is additionally excluded via [`PhysicsWorld::cast_ray_distance`].
///
/// If the ray hits any collider within `ground_ray_length`, the character is
/// considered grounded.
///
/// Requires a [`PhysicsWorld`] resource with at least a static ground plane
/// (see [`PhysicsWorld::add_static_halfspace_floor`]).
pub fn ground_detection_system(world: &mut World) {
    let gravity_dir = read_gravity(world).normalize_or_zero();

    // Collect (entity, origin, collider_bottom_extent, ground_ray_length) without
    // holding a world borrow.  We need the Collider to compute the extent of the
    // shape along the gravity axis so the ray starts *below* the player's own shape.
    let entity_data: Vec<(forge_ecs::Entity, glam::Vec3, f32, f32)> = {
        let mut q = QueryState::<(
            forge_ecs::Entity,
            &CharacterController,
            &Transform,
            Option<&Collider>,
        )>::new(world);
        let mut data = Vec::new();
        q.for_each(world, |(entity, cc, transform, collider)| {
            // Distance from the entity origin to the lowest point of the collider
            // along the gravity axis.  For a capsule this is half_height + radius.
            // For anything else we fall back to 0 so the old behaviour is preserved.
            let bottom_extent = collider
                .map(|c| match c.shape {
                    ColliderShape::Capsule { half_height, radius } => half_height + radius,
                    ColliderShape::Ball { radius } => radius,
                    ColliderShape::Box { half_extents } => half_extents.y,
                    _ => 0.0,
                })
                .unwrap_or(0.0);
            data.push((entity, transform.translation, bottom_extent, cc.ground_ray_length));
        });
        data
    };

    // For each character, cast a ray downward from just below the collider bottom.
    let updates: Vec<(forge_ecs::Entity, bool)> = entity_data
        .into_iter()
        .map(|(entity, origin, bottom_extent, ray_len)| {
            let grounded = world
                .resource::<PhysicsWorld>()
                .and_then(|pw| {
                    // Start the ray just below the collider's lowest point so we
                    // don't self-intersect.  A small epsilon keeps the start
                    // outside the shape even with floating-point imprecision.
                    let start_offset = bottom_extent + 0.02;
                    let ray_origin = origin + gravity_dir * start_offset;
                    // Exclude the player's own rigid body from the query.
                    let exclude = pw.body_handle_for_entity(entity);
                    pw.cast_ray_distance(ray_origin, gravity_dir, ray_len + 0.05, exclude)
                })
                .is_some();
            (entity, grounded)
        })
        .collect();

    for (entity, grounded) in updates {
        if let Some(controller) = world.get_mut::<CharacterController>(entity) {
            controller.is_grounded = grounded;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Create a World pre-loaded with input resources needed by
    /// `character_controller_system`. Centralises the repeated
    /// resource-insertion pattern that appeared in most controller tests.
    ///
    /// Note: `Time` is intentionally omitted so the system uses its
    /// fallback of `1/60s`, which is sufficient for unit tests.
    fn world_with_input_resources() -> World {
        let mut world = World::new();
        world.insert_resource(forge_input::InputState::new());
        world.insert_resource(forge_input::default_player_bindings());
        world
    }

    /// Press a key, update the input map, and install both into `world`.
    /// Replaces the 5-line press-key-and-insert boilerplate that several
    /// tests duplicated.
    fn press_key_and_insert(world: &mut World, key: forge_input::KeyCode) {
        let mut input = forge_input::InputState::new();
        let mut map = forge_input::default_player_bindings();
        input.process_event(&forge_input::state::RawInputEvent::KeyPressed(key));
        map.update(&input);
        world.insert_resource(input);
        world.insert_resource(map);
    }

    /// DRY FIX #10: Spawn a character-controller entity with the given
    /// grounded state and return it. Eliminates the repeated 4-component
    /// tuple `(CharacterController { is_grounded, .. }, Transform, Velocity)`
    /// pattern duplicated across movement/jump tests.
    fn spawn_controller_entity(world: &mut World, is_grounded: bool) -> forge_ecs::Entity {
        world.spawn((
            CharacterController {
                is_grounded,
                ..Default::default()
            },
            Transform::default(),
            Velocity::default(),
        ))
    }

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
        let mut world = world_with_input_resources();
        character_controller_system(&mut world);
    }

    #[test]
    fn ground_detection_sets_grounded_when_gravity_axis_velocity_near_zero() {
        let mut world = World::new();

        let entity = world.spawn((
            CharacterController::default(),
            Velocity::from_linear(glam::Vec3::new(1.0, 0.0, 0.0)),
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
            Velocity::from_linear(glam::Vec3::new(0.0, -5.0, 0.0)),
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
            Velocity::from_linear(glam::Vec3::new(0.0, 3.0, 2.0)),
        ));

        // Moving along -X (with gravity), so velocity along gravity is large.
        let falling_entity = world.spawn((
            CharacterController::default(),
            Velocity::from_linear(glam::Vec3::new(-5.0, 0.0, 0.0)),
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
        press_key_and_insert(&mut world, forge_input::KeyCode::W);

        let entity = spawn_controller_entity(&mut world, true);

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
        press_key_and_insert(&mut world, forge_input::KeyCode::Space);

        let entity = spawn_controller_entity(&mut world, true);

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
        press_key_and_insert(&mut world, forge_input::KeyCode::Space);

        let entity = spawn_controller_entity(&mut world, false);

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
        let mut world = world_with_input_resources();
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
