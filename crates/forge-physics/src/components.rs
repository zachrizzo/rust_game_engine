//! Physics components for the ECS.

use forge_ecs::Component;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// The type of a rigid body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RigidBodyType {
    /// Affected by forces and gravity.
    Dynamic,
    /// Immovable, infinite mass.
    Fixed,
    /// Controlled by position, not forces.
    KinematicPositionBased,
    /// Controlled by velocity, not forces.
    KinematicVelocityBased,
}

impl Default for RigidBodyType {
    fn default() -> Self {
        Self::Dynamic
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

impl Component for Velocity {}

/// An external force and torque applied to a rigid body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalForce {
    pub force: Vec3,
    pub torque: Vec3,
}

impl Default for ExternalForce {
    fn default() -> Self {
        Self {
            force: Vec3::ZERO,
            torque: Vec3::ZERO,
        }
    }
}

impl Component for ExternalForce {}

/// An external impulse and torque impulse applied to a rigid body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalImpulse {
    pub impulse: Vec3,
    pub torque_impulse: Vec3,
}

impl Default for ExternalImpulse {
    fn default() -> Self {
        Self {
            impulse: Vec3::ZERO,
            torque_impulse: Vec3::ZERO,
        }
    }
}

impl Component for ExternalImpulse {}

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
