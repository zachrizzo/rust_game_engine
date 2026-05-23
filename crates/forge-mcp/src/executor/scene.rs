//! Scene load/save/tree executors.

use forge_ecs::{Entity, QueryState, World};
use forge_scene::spawner::EntityName;

use crate::bridge::EngineResponse;
use super::load_game_mode_config;

pub(super) fn execute_load_scene(world: &mut World, path: &str) -> EngineResponse {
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

pub(super) fn execute_save_scene(world: &mut World, path: &str) -> EngineResponse {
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

pub(super) fn execute_get_scene_tree(world: &World) -> EngineResponse {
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

// ── FIX-B: Scene validation ──

/// Validate a .scene.ron file or the live world.
///
/// Checks:
/// - Duplicate entity names
/// - MeshRenderer.mesh pointing at a non-existent file on disk
/// - MeshRenderer.material empty (dangling reference warning)
pub(super) fn execute_validate_scene(world: &World, path: Option<&str>) -> EngineResponse {
    let mut issues: Vec<serde_json::Value> = Vec::new();

    match path {
        Some(p) => {
            match forge_scene::load_scene(std::path::Path::new(p)) {
                Err(e) => {
                    return EngineResponse::error(
                        "PARSE_FAILED",
                        format!("Failed to parse scene '{}': {}", p, e),
                    );
                }
                Ok(scene) => {
                    validate_scene_entities_file(&scene, &mut issues);
                }
            }
        }
        None => {
            validate_world_entities(world, &mut issues);
        }
    }

    let ok = !issues
        .iter()
        .any(|i| i.get("severity").and_then(|s| s.as_str()) == Some("error"));

    EngineResponse::success(serde_json::json!({
        "ok": ok,
        "issues": issues,
    }))
}

fn validate_scene_entities_file(
    scene: &forge_scene::Scene,
    issues: &mut Vec<serde_json::Value>,
) {
    let mut name_counts: std::collections::HashMap<String, usize> = Default::default();
    collect_entity_names(&scene.entities, &mut name_counts, issues);

    for (name, count) in &name_counts {
        if *count > 1 {
            issues.push(serde_json::json!({
                "severity": "warning",
                "entity": name,
                "message": format!("Duplicate entity name '{}' ({} occurrences)", name, count),
            }));
        }
    }
}

fn collect_entity_names(
    entities: &[forge_scene::EntityDescriptor],
    name_counts: &mut std::collections::HashMap<String, usize>,
    issues: &mut Vec<serde_json::Value>,
) {
    for entity in entities {
        *name_counts.entry(entity.name.clone()).or_insert(0) += 1;
        for comp in &entity.components {
            check_mesh_renderer_descriptor(comp, &entity.name, issues);
        }
        collect_entity_names(&entity.children, name_counts, issues);
    }
}

fn check_mesh_renderer_descriptor(
    comp: &forge_scene::ComponentDescriptor,
    entity_name: &str,
    issues: &mut Vec<serde_json::Value>,
) {
    if comp.type_name != "MeshRenderer" {
        return;
    }
    let ron_text = comp
        .raw_ron
        .clone()
        .unwrap_or_else(|| format!("{:?}", comp.data));

    if let Some(mesh_path) = extract_ron_string_field(&ron_text, "mesh") {
        if !mesh_path.is_empty() && !std::path::Path::new(&mesh_path).exists() {
            issues.push(serde_json::json!({
                "severity": "error",
                "entity": entity_name,
                "message": format!("MeshRenderer.mesh '{}' does not exist on disk", mesh_path),
            }));
        }
    }

    if let Some(material) = extract_ron_string_field(&ron_text, "material") {
        if material.is_empty() {
            issues.push(serde_json::json!({
                "severity": "warning",
                "entity": entity_name,
                "message": "MeshRenderer.material is empty (no material assigned)",
            }));
        }
    }
}

fn validate_world_entities(world: &World, issues: &mut Vec<serde_json::Value>) {
    use forge_renderer::MeshRenderer;

    let mut name_query = QueryState::<(Entity, &EntityName)>::new(world);
    let all_names: Vec<_> = name_query.collect(world);
    let mut name_counts: std::collections::HashMap<String, usize> = Default::default();
    for (_, n) in &all_names {
        *name_counts.entry(n.0.clone()).or_insert(0) += 1;
    }
    for (name, count) in &name_counts {
        if *count > 1 {
            issues.push(serde_json::json!({
                "severity": "warning",
                "entity": name,
                "message": format!("Duplicate entity name '{}' ({} occurrences)", name, count),
            }));
        }
    }

    let mut mr_query = QueryState::<(Entity, &EntityName, &MeshRenderer)>::new(world);
    let mesh_renderers: Vec<_> = mr_query.collect(world);
    for (_, name, mr) in &mesh_renderers {
        if !mr.mesh.is_empty() && !std::path::Path::new(&mr.mesh).exists() {
            issues.push(serde_json::json!({
                "severity": "error",
                "entity": name.0,
                "message": format!("MeshRenderer.mesh '{}' does not exist on disk", mr.mesh),
            }));
        }
        if mr.material.as_deref().map(|s| s.is_empty()).unwrap_or(true) {
            issues.push(serde_json::json!({
                "severity": "warning",
                "entity": name.0,
                "message": "MeshRenderer.material is empty or unset (no material assigned)",
            }));
        }
    }
}

fn extract_ron_string_field(ron_text: &str, key: &str) -> Option<String> {
    let needle = format!("{}:", key);
    let pos = ron_text.find(&needle)?;
    let after = ron_text[pos + needle.len()..].trim_start();
    if after.starts_with('"') {
        let inner = &after[1..];
        let end = inner.find('"')?;
        Some(inner[..end].to_string())
    } else {
        None
    }
}
