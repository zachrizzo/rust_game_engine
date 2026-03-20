//! Blueprint-style visual script editor panel.
//!
//! Opens as a floating window when a `.rhai` file is double-clicked in the
//! Content Browser.  Provides two tabs:
//!
//! - **Code** — a plain text editor for the Rhai source.
//! - **Graph** — a visual node graph where nodes can be added, connected,
//!   moved, and edited, with every change regenerating the Rhai source.

use std::path::PathBuf;

use crate::script_graph::{
    codegen,
    converter,
    nodes::{Connection, NodeKind, ScriptGraph},
};
use crate::theme;

// ── View mode ─────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum ViewMode {
    Code,
    Graph,
}

// ── Pending wire (pin being dragged) ─────────────────────────────────────────

struct PendingWire {
    from_node: usize,
    from_pin: usize,
    from_pos: egui::Pos2,
}

// ── Param editing state ───────────────────────────────────────────────────────

#[derive(Default)]
struct EditingParam {
    node_id: usize,
    param_idx: usize,
    buffer: String,
    open: bool,
}

// ── Main panel ────────────────────────────────────────────────────────────────

pub struct ScriptEditorPanel {
    pub is_open: bool,
    pub file_path: Option<PathBuf>,
    /// Current Rhai source (canonical; code view and graph view both derive from this).
    source: String,
    /// Marks unsaved changes.
    modified: bool,
    view_mode: ViewMode,

    // Graph state.
    graph: ScriptGraph,
    pan: egui::Vec2,
    pending_wire: Option<PendingWire>,
    editing_param: EditingParam,

    // AI generation state.
    ai_prompt: String,
    show_ai_popup: bool,
}

impl Default for ScriptEditorPanel {
    fn default() -> Self {
        Self {
            is_open: false,
            file_path: None,
            source: String::new(),
            modified: false,
            view_mode: ViewMode::Graph,
            graph: ScriptGraph::new(),
            pan: egui::Vec2::ZERO,
            pending_wire: None,
            editing_param: EditingParam::default(),
            ai_prompt: String::new(),
            show_ai_popup: false,
        }
    }
}

impl ScriptEditorPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Open a `.rhai` file in the editor. Parses the source into the graph.
    pub fn open_file(&mut self, path: PathBuf) {
        let source = std::fs::read_to_string(&path).unwrap_or_default();
        self.load_source(source);
        self.file_path = Some(path);
        self.modified = false;
        self.is_open = true;
    }

    /// Create a new script with the given filename in the given directory.
    pub fn new_script(&mut self, dir: &std::path::Path, name: &str) {
        let file_name = if name.ends_with(".rhai") {
            name.to_string()
        } else {
            format!("{}.rhai", name)
        };
        let path = dir.join(&file_name);
        let default_source = "fn on_init(id) {\n}\n\nfn on_update(id, dt) {\n}\n";
        let _ = std::fs::write(&path, default_source);
        self.open_file(path);
    }

    /// Load source text into the editor and rebuild the graph.
    pub fn load_source(&mut self, source: String) {
        self.graph = converter::from_source(&source);
        self.source = source;
        self.pan = egui::Vec2::ZERO;
    }

    /// Rebuild source from the current graph state.
    fn sync_source_from_graph(&mut self) {
        self.source = codegen::emit(&self.graph);
        self.modified = true;
    }

    /// Save the current source to disk.
    fn save(&mut self) {
        if let Some(path) = &self.file_path {
            let _ = std::fs::write(path, &self.source);
            self.modified = false;
        }
    }

    // ── Main UI ───────────────────────────────────────────────────────────────

    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.is_open {
            return;
        }

        let title = if let Some(p) = &self.file_path {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if self.modified {
                format!("Script Editor — {}*", name)
            } else {
                format!("Script Editor — {}", name)
            }
        } else {
            "Script Editor".to_string()
        };

        let mut open = self.is_open;
        egui::Window::new(&title)
            .id(egui::Id::new("script_editor_window"))
            .open(&mut open)
            .default_size([900.0, 600.0])
            .min_size([500.0, 300.0])
            .resizable(true)
            .show(ctx, |ui| {
                self.window_contents(ui);
            });
        self.is_open = open;
    }

    fn window_contents(&mut self, ui: &mut egui::Ui) {
        // ── Toolbar ──────────────────────────────────────────────────────────
        ui.horizontal(|ui| {
            // View mode tabs.
            let code_btn = egui::Button::new(
                egui::RichText::new("Code").size(12.0),
            );
            let graph_btn = egui::Button::new(
                egui::RichText::new("Graph").size(12.0),
            );

            if ui
                .add(code_btn.fill(if self.view_mode == ViewMode::Code {
                    theme::ACCENT
                } else {
                    egui::Color32::TRANSPARENT
                }))
                .clicked()
            {
                self.view_mode = ViewMode::Code;
                // Sync from graph before switching to code.
                self.sync_source_from_graph();
            }
            if ui
                .add(graph_btn.fill(if self.view_mode == ViewMode::Graph {
                    theme::ACCENT
                } else {
                    egui::Color32::TRANSPARENT
                }))
                .clicked()
            {
                self.view_mode = ViewMode::Graph;
                // Re-parse source into graph when switching to graph view.
                self.graph = converter::from_source(&self.source);
            }

            ui.separator();

            if ui.button("💾 Save").clicked() {
                self.sync_source_from_graph();
                self.save();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("✨ AI Generate").clicked() {
                    self.show_ai_popup = true;
                }
            });
        });

        ui.separator();

        // ── AI prompt popup ───────────────────────────────────────────────────
        if self.show_ai_popup {
            self.ai_popup_ui(ui.ctx());
        }

        // ── Content view ──────────────────────────────────────────────────────
        match self.view_mode {
            ViewMode::Code => self.code_view(ui),
            ViewMode::Graph => self.graph_view(ui),
        }
    }

    // ── Code view ─────────────────────────────────────────────────────────────

    fn code_view(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::both().id_salt("script_code_scroll").show(ui, |ui| {
            let response = ui.add(
                egui::TextEdit::multiline(&mut self.source)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(30),
            );
            if response.changed() {
                self.modified = true;
            }
        });
    }

    // ── Graph view ────────────────────────────────────────────────────────────

    fn graph_view(&mut self, ui: &mut egui::Ui) {
        // Split: narrow palette on the left, canvas on the right.
        ui.horizontal(|ui| {
            // Left palette.
            egui::ScrollArea::vertical().id_salt("palette_scroll").max_width(140.0).show(
                ui,
                |ui| {
                    self.palette_ui(ui);
                },
            );

            ui.separator();

            // Graph canvas.
            let available = ui.available_size();
            self.graph_canvas(ui, available);
        });
    }

    // ── Node palette ──────────────────────────────────────────────────────────

    fn palette_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Nodes").strong().size(11.0));
        ui.separator();

        let mut add_node: Option<NodeKind> = None;

        for (category, tags) in NodeKind::palette_entries() {
            egui::CollapsingHeader::new(
                egui::RichText::new(*category).size(10.0).color(theme::TEXT_SECONDARY),
            )
            .default_open(true)
            .show(ui, |ui| {
                for tag in *tags {
                    let label = tag.title();
                    let kind = tag.to_kind();
                    let color = kind.header_color();
                    let btn = egui::Button::new(
                        egui::RichText::new(label).size(10.0),
                    )
                    .fill(color.gamma_multiply(0.6));
                    if ui.add(btn).clicked() {
                        add_node = Some(kind);
                    }
                }
            });
        }

        // Add the requested node near the center of the canvas.
        if let Some(kind) = add_node {
            let pos = egui::pos2(200.0 - self.pan.x, 150.0 - self.pan.y);
            let _id = self.graph.add_node(kind, pos);
            self.sync_source_from_graph();
        }
    }

    // ── Graph canvas ──────────────────────────────────────────────────────────

    fn graph_canvas(&mut self, ui: &mut egui::Ui, size: egui::Vec2) {
        let (canvas_resp, painter) =
            ui.allocate_painter(size, egui::Sense::click_and_drag());
        let origin = canvas_resp.rect.min;

        // ── Background ────────────────────────────────────────────────────────
        painter.rect_filled(canvas_resp.rect, 0.0, egui::Color32::from_rgb(28, 28, 32));
        draw_grid(&painter, canvas_resp.rect, self.pan);

        // ── Pan canvas (middle mouse or right mouse drag) ──────────────────
        if canvas_resp.dragged_by(egui::PointerButton::Middle)
            || canvas_resp.dragged_by(egui::PointerButton::Secondary)
        {
            self.pan += canvas_resp.drag_delta();
        }

        // ── Context menu on empty canvas ─────────────────────────────────────
        let mut add_at_cursor: Option<NodeKind> = None;
        canvas_resp.context_menu(|ui| {
            ui.label(egui::RichText::new("Add Node").strong());
            ui.separator();
            for (category, tags) in NodeKind::palette_entries() {
                ui.menu_button(*category, |ui| {
                    for tag in *tags {
                        if ui.button(tag.title()).clicked() {
                            add_at_cursor = Some(tag.to_kind());
                            ui.close();
                        }
                    }
                });
            }
        });

        if let Some(kind) = add_at_cursor {
            let cursor_canvas =
                canvas_resp.hover_pos().unwrap_or(origin + egui::vec2(200.0, 150.0));
            let pos = egui::pos2(
                cursor_canvas.x - origin.x - self.pan.x,
                cursor_canvas.y - origin.y - self.pan.y,
            );
            self.graph.add_node(kind, pos);
            self.sync_source_from_graph();
        }

        // ── Collect mutations (avoid borrow conflicts) ─────────────────────
        let mut deltas: Vec<(usize, egui::Vec2)> = Vec::new();
        let mut to_delete: Option<usize> = None;
        let mut start_wire: Option<PendingWire> = None;
        let mut complete_wire_on: Option<(usize, usize)> = None; // (node_id, pin_idx)
        let mut remove_wire: Option<(usize, usize)> = None; // (connection index)
        let mut commit_param: Option<(usize, usize, String)> = None; // (node_id, param_idx, val)
        let mut open_param_edit: Option<(usize, usize, String)> = None;

        // ── Draw connections ───────────────────────────────────────────────
        for conn in &self.graph.connections {
            let from_node = self.graph.nodes.iter().find(|n| n.id == conn.from_node);
            let to_node = self.graph.nodes.iter().find(|n| n.id == conn.to_node);
            if let (Some(from), Some(to)) = (from_node, to_node) {
                let from_pos = from.output_pin_screen_pos(conn.from_pin, origin, self.pan);
                let to_pos = to.input_pin_screen_pos(conn.to_pin, origin, self.pan);
                let from_type = from
                    .kind
                    .outputs()
                    .get(conn.from_pin)
                    .map(|p| p.pin_type.color())
                    .unwrap_or(egui::Color32::WHITE);
                draw_wire(&painter, from_pos, to_pos, from_type);

                // Right-click on wire area to disconnect.
                let wire_id = egui::Id::new("wire").with(conn.from_node).with(conn.from_pin).with(conn.to_node);
                let mid = egui::pos2((from_pos.x + to_pos.x) * 0.5, (from_pos.y + to_pos.y) * 0.5);
                let wire_hit = egui::Rect::from_center_size(mid, egui::vec2(14.0, 14.0));
                let wire_resp = ui.interact(wire_hit, wire_id, egui::Sense::click());
                wire_resp.context_menu(|ui| {
                    if ui.button("Disconnect").clicked() {
                        remove_wire = Some((conn.from_node, conn.from_pin));
                        ui.close();
                    }
                });
            }
        }

        // ── Draw rubber-band wire ──────────────────────────────────────────
        if let Some(pw) = &self.pending_wire {
            let end = canvas_resp.hover_pos().unwrap_or(pw.from_pos);
            draw_wire(&painter, pw.from_pos, end, egui::Color32::from_gray(200));
        }
        if canvas_resp.clicked() && self.pending_wire.is_some() {
            self.pending_wire = None;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.pending_wire = None;
        }

        // ── Draw nodes ─────────────────────────────────────────────────────
        for node in self.graph.nodes.iter() {
            let screen_rect = node.screen_rect(origin, self.pan);
            if !canvas_resp.rect.expand(200.0).intersects(screen_rect) {
                continue; // off-screen, skip
            }

            let node_id_base = egui::Id::new("sn").with(node.id);

            // Node drag (header area).
            let header_rect =
                egui::Rect::from_min_size(screen_rect.min, egui::vec2(screen_rect.width(), 28.0));
            let header_resp =
                ui.interact(header_rect, node_id_base.with("h"), egui::Sense::click_and_drag());
            if header_resp.dragged() {
                deltas.push((node.id, header_resp.drag_delta()));
            }
            // Select on click.
            if header_resp.clicked() {
                // Will toggle selection in apply phase.
            }
            // Delete via context menu.
            header_resp.context_menu(|ui| {
                if ui
                    .add(egui::Button::new(
                        egui::RichText::new("Delete Node")
                            .color(egui::Color32::from_rgb(220, 80, 80)),
                    ))
                    .clicked()
                {
                    to_delete = Some(node.id);
                    ui.close();
                }
            });

            // Delete via keyboard.
            if node.selected && ui.input(|i| i.key_pressed(egui::Key::Delete)) {
                to_delete = Some(node.id);
            }

            // ── Draw node background ────────────────────────────────────────
            let bg_color = if node.selected {
                egui::Color32::from_rgb(55, 55, 65)
            } else {
                egui::Color32::from_rgb(42, 42, 48)
            };
            painter.rect_filled(screen_rect, 6.0, bg_color);
            painter.rect_stroke(
                screen_rect,
                6.0,
                egui::Stroke::new(
                    if node.selected { 2.0 } else { 1.0 },
                    if node.selected {
                        theme::ACCENT
                    } else {
                        egui::Color32::from_gray(70)
                    },
                ),
                egui::epaint::StrokeKind::Outside,
            );

            // ── Header ─────────────────────────────────────────────────────
            painter.rect_filled(header_rect, egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, node.kind.header_color());
            painter.text(
                header_rect.center(),
                egui::Align2::CENTER_CENTER,
                node.kind.title(),
                egui::FontId::proportional(11.0),
                egui::Color32::WHITE,
            );

            // ── Input pins (left side) ────────────────────────────────────
            let inputs = node.kind.inputs();
            for (i, pin_def) in inputs.iter().enumerate() {
                let pin_pos = node.input_pin_screen_pos(i, origin, self.pan);
                let pin_rect = egui::Rect::from_center_size(pin_pos, egui::vec2(18.0, 18.0));
                let pin_color = pin_def.pin_type.color();

                painter.circle_filled(pin_pos, 5.0, pin_color);
                painter.circle_stroke(pin_pos, 5.0, egui::Stroke::new(1.0, egui::Color32::from_gray(180)));

                let label_pos = egui::pos2(pin_pos.x + 9.0, pin_pos.y);
                painter.text(
                    label_pos,
                    egui::Align2::LEFT_CENTER,
                    pin_def.label,
                    egui::FontId::proportional(9.5),
                    theme::TEXT_SECONDARY,
                );

                // Drop wire here.
                let pin_resp = ui.interact(pin_rect, node_id_base.with("ip").with(i), egui::Sense::click());
                if pin_resp.clicked() {
                    if self.pending_wire.is_some() {
                        complete_wire_on = Some((node.id, i));
                    }
                }
            }

            // ── Output pins (right side) ──────────────────────────────────
            let outputs = node.kind.outputs();
            for (i, pin_def) in outputs.iter().enumerate() {
                let pin_pos = node.output_pin_screen_pos(i, origin, self.pan);
                let pin_rect = egui::Rect::from_center_size(pin_pos, egui::vec2(18.0, 18.0));
                let pin_color = pin_def.pin_type.color();

                painter.circle_filled(pin_pos, 5.0, pin_color);
                painter.circle_stroke(pin_pos, 5.0, egui::Stroke::new(1.0, egui::Color32::from_gray(180)));

                let label_pos = egui::pos2(pin_pos.x - 9.0, pin_pos.y);
                painter.text(
                    label_pos,
                    egui::Align2::RIGHT_CENTER,
                    pin_def.label,
                    egui::FontId::proportional(9.5),
                    theme::TEXT_SECONDARY,
                );

                // Start wire drag from this pin.
                let pin_resp = ui.interact(pin_rect, node_id_base.with("op").with(i), egui::Sense::click());
                if pin_resp.clicked() {
                    if self.pending_wire.is_none() {
                        start_wire = Some(PendingWire {
                            from_node: node.id,
                            from_pin: i,
                            from_pos: pin_pos,
                        });
                    }
                }
            }

            // ── Editable literal params ─────────────────────────────────────
            let param_count = node.kind.param_count();
            if param_count > 0 {
                let params_y = screen_rect.top() + 28.0 + inputs.len().max(outputs.len()) as f32 * 22.0 + 4.0;
                for pi in 0..param_count {
                    let label = node.kind.param_label(pi);
                    let value = node.params.get(pi).map(|s| s.as_str()).unwrap_or("");
                    let param_rect = egui::Rect::from_min_size(
                        egui::pos2(screen_rect.left() + 8.0, params_y + pi as f32 * 26.0),
                        egui::vec2(screen_rect.width() - 16.0, 22.0),
                    );

                    // Draw param row.
                    painter.rect_filled(param_rect, 3.0, egui::Color32::from_rgb(30, 30, 36));
                    painter.rect_stroke(param_rect, 3.0, egui::Stroke::new(1.0, egui::Color32::from_gray(55)), egui::epaint::StrokeKind::Outside);
                    painter.text(
                        egui::pos2(param_rect.left() + 4.0, param_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        format!("{}: {}", label, if value.is_empty() { "—" } else { value }),
                        egui::FontId::monospace(9.5),
                        theme::TEXT_PRIMARY,
                    );

                    let param_resp = ui.interact(
                        param_rect,
                        node_id_base.with("pp").with(pi),
                        egui::Sense::click(),
                    );
                    if param_resp.double_clicked() {
                        open_param_edit = Some((node.id, pi, value.to_string()));
                    }
                }
            }
        }

        // ── Apply mutations ────────────────────────────────────────────────
        let mut graph_changed = false;

        for (id, delta) in deltas {
            if let Some(n) = self.graph.nodes.iter_mut().find(|n| n.id == id) {
                n.pos += delta;
            }
        }
        if let Some(id) = to_delete {
            self.graph.remove_node(id);
            graph_changed = true;
        }
        if let Some(pw) = start_wire {
            self.pending_wire = Some(pw);
        }
        if let Some((node_id, pin_idx)) = complete_wire_on {
            if let Some(pw) = self.pending_wire.take() {
                self.graph.add_connection(Connection {
                    from_node: pw.from_node,
                    from_pin: pw.from_pin,
                    to_node: node_id,
                    to_pin: pin_idx,
                });
                graph_changed = true;
            }
        }
        if let Some((from_node, from_pin)) = remove_wire {
            self.graph.connections.retain(|c| !(c.from_node == from_node && c.from_pin == from_pin));
            graph_changed = true;
        }
        if let Some((node_id, param_idx, ref val)) = commit_param {
            if let Some(n) = self.graph.nodes.iter_mut().find(|n| n.id == node_id) {
                while n.params.len() <= param_idx {
                    n.params.push(String::new());
                }
                n.params[param_idx] = val.clone();
            }
            graph_changed = true;
        }

        if let Some((node_id, param_idx, val)) = open_param_edit {
            self.editing_param = EditingParam { node_id, param_idx, buffer: val, open: true };
        }

        if graph_changed {
            self.sync_source_from_graph();
        }

        // ── Param edit popup ───────────────────────────────────────────────
        if self.editing_param.open {
            let mut open = true;
            egui::Window::new("Edit Value")
                .id(egui::Id::new("param_edit_popup"))
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Value:");
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.editing_param.buffer)
                                .desired_width(200.0),
                        );
                        if resp.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        {
                            commit_param = Some((
                                self.editing_param.node_id,
                                self.editing_param.param_idx,
                                self.editing_param.buffer.clone(),
                            ));
                            self.editing_param.open = false;
                        }
                    });
                    if ui.button("OK").clicked() {
                        commit_param = Some((
                            self.editing_param.node_id,
                            self.editing_param.param_idx,
                            self.editing_param.buffer.clone(),
                        ));
                        self.editing_param.open = false;
                    }
                });
            if !open {
                self.editing_param.open = false;
            }
            // Apply the committed param from the popup.
            if let Some((node_id, param_idx, val)) = commit_param {
                if let Some(n) = self.graph.nodes.iter_mut().find(|n| n.id == node_id) {
                    while n.params.len() <= param_idx {
                        n.params.push(String::new());
                    }
                    n.params[param_idx] = val;
                }
                self.sync_source_from_graph();
            }
        }
    }

    // ── AI prompt popup ───────────────────────────────────────────────────────

    fn ai_popup_ui(&mut self, ctx: &egui::Context) {
        let mut open = self.show_ai_popup;
        egui::Window::new("Generate Script with AI")
            .id(egui::Id::new("ai_gen_popup"))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label("Describe the behavior you want:");
                ui.add(
                    egui::TextEdit::multiline(&mut self.ai_prompt)
                        .desired_rows(4)
                        .desired_width(400.0)
                        .hint_text("e.g. patrol back and forth on the X axis at speed 3"),
                );
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Generate").clicked() {
                        // For now, insert a placeholder template.
                        // In a full implementation this would call the MCP bridge.
                        let prompt_lower = self.ai_prompt.to_lowercase();
                        let source = generate_from_prompt(&prompt_lower);
                        self.load_source(source);
                        self.modified = true;
                        self.show_ai_popup = false;
                    }
                    if ui.button("Cancel").clicked() {
                        self.show_ai_popup = false;
                    }
                });
                ui.separator();
                ui.label(
                    egui::RichText::new(
                        "Tip: Connect an MCP server to use a real LLM for generation.",
                    )
                    .size(10.0)
                    .color(egui::Color32::from_gray(140)),
                );
            });
        self.show_ai_popup = open;
    }
}

// ── Helper: generate stub from prompt keywords ────────────────────────────────

fn generate_from_prompt(prompt: &str) -> String {
    if prompt.contains("patrol") || prompt.contains("back and forth") {
        return r#"fn on_init(id) {
    log("patrol started");
}

fn on_update(id, dt) {
    let pos = get_translation(id);
    let new_x = pos[0] + 2.0 * dt;
    set_translation(id, new_x, pos[1], pos[2]);
}
"#
        .to_string();
    }
    if prompt.contains("jump") || prompt.contains("impulse") {
        return r#"fn on_init(id) {
}

fn on_update(id, dt) {
    let pressed = is_key_pressed("space");
    if pressed {
        apply_impulse(id, 0.0, 8.0, 0.0);
    }
}
"#
        .to_string();
    }
    if prompt.contains("log") || prompt.contains("print") {
        return r#"fn on_init(id) {
    log("entity ready");
}

fn on_update(id, dt) {
}
"#
        .to_string();
    }
    // Default template.
    r#"fn on_init(id) {
}

fn on_update(id, dt) {
    let pos = get_translation(id);
    set_translation(id, pos[0], pos[1], pos[2]);
}
"#
    .to_string()
}

// ── Canvas drawing helpers ────────────────────────────────────────────────────

fn draw_grid(painter: &egui::Painter, rect: egui::Rect, pan: egui::Vec2) {
    let grid_size = 40.0;
    let line_color = egui::Color32::from_gray(40);
    let dot_color = egui::Color32::from_gray(55);

    // Vertical lines.
    let x_start = rect.left() + (pan.x % grid_size);
    let mut x = x_start;
    while x <= rect.right() {
        painter.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], egui::Stroke::new(1.0, line_color));
        x += grid_size;
    }

    // Horizontal lines.
    let y_start = rect.top() + (pan.y % grid_size);
    let mut y = y_start;
    while y <= rect.bottom() {
        painter.line_segment([egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)], egui::Stroke::new(1.0, line_color));
        y += grid_size;
    }

    // Dots at intersections.
    let mut xi = x_start;
    while xi <= rect.right() {
        let mut yi = y_start;
        while yi <= rect.bottom() {
            painter.circle_filled(egui::pos2(xi, yi), 1.5, dot_color);
            yi += grid_size;
        }
        xi += grid_size;
    }
}

fn draw_wire(painter: &egui::Painter, from: egui::Pos2, to: egui::Pos2, color: egui::Color32) {
    // S-curve using a 4-point polyline: out → curve → in.
    let dx = (to.x - from.x).abs().max(60.0) * 0.5;
    let p0 = from;
    let p1 = egui::pos2(from.x + dx, from.y);
    let p2 = egui::pos2(to.x - dx, to.y);
    let p3 = to;

    // Approximate bezier with polyline segments.
    let steps = 20usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        let bx = u * u * u * p0.x + 3.0 * u * u * t * p1.x + 3.0 * u * t * t * p2.x + t * t * t * p3.x;
        let by = u * u * u * p0.y + 3.0 * u * u * t * p1.y + 3.0 * u * t * t * p2.y + t * t * t * p3.y;
        pts.push(egui::pos2(bx, by));
    }

    painter.add(egui::Shape::line(pts, egui::Stroke::new(2.0, color)));
}
