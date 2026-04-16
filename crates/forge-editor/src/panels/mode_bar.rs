//! Mode bar — vertical icon strip on the left edge (UE5-style).

use crate::editor_mode::EditorMode;
use crate::theme;
use crate::widgets::ui::tooltip_with_shortcut;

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
        // Room for an icon on top and a small caption label underneath.
        let button_height = 48.0;
        let button_size = egui::vec2(button_width, button_height);

        ui.vertical_centered(|ui| {
            ui.add_space(12.0);
            // Tighter vertical rhythm between mode buttons.
            ui.spacing_mut().item_spacing.y = 4.0;

            for mode in EditorMode::ALL {
                let is_active = self.active_mode == *mode;
                let resp = draw_mode_button(ui, *mode, is_active, button_size);
                let resp = tooltip_with_shortcut(resp, mode.label(), shortcut_for(*mode));
                if resp.clicked() && !is_active {
                    self.active_mode = *mode;
                    changed = true;
                }
            }
        });

        changed
    }
}

/// Draw a single mode-bar button: filled background when active, icon label
/// on top (primary color), secondary caption underneath in [`FONT_CAPTION`].
fn draw_mode_button(
    ui: &mut egui::Ui,
    mode: EditorMode,
    active: bool,
    size: egui::Vec2,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());

    // Background: accent when active, hover fill otherwise.
    let fill = if active {
        theme::ACCENT
    } else if resp.hovered() {
        theme::BG_HOVER
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter()
        .rect_filled(rect, theme::CORNER_ROUNDING, fill);

    // Icon (top) & caption (bottom) colors.
    let (icon_color, caption_color) = if active {
        (theme::TEXT_PRIMARY, theme::TEXT_PRIMARY)
    } else {
        (theme::TEXT_PRIMARY, theme::TEXT_SECONDARY)
    };

    // Icon label (larger, on top).
    let icon_y = rect.top() + rect.height() * 0.30;
    ui.painter().text(
        egui::pos2(rect.center().x, icon_y),
        egui::Align2::CENTER_CENTER,
        mode.icon_label(),
        egui::FontId::proportional(theme::FONT_SUBHEADING),
        icon_color,
    );

    // Caption label (smaller, below the icon) — FONT_CAPTION / TEXT_SECONDARY.
    let caption_y = rect.bottom() - rect.height() * 0.28;
    ui.painter().text(
        egui::pos2(rect.center().x, caption_y),
        egui::Align2::CENTER_CENTER,
        mode.label(),
        egui::FontId::proportional(theme::FONT_CAPTION),
        caption_color,
    );

    resp
}

/// Keyboard shortcut hint shown in the mode button's tooltip.
fn shortcut_for(mode: EditorMode) -> &'static str {
    match mode {
        EditorMode::Select => "Q",
        EditorMode::Landscape => "2",
        EditorMode::Place => "3",
        EditorMode::Settings => "",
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
