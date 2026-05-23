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
use crate::physics_world::{DEFAULT_GRAVITY, PhysicsWorld};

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
    scroll_y: f32,
}

/// Maximum fall speed along the gravity axis. Lower is safer against
/// KinematicVelocityBased tunneling — at 60 Hz physics, 20 m/s ≈ 0.33 m per
/// step, far under typical voxel cell size (1 m) so the capsule can't
/// skip past a thin trimesh surface in a single integration step.
const TERMINAL_VELOCITY: f32 = 20.0;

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

fn collider_extent_along_gravity(collider: &Collider, gravity_dir: glam::Vec3) -> f32 {
    let dir = gravity_dir.normalize_or_zero();
    if dir.length_squared() == 0.0 {
        return 0.0;
    }

    match collider.shape {
        ColliderShape::Capsule {
            half_height,
            radius,
        } => radius + half_height * dir.y.abs(),
        ColliderShape::Ball { radius } => radius,
        ColliderShape::Box { half_extents } => dir.abs().dot(half_extents),
        ColliderShape::Cylinder {
            half_height,
            radius,
        } => {
            let axial = half_height * dir.y.abs();
            let radial = radius * glam::Vec2::new(dir.x, dir.z).length();
            axial + radial
        }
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
            None => {
                tracing::debug!("character controller skipped: missing InputState resource");
                return;
            }
        };
        let map = match world.resource::<forge_input::InputMap>() {
            Some(m) => m,
            None => {
                tracing::debug!("character controller skipped: missing InputMap resource");
                return;
            }
        };

        let (mouse_dx, mouse_dy) = input.mouse_delta();
        let (_scroll_x, scroll_y) = input.scroll_delta();
        let raw_w = input.key_pressed(forge_input::KeyCode::W);
        let raw_a = input.key_pressed(forge_input::KeyCode::A);
        let raw_s = input.key_pressed(forge_input::KeyCode::S);
        let raw_d = input.key_pressed(forge_input::KeyCode::D);

        let snap = InputSnapshot {
            mouse_dx,
            mouse_dy,
            move_forward: map.axis_value("MoveForward"),
            move_right: map.axis_value("MoveRight"),
            sprint_pressed: map.action_pressed("Sprint"),
            crouch_pressed: map.action_pressed("Crouch"),
            jump_just_pressed: map.action_just_pressed("Jump"),
            toggle_camera_just_pressed: map.action_just_pressed("ToggleCamera"),
            scroll_y: scroll_y as f32,
        };
        if raw_w || raw_a || raw_s || raw_d {
            tracing::trace!(
                raw_w,
                raw_a,
                raw_s,
                raw_d,
                move_forward = snap.move_forward,
                move_right = snap.move_right,
                "character movement input"
            );
        }
        snap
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
            // Mouse right (+dx) must rotate the view toward +Z (the "right"
            // direction in this engine's +X-forward / +Y-up basis, since
            // forward × up = +Z by the right-hand rule). With the
            // `forward = (cos(yaw), 0, sin(yaw))` convention, that means yaw
            // must INCREASE with +dx. The previous `-=` made turning feel
            // inverted.
            controller.yaw += snapshot.mouse_dx as f32 * controller.mouse_sensitivity;
            controller.pitch -= snapshot.mouse_dy as f32 * controller.mouse_sensitivity;
            let pmin = controller.pitch_min;
            let pmax = controller.pitch_max;
            controller.pitch = controller.pitch.clamp(pmin, pmax);

            // Sprint / crouch
            controller.is_sprinting = snapshot.sprint_pressed;
            controller.is_crouching = snapshot.crouch_pressed;

            // Third-person zoom is runtime-only: the play-mode world is restored
            // on Stop, so this adjusts feel without mutating the saved player class.
            if controller.camera_mode == CameraMode::ThirdPerson && snapshot.scroll_y.abs() > 0.0 {
                controller.camera_distance = (controller.camera_distance
                    - snapshot.scroll_y * CharacterController::CAMERA_ZOOM_SPEED)
                    .clamp(
                        CharacterController::MIN_CAMERA_DISTANCE,
                        CharacterController::MAX_CAMERA_DISTANCE,
                    );
            }

            // Camera toggle — cycles FP↔TP; TopDown is a design choice, not a toggle.
            if snapshot.toggle_camera_just_pressed {
                controller.camera_mode = match controller.camera_mode {
                    CameraMode::FirstPerson => CameraMode::ThirdPerson,
                    CameraMode::ThirdPerson => CameraMode::FirstPerson,
                    CameraMode::TopDown => CameraMode::TopDown,
                };
            }

            if snapshot.jump_just_pressed {
                controller.jump_buffer_timer = controller.jump_buffer_seconds.max(0.0);
            } else {
                controller.jump_buffer_timer = (controller.jump_buffer_timer - dt).max(0.0);
            }

            if controller.is_grounded {
                controller.coyote_time_timer = controller.coyote_time_seconds.max(0.0);
            } else {
                controller.coyote_time_timer = (controller.coyote_time_timer - dt).max(0.0);
            }
        }

        // Read back controller values we need for velocity / transform math.
        let (
            move_speed,
            air_control,
            is_grounded,
            can_jump,
            jump_queued,
            jump_force,
            speed_mult,
            forward,
            max_slope_angle_radians,
            body_type,
        ) = {
            let body_type = world.get::<RigidBody>(entity).map(|rb| rb.body_type);
            match world.get::<CharacterController>(entity) {
                Some(c) => {
                    let (fwd, _) = c.facing_vectors();
                    (
                        c.move_speed,
                        c.air_control,
                        c.is_grounded,
                        c.is_grounded || c.coyote_time_timer > 0.0,
                        c.jump_buffer_timer > 0.0,
                        c.jump_force,
                        c.speed_multiplier(),
                        fwd,
                        c.max_slope_angle.to_radians(),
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
        let mut did_jump = false;
        if let Some(velocity) = world.get_mut::<Velocity>(entity) {
            let accel = if is_grounded { 30.0_f32 } else { 8.0_f32 };
            let blend = (accel * dt).min(1.0);
            velocity.linear.x += (target_horizontal.x - velocity.linear.x) * blend;
            velocity.linear.z += (target_horizontal.z - velocity.linear.z) * blend;
            let gravity_dir = gravity.normalize_or_zero();

            // Kinematic bodies (both velocity- and position-based) need
            // gravity applied manually — Rapier only integrates gravity for
            // Dynamic bodies. Our character is KinematicPositionBased and
            // moved via KinematicCharacterController, so we apply gravity
            // here and the controller's shape-cast will stop the capsule at
            // the ground on the next `move_character` call.
            if matches!(
                body_type,
                Some(RigidBodyType::KinematicVelocityBased)
                    | Some(RigidBodyType::KinematicPositionBased)
                    | None
            ) {
                if !is_grounded {
                    velocity.linear += gravity * dt;
                    clamp_fall_speed(&mut velocity.linear, gravity_dir);
                } else {
                    cancel_gravity_drift(&mut velocity.linear, gravity_dir);
                }
            }

            // Jump
            if can_jump && jump_queued {
                let gravity_dir_for_jump = if gravity_dir.length_squared() > 0.0 {
                    gravity_dir
                } else {
                    glam::Vec3::NEG_Y
                };
                let jump_dir = -gravity_dir_for_jump;
                cancel_gravity_drift(&mut velocity.linear, gravity_dir_for_jump);
                velocity.linear += jump_dir * jump_force;
                did_jump = true;
            }
        }
        // Update transform rotation (yaw only; pitch is camera-only)
        if let Some(transform) = world.get_mut::<Transform>(entity) {
            transform.rotation = glam::Quat::from_rotation_arc(glam::Vec3::NEG_Z, forward);
        }

        // ── Move through the world via Rapier's KinematicCharacterController
        // This is the correct way to move a kinematic character: the
        // controller shape-casts the capsule for the full desired movement,
        // slides along walls, climbs slopes, and reports grounded state.
        // The player's rigid body is KinematicPositionBased so Rapier won't
        // double-integrate — we push the new Transform into Rapier in
        // `sync_transforms_to_physics`.
        {
            let (pos, rot, desired_translation, half_height, radius) = {
                let t = match world.get::<Transform>(entity) {
                    Some(t) => t,
                    None => continue,
                };
                let v = match world.get::<Velocity>(entity) {
                    Some(v) => v,
                    None => continue,
                };
                let (half_height, radius) = world
                    .get::<Collider>(entity)
                    .map(|c| match c.shape {
                        ColliderShape::Capsule {
                            half_height,
                            radius,
                        } => (half_height, radius),
                        ColliderShape::Ball { radius } => (0.0, radius),
                        _ => (0.5, 0.3),
                    })
                    .unwrap_or((0.5, 0.3));
                (
                    t.translation,
                    t.rotation,
                    v.linear * dt,
                    half_height,
                    radius,
                )
            };

            let up_direction = {
                let up = (-gravity).normalize_or_zero();
                if up.length_squared() > 0.0 {
                    up
                } else {
                    glam::Vec3::Y
                }
            };
            let result = world.resource::<PhysicsWorld>().map(|pw| {
                let exclude = pw.body_handle_for_entity(entity);
                pw.move_character(
                    pos,
                    rot,
                    half_height,
                    radius,
                    desired_translation,
                    dt,
                    up_direction,
                    max_slope_angle_radians,
                    exclude,
                )
            });

            if let Some((effective_translation, grounded)) = result {
                // Apply the clamped movement directly to the Transform.
                if let Some(transform) = world.get_mut::<Transform>(entity) {
                    transform.translation += effective_translation;
                }
                // Reconcile velocity with what actually happened: if we were
                // blocked by a wall, actual velocity is lower than desired,
                // which should be reflected so next frame's smoothing works
                // correctly and gravity doesn't accumulate into a buried
                // downward velocity when grounded.
                let dt_safe = dt.max(1e-6);
                if let Some(velocity) = world.get_mut::<Velocity>(entity) {
                    velocity.linear = effective_translation / dt_safe;
                }
                // Publish grounded back to the controller so the next frame's
                // gravity application and jump-just-pressed work correctly.
                if let Some(cc) = world.get_mut::<CharacterController>(entity) {
                    cc.is_grounded = grounded;
                }
            }
        }

        if did_jump {
            if let Some(controller) = world.get_mut::<CharacterController>(entity) {
                controller.jump_buffer_timer = 0.0;
                controller.coyote_time_timer = 0.0;
                controller.is_grounded = false;
            }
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
    if gravity_dir.length_squared() == 0.0 || !world.has_resource::<PhysicsWorld>() {
        return;
    }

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
                .map(|c| collider_extent_along_gravity(c, gravity_dir))
                .unwrap_or(0.0);
            data.push((
                entity,
                transform.translation,
                bottom_extent,
                cc.ground_ray_length,
            ));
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
                    let start_offset = (bottom_extent - 0.02).max(0.0);
                    let ray_origin = origin + gravity_dir * start_offset;
                    // Exclude the player's own rigid body from the query.
                    let exclude = pw.body_handle_for_entity(entity);
                    pw.cast_ray_distance(ray_origin, gravity_dir, ray_len + 0.02, exclude)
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

    fn empty_input_and_insert(world: &mut World) {
        let input = forge_input::InputState::new();
        let mut map = forge_input::default_player_bindings();
        map.update(&input);
        world.insert_resource(input);
        world.insert_resource(map);
    }

    fn scroll_input_and_insert(world: &mut World, scroll_y: f64) {
        let mut input = forge_input::InputState::new();
        let mut map = forge_input::default_player_bindings();
        input.process_event(&forge_input::state::RawInputEvent::MouseScroll {
            dx: 0.0,
            dy: scroll_y,
        });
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
        let mut pw = PhysicsWorld::with_default_gravity();
        pw.add_static_halfspace_floor(0.0);
        world.insert_resource(pw);

        let entity = world.spawn((
            CharacterController::default(),
            Transform::from_translation(glam::Vec3::new(0.0, 0.9, 0.0)),
            Collider {
                shape: ColliderShape::Capsule {
                    half_height: 0.5,
                    radius: 0.3,
                },
                ..Default::default()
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
        let mut pw = PhysicsWorld::with_default_gravity();
        pw.add_static_halfspace_floor(0.0);
        world.insert_resource(pw);

        let entity = world.spawn((
            CharacterController::default(),
            Transform::from_translation(glam::Vec3::new(0.0, 1.3, 0.0)),
            Collider {
                shape: ColliderShape::Capsule {
                    half_height: 0.5,
                    radius: 0.3,
                },
                ..Default::default()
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
        let wall = world.spawn_empty();
        let mut pw = PhysicsWorld::with_default_gravity();
        pw.insert_entity(
            wall,
            &RigidBody {
                body_type: RigidBodyType::Fixed,
                ..Default::default()
            },
            &Collider {
                shape: ColliderShape::Box {
                    half_extents: glam::Vec3::new(0.05, 5.0, 5.0),
                },
                ..Default::default()
            },
            glam::Vec3::ZERO,
        );
        world.insert_resource(pw);

        // Gravity along -X instead of -Y.
        world.insert_resource(crate::game_mode::GameModeConfig {
            gravity: glam::Vec3::new(-9.81, 0.0, 0.0),
            ..Default::default()
        });

        let grounded_entity = world.spawn((
            CharacterController::default(),
            Transform::from_translation(glam::Vec3::new(0.42, 0.0, 0.0)),
            Collider {
                shape: ColliderShape::Capsule {
                    half_height: 0.5,
                    radius: 0.3,
                },
                ..Default::default()
            },
        ));

        let falling_entity = world.spawn((
            CharacterController::default(),
            Transform::from_translation(glam::Vec3::new(0.8, 0.0, 0.0)),
            Collider {
                shape: ColliderShape::Capsule {
                    half_height: 0.5,
                    radius: 0.3,
                },
                ..Default::default()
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
    fn character_controller_system_buffers_jump_until_landing() {
        let mut world = World::new();
        press_key_and_insert(&mut world, forge_input::KeyCode::Space);

        let entity = spawn_controller_entity(&mut world, false);

        character_controller_system(&mut world);

        let vel = world.get::<Velocity>(entity).unwrap();
        assert!(
            vel.linear.y <= 0.0,
            "airborne buffered jump should not fire before landing, got y={}",
            vel.linear.y
        );
        let cc = world.get::<CharacterController>(entity).unwrap();
        assert!(
            cc.jump_buffer_timer > 0.0,
            "jump press should remain buffered while airborne"
        );

        world
            .get_mut::<CharacterController>(entity)
            .unwrap()
            .is_grounded = true;
        empty_input_and_insert(&mut world);

        character_controller_system(&mut world);

        let vel = world.get::<Velocity>(entity).unwrap();
        assert!(
            vel.linear.y > 0.0,
            "buffered jump should fire after landing, got y={}",
            vel.linear.y
        );
        let cc = world.get::<CharacterController>(entity).unwrap();
        assert_eq!(cc.jump_buffer_timer, 0.0);
        assert_eq!(cc.coyote_time_timer, 0.0);
        assert!(!cc.is_grounded);
    }

    #[test]
    fn character_controller_system_allows_coyote_time_jump() {
        let mut world = world_with_input_resources();

        let entity = world.spawn((
            CharacterController {
                is_grounded: true,
                ..Default::default()
            },
            Transform::default(),
            Velocity::default(),
        ));

        character_controller_system(&mut world);
        let cc = world.get::<CharacterController>(entity).unwrap();
        assert!(
            cc.coyote_time_timer > 0.0,
            "grounded frame should seed coyote time"
        );

        {
            let cc = world.get_mut::<CharacterController>(entity).unwrap();
            cc.is_grounded = false;
        }
        press_key_and_insert(&mut world, forge_input::KeyCode::Space);

        character_controller_system(&mut world);

        let vel = world.get::<Velocity>(entity).unwrap();
        assert!(
            vel.linear.y > 0.0,
            "coyote-time jump should fire shortly after leaving ground, got y={}",
            vel.linear.y
        );
    }

    #[test]
    fn character_controller_system_clears_downward_velocity_before_jump() {
        let mut world = world_with_input_resources();

        let entity = world.spawn((
            CharacterController {
                is_grounded: true,
                ..Default::default()
            },
            Transform::default(),
            Velocity::from_linear(glam::Vec3::new(0.0, -5.0, 0.0)),
        ));

        character_controller_system(&mut world);
        world
            .get_mut::<CharacterController>(entity)
            .unwrap()
            .is_grounded = false;
        *world.get_mut::<Velocity>(entity).unwrap() =
            Velocity::from_linear(glam::Vec3::new(0.0, -5.0, 0.0));
        press_key_and_insert(&mut world, forge_input::KeyCode::Space);

        character_controller_system(&mut world);

        let cc = world.get::<CharacterController>(entity).unwrap();
        let vel = world.get::<Velocity>(entity).unwrap();
        assert!(
            (vel.linear.y - cc.jump_force).abs() < 1e-4,
            "jump should clear downward velocity before impulse, got {:?}",
            vel.linear
        );
    }

    #[test]
    fn character_controller_system_consumes_buffer_to_prevent_airborne_double_jump() {
        let mut world = world_with_input_resources();

        let entity = spawn_controller_entity(&mut world, true);
        character_controller_system(&mut world);

        world
            .get_mut::<CharacterController>(entity)
            .unwrap()
            .is_grounded = false;
        press_key_and_insert(&mut world, forge_input::KeyCode::Space);
        character_controller_system(&mut world);

        let first_jump_y = world.get::<Velocity>(entity).unwrap().linear.y;
        let cc = world.get::<CharacterController>(entity).unwrap();
        assert_eq!(cc.jump_buffer_timer, 0.0);
        assert_eq!(cc.coyote_time_timer, 0.0);

        empty_input_and_insert(&mut world);
        character_controller_system(&mut world);

        let second_frame_y = world.get::<Velocity>(entity).unwrap().linear.y;
        assert!(
            second_frame_y < first_jump_y,
            "stale buffered input should not create an airborne double-jump: first={first_jump_y}, second={second_frame_y}"
        );
    }

    #[test]
    fn character_controller_system_zooms_third_person_camera_with_mouse_wheel() {
        let mut world = World::new();
        scroll_input_and_insert(&mut world, 2.0);

        let entity = world.spawn((
            CharacterController {
                camera_mode: CameraMode::ThirdPerson,
                camera_distance: 5.0,
                ..Default::default()
            },
            Transform::default(),
            Velocity::default(),
        ));

        character_controller_system(&mut world);

        let cc = world.get::<CharacterController>(entity).unwrap();
        assert!(
            cc.camera_distance < 5.0,
            "positive scroll should zoom third-person camera in"
        );

        scroll_input_and_insert(&mut world, -100.0);
        character_controller_system(&mut world);

        let cc = world.get::<CharacterController>(entity).unwrap();
        assert_eq!(cc.camera_distance, CharacterController::MAX_CAMERA_DISTANCE);
    }

    #[test]
    fn kinematic_position_jump_velocity_survives_physics_sync() {
        let mut world = World::new();
        press_key_and_insert(&mut world, forge_input::KeyCode::Space);
        world.insert_resource(PhysicsWorld::with_default_gravity());
        world.insert_resource(crate::systems::PhysicsActive);

        let entity = world.spawn((
            CharacterController {
                is_grounded: true,
                ..Default::default()
            },
            RigidBody {
                body_type: RigidBodyType::KinematicPositionBased,
                ..Default::default()
            },
            Collider {
                shape: ColliderShape::Capsule {
                    half_height: 0.5,
                    radius: 0.3,
                },
                ..Default::default()
            },
            Transform::default(),
            Velocity::default(),
        ));

        character_controller_system(&mut world);
        crate::systems::physics_update_system(&mut world);

        let vel = world.get::<Velocity>(entity).unwrap();
        assert!(
            vel.linear.y > 0.0,
            "position-kinematic physics sync should preserve jump velocity, got {:?}",
            vel.linear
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
