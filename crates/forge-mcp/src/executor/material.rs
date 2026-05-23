//! Material management executors (create, edit, delete, get).

use forge_ecs::World;
use forge_terrain::VoxelMaterial;

use crate::bridge::EngineResponse;
use super::{load_voxel_world_state, next_material_id, update_voxel_world_state};

pub(super) fn execute_get_materials(world: &mut World) -> EngineResponse {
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

pub(super) fn execute_create_material(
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

pub(super) fn execute_edit_material(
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

pub(super) fn execute_delete_material(world: &mut World, name: String) -> EngineResponse {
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

