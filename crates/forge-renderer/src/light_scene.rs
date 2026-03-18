//! CPU-side light extraction and packing helpers.

use forge_ecs::{Entity, QueryState, World};
use forge_math::Transform;
use glam::Vec3;
use tracing::warn;

use crate::light::{AmbientLight, DirectionalLight, PointLight, SpotLight};
use crate::light_buffer::{GpuLight, LightBufferData, MAX_LIGHTS};

const DIRECTIONAL_LIGHT_TYPE: f32 = 0.0;
const POINT_LIGHT_TYPE: f32 = 1.0;
const SPOT_LIGHT_TYPE: f32 = 2.0;

fn normalize_or_default(direction: Vec3, fallback: Vec3) -> Vec3 {
    let length_sq = direction.length_squared();
    if length_sq > 0.0 {
        direction / length_sq.sqrt()
    } else {
        fallback
    }
}

fn pack_directional_light(light: &DirectionalLight, transform: &Transform) -> GpuLight {
    let direction = normalize_or_default(transform.forward(), Vec3::NEG_Z);
    GpuLight {
        position_range: [0.0, 0.0, 0.0, 0.0],
        direction_type: [
            direction.x,
            direction.y,
            direction.z,
            DIRECTIONAL_LIGHT_TYPE,
        ],
        color_intensity: [
            light.color[0],
            light.color[1],
            light.color[2],
            light.intensity,
        ],
        spot_params: [0.0; 4],
    }
}

fn pack_point_light(light: &PointLight, transform: &Transform) -> GpuLight {
    let position = transform.translation;
    GpuLight {
        position_range: [position.x, position.y, position.z, light.range],
        direction_type: [0.0, 0.0, 0.0, POINT_LIGHT_TYPE],
        color_intensity: [
            light.color[0],
            light.color[1],
            light.color[2],
            light.intensity,
        ],
        spot_params: [0.0; 4],
    }
}

fn pack_spot_light(light: &SpotLight, transform: &Transform) -> GpuLight {
    let position = transform.translation;
    let direction = normalize_or_default(transform.forward(), Vec3::NEG_Z);
    GpuLight {
        position_range: [position.x, position.y, position.z, light.range],
        direction_type: [direction.x, direction.y, direction.z, SPOT_LIGHT_TYPE],
        color_intensity: [
            light.color[0],
            light.color[1],
            light.color[2],
            light.intensity,
        ],
        spot_params: [light.inner_angle.cos(), light.outer_angle.cos(), -1.0, 0.0],
    }
}

fn pack_light_slot(buffer: &mut LightBufferData, slot: usize, light: GpuLight, light_type: f32) {
    buffer.lights[slot] = light;
    match light_type {
        DIRECTIONAL_LIGHT_TYPE => buffer.header.directional_count += 1,
        POINT_LIGHT_TYPE => buffer.header.point_count += 1,
        SPOT_LIGHT_TYPE => buffer.header.spot_count += 1,
        _ => {}
    }
    buffer.header.total_count += 1;
}

/// Returns the combined ambient light term from the ECS world.
///
/// The returned vector uses `rgb = combined color` and `a = combined intensity`,
/// preserving the sum of all ambient contributions as `rgb * a`.
pub fn extract_ambient_light(world: &World) -> [f32; 4] {
    let mut query = QueryState::<&AmbientLight>::new(world);
    let ambient_lights = query.collect(world);

    let mut weighted_color = Vec3::ZERO;
    let mut total_intensity = 0.0f32;

    for light in ambient_lights {
        let intensity = light.intensity.max(0.0);
        let color = Vec3::new(light.color[0], light.color[1], light.color[2]);
        weighted_color += color * intensity;
        total_intensity += intensity;
    }

    if total_intensity > 0.0 {
        let color = weighted_color / total_intensity;
        [color.x, color.y, color.z, total_intensity]
    } else {
        [0.0; 4]
    }
}

/// Builds the packed light buffer used by the renderer's GPU upload path.
pub fn build_light_buffer(world: &World) -> LightBufferData {
    let mut buffer = LightBufferData::default();
    let mut slot = 0usize;
    let mut truncated = false;

    let mut directional =
        QueryState::<(Entity, &DirectionalLight, &Transform)>::new(world).collect(world);
    directional.sort_by_key(|(entity, ..)| *entity);
    for (_, light, transform) in directional {
        if slot >= MAX_LIGHTS {
            truncated = true;
            break;
        }
        pack_light_slot(
            &mut buffer,
            slot,
            pack_directional_light(light, transform),
            DIRECTIONAL_LIGHT_TYPE,
        );
        slot += 1;
    }

    if slot < MAX_LIGHTS {
        let mut point = QueryState::<(Entity, &PointLight, &Transform)>::new(world).collect(world);
        point.sort_by_key(|(entity, ..)| *entity);
        for (_, light, transform) in point {
            if slot >= MAX_LIGHTS {
                truncated = true;
                break;
            }
            pack_light_slot(
                &mut buffer,
                slot,
                pack_point_light(light, transform),
                POINT_LIGHT_TYPE,
            );
            slot += 1;
        }
    } else {
        truncated = true;
    }

    if slot < MAX_LIGHTS {
        let mut spot = QueryState::<(Entity, &SpotLight, &Transform)>::new(world).collect(world);
        spot.sort_by_key(|(entity, ..)| *entity);
        for (_, light, transform) in spot {
            if slot >= MAX_LIGHTS {
                truncated = true;
                break;
            }
            pack_light_slot(
                &mut buffer,
                slot,
                pack_spot_light(light, transform),
                SPOT_LIGHT_TYPE,
            );
            slot += 1;
        }
    } else {
        truncated = true;
    }

    if truncated {
        warn!(
            "light buffer truncated at {} entries; additional lights were skipped",
            MAX_LIGHTS
        );
    }

    buffer
}

/// Builds both the packed light buffer and the combined ambient term.
pub fn build_light_scene(world: &World) -> (LightBufferData, [f32; 4]) {
    (build_light_buffer(world), extract_ambient_light(world))
}

#[cfg(test)]
mod tests {
    use super::*;

    use forge_math::Transform;
    use glam::Quat;

    #[test]
    fn build_light_scene_packs_lights_in_type_order() {
        let mut world = World::new();

        let dir = world.spawn_empty();
        world.insert(dir, Transform::from_rotation(Quat::IDENTITY));
        world.insert(
            dir,
            DirectionalLight {
                color: [1.0, 0.8, 0.6],
                intensity: 2.0,
                shadows: true,
            },
        );

        let point = world.spawn_empty();
        world.insert(point, Transform::from_translation(Vec3::new(1.0, 2.0, 3.0)));
        world.insert(
            point,
            PointLight {
                color: [0.25, 0.5, 0.75],
                intensity: 4.0,
                range: 12.0,
            },
        );

        let spot = world.spawn_empty();
        world.insert(
            spot,
            Transform::from_translation(Vec3::new(-2.0, 3.0, -4.0)),
        );
        world.insert(
            spot,
            SpotLight {
                color: [0.9, 0.1, 0.2],
                intensity: 5.0,
                range: 18.0,
                inner_angle: 0.25,
                outer_angle: 0.5,
            },
        );

        let ambient = world.spawn_empty();
        world.insert(
            ambient,
            AmbientLight {
                color: [0.2, 0.4, 0.6],
                intensity: 3.0,
            },
        );

        let (buffer, ambient_term) = build_light_scene(&world);

        assert_eq!(buffer.header.directional_count, 1);
        assert_eq!(buffer.header.point_count, 1);
        assert_eq!(buffer.header.spot_count, 1);
        assert_eq!(buffer.header.total_count, 3);

        assert_eq!(buffer.lights[0].position_range, [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(buffer.lights[0].direction_type, [0.0, 0.0, -1.0, 0.0]);
        assert_eq!(buffer.lights[0].color_intensity, [1.0, 0.8, 0.6, 2.0]);

        assert_eq!(buffer.lights[1].position_range, [1.0, 2.0, 3.0, 12.0]);
        assert_eq!(buffer.lights[1].direction_type, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(buffer.lights[1].color_intensity, [0.25, 0.5, 0.75, 4.0]);

        assert_eq!(buffer.lights[2].position_range, [-2.0, 3.0, -4.0, 18.0]);
        assert_eq!(buffer.lights[2].direction_type[3], 2.0);
        assert!((buffer.lights[2].spot_params[0] - 0.25f32.cos()).abs() < 1e-6);
        assert!((buffer.lights[2].spot_params[1] - 0.5f32.cos()).abs() < 1e-6);
        assert_eq!(buffer.lights[2].color_intensity, [0.9, 0.1, 0.2, 5.0]);

        assert_eq!(ambient_term[3], 3.0);
        assert!((ambient_term[0] - 0.2).abs() < 1e-6);
        assert!((ambient_term[1] - 0.4).abs() < 1e-6);
        assert!((ambient_term[2] - 0.6).abs() < 1e-6);
    }

    #[test]
    fn extract_ambient_light_combines_multiple_components() {
        let mut world = World::new();

        let first = world.spawn_empty();
        world.insert(
            first,
            AmbientLight {
                color: [1.0, 0.0, 0.0],
                intensity: 2.0,
            },
        );

        let second = world.spawn_empty();
        world.insert(
            second,
            AmbientLight {
                color: [0.0, 0.0, 1.0],
                intensity: 1.0,
            },
        );

        let ambient = extract_ambient_light(&world);

        assert_eq!(ambient[3], 3.0);
        assert!((ambient[0] - (2.0 / 3.0)).abs() < 1e-6);
        assert!(ambient[1].abs() < 1e-6);
        assert!((ambient[2] - (1.0 / 3.0)).abs() < 1e-6);
    }

    #[test]
    fn build_light_buffer_truncates_at_max_lights() {
        let mut world = World::new();

        let dir = world.spawn_empty();
        world.insert(dir, Transform::default());
        world.insert(dir, DirectionalLight::default());

        for i in 0..(MAX_LIGHTS as u32) {
            let entity = world.spawn_empty();
            world.insert(
                entity,
                Transform::from_translation(Vec3::new(i as f32, 0.0, 0.0)),
            );
            world.insert(entity, PointLight::default());
        }

        let buffer = build_light_buffer(&world);

        assert_eq!(buffer.header.directional_count, 1);
        assert_eq!(buffer.header.point_count, MAX_LIGHTS as u32 - 1);
        assert_eq!(buffer.header.spot_count, 0);
        assert_eq!(buffer.header.total_count, MAX_LIGHTS as u32);
        assert_eq!(
            buffer.lights[MAX_LIGHTS - 1].position_range[0],
            (MAX_LIGHTS - 2) as f32
        );
    }
}
