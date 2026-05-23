//! Entity lifecycle, placement, transform, selection, and scene-info executors.

use forge_ecs::{Entity, QueryState, World};
use forge_math::Transform;
use forge_physics::{
    CharacterController, Collider, RigidBody,
};
use forge_renderer::{Camera, DirectionalLight, MeshRenderer, PointLight, SpotLight};
use forge_scene::spawner::EntityName;
use forge_scripting::Script;
use glam::{Quat, Vec3};

use crate::bridge::EngineResponse;
use super::{
    collider_from_json, collider_to_json, component_not_found,
    directional_light_to_json, find_entity_by_name, json_f32, mesh_renderer_to_json,
    modify_or_insert_transform, point_light_to_json, rigid_body_from_json, rigid_body_to_json,
    spot_light_to_json, transform_to_json, unknown_component_error,
};

/// A resource stored in the World to track the MCP-selected entity.
/// This mirrors what the editor's SelectionState does, but from the MCP side.
#[derive(Debug, Clone)]
pub struct McpSelection {
    pub selected: Vec<Entity>,
}

/// Copy a component from one entity to another if it exists.
macro_rules! copy_component {
    ($world:expr, $src:expr, $dst:expr, $T:ty) => {
        if let Some(comp) = $world.get::<$T>($src).cloned() {
            $world.insert($dst, comp);
        }
    };
}

pub(super) fn execute_list_entities(world: &World) -> EngineResponse {
    let names: Vec<serde_json::Value> = EntityName::collect_all(world)
        .into_iter()
        .map(|(entity, name)| {
            serde_json::json!({
                "entity_id": entity.index(),
                "name": name,
            })
        })
        .collect();
    EngineResponse::success(serde_json::json!(names))
}

pub(super) fn execute_spawn_entity(world: &mut World, name: String) -> EngineResponse {
    let entity = world.spawn(EntityName(name.clone()));
    EngineResponse::success(serde_json::json!({
        "entity_id": entity.index(),
        "name": name,
    }))
}

pub(super) fn execute_despawn_entity(world: &mut World, name: &str) -> EngineResponse {
    let entity = match find_entity_by_name(world, name) {
        Ok(e) => e,
        Err(resp) => return resp,
    };

    if world.despawn(entity) {
        EngineResponse::success(serde_json::json!({
            "despawned": name,
            "entity_id": entity.index(),
        }))
    } else {
        EngineResponse::error("DESPAWN_FAILED", format!("Failed to despawn '{}'", name))
    }
}

pub(super) fn execute_place_entity(
    world: &mut World,
    name: String,
    position: [f32; 3],
    mesh: Option<String>,
    material: Option<String>,
    components: Option<serde_json::Value>,
) -> EngineResponse {
    let entity = world.spawn(EntityName(name.clone()));
    world.insert(
        entity,
        Transform::from_translation(Vec3::new(position[0], position[1], position[2])),
    );

    let mesh_name = mesh.unwrap_or_else(|| "cube".to_string());
    let mut mr = MeshRenderer::new(&mesh_name);
    mr.material = material.clone();
    world.insert(entity, mr);

    // Parse optional additional components
    let mut added_components = vec!["Transform".to_string(), "MeshRenderer".to_string()];
    if let Some(comps) = components {
        if let Some(obj) = comps.as_object() {
            for (comp_type, comp_data) in obj {
                match comp_type.as_str() {
                    "RigidBody" => {
                        world.insert(entity, rigid_body_from_json(comp_data));
                        added_components.push("RigidBody".to_string());
                    }
                    "Collider" => {
                        world.insert(entity, collider_from_json(comp_data));
                        added_components.push("Collider".to_string());
                    }
                    "PointLight" => {
                        let mut pl = PointLight::default();
                        if let Some(i) = json_f32(comp_data, "intensity") {
                            pl.intensity = i;
                        }
                        if let Some(r) = json_f32(comp_data, "range") {
                            pl.range = r;
                        }
                        world.insert(entity, pl);
                        added_components.push("PointLight".to_string());
                    }
                    "DirectionalLight" => {
                        let mut dl = DirectionalLight::default();
                        if let Some(i) = json_f32(comp_data, "intensity") {
                            dl.intensity = i;
                        }
                        world.insert(entity, dl);
                        added_components.push("DirectionalLight".to_string());
                    }
                    _ => {} // Ignore unknown components
                }
            }
        }
    }

    EngineResponse::success(serde_json::json!({
        "status": "entity_placed",
        "entity_id": entity.index(),
        "name": name,
        "position": position,
        "mesh": mesh_name,
        "material": material,
        "components": added_components,
    }))
}

pub(super) fn execute_move_entity(
    world: &mut World,
    name: &str,
    position: [f32; 3],
) -> EngineResponse {
    let entity = match find_entity_by_name(world, name) {
        Ok(e) => e,
        Err(resp) => return resp,
    };

    let pos = Vec3::new(position[0], position[1], position[2]);
    let added = modify_or_insert_transform(world, entity, |t| t.translation = pos);
    let mut resp = serde_json::json!({
        "status": "entity_moved",
        "name": name,
        "position": position,
    });
    if added {
        resp["note"] = serde_json::json!("Transform component was added");
    }
    EngineResponse::success(resp)
}

pub(super) fn execute_rotate_entity(
    world: &mut World,
    name: &str,
    rotation: [f32; 3],
) -> EngineResponse {
    let entity = match find_entity_by_name(world, name) {
        Ok(e) => e,
        Err(resp) => return resp,
    };

    let quat = Quat::from_euler(
        glam::EulerRot::XYZ,
        rotation[0].to_radians(),
        rotation[1].to_radians(),
        rotation[2].to_radians(),
    );

    modify_or_insert_transform(world, entity, |t| t.rotation = quat);

    EngineResponse::success(serde_json::json!({
        "status": "entity_rotated",
        "name": name,
        "rotation_degrees": rotation,
    }))
}

pub(super) fn execute_scale_entity(
    world: &mut World,
    name: &str,
    scale: [f32; 3],
) -> EngineResponse {
    let entity = match find_entity_by_name(world, name) {
        Ok(e) => e,
        Err(resp) => return resp,
    };

    let sc = Vec3::new(scale[0], scale[1], scale[2]);
    modify_or_insert_transform(world, entity, |t| t.scale = sc);

    EngineResponse::success(serde_json::json!({
        "status": "entity_scaled",
        "name": name,
        "scale": scale,
    }))
}

pub(super) fn execute_duplicate_entity(
    world: &mut World,
    name: &str,
    new_name: Option<String>,
) -> EngineResponse {
    let entity = match find_entity_by_name(world, name) {
        Ok(e) => e,
        Err(resp) => return resp,
    };

    let dup_name = new_name.unwrap_or_else(|| format!("{}_copy", name));
    let new_entity = world.spawn(EntityName(dup_name.clone()));

    // Copy all known components from the original entity to the duplicate.
    copy_component!(world, entity, new_entity, Transform);
    copy_component!(world, entity, new_entity, MeshRenderer);
    copy_component!(world, entity, new_entity, Camera);
    copy_component!(world, entity, new_entity, DirectionalLight);
    copy_component!(world, entity, new_entity, PointLight);
    copy_component!(world, entity, new_entity, SpotLight);
    copy_component!(world, entity, new_entity, RigidBody);
    copy_component!(world, entity, new_entity, Collider);
    copy_component!(world, entity, new_entity, CharacterController);
    copy_component!(world, entity, new_entity, Script);

    EngineResponse::success(serde_json::json!({
        "status": "entity_duplicated",
        "original": name,
        "new_name": dup_name,
        "new_entity_id": new_entity.index(),
    }))
}

pub(super) fn execute_select_entity(world: &mut World, name: &str) -> EngineResponse {
    let entity = match find_entity_by_name(world, name) {
        Ok(e) => e,
        Err(resp) => return resp,
    };

    world.insert_resource(McpSelection {
        selected: vec![entity],
    });

    EngineResponse::success(serde_json::json!({
        "status": "entity_selected",
        "name": name,
        "entity_id": entity.index(),
    }))
}

pub(super) fn execute_get_selection(world: &World) -> EngineResponse {
    match world.resource::<McpSelection>() {
        Some(sel) => {
            let entities: Vec<serde_json::Value> = sel
                .selected
                .iter()
                .map(|&entity| {
                    let name = world
                        .get::<EntityName>(entity)
                        .map(|n| n.0.clone())
                        .unwrap_or_else(|| format!("entity_{}", entity.index()));
                    serde_json::json!({
                        "entity_id": entity.index(),
                        "name": name,
                    })
                })
                .collect();
            EngineResponse::success(serde_json::json!({
                "selected": entities,
                "count": entities.len(),
            }))
        }
        None => EngineResponse::success(serde_json::json!({
            "selected": [],
            "count": 0,
        })),
    }
}

pub(super) fn execute_clear_selection(world: &mut World) -> EngineResponse {
    world.insert_resource(McpSelection {
        selected: Vec::new(),
    });
    EngineResponse::success(serde_json::json!({"status": "selection_cleared"}))
}

pub(super) fn execute_get_entity_info(world: &World, name: &str) -> EngineResponse {
    let entity = match find_entity_by_name(world, name) {
        Ok(e) => e,
        Err(resp) => return resp,
    };

    let mut components = serde_json::Map::new();

    // Serialize each component using shared helpers where available.
    // Uses a local macro to reduce the repeated get/insert boilerplate.
    macro_rules! serialize_component {
        ($T:ty, $name:expr, $to_json:expr) => {
            if let Some(c) = world.get::<$T>(entity) {
                components.insert($name.to_string(), $to_json(c));
            }
        };
    }

    serialize_component!(Transform, "Transform", transform_to_json);
    serialize_component!(MeshRenderer, "MeshRenderer", mesh_renderer_to_json);
    if let Some(cam) = world.get::<Camera>(entity) {
        components.insert(
            "Camera".to_string(),
            serde_json::json!({
                "is_active": cam.is_active,
                "clear_color": cam.clear_color,
            }),
        );
    }
    serialize_component!(
        DirectionalLight,
        "DirectionalLight",
        directional_light_to_json
    );
    serialize_component!(PointLight, "PointLight", point_light_to_json);
    serialize_component!(SpotLight, "SpotLight", spot_light_to_json);
    serialize_component!(RigidBody, "RigidBody", rigid_body_to_json);
    serialize_component!(Collider, "Collider", collider_to_json);
    if let Some(cc) = world.get::<CharacterController>(entity) {
        components.insert(
            "CharacterController".to_string(),
            serde_json::json!({
                "move_speed": cc.move_speed,
                "sprint_multiplier": cc.sprint_multiplier,
                "jump_force": cc.jump_force,
                "air_control": cc.air_control,
                "camera_mode": format!("{:?}", cc.camera_mode),
            }),
        );
    }
    if let Some(script) = world.get::<Script>(entity) {
        components.insert(
            "Script".to_string(),
            serde_json::json!({
                "path": script.path,
            }),
        );
    }

    EngineResponse::success(serde_json::json!({
        "entity_id": entity.index(),
        "name": name,
        "components": components,
        "component_count": components.len(),
    }))
}

pub(super) fn execute_find_entities_by_type(world: &World, component: &str) -> EngineResponse {
    use super::entity_has_component;

    let mut results: Vec<serde_json::Value> = Vec::new();

    // We need to query for each component type separately since our ECS doesn't support
    // dynamic component queries. We'll iterate over all named entities and check.
    let mut query = QueryState::<(Entity, &EntityName)>::new(world);
    let all_entities: Vec<(Entity, String)> = query
        .collect(world)
        .into_iter()
        .map(|(e, n)| (e, n.0.clone()))
        .collect();

    for (entity, name) in &all_entities {
        let has_component = match entity_has_component(world, *entity, component) {
            Some(has) => has,
            None => return unknown_component_error(component),
        };

        if has_component {
            results.push(serde_json::json!({
                "entity_id": entity.index(),
                "name": name,
            }));
        }
    }

    EngineResponse::success(serde_json::json!({
        "component": component,
        "entities": results,
        "count": results.len(),
    }))
}

pub(super) fn execute_get_component(
    world: &World,
    entity_name: &str,
    component: &str,
) -> EngineResponse {
    let entity = match find_entity_by_name(world, entity_name) {
        Ok(e) => e,
        Err(resp) => return resp,
    };

    // Helper: wrap a component's JSON with its type tag, or return COMPONENT_NOT_FOUND.
    macro_rules! get_or_missing {
        ($T:ty, $name:expr, $to_json:expr) => {
            match world.get::<$T>(entity) {
                Some(c) => {
                    let mut json = $to_json(c);
                    json.as_object_mut()
                        .unwrap()
                        .insert("component".to_string(), serde_json::json!($name));
                    EngineResponse::success(json)
                }
                None => component_not_found(entity_name, $name),
            }
        };
    }

    match component {
        "Transform" => get_or_missing!(Transform, "Transform", transform_to_json),
        "Camera" => match world.get::<Camera>(entity) {
            Some(cam) => EngineResponse::success(serde_json::json!({
                "component": "Camera",
                "is_active": cam.is_active,
                "clear_color": cam.clear_color,
            })),
            None => component_not_found(entity_name, "Camera"),
        },
        "MeshRenderer" => get_or_missing!(MeshRenderer, "MeshRenderer", mesh_renderer_to_json),
        "DirectionalLight" => get_or_missing!(
            DirectionalLight,
            "DirectionalLight",
            directional_light_to_json
        ),
        "PointLight" => get_or_missing!(PointLight, "PointLight", point_light_to_json),
        "SpotLight" => get_or_missing!(SpotLight, "SpotLight", spot_light_to_json),
        "RigidBody" => get_or_missing!(RigidBody, "RigidBody", rigid_body_to_json),
        "Collider" => get_or_missing!(Collider, "Collider", collider_to_json),
        "CharacterController" => match world.get::<CharacterController>(entity) {
            Some(cc) => EngineResponse::success(serde_json::json!({
                "component": "CharacterController",
                "move_speed": cc.move_speed,
                "sprint_multiplier": cc.sprint_multiplier,
                "crouch_multiplier": cc.crouch_multiplier,
                "jump_force": cc.jump_force,
                "air_control": cc.air_control,
                "mouse_sensitivity": cc.mouse_sensitivity,
                "camera_mode": format!("{:?}", cc.camera_mode),
                "camera_distance": cc.camera_distance,
                "camera_height_offset": cc.camera_height_offset,
            })),
            None => component_not_found(entity_name, "CharacterController"),
        },
        "Script" => match world.get::<Script>(entity) {
            Some(script) => EngineResponse::success(serde_json::json!({
                "component": "Script",
                "path": script.path,
            })),
            None => component_not_found(entity_name, "Script"),
        },
        _ => unknown_component_error(component),
    }
}
