//! Bottom status bar panel (UE5-style).
//!
//! A single-row informational strip at the very bottom of the editor window
//! showing the current editor/play mode, FPS, entity count, selection, and
//! scene name.

use crate::editor_mode::EditorMode;
use crate::play_mode::PlayMode;
use crate::theme;

/// Create a `RichText` with the standard status-bar font size and color.
fn bar_text(text: impl Into<String>, color: egui::Color32) -> egui::RichText {
    theme::body_text(text, color)
}

/// Render the status bar into the given `Ui` region.
///
/// This is a stateless function -- all data is passed in from the caller each
/// frame.
pub fn status_bar_ui(
    ui: &mut egui::Ui,
    mode: EditorMode,
    play_mode: PlayMode,
    fps: f64,
    frame_time_ms: f64,
    entity_count: usize,
    selected_name: Option<&str>,
    scene_name: Option<&str>,
) {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;

        // ---- 1. Mode indicator: colored dot + label ----
        let (dot_color, mode_label) = match play_mode {
            PlayMode::Editing => (theme::STATUS_SUCCESS, mode.label()),
            PlayMode::Playing => (theme::STATUS_INFO, "Playing"),
            PlayMode::Paused => (theme::STATUS_WARNING, "Paused"),
        };

        ui.label(egui::RichText::new("\u{25CF}").size(10.0).color(dot_color));
        ui.label(bar_text(mode_label, theme::TEXT_PRIMARY));

        // ---- 2. Separator ----
        ui.separator();

        // ---- 3. FPS (color-coded) + frame time ----
        ui.label(bar_text(format!("{:.0} FPS", fps), theme::fps_color(fps)));
        ui.label(bar_text(format!("({:.1}ms)", frame_time_ms), theme::TEXT_SECONDARY));

        // ---- 4. Separator ----
        ui.separator();

        // ---- 5. Entity count ----
        ui.label(bar_text(format!("{} entities", entity_count), theme::TEXT_SECONDARY));

        // ---- 6. Selection (if any) ----
        if let Some(name) = selected_name {
            ui.separator();
            ui.label(bar_text(name, theme::TEXT_PRIMARY));
        }

        // ---- 7. Scene name (right-aligned) ----
        if let Some(scene) = scene_name {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(bar_text(scene, theme::TEXT_SECONDARY));
            });
        }
    });
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify the function signature compiles and the module is importable.
    /// (Actual UI rendering requires an egui context, which is not available
    /// in a pure unit-test.)
    #[test]
    fn status_bar_ui_is_callable() {
        // Type-check: ensure the function pointer matches expected signature.
        let _fn_ptr: fn(
            &mut egui::Ui,
            EditorMode,
            PlayMode,
            f64,
            f64,
            usize,
            Option<&str>,
            Option<&str>,
        ) = status_bar_ui;
    }
}
