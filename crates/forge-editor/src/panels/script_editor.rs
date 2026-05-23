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
    nodes::{Connection, HEADER_HEIGHT, NodeKind, PARAM_ROW_HEIGHT, PIN_ROW_HEIGHT, ScriptGraph},
};
use crate::theme;
use crate::widgets::ui::{empty_state, tooltip_with_shortcut};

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

impl EditingParam {
    // FIX 4 (param commit): The identical "collect node_id, param_idx, buffer
    // and close the popup" block was duplicated in the Enter-key handler and
    // the OK-button handler.  Extracted into a method.
    fn commit(&mut self) -> Option<(usize, usize, String)> {
        self.open = false;
        Some((self.node_id, self.param_idx, self.buffer.clone()))
    }
}

// ── Compile output ────────────────────────────────────────────────────────────

/// Kind of a compile-output line (drives its text color).
#[derive(Clone, Copy, PartialEq)]
enum CompileLineKind {
    Info,
    Success,
    Error,
}

struct CompileLine {
    kind: CompileLineKind,
    text: String,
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

    /// Recent compile-output lines (save / reload / compile messages).
    compile_output: Vec<CompileLine>,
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
            compile_output: Vec::new(),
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
        let Some(path) = self.file_path.clone() else {
            return;
        };
        match std::fs::write(&path, &self.source) {
            Ok(()) => {
                self.modified = false;
                self.push_output(
                    CompileLineKind::Success,
                    format!("Saved {}", file_label(&path)),
                );
            }
            Err(err) => self.push_output(CompileLineKind::Error, format!("Save failed: {}", err)),
        }
    }

    /// Reload the current file from disk, discarding in-memory edits.
    fn reload(&mut self) {
        let Some(path) = self.file_path.clone() else {
            return;
        };
        match std::fs::read_to_string(&path) {
            Ok(source) => {
                self.load_source(source);
                self.modified = false;
                self.push_output(
                    CompileLineKind::Info,
                    format!("Reloaded {}", file_label(&path)),
                );
            }
            Err(err) => self.push_output(CompileLineKind::Error, format!("Reload failed: {}", err)),
        }
    }

    /// Run a lightweight compile check on the current source.
    fn compile(&mut self) {
        // The engine currently does not expose a synchronous Rhai compile
        // entry point to the editor; fall back to a simple brace-balance
        // sanity check so the button still gives user feedback.
        let (kind, msg) = match brace_balance(&self.source) {
            Ok(()) => (
                CompileLineKind::Success,
                "Compile OK (syntax balanced)".into(),
            ),
            Err(BraceError::UnmatchedClose) => (
                CompileLineKind::Error,
                "Compile error: unmatched `}`".into(),
            ),
            Err(BraceError::Unclosed(n)) => (
                CompileLineKind::Error,
                format!("Compile error: {} unclosed `{{`", n),
            ),
        };
        self.push_output(kind, msg);
    }

    fn push_output(&mut self, kind: CompileLineKind, text: String) {
        // Keep at most 50 lines so the pane doesn't grow unbounded.
        if self.compile_output.len() >= 50 {
            self.compile_output.remove(0);
        }
        self.compile_output.push(CompileLine { kind, text });
    }

    /// Short label for use in the tab bar (e.g. "enemy.rhai*").
    pub fn tab_label(&self) -> String {
        let name = self
            .file_path
            .as_deref()
            .map(file_label)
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
        use crate::panels::helpers::ViewportResult;
        let result = crate::panels::helpers::show_in_viewport(
            ctx,
            "script_editor_viewport",
            &format!("Script Editor \u{2014} {}", label),
            egui::vec2(1200.0, 800.0),
            egui::vec2(600.0, 400.0),
            "Move this panel back inside the main editor window",
            |ui| {
                self.panel_ui(ui);
            },
        );
        match result {
            ViewportResult::Dock => self.use_separate_window = false,
            ViewportResult::Close => self.is_open = false,
            ViewportResult::Open => {}
        }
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
            .frame(crate::theme::panel_frame(egui::Margin::same(4)))
            .show(ctx, |ui| {
                // Toggle button to pop out into a separate window.
                ui.horizontal(|ui| {
                    if crate::theme::pop_out_button(ui, "Open in a separate OS window") {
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
        // Empty-state: no file loaded.
        if self.file_path.is_none() {
            empty_state(
                ui,
                "\u{1F4DC}", // 📜 scroll
                "No script open",
                Some("Open a .rhai file from the Content Drawer"),
            );
            return;
        }

        // ── File tabs ────────────────────────────────────────────────────────
        self.file_tabs_ui(ui);

        // ── View-mode + action toolbar ───────────────────────────────────────
        self.toolbar_ui(ui);

        ui.separator();

        // ── Content view ──────────────────────────────────────────────────────
        // Leave vertical room for the compile-output pane at the bottom.
        let output_reserve = if self.compile_output.is_empty() {
            0.0
        } else {
            96.0
        };
        let content_height = (ui.available_height() - output_reserve).max(100.0);

        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), content_height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| match self.view_mode {
                ViewMode::Code => self.code_view(ui),
                ViewMode::Graph => self.graph_view(ui),
            },
        );

        // ── Compile-output pane ──────────────────────────────────────────────
        if !self.compile_output.is_empty() {
            self.compile_output_ui(ui);
        }
    }

    // ── File tabs ────────────────────────────────────────────────────────────

    /// Render the file-tab strip at the top of the editor. Currently the
    /// editor only tracks a single file at a time, so exactly one tab is
    /// drawn, but the rendering is structured so additional tabs can be
    /// added in the future.
    fn file_tabs_ui(&mut self, ui: &mut egui::Ui) {
        // Tighter spacing between tabs.
        let prev_spacing = ui.spacing().item_spacing;
        ui.spacing_mut().item_spacing = egui::vec2(2.0, 0.0);

        ui.horizontal(|ui| {
            let label = self.tab_label();
            if tab_chip(
                ui, &label, /* active = */ true, /* show_close = */ true,
            ) {
                // Close clicked on the active tab.
                self.is_open = false;
            }
        });

        ui.spacing_mut().item_spacing = prev_spacing;
        ui.add_space(2.0);
    }

    // ── Toolbar ──────────────────────────────────────────────────────────────

    fn toolbar_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // View-mode tabs — tight spacing, consistent rounding.
            ui.spacing_mut().item_spacing.x = 2.0;
            if view_mode_chip(ui, "Code", self.view_mode == ViewMode::Code) {
                self.view_mode = ViewMode::Code;
                self.sync_source_from_graph();
            }
            if view_mode_chip(ui, "Graph", self.view_mode == ViewMode::Graph) {
                self.view_mode = ViewMode::Graph;
                self.graph = converter::from_source(&self.source);
            }

            ui.separator();

            // Action buttons — Save / Reload / Compile with shortcut tooltips.
            if action_button(ui, "\u{1F4BE} Save", 72.0, "Save", "Cmd+S") {
                self.sync_source_from_graph();
                self.save();
            }
            if action_button(
                ui,
                "\u{21BB} Reload",
                76.0,
                "Reload from disk (discards edits)",
                "Cmd+Shift+R",
            ) {
                self.reload();
            }
            if action_button(ui, "\u{25B6} Compile", 80.0, "Compile & validate", "Cmd+B") {
                self.sync_source_from_graph();
                self.compile();
            }

            // Modified indicator pushed to the right.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.modified {
                    ui.label(
                        egui::RichText::new("unsaved")
                            .size(theme::FONT_CAPTION)
                            .color(theme::STATUS_WARNING),
                    );
                }
            });
        });
    }

    // ── Compile-output pane ─────────────────────────────────────────────────

    fn compile_output_ui(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("OUTPUT")
                    .size(theme::FONT_SMALL)
                    .color(theme::TEXT_SECONDARY)
                    .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button(
                        egui::RichText::new("Clear")
                            .size(theme::FONT_CAPTION)
                            .color(theme::TEXT_SECONDARY),
                    )
                    .clicked()
                {
                    self.compile_output.clear();
                }
            });
        });

        egui::ScrollArea::vertical()
            .id_salt("script_output_scroll")
            .max_height(80.0)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for line in &self.compile_output {
                    let color = match line.kind {
                        CompileLineKind::Success => theme::STATUS_SUCCESS,
                        CompileLineKind::Error => theme::STATUS_ERROR,
                        CompileLineKind::Info => theme::TEXT_SECONDARY,
                    };
                    ui.label(
                        egui::RichText::new(&line.text)
                            .family(egui::FontFamily::Monospace)
                            .size(theme::FONT_CAPTION)
                            .color(color),
                    );
                }
            });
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
                    .size(theme::FONT_SMALL)
                    .color(theme::TEXT_SECONDARY),
            )
            .default_open(false)
            .show(ui, |ui| {
                for tag in *tags {
                    let label = tag.title();
                    let kind = tag.to_kind();
                    let color = kind.header_color();
                    let btn = egui::Button::new(egui::RichText::new(label).size(theme::FONT_SMALL))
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
        // FIX 3 (palette iteration): The context menu previously duplicated
        // the entire palette_entries iteration from palette_ui.  Both sites
        // now share the same NodeKind::palette_entries() data, but the
        // remaining iteration cannot be further deduplicated without losing
        // the different UI widgets (CollapsingHeader vs menu_button).
        // The shared helper `show_node_menu` was considered but the two call
        // sites need fundamentally different egui containers, so we leave
        // the iteration thin and let palette_entries() be the single source.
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
            // FIX 8 (screen-to-canvas): Extract the repeated screen-to-canvas
            // coordinate transform into a shared helper.
            let cursor_canvas = canvas_resp
                .hover_pos()
                .unwrap_or(origin + egui::vec2(200.0, 150.0));
            let pos = screen_to_canvas(cursor_canvas, origin, self.pan);
            self.graph.add_node(kind, pos);
            self.sync_source_from_graph();
        }

        // ── Collect mutations (avoid borrow conflicts) ─────────────────────
        let mut deltas: Vec<(usize, egui::Vec2)> = Vec::new();
        let mut to_delete: Option<usize> = None;
        let mut start_wire: Option<PendingWire> = None;
        let mut complete_wire_on: Option<(usize, usize)> = None; // (node_id, pin_idx)
        let mut remove_wire: Option<(usize, usize)> = None; // (from_node, from_pin)
        let mut open_param_edit: Option<(usize, usize, String)> = None;

        // ── Draw connections ───────────────────────────────────────────────
        // FIX 1: Use `graph.find_node()` instead of the repeated inline
        // `self.graph.nodes.iter().find(|n| n.id == ...)` pattern.
        for conn in &self.graph.connections {
            let from_node = self.graph.find_node(conn.from_node);
            let to_node = self.graph.find_node(conn.to_node);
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

            // FIX 9: Use HEADER_HEIGHT constant instead of magic 28.0.
            // Node drag (header area).
            let header_rect = egui::Rect::from_min_size(
                screen_rect.min,
                egui::vec2(screen_rect.width(), HEADER_HEIGHT),
            );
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
                let pin_resp = draw_pin(
                    ui,
                    &painter,
                    pin_pos,
                    pin_def,
                    node_id_base.with("ip").with(i),
                    PinSide::Input,
                );

                // Complete a pending wire by clicking or releasing drag on input pin.
                if (pin_resp.clicked()
                    || pin_resp.hovered() && ui.input(|i| i.pointer.any_released()))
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
                let pin_resp = draw_pin(
                    ui,
                    &painter,
                    pin_pos,
                    pin_def,
                    node_id_base.with("op").with(i),
                    PinSide::Output,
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
                if (pin_resp.clicked()
                    || pin_resp.hovered() && ui.input(|i| i.pointer.any_released()))
                    && self.pending_wire.as_ref().is_some_and(|pw| pw.is_input)
                {
                    complete_wire_on = Some((node.id, i));
                }
            }

            // ── Editable literal params ─────────────────────────────────────
            // FIX 9: Use layout constants instead of magic numbers.
            let param_count = node.kind.param_count();
            if param_count > 0 {
                let params_y = screen_rect.top()
                    + HEADER_HEIGHT
                    + inputs.len().max(outputs.len()) as f32 * PIN_ROW_HEIGHT
                    + 4.0;
                for pi in 0..param_count {
                    let label = node.kind.param_label(pi);
                    let value = node.params.get(pi).map(|s| s.as_str()).unwrap_or("");
                    let param_rect = egui::Rect::from_min_size(
                        egui::pos2(
                            screen_rect.left() + 8.0,
                            params_y + pi as f32 * PARAM_ROW_HEIGHT,
                        ),
                        egui::vec2(screen_rect.width() - 16.0, PIN_ROW_HEIGHT),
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
                        format!(
                            "{}: {}",
                            label,
                            if value.is_empty() { "\u{2014}" } else { value }
                        ),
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

        // FIX 1: Use `find_node_mut` instead of inline iterator search.
        for (id, delta) in deltas {
            if let Some(n) = self.graph.find_node_mut(id) {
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
                    // Wire started from input, completed on output -> reverse direction.
                    Connection {
                        from_node: node_id,
                        from_pin: pin_idx,
                        to_node: pw.from_node,
                        to_pin: pw.from_pin,
                    }
                } else {
                    // Wire started from output, completed on input -> normal direction.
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
            let mut popup_commit: Option<(usize, usize, String)> = None;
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
                        // FIX 4: Both Enter-key and OK-button commit paths
                        // now call `EditingParam::commit()`.
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            popup_commit = self.editing_param.commit();
                        }
                    });
                    if ui.button("OK").clicked() {
                        popup_commit = self.editing_param.commit();
                    }
                });
            if !open {
                self.editing_param.open = false;
            }
            // Apply the committed param from the popup.
            // FIX 1: Use `ScriptNode::set_param` instead of the free function.
            if let Some((node_id, param_idx, val)) = popup_commit {
                if let Some(node) = self.graph.find_node_mut(node_id) {
                    node.set_param(param_idx, val);
                }
                self.sync_source_from_graph();
            }
        }
    }
}

// ── File-tab / view-mode chips ───────────────────────────────────────────────

/// Render a file-tab chip (active or inactive) with a close button that
/// only becomes visible on hover. Returns `true` when the close button is
/// clicked.
fn tab_chip(ui: &mut egui::Ui, label: &str, active: bool, show_close: bool) -> bool {
    // Reserve a rect for the whole chip so we can paint a consistent
    // background regardless of child spacing.
    let font = egui::FontId::proportional(theme::FONT_SMALL);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), theme::TEXT_PRIMARY);
    let text_w = galley.size().x;
    let close_w = if show_close { 14.0 } else { 0.0 };
    let chip_w = text_w + 16.0 + close_w;
    let chip_h = 22.0;

    let (rect, resp) = ui.allocate_exact_size(egui::vec2(chip_w, chip_h), egui::Sense::click());

    // Background fill: accent when active, hover-tinted when hovered.
    let fill = if active {
        theme::BG_CARD.linear_multiply(1.25)
    } else if resp.hovered() {
        theme::BG_HOVER
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, theme::CORNER_ROUNDING, fill);
    // Thin underline for the active tab, keyed to the accent color.
    if active {
        let y = rect.bottom() - 1.5;
        ui.painter().line_segment(
            [
                egui::pos2(rect.left() + 4.0, y),
                egui::pos2(rect.right() - 4.0, y),
            ],
            egui::Stroke::new(2.0, theme::ACCENT),
        );
    }

    // Tab label text.
    let text_color = if active {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };
    let text_x = rect.left() + 8.0;
    ui.painter().text(
        egui::pos2(text_x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        text_color,
    );

    // Close "✕" only rendered on hover.
    let mut close_clicked = false;
    if show_close && resp.hovered() {
        let close_center = egui::pos2(rect.right() - 10.0, rect.center().y);
        let close_rect = egui::Rect::from_center_size(close_center, egui::vec2(14.0, 14.0));
        let close_id = ui.id().with("tab_close").with(label);
        let close_resp = ui.interact(close_rect, close_id, egui::Sense::click());
        let close_fill = if close_resp.hovered() {
            theme::STATUS_ERROR.linear_multiply(0.6)
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter()
            .rect_filled(close_rect, theme::CORNER_ROUNDING, close_fill);
        ui.painter().text(
            close_center,
            egui::Align2::CENTER_CENTER,
            "\u{2715}",
            egui::FontId::proportional(theme::FONT_CAPTION),
            theme::TEXT_PRIMARY,
        );
        if close_resp.clicked() {
            close_clicked = true;
        }
    }

    close_clicked
}

/// Render a labelled toolbar action button with a tooltip showing its shortcut.
/// Returns `true` when clicked.
fn action_button(
    ui: &mut egui::Ui,
    label: &str,
    width: f32,
    tooltip: &str,
    shortcut: &str,
) -> bool {
    let btn = egui::Button::new(label)
        .corner_radius(theme::CORNER_ROUNDING)
        .min_size(egui::vec2(width, 24.0));
    tooltip_with_shortcut(ui.add(btn), tooltip, shortcut).clicked()
}

/// Small toggle chip used for the Code / Graph view-mode row. Matches the
/// file-tab rounded-corner styling so the strip reads as one coherent row.
fn view_mode_chip(ui: &mut egui::Ui, label: &str, active: bool) -> bool {
    let fill = if active {
        theme::ACCENT
    } else {
        egui::Color32::TRANSPARENT
    };
    let text_color = if active {
        egui::Color32::WHITE
    } else {
        theme::TEXT_SECONDARY
    };
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .color(text_color)
            .size(theme::FONT_SMALL),
    )
    .fill(fill)
    .corner_radius(theme::CORNER_ROUNDING)
    .min_size(egui::vec2(56.0, 22.0));
    ui.add(btn).clicked()
}

// ── Canvas drawing helpers ────────────────────────────────────────────────────

// FIX 8 (screen-to-canvas transform): The calculation
// `pos2(screen.x - origin.x - pan.x, screen.y - origin.y - pan.y)` appeared
// in two places (context-menu add, palette add).  Extracted to a helper.

/// Convert a screen-space position to canvas-space coordinates.
fn screen_to_canvas(screen: egui::Pos2, origin: egui::Pos2, pan: egui::Vec2) -> egui::Pos2 {
    egui::pos2(screen.x - origin.x - pan.x, screen.y - origin.y - pan.y)
}

/// Which side of a node a pin sits on (determines label alignment).
#[derive(Clone, Copy, PartialEq)]
enum PinSide {
    Input,
    Output,
}

/// Draw a single node pin (circle + label) and return the interaction response.
///
/// This eliminates the near-identical rendering code that was duplicated
/// between the input-pin and output-pin loops.
fn draw_pin(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    pin_pos: egui::Pos2,
    pin_def: &crate::script_graph::nodes::PinDef,
    id: egui::Id,
    side: PinSide,
) -> egui::Response {
    let pin_rect = egui::Rect::from_center_size(pin_pos, egui::vec2(24.0, 24.0));
    let pin_color = pin_def.pin_type.color();

    let pin_resp = ui.interact(pin_rect, id, egui::Sense::click_and_drag());
    let hovered = pin_resp.hovered() || pin_resp.dragged();
    let radius = if hovered { 7.0 } else { 5.0 };

    painter.circle_filled(pin_pos, radius, pin_color);
    painter.circle_stroke(
        pin_pos,
        radius,
        egui::Stroke::new(
            if hovered { 2.0 } else { 1.0 },
            if hovered {
                egui::Color32::WHITE
            } else {
                egui::Color32::from_gray(180)
            },
        ),
    );

    let (label_pos, align) = match side {
        PinSide::Input => (
            egui::pos2(pin_pos.x + 10.0, pin_pos.y),
            egui::Align2::LEFT_CENTER,
        ),
        PinSide::Output => (
            egui::pos2(pin_pos.x - 10.0, pin_pos.y),
            egui::Align2::RIGHT_CENTER,
        ),
    };
    painter.text(
        label_pos,
        align,
        pin_def.label,
        egui::FontId::proportional(9.5),
        theme::TEXT_SECONDARY,
    );

    pin_resp
}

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
    // S-curve using a 4-point polyline: out -> curve -> in.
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

// ── Misc helpers ──────────────────────────────────────────────────────────────

/// Extract the file name component of `path` as an owned string, falling back
/// to "file" when it's missing (e.g. a root path).
fn file_label(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into())
}

/// Outcome of `brace_balance` — one of `Ok(())`, an early `}`, or unclosed `{`s.
enum BraceError {
    /// Encountered `}` with no matching `{` open.
    UnmatchedClose,
    /// Reached end of input with this many `{` still open.
    Unclosed(i32),
}

/// Verify `{` / `}` balance — the editor's stand-in for a real Rhai compile.
fn brace_balance(source: &str) -> Result<(), BraceError> {
    let mut depth: i32 = 0;
    for ch in source.chars() {
        match ch {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => continue,
        }
        if depth < 0 {
            return Err(BraceError::UnmatchedClose);
        }
    }
    if depth == 0 {
        Ok(())
    } else {
        Err(BraceError::Unclosed(depth))
    }
}
