//! Asset listing executor.

use crate::bridge::EngineResponse;

pub(super) fn execute_list_assets(asset_type: Option<String>) -> EngineResponse {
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
