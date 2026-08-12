//! Rhai source code generator from a ScriptGraph.

use super::nodes::{NodeKind, ScriptGraph};

/// Emit Rhai source from a `ScriptGraph`.
///
/// Produces a minimal skeleton with `on_init` / `on_update` stubs if the graph
/// contains those event nodes, plus comments for other node connections.
pub fn emit(graph: &ScriptGraph) -> String {
    let mut out = String::new();

    let has_init = graph.nodes.iter().any(|n| matches!(n.kind, NodeKind::OnInit));
    let has_update = graph.nodes.iter().any(|n| matches!(n.kind, NodeKind::OnUpdate));

    if has_init {
        out.push_str("fn on_init(id) {\n");
        emit_body_for_event(graph, "on_init", &mut out);
        out.push_str("}\n\n");
    }

    if has_update {
        out.push_str("fn on_update(id, dt) {\n");
        emit_body_for_event(graph, "on_update", &mut out);
        out.push_str("}\n");
    }

    if out.is_empty() {
        out.push_str("// Empty script\n");
    }

    out
}

fn emit_body_for_event(graph: &ScriptGraph, _event: &str, out: &mut String) {
    // Walk the connection graph from the event node and emit stubs.
    // This is a best-effort emit; a full topological codegen is complex.
    for node in &graph.nodes {
        match &node.kind {
            NodeKind::Print | NodeKind::DebugLog => {
                let val = node.params.first().map(|s| s.as_str()).unwrap_or("\"\"");
                out.push_str(&format!("    print({});\n", val));
            }
            NodeKind::SetPosition => {
                out.push_str("    // set_position(entity, position);\n");
            }
            NodeKind::Literal(v) => {
                if !v.is_empty() {
                    out.push_str(&format!("    let _val = {};\n", v));
                }
            }
            _ => {}
        }
    }
}
