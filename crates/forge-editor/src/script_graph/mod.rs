//! Blueprint-style visual scripting graph for Rhai scripts.
//!
//! Provides a bidirectional representation between Rhai source code and a
//! node graph that can be edited visually in the editor.

pub mod codegen;
pub mod converter;
pub mod nodes;

pub use nodes::{
    Connection, MathOp, NodeKind, NodeKindTag, PinType, ScriptGraph, ScriptNode,
    BOTTOM_PADDING, HEADER_HEIGHT, NODE_WIDTH, PARAM_ROW_HEIGHT, PIN_ROW_HEIGHT,
};
