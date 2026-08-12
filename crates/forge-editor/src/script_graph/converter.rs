//! Converter: parse Rhai source into a ScriptGraph.
//!
//! This is a best-effort parser that recognises a limited set of patterns
//! emitted by the code generator. Unrecognised source is preserved as-is
//! in a "code-only" mode (the graph will be empty but the source is kept).

use super::nodes::{NodeKind, ScriptGraph};

/// Build a `ScriptGraph` from Rhai source.
///
/// The resulting graph may be empty or partial if the source contains
/// patterns that cannot be represented as nodes. In that case the code
/// view still shows the original source unchanged.
pub fn from_source(source: &str) -> ScriptGraph {
    let mut graph = ScriptGraph::new();

    let has_on_init = source.contains("fn on_init");
    let has_on_update = source.contains("fn on_update");

    let mut y = 50.0f32;
    let x_event = 50.0f32;
    let x_action = 280.0f32;

    if has_on_init {
        let init_id = graph.add_node(NodeKind::OnInit, egui::pos2(x_event, y));
        parse_body_stmts(source, "on_init", &mut graph, init_id, x_action, y);
        y += 200.0;
    }

    if has_on_update {
        let update_id = graph.add_node(NodeKind::OnUpdate, egui::pos2(x_event, y));
        parse_body_stmts(source, "on_update", &mut graph, update_id, x_action, y);
    }

    graph
}

fn parse_body_stmts(
    source: &str,
    fn_name: &str,
    graph: &mut ScriptGraph,
    entry_id: usize,
    x: f32,
    base_y: f32,
) {
    let Some(fn_start) = source.find(&format!("fn {}(", fn_name)) else {
        return;
    };
    let Some(brace_start) = source[fn_start..].find('{') else {
        return;
    };
    let body_start = fn_start + brace_start + 1;

    // Find matching closing brace.
    let mut depth = 1usize;
    let mut body_end = body_start;
    for (i, ch) in source[body_start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    body_end = body_start + i;
                    break;
                }
            }
            _ => {}
        }
    }

    let body = &source[body_start..body_end];
    let mut prev_exec_id = entry_id;
    let mut row = 0usize;

    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }

        let node_y = base_y + row as f32 * 100.0;

        if trimmed.starts_with("print(") {
            let id = graph.add_node(NodeKind::PrintLog, egui::pos2(x, node_y));
            graph.add_connection(super::nodes::Connection {
                from_node: prev_exec_id,
                from_pin: 0,
                to_node: id,
                to_pin: 0,
            });
            // Try to wire a string literal if present.
            if let Some(arg) = extract_first_arg(trimmed, "print") {
                let lit_id =
                    graph.add_node(NodeKind::StringLiteral, egui::pos2(x - 160.0, node_y));
                if let Some(n) = graph.nodes.iter_mut().find(|n| n.id == lit_id) {
                    n.params.push(strip_quotes(arg));
                }
                graph.add_connection(super::nodes::Connection {
                    from_node: lit_id,
                    from_pin: 0,
                    to_node: id,
                    to_pin: 1,
                });
            }
            prev_exec_id = id;
            row += 1;
        } else if trimmed.starts_with("move_entity(") {
            let id = graph.add_node(NodeKind::MoveEntity, egui::pos2(x, node_y));
            graph.add_connection(super::nodes::Connection {
                from_node: prev_exec_id,
                from_pin: 0,
                to_node: id,
                to_pin: 0,
            });
            prev_exec_id = id;
            row += 1;
        } else if trimmed.starts_with("rotate_entity(") {
            let id = graph.add_node(NodeKind::RotateEntity, egui::pos2(x, node_y));
            graph.add_connection(super::nodes::Connection {
                from_node: prev_exec_id,
                from_pin: 0,
                to_node: id,
                to_pin: 0,
            });
            prev_exec_id = id;
            row += 1;
        }
        // Other statements are ignored (graph stays minimal).
    }
}

fn extract_first_arg<'a>(stmt: &'a str, fn_name: &str) -> Option<&'a str> {
    let prefix = format!("{}(", fn_name);
    let after = stmt.strip_prefix(prefix.as_str())?;
    let end = after.rfind(')')?;
    Some(after[..end].trim())
}

fn strip_quotes(s: &str) -> String {
    let s = s.trim();
    if (s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')) {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}
