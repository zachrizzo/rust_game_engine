//! Floating viewport toolbar overlay.
//!
//! Renders a translucent bar at the top of the 3D viewport containing
//! transform-tool selectors, play/pause/stop controls, and viewport toggles.

use crate::play_mode::PlayMode;
use crate::theme::{
    ACCENT, BG_TOOLBAR, BORDER, STATUS_ERROR, STATUS_SUCCESS,
    TEXT_PRIMARY, TEXT_SECONDARY, TOOLBAR_HEIGHT,
};
use crate::widgets::ui::{subcard_frame, tooltip_with_shortcut};
use forge_renderer::GizmoMode;

// ---------------------------------------------------------------------------
// ToolbarActions — returned from `ui()` so the caller knows what happened
// ---------------------------------------------------------------------------

/// Actions requested by the user via the viewport toolbar this frame.
pub struct ToolbarActions {
    /// `Some(true)` = play requested, `Some(false)` = stop requested.
    pub play_requested: Option<bool>,
    /// `true` if the pause/resume button was clicked.
    pub pause_requested: bool,
}

impl Default for ToolbarActions {
    fn default() -> Self {
        Self {
            play_requested: None,
            pause_requested: false,
        }
    }
}

// ---------------------------------------------------------------------------
// ViewportToolbar
// ---------------------------------------------------------------------------

/// Persistent state for the floating viewport toolbar.
pub struct ViewportToolbar {
    /// Current transform gizmo mode.
    pub gizmo_mode: GizmoMode,
    /// Whether gizmo handles are drawn.
    pub show_gizmos: bool,
    /// Whether the ground grid is visible.
    pub show_grid: bool,
    /// Whether snapping is enabled.
    pub snap_enabled: bool,
    /// Grid-snap increment (in world units).
    pub snap_grid_size: f32,
    /// `true` = local space, `false` = world space.
    pub local_space: bool,
}

impl Default for ViewportToolbar {
    fn default() -> Self {
        Self {
            gizmo_mode: GizmoMode::Translate,
            show_gizmos: true,
            show_grid: true,
            snap_enabled: false,
            snap_grid_size: 1.0,
            local_space: false,
        }
    }
}

impl ViewportToolbar {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the floating toolbar overlay at the top of the given viewport rect.
    ///
    /// Returns a [`ToolbarActions`] describing any play/pause requests made this
    /// frame.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        viewport_rect: egui::Rect,
        play_mode: PlayMode,
    ) -> ToolbarActions {
        let mut actions = ToolbarActions::default();

        // -- Compute toolbar rect ------------------------------------------
        let toolbar_width = (viewport_rect.width() - 20.0).min(640.0).max(0.0);
        let toolbar_x = viewport_rect.center().x - toolbar_width * 0.5;
        let toolbar_y = viewport_rect.top() + 8.0;

        let toolbar_rect = egui::Rect::from_min_size(
            egui::pos2(toolbar_x, toolbar_y),
            egui::vec2(toolbar_width, TOOLBAR_HEIGHT),
        );

        // -- Paint background & border -------------------------------------
        let painter = ui.painter();
        let rounding = crate::theme::CARD_ROUNDING;
        painter.rect_filled(toolbar_rect, rounding, BG_TOOLBAR);
        painter.rect_stroke(
            toolbar_rect,
            rounding,
            egui::Stroke::new(1.0, BORDER),
            egui::StrokeKind::Inside,
        );

        // -- Create a child UI inside the toolbar rect ---------------------
        let inner_rect = toolbar_rect.shrink(4.0);
        let mut child_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        // Tight horizontal rhythm inside grouped pills.
        child_ui.spacing_mut().item_spacing.x = 4.0;

        // -- Left group: transform tools (pill) ----------------------------
        subcard_frame().show(&mut child_ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            self.draw_transform_tools(ui);
        });

        child_ui.add_space(6.0);

        // -- Space toggle (Local / World) pill -----------------------------
        subcard_frame().show(&mut child_ui, |ui| {
            let space_label = if self.local_space { "Local" } else { "World" };
            let space_btn = crate::theme::toolbar_button(
                egui::RichText::new(space_label).color(TEXT_PRIMARY).small(),
                egui::Color32::TRANSPARENT,
                egui::vec2(52.0, 24.0),
            );
            let resp = ui.add(space_btn);
            let resp = tooltip_with_shortcut(
                resp,
                "Toggle Local / World space",
                "X",
            );
            if resp.clicked() {
                self.local_space = !self.local_space;
            }
        });

        // -- Spacer to push play controls toward center --------------------
        let remaining = child_ui.available_width();
        if remaining > 0.0 {
            child_ui.add_space(remaining * 0.2);
        }

        // -- Center group: play controls (pill) ----------------------------
        subcard_frame().show(&mut child_ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            self.draw_play_controls(ui, play_mode, &mut actions);
        });

        // -- Right group: viewport toggles (pill, pushed to the right) ----
        child_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            subcard_frame().show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                // right_to_left: visually this draws "Giz" then "Grid".
                if toggle_button(ui, "Giz", self.show_gizmos, 36.0, "Toggle gizmos", "") {
                    self.show_gizmos = !self.show_gizmos;
                }
                if toggle_button(ui, "Grid", self.show_grid, 40.0, "Toggle grid", "G") {
                    self.show_grid = !self.show_grid;
                }
            });
        });

        actions
    }

    // -- Private helpers ---------------------------------------------------

    fn draw_transform_tools(&mut self, ui: &mut egui::Ui) {
        let tools: [(GizmoMode, &str, &str, &str); 3] = [
            (GizmoMode::Translate, "W", "Translate", "W"),
            (GizmoMode::Rotate, "E", "Rotate", "E"),
            (GizmoMode::Scale, "R", "Scale", "R"),
        ];

        for (mode, label, desc, shortcut) in &tools {
            let is_active = self.gizmo_mode == *mode;
            let fill = if is_active {
                ACCENT
            } else {
                egui::Color32::TRANSPARENT
            };
            let btn = crate::theme::toolbar_button(
                egui::RichText::new(*label).color(TEXT_PRIMARY).strong(),
                fill,
                egui::vec2(28.0, 24.0),
            );
            let resp = ui.add(btn);
            let resp = tooltip_with_shortcut(resp, desc, shortcut);
            if resp.clicked() {
                self.gizmo_mode = *mode;
            }
        }
    }

    fn draw_play_controls(
        &mut self,
        ui: &mut egui::Ui,
        play_mode: PlayMode,
        actions: &mut ToolbarActions,
    ) {
        let is_playing = play_mode != PlayMode::Editing;
        let is_paused = play_mode == PlayMode::Paused;

        if !is_playing {
            // Fresh start — prominent green Play using the accent-success fill.
            let play_btn = crate::theme::toolbar_button(
                egui::RichText::new("Play")
                    .color(egui::Color32::WHITE)
                    .strong(),
                STATUS_SUCCESS,
                egui::vec2(56.0, 24.0),
            );
            let resp = ui.add(play_btn);
            let resp = tooltip_with_shortcut(resp, "Start Play mode", "F5");
            if resp.clicked() {
                actions.play_requested = Some(true);
            }
        } else {
            // Playing — bolder accent colors drive the eye.
            let stop_btn = crate::theme::toolbar_button(
                egui::RichText::new("Stop")
                    .color(egui::Color32::WHITE)
                    .strong(),
                STATUS_ERROR,
                egui::vec2(56.0, 24.0),
            );
            let resp = ui.add(stop_btn);
            let resp = tooltip_with_shortcut(resp, "Stop Play mode", "Shift+F5");
            if resp.clicked() {
                actions.play_requested = Some(false);
            }

            let pause_label = if is_paused { "Resume" } else { "Pause" };
            let pause_fill = if is_paused {
                ACCENT
            } else {
                egui::Color32::TRANSPARENT
            };
            let pause_text_color = if is_paused {
                egui::Color32::WHITE
            } else {
                TEXT_PRIMARY
            };
            let pause_btn = crate::theme::toolbar_button(
                egui::RichText::new(pause_label).color(pause_text_color),
                pause_fill,
                egui::vec2(62.0, 24.0),
            );
            let resp = ui.add(pause_btn);
            let resp = tooltip_with_shortcut(
                resp,
                if is_paused { "Resume simulation" } else { "Pause simulation" },
                "F6",
            );
            if resp.clicked() {
                actions.pause_requested = true;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Render a small toggle button that highlights when `active`. Returns `true` if clicked.
fn toggle_button(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    min_width: f32,
    tooltip: &str,
    shortcut: &str,
) -> bool {
    let color = if active { TEXT_PRIMARY } else { TEXT_SECONDARY };
    let fill = if active {
        ACCENT
    } else {
        egui::Color32::TRANSPARENT
    };
    let btn = crate::theme::toolbar_button(
        egui::RichText::new(label).color(color).small(),
        fill,
        egui::vec2(min_width, 24.0),
    );
    let resp = ui.add(btn);
    tooltip_with_shortcut(resp, tooltip, shortcut).clicked()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values() {
        let tb = ViewportToolbar::new();
        assert_eq!(tb.gizmo_mode, GizmoMode::Translate);
        assert!(tb.show_gizmos);
        assert!(tb.show_grid);
        assert!(!tb.snap_enabled);
        assert!((tb.snap_grid_size - 1.0).abs() < f32::EPSILON);
        assert!(!tb.local_space);
    }

    #[test]
    fn toolbar_actions_default_is_idle() {
        let a = ToolbarActions::default();
        assert!(a.play_requested.is_none());
        assert!(!a.pause_requested);
    }
}
