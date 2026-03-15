//! Viewport panel — displays the 3D scene render via offscreen texture.

use forge_renderer::GizmoMode;

/// State for the viewport panel.
pub struct ViewportPanel {
    /// Whether gizmos are enabled.
    pub show_gizmos: bool,
    /// Whether the grid is visible.
    pub show_grid: bool,
    /// Current gizmo mode.
    pub gizmo_mode: GizmoMode,
    /// Whether the mouse is hovering over the viewport.
    pub is_hovered: bool,
    /// The screen-space rect of the viewport (for camera input routing).
    pub viewport_rect: Option<egui::Rect>,
    /// Texture ID for the offscreen render target (registered via egui_wgpu).
    pub texture_id: Option<egui::TextureId>,
    /// Play/stop request: Some(true) = start, Some(false) = stop.
    pub play_requested: Option<bool>,
    /// Pause request flag.
    pub pause_requested: bool,
    /// Whether the editor is currently in play mode.
    pub is_playing: bool,
}

impl Default for ViewportPanel {
    fn default() -> Self {
        Self {
            show_gizmos: true,
            show_grid: true,
            gizmo_mode: GizmoMode::Translate,
            is_hovered: false,
            viewport_rect: None,
            texture_id: None,
            play_requested: None,
            pause_requested: false,
            is_playing: false,
        }
    }
}

impl ViewportPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the viewport panel into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        // Toolbar
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.gizmo_mode == GizmoMode::Translate, "Translate (W)")
                .clicked()
            {
                self.gizmo_mode = GizmoMode::Translate;
            }
            if ui
                .selectable_label(self.gizmo_mode == GizmoMode::Rotate, "Rotate (E)")
                .clicked()
            {
                self.gizmo_mode = GizmoMode::Rotate;
            }
            if ui
                .selectable_label(self.gizmo_mode == GizmoMode::Scale, "Scale (R)")
                .clicked()
            {
                self.gizmo_mode = GizmoMode::Scale;
            }
            ui.separator();
            ui.checkbox(&mut self.show_gizmos, "Gizmos");
            ui.checkbox(&mut self.show_grid, "Grid");

            ui.separator();
            if self.is_playing {
                if ui.button("Stop").clicked() {
                    self.play_requested = Some(false);
                }
                if ui.button("Pause").clicked() {
                    self.pause_requested = true;
                }
            } else if ui.button("Play").clicked() {
                self.play_requested = Some(true);
            }
        });

        ui.separator();

        let available = ui.available_size();
        let (rect, response) =
            ui.allocate_exact_size(available, egui::Sense::click_and_drag());

        self.is_hovered = response.hovered();
        self.viewport_rect = Some(rect);

        // If we have an offscreen texture, display it; otherwise draw a placeholder.
        if let Some(tex_id) = self.texture_id {
            ui.painter().image(
                tex_id,
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else {
            ui.painter().rect_filled(
                rect,
                0.0,
                egui::Color32::from_rgb(30, 30, 30),
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "3D Viewport",
                egui::FontId::proportional(18.0),
                egui::Color32::GRAY,
            );
        }

        // Tint viewport border green when in play mode.
        if self.is_playing {
            ui.painter().rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(3.0, egui::Color32::from_rgb(0, 200, 0)),
                egui::StrokeKind::Outside,
            );
        }
    }
}
