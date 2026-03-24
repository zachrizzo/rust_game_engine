//! Blueprint-style visual script editor panel.
//!
//! Opens as a floating window when a `.rhai` file is edited from the
//! Content Browser. Provides two tabs:
//!
//! - **Code** — a plain text editor for the Rhai source.
//! - **Graph** — a visual node graph where nodes can be added, connected,
//!   moved, and edited, with every change regenerating the Rhai source.

use std::path::PathBuf;

use crate::script_graph::{
    codegen, converter,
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
    /// True if the wire started from an input pin (reverse direction).
    is_input: bool,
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

    /// When `true`, the script editor opens in a separate OS window (viewport).
    /// When `false`, it opens as a floating egui::Window inside the main editor.
    pub use_separate_window: bool,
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
            use_separate_window: true,
        }
    }
}

impl ScriptEditorPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Open a `.rhai` file in the editor. Parses the source into the graph.
    /// If the same file is already open, just brings the window to front.
    pub fn open_file(&mut self, path: PathBuf) {
        if self.is_open && self.file_path.as_ref() == Some(&path) {
            // Already open — just make sure window is visible.
            return;
        }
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

    /// Short label for use in the tab bar (e.g. "enemy.rhai*").
    pub fn tab_label(&self) -> String {
        let name = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "untitled.rhai".into());
        if self.modified {
            format!("{}*", name)
        } else {
            name
        }
    }

    /// Returns true when there is a file open and ready to display.
    pub fn has_content(&self) -> bool {
        self.file_path.is_some()
    }

    // ── Main UI ────────────────────────────────────────────────────────────

    /// Show the script editor — either in a native OS window (viewport) or as
    /// a floating `egui::Window` inside the main editor, depending on
    /// `use_separate_window`.
    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.is_open || self.file_path.is_none() {
            return;
        }

        let label = self.tab_label();

        if self.use_separate_window {
            self.show_as_viewport(ctx, &label);
        } else {
            self.show_as_embedded(ctx, &label);
        }
    }

    /// Show in a separate native OS window via egui's immediate viewport API.
    fn show_as_viewport(&mut self, ctx: &egui::Context, label: &str) {
        let viewport_id = egui::ViewportId::from_hash_of("script_editor_viewport");
        let builder = egui::ViewportBuilder::default()
            .with_title(format!("Script Editor — {}", label))
            .with_inner_size(egui::vec2(1200.0, 800.0))
            .with_min_inner_size(egui::vec2(600.0, 400.0));

        ctx.show_viewport_immediate(viewport_id, builder, |ctx, _class| {
            // Check if the user requested to close this viewport.
            let close_requested = ctx.input(|i| i.viewport().close_requested());
            if close_requested {
                self.is_open = false;
                return;
            }

            // Fill the entire viewport with a CentralPanel.
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(crate::theme::BG_PANEL)
                        .inner_margin(egui::Margin::same(6)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if crate::panels::helpers::dock_button(
                            ui,
                            "Move this panel back inside the main editor window",
                        ) {
                            self.use_separate_window = false;
                        }
                        ui.separator();
                        // Explicit close button (works even if OS close button doesn't propagate)
                        if ui
                            .button(
                                egui::RichText::new("Close")
                                    .size(11.0)
                                    .color(crate::theme::STATUS_ERROR),
                            )
                            .clicked()
                        {
                            self.is_open = false;
                        }
                    });
                    ui.separator();
                    self.panel_ui(ui);
                });
        });
    }

    /// Show as a floating `egui::Window` embedded inside the main editor.
    fn show_as_embedded(&mut self, ctx: &egui::Context, label: &str) {
        let mut open = true;

        egui::Window::new(format!("Script Editor — {}", label))
            .id(egui::Id::new("script_editor_window"))
            .open(&mut open)
            .default_size([1200.0, 800.0])
            .min_size([600.0, 400.0])
            .resizable(true)
            .collapsible(true)
            .frame(
                egui::Frame::new()
                    .fill(crate::theme::BG_PANEL)
                    .inner_margin(egui::Margin::same(4)),
            )
            .show(ctx, |ui| {
                // Toggle button to pop out into a separate window.
                ui.horizontal(|ui| {
                    if ui
                        .button(
                            egui::RichText::new("Pop Out")
                                .size(11.0)
                                .color(crate::theme::TEXT_SECONDARY),
                        )
                        .on_hover_text("Open in a separate OS window")
                        .clicked()
                    {
                        self.use_separate_window = true;
                    }
                    ui.separator();
                });
                ui.separator();
                self.panel_ui(ui);
            });

        if !open {
            self.is_open = false;
        }
    }

    fn panel_ui(&mut self, ui: &mut egui::Ui) {
        // ── Toolbar ──────────────────────────────────────────────────────────
        ui.horizontal(|ui| {
            // View mode tabs.
            let code_btn = egui::Button::new(egui::RichText::new("Code").size(12.0));
            let graph_btn = egui::Button::new(egui::RichText::new("Graph").size(12.0));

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
        });

        ui.separator();

        // ── Content view ──────────────────────────────────────────────────────
        match self.view_mode {
            ViewMode::Code => self.code_view(ui),
            ViewMode::Graph => self.graph_view(ui),
        }
    }

    // ── Code view ─────────────────────────────────────────────────────────────

    fn code_view(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::both()
            .id_salt("script_code_scroll")
            .show(ui, |ui| {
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
        // Force the graph area to take ALL remaining height.
        let available = ui.available_size();

        ui.allocate_ui_with_layout(
            available,
            egui::Layout::left_to_right(egui::Align::TOP),
            |ui| {
                // Left palette — fixed width, full height.
                ui.allocate_ui(egui::vec2(130.0, available.y), |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("palette_scroll")
                        .show(ui, |ui| {
                            self.palette_ui(ui);
                        });
                });

                ui.separator();

                // Graph canvas — takes all remaining space.
                let canvas_size = egui::vec2((available.x - 140.0).max(200.0), available.y);
                self.graph_canvas(ui, canvas_size);
            },
        );
    }

    // ── Node palette ──────────────────────────────────────────────────────────

    fn palette_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Nodes").strong().size(11.0));
        ui.separator();

        let mut add_node: Option<NodeKind> = None;

        for (category, tags) in NodeKind::palette_entries() {
            egui::CollapsingHeader::new(
                egui::RichText::new(*category)
                    .size(10.0)
                    .color(theme::TEXT_SECONDARY),
            )
            .default_open(false)
            .show(ui, |ui| {
                for tag in *tags {
                    let label = tag.title();
                    let kind = tag.to_kind();
                    let color = kind.header_color();
                    let btn = egui::Button::new(egui::RichText::new(label).size(10.0))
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
        let (canvas_resp, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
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
            let cursor_canvas = canvas_resp
                .hover_pos()
                .unwrap_or(origin + egui::vec2(200.0, 150.0));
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
                let wire_id = egui::Id::new("wire")
                    .with(conn.from_node)
                    .with(conn.from_pin)
                    .with(conn.to_node);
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
        // Escape always cancels.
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
            let header_resp = ui.interact(
                header_rect,
                node_id_base.with("h"),
                egui::Sense::click_and_drag(),
            );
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
            painter.rect_filled(
                header_rect,
                egui::CornerRadius {
                    nw: 6,
                    ne: 6,
                    sw: 0,
                    se: 0,
                },
                node.kind.header_color(),
            );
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
                let pin_rect = egui::Rect::from_center_size(pin_pos, egui::vec2(24.0, 24.0));
                let pin_color = pin_def.pin_type.color();

                // Highlight pin on hover
                let pin_resp = ui.interact(
                    pin_rect,
                    node_id_base.with("ip").with(i),
                    egui::Sense::click_and_drag(),
                );
                let hovered = pin_resp.hovered() || pin_resp.dragged();
                let radius = if hovered { 7.0 } else { 5.0 };

                painter.circle_filled(pin_pos, radius, pin_color);
                painter.circle_stroke(
                    pin_pos,
                    radius,
                    egui::Stroke::new(
                        if hovered { 2.0 } else { 1.0 },
                        if hovered { egui::Color32::WHITE } else { egui::Color32::from_gray(180) },
                    ),
                );

                let label_pos = egui::pos2(pin_pos.x + 10.0, pin_pos.y);
                painter.text(
                    label_pos,
                    egui::Align2::LEFT_CENTER,
                    pin_def.label,
                    egui::FontId::proportional(9.5),
                    theme::TEXT_SECONDARY,
                );

                // Complete a pending wire by clicking or releasing drag on input pin.
                if (pin_resp.clicked() || pin_resp.hovered() && ui.input(|i| i.pointer.any_released()))
                    && self.pending_wire.is_some()
                {
                    complete_wire_on = Some((node.id, i));
                }

                // Also allow starting a wire FROM an input pin (for reverse wiring).
                if pin_resp.drag_started() && self.pending_wire.is_none() {
                    start_wire = Some(PendingWire {
                        from_node: node.id,
                        from_pin: i,
                        from_pos: pin_pos,
                        is_input: true,
                    });
                }
            }

            // ── Output pins (right side) ──────────────────────────────────
            let outputs = node.kind.outputs();
            for (i, pin_def) in outputs.iter().enumerate() {
                let pin_pos = node.output_pin_screen_pos(i, origin, self.pan);
                let pin_rect = egui::Rect::from_center_size(pin_pos, egui::vec2(24.0, 24.0));
                let pin_color = pin_def.pin_type.color();

                let pin_resp = ui.interact(
                    pin_rect,
                    node_id_base.with("op").with(i),
                    egui::Sense::click_and_drag(),
                );
                let hovered = pin_resp.hovered() || pin_resp.dragged();
                let radius = if hovered { 7.0 } else { 5.0 };

                painter.circle_filled(pin_pos, radius, pin_color);
                painter.circle_stroke(
                    pin_pos,
                    radius,
                    egui::Stroke::new(
                        if hovered { 2.0 } else { 1.0 },
                        if hovered { egui::Color32::WHITE } else { egui::Color32::from_gray(180) },
                    ),
                );

                let label_pos = egui::pos2(pin_pos.x - 10.0, pin_pos.y);
                painter.text(
                    label_pos,
                    egui::Align2::RIGHT_CENTER,
                    pin_def.label,
                    egui::FontId::proportional(9.5),
                    theme::TEXT_SECONDARY,
                );

                // Start wire drag from output pin (click or drag).
                if (pin_resp.clicked() || pin_resp.drag_started()) && self.pending_wire.is_none() {
                    start_wire = Some(PendingWire {
                        from_node: node.id,
                        from_pin: i,
                        from_pos: pin_pos,
                        is_input: false,
                    });
                }

                // Complete a pending wire on output pin (if started from input).
                if (pin_resp.clicked() || pin_resp.hovered() && ui.input(|i| i.pointer.any_released()))
                    && self.pending_wire.as_ref().map_or(false, |pw| pw.is_input)
                {
                    complete_wire_on = Some((node.id, i));
                }
            }

            // ── Editable literal params ─────────────────────────────────────
            let param_count = node.kind.param_count();
            if param_count > 0 {
                let params_y =
                    screen_rect.top() + 28.0 + inputs.len().max(outputs.len()) as f32 * 22.0 + 4.0;
                for pi in 0..param_count {
                    let label = node.kind.param_label(pi);
                    let value = node.params.get(pi).map(|s| s.as_str()).unwrap_or("");
                    let param_rect = egui::Rect::from_min_size(
                        egui::pos2(screen_rect.left() + 8.0, params_y + pi as f32 * 26.0),
                        egui::vec2(screen_rect.width() - 16.0, 22.0),
                    );

                    // Draw param row.
                    painter.rect_filled(param_rect, 3.0, egui::Color32::from_rgb(30, 30, 36));
                    painter.rect_stroke(
                        param_rect,
                        3.0,
                        egui::Stroke::new(1.0, egui::Color32::from_gray(55)),
                        egui::epaint::StrokeKind::Outside,
                    );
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
                let connection = if pw.is_input {
                    // Wire started from input, completed on output → reverse direction.
                    Connection {
                        from_node: node_id,
                        from_pin: pin_idx,
                        to_node: pw.from_node,
                        to_pin: pw.from_pin,
                    }
                } else {
                    // Wire started from output, completed on input → normal direction.
                    Connection {
                        from_node: pw.from_node,
                        from_pin: pw.from_pin,
                        to_node: node_id,
                        to_pin: pin_idx,
                    }
                };
                self.graph.add_connection(connection);
                graph_changed = true;
            }
        } else if self.pending_wire.is_some() && ui.input(|i| i.pointer.any_released()) {
            // Mouse released without hitting a pin — cancel the wire.
            self.pending_wire = None;
        }
        if let Some((from_node, from_pin)) = remove_wire {
            self.graph
                .connections
                .retain(|c| !(c.from_node == from_node && c.from_pin == from_pin));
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
            self.editing_param = EditingParam {
                node_id,
                param_idx,
                buffer: val,
                open: true,
            };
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
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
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
        painter.line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            egui::Stroke::new(1.0, line_color),
        );
        x += grid_size;
    }

    // Horizontal lines.
    let y_start = rect.top() + (pan.y % grid_size);
    let mut y = y_start;
    while y <= rect.bottom() {
        painter.line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            egui::Stroke::new(1.0, line_color),
        );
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
        let (u2, t2) = (u * u, t * t);
        let (u3, t3) = (u2 * u, t2 * t);
        let bx = u3 * p0.x + 3.0 * u2 * t * p1.x + 3.0 * u * t2 * p2.x + t3 * p3.x;
        let by = u3 * p0.y + 3.0 * u2 * t * p1.y + 3.0 * u * t2 * p2.y + t3 * p3.y;
        pts.push(egui::pos2(bx, by));
    }

    painter.add(egui::Shape::line(pts, egui::Stroke::new(2.0, color)));
}
