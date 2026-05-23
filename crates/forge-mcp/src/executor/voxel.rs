//! Voxel world create/get/update, voxel edits, physics, meshing, and player executors.

use forge_ecs::World;
use forge_physics::{
    CharacterController, GameModeConfig, SpawnPlayerOpts, spawn_player_entity,
};
use forge_scene::spawner::EntityName;
use forge_terrain::voxel::config::MeshingMode;
use forge_terrain::{VoxelEditOp, VoxelMaterial, VoxelWorldSettings};
use glam::Vec3;

use crate::bridge::EngineResponse;
use super::{
    find_entity_by_name, modify_or_insert_transform, next_material_id, parse_camera_mode,
    response_with_voxel_state, update_voxel_world_state, VoxelWorldAuthoringState,
    load_voxel_world_state, store_voxel_world_settings,
};

/// Upper bound on voxel edits invoked from LLM tool calls.
///
/// Without this, a tool call like `FillRegion { min: [-1e6; 3], max: [1e6; 3] }`
/// would allocate/iterate trillions of voxels on regeneration. The bound is
/// generous enough for real edits (a 512³ block fills ~134M voxels) while
/// preventing accidental or adversarial DoS of the host.
pub(super) const MAX_COORD: i32 = 100_000;
const MAX_FILL_VOXELS: u64 = 128 * 1024 * 1024; // 128M
const MAX_SCULPT_RADIUS: f32 = 4096.0;

pub(super) fn validate_fill_region(min: [i32; 3], max: [i32; 3]) -> Result<(), EngineResponse> {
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

pub(super) fn validate_sculpt_sphere(
    center: [f32; 3],
    radius: f32,
) -> Result<(), EngineResponse> {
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
pub(super) fn validate_voxel_world_settings(
    settings: &VoxelWorldSettings,
) -> Result<(), EngineResponse> {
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

pub(super) fn execute_create_voxel_world(
    world: &mut World,
    settings: VoxelWorldSettings,
) -> EngineResponse {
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

pub(super) fn execute_get_voxel_world(world: &mut World) -> EngineResponse {
    match load_voxel_world_state(world) {
        Ok(state) => response_with_voxel_state("voxel_world_loaded", &state),
        Err(err) => err,
    }
}

pub(super) fn execute_update_voxel_world(
    world: &mut World,
    settings: VoxelWorldSettings,
) -> EngineResponse {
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

pub(super) fn execute_regenerate_voxel_world(world: &mut World) -> EngineResponse {
    match update_voxel_world_state(world, |state| {
        state.regeneration_count += 1;
    }) {
        Ok(state) => response_with_voxel_state("voxel_world_regenerated", &state),
        Err(err) => err,
    }
}

pub(super) fn execute_append_voxel_edit(world: &mut World, edit: VoxelEditOp) -> EngineResponse {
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

pub(super) fn execute_add_voxel_material(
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

pub(super) fn execute_update_voxel_material(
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

pub(super) fn execute_set_voxel_meshing_mode(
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

pub(super) fn execute_set_voxel_physics(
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

pub(super) fn execute_spawn_player(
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

pub(super) fn execute_teleport_player(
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
        "status": "player_teleported",
        "name": name,
        "position": position,
    });
    if added {
        resp["note"] = serde_json::json!("Transform component was added");
    }
    EngineResponse::success(resp)
}

pub(super) fn execute_set_character_property(
    world: &mut World,
    name: &str,
    property: &str,
    value: serde_json::Value,
) -> EngineResponse {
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

