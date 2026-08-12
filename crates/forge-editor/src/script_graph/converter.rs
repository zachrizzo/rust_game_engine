//! Conversion: parse Rhai source into a ScriptGraph.

use super::nodes::ScriptGraph;

/// Parse a Rhai source string into a `ScriptGraph`.
///
/// This is a stub implementation that returns an empty graph.
/// A full implementation would parse the Rhai AST and construct
/// corresponding nodes.
pub fn from_source(source: &str) -> ScriptGraph {
    let _ = source; // suppress unused warning until full impl
    ScriptGraph::new()
}
