//! Editor tab enumeration for the dock layout.

use serde::{Deserialize, Serialize};

/// The available editor panels, each represented as a tab in the dock layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EditorTab {
    /// 3D viewport for scene rendering.
    Viewport,
    /// Tree view of all entities in the scene.
    SceneHierarchy,
    /// Property inspector for the selected entity.
    Inspector,
    /// File browser for project assets.
    AssetBrowser,
    /// Log output and command console.
    Console,
    /// Performance profiler (frame times, draw calls, etc.).
    Profiler,
    /// Environment settings (sky, fog, ambient).
    Environment,
    /// World/terrain editor (heightmap, voxel).
    World,
}

impl EditorTab {
    /// Human-readable label for display in the tab bar.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Viewport => "Viewport",
            Self::SceneHierarchy => "World Outliner",
            Self::Inspector => "Details",
            Self::AssetBrowser => "Content Browser",
            Self::Console => "Output Log",
            Self::Profiler => "Profiler",
            Self::Environment => "Environment",
            Self::World => "World Settings",
        }
    }

    /// Returns all tab variants.
    pub fn all() -> &'static [EditorTab] {
        &[
            Self::Viewport,
            Self::SceneHierarchy,
            Self::Inspector,
            Self::AssetBrowser,
            Self::Console,
            Self::Profiler,
            Self::Environment,
            Self::World,
        ]
    }
}

impl std::fmt::Display for EditorTab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_tabs() {
        assert_eq!(EditorTab::all().len(), 8);
    }

    #[test]
    fn test_labels() {
        assert_eq!(EditorTab::Viewport.label(), "Viewport");
        assert_eq!(EditorTab::Console.label(), "Output Log");
        assert_eq!(EditorTab::Environment.label(), "Environment");
    }

    #[test]
    fn test_display() {
        assert_eq!(format!("{}", EditorTab::Inspector), "Details");
    }
}
