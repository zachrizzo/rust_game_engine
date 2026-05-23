//! Viewport panel — displays the 3D scene render via offscreen texture.

use crate::play_mode::PlayMode;
use crate::theme;
use crate::widgets::ui::tooltip_with_shortcut;
use forge_renderer::GizmoMode;

fn toolbar_button(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let mut button = egui::Button::new(label)
        .min_size(egui::vec2(74.0, 24.0))
        .corner_radius(theme::CORNER_ROUNDING);
    if selected {
        button = button.fill(theme::ACCENT);
    }
    ui.add(button)
}

/// Build a colored play/stop button — Play (green) or Stop (red).
fn play_state_button(label: &str, fill: egui::Color32) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(label)
            .color(egui::Color32::WHITE)
            .strong(),
    )
    .fill(fill)
    .corner_radius(theme::CORNER_ROUNDING)
    .min_size(egui::vec2(64.0, 24.0))
}

/// Draw a centered text label on the painter at `pos` with the given font size and color.
fn painter_text(
    painter: &egui::Painter,
    pos: egui::Pos2,
    text: &str,
    size: f32,
    color: egui::Color32,
    align: egui::Align2,
) {
    painter.text(pos, align, text, egui::FontId::proportional(size), color);
}

/// State for the viewport panel.
pub struct ViewportPanel {
    /// Whether gizmos are enabled.
    pub show_gizmos: bool,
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
    /// Whether the play-mode crosshair should be shown.
    pub show_crosshair: bool,
    /// Last known FPS for display.
    pub display_fps: f64,
}

impl Default for ViewportPanel {
    fn default() -> Self {
        Self {
            show_gizmos: true,
            gizmo_mode: GizmoMode::Translate,
            is_hovered: false,
            viewport_rect: None,
            texture_id: None,
            play_requested: None,
            pause_requested: false,
            is_playing: false,
            is_paused: false,
            show_crosshair: true,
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
        self.toolbar_ui(ui);
        ui.separator();

        let available = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(available, egui::Sense::click_and_drag());

        self.is_hovered = response.hovered();
        self.viewport_rect = Some(rect);

        self.handle_gizmo_shortcuts(ui, &response);
        self.draw_viewport_image(ui, rect);
        self.draw_overlays(ui, rect);
    }

    /// Top toolbar: gizmo mode buttons, perspective label, play/pause/stop controls.
    fn toolbar_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Tools").color(theme::TEXT_SECONDARY));

            for (mode, label, key) in [
                (GizmoMode::Translate, "Translate", "W"),
                (GizmoMode::Rotate, "Rotate", "E"),
                (GizmoMode::Scale, "Scale", "R"),
            ] {
                let selected = self.gizmo_mode == mode;
                if tooltip_with_shortcut(toolbar_button(ui, label, selected), label, key).clicked()
                {
                    self.gizmo_mode = mode;
                }
            }

            ui.separator();
            if tooltip_with_shortcut(
                toolbar_button(ui, "Gizmos", self.show_gizmos),
                "Toggle gizmo handles",
                "",
            )
            .clicked()
            {
                self.show_gizmos = !self.show_gizmos;
            }

            ui.separator();
            ui.label(egui::RichText::new("Perspective").weak());
            ui.separator();
            let mode_label = if self.is_playing {
                "Simulation"
            } else {
                "Editor Preview"
            };
            ui.label(egui::RichText::new(mode_label).weak());

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.play_controls_ui(ui)
            });
        });
    }

    /// Right-aligned Play/Stop/Pause buttons.
    fn play_controls_ui(&mut self, ui: &mut egui::Ui) {
        if self.is_playing {
            let stop = play_state_button("Stop", theme::STATUS_ERROR);
            if tooltip_with_shortcut(ui.add(stop), "Stop Play mode", "Shift+F5").clicked() {
                self.play_requested = Some(false);
            }

            let (pause_label, pause_tip) = if self.is_paused {
                ("Resume", "Resume simulation")
            } else {
                ("Pause", "Pause simulation")
            };
            let pause = egui::Button::new(pause_label)
                .corner_radius(theme::CORNER_ROUNDING)
                .min_size(egui::vec2(64.0, 24.0));
            if tooltip_with_shortcut(ui.add(pause), pause_tip, "F6").clicked() {
                self.pause_requested = true;
            }
        } else {
            // Bold accent Play button — white-on-green.
            let play = play_state_button("Play", theme::STATUS_SUCCESS);
            if tooltip_with_shortcut(ui.add(play), "Start Play mode", "F5").clicked() {
                self.play_requested = Some(true);
            }
        }
    }

    /// Apply W/E/R hotkeys to switch gizmo mode when viewport is hovered.
    fn handle_gizmo_shortcuts(&mut self, ui: &mut egui::Ui, response: &egui::Response) {
        let pointer_is_busy = ui.input(|i| i.pointer.any_down());
        if !response.hovered() || pointer_is_busy || ui.ctx().wants_keyboard_input() {
            return;
        }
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
        });
    }

    /// Draw the offscreen render target — or a placeholder if not yet available.
    fn draw_viewport_image(&self, ui: &mut egui::Ui, rect: egui::Rect) {
        if let Some(tex_id) = self.texture_id {
            ui.painter().image(
                tex_id,
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            return;
        }

        // Empty-state style placeholder — icon on top, primary message,
        // small hint underneath. Matches the look of `widgets::ui::empty_state`
        // but rendered via `Painter` because this path only has a rect.
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, theme::VIEWPORT_PLACEHOLDER_BG);

        let center = rect.center();
        painter_text(
            painter,
            egui::pos2(center.x, center.y - 28.0),
            "\u{1F39E}", // film-frames emoji as the viewport icon
            32.0,
            theme::TEXT_DISABLED,
            egui::Align2::CENTER_CENTER,
        );
        painter_text(
            painter,
            egui::pos2(center.x, center.y + 4.0),
            "Waiting for renderer",
            theme::FONT_BODY,
            theme::TEXT_SECONDARY,
            egui::Align2::CENTER_CENTER,
        );
        painter_text(
            painter,
            egui::pos2(center.x, center.y + 24.0),
            "Viewport preview will appear here",
            theme::FONT_CAPTION,
            theme::TEXT_DISABLED,
            egui::Align2::CENTER_CENTER,
        );
    }

    /// Draw play-mode border, crosshair, FPS counter, and controls hint.
    fn draw_overlays(&self, ui: &mut egui::Ui, rect: egui::Rect) {
        let painter = ui.painter();

        // Tint viewport border green when in play mode.
        if self.is_playing {
            painter.rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(3.0, theme::VIEWPORT_PLAY_BORDER),
                egui::StrokeKind::Outside,
            );
        }

        if self.is_playing && self.show_crosshair {
            let center = rect.center();
            let stroke = egui::Stroke::new(2.0, egui::Color32::WHITE);
            painter.line_segment(
                [
                    center + egui::vec2(-8.0, 0.0),
                    center + egui::vec2(8.0, 0.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    center + egui::vec2(0.0, -8.0),
                    center + egui::vec2(0.0, 8.0),
                ],
                stroke,
            );
        }

        // FPS overlay in top-right corner.
        if rect.width() > 100.0 {
            painter_text(
                painter,
                rect.right_top() + egui::vec2(-8.0, 8.0),
                &format!("{:.0} FPS", self.display_fps),
                theme::FONT_CAPTION,
                theme::VIEWPORT_HINT_TEXT,
                egui::Align2::RIGHT_TOP,
            );
        }

        // Controls hint overlay in bottom-left.
        if rect.width() > 240.0 && rect.height() > 120.0 {
            painter_text(
                painter,
                rect.left_bottom() + egui::vec2(10.0, -10.0),
                "RMB Look  |  WASD Move  |  F Focus",
                theme::FONT_CAPTION,
                theme::VIEWPORT_HINT_TEXT,
                egui::Align2::LEFT_BOTTOM,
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
