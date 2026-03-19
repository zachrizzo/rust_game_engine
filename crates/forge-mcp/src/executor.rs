//! Command executor — runs EngineCommands against a live ECS World.

use forge_ecs::{Entity, QueryState, World};
use forge_math::Transform;
use forge_physics::{
    CameraMode, CharacterController, Collider, ColliderShape, GameModeConfig, RigidBody,
    RigidBodyType, SpawnBehavior, SpawnPoint, Velocity,
};
use forge_renderer::Camera;
use forge_scene::spawner::EntityName;
use forge_scripting::ScriptEngine;
use forge_terrain::voxel::config::MeshingMode;
use forge_terrain::{
    VOXEL_WORLD_ENTITY_NAME, VoxelEditOp, VoxelMaterial, VoxelMaterialId, VoxelWorldSettings,
};
use glam::Vec3;

use crate::bridge::{EngineCommand, EngineResponse};

/// Simple in-memory log buffer resource for GetLogs.
pub struct LogBuffer {
    pub entries: Vec<String>,
    pub max_entries: usize,
}

/// MCP-side serialized voxel world authoring state.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct VoxelWorldAuthoringState {
    pub settings: VoxelWorldSettings,
    pub regeneration_count: u64,
}

impl Default for VoxelWorldAuthoringState {
    fn default() -> Self {
        Self {
            settings: VoxelWorldSettings::default(),
            regeneration_count: 0,
        }
    }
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
            EngineResponse::success(serde_json::json!({
                "status": "not_implemented",
                "entity": entity,
                "component": component,
            }))
        }
        EngineCommand::SetComponent {
            entity, component, ..
        } => EngineResponse::success(serde_json::json!({
            "status": "not_implemented",
            "entity": entity,
            "component": component,
        })),
        EngineCommand::AddComponent {
            entity, component, ..
        } => EngineResponse::success(serde_json::json!({
            "status": "not_implemented",
            "entity": entity,
            "component": component,
        })),
        EngineCommand::RemoveComponent { entity, component } => {
            EngineResponse::success(serde_json::json!({
                "status": "not_implemented",
                "entity": entity,
                "component": component,
            }))
        }
        EngineCommand::ListComponentTypes => {
            EngineResponse::success(serde_json::json!({"status": "not_implemented"}))
        }
        EngineCommand::ListAssets { asset_type } => EngineResponse::success(serde_json::json!({
            "status": "not_implemented",
            "asset_type": asset_type,
        })),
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
        } => execute_append_voxel_edit(
            world,
            VoxelEditOp::SetVoxel {
                pos,
                material,
                density,
            },
        ),
        EngineCommand::FillRegion {
            min,
            max,
            material,
            density,
        } => execute_append_voxel_edit(
            world,
            VoxelEditOp::FillRegion {
                min,
                max,
                material,
                density,
            },
        ),
        EngineCommand::SculptSphere {
            center,
            radius,
            material,
            density,
        } => execute_append_voxel_edit(
            world,
            VoxelEditOp::SculptSphere {
                center,
                radius,
                material,
                density,
            },
        ),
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
    if let Some(config) = world.resource::<GameModeConfig>().cloned() {
        store_game_mode_config(world, &config);
        return config;
    }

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
    if let Some(entity) = voxel_world_entity(world) {
        if world.get::<EntityName>(entity).map(|name| name.0.as_str())
            != Some(VOXEL_WORLD_ENTITY_NAME)
        {
            world.insert(entity, EntityName(VOXEL_WORLD_ENTITY_NAME.to_string()));
        }
        if !world.has::<VoxelWorldSettings>(entity) {
            world.insert(entity, VoxelWorldSettings::default());
        }
        world.insert(entity, config.clone());
    } else {
        let entity = world.spawn(EntityName(VOXEL_WORLD_ENTITY_NAME.to_string()));
        world.insert(entity, VoxelWorldSettings::default());
        world.insert(entity, config.clone());
    }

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
        let next_id = state
            .settings
            .materials
            .iter()
            .map(|material| material.id.0)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        state.settings.materials.push(VoxelMaterial {
            id: VoxelMaterialId(next_id),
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
    let mut query = QueryState::<(Entity, &EntityName)>::new(world);
    let names: Vec<serde_json::Value> = query
        .collect(world)
        .into_iter()
        .map(|(entity, name)| {
            serde_json::json!({
                "entity_id": entity.index(),
                "name": name.0,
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
    // Find the entity by name.
    let mut query = QueryState::<(Entity, &EntityName)>::new(world);
    let found: Vec<Entity> = query
        .collect(world)
        .into_iter()
        .filter(|(_, n)| n.0 == name)
        .map(|(e, _)| e)
        .collect();

    match found.len() {
        0 => EngineResponse::error_with_suggestion(
            "ENTITY_NOT_FOUND",
            format!("No entity named '{}'", name),
            "Use forge_list_entities to see available entities",
        ),
        1 => {
            let entity = found[0];
            if world.despawn(entity) {
                EngineResponse::success(serde_json::json!({
                    "despawned": name,
                    "entity_id": entity.index(),
                }))
            } else {
                EngineResponse::error("DESPAWN_FAILED", format!("Failed to despawn '{}'", name))
            }
        }
        n => {
            // Multiple matches — despawn the first one and warn.
            let entity = found[0];
            world.despawn(entity);
            EngineResponse::success(serde_json::json!({
                "despawned": name,
                "entity_id": entity.index(),
                "warning": format!("{} entities matched; only the first was despawned", n),
            }))
        }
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

    let cam_mode = match camera_mode.as_deref() {
        Some("third_person" | "ThirdPerson") => CameraMode::ThirdPerson,
        _ => CameraMode::FirstPerson,
    };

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
        CharacterController {
            camera_mode: cam_mode,
            ..Default::default()
        },
    );
    world.insert(
        entity,
        RigidBody {
            body_type: RigidBodyType::KinematicVelocityBased,
            mass: 80.0,
            ..Default::default()
        },
    );
    world.insert(
        entity,
        Collider {
            shape: ColliderShape::Capsule {
                half_height: 0.5,
                radius: 0.3,
            },
            ..Default::default()
        },
    );
    world.insert(entity, Velocity::default());
    world.insert(entity, Camera::default());

    EngineResponse::success(serde_json::json!({
        "status": "player_spawned",
        "entity_id": entity.index(),
        "name": entity_name,
        "position": position,
    }))
}

// ── TeleportPlayer ──

fn execute_teleport_player(world: &mut World, name: &str, position: [f32; 3]) -> EngineResponse {
    let mut query = QueryState::<(Entity, &EntityName)>::new(world);
    let found: Vec<Entity> = query
        .collect(world)
        .into_iter()
        .filter(|(_, n)| n.0 == name)
        .map(|(e, _)| e)
        .collect();

    match found.first() {
        Some(&entity) => {
            if let Some(transform) = world.get_mut::<Transform>(entity) {
                transform.translation = Vec3::new(position[0], position[1], position[2]);
                EngineResponse::success(serde_json::json!({
                    "status": "player_teleported",
                    "name": name,
                    "position": position,
                }))
            } else {
                // Entity exists but has no Transform — add one
                world.insert(
                    entity,
                    Transform {
                        translation: Vec3::new(position[0], position[1], position[2]),
                        ..Default::default()
                    },
                );
                EngineResponse::success(serde_json::json!({
                    "status": "player_teleported",
                    "name": name,
                    "position": position,
                    "note": "Transform component was added",
                }))
            }
        }
        None => EngineResponse::error_with_suggestion(
            "ENTITY_NOT_FOUND",
            format!("No entity named '{}'", name),
            "Use forge_list_entities to see available entities, or forge_spawn_player to create one.",
        ),
    }
}

// ── SetCharacterProperty ──

fn execute_set_character_property(
    world: &mut World,
    name: &str,
    property: &str,
    value: serde_json::Value,
) -> EngineResponse {
    let mut query = QueryState::<(Entity, &EntityName)>::new(world);
    let found: Vec<Entity> = query
        .collect(world)
        .into_iter()
        .filter(|(_, n)| n.0 == name)
        .map(|(e, _)| e)
        .collect();

    let entity = match found.first() {
        Some(&e) => e,
        None => {
            return EngineResponse::error_with_suggestion(
                "ENTITY_NOT_FOUND",
                format!("No entity named '{}'", name),
                "Use forge_list_entities to see available entities.",
            );
        }
    };

    let Some(cc) = world.get_mut::<CharacterController>(entity) else {
        return EngineResponse::error_with_suggestion(
            "NO_CHARACTER_CONTROLLER",
            format!("Entity '{}' has no CharacterController component", name),
            "Use forge_spawn_player to create a player with a CharacterController.",
        );
    };

    match property {
        "move_speed" => {
            if let Some(v) = value.as_f64() {
                cc.move_speed = v as f32;
            } else {
                return EngineResponse::error("INVALID_VALUE", "move_speed must be a number");
            }
        }
        "sprint_multiplier" => {
            if let Some(v) = value.as_f64() {
                cc.sprint_multiplier = v as f32;
            } else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "sprint_multiplier must be a number",
                );
            }
        }
        "crouch_multiplier" => {
            if let Some(v) = value.as_f64() {
                cc.crouch_multiplier = v as f32;
            } else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "crouch_multiplier must be a number",
                );
            }
        }
        "jump_force" => {
            if let Some(v) = value.as_f64() {
                cc.jump_force = v as f32;
            } else {
                return EngineResponse::error("INVALID_VALUE", "jump_force must be a number");
            }
        }
        "air_control" => {
            if let Some(v) = value.as_f64() {
                cc.air_control = v as f32;
            } else {
                return EngineResponse::error("INVALID_VALUE", "air_control must be a number");
            }
        }
        "mouse_sensitivity" => {
            if let Some(v) = value.as_f64() {
                cc.mouse_sensitivity = v as f32;
            } else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "mouse_sensitivity must be a number",
                );
            }
        }
        "camera_mode" => {
            if let Some(s) = value.as_str() {
                cc.camera_mode = match s {
                    "third_person" | "ThirdPerson" => CameraMode::ThirdPerson,
                    "first_person" | "FirstPerson" => CameraMode::FirstPerson,
                    _ => {
                        return EngineResponse::error_with_suggestion(
                            "INVALID_VALUE",
                            format!("Unknown camera mode: '{}'", s),
                            "Valid modes: 'first_person', 'third_person'",
                        );
                    }
                };
            } else {
                return EngineResponse::error("INVALID_VALUE", "camera_mode must be a string");
            }
        }
        "camera_distance" => {
            if let Some(v) = value.as_f64() {
                cc.camera_distance = v as f32;
            } else {
                return EngineResponse::error("INVALID_VALUE", "camera_distance must be a number");
            }
        }
        "camera_height_offset" => {
            if let Some(v) = value.as_f64() {
                cc.camera_height_offset = v as f32;
            } else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "camera_height_offset must be a number",
                );
            }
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
            if let Some(s) = value.as_str() {
                config.default_camera_mode = match s {
                    "first_person" | "FirstPerson" => CameraMode::FirstPerson,
                    "third_person" | "ThirdPerson" => CameraMode::ThirdPerson,
                    _ => {
                        return EngineResponse::error_with_suggestion(
                            "INVALID_VALUE",
                            format!("Unknown camera mode: '{}'", s),
                            "Valid modes: 'first_person', 'third_person'",
                        );
                    }
                };
            } else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "default_camera_mode must be a string",
                );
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
        "player_move_speed" => {
            if let Some(v) = value.as_f64() {
                config.player_move_speed = v as f32;
            } else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "player_move_speed must be a number",
                );
            }
        }
        "player_jump_force" => {
            if let Some(v) = value.as_f64() {
                config.player_jump_force = v as f32;
            } else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "player_jump_force must be a number",
                );
            }
        }
        "player_sprint_multiplier" => {
            if let Some(v) = value.as_f64() {
                config.player_sprint_multiplier = v as f32;
            } else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "player_sprint_multiplier must be a number",
                );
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
    let entity_name = format!("SpawnPoint_{}", label);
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
