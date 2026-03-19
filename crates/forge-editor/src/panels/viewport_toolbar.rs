//! Floating viewport toolbar overlay.
//!
//! Renders a translucent bar at the top of the 3D viewport containing
//! transform-tool selectors, play/pause/stop controls, and viewport toggles.

use crate::play_mode::PlayMode;
use crate::theme::{
    ACCENT, BG_TOOLBAR, BORDER, CARD_RADIUS, CORNER_RADIUS, STATUS_ERROR, STATUS_SUCCESS,
    TEXT_PRIMARY, TOOLBAR_HEIGHT,
};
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
        let toolbar_width = (viewport_rect.width() - 20.0).min(600.0).max(0.0);
        let toolbar_x = viewport_rect.center().x - toolbar_width * 0.5;
        let toolbar_y = viewport_rect.top() + 8.0;

        let toolbar_rect = egui::Rect::from_min_size(
            egui::pos2(toolbar_x, toolbar_y),
            egui::vec2(toolbar_width, TOOLBAR_HEIGHT),
        );

        // -- Paint background & border -------------------------------------
        let painter = ui.painter();
        let rounding = egui::CornerRadius::same(CARD_RADIUS as u8);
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

        // -- Left group: transform tools -----------------------------------
        self.draw_transform_tools(&mut child_ui);

        child_ui.separator();

        // -- Local / World toggle ------------------------------------------
        let space_label = if self.local_space { "Local" } else { "World" };
        let space_btn = egui::Button::new(
            egui::RichText::new(space_label)
                .color(TEXT_PRIMARY)
                .small(),
        )
        .corner_radius(egui::CornerRadius::same(CORNER_RADIUS as u8))
        .min_size(egui::vec2(48.0, 24.0));

        if child_ui.add(space_btn).on_hover_text("Toggle Local / World space").clicked() {
            self.local_space = !self.local_space;
        }

        // -- Spacer to push play controls toward center --------------------
        let remaining = child_ui.available_width();
        // Reserve roughly half the remaining space so play controls end up
        // visually centered.
        if remaining > 0.0 {
            child_ui.add_space(remaining * 0.25);
        }

        // -- Center group: play controls -----------------------------------
        self.draw_play_controls(&mut child_ui, play_mode, &mut actions);

        actions
    }

    // -- Private helpers ---------------------------------------------------

    fn draw_transform_tools(&mut self, ui: &mut egui::Ui) {
        let tools: [(GizmoMode, &str, &str); 3] = [
            (GizmoMode::Translate, "W", "Translate (W)"),
            (GizmoMode::Rotate, "E", "Rotate (E)"),
            (GizmoMode::Scale, "R", "Scale (R)"),
        ];

        for (mode, label, tooltip) in &tools {
            let is_active = self.gizmo_mode == *mode;

            let fill = if is_active {
                ACCENT
            } else {
                egui::Color32::TRANSPARENT
            };

            let btn = egui::Button::new(
                egui::RichText::new(*label)
                    .color(TEXT_PRIMARY)
                    .strong(),
            )
            .fill(fill)
            .corner_radius(egui::CornerRadius::same(CORNER_RADIUS as u8))
            .min_size(egui::vec2(28.0, 24.0));

            if ui.add(btn).on_hover_text(*tooltip).clicked() {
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
            // -- Play button (green) ---------------------------------------
            let play_btn = egui::Button::new(
                egui::RichText::new("Play")
                    .color(STATUS_SUCCESS)
                    .strong(),
            )
            .corner_radius(egui::CornerRadius::same(CORNER_RADIUS as u8))
            .min_size(egui::vec2(52.0, 24.0));

            if ui.add(play_btn).clicked() {
                actions.play_requested = Some(true);
            }
        } else {
            // -- Stop button (red) -----------------------------------------
            let stop_btn = egui::Button::new(
                egui::RichText::new("Stop")
                    .color(STATUS_ERROR)
                    .strong(),
            )
            .corner_radius(egui::CornerRadius::same(CORNER_RADIUS as u8))
            .min_size(egui::vec2(52.0, 24.0));

            if ui.add(stop_btn).clicked() {
                actions.play_requested = Some(false);
            }

            // -- Pause / Resume button -------------------------------------
            let pause_label = if is_paused { "Resume" } else { "Pause" };
            let pause_btn = egui::Button::new(
                egui::RichText::new(pause_label)
                    .color(TEXT_PRIMARY),
            )
            .corner_radius(egui::CornerRadius::same(CORNER_RADIUS as u8))
            .min_size(egui::vec2(58.0, 24.0));

            if ui.add(pause_btn).clicked() {
                actions.pause_requested = true;
            }
        }
    }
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
