//! MeshRenderer component card (removable).

use crate::component_cards::{card_body, card_header, CardAction};
use crate::theme::COMP_MESH;
use crate::widgets::material_picker::{material_picker, MaterialEntry};
use crate::widgets::mesh_picker::mesh_picker;
use forge_ecs::{Entity, World};
use forge_renderer::MeshRenderer;

/// Render the MeshRenderer component card for the given entity.
pub fn mesh_card_ui(
    ui: &mut egui::Ui,
    world: &mut World,
    entity: Entity,
    materials: &[MaterialEntry],
) {
    if !world.has::<MeshRenderer>(entity) {
        return;
    }

    // Read current values
    let mut mesh_name = String::new();
    let mut mat_name = String::new();
    if let Some(mr) = world.get::<MeshRenderer>(entity) {
        mesh_name = mr.mesh.clone();
        mat_name = mr.material.clone().unwrap_or_default();
    }

    let (is_open, action) = card_header(ui, "card_mesh", "MeshRenderer", COMP_MESH, true);

    if is_open {
        let orig_mesh = mesh_name.clone();
        let orig_mat = mat_name.clone();
        card_body(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Mesh");
                mesh_picker(ui, "mesh_card_mesh_picker", &mut mesh_name);
            });
            ui.horizontal(|ui| {
                ui.label("Material");
            });
            material_picker(ui, "mesh_card_material", &mut mat_name, materials);
        });

        // Always write back — compare to detect changes
        if mesh_name != orig_mesh || mat_name != orig_mat {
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

    if action == CardAction::Remove {
        world.remove::<MeshRenderer>(entity);
    }

    ui.add_space(4.0);
}
