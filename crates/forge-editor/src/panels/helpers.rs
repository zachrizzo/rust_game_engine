//! Shared UI helper functions for editor panels.
//!
//! These small utilities eliminate duplicated widget patterns found across
//! multiple panels (search bars, filter tab rows, section headings, entity
//! type classification, etc.).

use crate::theme;
use forge_ecs::Entity;
use forge_physics::{CharacterController, RigidBody, SpawnPoint};
use forge_renderer::{Camera, DirectionalLight, MeshRenderer, PointLight, SpotLight};
use forge_scripting::Script;

// ---------------------------------------------------------------------------
// Search bar
// ---------------------------------------------------------------------------

/// Render a single-line search `TextEdit` with a hint placeholder.
///
/// Returns the `Response` so the caller can check `.has_focus()`, etc.
pub fn search_bar(ui: &mut egui::Ui, buffer: &mut String, hint: &str) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(buffer)
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    )
}

// ---------------------------------------------------------------------------
// Filter / category tab row
// ---------------------------------------------------------------------------

/// A trait for enum-like filter values used in tab rows.
///
/// Types implementing this can be rendered as a horizontal button strip via
/// [`filter_tabs`].
pub trait FilterTab: PartialEq + Copy {
    fn label(&self) -> &'static str;
}

/// Render a horizontal row of small toggle buttons for filter tabs.
///
/// `current` is updated in-place when the user clicks a tab. Returns `true`
/// if the active tab changed this frame.
pub fn filter_tabs<T: FilterTab>(
    ui: &mut egui::Ui,
    options: &[T],
    current: &mut T,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        for option in options {
            let is_active = *current == *option;
            let text_color = if is_active {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_SECONDARY
            };
            let bg = if is_active {
                theme::ACCENT
            } else {
                egui::Color32::TRANSPARENT
            };
            let btn = egui::Button::new(
                egui::RichText::new(option.label())
                    .size(theme::FONT_SMALL)
                    .color(text_color),
            )
            .fill(bg)
            .corner_radius(theme::CORNER_RADIUS)
            .min_size(egui::vec2(0.0, 20.0));

            if ui.add(btn).clicked() {
                *current = *option;
                changed = true;
            }
        }
    });
    changed
}

// ---------------------------------------------------------------------------
// Section heading
// ---------------------------------------------------------------------------

/// Render a small, bold, secondary-colored section label (e.g. category
/// headers in component or preset lists).
pub fn section_heading(ui: &mut egui::Ui, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .color(theme::TEXT_SECONDARY)
            .small()
            .strong(),
    );
}

// ---------------------------------------------------------------------------
// Entity type classification
// ---------------------------------------------------------------------------

/// Determine a single-character icon and theme color for an entity based on
/// its most distinctive component.
///
/// The priority order is: lights > camera > spawn point > character controller
/// > script > mesh > rigid body > fallback.
pub fn entity_type_icon(world: &forge_ecs::World, entity: Entity) -> (&'static str, egui::Color32) {
    if world.has::<DirectionalLight>(entity)
        || world.has::<PointLight>(entity)
        || world.has::<SpotLight>(entity)
    {
        return ("L", theme::COMP_LIGHT);
    }
    if world.has::<Camera>(entity) {
        return ("C", theme::COMP_CAMERA);
    }
    if world.has::<SpawnPoint>(entity) {
        return ("S", theme::STATUS_SUCCESS);
    }
    if world.has::<CharacterController>(entity) {
        return ("P", theme::COMP_CHARACTER);
    }
    if world.has::<Script>(entity) {
        return ("S", theme::COMP_SCRIPT);
    }
    if world.has::<MeshRenderer>(entity) {
        return ("M", theme::COMP_MESH);
    }
    if world.has::<RigidBody>(entity) {
        return ("R", theme::COMP_PHYSICS);
    }
    ("o", theme::TEXT_SECONDARY)
}

// ---------------------------------------------------------------------------
// Filtered text matching
// ---------------------------------------------------------------------------

/// Check whether `text` matches a pre-lowercased search filter.
///
/// Returns `true` when the filter is empty (everything matches) or when
/// `text` contains the filter substring (case-insensitive).
pub fn matches_search(text: &str, filter_lower: &str) -> bool {
    filter_lower.is_empty() || text.to_lowercase().contains(filter_lower)
}

// ---------------------------------------------------------------------------
// Labeled slider row  (DRY fix #1)
// ---------------------------------------------------------------------------

/// Render a `ui.horizontal { label + Slider }` row, used dozens of times in
/// settings_panel and landscape_panel.
///
/// Returns `true` when the slider value changed.
pub fn labeled_slider_row(
    ui: &mut egui::Ui,
    label: &str,
    slider: egui::Slider<'_>,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        changed = ui.add(slider).changed();
    });
    changed
}

// ---------------------------------------------------------------------------
// Labeled DragValue row  (DRY fix #2)
// ---------------------------------------------------------------------------

/// Render a `ui.horizontal { label + DragValue }` row, used dozens of times
/// in landscape_panel and settings_panel.
///
/// Returns `true` when the value changed.
pub fn labeled_drag_row(
    ui: &mut egui::Ui,
    label: &str,
    drag: egui::DragValue<'_>,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        changed = ui.add(drag).changed();
    });
    changed
}

// ---------------------------------------------------------------------------
// Themed collapsing header  (DRY fix #3)
// ---------------------------------------------------------------------------

/// Create a `CollapsingHeader` with the standard Forge theme: white
/// `TEXT_PRIMARY` label text.  The returned header still needs `.show()`.
pub fn themed_collapsing_header(label: &str) -> egui::CollapsingHeader {
    egui::CollapsingHeader::new(
        egui::RichText::new(label).color(theme::TEXT_PRIMARY),
    )
}

// ---------------------------------------------------------------------------
// Selectable enum ComboBox  (DRY fix #4)
// ---------------------------------------------------------------------------

/// Render a labeled ComboBox for an enum-like type that implements `PartialEq
/// + Copy`.
///
/// `variants` is a slice of `(value, display_label)` pairs. The combo box
/// displays the current value's label and updates `current` when the user
/// selects a different variant.
///
/// Returns `true` when the selection changed.
pub fn selectable_enum_combo<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    label: &str,
    id_salt: &str,
    current: &mut T,
    variants: &[(T, &str)],
) -> bool {
    let display = variants
        .iter()
        .find(|(v, _)| *v == *current)
        .map(|(_, l)| *l)
        .unwrap_or("Unknown");
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(id_salt)
            .selected_text(display)
            .show_ui(ui, |ui| {
                for (value, name) in variants {
                    changed |= ui.selectable_value(current, value.clone(), *name).changed();
                }
            });
    });
    changed
}

// ---------------------------------------------------------------------------
// Range drag-value pair  (DRY fix #5)
// ---------------------------------------------------------------------------

/// Render a row with a label and two `DragValue` fields for a min/max pair,
/// operating on `values[0]` and `values[1]` of a `[f32; 2]` slice.
///
/// `speed` controls the drag sensitivity; an optional `suffix` is appended
/// to each value.
///
/// Returns `true` when either value changed.
pub fn range_drag_row(
    ui: &mut egui::Ui,
    label: &str,
    values: &mut [f32; 2],
    speed: f32,
    suffix: Option<&str>,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        let (left, right) = values.split_at_mut(1);
        let mut dv_min = egui::DragValue::new(&mut left[0]).speed(speed).prefix("min: ");
        let mut dv_max = egui::DragValue::new(&mut right[0]).speed(speed).prefix("max: ");
        if let Some(s) = suffix {
            dv_min = dv_min.suffix(s);
            dv_max = dv_max.suffix(s);
        }
        changed |= ui.add(dv_min).changed();
        changed |= ui.add(dv_max).changed();
    });
    changed
}

// ---------------------------------------------------------------------------
// "Dock into Editor" button  (DRY fix #6)
// ---------------------------------------------------------------------------

/// Render the "Dock into Editor" button used by panels that can pop out into
/// their own OS viewport. Returns `true` when clicked.
pub fn dock_button(ui: &mut egui::Ui, tooltip: &str) -> bool {
    let clicked = ui
        .button(
            egui::RichText::new("Dock into Editor")
                .size(11.0)
                .color(theme::TEXT_SECONDARY),
        )
        .on_hover_text(tooltip)
        .clicked();
    ui.separator();
    clicked
}

// ---------------------------------------------------------------------------
// Entity display name  (DRY fix #7)
// ---------------------------------------------------------------------------

/// Return a human-readable display name for an entity.
///
/// Uses the entity's `EntityName` component if present and non-empty;
/// otherwise falls back to a debug representation of the entity ID.
pub fn entity_display_name(name: &str, entity: forge_ecs::Entity) -> String {
    if name.is_empty() {
        format!("Entity {:?}", entity)
    } else {
        name.to_string()
    }
}

// ---------------------------------------------------------------------------
// Panel title  (DRY fix #8)
// ---------------------------------------------------------------------------

/// Render a bold, primary-color panel title label at the given font size.
pub fn panel_title(ui: &mut egui::Ui, label: &str, size: f32) {
    ui.label(
        egui::RichText::new(label)
            .size(size)
            .color(theme::TEXT_PRIMARY)
            .strong(),
    );
}

// ---------------------------------------------------------------------------
// Labeled color-edit row  (DRY fix #9)
// ---------------------------------------------------------------------------

/// Render a `ui.horizontal { label + color_edit_button_rgb }` row.
///
/// Returns `true` when the color changed.
pub fn labeled_color_row(ui: &mut egui::Ui, label: &str, color: &mut [f32; 3]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        changed = ui.color_edit_button_rgb(color).changed();
    });
    changed
}

// ---------------------------------------------------------------------------
// Editable list with delete  (DRY fix #10)
// ---------------------------------------------------------------------------

/// Process a deferred-delete index: removes the element at `index` from
/// `list` if `delete_index` is `Some`.
///
/// This eliminates the repeated `if let Some(idx) = delete_index { vec.remove(idx); }`
/// pattern found across biomes, ores, materials, and player-class sections.
///
/// Returns `true` if an item was removed.
pub fn apply_deferred_delete<T>(list: &mut Vec<T>, delete_index: Option<usize>) -> bool {
    if let Some(idx) = delete_index {
        if idx < list.len() {
            list.remove(idx);
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Active-fill toggle button  (Round 3, DRY fix #1)
// ---------------------------------------------------------------------------

/// Render a button that uses `ACCENT` fill when `active`, `TRANSPARENT` when
/// not. Used by the mode bar, sculpt tool selector, viewport toolbar, and
/// script editor view-mode tabs.
///
/// Returns `true` when clicked.
pub fn active_toggle_button(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    min_size: egui::Vec2,
    tooltip: Option<&str>,
) -> bool {
    let text_color = if active {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };
    let fill = if active {
        theme::ACCENT
    } else {
        egui::Color32::TRANSPARENT
    };
    let btn = egui::Button::new(egui::RichText::new(label).color(text_color))
        .fill(fill)
        .corner_radius(theme::CORNER_RADIUS)
        .min_size(min_size);
    let resp = ui.add(btn);
    let resp = if let Some(tip) = tooltip {
        resp.on_hover_text(tip)
    } else {
        resp
    };
    resp.clicked()
}

// ---------------------------------------------------------------------------
// Danger / delete button  (Round 3, DRY fix #2)
// ---------------------------------------------------------------------------

/// Render a destructive action button with `STATUS_ERROR`-colored text.
///
/// Used in landscape (Delete Biome / Ore / Material), settings (Delete
/// Player Class), and content drawer (Delete asset) panels.
///
/// Returns `true` when clicked.
pub fn danger_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.button(egui::RichText::new(label).color(theme::STATUS_ERROR))
        .clicked()
}

// ---------------------------------------------------------------------------
// MaterialEntry builder from VoxelWorldSettings  (Round 3, DRY fix #3)
// ---------------------------------------------------------------------------

/// Build a `Vec<MaterialEntry>` from the materials in the given voxel world
/// settings. This construction was duplicated in both `LandscapePanel` and
/// `DetailsPanel`.
pub fn material_entries_from_settings(
    settings: &forge_terrain::VoxelWorldSettings,
) -> Vec<crate::widgets::material_picker::MaterialEntry> {
    settings
        .materials
        .iter()
        .map(|m| crate::widgets::material_picker::MaterialEntry {
            name: m.name.clone(),
            color: m.color,
            id: m.id.0,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Voxel material helpers  (DRY fix — round 4, #5 & #6)
// ---------------------------------------------------------------------------

/// Compute the next available material ID from the existing list.
pub fn next_material_id(materials: &[forge_terrain::VoxelMaterial]) -> u16 {
    materials.iter().map(|m| m.id.0).max().unwrap_or(0) + 1
}

/// Create a default `VoxelMaterial` with the given ID. Used when growing the
/// material list (e.g. "New Material" button or duplicate).
pub fn default_voxel_material(id: u16) -> forge_terrain::VoxelMaterial {
    forge_terrain::VoxelMaterial {
        id: forge_terrain::voxel::VoxelMaterialId(id),
        name: "New Material".into(),
        color: [0.5, 0.5, 0.5],
        hardness: 5.0,
        rarity: 0.0,
        emissive: false,
        transparent: false,
        albedo_texture: None,
        normal_texture: None,
        roughness_metallic_texture: None,
        texture_scale: 1.0,
        roughness: 0.5,
        metallic: 0.0,
        detail_fade_start: 32.0,
        detail_fade_end: 64.0,
    }
}

// ---------------------------------------------------------------------------
// Separate-viewport wrapper  (Round 3, DRY fix #6)
// ---------------------------------------------------------------------------

/// Show a panel in a separate OS viewport (egui immediate viewport).
///
/// Handles the boilerplate shared by `OutputLog::show_as_viewport` and
/// `ScriptEditorPanel::show_as_viewport`:
/// - create a viewport with the given title, size, and min size
/// - check for close-requested
/// - render a "Dock into Editor" button at the top
/// - call `content_fn` with the remaining UI area
///
/// Returns `true` if the user closed or docked the viewport (so the caller
/// should set `use_separate_window = false`).
pub fn show_in_viewport(
    ctx: &egui::Context,
    viewport_hash: &str,
    title: &str,
    size: egui::Vec2,
    min_size: egui::Vec2,
    dock_tooltip: &str,
    mut content_fn: impl FnMut(&mut egui::Ui),
) -> u8 {
    let viewport_id = egui::ViewportId::from_hash_of(viewport_hash);
    let builder = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(size)
        .with_min_inner_size(min_size);

    // 0 = open, 1 = dock (back to embedded), 2 = close (fully closed)
    let mut result: u8 = 0;
    ctx.show_viewport_immediate(viewport_id, builder, |ctx, _class| {
        if ctx.input(|i| i.viewport().close_requested()) {
            result = 2; // OS close button → fully close
            return;
        }

        egui::CentralPanel::default()
            .frame(crate::theme::panel_frame(egui::Margin::same(6)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if dock_button(ui, dock_tooltip) {
                        result = 1; // dock button → switch to embedded
                    }
                    ui.separator();
                    if ui
                        .button(
                            egui::RichText::new("Close")
                                .size(11.0)
                                .color(crate::theme::STATUS_ERROR),
                        )
                        .clicked()
                    {
                        result = 2; // close button → fully close
                    }
                });
                ui.separator();
                content_fn(ui);
            });
    });

    result
}

// ---------------------------------------------------------------------------
// Window-menu toggle item  (DRY fix — round 4, #1)
// ---------------------------------------------------------------------------

/// Render a menu button that toggles a boolean, showing "Show {name}" when
/// `*state == false` and "Hide {name}" when `*state == true`.
///
/// Closes the menu after clicking. Returns `true` when the toggle fired.
pub fn menu_toggle_item(ui: &mut egui::Ui, name: &str, state: &mut bool) -> bool {
    let label = if *state {
        format!("Hide {}", name)
    } else {
        format!("Show {}", name)
    };
    if ui.button(label).clicked() {
        *state = !*state;
        ui.close();
        return true;
    }
    false
}

/// Render a menu button that toggles between "Dock {name}" and "Pop Out {name}".
///
/// Closes the menu after clicking. Returns `true` when the toggle fired.
pub fn menu_dock_toggle_item(ui: &mut egui::Ui, name: &str, is_separate: &mut bool) -> bool {
    let label = if *is_separate {
        format!("Dock {}", name)
    } else {
        format!("Pop Out {}", name)
    };
    if ui
        .button(label)
        .on_hover_text("Toggle between separate OS window and embedded panel")
        .clicked()
    {
        *is_separate = !*is_separate;
        ui.close();
        return true;
    }
    false
}

// ---------------------------------------------------------------------------
// Undo/redo menu label  (DRY fix — round 4, #2)
// ---------------------------------------------------------------------------

/// Build a label like `"Undo: Move entity"` or just `"Undo"` when no
/// description is available.
pub fn undo_redo_label(action: &str, description: Option<&str>) -> String {
    match description {
        Some(desc) => format!("{}: {}", action, desc),
        None => action.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Checkbox with indented sub-options  (DRY fix — round 4, #7)
// ---------------------------------------------------------------------------

/// Render a checkbox and, when checked, show indented sub-options provided by
/// `content_fn`.
///
/// Returns `true` when the checkbox value changed.
pub fn checkbox_with_options(
    ui: &mut egui::Ui,
    label: &str,
    id_salt: &str,
    checked: &mut bool,
    content_fn: impl FnOnce(&mut egui::Ui),
) -> bool {
    let changed = ui.checkbox(checked, label).changed();
    if *checked {
        ui.indent(id_salt, content_fn);
    }
    changed
}

// ---------------------------------------------------------------------------
// Gizmo mode from key  (DRY fix — round 4, #9)
// ---------------------------------------------------------------------------

/// Map a keyboard key to a gizmo mode. Returns `Some(mode)` for W/E/R,
/// `None` for any other key.
pub fn gizmo_mode_for_key(key: egui::Key) -> Option<forge_renderer::GizmoMode> {
    match key {
        egui::Key::W => Some(forge_renderer::GizmoMode::Translate),
        egui::Key::E => Some(forge_renderer::GizmoMode::Rotate),
        egui::Key::R => Some(forge_renderer::GizmoMode::Scale),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Editable list with collapsing headers  (DRY fix — round 4, #10)
// ---------------------------------------------------------------------------

/// Render an editable list of items inside a themed collapsing header.
///
/// Each item is shown in its own sub-`CollapsingHeader` with a delete button.
/// After the list, an "Add {item_name}" button appends a default item.
///
/// - `section_label` / `id_salt`: for the outer header
/// - `id_prefix`: used to generate unique IDs per item
/// - `items`: the mutable list
/// - `header_fn`: produces the collapsing-header text for each item
/// - `item_ui_fn`: draws the editing UI for each item
/// - `delete_label`: text for the delete button (e.g. "Delete Biome")
/// - `add_label`: text for the add button (e.g. "Add Biome")
/// - `make_default`: produces a new default item to push
///
/// Returns `true` if any item was added or deleted this frame.
#[allow(clippy::too_many_arguments)]
pub fn editable_list_section<T>(
    ui: &mut egui::Ui,
    section_label: &str,
    id_salt: &str,
    items: &mut Vec<T>,
    header_fn: impl Fn(usize, &T) -> String,
    item_ui_fn: impl Fn(&mut egui::Ui, usize, &mut T),
    delete_label: &str,
    add_label: &str,
    make_default: impl FnOnce() -> T,
) -> bool {
    let mut changed = false;
    themed_collapsing_header(section_label)
        .id_salt(id_salt)
        .default_open(false)
        .show(ui, |ui| {
            let mut delete_index = None;
            for (index, item) in items.iter_mut().enumerate() {
                let header_text = header_fn(index, item);
                ui.push_id((id_salt, index), |ui| {
                    egui::CollapsingHeader::new(header_text)
                        .id_salt((id_salt, "header", index))
                        .default_open(false)
                        .show(ui, |ui| {
                            item_ui_fn(ui, index, item);
                            if danger_button(ui, delete_label) {
                                delete_index = Some(index);
                            }
                        });
                });
            }
            if apply_deferred_delete(items, delete_index) {
                changed = true;
            }
            if ui.button(add_label).clicked() {
                items.push(make_default());
                changed = true;
            }
        });
    changed
}
