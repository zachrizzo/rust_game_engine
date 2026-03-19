//! Editor mode system.
//!
//! [`EditorMode`] controls which top-level editing context the user is in
//! (object selection, landscape painting, actor placement, or engine settings).

use serde::{Deserialize, Serialize};

/// Top-level editing mode displayed in the left-hand mode bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EditorMode {
    /// Default mode – select, move, rotate, and scale entities.
    Select,
    /// Landscape sculpting and painting tools.
    Landscape,
    /// Drag-and-drop placement of actors / prefabs.
    Place,
    /// Engine and project settings.
    Settings,
}

impl Default for EditorMode {
    fn default() -> Self {
        Self::Select
    }
}

impl EditorMode {
    /// Static array of all modes, for iteration in panels.
    pub const ALL: &'static [EditorMode] = &[
        EditorMode::Select,
        EditorMode::Landscape,
        EditorMode::Place,
        EditorMode::Settings,
    ];

    /// Human-readable label for menus and tooltips.
    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Landscape => "Landscape",
            Self::Place => "Place",
            Self::Settings => "Settings",
        }
    }

    /// Short icon-style label (3-4 characters) for the mode bar.
    pub fn icon_label(self) -> &'static str {
        match self {
            Self::Select => "SEL",
            Self::Landscape => "LND",
            Self::Place => "PLC",
            Self::Settings => "SET",
        }
    }

    /// Tooltip description shown on hover.
    pub fn tooltip(self) -> &'static str {
        match self {
            Self::Select => "Select, move, rotate, and scale entities",
            Self::Landscape => "Sculpt and paint landscape terrain",
            Self::Place => "Place actors and prefabs in the scene",
            Self::Settings => "Configure engine and project settings",
        }
    }

    /// Returns a static slice of all available modes.
    pub fn all() -> &'static [EditorMode] {
        &[
            EditorMode::Select,
            EditorMode::Landscape,
            EditorMode::Place,
            EditorMode::Settings,
        ]
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_mode_is_select() {
        assert_eq!(EditorMode::default(), EditorMode::Select);
    }

    #[test]
    fn all_modes_returns_four() {
        assert_eq!(EditorMode::all().len(), 4);
    }

    #[test]
    fn mode_labels_not_empty() {
        for mode in EditorMode::all() {
            assert!(!mode.label().is_empty());
            assert!(!mode.icon_label().is_empty());
            assert!(!mode.tooltip().is_empty());
        }
    }

    #[test]
    fn mode_serialization_roundtrip() {
        for &mode in EditorMode::all() {
            let json = serde_json::to_string(&mode).expect("serialize");
            let back: EditorMode = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(mode, back);
        }
    }
}
