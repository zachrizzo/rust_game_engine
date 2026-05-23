//! Asset listing and screenshot executor.

use crate::bridge::EngineResponse;
use base64::Engine as _;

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

/// Execute a screenshot command.
///
/// Looks up `GpuContext` and `RenderPipelineState` from the ECS world.  If
/// either is absent (headless / no active render target) it returns a
/// structured `no_surface` error that MCP clients can detect.
///
/// When both are present the HDR `color_tex` (Rgba16Float, COPY_SRC) is read
/// back to the CPU, decoded, down-scaled and PNG-encoded.  The result is
/// either base64-encoded inline or written to a file depending on whether
/// `path` is `Some`.
pub(super) fn execute_screenshot(
    world: &forge_ecs::World,
    width: Option<u32>,
    height: Option<u32>,
    path: Option<String>,
) -> EngineResponse {
    use forge_render_backend::GpuContext;
    use forge_renderer::{RenderPipelineState, TargetSize, capture_frame_to_png};

    // Resolve thumbnail dimensions (defaults: 256×144).
    let target = TargetSize {
        width: width.unwrap_or(256).max(1),
        height: height.unwrap_or(144).max(1),
    };

    // Require a live GPU context (present when running with WinitRunner).
    let Some(gpu) = world.resource::<GpuContext>() else {
        return EngineResponse::Error {
            code: "no_surface".to_string(),
            message: "Screenshot requires an active render target".to_string(),
            suggestion: Some(
                "Run with WinitRunner, not DefaultRunner".to_string(),
            ),
        };
    };

    // Require a rendered frame (FrameRenderer initialised after first frame).
    let Some(pipeline) = world.resource::<RenderPipelineState>() else {
        return EngineResponse::Error {
            code: "no_surface".to_string(),
            message: "No rendered frame available yet — the renderer has not produced a frame".to_string(),
            suggestion: Some(
                "Ensure at least one render frame has completed before calling forge_screenshot".to_string(),
            ),
        };
    };

    let device = gpu.device.clone();
    let queue = gpu.queue.clone();
    let hdr_tex = &pipeline.frame_renderer.hdr_target().color_tex;

    match capture_frame_to_png(&device, &queue, hdr_tex, target) {
        Err(e) => EngineResponse::error("capture_failed", e.to_string()),
        Ok(png_bytes) => {
            let size_bytes = png_bytes.len();
            if let Some(ref file_path) = path {
                match std::fs::write(file_path, &png_bytes) {
                    Ok(()) => EngineResponse::success(serde_json::json!({
                        "saved": file_path,
                        "size_bytes": size_bytes,
                        "width": target.width,
                        "height": target.height,
                    })),
                    Err(e) => EngineResponse::error(
                        "write_failed",
                        format!("Failed to write screenshot to '{}': {}", file_path, e),
                    ),
                }
            } else {
                let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                EngineResponse::success(serde_json::json!({
                    "png_base64": b64,
                    "width": target.width,
                    "height": target.height,
                    "size_bytes": size_bytes,
                }))
            }
        }
    }
}
