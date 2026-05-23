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
    AXIS_X, AXIS_Y, AXIS_Z, BG_CARD, BORDER, FONT_BODY, STATUS_ERROR, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::widgets::ui as forge_ui;
use std::ops::RangeInclusive;

// ---------------------------------------------------------------------------
// Reusable range constants for drag-value clamping (Fix #8)
// ---------------------------------------------------------------------------

/// Non-negative range: 0.0 to f32::MAX. Used for mass, friction, damping, etc.
pub const RANGE_POSITIVE: Option<RangeInclusive<f32>> = Some(0.0..=f32::MAX);

/// Strictly positive range: 0.001 to f32::MAX. Used for radii, half-extents, near planes, etc.
pub const RANGE_POSITIVE_NONZERO: Option<RangeInclusive<f32>> = Some(0.001..=f32::MAX);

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

    ui.horizontal(|ui| {
        // Collapse toggle (triangle)
        let is_open = state.is_open();
        let toggle_label = if is_open { "\u{25BE}" } else { "\u{25B8}" };
        if ui.selectable_label(false, toggle_label).clicked() {
            state.toggle(ui);
        }

        // Colored dot (slightly larger for readability)
        let (dot_rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        ui.painter().circle_filled(dot_rect.center(), 5.0, color);

        // Label
        ui.label(
            egui::RichText::new(label)
                .size(FONT_BODY)
                .color(TEXT_PRIMARY)
                .strong(),
        );

        // Push remaining space to right-align the remove control
        if removable {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.push_id(format!("{}_remove", id_salt), |ui| {
                    let remove_btn = egui::Button::new(
                        egui::RichText::new("\u{2715}")
                            .size(FONT_BODY)
                            .color(STATUS_ERROR),
                    )
                    .fill(egui::Color32::TRANSPARENT)
                    .stroke(egui::Stroke::NONE)
                    .min_size(egui::vec2(20.0, 20.0));
                    let resp = ui.add(remove_btn);
                    let resp = forge_ui::tooltip_with_shortcut(resp, "Remove component", "Del");
                    if resp.clicked() {
                        action = CardAction::Remove;
                    }
                });
            });
        }
    });

    // Separator below header
    ui.add(egui::Separator::default().spacing(2.0));

    (state.is_open(), action)
}

/// Render a card body with BG_CARD fill and padding.
pub fn card_body(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(BG_CARD)
        .corner_radius(crate::theme::CARD_ROUNDING)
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
    vec3_row_with_commit(ui, label, vals, speed).changed
}

/// Edit-commit signal for a drag/text row.
///
/// Callers that want to integrate with the undo system apply `changed` edits
/// immediately (so the UI is responsive) but only push an undo record when
/// `committed` is true — typically the frame the user releases the drag or
/// commits the text field. This produces exactly one undo entry per edit.
#[derive(Debug, Clone, Copy, Default)]
pub struct Vec3RowResult {
    pub started: bool,
    pub changed: bool,
    pub committed: bool,
}

/// Render an XYZ drag-value row, reporting both per-frame change and
/// edit-commit events. `committed` fires when any axis' DragValue finishes
/// a drag or loses focus after a text edit.
pub fn vec3_row_with_commit(
    ui: &mut egui::Ui,
    label: &str,
    vals: &mut [f32; 3],
    speed: f32,
) -> Vec3RowResult {
    let mut result = Vec3RowResult::default();
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).color(TEXT_SECONDARY));
        let axes = [(AXIS_X, "X"), (AXIS_Y, "Y"), (AXIS_Z, "Z")];
        for (val, (color, axis_label)) in vals.iter_mut().zip(axes) {
            ui.colored_label(color, axis_label);
            let response = ui.add(egui::DragValue::new(val).speed(speed));
            result.started |= response.drag_started() || response.gained_focus();
            result.changed |= response.changed();
            result.committed |= response.drag_stopped() || response.lost_focus();
        }
    });
    result
}

/// Render a combo box row for a fixed set of enum variants, selected by index.
///
/// `variants` is a slice of display labels. `selected` is the currently selected
/// index (mutated on change). Returns whether the selection changed.
pub fn enum_combo_row(
    ui: &mut egui::Ui,
    label: &str,
    id_salt: &str,
    variants: &[&str],
    selected: &mut usize,
) -> bool {
    let display = variants.get(*selected).copied().unwrap_or("Unknown");
    combo_row(ui, label, id_salt, display, |ui| {
        let mut changed = false;
        for (idx, &name) in variants.iter().enumerate() {
            changed |= ui.selectable_value(selected, idx, name).changed();
        }
        changed
    })
}

/// Render a lightweight section divider inside a card body: a separator
/// followed by a plain label. For styled panel-level section headers, use
/// [`crate::widgets::section_header`] instead. (Fix #10: disambiguated names)
pub fn card_section(ui: &mut egui::Ui, label: &str) {
    ui.separator();
    ui.label(label);
}

/// Render a read-only label + value row (not editable).
pub fn read_only_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.label(value);
    });
}

/// Render a read-only bool row, displayed as "Yes" / "No".
pub fn read_only_bool_row(ui: &mut egui::Ui, label: &str, value: bool) {
    read_only_row(ui, label, if value { "Yes" } else { "No" });
}

/// Render a row of two labeled drag-values side by side (e.g. Left/Right or Bottom/Top).
/// Returns `true` if either value changed. (Fix #7: camera ortho bounds)
pub fn drag_value_pair(
    ui: &mut egui::Ui,
    label_a: &str,
    val_a: &mut f32,
    label_b: &str,
    val_b: &mut f32,
    speed: f32,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label_a);
        changed |= ui.add(egui::DragValue::new(val_a).speed(speed)).changed();
        ui.label(label_b);
        changed |= ui.add(egui::DragValue::new(val_b).speed(speed)).changed();
    });
    changed
}

/// Render a "Half Height" + "Radius" drag-value pair for collider shapes.
/// Returns `true` if either value changed. (Fix #1: capsule/cylinder dedup)
pub fn half_height_radius_rows(ui: &mut egui::Ui, half_height: &mut f32, radius: &mut f32) -> bool {
    let mut changed = false;
    changed |= drag_value_row(
        ui,
        "Half Height",
        half_height,
        0.01,
        RANGE_POSITIVE_NONZERO,
        None,
    );
    changed |= drag_value_row(ui, "Radius", radius, 0.01, RANGE_POSITIVE_NONZERO, None);
    changed
}

/// Render the common light property rows: Color, Intensity, and Range.
/// Returns `true` if any value changed. (Fix #6: PointLight/SpotLight dedup)
pub fn light_common_rows(
    ui: &mut egui::Ui,
    color: &mut [f32; 3],
    intensity: &mut f32,
    intensity_speed: f32,
    range: &mut f32,
) -> bool {
    let mut changed = false;
    changed |= color_row(ui, "Color", color);
    changed |= drag_value_row(ui, "Intensity", intensity, intensity_speed, None, None);
    changed |= drag_value_row(ui, "Range", range, 0.5, None, None);
    changed
}

/// Full card frame: guard check, header, collapsible body, remove action, and
/// trailing spacing. Encapsulates the boilerplate shared by every component card.
///
/// - `has_component` — whether the entity actually has the component (early-out if false).
/// - `id_salt` / `label` / `color` — forwarded to [`card_header`].
/// - `removable` — whether the kebab "Remove Component" menu is shown.
/// - `body_fn` — renders the card body contents; receives `&mut egui::Ui` and must
///   return `true` if any value was changed.
///
/// Returns `CardResult` indicating what happened.
pub fn card_frame(
    ui: &mut egui::Ui,
    has_component: bool,
    id_salt: &str,
    label: &str,
    color: egui::Color32,
    removable: bool,
    body_fn: impl FnOnce(&mut egui::Ui) -> bool,
) -> CardResult {
    if !has_component {
        return CardResult::default();
    }

    let (is_open, action) = card_header(ui, id_salt, label, color, removable);

    let mut changed = false;
    if is_open {
        card_body(ui, |ui| {
            changed = body_fn(ui);
        });
    }

    ui.add_space(4.0);

    CardResult {
        changed,
        removed: action == CardAction::Remove,
    }
}

/// Result of rendering a component card via [`card_frame`].
#[derive(Debug, Clone, Copy, Default)]
pub struct CardResult {
    /// Whether any property was edited in the body.
    pub changed: bool,
    /// Whether the user requested removal of the component.
    pub removed: bool,
}
