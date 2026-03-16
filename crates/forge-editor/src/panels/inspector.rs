//! Inspector panel — property editor for the selected entity.

use crate::selection::SelectionState;
use forge_ecs::World;
use forge_math::Transform;
use forge_physics::{Collider, ColliderShape, RigidBody};
use forge_renderer::{Camera, DirectionalLight, MeshRenderer, PointLight, Projection, SpotLight};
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

// Section dot colors
const COLOR_TRANSFORM: egui::Color32 = egui::Color32::from_rgb(79, 140, 255); // blue
const COLOR_LIGHT: egui::Color32 = egui::Color32::from_rgb(255, 200, 60); // yellow
const COLOR_PHYSICS: egui::Color32 = egui::Color32::from_rgb(80, 200, 120); // green
const COLOR_SCRIPT: egui::Color32 = egui::Color32::from_rgb(255, 140, 50); // orange
const COLOR_CAMERA: egui::Color32 = egui::Color32::from_rgb(160, 120, 255); // purple
const COLOR_MESH: egui::Color32 = egui::Color32::from_rgb(200, 200, 200); // gray

// XYZ label colors
const X_COLOR: egui::Color32 = egui::Color32::from_rgb(230, 80, 80);
const Y_COLOR: egui::Color32 = egui::Color32::from_rgb(80, 200, 80);
const Z_COLOR: egui::Color32 = egui::Color32::from_rgb(80, 130, 230);

fn vec3_row(ui: &mut egui::Ui, label: &str, vals: &mut [f32; 3], speed: f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        ui.colored_label(X_COLOR, "X");
        changed |= ui
            .add(egui::DragValue::new(&mut vals[0]).speed(speed))
            .changed();
        ui.colored_label(Y_COLOR, "Y");
        changed |= ui
            .add(egui::DragValue::new(&mut vals[1]).speed(speed))
            .changed();
        ui.colored_label(Z_COLOR, "Z");
        changed |= ui
            .add(egui::DragValue::new(&mut vals[2]).speed(speed))
            .changed();
    });
    changed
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

                    ui.horizontal(|ui| {
                        ui.colored_label(COLOR_TRANSFORM, "*");
                        ui.strong("Transform");
                    });
                    egui::CollapsingHeader::new("Transform")
                        .id_salt("transform_section")
                        .default_open(true)
                        .show(ui, |ui| {
                            changed |= vec3_row(ui, "Position", &mut pos, 0.01);
                            changed |= vec3_row(ui, "Rotation", &mut rot, 0.5);
                            changed |= vec3_row(ui, "Scale   ", &mut scl, 0.01);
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
                    let mut remove = false;
                    ui.horizontal(|ui| {
                        ui.colored_label(COLOR_CAMERA, "*");
                        ui.strong("Camera");
                        if ui.small_button("x").clicked() {
                            remove = true;
                        }
                    });
                    egui::CollapsingHeader::new("Camera")
                        .id_salt("camera_section")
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
                                                .suffix("deg"),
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
                    if remove {
                        world.remove::<Camera>(entity);
                    }
                }

                // MeshRenderer component
                if world.has::<MeshRenderer>(entity) {
                    let mesh_name;
                    let mat_name;
                    if let Some(mr) = world.get::<MeshRenderer>(entity) {
                        mesh_name = mr.mesh.clone();
                        mat_name = mr.material.clone().unwrap_or_default();
                    } else {
                        mesh_name = String::new();
                        mat_name = String::new();
                    }

                    let mut remove = false;
                    ui.horizontal(|ui| {
                        ui.colored_label(COLOR_MESH, "*");
                        ui.strong("MeshRenderer");
                        if ui.small_button("x").clicked() {
                            remove = true;
                        }
                    });
                    egui::CollapsingHeader::new("MeshRenderer")
                        .id_salt("mesh_section")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Mesh:");
                                ui.label(&mesh_name);
                            });
                            ui.horizontal(|ui| {
                                ui.label("Material:");
                                ui.label(if mat_name.is_empty() {
                                    "(none)"
                                } else {
                                    &mat_name
                                });
                            });
                        });
                    if remove {
                        world.remove::<MeshRenderer>(entity);
                    }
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
                    let mut remove = false;
                    ui.horizontal(|ui| {
                        ui.colored_label(COLOR_LIGHT, "*");
                        ui.strong("DirectionalLight");
                        if ui.small_button("x").clicked() {
                            remove = true;
                        }
                    });
                    egui::CollapsingHeader::new("DirectionalLight")
                        .id_salt("dirlight_section")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Color");
                                light_changed |= ui.color_edit_button_rgb(&mut color).changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Intensity");
                                light_changed |= ui
                                    .add(egui::DragValue::new(&mut intensity).speed(0.01))
                                    .changed();
                            });
                        });

                    if light_changed {
                        if let Some(dl) = world.get_mut::<DirectionalLight>(entity) {
                            dl.color = color;
                            dl.intensity = intensity;
                        }
                    }
                    if remove {
                        world.remove::<DirectionalLight>(entity);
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
                    let mut remove = false;
                    ui.horizontal(|ui| {
                        ui.colored_label(COLOR_LIGHT, "*");
                        ui.strong("PointLight");
                        if ui.small_button("x").clicked() {
                            remove = true;
                        }
                    });
                    egui::CollapsingHeader::new("PointLight")
                        .id_salt("pointlight_section")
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
                    if remove {
                        world.remove::<PointLight>(entity);
                    }
                }

                // SpotLight component
                if world.has::<SpotLight>(entity) {
                    let mut color = [1.0f32; 3];
                    let mut intensity = 200.0f32;
                    let mut range = 30.0f32;
                    if let Some(sl) = world.get::<SpotLight>(entity) {
                        color = sl.color;
                        intensity = sl.intensity;
                        range = sl.range;
                    }

                    let mut light_changed = false;
                    let mut remove = false;
                    ui.horizontal(|ui| {
                        ui.colored_label(COLOR_LIGHT, "*");
                        ui.strong("SpotLight");
                        if ui.small_button("x").clicked() {
                            remove = true;
                        }
                    });
                    egui::CollapsingHeader::new("SpotLight")
                        .id_salt("spotlight_section")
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
                        if let Some(sl) = world.get_mut::<SpotLight>(entity) {
                            sl.color = color;
                            sl.intensity = intensity;
                            sl.range = range;
                        }
                    }
                    if remove {
                        world.remove::<SpotLight>(entity);
                    }
                }

                // RigidBody component
                if world.has::<RigidBody>(entity) {
                    let mut remove = false;
                    let body_type_str;
                    let mass_str;
                    if let Some(rb) = world.get::<RigidBody>(entity) {
                        body_type_str = format!("{:?}", rb.body_type);
                        mass_str = format!("{:.2}", rb.mass);
                    } else {
                        body_type_str = String::new();
                        mass_str = String::new();
                    }

                    ui.horizontal(|ui| {
                        ui.colored_label(COLOR_PHYSICS, "*");
                        ui.strong("RigidBody");
                        if ui.small_button("x").clicked() {
                            remove = true;
                        }
                    });
                    egui::CollapsingHeader::new("RigidBody")
                        .id_salt("rigidbody_section")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Body Type:");
                                ui.label(&body_type_str);
                            });
                            ui.horizontal(|ui| {
                                ui.label("Mass:");
                                ui.label(&mass_str);
                            });
                        });
                    if remove {
                        world.remove::<RigidBody>(entity);
                    }
                }

                // Collider component
                if world.has::<Collider>(entity) {
                    let mut remove = false;
                    let shape_str;
                    let friction_str;
                    let restitution_str;
                    let is_sensor;
                    if let Some(col) = world.get::<Collider>(entity) {
                        shape_str = match &col.shape {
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
                        friction_str = format!("{:.2}", col.friction);
                        restitution_str = format!("{:.2}", col.restitution);
                        is_sensor = col.is_sensor;
                    } else {
                        shape_str = String::new();
                        friction_str = String::new();
                        restitution_str = String::new();
                        is_sensor = false;
                    }

                    ui.horizontal(|ui| {
                        ui.colored_label(COLOR_PHYSICS, "*");
                        ui.strong("Collider");
                        if ui.small_button("x").clicked() {
                            remove = true;
                        }
                    });
                    egui::CollapsingHeader::new("Collider")
                        .id_salt("collider_section")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Shape:");
                                ui.label(&shape_str);
                            });
                            ui.horizontal(|ui| {
                                ui.label("Friction:");
                                ui.label(&friction_str);
                            });
                            ui.horizontal(|ui| {
                                ui.label("Restitution:");
                                ui.label(&restitution_str);
                            });
                            if is_sensor {
                                ui.label("Sensor: true");
                            }
                        });
                    if remove {
                        world.remove::<Collider>(entity);
                    }
                }

                // Script component
                if world.has::<Script>(entity) {
                    let mut remove = false;
                    let script_path;
                    if let Some(script) = world.get::<Script>(entity) {
                        script_path = script.path.clone();
                    } else {
                        script_path = String::new();
                    }

                    ui.horizontal(|ui| {
                        ui.colored_label(COLOR_SCRIPT, "*");
                        ui.strong("Script");
                        if ui.small_button("x").clicked() {
                            remove = true;
                        }
                    });
                    egui::CollapsingHeader::new("Script")
                        .id_salt("script_section")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Path:");
                                ui.label(&script_path);
                            });
                        });
                    if remove {
                        world.remove::<Script>(entity);
                    }
                }

                ui.separator();
                ui.menu_button("Add Component", |ui| {
                    if !world.has::<MeshRenderer>(entity) && ui.button("MeshRenderer").clicked() {
                        world.insert(entity, MeshRenderer::new("cube"));
                        ui.close();
                    }
                    if !world.has::<Camera>(entity) && ui.button("Camera").clicked() {
                        world.insert(entity, Camera::default());
                        ui.close();
                    }
                    if !world.has::<DirectionalLight>(entity)
                        && ui.button("DirectionalLight").clicked()
                    {
                        world.insert(entity, DirectionalLight::default());
                        ui.close();
                    }
                    if !world.has::<PointLight>(entity) && ui.button("PointLight").clicked() {
                        world.insert(entity, PointLight::default());
                        ui.close();
                    }
                    if !world.has::<SpotLight>(entity) && ui.button("SpotLight").clicked() {
                        world.insert(entity, SpotLight::default());
                        ui.close();
                    }
                    if !world.has::<RigidBody>(entity) && ui.button("RigidBody").clicked() {
                        world.insert(entity, RigidBody::default());
                        ui.close();
                    }
                    if !world.has::<Collider>(entity) && ui.button("Collider").clicked() {
                        world.insert(entity, Collider::default());
                        ui.close();
                    }
                    if !world.has::<Script>(entity) && ui.button("Script").clicked() {
                        world.insert(
                            entity,
                            Script {
                                path: "scripts/new_script.rhai".to_string(),
                            },
                        );
                        ui.close();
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
