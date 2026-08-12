//! `forge-observe` — token-efficient AI agent observation layer for Forge Engine.
//!
//! Provides two primitives:
//! - [`Observation`] / [`ObservationDiff`]: compact game-state snapshots (~400 bytes JSON
//!   full, ~80 bytes idle delta) that let AI agents verify world state without screenshots.
//! - [`GameplayEvent`] / [`EventBuffer`]: structured, queryable ring buffer of gameplay
//!   events so agents can poll "what happened since tick N" instead of inferring from logs.

pub mod events;
pub mod plugin;
pub mod registry;
pub mod snapshot;
pub mod system;
pub mod visual;

pub use events::*;
pub use plugin::{add_forge_observe_systems, ForgeObservePlugin};
pub use registry::*;
pub use snapshot::*;
pub use system::{PreviousObservation, init_observation, observation_update_system};
pub use visual::*;
