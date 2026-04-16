//! Converts Rhai source code into a `ScriptGraph` via a line-by-line parser.
//!
//! This is intentionally a simplified parser that handles the common patterns
//! exposed by the scripting API.  Complex expressions fall back to CodeBlock nodes.

use super::nodes::{Connection, MathOp, NodeKind, ScriptGraph};

/// Parse a Rhai source string into a `ScriptGraph`.
pub fn from_source(source: &str) -> ScriptGraph {
    let mut graph = ScriptGraph::new();

    // Track which function we're currently inside.
    let mut in_fn = false;
    let mut brace_depth: usize = 0;
    // ID of the last node on the exec chain (so we can wire the next node to it).
    let mut last_exec: Option<usize> = None;
    // Canvas Y-offset so different functions don't overlap.
    let mut fn_y_offset = 80.0f32;
    // Running X position for nodes in the current function.
    let mut node_x = 280.0f32;

    for raw_line in source.lines() {
        let line = raw_line.trim();

        if !in_fn {
            // Detect function definitions.
            if let Some(kind) = detect_fn_def(line) {
                let id = graph.add_node(kind, egui::pos2(50.0, fn_y_offset));
                last_exec = Some(id);
                in_fn = true;
                brace_depth = 0;
                node_x = 280.0;
                // FIX 2: Use shared helper for brace-depth counting.
                update_brace_depth(&mut brace_depth, line);
            }
        } else {
            // FIX 2: Use shared helper for brace-depth counting.
            update_brace_depth(&mut brace_depth, line);

            if brace_depth == 0 {
                // End of function body.
                in_fn = false;
                last_exec = None;
                fn_y_offset += 240.0;
                continue;
            }

            // Try to detect a known API call on this line.
            if let Some((kind, params)) = detect_api_call(line) {
                let id = graph.add_node(kind.clone(), egui::pos2(node_x, fn_y_offset));

                // Set literal params if parsed.
                if let Some(node) = graph.nodes.last_mut() {
                    for (i, p) in params.iter().enumerate() {
                        if i < node.params.len() {
                            node.params[i] = p.clone();
                        } else {
                            node.params.push(p.clone());
                        }
                    }
                }

                // Wire exec chain.
                if let Some(prev) = last_exec {
                    graph.add_connection(Connection {
                        from_node: prev,
                        from_pin: 0, // exec-out is always pin 0
                        to_node: id,
                        to_pin: 0, // exec-in is always pin 0
                    });
                }
                last_exec = Some(id);
                node_x += 200.0;
            }
            // Skip blank lines, variable declarations, comments — they produce no nodes.
        }
    }

    graph
}

// ── Helpers ────────────────────────────────────────────────────────────────────

fn detect_fn_def(line: &str) -> Option<NodeKind> {
    if line.starts_with("fn on_init") {
        Some(NodeKind::OnInit)
    } else if line.starts_with("fn on_update") {
        Some(NodeKind::OnUpdate)
    } else {
        None
    }
}

// FIX 2: The brace-depth counting logic (add opens, subtract closes) was
// copy-pasted twice in the main loop.  Extracted into a single helper.

/// Update `depth` by counting `{` and `}` on the given line.
fn update_brace_depth(depth: &mut usize, line: &str) {
    let opens = line.chars().filter(|&c| c == '{').count();
    let closes = line.chars().filter(|&c| c == '}').count();
    *depth = (*depth + opens).saturating_sub(closes);
}

// FIX 3: The 12 chained `if expr.contains("fn_name(")` blocks each followed
// the same pattern: check for the function name, optionally extract a string
// arg, then return `(NodeKind, params)`.  Replaced with a table-driven lookup.

/// A single entry in the API-call detection table.
struct ApiPattern {
    /// Substring to match in the expression (e.g. `"get_translation("`).
    needle: &'static str,
    /// The `NodeKind` to produce on match.
    kind: NodeKind,
    /// If `true`, extract the first `"..."` string argument as a parameter.
    extract_string: bool,
    /// Fallback value when `extract_string` is true but no literal is found.
    default_param: &'static str,
}

/// Table of known API calls and the node kinds they map to.
const API_PATTERNS: &[ApiPattern] = &[
    ApiPattern { needle: "get_translation(", kind: NodeKind::GetTranslation, extract_string: false, default_param: "" },
    ApiPattern { needle: "get_rotation(",    kind: NodeKind::GetRotation,    extract_string: false, default_param: "" },
    ApiPattern { needle: "is_key_pressed(",  kind: NodeKind::IsKeyPressed,   extract_string: true,  default_param: "" },
    ApiPattern { needle: "delta_time(",      kind: NodeKind::DeltaTime,      extract_string: false, default_param: "" },
    ApiPattern { needle: "set_translation(", kind: NodeKind::SetTranslation, extract_string: false, default_param: "" },
    ApiPattern { needle: "set_rotation(",    kind: NodeKind::SetRotation,    extract_string: false, default_param: "" },
    ApiPattern { needle: "apply_impulse(",   kind: NodeKind::ApplyImpulse,   extract_string: false, default_param: "" },
    ApiPattern { needle: "apply_force(",     kind: NodeKind::ApplyForce,     extract_string: false, default_param: "" },
    ApiPattern { needle: "spawn_entity(",    kind: NodeKind::SpawnEntity,    extract_string: true,  default_param: "entity" },
    ApiPattern { needle: "despawn_entity(",  kind: NodeKind::DespawnEntity,  extract_string: false, default_param: "" },
    ApiPattern { needle: "log(",             kind: NodeKind::Log,            extract_string: true,  default_param: "" },
];

/// Detects a known API call on a single (trimmed) line.
/// Returns (NodeKind, literal_params) or None.
fn detect_api_call(line: &str) -> Option<(NodeKind, Vec<String>)> {
    // Strip variable assignment prefix: "let x = call(...)" → "call(...)"
    let expr = strip_assignment(line);

    // FIX 3: Table-driven matching replaces the 12 duplicated if-blocks.
    for pat in API_PATTERNS {
        if expr.contains(pat.needle) {
            let params = if pat.extract_string {
                // Extract the function name (needle without the trailing `(`)
                let fn_name = &pat.needle[..pat.needle.len() - 1];
                let extracted = extract_string_arg(expr, fn_name)
                    .unwrap_or_else(|| pat.default_param.to_string());
                vec![extracted]
            } else {
                vec![]
            };
            return Some((pat.kind.clone(), params));
        }
    }

    // Branch detection (not a function call, so handled separately).
    if expr.contains("if ") && expr.ends_with('{') {
        return Some((NodeKind::Branch, vec![]));
    }

    // FIX 10: Use `MathOp::detect()` instead of duplicated inline operator checks.
    if let Some(op) = MathOp::detect(expr) {
        return Some((NodeKind::Math(op), vec![]));
    }

    None
}

/// Strips "let <var> = " or "<var> = " from the start of a line.
fn strip_assignment(line: &str) -> &str {
    if let Some(rest) = line.strip_prefix("let ") {
        // "let x = expr" → "expr"
        if let Some(eq_pos) = rest.find(" = ") {
            return rest[eq_pos + 3..].trim();
        }
    }
    if let Some(eq_pos) = line.find(" = ") {
        let lhs = &line[..eq_pos];
        // Make sure lhs is a simple identifier (no parens).
        if !lhs.contains('(') {
            return line[eq_pos + 3..].trim();
        }
    }
    line
}

/// Extract the first string literal argument from a call like `log("hello")`.
fn extract_string_arg(expr: &str, fn_name: &str) -> Option<String> {
    let call = format!("{}(", fn_name);
    let start = expr.find(&call)? + call.len();
    let rest = &expr[start..];
    // Find first quoted string.
    if let Some(q_start) = rest.find('"') {
        let inner = &rest[q_start + 1..];
        if let Some(q_end) = inner.find('"') {
            return Some(inner[..q_end].to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_empty_script() {
        let graph = from_source("");
        assert!(graph.nodes.is_empty());
    }

    #[test]
    fn parses_on_update_with_api_calls() {
        let src = r#"
fn on_update(id, dt) {
    let pos = get_translation(id);
    set_translation(id, pos[0], pos[1], pos[2]);
    log("tick");
}
"#;
        let graph = from_source(src);
        // Should have: on_update, get_translation, set_translation, log
        assert_eq!(graph.nodes.len(), 4);
        // Should have exec connections chaining them.
        assert_eq!(graph.connections.len(), 3);
    }

    #[test]
    fn parses_key_literal() {
        let src = r#"
fn on_update(id, dt) {
    let pressed = is_key_pressed("space");
}
"#;
        let graph = from_source(src);
        assert_eq!(graph.nodes.len(), 2);
        let kp = graph
            .nodes
            .iter()
            .find(|n| n.kind == super::NodeKind::IsKeyPressed)
            .unwrap();
        assert_eq!(kp.params.get(0).map(|s| s.as_str()), Some("space"));
    }
}
