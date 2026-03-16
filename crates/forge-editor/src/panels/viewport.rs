//! Viewport panel — displays the 3D scene render via offscreen texture.

use crate::play_mode::PlayMode;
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
    /// Whether play mode is currently paused.
    pub is_paused: bool,
    /// Last known FPS for display.
    pub display_fps: f64,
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
            is_paused: false,
            display_fps: 0.0,
        }
    }
}

impl ViewportPanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sync_play_state(&mut self, mode: PlayMode) {
        self.is_playing = mode != PlayMode::Editing;
        self.is_paused = mode == PlayMode::Paused;
    }

    /// Render the viewport panel into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        // Toolbar
        ui.horizontal_wrapped(|ui| {
            // Compact tool buttons with blue highlight
            let w_selected = self.gizmo_mode == GizmoMode::Translate;
            let e_selected = self.gizmo_mode == GizmoMode::Rotate;
            let r_selected = self.gizmo_mode == GizmoMode::Scale;

            if ui
                .selectable_label(w_selected, "[W]")
                .on_hover_text("Translate (W)")
                .clicked()
            {
                self.gizmo_mode = GizmoMode::Translate;
            }
            if ui
                .selectable_label(e_selected, "[E]")
                .on_hover_text("Rotate (E)")
                .clicked()
            {
                self.gizmo_mode = GizmoMode::Rotate;
            }
            if ui
                .selectable_label(r_selected, "[R]")
                .on_hover_text("Scale (R)")
                .clicked()
            {
                self.gizmo_mode = GizmoMode::Scale;
            }

            ui.separator();
            ui.toggle_value(&mut self.show_gizmos, "Gizmos");
            ui.toggle_value(&mut self.show_grid, "Grid");

            ui.separator();

            // Play/Stop/Pause buttons
            if self.is_playing {
                // Stop button
                if ui.button("[] Stop").clicked() {
                    self.play_requested = Some(false);
                }
                let pause_label = if self.is_paused {
                    ">> Resume"
                } else {
                    "|| Pause"
                };
                if ui.button(pause_label).clicked() {
                    self.pause_requested = true;
                }
            } else {
                // Play button with green tint
                let play_btn =
                    egui::Button::new("> Play").fill(egui::Color32::from_rgb(30, 80, 30));
                if ui.add(play_btn).clicked() {
                    self.play_requested = Some(true);
                }
            }
        });

        ui.separator();

        let available = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(available, egui::Sense::click_and_drag());

        self.is_hovered = response.hovered();
        self.viewport_rect = Some(rect);

        let pointer_is_busy = ui.input(|i| i.pointer.any_down());
        if response.hovered() && !pointer_is_busy && !ui.ctx().wants_keyboard_input() {
            ui.input(|i| {
                if i.key_pressed(egui::Key::W) {
                    self.gizmo_mode = GizmoMode::Translate;
                }
                if i.key_pressed(egui::Key::E) {
                    self.gizmo_mode = GizmoMode::Rotate;
                }
                if i.key_pressed(egui::Key::R) {
                    self.gizmo_mode = GizmoMode::Scale;
                }
                if i.key_pressed(egui::Key::G) {
                    self.show_grid = !self.show_grid;
                }
            });
        }

        // If we have an offscreen texture, display it; otherwise draw a placeholder.
        if let Some(tex_id) = self.texture_id {
            ui.painter().image(
                tex_id,
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else {
            ui.painter()
                .rect_filled(rect, 0.0, egui::Color32::from_rgb(30, 30, 30));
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

        // FPS overlay in top-right corner
        if rect.width() > 100.0 {
            let fps_text = format!("{:.0} FPS", self.display_fps);
            let fps_pos = rect.right_top() + egui::vec2(-8.0, 8.0);
            ui.painter().text(
                fps_pos,
                egui::Align2::RIGHT_TOP,
                &fps_text,
                egui::FontId::proportional(12.0),
                egui::Color32::from_rgb(155, 155, 167),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ViewportPanel;
    use crate::play_mode::PlayMode;

    #[test]
    fn sync_play_state_updates_play_and_pause_flags() {
        let mut panel = ViewportPanel::new();

        panel.sync_play_state(PlayMode::Editing);
        assert!(!panel.is_playing);
        assert!(!panel.is_paused);

        panel.sync_play_state(PlayMode::Playing);
        assert!(panel.is_playing);
        assert!(!panel.is_paused);

        panel.sync_play_state(PlayMode::Paused);
        assert!(panel.is_playing);
        assert!(panel.is_paused);
    }
}
