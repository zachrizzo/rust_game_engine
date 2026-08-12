//! Visual script graph — node-based Rhai script editor backend.
//!
//! Three sub-modules:
//! - `nodes` — data types (ScriptGraph, ScriptNode, NodeKind, PinDef, Connection)
//! - `codegen` — emit Rhai source from a ScriptGraph
//! - `converter` — parse Rhai source into a ScriptGraph

pub mod codegen;
pub mod converter;
pub mod nodes;
