//! Parse Rhai source into a ScriptGraph.
//!
//! This is a best-effort structural converter that recognises `fn on_init` and
//! `fn on_update` and creates the corresponding event nodes. Unknown function
//! bodies are represented as comments in the generated graph.

use super::nodes::{NodeKind, ScriptGraph};

/// Convert Rhai source into a `ScriptGraph`.
///
/// The conversion is intentionally simple: it creates event nodes for
/// recognised entry points and doesn't attempt to parse the full Rhai AST.
pub fn from_source(source: &str) -> ScriptGraph {
    let mut graph = ScriptGraph::new();

    let has_init = source.contains("fn on_init");
    let has_update = source.contains("fn on_update");

    if has_init {
        graph.add_node(NodeKind::OnInit, egui::pos2(80.0, 80.0));
    }
    if has_update {
        graph.add_node(NodeKind::OnUpdate, egui::pos2(80.0, 180.0));
    }

    if !has_init && !has_update && !source.trim().is_empty() {
        // Unknown structure — add a comment-style literal node.
        graph.add_node(NodeKind::Literal("// imported".into()), egui::pos2(80.0, 80.0));
    }

    graph
}
