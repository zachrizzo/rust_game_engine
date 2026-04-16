pub mod material_editor;
pub mod material_picker;
pub mod mesh_picker;
pub mod ui;
pub use material_picker::{MaterialEntry, material_id_picker, material_picker};

// ---------------------------------------------------------------------------
// Shared UI helpers used across editor widgets and panels
// ---------------------------------------------------------------------------

/// Convert a linear `[f32; 3]` color (0.0..1.0 per channel) to an `egui::Color32`.
pub fn color32_from_rgb(color: [f32; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(
        (color[0] * 255.0) as u8,
        (color[1] * 255.0) as u8,
        (color[2] * 255.0) as u8,
    )
}

/// Render a themed section header: vertical spacing, a bold secondary-color label,
/// a separator, and a small gap.  Used across the material editor and other panels.
pub fn section_header(ui: &mut egui::Ui, label: &str) {
    ui.add_space(6.0);
    ui.label(
        crate::theme::body_text(label, crate::theme::TEXT_SECONDARY).strong(),
    );
    ui.separator();
    ui.add_space(2.0);
}

/// A text-edit row with a "Browse..." button that opens a file dialog.
/// Returns `true` if the value changed.
///
/// `label`       -- the row label shown to the left of the text field
/// `value`       -- the string to edit (mutated in-place)
/// `dialog_title`-- title for the native file dialog
/// `hint`        -- placeholder hint text inside the text field
/// `extensions`  -- file extensions shown in the dialog filter
/// `text_width`  -- desired width of the text-edit field
pub fn file_browse_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    dialog_title: &str,
    hint: &str,
    extensions: &[&str],
    text_width: f32,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .size(11.0)
                .color(crate::theme::TEXT_SECONDARY),
        );
        let resp = ui.add(
            egui::TextEdit::singleline(value)
                .desired_width(text_width)
                .hint_text(hint),
        );
        if resp.changed() {
            changed = true;
        }
        if ui.small_button("Browse...").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .set_title(dialog_title)
                .add_filter("Images", extensions)
                .pick_file()
            {
                *value = path.display().to_string();
                changed = true;
            }
        }
    });
    changed
}

/// Render a row of small preset buttons. Each button generates material properties
/// from the preset name via `generate_fn`, applies them via `apply_fn`, and
/// optionally sets the material name. Returns `true` if any preset was clicked.
pub fn preset_button_row(
    ui: &mut egui::Ui,
    presets: &[&str],
    mut on_click: impl FnMut(&str),
) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        for &preset in presets {
            let btn = egui::Button::new(
                egui::RichText::new(preset)
                    .size(10.0)
                    .color(crate::theme::TEXT_PRIMARY),
            )
            .fill(crate::theme::BG_HOVER)
            .corner_radius(crate::theme::CORNER_RADIUS)
            .min_size(egui::vec2(52.0, 20.0));
            if ui.add(btn).clicked() {
                on_click(preset);
                clicked = true;
            }
        }
    });
    clicked
}

// ---------------------------------------------------------------------------
// Material editor shared row helpers (Fix #2, #3, #4, #5, #9)
// ---------------------------------------------------------------------------

/// Render a labeled slider row with secondary-colored label text, used throughout
/// the material editor tabs. Returns `true` if the value changed. (Fix #2)
///
/// `suffix` is the text shown after the slider value (pass `""` for none).
pub fn mat_slider_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    min_decimals: usize,
    max_decimals: usize,
    suffix: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .size(11.0)
                .color(crate::theme::TEXT_SECONDARY),
        );
        changed = ui
            .add(
                egui::Slider::new(value, range)
                    .text(suffix)
                    .min_decimals(min_decimals)
                    .max_decimals(max_decimals),
            )
            .changed();
    });
    changed
}

/// Render a labeled DragValue row with secondary-colored label text, used throughout
/// the material editor tabs. Returns `true` if the value changed. (Fix #9)
pub fn mat_drag_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    speed: f32,
    range: std::ops::RangeInclusive<f32>,
    min_decimals: usize,
    max_decimals: usize,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .size(11.0)
                .color(crate::theme::TEXT_SECONDARY),
        );
        changed = ui
            .add(
                egui::DragValue::new(value)
                    .speed(speed)
                    .range(range)
                    .min_decimals(min_decimals)
                    .max_decimals(max_decimals),
            )
            .changed();
    });
    changed
}

/// Render a single RGB channel DragValue with a colored label (R/G/B).
/// Returns `true` if the value changed. (Fix #3)
pub fn rgb_channel_drag(
    ui: &mut egui::Ui,
    label: &str,
    label_color: egui::Color32,
    channel: &mut f32,
) -> bool {
    let mut changed = false;
    ui.label(
        egui::RichText::new(label)
            .size(10.0)
            .color(label_color),
    );
    let mut u8_val = (*channel * 255.0) as u8;
    if ui
        .add(egui::DragValue::new(&mut u8_val).range(0..=255).speed(1.0))
        .changed()
    {
        *channel = u8_val as f32 / 255.0;
        changed = true;
    }
    changed
}

/// Render a checkbox with a label on a horizontal row in the material editor style.
/// Returns `true` if the value changed. (Fix #4)
pub fn mat_checkbox_row(ui: &mut egui::Ui, label: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        changed = ui.checkbox(value, label).changed();
    });
    changed
}

/// Render a labeled slider with small hint labels below it (e.g. "smooth" / "rough").
/// Returns `true` if the value changed. (Fix #5)
pub fn slider_with_hints(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    min_decimals: usize,
    max_decimals: usize,
    hint_low: &str,
    hint_high: &str,
) -> bool {
    let changed = mat_slider_row(ui, label, value, range, min_decimals, max_decimals, "");
    ui.horizontal(|ui| {
        ui.add_space(76.0);
        ui.label(
            egui::RichText::new(hint_low)
                .size(9.0)
                .color(crate::theme::TEXT_DISABLED),
        );
        ui.add_space(ui.available_width() - 60.0);
        ui.label(
            egui::RichText::new(hint_high)
                .size(9.0)
                .color(crate::theme::TEXT_DISABLED),
        );
    });
    changed
}
