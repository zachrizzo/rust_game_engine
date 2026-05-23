//! Observation producer scaffolding.
//!
//! The full producer system that fills `Observation` from live World state
//! is wired up by `forge-app`. This module exposes the resource shape that
//! the MCP `observe_diff` tool consults to compute deltas.

use crate::snapshot::Observation;

/// Resource holding the most recent snapshot the `observation_update_system`
/// emitted. The MCP `forge_observe_diff` tool reads this to compute a delta
/// against the current Observation.
#[derive(Debug, Clone, Default)]
pub struct PreviousObservation(pub Observation);
