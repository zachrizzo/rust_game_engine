//! Command executor — runs EngineCommands against a live ECS World.

use forge_ecs::{Entity, QueryState, World};
use forge_math::Transform;
use forge_physics::{
    CameraMode, CharacterController, Collider, ColliderShape, GameModeConfig, PlayerClass,
    RigidBody, RigidBodyType, SpawnBehavior, SpawnPlayerOpts, SpawnPoint, spawn_player_entity,
};
use forge_renderer::{Camera, DirectionalLight, MeshRenderer, PointLight, SpotLight};
use forge_scene::spawner::EntityName;
use forge_scripting::{Script, ScriptEngine};
use forge_terrain::voxel::config::MeshingMode;
use forge_terrain::{
    VOXEL_WORLD_ENTITY_NAME, VoxelEditOp, VoxelMaterial, VoxelMaterialId, VoxelWorldSettings,
};
use glam::{Quat, Vec3};

use crate::bridge::{EngineCommand, EngineResponse};

// ── DRY FIX: Valid component types listed once ──

/// Canonical list of valid component type names, used by get/set/add/remove/find.
const VALID_COMPONENT_TYPES: &[&str] = &[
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
fn valid_component_suggestion() -> String {
    format!("Valid types: {}", VALID_COMPONENT_TYPES.join(", "))
}

/// Return an `UNKNOWN_COMPONENT` error with the canonical suggestion.
fn unknown_component_error(component: &str) -> EngineResponse {
    EngineResponse::error_with_suggestion(
        "UNKNOWN_COMPONENT",
        format!("Unknown component type: '{}'", component),
        valid_component_suggestion(),
    )
}

// ── DRY FIX (new-1): COMPONENT_NOT_FOUND error helper ──

/// Return a `COMPONENT_NOT_FOUND` error for a missing component on an entity.
/// This pattern was repeated 12+ times across get/set component handlers.
fn component_not_found(entity_name: &str, component: &str) -> EngineResponse {
    EngineResponse::error(
        "COMPONENT_NOT_FOUND",
        format!("Entity '{}' has no {}", entity_name, component),
    )
}

// ── DRY FIX: CameraMode string parsing ──

/// Parse a `CameraMode` from common string representations.
/// Returns `None` if the string is not recognized.
fn parse_camera_mode(s: &str) -> Option<CameraMode> {
    match s {
        "third_person" | "ThirdPerson" => Some(CameraMode::ThirdPerson),
        "first_person" | "FirstPerson" => Some(CameraMode::FirstPerson),
        _ => None,
    }
}

// ── DRY FIX: RigidBodyType string parsing ──

/// Parse a `RigidBodyType` from common string representations, with a fallback default.
fn parse_rigid_body_type(s: &str, default: RigidBodyType) -> RigidBodyType {
    match s {
        "Dynamic" | "dynamic" => RigidBodyType::Dynamic,
        "Fixed" | "fixed" | "Static" | "static" => RigidBodyType::Fixed,
        "KinematicPositionBased" | "kinematic_position" => RigidBodyType::KinematicPositionBased,
        "KinematicVelocityBased" | "kinematic_velocity" => RigidBodyType::KinematicVelocityBased,
        _ => default,
    }
}

// ── DRY FIX: ColliderShape JSON parsing (from serde_json::Value) ──

/// Parse a `ColliderShape` from a JSON object with a "type" field.
/// Falls back to the provided `default` when the shape type is unknown.
fn parse_collider_shape_from_json(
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

// ── DRY FIX: ColliderShape JSON serialization ──

/// Serialize a `ColliderShape` to a JSON value.
fn collider_shape_to_json(shape: &ColliderShape) -> serde_json::Value {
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

// ── DRY FIX: Transform set-or-insert helper ──

/// Update an entity's `Transform` via a closure. If the entity has no `Transform`,
/// one is created with `Transform::default()`, the closure is applied, then it's inserted.
/// Returns `true` if a new Transform was added (vs. modifying an existing one).
fn modify_or_insert_transform(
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

// ── DRY FIX: Extract optional f32 from JSON data (executor-side) ──

/// Extract an optional `f32` from a JSON object field.
/// Shorthand for `data.get(key).and_then(|v| v.as_f64()).map(|v| v as f32)`.
fn json_f32(data: &serde_json::Value, key: &str) -> Option<f32> {
    data.get(key).and_then(|v| v.as_f64()).map(|v| v as f32)
}

// ── DRY FIX: Next material ID calculation ──

/// Calculate the next available `VoxelMaterialId` from existing materials.
fn next_material_id(materials: &[VoxelMaterial]) -> VoxelMaterialId {
    let next = materials
        .iter()
        .map(|m| m.id.0)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    VoxelMaterialId(next)
}

// ── DRY FIX: Check if entity has a component by name ──

/// Check whether an entity has a component identified by its string name.
/// Returns `None` if the component name is not recognized (caller should emit
/// an `UNKNOWN_COMPONENT` error).
fn entity_has_component(world: &World, entity: Entity, component: &str) -> Option<bool> {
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

/// Simple in-memory log buffer resource for GetLogs.
pub struct LogBuffer {
    pub entries: Vec<String>,
    pub max_entries: usize,
}

/// MCP-side serialized voxel world authoring state.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct VoxelWorldAuthoringState {
    pub settings: VoxelWorldSettings,
    pub regeneration_count: u64,
}

impl LogBuffer {
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_entries,
        }
    }

    pub fn push(&mut self, msg: String) {
        if self.entries.len() >= self.max_entries {
            self.entries.remove(0);
        }
        self.entries.push(msg);
    }
}

/// Execute an `EngineCommand` against the given `World`, returning an
/// `EngineResponse`.
pub fn execute_command(world: &mut World, cmd: EngineCommand) -> EngineResponse {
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
        EngineCommand::Screenshot { output_path } => {
            // Placeholder — real implementation needs GPU readback.
            EngineResponse::success(serde_json::json!({
                "status": "placeholder",
                "message": "Screenshot capture requires GPU readback (not yet implemented)",
                "output_path": output_path,
            }))
        }
        EngineCommand::GetLogs { count } => execute_get_logs(world, count),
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
    }
}

fn voxel_world_entity(world: &World) -> Option<Entity> {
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

fn store_voxel_world_settings(world: &mut World, settings: &VoxelWorldSettings) {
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

fn load_game_mode_config(world: &mut World) -> GameModeConfig {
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

fn store_game_mode_config(world: &mut World, config: &GameModeConfig) {
    // GameModeConfig is only stored as a resource (single source of truth).
    world.insert_resource(config.clone());
    if let Some(physics_world) = world.resource_mut::<forge_physics::PhysicsWorld>() {
        physics_world.set_gravity(config.gravity);
    }
}

fn response_with_voxel_state(status: &str, state: &VoxelWorldAuthoringState) -> EngineResponse {
    EngineResponse::success(serde_json::json!({
        "status": status,
        "settings": serde_json::to_value(&state.settings).unwrap_or_else(|_| serde_json::json!({})),
        "edit_count": state.settings.edits.len(),
        "regeneration_count": state.regeneration_count,
    }))
}

fn load_voxel_world_state(world: &mut World) -> Result<VoxelWorldAuthoringState, EngineResponse> {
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

fn update_voxel_world_state(
    world: &mut World,
    f: impl FnOnce(&mut VoxelWorldAuthoringState),
) -> Result<VoxelWorldAuthoringState, EngineResponse> {
    let mut state = load_voxel_world_state(world)?;
    f(&mut state);
    store_voxel_world_settings(world, &state.settings);
    world.insert_resource(state.clone());
    Ok(state)
}

fn execute_create_voxel_world(world: &mut World, settings: VoxelWorldSettings) -> EngineResponse {
    if let Err(err) = validate_voxel_world_settings(&settings) {
        return err;
    }
    let state = VoxelWorldAuthoringState {
        settings,
        regeneration_count: 1,
    };
    store_voxel_world_settings(world, &state.settings);
    world.insert_resource(state.clone());
    response_with_voxel_state("voxel_world_created", &state)
}

fn execute_get_voxel_world(world: &mut World) -> EngineResponse {
    match load_voxel_world_state(world) {
        Ok(state) => response_with_voxel_state("voxel_world_loaded", &state),
        Err(err) => err,
    }
}

fn execute_update_voxel_world(world: &mut World, settings: VoxelWorldSettings) -> EngineResponse {
    if let Err(err) = validate_voxel_world_settings(&settings) {
        return err;
    }
    match update_voxel_world_state(world, |state| {
        state.settings = settings;
        state.regeneration_count += 1;
    }) {
        Ok(state) => response_with_voxel_state("voxel_world_updated", &state),
        Err(err) => err,
    }
}

fn execute_regenerate_voxel_world(world: &mut World) -> EngineResponse {
    match update_voxel_world_state(world, |state| {
        state.regeneration_count += 1;
    }) {
        Ok(state) => response_with_voxel_state("voxel_world_regenerated", &state),
        Err(err) => err,
    }
}

/// Upper bound on voxel edits invoked from LLM tool calls.
///
/// Without this, a tool call like `FillRegion { min: [-1e6; 3], max: [1e6; 3] }`
/// would allocate/iterate trillions of voxels on regeneration. The bound is
/// generous enough for real edits (a 512³ block fills ~134M voxels) while
/// preventing accidental or adversarial DoS of the host.
const MAX_COORD: i32 = 100_000;
const MAX_FILL_VOXELS: u64 = 128 * 1024 * 1024; // 128M
const MAX_SCULPT_RADIUS: f32 = 4096.0;

fn validate_fill_region(min: [i32; 3], max: [i32; 3]) -> Result<(), EngineResponse> {
    for axis in 0..3 {
        if min[axis] > max[axis] {
            return Err(EngineResponse::error(
                "invalid_region",
                format!(
                    "FillRegion min[{axis}]={} exceeds max[{axis}]={}",
                    min[axis], max[axis]
                ),
            ));
        }
        if min[axis].abs() > MAX_COORD || max[axis].abs() > MAX_COORD {
            return Err(EngineResponse::error(
                "invalid_region",
                format!(
                    "FillRegion coordinate out of bounds (|coord| must be <= {MAX_COORD}); \
                     got min={:?}, max={:?}",
                    min, max
                ),
            ));
        }
    }
    let extent = [
        (max[0] - min[0]) as u64 + 1,
        (max[1] - min[1]) as u64 + 1,
        (max[2] - min[2]) as u64 + 1,
    ];
    let volume = extent[0]
        .saturating_mul(extent[1])
        .saturating_mul(extent[2]);
    if volume > MAX_FILL_VOXELS {
        return Err(EngineResponse::error(
            "region_too_large",
            format!("FillRegion volume {volume} voxels exceeds MAX_FILL_VOXELS={MAX_FILL_VOXELS}"),
        ));
    }
    Ok(())
}

fn validate_sculpt_sphere(center: [f32; 3], radius: f32) -> Result<(), EngineResponse> {
    if !radius.is_finite() || radius <= 0.0 {
        return Err(EngineResponse::error(
            "invalid_radius",
            format!("SculptSphere radius must be finite and positive; got {radius}"),
        ));
    }
    if radius > MAX_SCULPT_RADIUS {
        return Err(EngineResponse::error(
            "radius_too_large",
            format!("SculptSphere radius {radius} exceeds MAX_SCULPT_RADIUS={MAX_SCULPT_RADIUS}"),
        ));
    }
    for axis in 0..3 {
        if !center[axis].is_finite() || center[axis].abs() > MAX_COORD as f32 {
            return Err(EngineResponse::error(
                "invalid_center",
                format!(
                    "SculptSphere center[{axis}]={} must be finite and |coord| <= {MAX_COORD}",
                    center[axis]
                ),
            ));
        }
    }
    Ok(())
}

/// Guard against absurd voxel-world settings coming from LLM tool calls.
///
/// The tool interface deserializes arbitrary JSON into `VoxelWorldSettings`, so
/// negative/huge values slip past type checking. Clamping here keeps the host
/// alive if an LLM suggests `chunk_load_radius = 999999`.
fn validate_voxel_world_settings(settings: &VoxelWorldSettings) -> Result<(), EngineResponse> {
    const MAX_LOAD_RADIUS: u32 = 64;
    if settings.chunk_load_radius > MAX_LOAD_RADIUS {
        return Err(EngineResponse::error(
            "radius_too_large",
            format!(
                "chunk_load_radius {} exceeds MAX_LOAD_RADIUS={MAX_LOAD_RADIUS}",
                settings.chunk_load_radius
            ),
        ));
    }
    // Edits get validated individually via the validate_* helpers on the
    // FillRegion / SculptSphere paths, but a freshly-submitted settings blob
    // can carry a list of edits we never saw. Re-check each here.
    for edit in &settings.edits {
        match edit {
            VoxelEditOp::FillRegion { min, max, .. } => {
                validate_fill_region(*min, *max)?;
            }
            VoxelEditOp::SculptSphere { center, radius, .. } => {
                validate_sculpt_sphere(*center, *radius)?;
            }
            VoxelEditOp::SetVoxel { pos, .. } => {
                if pos.iter().any(|c| c.abs() > MAX_COORD) {
                    return Err(EngineResponse::error(
                        "invalid_region",
                        format!(
                            "SetVoxel pos {:?} out of bounds (|coord| must be <= {MAX_COORD})",
                            pos
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
}

fn execute_append_voxel_edit(world: &mut World, edit: VoxelEditOp) -> EngineResponse {
    let edit_value = serde_json::to_value(&edit).unwrap_or_else(|_| serde_json::json!({}));
    match update_voxel_world_state(world, |state| {
        state.settings.edits.push(edit);
        state.regeneration_count += 1;
    }) {
        Ok(state) => EngineResponse::success(serde_json::json!({
            "status": "voxel_edit_applied",
            "edit": edit_value,
            "settings": serde_json::to_value(&state.settings).unwrap_or_else(|_| serde_json::json!({})),
            "edit_count": state.settings.edits.len(),
            "regeneration_count": state.regeneration_count,
        })),
        Err(err) => err,
    }
}

fn execute_add_voxel_material(
    world: &mut World,
    name: String,
    color: [f32; 3],
    hardness: f32,
    rarity: f32,
    emissive: bool,
    roughness: Option<f32>,
    metallic: Option<f32>,
    texture_scale: Option<f32>,
    albedo_texture: Option<String>,
    normal_texture: Option<String>,
    roughness_metallic_texture: Option<String>,
) -> EngineResponse {
    match update_voxel_world_state(world, |state| {
        state.settings.materials.push(VoxelMaterial {
            id: next_material_id(&state.settings.materials),
            name,
            color,
            hardness,
            rarity,
            emissive,
            transparent: false,
            roughness: roughness.unwrap_or(0.8),
            metallic: metallic.unwrap_or(0.0),
            texture_scale: texture_scale.unwrap_or(1.0),
            albedo_texture,
            normal_texture,
            roughness_metallic_texture,
            detail_fade_start: 32.0,
            detail_fade_end: 64.0,
        });
        state.regeneration_count += 1;
    }) {
        Ok(state) => response_with_voxel_state("material_added", &state),
        Err(err) => err,
    }
}

fn execute_update_voxel_material(
    world: &mut World,
    name: String,
    color: Option<[f32; 3]>,
    roughness: Option<f32>,
    metallic: Option<f32>,
    texture_scale: Option<f32>,
    albedo_texture: Option<String>,
    normal_texture: Option<String>,
    roughness_metallic_texture: Option<String>,
) -> EngineResponse {
    match update_voxel_world_state(world, |state| {
        if let Some(mat) = state.settings.materials.iter_mut().find(|m| m.name == name) {
            if let Some(c) = color {
                mat.color = c;
            }
            if let Some(r) = roughness {
                mat.roughness = r;
            }
            if let Some(m) = metallic {
                mat.metallic = m;
            }
            if let Some(ts) = texture_scale {
                mat.texture_scale = ts;
            }
            if albedo_texture.is_some() {
                mat.albedo_texture = albedo_texture;
            }
            if normal_texture.is_some() {
                mat.normal_texture = normal_texture;
            }
            if roughness_metallic_texture.is_some() {
                mat.roughness_metallic_texture = roughness_metallic_texture;
            }
            state.regeneration_count += 1;
        }
    }) {
        Ok(state) => {
            let found = state.settings.materials.iter().any(|m| m.name == name);
            if found {
                response_with_voxel_state("material_updated", &state)
            } else {
                EngineResponse::error_with_suggestion(
                    "MATERIAL_NOT_FOUND",
                    format!("No material named '{}'", name),
                    "Use forge_add_voxel_material to create it first, or check existing material names.",
                )
            }
        }
        Err(err) => err,
    }
}

fn execute_set_voxel_meshing_mode(
    world: &mut World,
    mode: String,
    smoothness: f32,
) -> EngineResponse {
    match update_voxel_world_state(world, |state| {
        state.settings.meshing_mode = match mode.to_ascii_lowercase().as_str() {
            "blocky" => MeshingMode::Blocky,
            "marching_cubes" | "marching cubes" | "surface_nets" | "surface nets" => {
                MeshingMode::MarchingCubes
            }
            _ => state.settings.meshing_mode,
        };
        state.settings.smoothness = smoothness.clamp(0.0, 1.0);
        state.regeneration_count += 1;
    }) {
        Ok(state) => response_with_voxel_state("meshing_mode_set", &state),
        Err(err) => err,
    }
}

fn execute_set_voxel_physics(
    world: &mut World,
    enabled: bool,
    max_evaluations_per_tick: Option<usize>,
    max_collapses_per_tick: Option<usize>,
    tick_interval: Option<u32>,
) -> EngineResponse {
    match update_voxel_world_state(world, |state| {
        state.settings.physics.enabled = enabled;
        if let Some(max_eval) = max_evaluations_per_tick {
            state.settings.physics.max_evaluations_per_tick = max_eval;
        }
        if let Some(max_col) = max_collapses_per_tick {
            state.settings.physics.max_collapses_per_tick = max_col;
        }
        if let Some(interval) = tick_interval {
            state.settings.physics.tick_interval = interval;
        }
        state.regeneration_count += 1;
    }) {
        Ok(state) => response_with_voxel_state("voxel_physics_updated", &state),
        Err(err) => err,
    }
}

// ── Implemented commands ──

fn execute_list_entities(world: &World) -> EngineResponse {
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

fn execute_spawn_entity(world: &mut World, name: String) -> EngineResponse {
    let entity = world.spawn(EntityName(name.clone()));
    EngineResponse::success(serde_json::json!({
        "entity_id": entity.index(),
        "name": name,
    }))
}

fn execute_despawn_entity(world: &mut World, name: &str) -> EngineResponse {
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

fn execute_load_scene(world: &mut World, path: &str) -> EngineResponse {
    match forge_scene::load_scene(std::path::Path::new(path)) {
        Ok(scene) => {
            let spawner = forge_scene::SceneSpawner::new();
            match spawner.spawn_scene(world, &scene) {
                Ok(entities) => {
                    let config = load_game_mode_config(world);
                    EngineResponse::success(serde_json::json!({
                        "spawned": entities.len(),
                        "path": path,
                        "game_mode": serde_json::to_value(&config).unwrap_or_else(|_| serde_json::json!({})),
                    }))
                }
                Err(e) => EngineResponse::error("SPAWN_FAILED", e.to_string()),
            }
        }
        Err(e) => EngineResponse::error_with_suggestion(
            "LOAD_FAILED",
            e.to_string(),
            "Check that the file exists and is valid .scene.ron format",
        ),
    }
}

fn execute_save_scene(world: &mut World, path: &str) -> EngineResponse {
    let _ = load_game_mode_config(world);
    let spawner = forge_scene::SceneSpawner::new();
    match spawner.save_world(world) {
        Ok(scene) => match forge_scene::save_scene(&scene, std::path::Path::new(path)) {
            Ok(()) => EngineResponse::success(serde_json::json!({
                "saved": path,
                "entity_count": scene.entities.len(),
            })),
            Err(e) => EngineResponse::error("SAVE_FAILED", e.to_string()),
        },
        Err(e) => EngineResponse::error("SERIALIZE_FAILED", e.to_string()),
    }
}

fn execute_get_scene_tree(world: &World) -> EngineResponse {
    use forge_scene::spawner::{Children, Parent};

    let mut query =
        QueryState::<(Entity, &EntityName, Option<&Parent>, Option<&Children>)>::new(world);
    let all: Vec<_> = query.collect(world);

    let tree: Vec<serde_json::Value> = all
        .iter()
        .filter(|(_, _, parent, _)| parent.is_none()) // roots only
        .map(|(entity, name, _, children)| build_tree_node(*entity, &name.0, *children, &all))
        .collect();

    EngineResponse::success(serde_json::json!(tree))
}

fn build_tree_node(
    entity: Entity,
    name: &str,
    children: Option<&forge_scene::Children>,
    all: &[(
        Entity,
        &EntityName,
        Option<&forge_scene::spawner::Parent>,
        Option<&forge_scene::Children>,
    )],
) -> serde_json::Value {
    let child_nodes: Vec<serde_json::Value> = children
        .map(|c| {
            c.0.iter()
                .filter_map(|child_entity| {
                    all.iter()
                        .find(|(e, _, _, _)| *e == *child_entity)
                        .map(|(e, n, _, ch)| build_tree_node(*e, &n.0, *ch, all))
                })
                .collect()
        })
        .unwrap_or_default();

    serde_json::json!({
        "entity_id": entity.index(),
        "name": name,
        "children": child_nodes,
    })
}

// ── Play / Stop ──

fn execute_play(world: &mut World) -> EngineResponse {
    world.insert_resource(forge_physics::PhysicsActive);
    world.insert_resource(forge_scripting::ScriptingActive);
    EngineResponse::success(serde_json::json!({"status": "playing"}))
}

fn execute_stop(world: &mut World) -> EngineResponse {
    world.remove_resource::<forge_physics::PhysicsActive>();
    world.remove_resource::<forge_scripting::ScriptingActive>();
    EngineResponse::success(serde_json::json!({"status": "stopped"}))
}

// ── RunRhai ──

fn execute_run_rhai(world: &mut World, code: &str) -> EngineResponse {
    if world.resource::<ScriptEngine>().is_none() {
        world.insert_resource(ScriptEngine::new());
    }

    let (result, commands) = {
        let engine = world
            .resource::<ScriptEngine>()
            .expect("ScriptEngine resource should exist");
        let ast = match engine.compile(code) {
            Ok(ast) => ast,
            Err(e) => return EngineResponse::error("SCRIPT_COMPILE_ERROR", e.to_string()),
        };

        let mut scope = rhai::Scope::new();
        let result = engine.eval_ast_with_scope(&mut scope, &ast);
        let commands = forge_scripting::systems::drain_script_commands(engine);
        (result, commands)
    };

    match result {
        Ok(result) => {
            forge_scripting::systems::apply_script_commands(world, &commands);
            EngineResponse::success(serde_json::json!({
                "result": format!("{:?}", result),
            }))
        }
        Err(e) => EngineResponse::error("SCRIPT_ERROR", e.to_string()),
    }
}

// ── SpawnPlayer ──

fn execute_spawn_player(
    world: &mut World,
    position: [f32; 3],
    name: Option<String>,
    camera_mode: Option<String>,
) -> EngineResponse {
    let entity_name = name.unwrap_or_else(|| "Player".to_string());

    // Get the default player class from GameModeConfig (single source of truth).
    let game_config = world
        .resource::<GameModeConfig>()
        .cloned()
        .unwrap_or_default();
    let pc = game_config.default_player_class_config();

    // Allow MCP caller to override camera_mode; otherwise use the PlayerClass default.
    let cam_mode_override = camera_mode.as_deref().and_then(parse_camera_mode);

    let entity = spawn_player_entity(
        world,
        Vec3::new(position[0], position[1], position[2]),
        &pc,
        &SpawnPlayerOpts {
            camera_mode_override: cam_mode_override,
            ..Default::default()
        },
    );
    world.insert(entity, EntityName(entity_name.clone()));

    EngineResponse::success(serde_json::json!({
        "status": "player_spawned",
        "entity_id": entity.index(),
        "name": entity_name,
        "position": position,
    }))
}

// ── TeleportPlayer ──

fn execute_teleport_player(world: &mut World, name: &str, position: [f32; 3]) -> EngineResponse {
    // DRY FIX #6: use shared find_entity_by_name instead of inline query
    let entity = match find_entity_by_name(world, name) {
        Ok(e) => e,
        Err(resp) => return resp,
    };

    let pos = Vec3::new(position[0], position[1], position[2]);
    let added = modify_or_insert_transform(world, entity, |t| t.translation = pos);
    let mut resp = serde_json::json!({
        "status": "player_teleported",
        "name": name,
        "position": position,
    });
    if added {
        resp["note"] = serde_json::json!("Transform component was added");
    }
    EngineResponse::success(resp)
}

// ── SetCharacterProperty ──

fn execute_set_character_property(
    world: &mut World,
    name: &str,
    property: &str,
    value: serde_json::Value,
) -> EngineResponse {
    // DRY FIX #6: use shared find_entity_by_name instead of inline query
    let entity = match find_entity_by_name(world, name) {
        Ok(e) => e,
        Err(resp) => return resp,
    };

    let Some(cc) = world.get_mut::<CharacterController>(entity) else {
        return EngineResponse::error_with_suggestion(
            "NO_CHARACTER_CONTROLLER",
            format!("Entity '{}' has no CharacterController component", name),
            "Use forge_spawn_player to create a player with a CharacterController.",
        );
    };

    // DRY FIX #7: extract repeated float-property-set into a macro to avoid 8 copy-pasted arms
    macro_rules! set_f32_prop {
        ($field:expr) => {
            match value.as_f64() {
                Some(v) => $field = v as f32,
                None => {
                    return EngineResponse::error(
                        "INVALID_VALUE",
                        format!("{} must be a number", property),
                    );
                }
            }
        };
    }

    match property {
        "move_speed" => set_f32_prop!(cc.move_speed),
        "sprint_multiplier" => set_f32_prop!(cc.sprint_multiplier),
        "crouch_multiplier" => set_f32_prop!(cc.crouch_multiplier),
        "jump_force" => set_f32_prop!(cc.jump_force),
        "air_control" => set_f32_prop!(cc.air_control),
        "mouse_sensitivity" => set_f32_prop!(cc.mouse_sensitivity),
        "camera_distance" => set_f32_prop!(cc.camera_distance),
        "camera_height_offset" => set_f32_prop!(cc.camera_height_offset),
        "camera_mode" => {
            let Some(s) = value.as_str() else {
                return EngineResponse::error("INVALID_VALUE", "camera_mode must be a string");
            };
            let Some(mode) = parse_camera_mode(s) else {
                return EngineResponse::error_with_suggestion(
                    "INVALID_VALUE",
                    format!("Unknown camera mode: '{}'", s),
                    "Valid modes: 'first_person', 'third_person'",
                );
            };
            cc.camera_mode = mode;
        }
        _ => {
            return EngineResponse::error_with_suggestion(
                "UNKNOWN_PROPERTY",
                format!("Unknown CharacterController property: '{}'", property),
                "Valid properties: move_speed, sprint_multiplier, crouch_multiplier, jump_force, air_control, mouse_sensitivity, camera_mode, camera_distance, camera_height_offset",
            );
        }
    }

    EngineResponse::success(serde_json::json!({
        "status": "property_set",
        "entity": name,
        "property": property,
        "value": value,
    }))
}

// ── Enter/Exit Play Mode ──

fn execute_enter_play_mode(world: &mut World) -> EngineResponse {
    let config = load_game_mode_config(world);
    if !world.has_resource::<forge_physics::PhysicsWorld>() {
        world.insert_resource(forge_physics::PhysicsWorld::new(config.gravity));
    }
    if !world.has_resource::<forge_scripting::ScriptEngine>() {
        world.insert_resource(forge_scripting::ScriptEngine::new());
    }
    world.insert_resource(forge_physics::PhysicsActive);
    world.insert_resource(forge_scripting::ScriptingActive);
    EngineResponse::success(serde_json::json!({
        "status": "play_mode_entered",
        "physics": true,
        "scripting": true,
    }))
}

fn execute_exit_play_mode(world: &mut World) -> EngineResponse {
    world.remove_resource::<forge_physics::PhysicsActive>();
    world.remove_resource::<forge_scripting::ScriptingActive>();
    EngineResponse::success(serde_json::json!({
        "status": "play_mode_exited",
        "physics": false,
        "scripting": false,
    }))
}

// ── GameMode ──

fn execute_set_game_mode(
    world: &mut World,
    property: &str,
    value: serde_json::Value,
) -> EngineResponse {
    let mut config = load_game_mode_config(world);

    match property {
        "gravity" => {
            if let Some(arr) = value.as_array() {
                if arr.len() == 3 {
                    let x = arr[0].as_f64().unwrap_or(0.0) as f32;
                    let y = arr[1].as_f64().unwrap_or(-9.81) as f32;
                    let z = arr[2].as_f64().unwrap_or(0.0) as f32;
                    config.gravity = Vec3::new(x, y, z);
                } else {
                    return EngineResponse::error(
                        "INVALID_VALUE",
                        "gravity must be an array of 3 numbers [x, y, z]",
                    );
                }
            } else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "gravity must be an array of 3 numbers [x, y, z]",
                );
            }
        }
        "default_camera_mode" => {
            let Some(s) = value.as_str() else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "default_camera_mode must be a string",
                );
            };
            let Some(mode) = parse_camera_mode(s) else {
                return EngineResponse::error_with_suggestion(
                    "INVALID_VALUE",
                    format!("Unknown camera mode: '{}'", s),
                    "Valid modes: 'first_person', 'third_person'",
                );
            };
            if let Some(bp) = config.default_player_class_mut() {
                bp.camera_mode = mode;
            }
        }
        "spawn_behavior" => {
            if let Some(s) = value.as_str() {
                config.spawn_behavior = match s {
                    "at_editor_camera" | "AtEditorCamera" => SpawnBehavior::AtEditorCamera,
                    "at_spawn_point" | "AtSpawnPoint" => SpawnBehavior::AtSpawnPoint,
                    "at_origin" | "AtOrigin" => SpawnBehavior::AtOrigin,
                    _ => {
                        return EngineResponse::error_with_suggestion(
                            "INVALID_VALUE",
                            format!("Unknown spawn behavior: '{}'", s),
                            "Valid values: 'at_editor_camera', 'at_spawn_point', 'at_origin'",
                        );
                    }
                };
            } else {
                return EngineResponse::error("INVALID_VALUE", "spawn_behavior must be a string");
            }
        }
        "cursor_lock_on_play" => {
            if let Some(b) = value.as_bool() {
                config.cursor_lock_on_play = b;
            } else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "cursor_lock_on_play must be a boolean",
                );
            }
        }
        "show_crosshair" => {
            if let Some(b) = value.as_bool() {
                config.show_crosshair = b;
            } else {
                return EngineResponse::error("INVALID_VALUE", "show_crosshair must be a boolean");
            }
        }
        // DRY FIX #9: use default_player_class_mut() to avoid repeated get_mut/first_mut fallback
        "player_move_speed" => {
            if let Err(e) =
                set_player_class_f32(&mut config, property, &value, |bp, v| bp.move_speed = v)
            {
                return e;
            }
        }
        "player_jump_force" => {
            if let Err(e) =
                set_player_class_f32(&mut config, property, &value, |bp, v| bp.jump_force = v)
            {
                return e;
            }
        }
        "player_sprint_multiplier" => {
            if let Err(e) = set_player_class_f32(&mut config, property, &value, |bp, v| {
                bp.sprint_multiplier = v
            }) {
                return e;
            }
        }
        _ => {
            return EngineResponse::error_with_suggestion(
                "UNKNOWN_PROPERTY",
                format!("Unknown GameModeConfig property: '{}'", property),
                "Valid properties: gravity, default_camera_mode, spawn_behavior, cursor_lock_on_play, show_crosshair, player_move_speed, player_jump_force, player_sprint_multiplier",
            );
        }
    }

    store_game_mode_config(world, &config);
    EngineResponse::success(serde_json::json!({
        "status": "game_mode_updated",
        "property": property,
        "value": value,
    }))
}

fn execute_get_game_mode(world: &mut World) -> EngineResponse {
    let config = load_game_mode_config(world);

    let config_json = serde_json::to_value(&config).unwrap_or_else(|_| serde_json::json!({}));
    EngineResponse::success(serde_json::json!({
        "status": "game_mode_config",
        "config": config_json,
    }))
}

// ── AddSpawnPoint ──

fn execute_add_spawn_point(
    world: &mut World,
    position: [f32; 3],
    label: String,
    is_default: bool,
) -> EngineResponse {
    let entity_name = format!("Spawn Point {}", label);
    let entity = world.spawn(EntityName(entity_name.clone()));
    world.insert(
        entity,
        Transform {
            translation: Vec3::new(position[0], position[1], position[2]),
            ..Default::default()
        },
    );
    world.insert(
        entity,
        SpawnPoint {
            is_default,
            label: label.clone(),
            player_class: String::new(),
        },
    );

    EngineResponse::success(serde_json::json!({
        "status": "spawn_point_added",
        "entity_id": entity.index(),
        "name": entity_name,
        "label": label,
        "position": position,
        "is_default": is_default,
    }))
}

// ── GetLogs ──

fn execute_get_logs(world: &World, count: usize) -> EngineResponse {
    let entries = match world.resource::<LogBuffer>() {
        Some(buf) => {
            let start = buf.entries.len().saturating_sub(count);
            buf.entries[start..].to_vec()
        }
        None => Vec::new(),
    };
    EngineResponse::success(serde_json::json!({
        "logs": entries,
        "count": entries.len(),
    }))
}

// ── Helper: find entity by name ──

// ── JSON data extraction helpers for executor ──
// DRY FIX #8: extract repeated color/Vec3 parsing from JSON arrays

/// Parse an `[f32; 3]` color array from a JSON object field, with a per-element default.
fn parse_color3_from_json(data: &serde_json::Value, key: &str, default: f32) -> Option<[f32; 3]> {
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
fn parse_vec3_from_json(data: &serde_json::Value, key: &str, default: f32) -> Option<Vec3> {
    parse_color3_from_json(data, key, default).map(|a| Vec3::new(a[0], a[1], a[2]))
}

/// Build a "component_updated" or "component_added" success response.
/// DRY FIX #10: this pattern was copy-pasted 15+ times across set_component and add_component.
fn component_response(status: &str, entity_name: &str, component: &str) -> EngineResponse {
    EngineResponse::success(
        serde_json::json!({"status": status, "entity": entity_name, "component": component}),
    )
}

fn find_entity_by_name(world: &World, name: &str) -> Result<Entity, EngineResponse> {
    EntityName::find(world, name).ok_or_else(|| {
        EngineResponse::error_with_suggestion(
            "ENTITY_NOT_FOUND",
            format!("No entity named '{}'", name),
            "Use forge_list_entities to see available entities.",
        )
    })
}

// ── DRY FIX (new-2): Transform serialization ──

/// Serialize a `Transform` to a JSON value. Used by both get_component and get_entity_info.
fn transform_to_json(t: &Transform) -> serde_json::Value {
    serde_json::json!({
        "position": [t.translation.x, t.translation.y, t.translation.z],
        "rotation": [t.rotation.x, t.rotation.y, t.rotation.z, t.rotation.w],
        "scale": [t.scale.x, t.scale.y, t.scale.z],
    })
}

// ── DRY FIX (new-3): Light component serialization ──

/// Serialize a `DirectionalLight` to a JSON value.
fn directional_light_to_json(dl: &DirectionalLight) -> serde_json::Value {
    serde_json::json!({
        "color": dl.color,
        "intensity": dl.intensity,
        "shadows": dl.shadows,
    })
}

/// Serialize a `PointLight` to a JSON value.
fn point_light_to_json(pl: &PointLight) -> serde_json::Value {
    serde_json::json!({
        "color": pl.color,
        "intensity": pl.intensity,
        "range": pl.range,
    })
}

/// Serialize a `SpotLight` to a JSON value.
fn spot_light_to_json(sl: &SpotLight) -> serde_json::Value {
    serde_json::json!({
        "color": sl.color,
        "intensity": sl.intensity,
        "range": sl.range,
        "inner_angle": sl.inner_angle,
        "outer_angle": sl.outer_angle,
    })
}

// ── DRY FIX (new-4): RigidBody serialization ──

/// Serialize a `RigidBody` to a JSON value.
fn rigid_body_to_json(rb: &RigidBody) -> serde_json::Value {
    serde_json::json!({
        "body_type": format!("{:?}", rb.body_type),
        "mass": rb.mass,
        "linear_damping": rb.linear_damping,
        "angular_damping": rb.angular_damping,
        "gravity_scale": rb.gravity_scale,
    })
}

// ── DRY FIX (new-5): Collider serialization ──

/// Serialize a `Collider` to a JSON value.
fn collider_to_json(col: &Collider) -> serde_json::Value {
    serde_json::json!({
        "shape": collider_shape_to_json(&col.shape),
        "friction": col.friction,
        "restitution": col.restitution,
        "is_sensor": col.is_sensor,
    })
}

// ── DRY FIX (new-6): MeshRenderer serialization ──

/// Serialize a `MeshRenderer` to a JSON value.
fn mesh_renderer_to_json(mr: &MeshRenderer) -> serde_json::Value {
    serde_json::json!({
        "mesh": mr.mesh,
        "material": mr.material,
    })
}

// ── DRY FIX (new-7): RigidBody construction from JSON ──

/// Build a `RigidBody` from JSON data with sensible defaults.
/// Shared by execute_add_component and execute_place_entity.
fn rigid_body_from_json(data: &serde_json::Value) -> RigidBody {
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

// ── DRY FIX (new-8): Collider construction from JSON ──

/// Build a `Collider` from JSON data with sensible defaults.
/// Shared by execute_add_component and execute_place_entity.
fn collider_from_json(data: &serde_json::Value) -> Collider {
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

// ── DRY FIX (new-9): Duplicate-entity copy-component macro ──

/// Copy a component from one entity to another if it exists.
/// Eliminates 10 repeated if-let-clone-insert blocks in execute_duplicate_entity.
macro_rules! copy_component {
    ($world:expr, $src:expr, $dst:expr, $T:ty) => {
        if let Some(comp) = $world.get::<$T>($src).cloned() {
            $world.insert($dst, comp);
        }
    };
}

// ── DRY FIX (new-10): GameMode player-class f32 property setter ──

/// Set a numeric player-class property on a `GameModeConfig`, returning an error on type mismatch.
/// Eliminates 3 copy-pasted arms in execute_set_game_mode.
fn set_player_class_f32(
    config: &mut GameModeConfig,
    property: &str,
    value: &serde_json::Value,
    setter: fn(&mut PlayerClass, f32),
) -> Result<(), EngineResponse> {
    let Some(v) = value.as_f64() else {
        return Err(EngineResponse::error(
            "INVALID_VALUE",
            format!("{} must be a number", property),
        ));
    };
    if let Some(bp) = config.default_player_class_mut() {
        setter(bp, v as f32);
    }
    Ok(())
}

// ── GetComponent ──

fn execute_get_component(world: &World, entity_name: &str, component: &str) -> EngineResponse {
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

// ── SetComponent ──

fn execute_set_component(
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

// ── AddComponent ──

fn execute_add_component(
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

// ── RemoveComponent ──

fn execute_remove_component(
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

// ── ListComponentTypes ──

fn execute_list_component_types() -> EngineResponse {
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

// ── ListAssets ──

fn execute_list_assets(asset_type: Option<String>) -> EngineResponse {
    let assets_dir = std::path::Path::new("assets");
    if !assets_dir.exists() {
        return EngineResponse::success(serde_json::json!({
            "assets": [],
            "note": "No assets directory found in current working directory",
        }));
    }

    let mut assets: Vec<serde_json::Value> = Vec::new();
    let extensions: Option<Vec<&str>> = asset_type.as_deref().map(|t| match t {
        "scene" | "scenes" => vec!["ron"],
        "shader" | "shaders" => vec!["wgsl"],
        "texture" | "textures" | "image" | "images" => vec!["png", "jpg", "jpeg"],
        "model" | "models" | "mesh" | "meshes" => vec!["gltf", "glb"],
        "script" | "scripts" => vec!["rhai"],
        "material" | "materials" => vec!["ron"],
        _ => vec![],
    });

    fn walk_dir(
        dir: &std::path::Path,
        assets: &mut Vec<serde_json::Value>,
        extensions: &Option<Vec<&str>>,
    ) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk_dir(&path, assets, extensions);
                } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    let include = match extensions {
                        Some(exts) => exts.contains(&ext),
                        None => true,
                    };
                    if include {
                        assets.push(serde_json::json!({
                            "path": path.display().to_string(),
                            "extension": ext,
                            "size": std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
                        }));
                    }
                }
            }
        }
    }

    walk_dir(assets_dir, &mut assets, &extensions);
    EngineResponse::success(serde_json::json!({
        "assets": assets,
        "count": assets.len(),
        "asset_type": asset_type,
    }))
}

// ── Material Management ──

fn execute_get_materials(world: &mut World) -> EngineResponse {
    match load_voxel_world_state(world) {
        Ok(state) => {
            let materials: Vec<serde_json::Value> = state
                .settings
                .materials
                .iter()
                .map(|m| {
                    serde_json::json!({
                        "id": m.id.0,
                        "name": m.name,
                        "color": m.color,
                        "roughness": m.roughness,
                        "metallic": m.metallic,
                        "hardness": m.hardness,
                        "rarity": m.rarity,
                        "emissive": m.emissive,
                        "transparent": m.transparent,
                        "texture_scale": m.texture_scale,
                        "albedo_texture": m.albedo_texture,
                        "normal_texture": m.normal_texture,
                        "roughness_metallic_texture": m.roughness_metallic_texture,
                    })
                })
                .collect();
            EngineResponse::success(serde_json::json!({
                "materials": materials,
                "count": materials.len(),
            }))
        }
        Err(err) => err,
    }
}

fn generate_material_from_prompt(prompt: &str) -> (f32, f32, [f32; 3], bool) {
    let prompt_lower = prompt.to_lowercase();
    // Simple keyword-based material generation
    let (roughness, metallic, color, emissive) =
        if prompt_lower.contains("gold") || prompt_lower.contains("golden") {
            (0.2, 1.0, [1.0, 0.843, 0.0], false)
        } else if prompt_lower.contains("silver") {
            (0.15, 1.0, [0.75, 0.75, 0.75], false)
        } else if prompt_lower.contains("copper") || prompt_lower.contains("bronze") {
            (0.25, 0.9, [0.72, 0.45, 0.2], false)
        } else if prompt_lower.contains("iron")
            || prompt_lower.contains("steel")
            || prompt_lower.contains("metal")
        {
            (0.3, 0.85, [0.56, 0.57, 0.58], false)
        } else if prompt_lower.contains("rusty") || prompt_lower.contains("rust") {
            (0.85, 0.3, [0.6, 0.2, 0.1], false)
        } else if prompt_lower.contains("glass") || prompt_lower.contains("crystal") {
            (0.05, 0.0, [0.9, 0.95, 1.0], false)
        } else if prompt_lower.contains("wood") || prompt_lower.contains("timber") {
            (0.7, 0.0, [0.55, 0.35, 0.15], false)
        } else if prompt_lower.contains("stone")
            || prompt_lower.contains("rock")
            || prompt_lower.contains("granite")
        {
            (0.8, 0.0, [0.5, 0.5, 0.48], false)
        } else if prompt_lower.contains("marble") {
            (0.3, 0.0, [0.95, 0.93, 0.9], false)
        } else if prompt_lower.contains("sand") || prompt_lower.contains("desert") {
            (0.9, 0.0, [0.85, 0.75, 0.5], false)
        } else if prompt_lower.contains("grass") || prompt_lower.contains("green") {
            (0.8, 0.0, [0.2, 0.6, 0.15], false)
        } else if prompt_lower.contains("dirt")
            || prompt_lower.contains("earth")
            || prompt_lower.contains("mud")
        {
            (0.85, 0.0, [0.45, 0.3, 0.15], false)
        } else if prompt_lower.contains("water")
            || prompt_lower.contains("ocean")
            || prompt_lower.contains("sea")
        {
            (0.1, 0.0, [0.0, 0.3, 0.7], false)
        } else if prompt_lower.contains("lava") || prompt_lower.contains("magma") {
            (0.6, 0.0, [1.0, 0.3, 0.0], true)
        } else if prompt_lower.contains("ice")
            || prompt_lower.contains("snow")
            || prompt_lower.contains("frost")
        {
            (0.15, 0.0, [0.8, 0.9, 1.0], false)
        } else if prompt_lower.contains("neon") || prompt_lower.contains("glow") {
            (0.3, 0.0, [0.2, 1.0, 0.5], true)
        } else if prompt_lower.contains("plastic") || prompt_lower.contains("rubber") {
            (0.5, 0.0, [0.8, 0.2, 0.2], false)
        } else if prompt_lower.contains("concrete") || prompt_lower.contains("cement") {
            (0.9, 0.0, [0.6, 0.6, 0.58], false)
        } else if prompt_lower.contains("brick") {
            (0.8, 0.0, [0.7, 0.25, 0.15], false)
        } else if prompt_lower.contains("clay") || prompt_lower.contains("ceramic") {
            (0.6, 0.0, [0.75, 0.55, 0.35], false)
        } else if prompt_lower.contains("diamond") || prompt_lower.contains("gem") {
            (0.05, 0.2, [0.6, 0.85, 1.0], false)
        } else if prompt_lower.contains("obsidian") {
            (0.1, 0.0, [0.05, 0.05, 0.1], false)
        } else if prompt_lower.contains("polished") {
            (0.1, 0.5, [0.7, 0.7, 0.7], false)
        } else if prompt_lower.contains("rough") || prompt_lower.contains("matte") {
            (0.9, 0.0, [0.5, 0.5, 0.5], false)
        } else {
            // Default: medium grey, non-metallic
            (0.5, 0.0, [0.5, 0.5, 0.5], false)
        };

    // Apply modifiers
    let roughness: f32 = if prompt_lower.contains("polished")
        || prompt_lower.contains("smooth")
        || prompt_lower.contains("glossy")
    {
        (roughness * 0.3_f32).max(0.02_f32)
    } else if prompt_lower.contains("rough")
        || prompt_lower.contains("weathered")
        || prompt_lower.contains("worn")
    {
        (roughness + 0.3_f32).min(1.0_f32)
    } else {
        roughness
    };

    (roughness, metallic, color, emissive)
}

fn execute_create_material(
    world: &mut World,
    name: String,
    color: Option<[f32; 3]>,
    roughness: Option<f32>,
    metallic: Option<f32>,
    emissive: Option<bool>,
    transparent: Option<bool>,
    hardness: Option<f32>,
    ai_prompt: Option<String>,
) -> EngineResponse {
    // If ai_prompt is provided, generate properties from it
    let (final_roughness, final_metallic, final_color, final_emissive) =
        if let Some(ref prompt) = ai_prompt {
            let (r, m, c, e) = generate_material_from_prompt(prompt);
            (
                roughness.unwrap_or(r),
                metallic.unwrap_or(m),
                color.unwrap_or(c),
                emissive.unwrap_or(e),
            )
        } else {
            (
                roughness.unwrap_or(0.5),
                metallic.unwrap_or(0.0),
                color.unwrap_or([0.5, 0.5, 0.5]),
                emissive.unwrap_or(false),
            )
        };

    match update_voxel_world_state(world, |state| {
        state.settings.materials.push(VoxelMaterial {
            id: next_material_id(&state.settings.materials),
            name: name.clone(),
            color: final_color,
            hardness: hardness.unwrap_or(5.0),
            rarity: 1.0,
            emissive: final_emissive,
            transparent: transparent.unwrap_or(false),
            roughness: final_roughness,
            metallic: final_metallic,
            texture_scale: 1.0,
            albedo_texture: None,
            normal_texture: None,
            roughness_metallic_texture: None,
            detail_fade_start: 32.0,
            detail_fade_end: 64.0,
        });
        state.regeneration_count += 1;
    }) {
        Ok(state) => EngineResponse::success(serde_json::json!({
            "status": "material_created",
            "name": name,
            "color": final_color,
            "roughness": final_roughness,
            "metallic": final_metallic,
            "emissive": final_emissive,
            "ai_prompt": ai_prompt,
            "material_count": state.settings.materials.len(),
        })),
        Err(err) => err,
    }
}

fn execute_edit_material(
    world: &mut World,
    name: String,
    color: Option<[f32; 3]>,
    roughness: Option<f32>,
    metallic: Option<f32>,
) -> EngineResponse {
    match update_voxel_world_state(world, |state| {
        if let Some(mat) = state.settings.materials.iter_mut().find(|m| m.name == name) {
            if let Some(c) = color {
                mat.color = c;
            }
            if let Some(r) = roughness {
                mat.roughness = r;
            }
            if let Some(m) = metallic {
                mat.metallic = m;
            }
        }
        state.regeneration_count += 1;
    }) {
        Ok(state) => {
            if state.settings.materials.iter().any(|m| m.name == name) {
                EngineResponse::success(serde_json::json!({
                    "status": "material_edited",
                    "name": name,
                }))
            } else {
                EngineResponse::error_with_suggestion(
                    "MATERIAL_NOT_FOUND",
                    format!("No material named '{}'", name),
                    "Use forge_get_materials to see available materials, or forge_create_material to create one.",
                )
            }
        }
        Err(err) => err,
    }
}

fn execute_delete_material(world: &mut World, name: String) -> EngineResponse {
    match update_voxel_world_state(world, |state| {
        let before = state.settings.materials.len();
        state.settings.materials.retain(|m| m.name != name);
        if state.settings.materials.len() < before {
            state.regeneration_count += 1;
        }
    }) {
        Ok(state) => {
            if state.settings.materials.iter().any(|m| m.name == name) {
                EngineResponse::error(
                    "MATERIAL_NOT_FOUND",
                    format!("No material named '{}'", name),
                )
            } else {
                EngineResponse::success(serde_json::json!({
                    "status": "material_deleted",
                    "name": name,
                    "remaining_count": state.settings.materials.len(),
                }))
            }
        }
        Err(err) => err,
    }
}

// ── Renderer Settings ──

fn execute_get_renderer_settings(world: &mut World) -> EngineResponse {
    let voxel_state = load_voxel_world_state(world).ok();
    let meshing_mode = voxel_state
        .as_ref()
        .map(|s| format!("{:?}", s.settings.meshing_mode));
    let smoothness = voxel_state.as_ref().map(|s| s.settings.smoothness);
    let physics_enabled = voxel_state.as_ref().map(|s| s.settings.physics.enabled);

    EngineResponse::success(serde_json::json!({
        "meshing_mode": meshing_mode,
        "smoothness": smoothness,
        "physics_enabled": physics_enabled,
        "note": "Renderer settings like shadow_resolution, TAA, bloom are GPU-side and not yet ECS-accessible. Use forge_set_renderer_settings to change supported properties.",
    }))
}

fn execute_set_renderer_settings(world: &mut World, data: serde_json::Value) -> EngineResponse {
    let mut changes = Vec::new();

    // If meshing mode or smoothness is set, update voxel settings
    if data.get("meshing_mode").is_some() || data.get("smoothness").is_some() {
        let mode = data
            .get("meshing_mode")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let smoothness = data
            .get("smoothness")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.5) as f32;

        if !mode.is_empty() || data.get("smoothness").is_some() {
            let result = update_voxel_world_state(world, |state| {
                if !mode.is_empty() {
                    state.settings.meshing_mode = match mode.to_ascii_lowercase().as_str() {
                        "blocky" => MeshingMode::Blocky,
                        "marching_cubes" | "marching cubes" | "surface_nets" | "surface nets" => {
                            MeshingMode::MarchingCubes
                        }
                        _ => state.settings.meshing_mode,
                    };
                    changes.push(format!("meshing_mode={}", mode));
                }
                if data.get("smoothness").is_some() {
                    state.settings.smoothness = smoothness.clamp(0.0, 1.0);
                    changes.push(format!("smoothness={}", smoothness));
                }
                state.regeneration_count += 1;
            });
            if let Err(err) = result {
                return err;
            }
        }
    }

    if changes.is_empty() {
        changes.push("no supported settings changed".to_string());
    }

    EngineResponse::success(serde_json::json!({
        "status": "renderer_settings_updated",
        "changes": changes,
    }))
}

// ── Entity Placement / Transform ──

fn execute_place_entity(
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

fn execute_move_entity(world: &mut World, name: &str, position: [f32; 3]) -> EngineResponse {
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

fn execute_rotate_entity(world: &mut World, name: &str, rotation: [f32; 3]) -> EngineResponse {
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

fn execute_scale_entity(world: &mut World, name: &str, scale: [f32; 3]) -> EngineResponse {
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

fn execute_duplicate_entity(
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

// ── Selection ──

/// A resource stored in the World to track the MCP-selected entity.
/// This mirrors what the editor's SelectionState does, but from the MCP side.
#[derive(Debug, Clone)]
pub struct McpSelection {
    pub selected: Vec<Entity>,
}

fn execute_select_entity(world: &mut World, name: &str) -> EngineResponse {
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

fn execute_get_selection(world: &World) -> EngineResponse {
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

fn execute_clear_selection(world: &mut World) -> EngineResponse {
    world.insert_resource(McpSelection {
        selected: Vec::new(),
    });
    EngineResponse::success(serde_json::json!({"status": "selection_cleared"}))
}

// ── Scene Info ──

fn execute_get_entity_info(world: &World, name: &str) -> EngineResponse {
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

fn execute_find_entities_by_type(world: &World, component: &str) -> EngineResponse {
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

#[cfg(test)]
mod tests {
    use super::*;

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
