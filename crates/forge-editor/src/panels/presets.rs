//! Shared entity preset metadata and menu helpers.

use crate::theme;

/// Preset entity types for quick spawning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EntityPreset {
    Empty,
    Cube,
    Sphere,
    Cylinder,
    Cone,
    Torus,
    Plane,
    DirectionalLight,
    PointLight,
    SpotLight,
    Camera,
    PhysicsCube,
    Player,
    SpawnPoint,
    Terrain,
    Water,
    Sky,
}

/// Placement category filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PlacementCategory {
    All,
    Primitives,
    Lights,
    Gameplay,
    Environment,
}

impl PlacementCategory {
    pub fn label(&self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Primitives => "Primitives",
            Self::Lights => "Lights",
            Self::Gameplay => "Gameplay",
            Self::Environment => "Environment",
        }
    }

    pub fn color(&self) -> egui::Color32 {
        match self {
            Self::All => theme::TEXT_SECONDARY,
            Self::Primitives => theme::COMP_MESH,
            Self::Lights => theme::COMP_LIGHT,
            Self::Gameplay => theme::COMP_CHARACTER,
            Self::Environment => theme::STATUS_SUCCESS,
        }
    }

    pub fn all() -> &'static [PlacementCategory] {
        &[
            Self::All,
            Self::Primitives,
            Self::Lights,
            Self::Gameplay,
            Self::Environment,
        ]
    }
}

/// Shared preset metadata used by menus and placement lists.
#[derive(Debug, Clone, Copy)]
pub struct PresetEntry {
    pub preset: EntityPreset,
    pub menu_label: &'static str,
    pub list_label: &'static str,
    pub category: PlacementCategory,
}

const PRESET_ENTRIES: &[PresetEntry] = &[
    // Primitives
    PresetEntry {
        preset: EntityPreset::Empty,
        menu_label: "Empty",
        list_label: "Empty Actor",
        category: PlacementCategory::Primitives,
    },
    PresetEntry {
        preset: EntityPreset::Cube,
        menu_label: "Cube",
        list_label: "Cube",
        category: PlacementCategory::Primitives,
    },
    PresetEntry {
        preset: EntityPreset::Sphere,
        menu_label: "Sphere",
        list_label: "Sphere",
        category: PlacementCategory::Primitives,
    },
    PresetEntry {
        preset: EntityPreset::Cylinder,
        menu_label: "Cylinder",
        list_label: "Cylinder",
        category: PlacementCategory::Primitives,
    },
    PresetEntry {
        preset: EntityPreset::Cone,
        menu_label: "Cone",
        list_label: "Cone",
        category: PlacementCategory::Primitives,
    },
    PresetEntry {
        preset: EntityPreset::Torus,
        menu_label: "Torus",
        list_label: "Torus",
        category: PlacementCategory::Primitives,
    },
    PresetEntry {
        preset: EntityPreset::Plane,
        menu_label: "Plane",
        list_label: "Plane",
        category: PlacementCategory::Primitives,
    },
    // Lights
    PresetEntry {
        preset: EntityPreset::DirectionalLight,
        menu_label: "Directional Light",
        list_label: "Directional Light",
        category: PlacementCategory::Lights,
    },
    PresetEntry {
        preset: EntityPreset::PointLight,
        menu_label: "Point Light",
        list_label: "Point Light",
        category: PlacementCategory::Lights,
    },
    PresetEntry {
        preset: EntityPreset::SpotLight,
        menu_label: "Spot Light",
        list_label: "Spot Light",
        category: PlacementCategory::Lights,
    },
    // Gameplay
    PresetEntry {
        preset: EntityPreset::Camera,
        menu_label: "Camera",
        list_label: "Camera",
        category: PlacementCategory::Gameplay,
    },
    PresetEntry {
        preset: EntityPreset::Player,
        menu_label: "Player Character",
        list_label: "Player Character",
        category: PlacementCategory::Gameplay,
    },
    PresetEntry {
        preset: EntityPreset::SpawnPoint,
        menu_label: "Spawn Point",
        list_label: "Player Start",
        category: PlacementCategory::Gameplay,
    },
    PresetEntry {
        preset: EntityPreset::PhysicsCube,
        menu_label: "Physics Cube",
        list_label: "Physics Cube",
        category: PlacementCategory::Gameplay,
    },
    // Environment
    PresetEntry {
        preset: EntityPreset::Terrain,
        menu_label: "Terrain",
        list_label: "Terrain",
        category: PlacementCategory::Environment,
    },
    PresetEntry {
        preset: EntityPreset::Water,
        menu_label: "Water",
        list_label: "Water",
        category: PlacementCategory::Environment,
    },
    PresetEntry {
        preset: EntityPreset::Sky,
        menu_label: "Sky",
        list_label: "Sky",
        category: PlacementCategory::Environment,
    },
];

pub fn preset_entries() -> &'static [PresetEntry] {
    PRESET_ENTRIES
}

pub fn add_entity_menu_ui(ui: &mut egui::Ui, target: &mut Option<EntityPreset>) {
    menu_section(ui, "PRIMITIVES", PlacementCategory::Primitives, target);
    ui.separator();
    menu_section(ui, "LIGHTS", PlacementCategory::Lights, target);
    ui.separator();
    menu_section(ui, "ENVIRONMENT", PlacementCategory::Environment, target);
    ui.separator();
    menu_section(ui, "GAMEPLAY", PlacementCategory::Gameplay, target);
}

fn menu_section(
    ui: &mut egui::Ui,
    label: &str,
    category: PlacementCategory,
    target: &mut Option<EntityPreset>,
) {
    ui.label(label);
    for entry in PRESET_ENTRIES
        .iter()
        .filter(|entry| entry.category == category)
    {
        if ui.button(entry.menu_label).clicked() {
            *target = Some(entry.preset);
            ui.close();
        }
    }
}
