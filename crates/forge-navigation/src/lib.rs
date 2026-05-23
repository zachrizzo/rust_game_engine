//! Grid-based walkability + A* pathfinding + steering agents.
//!
//! Terrain-agnostic: consumers implement [`GroundSampler`] to expose a height
//! field (or a flat plane) so this crate does not hard-depend on the terrain
//! subsystem.

pub mod agent;
pub mod astar;
pub mod grid;

pub use agent::NavAgent;
pub use astar::find_path;
pub use grid::{GroundSampler, WalkGrid};
