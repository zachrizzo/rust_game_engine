//! Rapier3D physics world wrapper.

use std::collections::HashMap;

use forge_ecs::Entity;
use glam::Vec3;
use rapier3d::prelude::*;

use crate::components::{Collider, ColliderShape, RigidBody, RigidBodyType as ForgeBodyType};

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
    pub gravity: Vector<f32>,
    pub integration_parameters: IntegrationParameters,
    pub physics_pipeline: PhysicsPipeline,
    pub island_manager: IslandManager,
    pub broad_phase: DefaultBroadPhase,
    pub narrow_phase: NarrowPhase,
    pub impulse_joint_set: ImpulseJointSet,
    pub multibody_joint_set: MultibodyJointSet,
    pub ccd_solver: CCDSolver,
    pub query_pipeline: QueryPipeline,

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
            gravity: vector![gravity.x, gravity.y, gravity.z],
            integration_parameters: IntegrationParameters::default(),
            physics_pipeline: PhysicsPipeline::new(),
            island_manager: IslandManager::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            impulse_joint_set: ImpulseJointSet::new(),
            multibody_joint_set: MultibodyJointSet::new(),
            ccd_solver: CCDSolver::new(),
            query_pipeline: QueryPipeline::new(),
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
        .translation(vector![position.x, position.y, position.z])
        .linear_damping(rb.linear_damping)
        .angular_damping(rb.angular_damping)
        .gravity_scale(rb.gravity_scale)
        .additional_mass(rb.mass)
        .build();

        let body_handle = self.rigid_body_set.insert(rapier_body);

        let rapier_collider = build_rapier_collider(collider);
        let collider_handle =
            self.collider_set
                .insert_with_parent(rapier_collider, body_handle, &mut self.rigid_body_set);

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
            &self.gravity,
            &self.integration_parameters,
            &mut self.island_manager,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.rigid_body_set,
            &mut self.collider_set,
            &mut self.impulse_joint_set,
            &mut self.multibody_joint_set,
            &mut self.ccd_solver,
            Some(&mut self.query_pipeline),
            &(),
            &(),
        );
    }

    /// Casts a ray and returns the first hit.
    pub fn raycast(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<RaycastHit> {
        let ray = Ray::new(
            point![origin.x, origin.y, origin.z],
            vector![direction.x, direction.y, direction.z],
        );

        self.query_pipeline
            .cast_ray(
                &self.rigid_body_set,
                &self.collider_set,
                &ray,
                max_distance,
                true,
                QueryFilter::default(),
            )
            .and_then(|(collider_handle, toi)| {
                let collider = self.collider_set.get(collider_handle)?;
                let body_handle = collider.parent()?;
                let entity = self.body_to_entity.get(&body_handle)?;

                let hit_point = ray.point_at(toi);
                let hit_normal = collider
                    .shape()
                    .cast_ray_and_get_normal(
                        collider.position(),
                        &ray,
                        max_distance,
                        true,
                    )
                    .map(|hit| hit.normal)
                    .unwrap_or(vector![0.0, 1.0, 0.0]);

                Some(RaycastHit {
                    entity: *entity,
                    point: Vec3::new(hit_point.x, hit_point.y, hit_point.z),
                    normal: Vec3::new(hit_normal.x, hit_normal.y, hit_normal.z),
                    distance: toi,
                })
            })
    }

    /// Gets the translation of a rigid body by entity.
    pub fn get_body_translation(&self, entity: Entity) -> Option<Vec3> {
        let handle = self.entity_to_body.get(&entity)?;
        let body = self.rigid_body_set.get(*handle)?;
        let t = body.translation();
        Some(Vec3::new(t.x, t.y, t.z))
    }

    /// Sets the translation of a rigid body by entity.
    pub fn set_body_translation(&mut self, entity: Entity, translation: Vec3) {
        if let Some(handle) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(*handle) {
                body.set_translation(vector![translation.x, translation.y, translation.z], true);
            }
        }
    }

    /// Gets the rotation of a rigid body by entity as a glam Quat.
    pub fn get_body_rotation(&self, entity: Entity) -> Option<glam::Quat> {
        let handle = self.entity_to_body.get(&entity)?;
        let body = self.rigid_body_set.get(*handle)?;
        let r = body.rotation();
        Some(glam::Quat::from_xyzw(r.i, r.j, r.k, r.w))
    }

    /// Applies a force to a rigid body.
    pub fn apply_force(&mut self, entity: Entity, force: Vec3) {
        if let Some(handle) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(*handle) {
                body.add_force(vector![force.x, force.y, force.z], true);
            }
        }
    }

    /// Applies an impulse to a rigid body.
    pub fn apply_impulse(&mut self, entity: Entity, impulse: Vec3) {
        if let Some(handle) = self.entity_to_body.get(&entity) {
            if let Some(body) = self.rigid_body_set.get_mut(*handle) {
                body.apply_impulse(vector![impulse.x, impulse.y, impulse.z], true);
            }
        }
    }

    /// Returns true if the given entity has a physics body.
    pub fn contains(&self, entity: Entity) -> bool {
        self.entity_to_body.contains_key(&entity)
    }
}

/// Builds a rapier collider from our Collider component.
fn build_rapier_collider(collider: &Collider) -> rapier3d::prelude::Collider {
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
