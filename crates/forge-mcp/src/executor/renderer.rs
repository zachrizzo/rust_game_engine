//! Renderer settings executors.

use forge_terrain::voxel::config::MeshingMode;
use forge_ecs::World;

use crate::bridge::EngineResponse;
use super::{load_voxel_world_state, update_voxel_world_state};

pub(super) fn execute_get_renderer_settings(world: &mut World) -> EngineResponse {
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

pub(super) fn execute_set_renderer_settings(
    world: &mut World,
    data: serde_json::Value,
) -> EngineResponse {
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
