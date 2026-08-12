//! Code generation: emit Rhai source from a `ScriptGraph`.

use super::nodes::ScriptGraph;

/// Emit Rhai source from the graph.
///
/// Currently generates a minimal stub; a full implementation would walk the
/// graph and emit properly structured Rhai functions.
pub fn emit(graph: &ScriptGraph) -> String {
    if graph.nodes.is_empty() {
        return String::new();
    }

    let mut out = String::new();

    // Emit stubs for any event nodes found in the graph.
    use super::nodes::NodeKind;
    let has_on_init = graph.nodes.iter().any(|n| n.kind == NodeKind::OnInit);
    let has_on_update = graph.nodes.iter().any(|n| n.kind == NodeKind::OnUpdate);

    if has_on_init {
        out.push_str("fn on_init(id) {\n}\n\n");
    }
    if has_on_update {
        out.push_str("fn on_update(id, dt) {\n}\n\n");
    }
    if !has_on_init && !has_on_update {
        out.push_str("fn on_init(id) {\n}\n\nfn on_update(id, dt) {\n}\n");
    }

    out
}
