//! Inspector panel — property editor for the selected entity.

use crate::selection::SelectionState;
use forge_ecs::World;
use forge_math::Transform;
use forge_physics::{
    character_controller::CameraMode, Collider, ColliderShape, CharacterController, RigidBody,
    RigidBodyType,
};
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
const COLOR_CHARACTER: egui::Color32 = egui::Color32::from_rgb(0, 200, 200); // cyan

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

pub(crate) fn sun_direction_from_angles(azimuth_deg: f32, elevation_deg: f32) -> forge_math::Vec3 {
    let azimuth = azimuth_deg.to_radians();
    let elevation = elevation_deg.to_radians();
    let horizontal = elevation.cos();
    forge_math::Vec3::new(
        horizontal * azimuth.sin(),
        elevation.sin(),
        horizontal * azimuth.cos(),
    )
    .normalize()
}

pub(crate) fn sun_angles_from_transform(transform: &Transform) -> (f32, f32) {
    let sun_dir = (-transform.forward()).normalize_or_zero();
    if sun_dir.length_squared() <= f32::EPSILON {
        return (0.0, 45.0);
    }

    let azimuth = sun_dir.x.atan2(sun_dir.z).to_degrees().rem_euclid(360.0);
    let elevation = sun_dir.y.clamp(-1.0, 1.0).asin().to_degrees();
    (azimuth, elevation)
}

pub(crate) fn set_directional_light_sun_angles(
    transform: &mut Transform,
    azimuth_deg: f32,
    elevation_deg: f32,
) {
    let sun_dir = sun_direction_from_angles(azimuth_deg, elevation_deg);
    let light_dir = -sun_dir;
    transform.rotation = forge_math::Quat::from_rotation_arc(forge_math::Vec3::NEG_Z, light_dir);
}

pub(crate) fn default_directional_light_transform(translation: forge_math::Vec3) -> Transform {
    let mut transform = Transform::from_translation(translation);
    set_directional_light_sun_angles(&mut transform, 35.0, 50.0);
    transform
}

impl InspectorPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the inspector panel into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui, selection: &SelectionState, world: &mut World) {
        match selection.primary() {
            Some(entity) => {
                // Entity name header — editable
                let mut entity_name = world
                    .get::<EntityName>(entity)
                    .map(|n| n.0.clone())
                    .unwrap_or_else(|| format!("Entity {:?}", entity));
                let name_response = ui.text_edit_singleline(&mut entity_name);
                if name_response.changed() {
                    if let Some(n) = world.get_mut::<EntityName>(entity) {
                        n.0 = entity_name;
                    }
                }
                ui.separator();

                // ── Transform component ────────────────────────────────────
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

                // ── Camera component ───────────────────────────────────────
                if world.has::<Camera>(entity) {
                    let mut proj_type_idx: usize = 0; // 0 = Perspective, 1 = Orthographic
                    let mut fov_deg = 45.0f32;
                    let mut near = 0.1f32;
                    let mut far = 1000.0f32;
                    let mut is_active = true;
                    let mut clear_color = [0.1f32, 0.1, 0.1];
                    let mut clear_alpha = 1.0f32;
                    // Ortho fields
                    let mut ortho_left = -10.0f32;
                    let mut ortho_right = 10.0f32;
                    let mut ortho_bottom = -10.0f32;
                    let mut ortho_top = 10.0f32;

                    if let Some(cam) = world.get::<Camera>(entity) {
                        is_active = cam.is_active;
                        clear_color = [cam.clear_color[0], cam.clear_color[1], cam.clear_color[2]];
                        clear_alpha = cam.clear_color[3];
                        match cam.projection {
                            Projection::Perspective {
                                fov,
                                near: n,
                                far: f,
                            } => {
                                proj_type_idx = 0;
                                fov_deg = fov.to_degrees();
                                near = n;
                                far = f;
                            }
                            Projection::Orthographic {
                                left: l,
                                right: r,
                                bottom: b,
                                top: t,
                                near: n,
                                far: f,
                            } => {
                                proj_type_idx = 1;
                                ortho_left = l;
                                ortho_right = r;
                                ortho_bottom = b;
                                ortho_top = t;
                                near = n;
                                far = f;
                            }
                        }
                    }

                    let mut cam_changed = false;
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
                            // Active toggle
                            ui.horizontal(|ui| {
                                ui.label("Active");
                                cam_changed |= ui.checkbox(&mut is_active, "").changed();
                            });

                            // Projection type dropdown
                            let proj_label = match proj_type_idx {
                                0 => "Perspective",
                                _ => "Orthographic",
                            };
                            ui.horizontal(|ui| {
                                ui.label("Projection");
                                egui::ComboBox::from_id_salt("cam_proj_type")
                                    .selected_text(proj_label)
                                    .show_ui(ui, |ui| {
                                        cam_changed |= ui
                                            .selectable_value(&mut proj_type_idx, 0, "Perspective")
                                            .changed();
                                        cam_changed |= ui
                                            .selectable_value(&mut proj_type_idx, 1, "Orthographic")
                                            .changed();
                                    });
                            });

                            if proj_type_idx == 0 {
                                // Perspective fields
                                ui.horizontal(|ui| {
                                    ui.label("FOV");
                                    cam_changed |= ui
                                        .add(
                                            egui::Slider::new(&mut fov_deg, 10.0..=120.0)
                                                .suffix("deg"),
                                        )
                                        .changed();
                                });
                            } else {
                                // Orthographic fields
                                ui.horizontal(|ui| {
                                    ui.label("Left");
                                    cam_changed |= ui
                                        .add(egui::DragValue::new(&mut ortho_left).speed(0.1))
                                        .changed();
                                    ui.label("Right");
                                    cam_changed |= ui
                                        .add(egui::DragValue::new(&mut ortho_right).speed(0.1))
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Bottom");
                                    cam_changed |= ui
                                        .add(egui::DragValue::new(&mut ortho_bottom).speed(0.1))
                                        .changed();
                                    ui.label("Top");
                                    cam_changed |= ui
                                        .add(egui::DragValue::new(&mut ortho_top).speed(0.1))
                                        .changed();
                                });
                            }

                            ui.horizontal(|ui| {
                                ui.label("Near");
                                cam_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut near)
                                            .speed(0.01)
                                            .range(0.001..=f32::MAX),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Far");
                                cam_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut far)
                                            .speed(1.0)
                                            .range(0.01..=f32::MAX),
                                    )
                                    .changed();
                            });

                            // Clear color
                            ui.horizontal(|ui| {
                                ui.label("Clear Color");
                                cam_changed |= ui.color_edit_button_rgb(&mut clear_color).changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Clear Alpha");
                                cam_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut clear_alpha)
                                            .speed(0.01)
                                            .range(0.0..=1.0),
                                    )
                                    .changed();
                            });
                        });

                    if cam_changed {
                        if let Some(cam) = world.get_mut::<Camera>(entity) {
                            cam.is_active = is_active;
                            cam.clear_color =
                                [clear_color[0], clear_color[1], clear_color[2], clear_alpha];
                            cam.projection = if proj_type_idx == 0 {
                                Projection::Perspective {
                                    fov: fov_deg.to_radians(),
                                    near,
                                    far,
                                }
                            } else {
                                Projection::Orthographic {
                                    left: ortho_left,
                                    right: ortho_right,
                                    bottom: ortho_bottom,
                                    top: ortho_top,
                                    near,
                                    far,
                                }
                            };
                        }
                    }
                    if remove {
                        world.remove::<Camera>(entity);
                    }
                }

                // ── MeshRenderer component ─────────────────────────────────
                if world.has::<MeshRenderer>(entity) {
                    let mut mesh_name = String::new();
                    let mut mat_name = String::new();
                    if let Some(mr) = world.get::<MeshRenderer>(entity) {
                        mesh_name = mr.mesh.clone();
                        mat_name = mr.material.clone().unwrap_or_default();
                    }

                    let mut mesh_changed = false;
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
                                ui.label("Mesh");
                                mesh_changed |= ui.text_edit_singleline(&mut mesh_name).changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Material");
                                mesh_changed |= ui.text_edit_singleline(&mut mat_name).changed();
                            });
                        });

                    if mesh_changed {
                        if let Some(mr) = world.get_mut::<MeshRenderer>(entity) {
                            mr.mesh = mesh_name;
                            mr.material = if mat_name.is_empty() {
                                None
                            } else {
                                Some(mat_name)
                            };
                        }
                    }
                    if remove {
                        world.remove::<MeshRenderer>(entity);
                    }
                }

                // ── DirectionalLight component ─────────────────────────────
                if world.has::<DirectionalLight>(entity) {
                    let mut color = [1.0f32; 3];
                    let mut intensity = 1.0f32;
                    let mut shadows = true;
                    let mut sun_azimuth = 0.0f32;
                    let mut sun_elevation = 45.0f32;
                    if let Some(dl) = world.get::<DirectionalLight>(entity) {
                        color = dl.color;
                        intensity = dl.intensity;
                        shadows = dl.shadows;
                    }
                    if let Some(transform) = world.get::<Transform>(entity) {
                        (sun_azimuth, sun_elevation) = sun_angles_from_transform(transform);
                    }

                    let mut light_changed = false;
                    let mut sun_changed = false;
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
                            ui.horizontal(|ui| {
                                ui.label("Shadows");
                                light_changed |= ui.checkbox(&mut shadows, "").changed();
                            });
                            ui.separator();
                            ui.label("Sun Position");
                            ui.small(
                                "Directional lights use rotation for sky placement. Position only moves the editor handle.",
                            );
                            ui.horizontal(|ui| {
                                ui.label("Azimuth");
                                sun_changed |= ui
                                    .add(
                                        egui::Slider::new(&mut sun_azimuth, 0.0..=360.0)
                                            .suffix(" deg"),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Elevation");
                                sun_changed |= ui
                                    .add(
                                        egui::Slider::new(&mut sun_elevation, -90.0..=90.0)
                                            .suffix(" deg"),
                                    )
                                    .changed();
                            });
                        });

                    if light_changed {
                        if let Some(dl) = world.get_mut::<DirectionalLight>(entity) {
                            dl.color = color;
                            dl.intensity = intensity;
                            dl.shadows = shadows;
                        }
                    }
                    if sun_changed {
                        if let Some(transform) = world.get_mut::<Transform>(entity) {
                            set_directional_light_sun_angles(transform, sun_azimuth, sun_elevation);
                        }
                    }
                    if remove {
                        world.remove::<DirectionalLight>(entity);
                    }
                }

                // ── PointLight component ───────────────────────────────────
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

                // ── SpotLight component ────────────────────────────────────
                if world.has::<SpotLight>(entity) {
                    let mut color = [1.0f32; 3];
                    let mut intensity = 200.0f32;
                    let mut range = 30.0f32;
                    let mut inner_angle_deg = 30.0f32;
                    let mut outer_angle_deg = 45.0f32;
                    if let Some(sl) = world.get::<SpotLight>(entity) {
                        color = sl.color;
                        intensity = sl.intensity;
                        range = sl.range;
                        inner_angle_deg = sl.inner_angle.to_degrees();
                        outer_angle_deg = sl.outer_angle.to_degrees();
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
                            ui.horizontal(|ui| {
                                ui.label("Inner Angle");
                                light_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut inner_angle_deg)
                                            .speed(0.5)
                                            .range(0.0..=180.0)
                                            .suffix("deg"),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Outer Angle");
                                light_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut outer_angle_deg)
                                            .speed(0.5)
                                            .range(0.0..=180.0)
                                            .suffix("deg"),
                                    )
                                    .changed();
                            });
                        });

                    if light_changed {
                        if let Some(sl) = world.get_mut::<SpotLight>(entity) {
                            sl.color = color;
                            sl.intensity = intensity;
                            sl.range = range;
                            sl.inner_angle = inner_angle_deg.to_radians();
                            sl.outer_angle = outer_angle_deg.to_radians();
                        }
                    }
                    if remove {
                        world.remove::<SpotLight>(entity);
                    }
                }

                // ── RigidBody component ────────────────────────────────────
                if world.has::<RigidBody>(entity) {
                    let mut body_type_idx: usize = 0;
                    let mut mass = 1.0f32;
                    let mut linear_damping = 0.0f32;
                    let mut angular_damping = 0.0f32;
                    let mut gravity_scale = 1.0f32;

                    if let Some(rb) = world.get::<RigidBody>(entity) {
                        body_type_idx = match rb.body_type {
                            RigidBodyType::Dynamic => 0,
                            RigidBodyType::Fixed => 1,
                            RigidBodyType::KinematicPositionBased => 2,
                            RigidBodyType::KinematicVelocityBased => 3,
                        };
                        mass = rb.mass;
                        linear_damping = rb.linear_damping;
                        angular_damping = rb.angular_damping;
                        gravity_scale = rb.gravity_scale;
                    }

                    let mut rb_changed = false;
                    let mut remove = false;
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
                            // Body type dropdown
                            let body_type_label = match body_type_idx {
                                0 => "Dynamic",
                                1 => "Fixed",
                                2 => "KinematicPosition",
                                3 => "KinematicVelocity",
                                _ => "Unknown",
                            };
                            ui.horizontal(|ui| {
                                ui.label("Body Type");
                                egui::ComboBox::from_id_salt("rb_body_type")
                                    .selected_text(body_type_label)
                                    .show_ui(ui, |ui| {
                                        rb_changed |= ui
                                            .selectable_value(&mut body_type_idx, 0, "Dynamic")
                                            .changed();
                                        rb_changed |= ui
                                            .selectable_value(&mut body_type_idx, 1, "Fixed")
                                            .changed();
                                        rb_changed |= ui
                                            .selectable_value(
                                                &mut body_type_idx,
                                                2,
                                                "KinematicPosition",
                                            )
                                            .changed();
                                        rb_changed |= ui
                                            .selectable_value(
                                                &mut body_type_idx,
                                                3,
                                                "KinematicVelocity",
                                            )
                                            .changed();
                                    });
                            });
                            ui.horizontal(|ui| {
                                ui.label("Mass");
                                rb_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut mass)
                                            .speed(0.1)
                                            .range(0.0..=f32::MAX),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Linear Damping");
                                rb_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut linear_damping)
                                            .speed(0.01)
                                            .range(0.0..=f32::MAX),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Angular Damping");
                                rb_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut angular_damping)
                                            .speed(0.01)
                                            .range(0.0..=f32::MAX),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Gravity Scale");
                                rb_changed |= ui
                                    .add(egui::DragValue::new(&mut gravity_scale).speed(0.01))
                                    .changed();
                            });
                        });

                    if rb_changed {
                        if let Some(rb) = world.get_mut::<RigidBody>(entity) {
                            rb.body_type = match body_type_idx {
                                0 => RigidBodyType::Dynamic,
                                1 => RigidBodyType::Fixed,
                                2 => RigidBodyType::KinematicPositionBased,
                                3 => RigidBodyType::KinematicVelocityBased,
                                _ => RigidBodyType::Dynamic,
                            };
                            rb.mass = mass;
                            rb.linear_damping = linear_damping;
                            rb.angular_damping = angular_damping;
                            rb.gravity_scale = gravity_scale;
                        }
                    }
                    if remove {
                        world.remove::<RigidBody>(entity);
                    }
                }

                // ── Collider component ─────────────────────────────────────
                if world.has::<Collider>(entity) {
                    let mut shape_type_idx: usize = 0; // 0=Ball, 1=Box, 2=Capsule, 3=Cylinder
                    let mut ball_radius = 0.5f32;
                    let mut box_half = [0.5f32; 3];
                    let mut capsule_half_height = 0.5f32;
                    let mut capsule_radius = 0.5f32;
                    let mut cylinder_half_height = 0.5f32;
                    let mut cylinder_radius = 0.5f32;
                    let mut friction = 0.5f32;
                    let mut restitution = 0.0f32;
                    let mut is_sensor = false;

                    if let Some(col) = world.get::<Collider>(entity) {
                        friction = col.friction;
                        restitution = col.restitution;
                        is_sensor = col.is_sensor;
                        match &col.shape {
                            ColliderShape::Ball { radius } => {
                                shape_type_idx = 0;
                                ball_radius = *radius;
                            }
                            ColliderShape::Box { half_extents } => {
                                shape_type_idx = 1;
                                box_half = [half_extents.x, half_extents.y, half_extents.z];
                            }
                            ColliderShape::Capsule {
                                half_height,
                                radius,
                            } => {
                                shape_type_idx = 2;
                                capsule_half_height = *half_height;
                                capsule_radius = *radius;
                            }
                            ColliderShape::Cylinder {
                                half_height,
                                radius,
                            } => {
                                shape_type_idx = 3;
                                cylinder_half_height = *half_height;
                                cylinder_radius = *radius;
                            }
                        }
                    }

                    let mut col_changed = false;
                    let mut remove = false;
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
                            // Shape type dropdown
                            let shape_label = match shape_type_idx {
                                0 => "Ball",
                                1 => "Box",
                                2 => "Capsule",
                                3 => "Cylinder",
                                _ => "Unknown",
                            };
                            ui.horizontal(|ui| {
                                ui.label("Shape");
                                egui::ComboBox::from_id_salt("col_shape_type")
                                    .selected_text(shape_label)
                                    .show_ui(ui, |ui| {
                                        col_changed |= ui
                                            .selectable_value(&mut shape_type_idx, 0, "Ball")
                                            .changed();
                                        col_changed |= ui
                                            .selectable_value(&mut shape_type_idx, 1, "Box")
                                            .changed();
                                        col_changed |= ui
                                            .selectable_value(&mut shape_type_idx, 2, "Capsule")
                                            .changed();
                                        col_changed |= ui
                                            .selectable_value(&mut shape_type_idx, 3, "Cylinder")
                                            .changed();
                                    });
                            });

                            // Shape-specific parameters
                            match shape_type_idx {
                                0 => {
                                    // Ball
                                    ui.horizontal(|ui| {
                                        ui.label("Radius");
                                        col_changed |= ui
                                            .add(
                                                egui::DragValue::new(&mut ball_radius)
                                                    .speed(0.01)
                                                    .range(0.001..=f32::MAX),
                                            )
                                            .changed();
                                    });
                                }
                                1 => {
                                    // Box
                                    col_changed |=
                                        vec3_row(ui, "Half Extents", &mut box_half, 0.01);
                                }
                                2 => {
                                    // Capsule
                                    ui.horizontal(|ui| {
                                        ui.label("Half Height");
                                        col_changed |= ui
                                            .add(
                                                egui::DragValue::new(&mut capsule_half_height)
                                                    .speed(0.01)
                                                    .range(0.001..=f32::MAX),
                                            )
                                            .changed();
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Radius");
                                        col_changed |= ui
                                            .add(
                                                egui::DragValue::new(&mut capsule_radius)
                                                    .speed(0.01)
                                                    .range(0.001..=f32::MAX),
                                            )
                                            .changed();
                                    });
                                }
                                3 => {
                                    // Cylinder
                                    ui.horizontal(|ui| {
                                        ui.label("Half Height");
                                        col_changed |= ui
                                            .add(
                                                egui::DragValue::new(&mut cylinder_half_height)
                                                    .speed(0.01)
                                                    .range(0.001..=f32::MAX),
                                            )
                                            .changed();
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Radius");
                                        col_changed |= ui
                                            .add(
                                                egui::DragValue::new(&mut cylinder_radius)
                                                    .speed(0.01)
                                                    .range(0.001..=f32::MAX),
                                            )
                                            .changed();
                                    });
                                }
                                _ => {}
                            }

                            ui.horizontal(|ui| {
                                ui.label("Friction");
                                col_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut friction)
                                            .speed(0.01)
                                            .range(0.0..=f32::MAX),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Restitution");
                                col_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut restitution)
                                            .speed(0.01)
                                            .range(0.0..=1.0),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Is Sensor");
                                col_changed |= ui.checkbox(&mut is_sensor, "").changed();
                            });
                        });

                    if col_changed {
                        if let Some(col) = world.get_mut::<Collider>(entity) {
                            col.shape = match shape_type_idx {
                                0 => ColliderShape::Ball {
                                    radius: ball_radius,
                                },
                                1 => ColliderShape::Box {
                                    half_extents: forge_math::Vec3::new(
                                        box_half[0],
                                        box_half[1],
                                        box_half[2],
                                    ),
                                },
                                2 => ColliderShape::Capsule {
                                    half_height: capsule_half_height,
                                    radius: capsule_radius,
                                },
                                3 => ColliderShape::Cylinder {
                                    half_height: cylinder_half_height,
                                    radius: cylinder_radius,
                                },
                                _ => col.shape.clone(),
                            };
                            col.friction = friction;
                            col.restitution = restitution;
                            col.is_sensor = is_sensor;
                        }
                    }
                    if remove {
                        world.remove::<Collider>(entity);
                    }
                }

                // ── Script component ───────────────────────────────────────
                if world.has::<Script>(entity) {
                    let mut script_path = String::new();
                    if let Some(script) = world.get::<Script>(entity) {
                        script_path = script.path.clone();
                    }

                    let mut script_changed = false;
                    let mut remove = false;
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
                                ui.label("Path");
                                script_changed |=
                                    ui.text_edit_singleline(&mut script_path).changed();
                                if ui.small_button("Browse...").clicked() {
                                    // TODO: Open file dialog to pick .rhai script
                                }
                            });
                        });

                    if script_changed {
                        if let Some(script) = world.get_mut::<Script>(entity) {
                            script.path = script_path;
                        }
                    }
                    if remove {
                        world.remove::<Script>(entity);
                    }
                }

                // ── CharacterController component ───────────────────────
                if world.has::<CharacterController>(entity) {
                    let mut move_speed = 6.0f32;
                    let mut sprint_multiplier = 1.8f32;
                    let mut crouch_multiplier = 0.4f32;
                    let mut jump_force = 8.0f32;
                    let mut air_control = 0.3f32;
                    let mut ground_ray_length = 0.15f32;
                    let mut max_slope_angle = 45.0f32;
                    let mut camera_mode_idx: usize = 0; // 0 = FirstPerson, 1 = ThirdPerson
                    let mut mouse_sensitivity = 0.003f32;
                    let mut pitch_min_deg = -89.0f32;
                    let mut pitch_max_deg = 89.0f32;
                    let mut camera_distance = 5.0f32;
                    let mut camera_height_offset = 1.5f32;

                    if let Some(cc) = world.get::<CharacterController>(entity) {
                        move_speed = cc.move_speed;
                        sprint_multiplier = cc.sprint_multiplier;
                        crouch_multiplier = cc.crouch_multiplier;
                        jump_force = cc.jump_force;
                        air_control = cc.air_control;
                        ground_ray_length = cc.ground_ray_length;
                        max_slope_angle = cc.max_slope_angle;
                        camera_mode_idx = match cc.camera_mode {
                            CameraMode::FirstPerson => 0,
                            CameraMode::ThirdPerson => 1,
                        };
                        mouse_sensitivity = cc.mouse_sensitivity;
                        pitch_min_deg = cc.pitch_min.to_degrees();
                        pitch_max_deg = cc.pitch_max.to_degrees();
                        camera_distance = cc.camera_distance;
                        camera_height_offset = cc.camera_height_offset;
                    }

                    let mut cc_changed = false;
                    let mut remove = false;
                    ui.horizontal(|ui| {
                        ui.colored_label(COLOR_CHARACTER, "*");
                        ui.strong("CharacterController");
                        if ui.small_button("x").clicked() {
                            remove = true;
                        }
                    });
                    egui::CollapsingHeader::new("CharacterController")
                        .id_salt("character_controller_section")
                        .default_open(true)
                        .show(ui, |ui| {
                            // -- Movement --
                            ui.label("Movement");
                            ui.horizontal(|ui| {
                                ui.label("Move Speed");
                                cc_changed |= ui
                                    .add(
                                        egui::Slider::new(&mut move_speed, 0.1..=50.0)
                                            .logarithmic(true),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Sprint Multiplier");
                                cc_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut sprint_multiplier)
                                            .speed(0.01)
                                            .range(1.0..=5.0),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Crouch Multiplier");
                                cc_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut crouch_multiplier)
                                            .speed(0.01)
                                            .range(0.01..=1.0),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Jump Force");
                                cc_changed |= ui
                                    .add(
                                        egui::Slider::new(&mut jump_force, 0.0..=30.0),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Air Control");
                                cc_changed |= ui
                                    .add(
                                        egui::Slider::new(&mut air_control, 0.0..=1.0),
                                    )
                                    .changed();
                            });

                            ui.separator();

                            // -- Ground Detection --
                            ui.label("Ground Detection");
                            ui.horizontal(|ui| {
                                ui.label("Ground Ray Length");
                                cc_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut ground_ray_length)
                                            .speed(0.01)
                                            .range(0.01..=2.0),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Max Slope Angle");
                                cc_changed |= ui
                                    .add(
                                        egui::Slider::new(&mut max_slope_angle, 0.0..=90.0)
                                            .suffix(" deg"),
                                    )
                                    .changed();
                            });

                            ui.separator();

                            // -- Camera --
                            ui.label("Camera");
                            let cam_mode_label = match camera_mode_idx {
                                0 => "FirstPerson",
                                _ => "ThirdPerson",
                            };
                            ui.horizontal(|ui| {
                                ui.label("Camera Mode");
                                egui::ComboBox::from_id_salt("cc_camera_mode")
                                    .selected_text(cam_mode_label)
                                    .show_ui(ui, |ui| {
                                        cc_changed |= ui
                                            .selectable_value(
                                                &mut camera_mode_idx,
                                                0,
                                                "FirstPerson",
                                            )
                                            .changed();
                                        cc_changed |= ui
                                            .selectable_value(
                                                &mut camera_mode_idx,
                                                1,
                                                "ThirdPerson",
                                            )
                                            .changed();
                                    });
                            });
                            ui.horizontal(|ui| {
                                ui.label("Mouse Sensitivity");
                                cc_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut mouse_sensitivity)
                                            .speed(0.0001)
                                            .range(0.0001..=0.05),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Pitch Min");
                                cc_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut pitch_min_deg)
                                            .speed(0.5)
                                            .range(-90.0..=0.0)
                                            .suffix(" deg"),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label("Pitch Max");
                                cc_changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut pitch_max_deg)
                                            .speed(0.5)
                                            .range(0.0..=90.0)
                                            .suffix(" deg"),
                                    )
                                    .changed();
                            });

                            // Third-person specific fields
                            if camera_mode_idx == 1 {
                                ui.horizontal(|ui| {
                                    ui.label("Camera Distance");
                                    cc_changed |= ui
                                        .add(
                                            egui::Slider::new(&mut camera_distance, 1.0..=20.0),
                                        )
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Camera Height Offset");
                                    cc_changed |= ui
                                        .add(
                                            egui::DragValue::new(&mut camera_height_offset)
                                                .speed(0.05)
                                                .range(0.0..=5.0),
                                        )
                                        .changed();
                                });
                            }

                            // Runtime state (read-only)
                            if let Some(cc) = world.get::<CharacterController>(entity) {
                                ui.separator();
                                ui.label("Runtime State (read-only)");
                                ui.horizontal(|ui| {
                                    ui.label("Grounded:");
                                    ui.label(if cc.is_grounded { "Yes" } else { "No" });
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Sprinting:");
                                    ui.label(if cc.is_sprinting { "Yes" } else { "No" });
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Crouching:");
                                    ui.label(if cc.is_crouching { "Yes" } else { "No" });
                                });
                            }
                        });

                    if cc_changed {
                        if let Some(cc) = world.get_mut::<CharacterController>(entity) {
                            cc.move_speed = move_speed;
                            cc.sprint_multiplier = sprint_multiplier;
                            cc.crouch_multiplier = crouch_multiplier;
                            cc.jump_force = jump_force;
                            cc.air_control = air_control;
                            cc.ground_ray_length = ground_ray_length;
                            cc.max_slope_angle = max_slope_angle;
                            cc.camera_mode = match camera_mode_idx {
                                0 => CameraMode::FirstPerson,
                                _ => CameraMode::ThirdPerson,
                            };
                            cc.mouse_sensitivity = mouse_sensitivity;
                            cc.pitch_min = pitch_min_deg.to_radians();
                            cc.pitch_max = pitch_max_deg.to_radians();
                            cc.camera_distance = camera_distance;
                            cc.camera_height_offset = camera_height_offset;
                        }
                    }
                    if remove {
                        world.remove::<CharacterController>(entity);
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
                    if !world.has::<CharacterController>(entity)
                        && ui.button("CharacterController").clicked()
                    {
                        world.insert(entity, CharacterController::default());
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

#[cfg(test)]
mod tests {
    use super::{
        default_directional_light_transform, set_directional_light_sun_angles,
        sun_angles_from_transform, sun_direction_from_angles,
    };

    #[test]
    fn sun_angles_round_trip_through_transform_rotation() {
        let mut transform = forge_math::Transform::default();
        set_directional_light_sun_angles(&mut transform, 140.0, 35.0);

        let (azimuth, elevation) = sun_angles_from_transform(&transform);
        assert!((azimuth - 140.0).abs() < 0.01);
        assert!((elevation - 35.0).abs() < 0.01);
    }

    #[test]
    fn default_directional_light_points_down_from_sky() {
        let transform = default_directional_light_transform(forge_math::Vec3::new(0.0, 10.0, 0.0));
        let sun_direction = -transform.forward();
        let expected = sun_direction_from_angles(35.0, 50.0);

        assert!(sun_direction.y > 0.0);
        assert!(sun_direction.distance(expected) < 0.0001);
    }
}
