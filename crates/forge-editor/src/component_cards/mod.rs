//! Component card system -- each ECS component renders as a collapsible card.

pub mod camera;
pub mod character;
pub mod light;
pub mod mesh;
pub mod physics;
pub mod script;
pub mod spawn_point;
pub mod transform;

use crate::theme::{
    AXIS_X, AXIS_Y, AXIS_Z, BG_CARD, BORDER, CARD_RADIUS, TEXT_PRIMARY, TEXT_SECONDARY,
};
use std::ops::RangeInclusive;

// ---------------------------------------------------------------------------
// Card action
// ---------------------------------------------------------------------------

/// Action returned from card header interactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CardAction {
    /// No action requested.
    None,
    /// User requested to remove this component.
    Remove,
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Render a card header with a colored dot, collapse toggle, label, and
/// optional kebab menu with "Remove Component".
///
/// Returns `(is_open, action)`.
pub fn card_header(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    color: egui::Color32,
    removable: bool,
) -> (bool, CardAction) {
    let id = ui.make_persistent_id(id_salt);
    let mut state =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
    let mut action = CardAction::None;

    let header_response = ui.horizontal(|ui| {
        // Collapse toggle (triangle)
        let is_open = state.is_open();
        let toggle_label = if is_open { "\u{25BE}" } else { "\u{25B8}" };
        if ui.selectable_label(false, toggle_label).clicked() {
            state.toggle(ui);
        }

        // Colored dot
        let (dot_rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
        ui.painter().circle_filled(dot_rect.center(), 4.0, color);

        // Label
        ui.strong(egui::RichText::new(label).color(TEXT_PRIMARY));

        // Push remaining space to right-align the kebab menu
        if removable {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.push_id(format!("{}_kebab", id_salt), |ui| {
                    ui.menu_button("\u{22EE}", |ui| {
                        if ui.button("Remove Component").clicked() {
                            action = CardAction::Remove;
                            ui.close();
                        }
                    });
                });
            });
        }
    });

    // Separator below header
    let _ = header_response;
    ui.add(egui::Separator::default().spacing(2.0));

    (state.is_open(), action)
}

/// Render a card body with BG_CARD fill and padding.
pub fn card_body(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(BG_CARD)
        .corner_radius(egui::CornerRadius::same(CARD_RADIUS))
        .stroke(egui::Stroke::new(1.0, BORDER))
        .inner_margin(egui::Margin::same(6))
        .show(ui, |ui| {
            add_contents(ui);
        });
}

/// Render a labeled row, returning whether the row's widget changed.
pub fn label_row(
    ui: &mut egui::Ui,
    label: &str,
    add_widget: impl FnOnce(&mut egui::Ui) -> bool,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        changed = add_widget(ui);
    });
    changed
}

/// Render a labeled checkbox row.
pub fn checkbox_row(ui: &mut egui::Ui, label: &str, value: &mut bool) -> bool {
    label_row(ui, label, |ui| ui.checkbox(value, "").changed())
}

/// Render a labeled drag-value row with optional range and suffix.
pub fn drag_value_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    speed: f32,
    range: Option<RangeInclusive<f32>>,
    suffix: Option<&str>,
) -> bool {
    label_row(ui, label, |ui| {
        let mut drag = egui::DragValue::new(value).speed(speed);
        if let Some(range) = range {
            drag = drag.range(range);
        }
        if let Some(suffix) = suffix {
            drag = drag.suffix(suffix);
        }
        ui.add(drag).changed()
    })
}

/// Render a labeled slider row.
pub fn slider_row(ui: &mut egui::Ui, label: &str, slider: egui::Slider<'_>) -> bool {
    label_row(ui, label, |ui| ui.add(slider).changed())
}

/// Render a labeled RGB color picker row.
pub fn color_row(ui: &mut egui::Ui, label: &str, color: &mut [f32; 3]) -> bool {
    label_row(ui, label, |ui| ui.color_edit_button_rgb(color).changed())
}

/// Render a labeled combo box row.
pub fn combo_row(
    ui: &mut egui::Ui,
    label: &str,
    id_salt: &str,
    selected_text: &str,
    add_options: impl FnOnce(&mut egui::Ui) -> bool,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(id_salt)
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                changed = add_options(ui);
            });
    });
    changed
}

/// Render an XYZ drag-value row with colored axis labels.
pub fn vec3_row(ui: &mut egui::Ui, label: &str, vals: &mut [f32; 3], speed: f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).color(TEXT_SECONDARY));
        ui.colored_label(AXIS_X, "X");
        changed |= ui
            .add(egui::DragValue::new(&mut vals[0]).speed(speed))
            .changed();
        ui.colored_label(AXIS_Y, "Y");
        changed |= ui
            .add(egui::DragValue::new(&mut vals[1]).speed(speed))
            .changed();
        ui.colored_label(AXIS_Z, "Z");
        changed |= ui
            .add(egui::DragValue::new(&mut vals[2]).speed(speed))
            .changed();
    });
    changed
}
