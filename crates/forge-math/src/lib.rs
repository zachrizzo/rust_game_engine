//! Forge Engine math types. Re-exports glam and adds engine-specific types.
pub mod bounds;
pub mod interpolation;
pub mod spatial;
pub mod transform;
pub use bounds::{Aabb, BoundingSphere};
pub use glam::*;
pub use interpolation::{clamp01, ease_in_out, lerp, lerp_color, smoothstep};
pub use spatial::{Frustum, Plane, Ray, normalize_array3_or, normalize_or};
pub use transform::{GlobalTransform, Transform};
