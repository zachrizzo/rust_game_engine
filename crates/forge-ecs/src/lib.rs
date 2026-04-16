//! Forge Engine Entity-Component-System.
//!
//! This crate provides the core ECS (Entity-Component-System) framework for the
//! Forge game engine, including:
//!
//! - **Entities**: Lightweight identifiers with generational indices
//! - **Components**: Data attached to entities, stored in archetype tables
//! - **Storage**: Columnar SoA tables, sparse sets, and type-erased blob vectors
//! - **Queries**: Type-safe iteration over entities matching component sets
//! - **Systems**: Functions that operate on world data
//! - **Scheduling**: Ordered execution of systems in stages
//! - **Resources**: Singleton data accessible to systems
//! - **Events**: Double-buffered event channels
//! - **Change detection**: Tick-based tracking of component additions and mutations

pub mod bundle;
pub mod change_detection;
pub mod component;
pub mod entity;
pub mod event;
pub mod query;
pub mod resource;
pub mod schedule;
pub mod storage;
pub mod system;
pub mod world;

#[cfg(test)]
pub(crate) mod test_utils;

// Re-export primary types for convenience.
pub use bundle::Bundle;
pub use change_detection::{ComponentTicks, Mut, Ref, Tick};
pub use component::{Component, ComponentId, ComponentInfo, Components, StorageType};
pub use entity::{Entities, Entity, EntityLocation};
pub use event::{EventReader, EventWriter, Events};
pub use query::{Added, Changed, QueryFilter, QueryIter, QueryState, With, Without, WorldQuery};
pub use resource::{Res, ResMut, Resources};
pub use schedule::{Schedule, SingleThreadedExecutor, Stage, SystemGraph, stage_label};
pub use storage::archetype::{Archetype, ArchetypeId, Archetypes};
pub use storage::sparse_set::SparseSet;
pub use storage::table::{Column, Table, TableId};
pub use system::{BoxedSystem, Commands, IntoSystem, System};
pub use world::World;
