//! Rapier3D physics world wrapper.

use std::collections::HashMap;

use forge_ecs::Entity;
use glam::Vec3;
use rapier3d::prelude::*;

use crate::components::{Collider, ColliderShape, RigidBody, RigidBodyType as ForgeBodyType};

/// Earth-gravity constant used by [`PhysicsWorld::with_default_gravity`] and
/// [`crate::game_mode::GameModeConfig`].
pub const DEFAULT_GRAVITY: Vec3 = Vec3::new(0.0, -9.81, 0.0);

/// Convert our glam Vec3 to rapier's Vector type.
fn to_rapier_vec(v: Vec3) -> rapier3d::math::Vector {
    rapier3d::math::Vector::new(v.x, v.y, v.z)
}

/// Convert rapier's Vector type to our glam Vec3.
fn from_rapier_vec(v: rapier3d::math::Vector) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

/// Result of a raycast query.
#[derive(Debug, Clone)]
pub struct RaycastHit {
    pub entity: Entity,
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f32,
}

/// Wraps the Rapier3D physics simulation state.
pub struct PhysicsWorld {
    pub rigid_body_set: RigidBodySet,
    pub collider_set: ColliderSet,
    gravity: rapier3d::math::Vector,
    pub integration_parameters: IntegrationParameters,
    pub physics_pipeline: PhysicsPipeline,
    pub island_manager: IslandManager,
    pub broad_phase: BroadPhaseBvh,
    pub narrow_phase: NarrowPhase,
    pub impulse_joint_set: ImpulseJointSet,
    pub multibody_joint_set: MultibodyJointSet,
    pub ccd_solver: CCDSolver,

    /// Maps ECS entities to Rapier rigid body handles.
    pub entity_to_body: HashMap<Entity, RigidBodyHandle>,
    /// Maps Rapier rigid body handles back to ECS entities.
    pub body_to_entity: HashMap<RigidBodyHandle, Entity>,
    /// Maps ECS entities to Rapier collider handles.
    pub entity_to_collider: HashMap<Entity, ColliderHandle>,
}

impl PhysicsWorld {
    /// Creates a new physics world with the given gravity.
    pub fn new(gravity: Vec3) -> Self {
        Self {
            rigid_body_set: RigidBodySet::new(),
            collider_set: ColliderSet::new(),
            gravity: to_rapier_vec(gravity),
            integration_parameters: IntegrationParameters::default(),
            physics_pipeline: PhysicsPipeline::new(),
            island_manager: IslandManager::new(),
            broad_phase: BroadPhaseBvh::new(),
            narrow_phase: NarrowPhase::new(),
            impulse_joint_set: ImpulseJointSet::new(),
            multibody_joint_set: MultibodyJointSet::new(),
            ccd_solver: CCDSolver::new(),
            entity_to_body: HashMap::new(),
            body_to_entity: HashMap::new(),
            entity_to_collider: HashMap::new(),
        }
    }

    /// Creates a default physics world with Earth gravity (0, -9.81, 0).
    pub fn with_default_gravity() -> Self {
        Self::new(Vec3::new(0.0, -9.81, 0.0))
    }

    /// Inserts a rigid body and collider for an entity.
    pub fn insert_entity(
        &mut self,
        entity: Entity,
        rb: &RigidBody,
        collider: &Collider,
        position: Vec3,
    ) {
        let rapier_body = match rb.body_type {
            ForgeBodyType::Dynamic => RigidBodyBuilder::dynamic(),
            ForgeBodyType::Fixed => RigidBodyBuilder::fixed(),
            ForgeBodyType::KinematicPositionBased => RigidBodyBuilder::kinematic_position_based(),
            ForgeBodyType::KinematicVelocityBased => RigidBodyBuilder::kinematic_velocity_based(),
        }
        .translation(to_rapier_vec(position))
        .linear_damping(rb.linear_damping)
        .angular_damping(rb.angular_damping)
        .gravity_scale(rb.gravity_scale)
        .additional_mass(rb.mass)
        .build();

        let body_handle = self.rigid_body_set.insert(rapier_body);

        let rapier_collider = build_rapier_collider(collider);
        let collider_handle = self.collider_set.insert_with_parent(
            rapier_collider,
            body_handle,
            &mut self.rigid_body_set,
        );

        self.entity_to_body.insert(entity, body_handle);
        self.body_to_entity.insert(body_handle, entity);
        self.entity_to_collider.insert(entity, collider_handle);
    }

    /// Removes a physics entity from the simulation.
    pub fn remove_entity(&mut self, entity: Entity) {
        if let Some(body_handle) = self.entity_to_body.remove(&entity) {
            self.body_to_entity.remove(&body_handle);
            self.rigid_body_set.remove(
                body_handle,
                &mut self.island_manager,
                &mut self.collider_set,
                &mut self.impulse_joint_set,
                &mut self.multibody_joint_set,
                true,
            );
        }
        self.entity_to_collider.remove(&entity);
    }

    /// Advances the physics simulation by one step.
    pub fn step(&mut self) {
        self.physics_pipeline.step(
            self.gravity,
            &self.integration_parameters,
            &mut self.island_manager,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.rigid_body_set,
            &mut self.collider_set,
            &mut self.impulse_joint_set,
            &mut self.multibody_joint_set,
            &mut self.ccd_solver,
            &(),
            &(),
        );
    }

    /// Updates the world gravity used for subsequent simulation steps.
    pub fn set_gravity(&mut self, gravity: Vec3) {
        self.gravity = to_rapier_vec(gravity);
    }

    /// Returns the current world gravity.
    pub fn gravity(&self) -> Vec3 {
        from_rapier_vec(self.gravity)
    }

    /// Casts a ray and returns the first hit.
    pub fn raycast(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<RaycastHit> {
        let ray = rapier3d::geometry::Ray::new(to_rapier_vec(origin), to_rapier_vec(direction));

        let query_pipeline = self.broad_phase.as_query_pipeline(
            self.narrow_phase.query_dispatcher(),
            &self.rigid_body_set,
            &self.collider_set,
            QueryFilter::default(),
        );

        query_pipeline
            .cast_ray(&ray, max_distance, true)
            .and_then(|(collider_handle, toi)| {
                let collider = self.collider_set.get(collider_handle)?;
                let body_handle = collider.parent()?;
                let entity = self.body_to_entity.get(&body_handle)?;

                let hit_point = ray.point_at(toi);
                let default_normal = to_rapier_vec(Vec3::Y);
                let hit_normal = collider
                    .shape()
                    .cast_ray_and_get_normal(collider.position(), &ray, max_distance, true)
                    .map(|hit| hit.normal)
                    .unwrap_or(default_normal);

                Some(RaycastHit {
                    entity: *entity,
                    point: from_rapier_vec(hit_point),
                    normal: from_rapier_vec(hit_normal),
                    distance: toi,
                })
            })
    }

    /// Gets the translation of a rigid body by entity.
    pub fn get_body_translation(&self, entity: Entity) -> Option<Vec3> {
        let handle = self.entity_to_body.get(&entity)?;
        let body = self.rigid_body_set.get(*handle)?;
        Some(from_rapier_vec(body.translation()))
    }

    /// Sets the translation of a rigid body by entity.
    pub fn set_body_translation(&mut self, entity: Entity, translation: Vec3) {
        if let Some(handle) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(*handle) {
                body.set_translation(to_rapier_vec(translation), true);
            }
        }
    }

    /// Sets the rotation of a rigid body by entity.
    pub fn set_body_rotation(&mut self, entity: Entity, rotation: glam::Quat) {
        if let Some(handle) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(*handle) {
                let rotation = rapier3d::math::Rotation::from_xyzw(
                    rotation.x, rotation.y, rotation.z, rotation.w,
                );
                body.set_rotation(rotation, true);
            }
        }
    }

    /// Sets the linear velocity of a rigid body by entity.
    pub fn set_body_linvel(&mut self, entity: Entity, linvel: Vec3) {
        if let Some(handle) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(*handle) {
                body.set_linvel(to_rapier_vec(linvel), true);
            }
        }
    }

    /// Sets the angular velocity of a rigid body by entity.
    pub fn set_body_angvel(&mut self, entity: Entity, angvel: Vec3) {
        if let Some(handle) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(*handle) {
                body.set_angvel(to_rapier_vec(angvel), true);
            }
        }
    }

    /// Gets the rotation of a rigid body by entity as a glam Quat.
    pub fn get_body_rotation(&self, entity: Entity) -> Option<glam::Quat> {
        let handle = self.entity_to_body.get(&entity)?;
        let body = self.rigid_body_set.get(*handle)?;
        let r = body.rotation();
        Some(glam::Quat::from_xyzw(r.x, r.y, r.z, r.w))
    }

    /// Applies a force to a rigid body.
    pub fn apply_force(&mut self, entity: Entity, force: Vec3) {
        if let Some(handle) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(*handle) {
                body.add_force(to_rapier_vec(force), true);
            }
        }
    }

    /// Applies a torque to a rigid body.
    pub fn apply_torque(&mut self, entity: Entity, torque: Vec3) {
        if let Some(handle) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(*handle) {
                body.add_torque(to_rapier_vec(torque), true);
            }
        }
    }

    /// Applies an impulse to a rigid body.
    pub fn apply_impulse(&mut self, entity: Entity, impulse: Vec3) {
        if let Some(handle) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(*handle) {
                body.apply_impulse(to_rapier_vec(impulse), true);
            }
        }
    }

    /// Applies a torque impulse to a rigid body.
    pub fn apply_torque_impulse(&mut self, entity: Entity, torque_impulse: Vec3) {
        if let Some(handle) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(*handle) {
                body.apply_torque_impulse(to_rapier_vec(torque_impulse), true);
            }
        }
    }

    /// Returns true if the given entity has a physics body.
    pub fn contains(&self, entity: Entity) -> bool {
        self.entity_to_body.contains_key(&entity)
    }
}

/// Builds a rapier collider from our Collider component.
fn build_rapier_collider(collider: &Collider) -> rapier3d::geometry::Collider {
    let shape: SharedShape = match &collider.shape {
        ColliderShape::Ball { radius } => SharedShape::ball(*radius),
        ColliderShape::Box { half_extents } => {
            SharedShape::cuboid(half_extents.x, half_extents.y, half_extents.z)
        }
        ColliderShape::Capsule {
            half_height,
            radius,
        } => SharedShape::capsule_y(*half_height, *radius),
        ColliderShape::Cylinder {
            half_height,
            radius,
        } => SharedShape::cylinder(*half_height, *radius),
    };

    ColliderBuilder::new(shape)
        .friction(collider.friction)
        .restitution(collider.restitution)
        .sensor(collider.is_sensor)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physics_world_insert_and_step() {
        let mut world = PhysicsWorld::with_default_gravity();
        let entity = Entity::from_raw_parts(0, 0);

        let rb = RigidBody::default();
        let collider = Collider {
            shape: ColliderShape::Ball { radius: 1.0 },
            ..Default::default()
        };

        world.insert_entity(entity, &rb, &collider, Vec3::new(0.0, 10.0, 0.0));
        assert!(world.contains(entity));

        let pos_before = world.get_body_translation(entity).unwrap();
        assert_eq!(pos_before.y, 10.0);

        // Step the simulation a few times — body should fall due to gravity.
        for _ in 0..60 {
            world.step();
        }

        let pos_after = world.get_body_translation(entity).unwrap();
        assert!(
            pos_after.y < pos_before.y,
            "Body should have fallen: before={}, after={}",
            pos_before.y,
            pos_after.y
        );
    }

    #[test]
    fn physics_world_remove_entity() {
        let mut world = PhysicsWorld::with_default_gravity();
        let entity = Entity::from_raw_parts(1, 0);

        world.insert_entity(
            entity,
            &RigidBody::default(),
            &Collider::default(),
            Vec3::ZERO,
        );
        assert!(world.contains(entity));

        world.remove_entity(entity);
        assert!(!world.contains(entity));
    }

    #[test]
    fn set_body_linvel_moves_kinematic_body() {
        let mut world = PhysicsWorld::with_default_gravity();
        let entity = Entity::from_raw_parts(10, 0);
        let rb = RigidBody {
            body_type: ForgeBodyType::KinematicVelocityBased,
            ..Default::default()
        };
        let collider = Collider {
            shape: ColliderShape::Ball { radius: 0.5 },
            ..Default::default()
        };
        world.insert_entity(entity, &rb, &collider, Vec3::ZERO);
        world.set_body_linvel(entity, Vec3::new(10.0, 0.0, 0.0));
        for _ in 0..60 {
            world.step();
        }
        let pos = world.get_body_translation(entity).unwrap();
        assert!(pos.x > 0.0, "Kinematic body should have moved: x={}", pos.x);
    }

    #[test]
    fn physics_world_fixed_body_stays() {
        let mut world = PhysicsWorld::with_default_gravity();
        let entity = Entity::from_raw_parts(2, 0);

        let rb = RigidBody {
            body_type: ForgeBodyType::Fixed,
            ..Default::default()
        };
        let collider = Collider {
            shape: ColliderShape::Box {
                half_extents: Vec3::new(10.0, 0.5, 10.0),
            },
            ..Default::default()
        };

        world.insert_entity(entity, &rb, &collider, Vec3::ZERO);

        for _ in 0..60 {
            world.step();
        }

        let pos = world.get_body_translation(entity).unwrap();
        assert_eq!(pos, Vec3::ZERO, "Fixed body should not move");
    }
}
