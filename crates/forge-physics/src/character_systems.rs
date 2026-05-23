//! Physics-level character helpers.
//!
//! This module contains only physics-primitive systems that do not consume
//! player input:
//!
//! - [`ground_detection_system`] — raycast-based ground probe.
//!
//! The higher-level gameplay controller that reads input and drives movement
//! has been extracted to `forge_gameplay::controllers::fps::character_controller_system`.

use forge_ecs::{QueryState, World};
use forge_math::Transform;

use crate::character_controller::CharacterController;
use crate::components::{Collider, ColliderShape};
use crate::physics_world::{DEFAULT_GRAVITY, PhysicsWorld};

/// Read the gravity vector from the world's `GameModeConfig` resource,
/// falling back to [`DEFAULT_GRAVITY`] when the resource is absent.
fn read_gravity(world: &World) -> glam::Vec3 {
    world
        .resource::<crate::game_mode::GameModeConfig>()
        .map(|config| config.gravity)
        .unwrap_or(DEFAULT_GRAVITY)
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
    use crate::components::{RigidBody, RigidBodyType};

    #[test]
    fn ground_detection_system_no_panic_on_empty_world() {
        let mut world = World::new();
        ground_detection_system(&mut world);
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
}
