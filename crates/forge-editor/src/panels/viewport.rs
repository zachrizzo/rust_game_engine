//! Viewport panel — displays the 3D scene render.

/// State for the viewport panel.
pub struct ViewportPanel {
    /// Whether gizmos are enabled.
    pub show_gizmos: bool,
    /// Whether the grid is visible.
    pub show_grid: bool,
}

impl Default for ViewportPanel {
    fn default() -> Self {
        Self {
            show_gizmos: true,
            show_grid: true,
        }
    }
}

impl ViewportPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the viewport panel into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.label("Viewport");
        ui.separator();
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.show_gizmos, "Gizmos");
            ui.checkbox(&mut self.show_grid, "Grid");
        });
        // The actual 3D rendering is handled by the renderer and composited here.
        let available = ui.available_size();
        let (rect, _response) =
            ui.allocate_exact_size(available, egui::Sense::click_and_drag());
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
}
