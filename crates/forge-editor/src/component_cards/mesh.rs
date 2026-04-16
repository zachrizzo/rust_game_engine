//! MeshRenderer component card (removable).

use crate::component_cards::card_frame;
use crate::theme::COMP_MESH;
use crate::widgets::material_picker::{MaterialEntry, material_picker};
use crate::widgets::mesh_picker::mesh_picker;
use crate::widgets::ui as forge_ui;
use forge_ecs::{Entity, World};
use forge_renderer::MeshRenderer;

/// Render the MeshRenderer component card for the given entity.
pub fn mesh_card_ui(
    ui: &mut egui::Ui,
    world: &mut World,
    entity: Entity,
    materials: &[MaterialEntry],
) {
    let mut mesh_name = String::new();
    let mut mat_name = String::new();
    if let Some(mr) = world.get::<MeshRenderer>(entity) {
        mesh_name = mr.mesh.clone();
        mat_name = mr.material.clone().unwrap_or_default();
    }

    let orig_mesh = mesh_name.clone();
    let orig_mat = mat_name.clone();

    let result = card_frame(
        ui,
        world.has::<MeshRenderer>(entity),
        "card_mesh",
        "MeshRenderer",
        COMP_MESH,
        true,
        |ui| {
            forge_ui::labeled_row(ui, "Mesh", |ui| {
                mesh_picker(ui, "mesh_card_mesh_picker", &mut mesh_name);
            });
            forge_ui::labeled_row(ui, "Material", |ui| {
                material_picker(ui, "mesh_card_material", &mut mat_name, materials);
            });

            mesh_name != orig_mesh || mat_name != orig_mat
        },
    );

    if result.removed {
        world.remove::<MeshRenderer>(entity);
    }
    if result.changed {
        if let Some(mr) = world.get_mut::<MeshRenderer>(entity) {
            mr.mesh = mesh_name;
            mr.material = if mat_name.is_empty() {
                None
            } else {
                Some(mat_name)
            };
        }
    }
}
