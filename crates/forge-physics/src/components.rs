//! Physics components for the ECS.

use forge_ecs::Component;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// The type of a rigid body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RigidBodyType {
    /// Affected by forces and gravity.
    #[default]
    Dynamic,
    /// Immovable, infinite mass.
    Fixed,
    /// Controlled by position, not forces.
    KinematicPositionBased,
    /// Controlled by velocity, not forces.
    KinematicVelocityBased,
}

impl RigidBodyType {
    /// Convert this body type to the corresponding Rapier `RigidBodyBuilder`.
    pub(crate) fn to_rapier_builder(self) -> rapier3d::prelude::RigidBodyBuilder {
        match self {
            Self::Dynamic => rapier3d::prelude::RigidBodyBuilder::dynamic(),
            Self::Fixed => rapier3d::prelude::RigidBodyBuilder::fixed(),
            Self::KinematicPositionBased => {
                rapier3d::prelude::RigidBodyBuilder::kinematic_position_based()
            }
            Self::KinematicVelocityBased => {
                rapier3d::prelude::RigidBodyBuilder::kinematic_velocity_based()
            }
        }
    }
}

/// A rigid body component.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigidBody {
    pub body_type: RigidBodyType,
    pub mass: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub gravity_scale: f32,
}

impl Default for RigidBody {
    fn default() -> Self {
        Self {
            body_type: RigidBodyType::Dynamic,
            mass: 1.0,
            linear_damping: 0.0,
            angular_damping: 0.0,
            gravity_scale: 1.0,
        }
    }
}

impl Component for RigidBody {}

/// The shape of a collider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ColliderShape {
    Ball { radius: f32 },
    Box { half_extents: Vec3 },
    Capsule { half_height: f32, radius: f32 },
    Cylinder { half_height: f32, radius: f32 },
}

impl ColliderShape {
    /// Convert this shape to the corresponding Rapier `SharedShape`.
    pub(crate) fn to_shared_shape(&self) -> rapier3d::prelude::SharedShape {
        match self {
            Self::Ball { radius } => rapier3d::prelude::SharedShape::ball(*radius),
            Self::Box { half_extents } => rapier3d::prelude::SharedShape::cuboid(
                half_extents.x,
                half_extents.y,
                half_extents.z,
            ),
            Self::Capsule {
                half_height,
                radius,
            } => rapier3d::prelude::SharedShape::capsule_y(*half_height, *radius),
            Self::Cylinder {
                half_height,
                radius,
            } => rapier3d::prelude::SharedShape::cylinder(*half_height, *radius),
        }
    }
}

impl Default for ColliderShape {
    fn default() -> Self {
        Self::Ball { radius: 0.5 }
    }
}

/// A collider component.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Collider {
    pub shape: ColliderShape,
    pub friction: f32,
    pub restitution: f32,
    pub is_sensor: bool,
}

impl Collider {
    fn rapier_builder(&self) -> rapier3d::geometry::ColliderBuilder {
        rapier3d::prelude::ColliderBuilder::new(self.shape.to_shared_shape())
            .friction(self.friction)
            .restitution(self.restitution)
            .sensor(self.is_sensor)
    }

    /// Build a Rapier `Collider` with an explicit final mass.
    pub(crate) fn to_rapier_collider_with_mass(&self, mass: f32) -> rapier3d::geometry::Collider {
        let mass = if mass.is_finite() { mass.max(0.0) } else { 0.0 };
        self.rapier_builder().mass(mass).build()
    }
}

impl Default for Collider {
    fn default() -> Self {
        Self {
            shape: ColliderShape::default(),
            friction: 0.5,
            restitution: 0.0,
            is_sensor: false,
        }
    }
}

impl Collider {
    /// A unit-radius ball collider with default friction/restitution.
    ///
    /// Useful as a lightweight test collider.
    #[cfg(test)]
    pub(crate) fn unit_ball() -> Self {
        Self {
            shape: ColliderShape::Ball { radius: 1.0 },
            ..Default::default()
        }
    }
}

impl Component for Collider {}

/// Linear and angular velocity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Velocity {
    pub linear: Vec3,
    pub angular: Vec3,
}

impl Default for Velocity {
    fn default() -> Self {
        Self {
            linear: Vec3::ZERO,
            angular: Vec3::ZERO,
        }
    }
}

impl Velocity {
    /// Create a velocity with the given linear component and zero angular velocity.
    ///
    /// Shorthand for `Velocity { linear, angular: Vec3::ZERO }`.
    pub fn from_linear(linear: Vec3) -> Self {
        Self {
            linear,
            angular: Vec3::ZERO,
        }
    }
}

impl Component for Velocity {}

/// DRY FIX #6: Generates a dual-Vec3 physics component (primary + secondary
/// vector fields) with shared `is_non_zero()` and `clear()` methods.
///
/// Both `ExternalForce` and `ExternalImpulse` follow the same structure:
/// two `Vec3` fields, a zero-check method, and a clear method. This macro
/// eliminates the duplicated struct shape, Default impl, and helper methods.
macro_rules! impl_dual_vec3_component {
    (
        $(#[doc = $doc:expr])*
        $name:ident {
            $(#[doc = $primary_doc:expr])*
            primary: $primary:ident,
            $(#[doc = $secondary_doc:expr])*
            secondary: $secondary:ident,
        }
    ) => {
        $(#[doc = $doc])*
        #[derive(Debug, Clone, Serialize, Deserialize)]
        pub struct $name {
            $(#[doc = $primary_doc])*
            pub $primary: Vec3,
            $(#[doc = $secondary_doc])*
            pub $secondary: Vec3,
        }

        impl $name {
            /// Returns `true` if either vector is non-zero.
            pub fn is_non_zero(&self) -> bool {
                self.$primary != Vec3::ZERO || self.$secondary != Vec3::ZERO
            }

            /// Reset both vectors to zero.
            pub fn clear(&mut self) {
                self.$primary = Vec3::ZERO;
                self.$secondary = Vec3::ZERO;
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self {
                    $primary: Vec3::ZERO,
                    $secondary: Vec3::ZERO,
                }
            }
        }

        impl Component for $name {}
    };
}

impl_dual_vec3_component! {
    /// An external force and torque applied to a rigid body.
    ExternalForce {
        /// Linear force vector.
        primary: force,
        /// Torque vector.
        secondary: torque,
    }
}

impl ExternalForce {
    /// Backwards-compatible alias for `is_non_zero()`.
    pub fn has_force(&self) -> bool {
        self.is_non_zero()
    }
}

impl_dual_vec3_component! {
    /// An external impulse and torque impulse applied to a rigid body.
    ///
    /// Impulses are one-shot: they should be cleared after being applied
    /// to the physics simulation each tick.
    ExternalImpulse {
        /// Linear impulse vector.
        primary: impulse,
        /// Torque impulse vector.
        secondary: torque_impulse,
    }
}

impl ExternalImpulse {
    /// Backwards-compatible alias for `is_non_zero()`.
    pub fn has_impulse(&self) -> bool {
        self.is_non_zero()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rigid_body_serde_roundtrip() {
        let rb = RigidBody {
            body_type: RigidBodyType::KinematicVelocityBased,
            mass: 5.0,
            linear_damping: 0.1,
            angular_damping: 0.2,
            gravity_scale: 0.5,
        };
        let json = serde_json::to_string(&rb).unwrap();
        let rb2: RigidBody = serde_json::from_str(&json).unwrap();
        assert_eq!(rb.body_type, rb2.body_type);
        assert_eq!(rb.mass, rb2.mass);
        assert_eq!(rb.linear_damping, rb2.linear_damping);
        assert_eq!(rb.angular_damping, rb2.angular_damping);
        assert_eq!(rb.gravity_scale, rb2.gravity_scale);
    }

    #[test]
    fn collider_serde_roundtrip() {
        let c = Collider {
            shape: ColliderShape::Box {
                half_extents: Vec3::new(1.0, 2.0, 3.0),
            },
            friction: 0.3,
            restitution: 0.7,
            is_sensor: true,
        };
        let json = serde_json::to_string(&c).unwrap();
        let c2: Collider = serde_json::from_str(&json).unwrap();
        assert_eq!(c.friction, c2.friction);
        assert_eq!(c.restitution, c2.restitution);
        assert_eq!(c.is_sensor, c2.is_sensor);
    }

    #[test]
    fn velocity_serde_roundtrip() {
        let v = Velocity {
            linear: Vec3::new(1.0, 2.0, 3.0),
            angular: Vec3::new(0.1, 0.2, 0.3),
        };
        let json = serde_json::to_string(&v).unwrap();
        let v2: Velocity = serde_json::from_str(&json).unwrap();
        assert_eq!(v.linear, v2.linear);
        assert_eq!(v.angular, v2.angular);
    }
}
