//! Forge Engine math types. Re-exports glam and adds engine-specific types.
pub mod bounds;
pub mod interpolation;
pub mod spatial;
pub mod transform;
pub use glam::*;
pub use bounds::{Aabb, BoundingSphere};
pub use spatial::{Frustum, Plane, Ray};
pub use transform::{GlobalTransform, Transform};
