//! Mode bar — vertical icon strip on the left edge (UE5-style).

use crate::editor_mode::EditorMode;
use crate::panels::helpers::active_toggle_button;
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
        let min_size = egui::vec2(button_width, button_height);

        ui.vertical_centered(|ui| {
            ui.add_space(12.0);

            for mode in EditorMode::ALL {
                let is_active = self.active_mode == *mode;
                if active_toggle_button(ui, mode.label(), is_active, min_size, Some(mode.tooltip()))
                    && !is_active
                {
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
