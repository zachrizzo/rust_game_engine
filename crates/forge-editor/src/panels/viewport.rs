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
    /// Whether the play-mode crosshair should be shown.
    pub show_crosshair: bool,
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
        ui.horizontal(|ui| {
            let w_selected = self.gizmo_mode == GizmoMode::Translate;
            let e_selected = self.gizmo_mode == GizmoMode::Rotate;
            let r_selected = self.gizmo_mode == GizmoMode::Scale;

            ui.label(egui::RichText::new("Tools").color(theme::TEXT_SECONDARY));
            if tooltip_with_shortcut(
                toolbar_button(ui, "Translate", w_selected),
                "Translate",
                "W",
            )
            .clicked()
            {
                self.gizmo_mode = GizmoMode::Translate;
            }
            if tooltip_with_shortcut(
                toolbar_button(ui, "Rotate", e_selected),
                "Rotate",
                "E",
            )
            .clicked()
            {
                self.gizmo_mode = GizmoMode::Rotate;
            }
            if tooltip_with_shortcut(
                toolbar_button(ui, "Scale", r_selected),
                "Scale",
                "R",
            )
            .clicked()
            {
                self.gizmo_mode = GizmoMode::Scale;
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
            if tooltip_with_shortcut(
                toolbar_button(ui, "Grid", self.show_grid),
                "Toggle ground grid",
                "G",
            )
            .clicked()
            {
                self.show_grid = !self.show_grid;
            }

            ui.separator();
            ui.label(egui::RichText::new("Perspective").weak());
            ui.separator();
            ui.label(
                egui::RichText::new(if self.is_playing {
                    "Simulation"
                } else {
                    "Editor Preview"
                })
                .weak(),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.is_playing {
                    let stop_btn = egui::Button::new(
                        egui::RichText::new("Stop")
                            .color(egui::Color32::WHITE)
                            .strong(),
                    )
                    .fill(theme::STATUS_ERROR)
                    .corner_radius(theme::CORNER_ROUNDING)
                    .min_size(egui::vec2(64.0, 24.0));
                    if tooltip_with_shortcut(ui.add(stop_btn), "Stop Play mode", "Shift+F5")
                        .clicked()
                    {
                        self.play_requested = Some(false);
                    }
                    let pause_label = if self.is_paused { "Resume" } else { "Pause" };
                    let pause_btn = egui::Button::new(pause_label)
                        .corner_radius(theme::CORNER_ROUNDING)
                        .min_size(egui::vec2(64.0, 24.0));
                    if tooltip_with_shortcut(
                        ui.add(pause_btn),
                        if self.is_paused { "Resume simulation" } else { "Pause simulation" },
                        "F6",
                    )
                    .clicked()
                    {
                        self.pause_requested = true;
                    }
                } else {
                    // Bold accent Play button — white-on-green.
                    let play_btn = egui::Button::new(
                        egui::RichText::new("Play")
                            .color(egui::Color32::WHITE)
                            .strong(),
                    )
                    .fill(theme::STATUS_SUCCESS)
                    .corner_radius(theme::CORNER_ROUNDING)
                    .min_size(egui::vec2(64.0, 24.0));
                    if tooltip_with_shortcut(ui.add(play_btn), "Start Play mode", "F5").clicked() {
                        self.play_requested = Some(true);
                    }
                }
            });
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

        // If we have an offscreen texture, display it; otherwise draw an
        // empty-state placeholder.
        if let Some(tex_id) = self.texture_id {
            ui.painter().image(
                tex_id,
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else {
            // Empty-state style placeholder — icon on top, primary message,
            // small hint underneath. Matches the look of `widgets::ui::empty_state`
            // but rendered via `Painter` because this path only has a rect.
            ui.painter()
                .rect_filled(rect, 0.0, theme::VIEWPORT_PLACEHOLDER_BG);

            let center = rect.center();
            let icon_pos = egui::pos2(center.x, center.y - 28.0);
            ui.painter().text(
                icon_pos,
                egui::Align2::CENTER_CENTER,
                "\u{1F39E}", // film-frames emoji as the viewport icon
                egui::FontId::proportional(32.0),
                theme::TEXT_DISABLED,
            );
            ui.painter().text(
                egui::pos2(center.x, center.y + 4.0),
                egui::Align2::CENTER_CENTER,
                "Waiting for renderer",
                egui::FontId::proportional(theme::FONT_BODY),
                theme::TEXT_SECONDARY,
            );
            ui.painter().text(
                egui::pos2(center.x, center.y + 24.0),
                egui::Align2::CENTER_CENTER,
                "Viewport preview will appear here",
                egui::FontId::proportional(theme::FONT_CAPTION),
                theme::TEXT_DISABLED,
            );
        }

        // Tint viewport border green when in play mode.
        if self.is_playing {
            ui.painter().rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(3.0, theme::VIEWPORT_PLAY_BORDER),
                egui::StrokeKind::Outside,
            );
        }

        if self.is_playing && self.show_crosshair {
            let center = rect.center();
            let stroke = egui::Stroke::new(2.0, egui::Color32::WHITE);
            ui.painter().line_segment(
                [
                    center + egui::vec2(-8.0, 0.0),
                    center + egui::vec2(8.0, 0.0),
                ],
                stroke,
            );
            ui.painter().line_segment(
                [
                    center + egui::vec2(0.0, -8.0),
                    center + egui::vec2(0.0, 8.0),
                ],
                stroke,
            );
        }

        // FPS overlay in top-right corner — FONT_CAPTION / VIEWPORT_HINT_TEXT.
        if rect.width() > 100.0 {
            let fps_text = format!("{:.0} FPS", self.display_fps);
            let fps_pos = rect.right_top() + egui::vec2(-8.0, 8.0);
            ui.painter().text(
                fps_pos,
                egui::Align2::RIGHT_TOP,
                &fps_text,
                egui::FontId::proportional(theme::FONT_CAPTION),
                theme::VIEWPORT_HINT_TEXT,
            );
        }

        // Controls hint overlay in bottom-left — VIEWPORT_HINT_TEXT / FONT_CAPTION.
        if rect.width() > 240.0 && rect.height() > 120.0 {
            ui.painter().text(
                rect.left_bottom() + egui::vec2(10.0, -10.0),
                egui::Align2::LEFT_BOTTOM,
                "RMB Look  |  WASD Move  |  F Focus",
                egui::FontId::proportional(theme::FONT_CAPTION),
                theme::VIEWPORT_HINT_TEXT,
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
