//! SystemParam trait — types that can be extracted from the world as system parameters.
//!
//! This module provides a simplified version. Full Bevy-style SystemParam requires
//! more infrastructure, but this gives us a working foundation.

// SystemParam is a concept more than a concrete trait in our simple system.
// Our function systems use direct World access. This module provides type aliases
// and documentation for the parameter types that systems can use:
//
// - Query<Q, F>: Iterates over entities matching Q with filter F
// - Res<T>: Immutable resource access
// - ResMut<T>: Mutable resource access
// - Commands: Deferred mutation buffer
// - EventReader<T>: Reads events
// - EventWriter<T>: Writes events

// Re-export the types that serve as system parameters.
pub use crate::event::{EventReader, EventWriter};
pub use crate::query::QueryState as Query;
pub use crate::resource::{Res, ResMut};
pub use crate::system::commands::Commands;
