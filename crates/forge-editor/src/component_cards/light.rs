//! Light component cards (removable): DirectionalLight, PointLight, SpotLight.

use crate::component_cards::{card_body, card_header, CardAction};
use crate::theme::COMP_LIGHT;
use forge_ecs::{Entity, World};
use forge_math::Transform;
use forge_renderer::{DirectionalLight, PointLight, SpotLight};

// ---------------------------------------------------------------------------
// Sun-angle helpers (ported from inspector.rs)
// ---------------------------------------------------------------------------

/// Compute a unit sun-direction vector from azimuth and elevation in degrees.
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

/// Extract sun azimuth and elevation (degrees) from a transform's forward direction.
pub(crate) fn sun_angles_from_transform(transform: &Transform) -> (f32, f32) {
    let sun_dir = (-transform.forward()).normalize_or_zero();
    if sun_dir.length_squared() <= f32::EPSILON {
        return (0.0, 45.0);
    }

    let azimuth = sun_dir.x.atan2(sun_dir.z).to_degrees().rem_euclid(360.0);
    let elevation = sun_dir.y.clamp(-1.0, 1.0).asin().to_degrees();
    (azimuth, elevation)
}

/// Set a transform's rotation so the directional light points according to the
/// given sun azimuth and elevation (degrees).
pub(crate) fn set_directional_light_sun_angles(
    transform: &mut Transform,
    azimuth_deg: f32,
    elevation_deg: f32,
) {
    let sun_dir = sun_direction_from_angles(azimuth_deg, elevation_deg);
    let light_dir = -sun_dir;
    transform.rotation =
        forge_math::Quat::from_rotation_arc(forge_math::Vec3::NEG_Z, light_dir);
}

/// Create a default directional-light transform at the given position with
/// sensible sun angles.
#[allow(dead_code)]
pub(crate) fn default_directional_light_transform(translation: forge_math::Vec3) -> Transform {
    let mut transform = Transform::from_translation(translation);
    set_directional_light_sun_angles(&mut transform, 35.0, 50.0);
    transform
}

// ---------------------------------------------------------------------------
// DirectionalLight card
// ---------------------------------------------------------------------------

/// Render the DirectionalLight component card for the given entity.
pub fn directional_light_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    if !world.has::<DirectionalLight>(entity) {
        return;
    }

    // Read current values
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

    let (is_open, action) =
        card_header(ui, "card_dirlight", "DirectionalLight", COMP_LIGHT, true);

    if is_open {
        let mut light_changed = false;
        let mut sun_changed = false;
        card_body(ui, |ui| {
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
                "Directional lights use rotation for sky placement. \
                 Position only moves the editor handle.",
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
    }

    if action == CardAction::Remove {
        world.remove::<DirectionalLight>(entity);
    }

    ui.add_space(4.0);
}

// ---------------------------------------------------------------------------
// PointLight card
// ---------------------------------------------------------------------------

/// Render the PointLight component card for the given entity.
pub fn point_light_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    if !world.has::<PointLight>(entity) {
        return;
    }

    let mut color = [1.0f32; 3];
    let mut intensity = 100.0f32;
    let mut range = 20.0f32;

    if let Some(pl) = world.get::<PointLight>(entity) {
        color = pl.color;
        intensity = pl.intensity;
        range = pl.range;
    }

    let (is_open, action) =
        card_header(ui, "card_pointlight", "PointLight", COMP_LIGHT, true);

    if is_open {
        let mut light_changed = false;
        card_body(ui, |ui| {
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

    if action == CardAction::Remove {
        world.remove::<PointLight>(entity);
    }

    ui.add_space(4.0);
}

// ---------------------------------------------------------------------------
// SpotLight card
// ---------------------------------------------------------------------------

/// Render the SpotLight component card for the given entity.
pub fn spot_light_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    if !world.has::<SpotLight>(entity) {
        return;
    }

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

    let (is_open, action) =
        card_header(ui, "card_spotlight", "SpotLight", COMP_LIGHT, true);

    if is_open {
        let mut light_changed = false;
        card_body(ui, |ui| {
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
    }

    if action == CardAction::Remove {
        world.remove::<SpotLight>(entity);
    }

    ui.add_space(4.0);
}
