//! Generates Rhai source code from a `ScriptGraph`.
//!
//! Walks the exec-chain from every event node (OnInit, OnUpdate) and emits
//! the corresponding Rhai function body.

use super::nodes::{NodeKind, ScriptGraph};

/// Emit a complete Rhai script from the graph.
pub fn emit(graph: &ScriptGraph) -> String {
    let mut out = String::new();

    // Find event nodes in order (OnInit first, then OnUpdate, then any others).
    let event_order = [NodeKind::OnInit, NodeKind::OnUpdate];

    // FIX 8: Use `find_node_by_kind` instead of the repeated inline
    // `graph.nodes.iter().find(|n| &n.kind == event_kind)` pattern.
    for event_kind in &event_order {
        if let Some(event_node) = graph.find_node_by_kind(event_kind) {
            let fn_sig = match event_kind {
                NodeKind::OnInit => "fn on_init(id)",
                NodeKind::OnUpdate => "fn on_update(id, dt)",
                _ => unreachable!(),
            };
            out.push_str(fn_sig);
            out.push_str(" {\n");

            let chain = graph.exec_chain(event_node.id);
            // Skip the event node itself (index 0), emit statements for the rest.
            // FIX 1: Use `graph.find_node(id)` instead of inline iterator search.
            for &node_id in chain.iter().skip(1) {
                if let Some(node) = graph.find_node(node_id) {
                    if let Some(stmt) = emit_node_statement(node) {
                        out.push_str("    ");
                        out.push_str(&stmt);
                        out.push('\n');
                    }
                }
            }

            out.push_str("}\n\n");
        }
    }

    // Emit any other function-like constructs (CodeBlock nodes not in an event chain).
    // FIX 8: Use `find_node_by_kind` for the event-chain membership check.
    for node in &graph.nodes {
        if matches!(node.kind, NodeKind::CodeBlock) {
            // Check if this node is NOT already in an event chain.
            let in_chain = event_order.iter().any(|ek| {
                if let Some(ev) = graph.find_node_by_kind(ek) {
                    graph.exec_chain(ev.id).contains(&node.id)
                } else {
                    false
                }
            });
            if !in_chain {
                let code = node.params.first().map(|s| s.as_str()).unwrap_or("");
                out.push_str(code);
                out.push('\n');
            }
        }
    }

    out
}

/// Emit a single Rhai statement for a node (without indentation).
/// Returns `None` for event nodes (they generate function signatures, not statements).
fn emit_node_statement(node: &super::nodes::ScriptNode) -> Option<String> {
    let p = &node.params;
    let get_param = |i: usize| p.get(i).map(|s| s.as_str()).unwrap_or("_");

    match &node.kind {
        NodeKind::OnInit | NodeKind::OnUpdate => None,

        NodeKind::GetTranslation => Some("let pos = get_translation(id);".to_string()),
        NodeKind::GetRotation => Some("let rot = get_rotation(id);".to_string()),
        NodeKind::DeltaTime => Some("let dt = delta_time();".to_string()),

        NodeKind::IsKeyPressed => Some(format!(
            "let pressed = is_key_pressed(\"{}\");",
            get_param(0)
        )),

        NodeKind::SetTranslation => {
            Some("set_translation(id, pos[0], pos[1], pos[2]);".to_string())
        }
        NodeKind::SetRotation => {
            Some("set_rotation(id, rot[0], rot[1], rot[2], rot[3]);".to_string())
        }
        NodeKind::ApplyImpulse => Some("apply_impulse(id, 0.0, 0.0, 0.0);".to_string()),
        NodeKind::ApplyForce => Some("apply_force(id, 0.0, 0.0, 0.0);".to_string()),

        NodeKind::SpawnEntity => Some(format!("let spawned = spawn_entity(\"{}\");", get_param(0))),
        NodeKind::DespawnEntity => Some("despawn_entity(id);".to_string()),

        NodeKind::Log => Some(format!("log(\"{}\");", get_param(0))),

        NodeKind::Math(op) => Some(format!("let result = a {} b;", op.symbol())),

        NodeKind::Branch => Some("if condition {".to_string()),

        NodeKind::CodeBlock => {
            let code = p.first().map(|s| s.as_str()).unwrap_or("");
            if code.is_empty() {
                None
            } else {
                Some(code.to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script_graph::nodes::{NodeKind, ScriptGraph};

    #[test]
    fn emits_empty_event_fns() {
        let mut graph = ScriptGraph::new();
        graph.add_node(NodeKind::OnInit, egui::pos2(0.0, 0.0));
        graph.add_node(NodeKind::OnUpdate, egui::pos2(0.0, 200.0));
        let src = emit(&graph);
        assert!(src.contains("fn on_init(id)"));
        assert!(src.contains("fn on_update(id, dt)"));
    }

    #[test]
    fn emits_log_in_chain() {
        let mut graph = ScriptGraph::new();
        let ev = graph.add_node(NodeKind::OnUpdate, egui::pos2(0.0, 0.0));
        let log = graph.add_node(NodeKind::Log, egui::pos2(200.0, 0.0));
        if let Some(n) = graph.find_node_mut(log) {
            n.params = vec!["hello world".to_string()];
        }
        graph.add_connection(super::super::nodes::Connection {
            from_node: ev,
            from_pin: 0,
            to_node: log,
            to_pin: 0,
        });
        let src = emit(&graph);
        assert!(src.contains("log(\"hello world\")"));
    }
}
