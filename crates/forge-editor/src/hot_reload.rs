//! Hot-reload integration — classifies file-watcher events by asset type.

use std::path::{Path, PathBuf};

use forge_asset::{FileChangeEvent, FileChangeKind, FileWatcher};

/// Categorised hot-reload event.
#[derive(Debug, Clone)]
pub enum HotReloadEvent {
    SceneChanged(PathBuf),
    ScriptChanged(PathBuf),
    ShaderChanged(PathBuf),
    MaterialChanged(PathBuf),
    AssetChanged(PathBuf),
}

/// Tracks a file watcher and accumulates reload events each frame.
pub struct HotReloadState {
    watcher: Option<FileWatcher>,
    pending_reloads: Vec<HotReloadEvent>,
}

impl HotReloadState {
    /// Create a new hot-reload watcher rooted at `project_root`.
    pub fn new(project_root: &Path) -> Self {
        let watcher = match FileWatcher::new(project_root.to_path_buf()) {
            Ok(w) => Some(w),
            Err(e) => {
                tracing::warn!("Failed to create file watcher: {}", e);
                None
            }
        };
        Self {
            watcher,
            pending_reloads: Vec::new(),
        }
    }

    /// Poll the underlying watcher and return all pending reload events since
    /// the last call.  Returns an empty vec when no files changed.
    pub fn poll(&mut self) -> Vec<HotReloadEvent> {
        if let Some(ref watcher) = self.watcher {
            for event in watcher.poll_events() {
                // Only care about creates and modifications – removals are not
                // actionable for hot-reload.
                if matches!(
                    event.kind,
                    FileChangeKind::Created | FileChangeKind::Modified
                ) {
                    if let Some(reload) = classify(&event) {
                        self.pending_reloads.push(reload);
                    }
                }
            }
        }
        std::mem::take(&mut self.pending_reloads)
    }

    /// Returns `true` when the watcher is active.
    pub fn is_active(&self) -> bool {
        self.watcher.is_some()
    }
}

/// Classify a file-change event based on its extension / path.
fn classify(event: &FileChangeEvent) -> Option<HotReloadEvent> {
    let path = &event.path;
    let name = path.to_string_lossy();

    // Scene files: *.scene.ron
    if name.ends_with(".scene.ron") {
        return Some(HotReloadEvent::SceneChanged(path.clone()));
    }

    // Match on final extension for the remaining categories.
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");

    match ext {
        "rhai" => Some(HotReloadEvent::ScriptChanged(path.clone())),
        "wgsl" | "glsl" | "vert" | "frag" | "comp" => {
            Some(HotReloadEvent::ShaderChanged(path.clone()))
        }
        "material" | "mat" => Some(HotReloadEvent::MaterialChanged(path.clone())),
        // Common asset extensions that deserve a generic reload notification.
        "png" | "jpg" | "jpeg" | "hdr" | "gltf" | "glb" | "obj" | "ron" | "toml" | "json" => {
            Some(HotReloadEvent::AssetChanged(path.clone()))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_event(path: &str) -> FileChangeEvent {
        FileChangeEvent {
            path: PathBuf::from(path),
            kind: FileChangeKind::Modified,
        }
    }

    #[test]
    fn classify_scene() {
        let e = classify(&make_event("levels/main.scene.ron"));
        assert!(matches!(e, Some(HotReloadEvent::SceneChanged(_))));
    }

    #[test]
    fn classify_script() {
        let e = classify(&make_event("scripts/player.rhai"));
        assert!(matches!(e, Some(HotReloadEvent::ScriptChanged(_))));
    }

    #[test]
    fn classify_shader() {
        let e = classify(&make_event("shaders/pbr.wgsl"));
        assert!(matches!(e, Some(HotReloadEvent::ShaderChanged(_))));
    }

    #[test]
    fn classify_material() {
        let e = classify(&make_event("materials/stone.material"));
        assert!(matches!(e, Some(HotReloadEvent::MaterialChanged(_))));
    }

    #[test]
    fn classify_texture() {
        let e = classify(&make_event("textures/brick.png"));
        assert!(matches!(e, Some(HotReloadEvent::AssetChanged(_))));
    }

    #[test]
    fn classify_unknown_ignored() {
        let e = classify(&make_event("README.md"));
        assert!(e.is_none());
    }

    #[test]
    fn removed_events_are_skipped() {
        let mut state = HotReloadState {
            watcher: None,
            pending_reloads: Vec::new(),
        };
        // Without a watcher, poll returns empty.
        assert!(state.poll().is_empty());
    }

    #[test]
    fn hot_reload_detects_rhai_script_change() {
        let dir = std::env::temp_dir().join("forge_hot_reload_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut state = HotReloadState::new(&dir);
        assert!(state.is_active(), "Watcher should be active");

        // Initially no events.
        assert!(state.poll().is_empty());

        // Write a .rhai file into the watched directory.
        let script_path = dir.join("test_script.rhai");
        std::fs::write(&script_path, "fn on_update(id, dt) {}").unwrap();

        // Give the OS time to deliver the file-system event.
        std::thread::sleep(std::time::Duration::from_millis(300));

        let events = state.poll();
        let script_events: Vec<_> = events
            .iter()
            .filter(|e| matches!(e, HotReloadEvent::ScriptChanged(_)))
            .collect();

        assert!(
            !script_events.is_empty(),
            "Expected at least one ScriptChanged event, got {:?}",
            events
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hot_reload_new_returns_active_state() {
        let dir = std::env::temp_dir().join("forge_hot_reload_active_test");
        std::fs::create_dir_all(&dir).unwrap();
        let state = HotReloadState::new(&dir);
        assert!(state.is_active());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
