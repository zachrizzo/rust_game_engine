//! Mode bar — vertical icon strip on the left edge (UE5-style).

use crate::editor_mode::EditorMode;
use crate::theme;

/// Vertical mode-switching bar rendered on the left edge of the editor.
pub struct ModeBarPanel {
    /// The currently active editor mode.
    pub active_mode: EditorMode,
}

impl Default for ModeBarPanel {
    fn default() -> Self {
        Self {
            active_mode: EditorMode::Select,
        }
    }
}

impl ModeBarPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the mode bar into the given egui area.
    ///
    /// Returns `true` if the active mode changed this frame.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;

        let button_width = theme::MODE_BAR_WIDTH - 12.0;
        let button_height = 36.0;

        ui.vertical_centered(|ui| {
            ui.add_space(12.0);

            for mode in EditorMode::ALL {
                let is_active = self.active_mode == *mode;

                let (bg, text_color) = if is_active {
                    (theme::ACCENT, theme::TEXT_PRIMARY)
                } else {
                    (egui::Color32::TRANSPARENT, theme::TEXT_SECONDARY)
                };

                let button = egui::Button::new(
                    egui::RichText::new(mode.label())
                        .size(11.0)
                        .color(text_color),
                )
                .fill(bg)
                .corner_radius(theme::CORNER_RADIUS)
                .min_size(egui::vec2(button_width, button_height));

                let response = ui.add(button).on_hover_text(mode.tooltip());

                if response.clicked() && !is_active {
                    self.active_mode = *mode;
                    changed = true;
                }

                ui.add_space(4.0);
            }
        });

        changed
    }
}

#[cfg(test)]
mod tests {
    use super::ModeBarPanel;
    use crate::editor_mode::EditorMode;

    #[test]
    fn default_mode_is_select() {
        let panel = ModeBarPanel::new();
        assert_eq!(panel.active_mode, EditorMode::Select);
    }
}
