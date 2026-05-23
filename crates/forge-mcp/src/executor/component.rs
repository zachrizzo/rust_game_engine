//! Component get/set/add/remove and list-types executors.

use forge_ecs::World;
use forge_math::Transform;
use forge_physics::{CharacterController, Collider, RigidBody};
use forge_renderer::{Camera, DirectionalLight, MeshRenderer, PointLight, SpotLight};
use forge_scripting::Script;
use glam::{Quat, Vec3};

use crate::bridge::EngineResponse;
use super::{
    collider_from_json, component_not_found, component_response,
    find_entity_by_name, json_f32,
    parse_color3_from_json, parse_collider_shape_from_json, parse_rigid_body_type,
    parse_vec3_from_json, rigid_body_from_json, unknown_component_error,
};

pub(super) fn execute_set_component(
    world: &mut World,
    entity_name: &str,
    component: &str,
    data: serde_json::Value,
) -> EngineResponse {
    let entity = match find_entity_by_name(world, entity_name) {
        Ok(e) => e,
        Err(resp) => return resp,
    };

    match component {
        "Transform" => {
            let Some(t) = world.get_mut::<Transform>(entity) else {
                return component_not_found(entity_name, "Transform");
            };
            if let Some(pos) = parse_vec3_from_json(&data, "position", 0.0) {
                t.translation = pos;
            }
            if let Some(rot) = data.get("rotation").and_then(|v| v.as_array()) {
                if rot.len() == 4 {
                    t.rotation = Quat::from_xyzw(
                        rot[0].as_f64().unwrap_or(0.0) as f32,
                        rot[1].as_f64().unwrap_or(0.0) as f32,
                        rot[2].as_f64().unwrap_or(0.0) as f32,
                        rot[3].as_f64().unwrap_or(1.0) as f32,
                    );
                }
            }
            if let Some(sc) = parse_vec3_from_json(&data, "scale", 1.0) {
                t.scale = sc;
            }
            component_response("component_updated", entity_name, "Transform")
        }
        "MeshRenderer" => {
            let Some(mr) = world.get_mut::<MeshRenderer>(entity) else {
                return component_not_found(entity_name, "MeshRenderer");
            };
            if let Some(mesh) = data.get("mesh").and_then(|v| v.as_str()) {
                mr.mesh = mesh.to_string();
            }
            if let Some(mat) = data.get("material") {
                mr.material = mat.as_str().map(|s| s.to_string());
            }
            component_response("component_updated", entity_name, "MeshRenderer")
        }
        "DirectionalLight" => {
            let Some(dl) = world.get_mut::<DirectionalLight>(entity) else {
                return component_not_found(entity_name, "DirectionalLight");
            };
            if let Some(c) = parse_color3_from_json(&data, "color", 1.0) {
                dl.color = c;
            }
            if let Some(i) = json_f32(&data, "intensity") {
                dl.intensity = i;
            }
            if let Some(s) = data.get("shadows").and_then(|v| v.as_bool()) {
                dl.shadows = s;
            }
            component_response("component_updated", entity_name, "DirectionalLight")
        }
        "PointLight" => {
            let Some(pl) = world.get_mut::<PointLight>(entity) else {
                return component_not_found(entity_name, "PointLight");
            };
            if let Some(c) = parse_color3_from_json(&data, "color", 1.0) {
                pl.color = c;
            }
            if let Some(i) = json_f32(&data, "intensity") {
                pl.intensity = i;
            }
            if let Some(r) = json_f32(&data, "range") {
                pl.range = r;
            }
            component_response("component_updated", entity_name, "PointLight")
        }
        "SpotLight" => {
            let Some(sl) = world.get_mut::<SpotLight>(entity) else {
                return component_not_found(entity_name, "SpotLight");
            };
            if let Some(c) = parse_color3_from_json(&data, "color", 1.0) {
                sl.color = c;
            }
            if let Some(i) = json_f32(&data, "intensity") {
                sl.intensity = i;
            }
            if let Some(r) = json_f32(&data, "range") {
                sl.range = r;
            }
            if let Some(a) = json_f32(&data, "inner_angle") {
                sl.inner_angle = a;
            }
            if let Some(a) = json_f32(&data, "outer_angle") {
                sl.outer_angle = a;
            }
            component_response("component_updated", entity_name, "SpotLight")
        }
        "RigidBody" => {
            let Some(rb) = world.get_mut::<RigidBody>(entity) else {
                return component_not_found(entity_name, "RigidBody");
            };
            if let Some(bt) = data.get("body_type").and_then(|v| v.as_str()) {
                rb.body_type = parse_rigid_body_type(bt, rb.body_type);
            }
            if let Some(m) = json_f32(&data, "mass") {
                rb.mass = m;
            }
            if let Some(d) = json_f32(&data, "linear_damping") {
                rb.linear_damping = d;
            }
            if let Some(d) = json_f32(&data, "angular_damping") {
                rb.angular_damping = d;
            }
            if let Some(g) = json_f32(&data, "gravity_scale") {
                rb.gravity_scale = g;
            }
            component_response("component_updated", entity_name, "RigidBody")
        }
        "Collider" => {
            let Some(col) = world.get_mut::<Collider>(entity) else {
                return component_not_found(entity_name, "Collider");
            };
            if let Some(f) = json_f32(&data, "friction") {
                col.friction = f;
            }
            if let Some(r) = json_f32(&data, "restitution") {
                col.restitution = r;
            }
            if let Some(s) = data.get("is_sensor").and_then(|v| v.as_bool()) {
                col.is_sensor = s;
            }
            if let Some(shape_data) = data.get("shape") {
                col.shape = parse_collider_shape_from_json(shape_data, col.shape.clone());
            }
            component_response("component_updated", entity_name, "Collider")
        }
        _ => unknown_component_error(component),
    }
}

pub(super) fn execute_add_component(
    world: &mut World,
    entity_name: &str,
    component: &str,
    data: serde_json::Value,
) -> EngineResponse {
    let entity = match find_entity_by_name(world, entity_name) {
        Ok(e) => e,
        Err(resp) => return resp,
    };

    match component {
        "Transform" => {
            let pos = parse_vec3_from_json(&data, "position", 0.0).unwrap_or(Vec3::ZERO);
            world.insert(entity, Transform::from_translation(pos));
            component_response("component_added", entity_name, "Transform")
        }
        "Camera" => {
            world.insert(entity, Camera::default());
            component_response("component_added", entity_name, "Camera")
        }
        "MeshRenderer" => {
            let mesh = data
                .get("mesh")
                .and_then(|v| v.as_str())
                .unwrap_or("cube")
                .to_string();
            let material = data
                .get("material")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut mr = MeshRenderer::new(&mesh);
            mr.material = material;
            world.insert(entity, mr);
            component_response("component_added", entity_name, "MeshRenderer")
        }
        "DirectionalLight" => {
            let mut dl = DirectionalLight::default();
            if let Some(c) = parse_color3_from_json(&data, "color", 1.0) {
                dl.color = c;
            }
            if let Some(i) = json_f32(&data, "intensity") {
                dl.intensity = i;
            }
            world.insert(entity, dl);
            component_response("component_added", entity_name, "DirectionalLight")
        }
        "PointLight" => {
            let mut pl = PointLight::default();
            if let Some(c) = parse_color3_from_json(&data, "color", 1.0) {
                pl.color = c;
            }
            if let Some(i) = json_f32(&data, "intensity") {
                pl.intensity = i;
            }
            if let Some(r) = json_f32(&data, "range") {
                pl.range = r;
            }
            world.insert(entity, pl);
            component_response("component_added", entity_name, "PointLight")
        }
        "SpotLight" => {
            let mut sl = SpotLight::default();
            if let Some(c) = parse_color3_from_json(&data, "color", 1.0) {
                sl.color = c;
            }
            if let Some(i) = json_f32(&data, "intensity") {
                sl.intensity = i;
            }
            if let Some(r) = json_f32(&data, "range") {
                sl.range = r;
            }
            world.insert(entity, sl);
            component_response("component_added", entity_name, "SpotLight")
        }
        "RigidBody" => {
            world.insert(entity, rigid_body_from_json(&data));
            component_response("component_added", entity_name, "RigidBody")
        }
        "Collider" => {
            world.insert(entity, collider_from_json(&data));
            component_response("component_added", entity_name, "Collider")
        }
        "CharacterController" => {
            let mut cc = CharacterController::default();
            if let Some(ms) = json_f32(&data, "move_speed") {
                cc.move_speed = ms;
            }
            if let Some(jf) = json_f32(&data, "jump_force") {
                cc.jump_force = jf;
            }
            world.insert(entity, cc);
            component_response("component_added", entity_name, "CharacterController")
        }
        "Script" => {
            let path = data
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            world.insert(entity, Script { path });
            component_response("component_added", entity_name, "Script")
        }
        _ => unknown_component_error(component),
    }
}

pub(super) fn execute_remove_component(
    world: &mut World,
    entity_name: &str,
    component: &str,
) -> EngineResponse {
    let entity = match find_entity_by_name(world, entity_name) {
        Ok(e) => e,
        Err(resp) => return resp,
    };

    let removed = match component {
        "Transform" => world.remove::<Transform>(entity).is_some(),
        "Camera" => world.remove::<Camera>(entity).is_some(),
        "MeshRenderer" => world.remove::<MeshRenderer>(entity).is_some(),
        "DirectionalLight" => world.remove::<DirectionalLight>(entity).is_some(),
        "PointLight" => world.remove::<PointLight>(entity).is_some(),
        "SpotLight" => world.remove::<SpotLight>(entity).is_some(),
        "RigidBody" => world.remove::<RigidBody>(entity).is_some(),
        "Collider" => world.remove::<Collider>(entity).is_some(),
        "CharacterController" => world.remove::<CharacterController>(entity).is_some(),
        "Script" => world.remove::<Script>(entity).is_some(),
        _ => {
            return unknown_component_error(component);
        }
    };

    if removed {
        EngineResponse::success(serde_json::json!({
            "status": "component_removed",
            "entity": entity_name,
            "component": component,
        }))
    } else {
        EngineResponse::error(
            "COMPONENT_NOT_FOUND",
            format!(
                "Entity '{}' did not have component '{}'",
                entity_name, component
            ),
        )
    }
}

pub(super) fn execute_list_component_types() -> EngineResponse {
    EngineResponse::success(serde_json::json!({
        "component_types": [
            {"name": "Transform", "description": "Position, rotation, scale in world space"},
            {"name": "Camera", "description": "Camera projection and clear color"},
            {"name": "MeshRenderer", "description": "Mesh asset and material reference"},
            {"name": "DirectionalLight", "description": "Directional light with color, intensity, shadows"},
            {"name": "PointLight", "description": "Point light with color, intensity, range"},
            {"name": "SpotLight", "description": "Spot light with cone angles, color, intensity, range"},
            {"name": "RigidBody", "description": "Physics rigid body (Dynamic, Fixed, Kinematic)"},
            {"name": "Collider", "description": "Physics collider shape (Ball, Box, Capsule, Cylinder)"},
            {"name": "CharacterController", "description": "FPS/TPS character controller with movement and camera"},
            {"name": "Script", "description": "Rhai script component"},
        ]
    }))
}

