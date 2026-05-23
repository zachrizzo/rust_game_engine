//! Rapier3D physics world wrapper.

use std::collections::HashMap;

use forge_ecs::Entity;
use glam::Vec3;
use rapier3d::prelude::*;

use crate::components::{Collider, RigidBody};

/// Standard Earth gravity vector (0, -9.81, 0).
///
/// Used as the canonical default across the entire physics crate — spawn
/// helpers, `GameModeConfig::default()`, `PhysicsWorld::with_default_gravity()`,
/// and fallback paths in the character controller systems.
pub const DEFAULT_GRAVITY: Vec3 = Vec3::new(0.0, -9.81, 0.0);

/// Convert our glam Vec3 to rapier's Vector type.
pub(crate) fn to_rapier_vec(v: Vec3) -> rapier3d::math::Vector {
    rapier3d::math::Vector::new(v.x, v.y, v.z)
}

/// Convert rapier's Vector type to our glam Vec3.
pub(crate) fn from_rapier_vec(v: rapier3d::math::Vector) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

/// Convert a glam Quat to rapier's Rotation type.
pub(crate) fn to_rapier_quat(q: glam::Quat) -> rapier3d::math::Rotation {
    rapier3d::math::Rotation::from_xyzw(q.x, q.y, q.z, q.w)
}

/// Convert rapier's Rotation type to our glam Quat.
pub(crate) fn from_rapier_quat(r: &rapier3d::math::Rotation) -> glam::Quat {
    glam::Quat::from_xyzw(r.x, r.y, r.z, r.w)
}

/// DRY FIX #1: Generates a `get_body_*` method that reads a Vec3 property
/// from a Rapier rigid body via the `with_body` helper.
macro_rules! impl_get_body_vec3 {
    ($(#[doc = $doc:expr])* $name:ident, $rapier_getter:ident) => {
        $(#[doc = $doc])*
        pub fn $name(&self, entity: Entity) -> Option<Vec3> {
            self.with_body(entity, |body| from_rapier_vec(body.$rapier_getter()))
        }
    };
}

/// DRY FIX #2: Generates a `set_body_*` method that writes a Vec3 property
/// on a Rapier rigid body via the `with_body_mut` helper.
macro_rules! impl_set_body_vec3 {
    ($(#[doc = $doc:expr])* $name:ident, $rapier_setter:ident) => {
        $(#[doc = $doc])*
        pub fn $name(&mut self, entity: Entity, value: Vec3) {
            self.with_body_mut(entity, |body| {
                body.$rapier_setter(to_rapier_vec(value), true);
            });
        }
    };
}

/// DRY FIX #3: Generates an `apply_*` method that applies a Vec3 force or
/// impulse to a Rapier rigid body via the `with_body_mut` helper.
macro_rules! impl_apply_body_vec3 {
    ($(#[doc = $doc:expr])* $name:ident, $rapier_method:ident) => {
        $(#[doc = $doc])*
        pub fn $name(&mut self, entity: Entity, value: Vec3) {
            self.with_body_mut(entity, |body| {
                body.$rapier_method(to_rapier_vec(value), true);
            });
        }
    };
}

/// Result of a raycast query.
#[derive(Debug, Clone)]
pub struct RaycastHit {
    pub entity: Entity,
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f32,
}

/// Snapshot of a rigid body's kinematic state (position + velocity).
///
/// Returned by [`PhysicsWorld::get_body_state`] for efficient bulk readback.
#[derive(Debug, Clone)]
pub struct BodyState {
    pub translation: Vec3,
    pub rotation: glam::Quat,
    pub linvel: Vec3,
    pub angvel: Vec3,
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

    /// Handle of the freestanding static ground-plane collider inserted during
    /// play mode.  `None` when play mode is not active.
    ground_plane_handle: Option<ColliderHandle>,

    /// Freestanding trimesh colliders for voxel terrain chunks, keyed by
    /// chunk grid position.  Populated during play mode; cleared on stop.
    chunk_colliders: HashMap<glam::IVec3, ColliderHandle>,
}

impl PhysicsWorld {
    fn refresh_query_broad_phase(
        &mut self,
        modified_colliders: &[ColliderHandle],
        removed_colliders: &[ColliderHandle],
    ) {
        if modified_colliders.is_empty() && removed_colliders.is_empty() {
            return;
        }

        let mut events = Vec::new();
        self.broad_phase.update(
            &self.integration_parameters,
            &self.collider_set,
            &self.rigid_body_set,
            modified_colliders,
            removed_colliders,
            &mut events,
        );
    }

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
            ground_plane_handle: None,
            chunk_colliders: HashMap::new(),
        }
    }

    /// Creates a default physics world with Earth gravity (0, -9.81, 0).
    pub fn with_default_gravity() -> Self {
        Self::new(DEFAULT_GRAVITY)
    }

    /// Look up an entity's rigid body (immutable) and apply a closure to it.
    ///
    /// Returns `None` if the entity has no physics body.
    fn with_body<R>(
        &self,
        entity: Entity,
        f: impl FnOnce(&rapier3d::dynamics::RigidBody) -> R,
    ) -> Option<R> {
        let handle = self.entity_to_body.get(&entity)?;
        let body = self.rigid_body_set.get(*handle)?;
        Some(f(body))
    }

    /// Look up an entity's rigid body (mutable) and apply a closure to it.
    ///
    /// Does nothing if the entity has no physics body.
    fn with_body_mut(
        &mut self,
        entity: Entity,
        f: impl FnOnce(&mut rapier3d::dynamics::RigidBody),
    ) {
        let Some(handle) = self.entity_to_body.get(&entity).copied() else {
            return;
        };
        if let Some(body) = self.rigid_body_set.get_mut(handle) {
            f(body);
        }
    }

    /// Inserts a rigid body and collider for an entity.
    pub fn insert_entity(
        &mut self,
        entity: Entity,
        rb: &RigidBody,
        collider: &Collider,
        position: Vec3,
    ) {
        self.insert_entity_with_rotation(entity, rb, collider, position, glam::Quat::IDENTITY);
    }

    /// Inserts a rigid body and collider for an entity with an initial rotation.
    pub fn insert_entity_with_rotation(
        &mut self,
        entity: Entity,
        rb: &RigidBody,
        collider: &Collider,
        position: Vec3,
        rotation: glam::Quat,
    ) {
        let rapier_body = rb
            .body_type
            .to_rapier_builder()
            .pose(rapier3d::math::Pose::from_parts(
                to_rapier_vec(position),
                to_rapier_quat(rotation),
            ))
            .linear_damping(rb.linear_damping)
            .angular_damping(rb.angular_damping)
            .gravity_scale(rb.gravity_scale)
            .build();

        let body_handle = self.rigid_body_set.insert(rapier_body);

        let rapier_collider = collider.to_rapier_collider_with_mass(rb.mass);
        let collider_handle = self.collider_set.insert_with_parent(
            rapier_collider,
            body_handle,
            &mut self.rigid_body_set,
        );

        self.entity_to_body.insert(entity, body_handle);
        self.body_to_entity.insert(body_handle, entity);
        self.entity_to_collider.insert(entity, collider_handle);
        self.refresh_query_broad_phase(&[collider_handle], &[]);
    }

    /// Removes a physics entity from the simulation.
    pub fn remove_entity(&mut self, entity: Entity) {
        let removed_collider = self.entity_to_collider.get(&entity).copied();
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
        if let Some(collider_handle) = removed_collider {
            self.refresh_query_broad_phase(&[], &[collider_handle]);
        }
    }

    /// Sweep a kinematic capsule through the world, clamping movement to
    /// collisions. Wraps Rapier's `KinematicCharacterController::move_shape`
    /// so the caller doesn't have to reconstruct the controller and
    /// QueryPipeline on every call.
    ///
    /// Returns `(effective_translation, grounded)`. Apply the translation to
    /// the character's Transform directly — do NOT let Rapier integrate
    /// `velocity * dt` on top of it (set the body to `KinematicPositionBased`
    /// for this reason).
    ///
    /// The controller handles:
    /// - Shape-cast sweep (no tunneling)
    /// - Wall-slide (velocity perpendicular to wall is cancelled; parallel
    ///   component slides)
    /// - Slope climbing up to 45° by default
    /// - Ground snap (small drops keep you grounded)
    pub fn move_character(
        &self,
        character_pos: Vec3,
        character_rot: glam::Quat,
        capsule_half_height: f32,
        capsule_radius: f32,
        desired_translation: Vec3,
        dt: f32,
        up_direction: Vec3,
        max_slope_angle_radians: f32,
        exclude_body: Option<RigidBodyHandle>,
    ) -> (Vec3, bool) {
        use rapier3d::control::{CharacterLength, KinematicCharacterController};

        let shape = rapier3d::geometry::SharedShape::capsule_y(capsule_half_height, capsule_radius);

        // Pose = translation + rotation. Rapier 3D uses nalgebra Isometry3<f32>.
        let translation = to_rapier_vec(character_pos);
        let rotation_quat = to_rapier_quat(character_rot);
        let pose = rapier3d::math::Pose::from_parts(translation, rotation_quat);

        let filter = match exclude_body {
            Some(h) => QueryFilter::default().exclude_rigid_body(h),
            None => QueryFilter::default(),
        };

        let query_pipeline = self.broad_phase.as_query_pipeline(
            self.narrow_phase.query_dispatcher(),
            &self.rigid_body_set,
            &self.collider_set,
            filter,
        );

        let up = up_direction.normalize_or_zero();
        let slope_angle = max_slope_angle_radians.clamp(0.0, std::f32::consts::FRAC_PI_2);
        let controller = KinematicCharacterController {
            up: to_rapier_vec(if up.length_squared() > 0.0 {
                up
            } else {
                Vec3::Y
            }),
            max_slope_climb_angle: slope_angle,
            min_slope_slide_angle: slope_angle,
            snap_to_ground: Some(CharacterLength::Absolute(0.1)),
            ..KinematicCharacterController::default()
        };

        let effective = controller.move_shape(
            dt,
            &query_pipeline,
            shape.as_ref(),
            &pose,
            to_rapier_vec(desired_translation),
            |_collision| {
                // No per-collision callback needed. Could emit events here
                // later (e.g. for sound on wall impact) if desired.
            },
        );

        (from_rapier_vec(effective.translation), effective.grounded)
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

    /// Insert a static, freestanding half-space (infinite flat plane) at the
    /// given height along the Y axis, facing upward.  The collider is NOT tied
    /// to any ECS entity — it exists purely in Rapier as a static obstacle.
    ///
    /// Only one ground plane is tracked.  Calling this again replaces the
    /// previous one.  Call [`remove_ground_plane`] to tear it down.
    pub fn add_static_halfspace_floor(&mut self, y: f32) {
        // Remove any previous ground plane first.
        self.remove_ground_plane();

        // rapier3d 0.32 uses glam::Vec3 as Vector, which doesn't implement
        // nalgebra's Normed. Use new_unchecked with a pre-normalised vector.
        let up = rapier3d::math::Vector::Y; // (0, 1, 0) — already unit-length
        // Vec3::Y has length 1.0 so the unit-length invariant is upheld.
        let normal = rapier3d::na::Unit::new_unchecked(up);
        let collider = rapier3d::prelude::ColliderBuilder::halfspace(normal)
            .translation(rapier3d::math::Vector::new(0.0, y, 0.0))
            .friction(0.7)
            .restitution(0.0)
            .build();

        let handle = self.collider_set.insert(collider);
        self.ground_plane_handle = Some(handle);
        self.refresh_query_broad_phase(&[handle], &[]);
        tracing::debug!("Inserted static ground plane at Y={}", y);
    }

    /// Remove the freestanding ground-plane collider added by
    /// [`add_static_halfspace_floor`], if one exists.
    pub fn remove_ground_plane(&mut self) {
        if let Some(handle) = self.ground_plane_handle.take() {
            self.collider_set.remove(
                handle,
                &mut self.island_manager,
                &mut self.rigid_body_set,
                false,
            );
            self.refresh_query_broad_phase(&[], &[handle]);
            tracing::debug!("Removed static ground plane");
        }
    }

    /// Register (or replace) a freestanding trimesh collider for a voxel chunk.
    ///
    /// `vertices` are world-space positions as raw `[f32; 3]` arrays (avoids
    /// glam-version mismatches across crates); `indices` are groups of three
    /// vertex indices forming triangles.  An empty `vertices` slice removes
    /// any existing collider for that chunk without inserting a new one (i.e.
    /// the chunk became air).
    pub fn insert_chunk_trimesh(
        &mut self,
        chunk_pos: glam::IVec3,
        vertices: Vec<[f32; 3]>,
        indices: Vec<[u32; 3]>,
    ) {
        // Remove any stale collider for this chunk first.
        self.remove_chunk_collider(chunk_pos);

        if vertices.is_empty() || indices.is_empty() {
            return;
        }

        let rapier_verts: Vec<rapier3d::math::Vector> = vertices
            .into_iter()
            .map(|[x, y, z]| rapier3d::math::Vector::new(x, y, z))
            .collect();

        match rapier3d::prelude::ColliderBuilder::trimesh(rapier_verts, indices) {
            Ok(builder) => {
                let collider = builder.friction(0.8).restitution(0.0).build();
                let handle = self.collider_set.insert(collider);
                self.chunk_colliders.insert(chunk_pos, handle);
                self.refresh_query_broad_phase(&[handle], &[]);
            }
            Err(e) => {
                tracing::warn!("Trimesh build failed for chunk {:?}: {:?}", chunk_pos, e);
            }
        }
    }

    /// Remove the trimesh collider for a single voxel chunk.
    pub fn remove_chunk_collider(&mut self, chunk_pos: glam::IVec3) {
        if let Some(handle) = self.chunk_colliders.remove(&chunk_pos) {
            self.collider_set.remove(
                handle,
                &mut self.island_manager,
                &mut self.rigid_body_set,
                false,
            );
            self.refresh_query_broad_phase(&[], &[handle]);
        }
    }

    /// Remove all voxel chunk trimesh colliders (call on play mode exit).
    pub fn clear_chunk_colliders(&mut self) {
        let handles: Vec<ColliderHandle> = self.chunk_colliders.values().copied().collect();
        for &handle in &handles {
            self.collider_set.remove(
                handle,
                &mut self.island_manager,
                &mut self.rigid_body_set,
                false,
            );
        }
        self.chunk_colliders.clear();
        self.refresh_query_broad_phase(&[], &handles);
        tracing::debug!("Cleared all voxel chunk colliders");
    }

    /// Updates the world gravity used for subsequent simulation steps.
    pub fn set_gravity(&mut self, gravity: Vec3) {
        self.gravity = to_rapier_vec(gravity);
    }

    /// Returns the current world gravity.
    pub fn gravity(&self) -> Vec3 {
        from_rapier_vec(self.gravity)
    }

    /// Look up the Rapier rigid-body handle for an ECS entity.
    pub fn body_handle_for_entity(&self, entity: Entity) -> Option<RigidBodyHandle> {
        self.entity_to_body.get(&entity).copied()
    }

    /// Casts a ray and returns the distance to the first hit, including
    /// freestanding static colliders (e.g. the ground plane) that have no
    /// parent rigid body.  Returns `None` when nothing is hit.
    ///
    /// Pass `exclude_body` to skip a specific rigid body (e.g. the caster's
    /// own collider) so it doesn't report a self-intersection hit.
    ///
    /// Use this for simple "does anything block this ray?" queries such as
    /// ground detection.
    pub fn cast_ray_distance(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        exclude_body: Option<RigidBodyHandle>,
    ) -> Option<f32> {
        let direction = direction.normalize_or_zero();
        if direction.length_squared() == 0.0 || max_distance <= 0.0 {
            return None;
        }
        let ray = rapier3d::geometry::Ray::new(to_rapier_vec(origin), to_rapier_vec(direction));

        let filter = match exclude_body {
            Some(handle) => QueryFilter::default().exclude_rigid_body(handle),
            None => QueryFilter::default(),
        };

        let query_pipeline = self.broad_phase.as_query_pipeline(
            self.narrow_phase.query_dispatcher(),
            &self.rigid_body_set,
            &self.collider_set,
            filter,
        );

        query_pipeline
            .cast_ray(&ray, max_distance, true)
            .map(|(_handle, toi)| toi)
    }

    /// Casts a ray and returns the first hit against an entity-backed collider.
    ///
    /// Freestanding static colliders (no parent rigid body, e.g. the static
    /// ground plane) are not returned by this method — use
    /// [`cast_ray_distance`] instead when you only need to know if something
    /// was hit.
    pub fn raycast(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<RaycastHit> {
        let direction = direction.normalize_or_zero();
        if direction.length_squared() == 0.0 || max_distance <= 0.0 {
            return None;
        }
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

    // ── DRY FIX #1: Vec3 getters via macro ─────────────────────────────
    impl_get_body_vec3! {
        /// Gets the translation of a rigid body by entity.
        get_body_translation, translation
    }
    impl_get_body_vec3! {
        /// Gets the linear velocity of a rigid body by entity.
        get_body_linvel, linvel
    }
    impl_get_body_vec3! {
        /// Gets the angular velocity of a rigid body by entity.
        get_body_angvel, angvel
    }

    /// Gets the rotation of a rigid body by entity as a glam Quat.
    pub fn get_body_rotation(&self, entity: Entity) -> Option<glam::Quat> {
        self.with_body(entity, |body| from_rapier_quat(body.rotation()))
    }

    // ── DRY FIX #2: Vec3 setters via macro ─────────────────────────────
    impl_set_body_vec3! {
        /// Sets the translation of a rigid body by entity.
        set_body_translation, set_translation
    }
    impl_set_body_vec3! {
        /// Sets the linear velocity of a rigid body by entity.
        set_body_linvel, set_linvel
    }
    impl_set_body_vec3! {
        /// Sets the angular velocity of a rigid body by entity.
        set_body_angvel, set_angvel
    }

    /// Sets the rotation of a rigid body by entity.
    pub fn set_body_rotation(&mut self, entity: Entity, rotation: glam::Quat) {
        self.with_body_mut(entity, |body| {
            body.set_rotation(to_rapier_quat(rotation), true);
        });
    }

    /// Snapshot of a rigid body's full kinematic state.
    ///
    /// Returned by [`get_body_state`] so callers can read translation,
    /// rotation, and velocities in a single lookup instead of four
    /// separate `with_body` calls.
    pub fn get_body_state(&self, entity: Entity) -> Option<BodyState> {
        self.with_body(entity, |body| BodyState {
            translation: from_rapier_vec(body.translation()),
            rotation: from_rapier_quat(body.rotation()),
            linvel: from_rapier_vec(body.linvel()),
            angvel: from_rapier_vec(body.angvel()),
        })
    }

    // ── DRY FIX #3: Force/impulse application via macro ───────────────
    impl_apply_body_vec3! {
        /// Applies a force to a rigid body.
        apply_force, add_force
    }
    impl_apply_body_vec3! {
        /// Applies a torque to a rigid body.
        apply_torque, add_torque
    }
    impl_apply_body_vec3! {
        /// Applies an impulse to a rigid body.
        apply_impulse, apply_impulse
    }
    impl_apply_body_vec3! {
        /// Applies a torque impulse to a rigid body.
        apply_torque_impulse, apply_torque_impulse
    }

    /// Applies both a force and torque to a rigid body in a single lookup.
    ///
    /// DRY FIX #5: Avoids the duplicated `apply_force` + `apply_torque`
    /// call pairs that appear in `step_physics`.
    pub fn apply_force_and_torque(&mut self, entity: Entity, force: Vec3, torque: Vec3) {
        self.with_body_mut(entity, |body| {
            body.add_force(to_rapier_vec(force), true);
            body.add_torque(to_rapier_vec(torque), true);
        });
    }

    /// Applies both an impulse and torque impulse to a rigid body in a single lookup.
    ///
    /// DRY FIX #5: Avoids the duplicated `apply_impulse` + `apply_torque_impulse`
    /// call pairs that appear in `step_physics`.
    pub fn apply_impulse_and_torque_impulse(
        &mut self,
        entity: Entity,
        impulse: Vec3,
        torque_impulse: Vec3,
    ) {
        self.with_body_mut(entity, |body| {
            body.apply_impulse(to_rapier_vec(impulse), true);
            body.apply_torque_impulse(to_rapier_vec(torque_impulse), true);
        });
    }

    /// Returns true if the given entity has a physics body.
    pub fn contains(&self, entity: Entity) -> bool {
        self.entity_to_body.contains_key(&entity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Thread-safe counter that provides unique entity indices for physics tests.
    /// Avoids the scattered `Entity::from_raw_parts(N, 0)` magic numbers.
    static NEXT_TEST_INDEX: AtomicU32 = AtomicU32::new(0);

    fn test_entity() -> Entity {
        Entity::from_raw_parts(NEXT_TEST_INDEX.fetch_add(1, Ordering::Relaxed), 0)
    }

    #[test]
    fn physics_world_insert_and_step() {
        let mut world = PhysicsWorld::with_default_gravity();
        let entity = test_entity();

        world.insert_entity(
            entity,
            &RigidBody::default(),
            &Collider::unit_ball(),
            Vec3::new(0.0, 10.0, 0.0),
        );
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
        let entity = test_entity();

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
        use crate::components::RigidBodyType;
        let mut world = PhysicsWorld::with_default_gravity();
        let entity = test_entity();
        let rb = RigidBody {
            body_type: RigidBodyType::KinematicVelocityBased,
            ..Default::default()
        };
        world.insert_entity(entity, &rb, &Collider::unit_ball(), Vec3::ZERO);
        world.set_body_linvel(entity, Vec3::new(10.0, 0.0, 0.0));
        for _ in 0..60 {
            world.step();
        }
        let pos = world.get_body_translation(entity).unwrap();
        assert!(pos.x > 0.0, "Kinematic body should have moved: x={}", pos.x);
    }

    #[test]
    fn physics_world_fixed_body_stays() {
        use crate::components::{ColliderShape, RigidBodyType};
        let mut world = PhysicsWorld::with_default_gravity();
        let entity = test_entity();

        let rb = RigidBody {
            body_type: RigidBodyType::Fixed,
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

    #[test]
    fn rigid_body_mass_is_final_mass() {
        let mut world = PhysicsWorld::with_default_gravity();
        let entity = test_entity();
        let rb = RigidBody {
            mass: 5.0,
            ..Default::default()
        };

        world.insert_entity(entity, &rb, &Collider::unit_ball(), Vec3::ZERO);

        let handle = world.entity_to_body.get(&entity).unwrap();
        let body = world.rigid_body_set.get(*handle).unwrap();
        assert!(
            (body.mass() - 5.0).abs() < 1e-4,
            "RigidBody.mass should be the final body mass, got {}",
            body.mass()
        );
    }

    #[test]
    fn raycast_uses_world_distance_for_non_unit_direction() {
        use crate::components::{ColliderShape, RigidBodyType};

        let mut world = PhysicsWorld::with_default_gravity();
        let entity = test_entity();
        let rb = RigidBody {
            body_type: RigidBodyType::Fixed,
            ..Default::default()
        };
        let collider = Collider {
            shape: ColliderShape::Box {
                half_extents: Vec3::splat(0.5),
            },
            ..Default::default()
        };

        world.insert_entity(entity, &rb, &collider, Vec3::new(5.0, 0.0, 0.0));

        assert!(
            world
                .raycast(Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0), 4.0)
                .is_none(),
            "raycast should not reach farther just because direction is longer"
        );

        let hit = world
            .raycast(Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0), 5.0)
            .expect("ray should hit the box within five world units");
        assert!((hit.distance - 4.5).abs() < 1e-4);
        assert!((hit.point.x - 4.5).abs() < 1e-4);
    }

    #[test]
    fn move_character_respects_custom_up_direction() {
        use crate::components::{ColliderShape, RigidBodyType};

        let mut world = PhysicsWorld::with_default_gravity();
        let wall = test_entity();
        let rb = RigidBody {
            body_type: RigidBodyType::Fixed,
            ..Default::default()
        };
        let collider = Collider {
            shape: ColliderShape::Box {
                half_extents: Vec3::new(0.05, 5.0, 5.0),
            },
            ..Default::default()
        };
        world.insert_entity(wall, &rb, &collider, Vec3::ZERO);

        let position = Vec3::new(0.36, 0.0, 0.0);
        let default_controller = world.move_character(
            position,
            glam::Quat::IDENTITY,
            0.5,
            0.3,
            Vec3::ZERO,
            1.0 / 60.0,
            Vec3::Y,
            std::f32::consts::FRAC_PI_4,
            None,
        );
        let custom_controller = world.move_character(
            position,
            glam::Quat::IDENTITY,
            0.5,
            0.3,
            Vec3::ZERO,
            1.0 / 60.0,
            Vec3::X,
            std::f32::consts::FRAC_PI_4,
            None,
        );

        assert!(
            !default_controller.1,
            "Default +Y up should not treat the wall as ground"
        );
        assert!(
            custom_controller.1,
            "Custom +X up should treat the wall as ground"
        );
    }
}
