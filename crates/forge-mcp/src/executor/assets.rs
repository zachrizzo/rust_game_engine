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
/// Two-tier strategy:
///
/// **Tier 1 (preferred):** If `GpuContext` and `RenderPipelineState` are
/// present (i.e. the engine is running under WinitRunner with an active render
/// target), perform a real GPU readback via `capture_frame_to_png`.
///
/// **Tier 2 (headless fallback):** If either GPU resource is absent the engine
/// is running headless (e.g. in the AI dev loop with no window).  Rather than
/// returning `no_surface`, we synthesise a solid dark-grey placeholder PNG
/// using `encode_rgba_to_png_bytes` — a pure-CPU helper that requires no wgpu
/// device.  The response includes `headless: true` so callers can distinguish
/// it from a real frame capture.  The placeholder is deterministic and stable
/// across runs, which is fine because in headless mode the agent uses the
/// observation dump (`forge_observe::observe_dump`, exposed via the CLI's
/// `--observe` / ai-serve channel) for state-of-truth; screenshots are only a
/// secondary check.
///
/// Why the placeholder rather than spinning up an offscreen wgpu device?
/// Initialising a headless wgpu adapter on macOS/CI is unreliable (Metal /
/// Vulkan availability varies), adds significant latency, and is not needed for
/// the AI dev loop.  A placeholder PNG is always available.
pub(super) fn execute_screenshot(
    world: &forge_ecs::World,
    width: Option<u32>,
    height: Option<u32>,
    path: Option<String>,
) -> EngineResponse {
    use forge_renderer::screenshot::encode_rgba_to_png_bytes;
    use forge_renderer::TargetSize;

    // Resolve thumbnail dimensions (defaults: 256×144).
    let target = TargetSize {
        width: width.unwrap_or(256).max(1),
        height: height.unwrap_or(144).max(1),
    };

    // ── Tier 1: real GPU readback ─────────────────────────────────────────
    // Only attempt if both GPU resources are present; otherwise fall through.
    #[cfg(not(test))]
    {
        use forge_render_backend::GpuContext;
        use forge_renderer::{RenderPipelineState, capture_frame_to_png};

        if let (Some(gpu), Some(pipeline)) = (
            world.resource::<GpuContext>(),
            world.resource::<RenderPipelineState>(),
        ) {
            let device = gpu.device.clone();
            let queue = gpu.queue.clone();
            let hdr_tex = &pipeline.frame_renderer.hdr_target().color_tex;

            return match capture_frame_to_png(&device, &queue, hdr_tex, target) {
                Err(e) => EngineResponse::error("capture_failed", e.to_string()),
                Ok(png_bytes) => encode_screenshot_response(png_bytes, &target, &path, false),
            };
        }
    }

    // ── Tier 2: headless placeholder ──────────────────────────────────────
    // Generate a solid dark-grey (0x33, 0x33, 0x33, 0xFF) RGBA image.
    let total_pixels = (target.width * target.height) as usize;
    let rgba: Vec<u8> = std::iter::repeat([0x33u8, 0x33, 0x33, 0xFF])
        .take(total_pixels)
        .flatten()
        .collect();

    match encode_rgba_to_png_bytes(&rgba, target.width, target.height) {
        Err(e) => EngineResponse::error("capture_failed", e.to_string()),
        Ok(png_bytes) => encode_screenshot_response(png_bytes, &target, &path, true),
    }
}

/// Shared helper: turn raw PNG bytes into the appropriate `EngineResponse`.
///
/// If `path` is `Some`, the PNG is written to disk; otherwise it is
/// base64-encoded inline.  `headless` is forwarded as a JSON field so callers
/// know whether the image is a real frame or the grey placeholder.
fn encode_screenshot_response(
    png_bytes: Vec<u8>,
    target: &forge_renderer::TargetSize,
    path: &Option<String>,
    headless: bool,
) -> EngineResponse {
    let size_bytes = png_bytes.len();
    if let Some(file_path) = path {
        match std::fs::write(file_path, &png_bytes) {
            Ok(()) => EngineResponse::success(serde_json::json!({
                "saved": file_path,
                "size_bytes": size_bytes,
                "width": target.width,
                "height": target.height,
                "headless": headless,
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
            "headless": headless,
        }))
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod screenshot_tests {
    use super::*;
    use forge_ecs::World;

    /// In test builds `#[cfg(not(test))]` suppresses the GPU-readback path so
    /// `execute_screenshot` always falls through to the headless placeholder.
    /// This verifies that the fallback returns Ok with a valid PNG and
    /// `headless: true`.
    #[test]
    fn screenshot_fallback_in_headless() {
        let world = World::new(); // no GpuContext / RenderPipelineState
        let resp = execute_screenshot(&world, Some(64), Some(36), None);
        assert!(resp.is_success(), "headless screenshot should return Ok, got {:?}", resp);
        if let EngineResponse::Success(data) = resp {
            assert_eq!(data["headless"], true, "headless flag must be set");
            assert_eq!(data["width"], 64);
            assert_eq!(data["height"], 36);

            let b64 = data["png_base64"].as_str().expect("png_base64 field");
            let png_bytes = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .expect("valid base64");

            // PNG magic: \x89PNG
            assert!(
                png_bytes.starts_with(&[137, 80, 78, 71]),
                "returned bytes should be a valid PNG"
            );
            assert!(!png_bytes.is_empty(), "PNG must be non-empty");
        }
    }
}
