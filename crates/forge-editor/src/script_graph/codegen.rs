//! Code generation: emit Rhai source from a ScriptGraph.

use super::nodes::ScriptGraph;

/// Emit a Rhai script string from the given graph.
///
/// This is a stub implementation that produces a valid (empty) Rhai script.
/// A full implementation would topologically sort the nodes and emit the
/// corresponding Rhai code.
pub fn emit(graph: &ScriptGraph) -> String {
    let _ = graph; // suppress unused warning until full impl
    "fn on_init(id) {\n}\n\nfn on_update(id, dt) {\n}\n".to_string()
}
