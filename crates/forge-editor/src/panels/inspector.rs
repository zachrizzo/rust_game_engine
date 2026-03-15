//! Inspector panel — property editor for the selected entity.

use crate::selection::SelectionState;
use forge_ecs::World;
use forge_math::Transform;
use forge_physics::{Collider, ColliderShape, RigidBody};
use forge_renderer::{Camera, DirectionalLight, MeshRenderer, PointLight, Projection};
use forge_scene::EntityName;
use forge_scripting::Script;

/// State for the inspector panel.
pub struct InspectorPanel {
    _private: (),
}

impl Default for InspectorPanel {
    fn default() -> Self {
        Self { _private: () }
    }
}

impl InspectorPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the inspector panel into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui, selection: &SelectionState, world: &mut World) {
        match selection.primary() {
            Some(entity) => {
                // Entity name header
                if let Some(name) = world.get::<EntityName>(entity) {
                    ui.heading(&name.0);
                } else {
                    ui.heading(format!("Entity {:?}", entity));
                }
                ui.separator();

                // Transform component
                if world.has::<Transform>(entity) {
                    let mut changed = false;
                    let mut pos = [0.0f32; 3];
                    let mut rot = [0.0f32; 3];
                    let mut scl = [1.0f32; 3];

                    if let Some(t) = world.get::<Transform>(entity) {
                        pos = [t.translation.x, t.translation.y, t.translation.z];
                        let euler = t.rotation.to_euler(forge_math::EulerRot::XYZ);
                        rot = [
                            euler.0.to_degrees(),
                            euler.1.to_degrees(),
                            euler.2.to_degrees(),
                        ];
                        scl = [t.scale.x, t.scale.y, t.scale.z];
                    }

                    egui::CollapsingHeader::new("Transform")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Position");
                                changed |= ui
                                    .add(egui::DragValue::new(&mut pos[0]).speed(0.1).prefix("X: "))
                                    .changed();
                                changed |= ui
                                    .add(egui::DragValue::new(&mut pos[1]).speed(0.1).prefix("Y: "))
                                    .changed();
                                changed |= ui
                                    .add(egui::DragValue::new(&mut pos[2]).speed(0.1).prefix("Z: "))
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Rotation");
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut rot[0])
                                            .speed(0.5)
                                            .prefix("X: ")
                                            .suffix("°"),
                                    )
                                    .changed();
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut rot[1])
                                            .speed(0.5)
                                            .prefix("Y: ")
                                            .suffix("°"),
                                    )
                                    .changed();
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut rot[2])
                                            .speed(0.5)
                                            .prefix("Z: ")
                                            .suffix("°"),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Scale   ");
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut scl[0]).speed(0.01).prefix("X: "),
                                    )
                                    .changed();
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut scl[1]).speed(0.01).prefix("Y: "),
                                    )
                                    .changed();
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut scl[2]).speed(0.01).prefix("Z: "),
                                    )
                                    .changed();
                            });
                        });

                    if changed {
                        if let Some(t) = world.get_mut::<Transform>(entity) {
                            t.translation = forge_math::Vec3::new(pos[0], pos[1], pos[2]);
                            t.rotation = forge_math::Quat::from_euler(
                                forge_math::EulerRot::XYZ,
                                rot[0].to_radians(),
                                rot[1].to_radians(),
                                rot[2].to_radians(),
                            );
                            t.scale = forge_math::Vec3::new(scl[0], scl[1], scl[2]);
                        }
                    }
                }

                // Camera component
                if world.has::<Camera>(entity) {
                    let mut proj_type_str = String::new();
                    let mut fov_deg = 45.0f32;

                    if let Some(cam) = world.get::<Camera>(entity) {
                        match cam.projection {
                            Projection::Perspective { fov, .. } => {
                                proj_type_str = "Perspective".to_string();
                                fov_deg = fov.to_degrees();
                            }
                            Projection::Orthographic { .. } => {
                                proj_type_str = "Orthographic".to_string();
                            }
                        }
                    }

                    let mut fov_changed = false;
                    egui::CollapsingHeader::new("Camera")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Projection:");
                                ui.label(&proj_type_str);
                            });
                            if proj_type_str == "Perspective" {
                                ui.horizontal(|ui| {
                                    ui.label("FOV");
                                    fov_changed = ui
                                        .add(
                                            egui::Slider::new(&mut fov_deg, 10.0..=120.0)
                                                .suffix("°"),
                                        )
                                        .changed();
                                });
                            }
                        });

                    if fov_changed {
                        if let Some(cam) = world.get_mut::<Camera>(entity) {
                            if let Projection::Perspective { ref mut fov, .. } = cam.projection {
                                *fov = fov_deg.to_radians();
                            }
                        }
                    }
                }

                // MeshRenderer component
                if let Some(mr) = world.get::<MeshRenderer>(entity) {
                    egui::CollapsingHeader::new("MeshRenderer")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Mesh:");
                                ui.label(&mr.mesh);
                            });
                            ui.horizontal(|ui| {
                                ui.label("Material:");
                                ui.label(mr.material.as_deref().unwrap_or("(none)"));
                            });
                        });
                }

                // DirectionalLight component
                if world.has::<DirectionalLight>(entity) {
                    let mut color = [1.0f32; 3];
                    let mut intensity = 1.0f32;
                    if let Some(dl) = world.get::<DirectionalLight>(entity) {
                        color = dl.color;
                        intensity = dl.intensity;
                    }

                    let mut light_changed = false;
                    egui::CollapsingHeader::new("DirectionalLight")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Color");
                                light_changed |= ui.color_edit_button_rgb(&mut color).changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Intensity");
                                light_changed |= ui
                                    .add(egui::DragValue::new(&mut intensity).speed(0.1))
                                    .changed();
                            });
                        });

                    if light_changed {
                        if let Some(dl) = world.get_mut::<DirectionalLight>(entity) {
                            dl.color = color;
                            dl.intensity = intensity;
                        }
                    }
                }

                // PointLight component
                if world.has::<PointLight>(entity) {
                    let mut color = [1.0f32; 3];
                    let mut intensity = 100.0f32;
                    let mut range = 20.0f32;
                    if let Some(pl) = world.get::<PointLight>(entity) {
                        color = pl.color;
                        intensity = pl.intensity;
                        range = pl.range;
                    }

                    let mut light_changed = false;
                    egui::CollapsingHeader::new("PointLight")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Color");
                                light_changed |= ui.color_edit_button_rgb(&mut color).changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Intensity");
                                light_changed |= ui
                                    .add(egui::DragValue::new(&mut intensity).speed(1.0))
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Range");
                                light_changed |= ui
                                    .add(egui::DragValue::new(&mut range).speed(0.5))
                                    .changed();
                            });
                        });

                    if light_changed {
                        if let Some(pl) = world.get_mut::<PointLight>(entity) {
                            pl.color = color;
                            pl.intensity = intensity;
                            pl.range = range;
                        }
                    }
                }

                // RigidBody component (read-only)
                if let Some(rb) = world.get::<RigidBody>(entity) {
                    egui::CollapsingHeader::new("RigidBody")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Body Type:");
                                ui.label(format!("{:?}", rb.body_type));
                            });
                            ui.horizontal(|ui| {
                                ui.label("Mass:");
                                ui.label(format!("{:.2}", rb.mass));
                            });
                        });
                }

                // Collider component (read-only)
                if let Some(col) = world.get::<Collider>(entity) {
                    egui::CollapsingHeader::new("Collider")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Shape:");
                                let shape_str = match &col.shape {
                                    ColliderShape::Ball { radius } => {
                                        format!("Ball (r={:.2})", radius)
                                    }
                                    ColliderShape::Box { half_extents } => {
                                        format!(
                                            "Box ({:.2}, {:.2}, {:.2})",
                                            half_extents.x, half_extents.y, half_extents.z
                                        )
                                    }
                                    ColliderShape::Capsule {
                                        half_height,
                                        radius,
                                    } => {
                                        format!("Capsule (h={:.2}, r={:.2})", half_height, radius)
                                    }
                                    ColliderShape::Cylinder {
                                        half_height,
                                        radius,
                                    } => {
                                        format!("Cylinder (h={:.2}, r={:.2})", half_height, radius)
                                    }
                                };
                                ui.label(shape_str);
                            });
                            ui.horizontal(|ui| {
                                ui.label("Friction:");
                                ui.label(format!("{:.2}", col.friction));
                            });
                            ui.horizontal(|ui| {
                                ui.label("Restitution:");
                                ui.label(format!("{:.2}", col.restitution));
                            });
                            if col.is_sensor {
                                ui.label("Sensor: true");
                            }
                        });
                }

                // Script component (read-only)
                if let Some(script) = world.get::<Script>(entity) {
                    egui::CollapsingHeader::new("Script")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Path:");
                                ui.label(&script.path);
                            });
                        });
                }

                ui.separator();
                ui.menu_button("Add Component", |ui| {
                    if !world.has::<RigidBody>(entity) {
                        if ui.button("RigidBody").clicked() {
                            world.insert(entity, RigidBody::default());
                            ui.close();
                        }
                    }
                    if !world.has::<Collider>(entity) {
                        if ui.button("Collider").clicked() {
                            world.insert(entity, Collider::default());
                            ui.close();
                        }
                    }
                    if !world.has::<Script>(entity) {
                        if ui.button("Script").clicked() {
                            world.insert(
                                entity,
                                Script {
                                    path: "scripts/new_script.rhai".to_string(),
                                },
                            );
                            ui.close();
                        }
                    }
                    if !world.has::<PointLight>(entity) {
                        if ui.button("PointLight").clicked() {
                            world.insert(entity, PointLight::default());
                            ui.close();
                        }
                    }
                    if !world.has::<MeshRenderer>(entity) {
                        if ui.button("MeshRenderer").clicked() {
                            world.insert(entity, MeshRenderer::new("cube"));
                            ui.close();
                        }
                    }
                });
            }
            None => {
                ui.centered_and_justified(|ui| {
                    ui.label("No entity selected");
                });
            }
        }
    }
}
