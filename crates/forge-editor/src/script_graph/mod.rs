//! Blueprint-style visual script graph backend.
//!
//! - `nodes` — data model: ScriptGraph, ScriptNode, NodeKind, PinDef, Connection
//! - `codegen` — emit Rhai source from a ScriptGraph
//! - `converter` — parse Rhai source into a ScriptGraph

pub mod codegen;
pub mod converter;
pub mod nodes;
