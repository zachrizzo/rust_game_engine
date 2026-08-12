//! Code generation: emit Rhai source from a ScriptGraph.

use super::nodes::{NodeKind, ScriptGraph};

/// Emit a Rhai script from the graph.
///
/// Returns a best-effort Rhai string. If the graph is empty or
/// has no event nodes, returns a minimal template.
pub fn emit(graph: &ScriptGraph) -> String {
    if graph.nodes.is_empty() {
        return "fn on_init(id) {\n}\n\nfn on_update(id, dt) {\n}\n".into();
    }

    let mut out = String::new();

    // Emit on_init if an OnInit node exists.
    if graph.nodes.iter().any(|n| n.kind == NodeKind::OnInit) {
        out.push_str("fn on_init(id) {\n");
        emit_exec_chain(graph, NodeKind::OnInit, &mut out, "    ");
        out.push_str("}\n\n");
    } else {
        out.push_str("fn on_init(id) {\n}\n\n");
    }

    // Emit on_update if an OnUpdate node exists.
    if graph.nodes.iter().any(|n| n.kind == NodeKind::OnUpdate) {
        out.push_str("fn on_update(id, dt) {\n");
        emit_exec_chain(graph, NodeKind::OnUpdate, &mut out, "    ");
        out.push_str("}\n");
    } else {
        out.push_str("fn on_update(id, dt) {\n}\n");
    }

    out
}

fn emit_exec_chain(graph: &ScriptGraph, entry: NodeKind, out: &mut String, indent: &str) {
    let Some(start) = graph.nodes.iter().find(|n| n.kind == entry) else {
        return;
    };

    // Follow the exec chain from the entry node.
    let mut current_id = start.id;
    let mut visited = std::collections::HashSet::new();

    loop {
        if !visited.insert(current_id) {
            break; // cycle guard
        }
        let Some(node) = graph.nodes.iter().find(|n| n.id == current_id) else {
            break;
        };

        match &node.kind {
            NodeKind::OnInit | NodeKind::OnUpdate => {
                // Entry nodes — follow their first exec output.
            }
            NodeKind::PrintLog => {
                let val = resolve_input_value(graph, node.id, 1).unwrap_or_else(|| "\"\"".into());
                out.push_str(&format!("{}print({});\n", indent, val));
            }
            NodeKind::SetProperty => {
                let prop = node.params.first().map(|s| s.as_str()).unwrap_or("property");
                let val = resolve_input_value(graph, node.id, 2).unwrap_or_else(|| "()".into());
                out.push_str(&format!("{}set_property(id, \"{}\", {});\n", indent, prop, val));
            }
            NodeKind::MoveEntity => {
                let delta = resolve_input_value(graph, node.id, 2)
                    .unwrap_or_else(|| "vec3(0,0,0)".into());
                out.push_str(&format!("{}move_entity(id, {});\n", indent, delta));
            }
            NodeKind::RotateEntity => {
                let delta = resolve_input_value(graph, node.id, 2)
                    .unwrap_or_else(|| "vec3(0,0,0)".into());
                out.push_str(&format!("{}rotate_entity(id, {});\n", indent, delta));
            }
            NodeKind::IfBranch => {
                let cond = resolve_input_value(graph, node.id, 1).unwrap_or_else(|| "false".into());
                out.push_str(&format!("{}if {} {{\n", indent, cond));
                // True branch — follow output 0.
                if let Some(next) = find_exec_successor(graph, node.id, 0) {
                    let sub_indent = format!("{}    ", indent);
                    emit_node_statement(graph, next, out, &sub_indent);
                }
                out.push_str(&format!("{}}}\n", indent));
                // False branch — follow output 1.
                if let Some(next) = find_exec_successor(graph, node.id, 1) {
                    current_id = next;
                    continue;
                }
                break;
            }
            _ => {}
        }

        // Follow the first exec output.
        if let Some(next) = find_exec_successor(graph, node.id, 0) {
            current_id = next;
        } else {
            break;
        }
    }
}

fn emit_node_statement(graph: &ScriptGraph, node_id: usize, out: &mut String, indent: &str) {
    let Some(node) = graph.nodes.iter().find(|n| n.id == node_id) else {
        return;
    };
    match &node.kind {
        NodeKind::PrintLog => {
            let val = resolve_input_value(graph, node.id, 1).unwrap_or_else(|| "\"\"".into());
            out.push_str(&format!("{}print({});\n", indent, val));
        }
        _ => {}
    }
}

fn find_exec_successor(graph: &ScriptGraph, from_node: usize, from_pin: usize) -> Option<usize> {
    graph
        .connections
        .iter()
        .find(|c| c.from_node == from_node && c.from_pin == from_pin)
        .map(|c| c.to_node)
}

fn resolve_input_value(graph: &ScriptGraph, to_node: usize, to_pin: usize) -> Option<String> {
    let conn = graph
        .connections
        .iter()
        .find(|c| c.to_node == to_node && c.to_pin == to_pin)?;
    let from = graph.nodes.iter().find(|n| n.id == conn.from_node)?;

    match &from.kind {
        NodeKind::FloatLiteral => {
            let v = from.params.first().map(|s| s.as_str()).unwrap_or("0.0");
            Some(v.to_string())
        }
        NodeKind::IntLiteral => {
            let v = from.params.first().map(|s| s.as_str()).unwrap_or("0");
            Some(v.to_string())
        }
        NodeKind::StringLiteral => {
            let v = from.params.first().map(|s| s.as_str()).unwrap_or("");
            Some(format!("\"{}\"", v))
        }
        NodeKind::BoolLiteral => {
            let v = from.params.first().map(|s| s.as_str()).unwrap_or("false");
            Some(v.to_string())
        }
        NodeKind::GetEntity => {
            let name = from.params.first().map(|s| s.as_str()).unwrap_or("entity");
            Some(format!("find_entity(\"{}\")", name))
        }
        NodeKind::GetProperty => {
            let prop = from.params.first().map(|s| s.as_str()).unwrap_or("property");
            Some(format!("get_property(id, \"{}\")", prop))
        }
        NodeKind::AddFloat => Some(format!(
            "({} + {})",
            resolve_input_value(graph, from.id, 0).unwrap_or_else(|| "0.0".into()),
            resolve_input_value(graph, from.id, 1).unwrap_or_else(|| "0.0".into()),
        )),
        NodeKind::MulFloat => Some(format!(
            "({} * {})",
            resolve_input_value(graph, from.id, 0).unwrap_or_else(|| "0.0".into()),
            resolve_input_value(graph, from.id, 1).unwrap_or_else(|| "0.0".into()),
        )),
        _ => None,
    }
}
