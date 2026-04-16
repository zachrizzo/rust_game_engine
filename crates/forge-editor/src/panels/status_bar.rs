//! Bottom status bar panel (UE5-style).
//!
//! A single-row informational strip at the very bottom of the editor window
//! showing the current editor/play mode, FPS, entity count, selection, and
//! scene name. Height is fixed via [`theme::STATUS_BAR_HEIGHT`].

use crate::editor_mode::EditorMode;
use crate::play_mode::PlayMode;
use crate::theme;

/// Create a `RichText` with the standard status-bar font size and color.
fn bar_text(text: impl Into<String>, color: egui::Color32) -> egui::RichText {
    theme::body_text(text, color)
}

/// Create dimmed "hint" text used for secondary information.
fn hint_text(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text.into())
        .size(theme::FONT_CAPTION)
        .color(theme::TEXT_DISABLED)
}

/// Paint a small vertical 1px divider — the status-bar-friendly analogue of
/// [`crate::widgets::ui::divider`] (which is a full-width hline).
fn v_divider(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(1.0, theme::STATUS_BAR_HEIGHT * 0.55),
        egui::Sense::hover(),
    );
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        egui::Stroke::new(1.0, theme::BORDER_LIGHT),
    );
    ui.add_space(4.0);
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
        ui.spacing_mut().item_spacing.x = 4.0;

        // ---- 1. Mode indicator: colored dot + label ----
        let (dot_color, mode_label) = match play_mode {
            PlayMode::Editing => (theme::STATUS_SUCCESS, mode.label()),
            PlayMode::Playing => (theme::STATUS_INFO, "Playing"),
            PlayMode::Paused => (theme::STATUS_WARNING, "Paused"),
        };

        ui.label(egui::RichText::new("\u{25CF}").size(10.0).color(dot_color));
        ui.label(bar_text(mode_label, theme::TEXT_PRIMARY).strong());

        v_divider(ui);

        // ---- 2. FPS (color-coded) + frame time ----
        ui.label(bar_text(format!("{:.0} FPS", fps), theme::fps_color(fps)).strong());
        ui.label(hint_text(format!("{:.1} ms", frame_time_ms)));

        v_divider(ui);

        // ---- 3. Entity count ----
        ui.label(bar_text(format!("{}", entity_count), theme::TEXT_PRIMARY));
        ui.label(hint_text("entities"));

        // ---- 4. Selection (if any) ----
        if let Some(name) = selected_name {
            v_divider(ui);
            ui.label(hint_text("Selected:"));
            ui.label(bar_text(name, theme::TEXT_PRIMARY));
        }

        // ---- 5. Right-aligned: scene name + editor mode label ----
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Editor-mode label (e.g. "Select", "Move", etc.) on the far right.
            ui.label(bar_text(mode.label(), theme::TEXT_SECONDARY));

            if let Some(scene) = scene_name {
                v_divider(ui);
                ui.label(bar_text(scene, theme::TEXT_PRIMARY));
                ui.label(hint_text("Scene:"));
            }
        });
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
