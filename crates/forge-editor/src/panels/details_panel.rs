//! Details panel — property editor for the selected entity using the component card system.
//!
//! Replaces the old inspector panel. Shows an editable entity name at top,
//! component cards for every component on the selected entity, and an
//! "+ Add Component" button at the bottom.

use crate::component_cards::{
    camera, character, light, mesh, physics, script, spawn_point, transform,
};
use crate::editor_app::VoxelWorldResource;
use crate::panels::helpers::{entity_display_name, matches_search, section_heading};
use crate::selection::SelectionState;
use crate::theme::{
    ACCENT, BG_CARD, BG_INPUT, BORDER, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::widgets::material_picker::MaterialEntry;
use forge_ecs::{Entity, World};
use forge_math::Transform;
use forge_physics::{CharacterController, Collider, GameModeConfig, RigidBody, SpawnPoint};
use forge_renderer::{Camera, DirectionalLight, MeshRenderer, PointLight, SpotLight};
use forge_scene::EntityName;
use forge_scripting::Script;

/// The Details panel, shown in the bottom-right of the editor.
///
/// Displays component cards for the currently selected entity and provides
/// an "Add Component" flow for attaching new components.
pub struct DetailsPanel {
    /// Search text for the Add Component dropdown.
    pub add_component_search: String,
    /// Whether the Add Component popup is currently shown.
    pub add_component_open: bool,
}

impl Default for DetailsPanel {
    fn default() -> Self {
        Self {
            add_component_search: String::new(),
            add_component_open: false,
        }
    }
}

impl DetailsPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the details panel UI.
    pub fn ui(&mut self, ui: &mut egui::Ui, selection: &SelectionState, world: &mut World) {
        let entity = match selection.primary() {
            Some(e) => e,
            None => {
                // No selection — show placeholder
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.4);
                    ui.label(
                        egui::RichText::new("Select an entity to view details")
                            .color(TEXT_SECONDARY),
                    );
                });
                return;
            }
        };

        // --- Entity name field ---
        self.entity_name_field(ui, world, entity);

        ui.separator();

        // --- Scrollable component cards ---
        let add_button_height = 36.0;
        let available = ui.available_height() - add_button_height - 8.0;
        egui::ScrollArea::vertical()
            .id_salt("details_component_cards")
            .max_height(available.max(40.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.component_cards(ui, world, entity);
            });

        ui.add_space(4.0);

        // --- "+ Add Component" button ---
        self.add_component_button(ui, world, entity);
    }

    // -----------------------------------------------------------------------
    // Entity name
    // -----------------------------------------------------------------------

    fn entity_name_field(&self, ui: &mut egui::Ui, world: &mut World, entity: Entity) {
        let mut name = world
            .get::<EntityName>(entity)
            .map(|n| n.0.clone())
            .unwrap_or_else(|| entity_display_name("", entity));

        let response = ui.add(
            egui::TextEdit::singleline(&mut name)
                .desired_width(ui.available_width())
                .font(egui::TextStyle::Heading)
                .text_color(TEXT_PRIMARY),
        );

        if response.changed() {
            if let Some(en) = world.get_mut::<EntityName>(entity) {
                en.0 = name.clone();
            } else {
                world.insert(entity, EntityName(name));
            }
        }
    }

    // -----------------------------------------------------------------------
    // Component cards
    // -----------------------------------------------------------------------

    fn component_cards(&self, ui: &mut egui::Ui, world: &mut World, entity: Entity) {
        // Collect available materials from voxel world resource for material pickers.
        let materials: Vec<MaterialEntry> = world
            .resource::<VoxelWorldResource>()
            .map(|res| {
                crate::panels::helpers::material_entries_from_settings(&res.settings)
            })
            .unwrap_or_default();

        if world.has::<Transform>(entity) {
            transform::transform_card_ui(ui, world, entity);
            ui.add_space(4.0);
        }
        if world.has::<Camera>(entity) {
            camera::camera_card_ui(ui, world, entity);
            ui.add_space(4.0);
        }
        if world.has::<MeshRenderer>(entity) {
            mesh::mesh_card_ui(ui, world, entity, &materials);
            ui.add_space(4.0);
        }
        if world.has::<DirectionalLight>(entity) {
            light::directional_light_card_ui(ui, world, entity);
            ui.add_space(4.0);
        }
        if world.has::<PointLight>(entity) {
            light::point_light_card_ui(ui, world, entity);
            ui.add_space(4.0);
        }
        if world.has::<SpotLight>(entity) {
            light::spot_light_card_ui(ui, world, entity);
            ui.add_space(4.0);
        }
        if world.has::<RigidBody>(entity) {
            physics::rigid_body_card_ui(ui, world, entity);
            ui.add_space(4.0);
        }
        if world.has::<Collider>(entity) {
            physics::collider_card_ui(ui, world, entity);
            ui.add_space(4.0);
        }
        if world.has::<CharacterController>(entity) {
            character::character_card_ui(ui, world, entity);
            ui.add_space(4.0);
        }
        if world.has::<SpawnPoint>(entity) {
            let player_class_names: Vec<String> = world
                .resource::<GameModeConfig>()
                .map(|config| {
                    config
                        .player_classes
                        .iter()
                        .map(|pc| pc.name.clone())
                        .collect()
                })
                .unwrap_or_default();
            spawn_point::spawn_point_card_ui(ui, world, entity, &player_class_names);
            ui.add_space(4.0);
        }
        if world.has::<Script>(entity) {
            script::script_card_ui(ui, world, entity);
            ui.add_space(4.0);
        }
    }

    // -----------------------------------------------------------------------
    // Add Component
    // -----------------------------------------------------------------------

    fn add_component_button(&mut self, ui: &mut egui::Ui, world: &mut World, entity: Entity) {
        let button = egui::Button::new(
            egui::RichText::new("+ Add Component")
                .color(TEXT_PRIMARY)
                .strong(),
        )
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0, BORDER))
        .corner_radius(crate::theme::CORNER_ROUNDING)
        .min_size(egui::vec2(ui.available_width(), 28.0));

        let response = ui.add(button);
        if response.clicked() {
            self.add_component_open = !self.add_component_open;
            self.add_component_search.clear();
        }

        let popup_id = ui.make_persistent_id("add_component_popup");
        if self.add_component_open {
            egui::Area::new(popup_id)
                .order(egui::Order::Foreground)
                .fixed_pos(response.rect.left_bottom() + egui::vec2(0.0, 2.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(BG_INPUT)
                        .stroke(egui::Stroke::new(1.0, ACCENT))
                        .corner_radius(crate::theme::CARD_ROUNDING)
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(response.rect.width().max(200.0));
                            self.add_component_popup_contents(ui, world, entity);
                        });
                });

            // Close if user clicks outside the popup
            if ui.input(|i| i.pointer.any_click())
                && !response.hovered()
                && !ui.ctx().is_pointer_over_area()
            {
                // Defer close to avoid flicker — only close if not interacting with popup
            }
        }
    }

    fn add_component_popup_contents(
        &mut self,
        ui: &mut egui::Ui,
        world: &mut World,
        entity: Entity,
    ) {
        // Search field
        let search_response = ui.add(
            egui::TextEdit::singleline(&mut self.add_component_search)
                .hint_text("Search components...")
                .desired_width(ui.available_width()),
        );
        search_response.request_focus();

        ui.add_space(4.0);

        let filter = self.add_component_search.to_lowercase();
        let mut any_shown = false;
        let mut should_close = false;

        let categories: &[(&str, Vec<(&str, bool)>)] = &[
            (
                "Rendering",
                vec![
                    ("Camera", !world.has::<Camera>(entity)),
                    ("MeshRenderer", !world.has::<MeshRenderer>(entity)),
                ],
            ),
            (
                "Lighting",
                vec![
                    ("DirectionalLight", !world.has::<DirectionalLight>(entity)),
                    ("PointLight", !world.has::<PointLight>(entity)),
                    ("SpotLight", !world.has::<SpotLight>(entity)),
                ],
            ),
            (
                "Physics",
                vec![
                    ("RigidBody", !world.has::<RigidBody>(entity)),
                    ("Collider", !world.has::<Collider>(entity)),
                ],
            ),
            (
                "Gameplay",
                vec![
                    (
                        "CharacterController",
                        !world.has::<CharacterController>(entity),
                    ),
                    ("Spawn Point", !world.has::<SpawnPoint>(entity)),
                    ("Script", !world.has::<Script>(entity)),
                ],
            ),
        ];

        for (category_name, items) in categories {
            if self.show_category(ui, category_name, items, &filter, world, entity) {
                should_close = true;
            }
            any_shown |= items
                .iter()
                .any(|(name, avail)| *avail && matches_search(name, &filter));
        }

        if !any_shown {
            ui.label(
                egui::RichText::new("All components already added")
                    .color(TEXT_SECONDARY)
                    .italics(),
            );
        }

        if should_close {
            self.add_component_open = false;
            self.add_component_search.clear();
        }
    }

    /// Show a category header and its component entries. Returns `true` if a component was added.
    fn show_category(
        &self,
        ui: &mut egui::Ui,
        category: &str,
        items: &[(&str, bool)],
        filter: &str,
        world: &mut World,
        entity: Entity,
    ) -> bool {
        let visible: Vec<&&str> = items
            .iter()
            .filter(|(name, available)| *available && matches_search(name, filter))
            .map(|(name, _)| name)
            .collect();

        if visible.is_empty() {
            return false;
        }

        section_heading(ui, category);

        let mut added = false;
        for name in visible {
            if ui
                .selectable_label(false, egui::RichText::new(*name).color(TEXT_PRIMARY))
                .clicked()
            {
                Self::add_default_component(world, entity, name);
                added = true;
            }
        }

        ui.add_space(2.0);
        added
    }

    fn add_default_component(world: &mut World, entity: Entity, name: &str) {
        match name {
            "Camera" => {
                world.insert(entity, Camera::default());
            }
            "MeshRenderer" => {
                world.insert(entity, MeshRenderer::new("cube"));
            }
            "DirectionalLight" => {
                world.insert(entity, DirectionalLight::default());
            }
            "PointLight" => {
                world.insert(entity, PointLight::default());
            }
            "SpotLight" => {
                world.insert(entity, SpotLight::default());
            }
            "RigidBody" => {
                world.insert(entity, RigidBody::default());
            }
            "Collider" => {
                world.insert(entity, Collider::default());
            }
            "CharacterController" => {
                world.insert(entity, CharacterController::default());
            }
            "Spawn Point" => {
                if !world.has::<Transform>(entity) {
                    world.insert(entity, Transform::default());
                }
                if !world.has::<MeshRenderer>(entity) {
                    world.insert(entity, MeshRenderer::new("capsule"));
                }
                world.insert(entity, SpawnPoint::default());
            }
            "Script" => {
                world.insert(
                    entity,
                    Script {
                        path: String::new(),
                    },
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_spawn_point_supplies_marker_components_when_missing() {
        let mut world = World::new();
        let entity = world.spawn(EntityName("Markerless".into()));

        DetailsPanel::add_default_component(&mut world, entity, "Spawn Point");

        assert!(world.has::<SpawnPoint>(entity));
        assert!(world.has::<Transform>(entity));
        let mesh = world
            .get::<MeshRenderer>(entity)
            .expect("spawn point should get a marker mesh");
        assert_eq!(mesh.mesh, "capsule");
    }

    #[test]
    fn add_spawn_point_preserves_existing_mesh() {
        let mut world = World::new();
        let entity = world.spawn(EntityName("Visible".into()));
        world.insert(entity, Transform::default());
        world.insert(entity, MeshRenderer::new("cube"));

        DetailsPanel::add_default_component(&mut world, entity, "Spawn Point");

        let mesh = world
            .get::<MeshRenderer>(entity)
            .expect("existing mesh should be preserved");
        assert_eq!(mesh.mesh, "cube");
        assert!(world.has::<SpawnPoint>(entity));
    }
}
