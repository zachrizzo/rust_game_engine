//! Command executor — runs EngineCommands against a live ECS World.
//!
//! This module is split into per-topic submodules to allow multiple agents to
//! add new `execute_*` functions without merge conflicts.  The shared helpers
//! live here; per-topic dispatch lives in the child modules.

pub mod assets;
pub mod audio;
pub mod build;
pub mod component;
pub mod entity;
pub mod hud;
pub mod input;
pub mod logs;
pub mod material;
pub mod observe;
pub mod playmode;
pub mod renderer;
pub mod scene;
pub mod script;
pub mod voxel;

use forge_ecs::{Entity, QueryState, World};
use forge_math::Transform;
use forge_physics::{
    CameraMode, CharacterController, Collider, ColliderShape, GameModeConfig, RigidBody,
    RigidBodyType,
};
use forge_renderer::{Camera, DirectionalLight, MeshRenderer, PointLight, SpotLight};
use forge_scene::spawner::EntityName;
use forge_scripting::Script;
use forge_terrain::{VoxelMaterial, VoxelMaterialId, VoxelWorldSettings, VOXEL_WORLD_ENTITY_NAME};
use glam::Vec3;

use crate::bridge::{EngineCommand, EngineResponse};

// Re-export the public API expected by lib.rs.
pub use logs::LogBuffer;
pub use entity::McpSelection;

/// MCP-side serialized voxel world authoring state.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct VoxelWorldAuthoringState {
    pub settings: VoxelWorldSettings,
    pub regeneration_count: u64,
}

// ─────────────────────────────────────────────────────────────────────────────
// Shared helpers (pub(super) so every submodule can use them)
// ─────────────────────────────────────────────────────────────────────────────

/// Canonical list of valid component type names, used by get/set/add/remove/find.
pub(super) const VALID_COMPONENT_TYPES: &[&str] = &[
    "Transform",
    "Camera",
    "MeshRenderer",
    "DirectionalLight",
    "PointLight",
    "SpotLight",
    "RigidBody",
    "Collider",
    "CharacterController",
    "Script",
];

/// Build the "Valid types: ..." suggestion string from `VALID_COMPONENT_TYPES`.
pub(super) fn valid_component_suggestion() -> String {
    format!("Valid types: {}", VALID_COMPONENT_TYPES.join(", "))
}

/// Return an `UNKNOWN_COMPONENT` error with the canonical suggestion.
pub(super) fn unknown_component_error(component: &str) -> EngineResponse {
    EngineResponse::error_with_suggestion(
        "UNKNOWN_COMPONENT",
        format!("Unknown component type: '{}'", component),
        valid_component_suggestion(),
    )
}

/// Return a `COMPONENT_NOT_FOUND` error for a missing component on an entity.
pub(super) fn component_not_found(entity_name: &str, component: &str) -> EngineResponse {
    EngineResponse::error(
        "COMPONENT_NOT_FOUND",
        format!("Entity '{}' has no {}", entity_name, component),
    )
}

/// Parse a `CameraMode` from common string representations.
pub(super) fn parse_camera_mode(s: &str) -> Option<CameraMode> {
    match s {
        "third_person" | "ThirdPerson" => Some(CameraMode::ThirdPerson),
        "first_person" | "FirstPerson" => Some(CameraMode::FirstPerson),
        _ => None,
    }
}

/// Parse a `RigidBodyType` from common string representations, with a fallback default.
pub(super) fn parse_rigid_body_type(s: &str, default: RigidBodyType) -> RigidBodyType {
    match s {
        "Dynamic" | "dynamic" => RigidBodyType::Dynamic,
        "Fixed" | "fixed" | "Static" | "static" => RigidBodyType::Fixed,
        "KinematicPositionBased" | "kinematic_position" => RigidBodyType::KinematicPositionBased,
        "KinematicVelocityBased" | "kinematic_velocity" => RigidBodyType::KinematicVelocityBased,
        _ => default,
    }
}

/// Parse a `ColliderShape` from a JSON object with a "type" field.
pub(super) fn parse_collider_shape_from_json(
    shape_data: &serde_json::Value,
    default: ColliderShape,
) -> ColliderShape {
    let shape_type = shape_data
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("Box");
    match shape_type {
        "Ball" => ColliderShape::Ball {
            radius: shape_data
                .get("radius")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.5) as f32,
        },
        "Box" => {
            let he = shape_data.get("half_extents").and_then(|v| v.as_array());
            ColliderShape::Box {
                half_extents: he
                    .map(|a| {
                        Vec3::new(
                            a.first().and_then(|v| v.as_f64()).unwrap_or(0.5) as f32,
                            a.get(1).and_then(|v| v.as_f64()).unwrap_or(0.5) as f32,
                            a.get(2).and_then(|v| v.as_f64()).unwrap_or(0.5) as f32,
                        )
                    })
                    .unwrap_or(Vec3::splat(0.5)),
            }
        }
        "Capsule" => ColliderShape::Capsule {
            half_height: shape_data
                .get("half_height")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.5) as f32,
            radius: shape_data
                .get("radius")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.3) as f32,
        },
        "Cylinder" => ColliderShape::Cylinder {
            half_height: shape_data
                .get("half_height")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.5) as f32,
            radius: shape_data
                .get("radius")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.5) as f32,
        },
        _ => default,
    }
}

/// Serialize a `ColliderShape` to a JSON value.
pub(super) fn collider_shape_to_json(shape: &ColliderShape) -> serde_json::Value {
    match shape {
        ColliderShape::Ball { radius } => {
            serde_json::json!({"type": "Ball", "radius": radius})
        }
        ColliderShape::Box { half_extents } => {
            serde_json::json!({"type": "Box", "half_extents": [half_extents.x, half_extents.y, half_extents.z]})
        }
        ColliderShape::Capsule {
            half_height,
            radius,
        } => {
            serde_json::json!({"type": "Capsule", "half_height": half_height, "radius": radius})
        }
        ColliderShape::Cylinder {
            half_height,
            radius,
        } => {
            serde_json::json!({"type": "Cylinder", "half_height": half_height, "radius": radius})
        }
    }
}

/// Update an entity's `Transform` via a closure. If the entity has no `Transform`,
/// one is created with `Transform::default()`, the closure is applied, then it's inserted.
/// Returns `true` if a new Transform was added (vs. modifying an existing one).
pub(super) fn modify_or_insert_transform(
    world: &mut World,
    entity: Entity,
    f: impl FnOnce(&mut Transform),
) -> bool {
    if let Some(t) = world.get_mut::<Transform>(entity) {
        f(t);
        false
    } else {
        let mut t = Transform::default();
        f(&mut t);
        world.insert(entity, t);
        true
    }
}

/// Extract an optional `f32` from a JSON object field.
pub(super) fn json_f32(data: &serde_json::Value, key: &str) -> Option<f32> {
    data.get(key).and_then(|v| v.as_f64()).map(|v| v as f32)
}

/// Calculate the next available `VoxelMaterialId` from existing materials.
pub(super) fn next_material_id(materials: &[VoxelMaterial]) -> VoxelMaterialId {
    let next = materials
        .iter()
        .map(|m| m.id.0)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    VoxelMaterialId(next)
}

/// Check whether an entity has a component identified by its string name.
pub(super) fn entity_has_component(
    world: &World,
    entity: Entity,
    component: &str,
) -> Option<bool> {
    match component {
        "Transform" => Some(world.get::<Transform>(entity).is_some()),
        "Camera" => Some(world.get::<Camera>(entity).is_some()),
        "MeshRenderer" => Some(world.get::<MeshRenderer>(entity).is_some()),
        "DirectionalLight" => Some(world.get::<DirectionalLight>(entity).is_some()),
        "PointLight" => Some(world.get::<PointLight>(entity).is_some()),
        "SpotLight" => Some(world.get::<SpotLight>(entity).is_some()),
        "RigidBody" => Some(world.get::<RigidBody>(entity).is_some()),
        "Collider" => Some(world.get::<Collider>(entity).is_some()),
        "CharacterController" => Some(world.get::<CharacterController>(entity).is_some()),
        "Script" => Some(world.get::<Script>(entity).is_some()),
        _ => None,
    }
}

/// Parse an `[f32; 3]` color array from a JSON object field, with a per-element default.
pub(super) fn parse_color3_from_json(
    data: &serde_json::Value,
    key: &str,
    default: f32,
) -> Option<[f32; 3]> {
    let arr = data.get(key)?.as_array()?;
    if arr.len() == 3 {
        Some([
            arr[0].as_f64().unwrap_or(default as f64) as f32,
            arr[1].as_f64().unwrap_or(default as f64) as f32,
            arr[2].as_f64().unwrap_or(default as f64) as f32,
        ])
    } else {
        None
    }
}

/// Parse a `Vec3` from a JSON array field with a per-element default.
pub(super) fn parse_vec3_from_json(
    data: &serde_json::Value,
    key: &str,
    default: f32,
) -> Option<Vec3> {
    parse_color3_from_json(data, key, default).map(|a| Vec3::new(a[0], a[1], a[2]))
}

/// Build a "component_updated" or "component_added" success response.
pub(super) fn component_response(
    status: &str,
    entity_name: &str,
    component: &str,
) -> EngineResponse {
    EngineResponse::success(
        serde_json::json!({"status": status, "entity": entity_name, "component": component}),
    )
}

pub(super) fn find_entity_by_name(world: &World, name: &str) -> Result<Entity, EngineResponse> {
    EntityName::find(world, name).ok_or_else(|| {
        EngineResponse::error_with_suggestion(
            "ENTITY_NOT_FOUND",
            format!("No entity named '{}'", name),
            "Use forge_list_entities to see available entities.",
        )
    })
}

// ── Component serialization helpers ──

pub(super) fn transform_to_json(t: &Transform) -> serde_json::Value {
    serde_json::json!({
        "position": [t.translation.x, t.translation.y, t.translation.z],
        "rotation": [t.rotation.x, t.rotation.y, t.rotation.z, t.rotation.w],
        "scale": [t.scale.x, t.scale.y, t.scale.z],
    })
}

pub(super) fn directional_light_to_json(dl: &DirectionalLight) -> serde_json::Value {
    serde_json::json!({
        "color": dl.color,
        "intensity": dl.intensity,
        "shadows": dl.shadows,
    })
}

pub(super) fn point_light_to_json(pl: &PointLight) -> serde_json::Value {
    serde_json::json!({
        "color": pl.color,
        "intensity": pl.intensity,
        "range": pl.range,
    })
}

pub(super) fn spot_light_to_json(sl: &SpotLight) -> serde_json::Value {
    serde_json::json!({
        "color": sl.color,
        "intensity": sl.intensity,
        "range": sl.range,
        "inner_angle": sl.inner_angle,
        "outer_angle": sl.outer_angle,
    })
}

pub(super) fn rigid_body_to_json(rb: &RigidBody) -> serde_json::Value {
    serde_json::json!({
        "body_type": format!("{:?}", rb.body_type),
        "mass": rb.mass,
        "linear_damping": rb.linear_damping,
        "angular_damping": rb.angular_damping,
        "gravity_scale": rb.gravity_scale,
    })
}

pub(super) fn collider_to_json(col: &Collider) -> serde_json::Value {
    serde_json::json!({
        "shape": collider_shape_to_json(&col.shape),
        "friction": col.friction,
        "restitution": col.restitution,
        "is_sensor": col.is_sensor,
    })
}

pub(super) fn mesh_renderer_to_json(mr: &MeshRenderer) -> serde_json::Value {
    serde_json::json!({
        "mesh": mr.mesh,
        "material": mr.material,
    })
}

/// Build a `RigidBody` from JSON data with sensible defaults.
pub(super) fn rigid_body_from_json(data: &serde_json::Value) -> RigidBody {
    let bt = data
        .get("body_type")
        .and_then(|v| v.as_str())
        .unwrap_or("Dynamic");
    let body_type = parse_rigid_body_type(bt, RigidBodyType::Dynamic);
    let mass = json_f32(data, "mass").unwrap_or(1.0);
    RigidBody {
        body_type,
        mass,
        ..Default::default()
    }
}

/// Build a `Collider` from JSON data with sensible defaults.
pub(super) fn collider_from_json(data: &serde_json::Value) -> Collider {
    let default_box = ColliderShape::Box {
        half_extents: Vec3::splat(0.5),
    };
    let shape = match data.get("shape") {
        Some(shape_data) => parse_collider_shape_from_json(shape_data, default_box),
        None => default_box,
    };
    Collider {
        shape,
        ..Default::default()
    }
}

// ── Voxel world state helpers ──

pub(super) fn voxel_world_entity(world: &World) -> Option<Entity> {
    let mut voxel_query = QueryState::<(Entity, &VoxelWorldSettings)>::new(world);
    if let Some((entity, _)) = voxel_query.collect(world).into_iter().next() {
        return Some(entity);
    }

    let mut name_query = QueryState::<(Entity, &EntityName)>::new(world);
    name_query
        .collect(world)
        .into_iter()
        .find(|(_, name)| name.0 == VOXEL_WORLD_ENTITY_NAME)
        .map(|(entity, _)| entity)
}

pub(super) fn store_voxel_world_settings(world: &mut World, settings: &VoxelWorldSettings) {
    if let Some(entity) = voxel_world_entity(world) {
        if world.get::<EntityName>(entity).map(|name| name.0.as_str())
            != Some(VOXEL_WORLD_ENTITY_NAME)
        {
            world.insert(entity, EntityName(VOXEL_WORLD_ENTITY_NAME.to_string()));
        }
        world.insert(entity, settings.clone());
    } else {
        let entity = world.spawn(EntityName(VOXEL_WORLD_ENTITY_NAME.to_string()));
        world.insert(entity, settings.clone());
    }
}

pub(super) fn load_game_mode_config(world: &mut World) -> GameModeConfig {
    // Resource is the single source of truth.
    if let Some(config) = world.resource::<GameModeConfig>().cloned() {
        return config;
    }

    // Backward compat: migrate from entity component (old scene files) to resource.
    if let Some(entity) = voxel_world_entity(world) {
        if let Some(config) = world.get::<GameModeConfig>(entity).cloned() {
            world.insert_resource(config.clone());
            if let Some(physics_world) = world.resource_mut::<forge_physics::PhysicsWorld>() {
                physics_world.set_gravity(config.gravity);
            }
            return config;
        }
    }

    let config = GameModeConfig::default();
    store_game_mode_config(world, &config);
    config
}

pub(super) fn store_game_mode_config(world: &mut World, config: &GameModeConfig) {
    world.insert_resource(config.clone());
    if let Some(physics_world) = world.resource_mut::<forge_physics::PhysicsWorld>() {
        physics_world.set_gravity(config.gravity);
    }
}

pub(super) fn response_with_voxel_state(
    status: &str,
    state: &VoxelWorldAuthoringState,
) -> EngineResponse {
    EngineResponse::success(serde_json::json!({
        "status": status,
        "settings": serde_json::to_value(&state.settings).unwrap_or_else(|_| serde_json::json!({})),
        "edit_count": state.settings.edits.len(),
        "regeneration_count": state.regeneration_count,
    }))
}

pub(super) fn load_voxel_world_state(
    world: &mut World,
) -> Result<VoxelWorldAuthoringState, EngineResponse> {
    if let Some(state) = world.resource::<VoxelWorldAuthoringState>() {
        return Ok(state.clone());
    }

    let Some(entity) = voxel_world_entity(world) else {
        return Err(EngineResponse::error_with_suggestion(
            "VOXEL_WORLD_NOT_FOUND",
            "No voxel world has been created yet.",
            "Use forge_create_voxel_world first.",
        ));
    };
    let settings = world
        .get::<VoxelWorldSettings>(entity)
        .cloned()
        .unwrap_or_default();
    let state = VoxelWorldAuthoringState {
        settings,
        regeneration_count: 0,
    };
    world.insert_resource(state.clone());
    Ok(state)
}

pub(super) fn update_voxel_world_state(
    world: &mut World,
    f: impl FnOnce(&mut VoxelWorldAuthoringState),
) -> Result<VoxelWorldAuthoringState, EngineResponse> {
    let mut state = load_voxel_world_state(world)?;
    f(&mut state);
    store_voxel_world_settings(world, &state.settings);
    world.insert_resource(state.clone());
    Ok(state)
}

// ─────────────────────────────────────────────────────────────────────────────
// Main dispatch
// ─────────────────────────────────────────────────────────────────────────────

/// Execute an `EngineCommand` against the given `World`, returning an
/// `EngineResponse`.
pub fn execute_command(world: &mut World, cmd: EngineCommand) -> EngineResponse {
    use audio::execute_play_sound;
    use assets::{execute_list_assets, execute_screenshot};
    use component::{
        execute_add_component, execute_list_component_types, execute_remove_component,
        execute_set_component,
    };
    use entity::{
        execute_clear_selection, execute_despawn_entity, execute_duplicate_entity,
        execute_find_entities_by_type, execute_get_component, execute_get_entity_info,
        execute_get_selection, execute_list_entities, execute_move_entity, execute_place_entity,
        execute_rotate_entity, execute_scale_entity, execute_select_entity, execute_spawn_entity,
    };
    use logs::execute_get_logs;
    use material::{
        execute_create_material, execute_delete_material, execute_edit_material,
        execute_get_materials,
    };
    use playmode::{
        execute_add_spawn_point, execute_enter_play_mode, execute_exit_play_mode,
        execute_get_game_mode, execute_play, execute_set_game_mode, execute_stop,
    };
    use renderer::{execute_get_renderer_settings, execute_set_renderer_settings};
    use scene::{execute_get_scene_tree, execute_load_scene, execute_save_scene};
    use script::execute_run_rhai;
    use voxel::{
        execute_add_voxel_material, execute_append_voxel_edit, execute_create_voxel_world,
        execute_get_voxel_world, execute_regenerate_voxel_world, execute_set_character_property,
        execute_set_voxel_meshing_mode, execute_set_voxel_physics, execute_spawn_player,
        execute_teleport_player, execute_update_voxel_material, execute_update_voxel_world,
        validate_fill_region, validate_sculpt_sphere, MAX_COORD,
    };

    use forge_terrain::VoxelEditOp;

    match cmd {
        EngineCommand::ListEntities => execute_list_entities(world),
        EngineCommand::SpawnEntity {
            name,
            components: _,
        } => execute_spawn_entity(world, name),
        EngineCommand::DespawnEntity { name } => execute_despawn_entity(world, &name),
        EngineCommand::LoadScene { path } => execute_load_scene(world, &path),
        EngineCommand::SaveScene { path } => execute_save_scene(world, &path),
        EngineCommand::GetSceneTree => execute_get_scene_tree(world),
        EngineCommand::GetComponent { entity, component } => {
            execute_get_component(world, &entity, &component)
        }
        EngineCommand::SetComponent {
            entity,
            component,
            data,
        } => execute_set_component(world, &entity, &component, data),
        EngineCommand::AddComponent {
            entity,
            component,
            data,
        } => execute_add_component(world, &entity, &component, data),
        EngineCommand::RemoveComponent { entity, component } => {
            execute_remove_component(world, &entity, &component)
        }
        EngineCommand::ListComponentTypes => execute_list_component_types(),
        EngineCommand::ListAssets { asset_type } => execute_list_assets(asset_type),
        EngineCommand::Play => execute_play(world),
        EngineCommand::Stop => execute_stop(world),
        EngineCommand::Screenshot {
            width,
            height,
            path,
        } => execute_screenshot(world, width, height, path),
        EngineCommand::GetLogs { count, level, module_prefix, since_tick } => {
            execute_get_logs(world, count, level, module_prefix, since_tick)
        }
        EngineCommand::RunRhai { code } => execute_run_rhai(world, &code),
        EngineCommand::CreateVoxelWorld { settings } => execute_create_voxel_world(world, settings),
        EngineCommand::GetVoxelWorld => execute_get_voxel_world(world),
        EngineCommand::UpdateVoxelWorld { settings } => execute_update_voxel_world(world, settings),
        EngineCommand::RegenerateVoxelWorld => execute_regenerate_voxel_world(world),
        EngineCommand::SetVoxel {
            pos,
            material,
            density,
        } => {
            if pos.iter().any(|c| c.abs() > MAX_COORD) {
                EngineResponse::error(
                    "invalid_region",
                    format!(
                        "SetVoxel pos {:?} out of bounds (|coord| must be <= {MAX_COORD})",
                        pos
                    ),
                )
            } else {
                execute_append_voxel_edit(
                    world,
                    VoxelEditOp::SetVoxel {
                        pos,
                        material,
                        density,
                    },
                )
            }
        }
        EngineCommand::FillRegion {
            min,
            max,
            material,
            density,
        } => match validate_fill_region(min, max) {
            Ok(()) => execute_append_voxel_edit(
                world,
                VoxelEditOp::FillRegion {
                    min,
                    max,
                    material,
                    density,
                },
            ),
            Err(err) => err,
        },
        EngineCommand::SculptSphere {
            center,
            radius,
            material,
            density,
        } => match validate_sculpt_sphere(center, radius) {
            Ok(()) => execute_append_voxel_edit(
                world,
                VoxelEditOp::SculptSphere {
                    center,
                    radius,
                    material,
                    density,
                },
            ),
            Err(err) => err,
        },
        EngineCommand::AddVoxelMaterial {
            name,
            color,
            hardness,
            rarity,
            emissive,
            roughness,
            metallic,
            texture_scale,
            albedo_texture,
            normal_texture,
            roughness_metallic_texture,
        } => execute_add_voxel_material(
            world,
            name,
            color,
            hardness,
            rarity,
            emissive,
            roughness,
            metallic,
            texture_scale,
            albedo_texture,
            normal_texture,
            roughness_metallic_texture,
        ),
        EngineCommand::UpdateVoxelMaterial {
            name,
            color,
            roughness,
            metallic,
            texture_scale,
            albedo_texture,
            normal_texture,
            roughness_metallic_texture,
        } => execute_update_voxel_material(
            world,
            name,
            color,
            roughness,
            metallic,
            texture_scale,
            albedo_texture,
            normal_texture,
            roughness_metallic_texture,
        ),
        EngineCommand::SetMeshingMode { mode, smoothness } => {
            execute_set_voxel_meshing_mode(world, mode, smoothness)
        }
        EngineCommand::SetVoxelPhysics {
            enabled,
            max_evaluations_per_tick,
            max_collapses_per_tick,
            tick_interval,
        } => execute_set_voxel_physics(
            world,
            enabled,
            max_evaluations_per_tick,
            max_collapses_per_tick,
            tick_interval,
        ),
        EngineCommand::SpawnPlayer {
            position,
            name,
            camera_mode,
        } => execute_spawn_player(world, position, name, camera_mode),
        EngineCommand::TeleportPlayer { name, position } => {
            execute_teleport_player(world, &name, position)
        }
        EngineCommand::SetCharacterProperty {
            name,
            property,
            value,
        } => execute_set_character_property(world, &name, &property, value),
        EngineCommand::EnterPlayMode => execute_enter_play_mode(world),
        EngineCommand::ExitPlayMode => execute_exit_play_mode(world),
        EngineCommand::SetGameMode { property, value } => {
            execute_set_game_mode(world, &property, value)
        }
        EngineCommand::GetGameMode => execute_get_game_mode(world),
        EngineCommand::AddSpawnPoint {
            position,
            label,
            is_default,
        } => execute_add_spawn_point(world, position, label, is_default),

        // ── Material Management ──
        EngineCommand::GetMaterials => execute_get_materials(world),
        EngineCommand::CreateMaterial {
            name,
            color,
            roughness,
            metallic,
            emissive,
            transparent,
            hardness,
            ai_prompt,
        } => execute_create_material(
            world,
            name,
            color,
            roughness,
            metallic,
            emissive,
            transparent,
            hardness,
            ai_prompt,
        ),
        EngineCommand::EditMaterial {
            name,
            color,
            roughness,
            metallic,
        } => execute_edit_material(world, name, color, roughness, metallic),
        EngineCommand::DeleteMaterial { name } => execute_delete_material(world, name),

        // ── Renderer Settings ──
        EngineCommand::GetRendererSettings => execute_get_renderer_settings(world),
        EngineCommand::SetRendererSettings { data } => execute_set_renderer_settings(world, data),

        // ── Entity Placement / Transform ──
        EngineCommand::PlaceEntity {
            name,
            position,
            mesh,
            material,
            components,
        } => execute_place_entity(world, name, position, mesh, material, components),
        EngineCommand::MoveEntity { name, position } => execute_move_entity(world, &name, position),
        EngineCommand::RotateEntity { name, rotation } => {
            execute_rotate_entity(world, &name, rotation)
        }
        EngineCommand::ScaleEntity { name, scale } => execute_scale_entity(world, &name, scale),
        EngineCommand::DuplicateEntity { name, new_name } => {
            execute_duplicate_entity(world, &name, new_name)
        }

        // ── Selection ──
        EngineCommand::SelectEntity { name } => execute_select_entity(world, &name),
        EngineCommand::GetSelection => execute_get_selection(world),
        EngineCommand::ClearSelection => execute_clear_selection(world),

        // ── Scene Info ──
        EngineCommand::GetEntityInfo { name } => execute_get_entity_info(world, &name),
        EngineCommand::FindEntitiesByType { component } => {
            execute_find_entities_by_type(world, &component)
        }

        // ── HUD ──
        EngineCommand::SetHud { elements } => hud::execute_set_hud(world, elements),

        // ── Audio ──
        EngineCommand::PlaySound {
            clip,
            volume,
            looping,
        } => execute_play_sound(world, clip, volume, looping),

        // ── AI Dev Loop: Cargo tooling ──
        EngineCommand::Build(params) => {
            build::execute_build(params.package, params.release, params.manifest_path)
        }
        EngineCommand::Test(params) => {
            build::execute_test(params.package, params.test_name, params.manifest_path)
        }
        EngineCommand::Clippy(params) => {
            build::execute_clippy(params.package, params.manifest_path)
        }

        // ── Input Replay (W5) ──
        EngineCommand::InjectInput(params) => input::execute_inject_input(world, params),

        // ── Frame-control / AI dev loop (FIX-B) ──
        EngineCommand::StepFrames { frames } => {
            playmode::execute_step(world, frames)
        }
        EngineCommand::PauseSim => playmode::execute_pause(world),
        EngineCommand::ResumeSim => playmode::execute_resume(world),
        EngineCommand::SetTimeScale { scale } => {
            playmode::execute_set_time_scale(world, scale)
        }
        EngineCommand::GetEvents { since_tick } => {
            observe::execute_get_events(world, since_tick)
        }
        EngineCommand::ValidateScene { path } => {
            scene::execute_validate_scene(world, path.as_deref())
        }

        // ── Observation (FIX-A) ──
        EngineCommand::Observe => observe::execute_observe(world),
        EngineCommand::ObserveDiff { since_tick } => {
            observe::execute_observe_diff(world, since_tick)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_scripting::ScriptEngine;
    use forge_scene::spawner::EntityName;
    use forge_terrain::VoxelEditOp;

    #[test]
    fn test_list_entities_empty() {
        let mut world = World::new();
        let resp = execute_command(&mut world, EngineCommand::ListEntities);
        assert!(resp.is_success());
        match resp {
            EngineResponse::Success(data) => {
                let arr = data.as_array().unwrap();
                assert!(arr.is_empty());
            }
            _ => panic!("Expected success"),
        }
    }

    #[test]
    fn test_spawn_and_list() {
        let mut world = World::new();
        let resp = execute_command(
            &mut world,
            EngineCommand::SpawnEntity {
                name: "Player".to_string(),
                components: vec![],
            },
        );
        assert!(resp.is_success());

        let resp = execute_command(&mut world, EngineCommand::ListEntities);
        match resp {
            EngineResponse::Success(data) => {
                let arr = data.as_array().unwrap();
                assert_eq!(arr.len(), 1);
                assert_eq!(arr[0]["name"], "Player");
            }
            _ => panic!("Expected success"),
        }
    }

    #[test]
    fn test_despawn_by_name() {
        let mut world = World::new();
        execute_command(
            &mut world,
            EngineCommand::SpawnEntity {
                name: "Enemy".to_string(),
                components: vec![],
            },
        );

        let resp = execute_command(
            &mut world,
            EngineCommand::DespawnEntity {
                name: "Enemy".to_string(),
            },
        );
        assert!(resp.is_success());

        // Should be empty now.
        let resp = execute_command(&mut world, EngineCommand::ListEntities);
        match resp {
            EngineResponse::Success(data) => {
                assert!(data.as_array().unwrap().is_empty());
            }
            _ => panic!("Expected success"),
        }
    }

    #[test]
    fn test_despawn_not_found() {
        let mut world = World::new();
        let resp = execute_command(
            &mut world,
            EngineCommand::DespawnEntity {
                name: "Ghost".to_string(),
            },
        );
        assert!(!resp.is_success());
    }

    #[test]
    fn test_unimplemented_returns_success() {
        let mut world = World::new();
        let resp = execute_command(&mut world, EngineCommand::Play);
        assert!(resp.is_success());
    }

    #[test]
    fn test_run_rhai_executes_against_world() {
        let mut world = World::new();
        world.insert_resource(ScriptEngine::new());

        let entity = world.spawn(EntityName("Target".to_string()));
        let entity_id = entity.to_bits() as i64;

        let code = format!("despawn_entity({});", entity_id);
        let resp = execute_command(&mut world, EngineCommand::RunRhai { code });
        assert!(resp.is_success());
        assert!(!world.is_alive(entity));
    }

    #[test]
    fn test_voxel_world_create_and_get() {
        let mut world = World::new();
        let settings = VoxelWorldSettings {
            chunk_load_radius: 4,
            voxel_size: 0.5,
            world_gen: forge_terrain::WorldGenConfig {
                seed: 123,
                ..Default::default()
            },
            ..Default::default()
        };
        let create = execute_command(&mut world, EngineCommand::CreateVoxelWorld { settings });
        assert!(create.is_success());

        let get = execute_command(&mut world, EngineCommand::GetVoxelWorld);
        assert!(get.is_success());
        if let EngineResponse::Success(data) = get {
            assert_eq!(data["settings"]["chunk_load_radius"], 4);
            assert_eq!(data["settings"]["world_gen"]["seed"], 123);
            assert_eq!(data["edit_count"], 0);
        } else {
            panic!("Expected success");
        }
    }

    #[test]
    fn test_voxel_edit_appends_to_persisted_log() {
        let mut world = World::new();
        execute_command(
            &mut world,
            EngineCommand::CreateVoxelWorld {
                settings: VoxelWorldSettings {
                    world_gen: forge_terrain::WorldGenConfig {
                        seed: 7,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            },
        );

        let edit = execute_command(
            &mut world,
            EngineCommand::SetVoxel {
                pos: [1, 2, 3],
                material: "Stone".to_string(),
                density: 0.75,
            },
        );
        assert!(edit.is_success());

        let get = execute_command(&mut world, EngineCommand::GetVoxelWorld);
        assert!(get.is_success());
        if let EngineResponse::Success(data) = get {
            assert_eq!(data["edit_count"], 1);
            let edit: VoxelEditOp =
                serde_json::from_value(data["settings"]["edits"][0].clone()).expect("valid edit");
            match edit {
                VoxelEditOp::SetVoxel {
                    pos,
                    material,
                    density,
                } => {
                    assert_eq!(pos, [1, 2, 3]);
                    assert_eq!(material, "Stone");
                    assert!((density - 0.75).abs() < f32::EPSILON);
                }
                other => panic!("expected set voxel edit, got {:?}", other),
            }
        } else {
            panic!("Expected success");
        }
    }
}
