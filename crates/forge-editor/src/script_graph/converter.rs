//! Converter: parse Rhai source into a `ScriptGraph`.

use super::nodes::{NodeKind, ScriptGraph};

/// Parse `source` and produce a best-effort `ScriptGraph`.
///
/// Currently creates event nodes for any `fn on_init` / `fn on_update`
/// function definitions found in the source. A full implementation would
/// parse the full Rhai AST.
pub fn from_source(source: &str) -> ScriptGraph {
    let mut graph = ScriptGraph::new();

    let has_on_init = source.contains("fn on_init");
    let has_on_update = source.contains("fn on_update");

    let mut x = 80.0_f32;
    let y = 80.0_f32;

    if has_on_init {
        graph.add_node(NodeKind::OnInit, egui::pos2(x, y));
        x += 200.0;
    }
    if has_on_update {
        graph.add_node(NodeKind::OnUpdate, egui::pos2(x, y));
    }

    graph
}
