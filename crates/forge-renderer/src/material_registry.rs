//! Material registry for scene-authored renderer material IDs.
//!
//! AI-authored games can register lightweight material properties by ID without
//! changing renderer code. Registry entries override the renderer's built-in
//! fallback IDs, and unknown IDs resolve to a neutral default material.

use std::borrow::Cow;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// CPU-side material properties used by the forward renderer.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MaterialProperties {
    /// RGBA base color used when the mesh does not provide vertex colors.
    #[serde(alias = "base_color")]
    pub color: [f32; 4],
    /// Metallic factor in the PBR shader, from 0.0 to 1.0.
    pub metallic: f32,
    /// Roughness factor in the PBR shader, from 0.0 to 1.0.
    pub roughness: f32,
}

impl MaterialProperties {
    pub const DEFAULT_COLOR: [f32; 4] = [0.8, 0.8, 0.8, 1.0];
    pub const DEFAULT_METALLIC: f32 = 0.0;
    pub const DEFAULT_ROUGHNESS: f32 = 0.5;

    pub const fn new(color: [f32; 4]) -> Self {
        Self {
            color,
            metallic: Self::DEFAULT_METALLIC,
            roughness: Self::DEFAULT_ROUGHNESS,
        }
    }

    pub const fn with_metallic(mut self, metallic: f32) -> Self {
        self.metallic = metallic;
        self
    }

    pub const fn with_roughness(mut self, roughness: f32) -> Self {
        self.roughness = roughness;
        self
    }

    pub(crate) fn material_params(self) -> [f32; 4] {
        [self.metallic, self.roughness, 0.0, 0.0]
    }
}

impl Default for MaterialProperties {
    fn default() -> Self {
        Self::new(Self::DEFAULT_COLOR)
    }
}

/// Renderer material registry resource.
///
/// Keys are material IDs referenced by [`crate::mesh::MeshRenderer::material`].
/// Use [`MaterialRegistry::insert`] to normalize IDs the same way the renderer
/// resolves them; deserialization normalizes mixed-case authored keys at load
/// time so [`MaterialRegistry::resolve`] (called per entity per frame) stays a
/// plain map lookup.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MaterialRegistry {
    #[serde(deserialize_with = "deserialize_normalized_materials")]
    pub materials: BTreeMap<String, MaterialProperties>,
}

fn deserialize_normalized_materials<'de, D>(
    deserializer: D,
) -> Result<BTreeMap<String, MaterialProperties>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = BTreeMap::<String, MaterialProperties>::deserialize(deserializer)?;
    Ok(raw
        .into_iter()
        .filter_map(|(key, value)| {
            normalize_material_id(&key).map(|normalized| (normalized.into_owned(), value))
        })
        .collect())
}

impl MaterialRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert or replace a material by ID.
    ///
    /// IDs are trimmed and lowercased so `Grass`, `grass`, and ` grass ` refer
    /// to the same material.
    pub fn insert(
        &mut self,
        material_id: impl AsRef<str>,
        properties: MaterialProperties,
    ) -> Option<MaterialProperties> {
        let material_id = normalize_material_id(material_id.as_ref())?;
        self.materials.insert(material_id.into_owned(), properties)
    }

    pub fn with_material(
        mut self,
        material_id: impl AsRef<str>,
        properties: MaterialProperties,
    ) -> Self {
        self.insert(material_id, properties);
        self
    }

    /// Get a registry-authored material by ID without consulting built-ins.
    pub fn get(&self, material_id: &str) -> Option<&MaterialProperties> {
        let normalized = normalize_material_id(material_id)?;
        self.get_normalized(&normalized)
    }

    /// Resolve a material ID using registry overrides first, then built-ins.
    pub fn resolve(&self, material_id: Option<&str>) -> MaterialProperties {
        let Some(material_id) = material_id.and_then(normalize_material_id) else {
            return MaterialProperties::default();
        };

        self.get_normalized(&material_id)
            .copied()
            .or_else(|| builtin_material_properties_by_normalized(&material_id))
            .unwrap_or_default()
    }

    /// Resolve a material ID when the registry resource may not be installed.
    pub fn resolve_from(
        registry: Option<&MaterialRegistry>,
        material_id: Option<&str>,
    ) -> MaterialProperties {
        match registry {
            Some(registry) => registry.resolve(material_id),
            None => resolve_builtin_or_default(material_id),
        }
    }

    fn get_normalized(&self, normalized_id: &str) -> Option<&MaterialProperties> {
        // Keys are normalized at insert/deserialize time, so a miss here is a
        // real miss — no slow fallback scan on the per-entity render path.
        self.materials.get(normalized_id)
    }
}

/// Look up one of the renderer's built-in fallback materials.
pub fn builtin_material_properties(material_id: &str) -> Option<MaterialProperties> {
    let normalized = normalize_material_id(material_id)?;
    builtin_material_properties_by_normalized(&normalized)
}

fn resolve_builtin_or_default(material_id: Option<&str>) -> MaterialProperties {
    material_id
        .and_then(builtin_material_properties)
        .unwrap_or_default()
}

fn normalize_material_id(material_id: &str) -> Option<Cow<'_, str>> {
    let material_id = material_id.trim();
    if material_id.is_empty() {
        None
    } else if material_id.bytes().any(|b| b.is_ascii_uppercase()) {
        Some(Cow::Owned(material_id.to_ascii_lowercase()))
    } else {
        // Already normalized (the common case on the per-frame resolve path) —
        // avoid a String allocation per entity per frame.
        Some(Cow::Borrowed(material_id))
    }
}

fn builtin_material_properties_by_normalized(material_id: &str) -> Option<MaterialProperties> {
    let color = match material_id {
        "terrain_grass" | "planet_grass" | "grass" => [0.045, 0.23, 0.075, 1.0],
        "crop_field" => [0.24, 0.34, 0.055, 1.0],
        "dirt_path" => [0.30, 0.19, 0.105, 1.0],
        "planet_rim" | "stone" => [0.075, 0.085, 0.105, 1.0],
        "basalt" => [0.055, 0.065, 0.085, 1.0],
        "crystal" => [0.02, 0.68, 0.95, 1.0],
        "food_resource" => [0.58, 0.025, 0.045, 1.0],
        "wood_resource" | "tree_canopy" => [0.025, 0.16, 0.055, 1.0],
        "gold_resource" => [0.88, 0.50, 0.035, 1.0],
        "blue_villager" => [0.055, 0.38, 0.82, 1.0],
        "blue_spearman" => [0.03, 0.23, 0.68, 1.0],
        "blue_archer" => [0.02, 0.14, 0.52, 1.0],
        "blue_knight" => [0.035, 0.06, 0.32, 1.0],
        "blue_town_center" => [0.055, 0.18, 0.58, 1.0],
        "blue_barracks" => [0.075, 0.27, 0.64, 1.0],
        "blue_archery_range" => [0.09, 0.34, 0.60, 1.0],
        "blue_stable" => [0.10, 0.24, 0.46, 1.0],
        "blue_house" => [0.15, 0.36, 0.68, 1.0],
        "blue_keep" => [0.035, 0.10, 0.42, 1.0],
        "red_unit" => [0.64, 0.035, 0.025, 1.0],
        "red_keep" => [0.40, 0.015, 0.015, 1.0],
        "red_barracks" => [0.54, 0.025, 0.02, 1.0],
        "red_house" => [0.60, 0.075, 0.035, 1.0],
        "red_structure" => [0.52, 0.03, 0.02, 1.0],
        "player_worker" => [0.02, 0.72, 0.95, 1.0],
        "player_ranger" => [0.02, 0.28, 0.95, 1.0],
        "player_guardian" => [0.02, 0.18, 0.62, 1.0],
        "player_core" => [0.02, 0.20, 0.88, 1.0],
        "player_structure" => [0.04, 0.42, 0.78, 1.0],
        "enemy_raider" => [0.95, 0.06, 0.035, 1.0],
        "enemy_core" => [0.62, 0.015, 0.035, 1.0],
        "enemy_structure" => [0.82, 0.05, 0.035, 1.0],
        "fps_floor" | "fps_floor_base" => [0.18, 0.20, 0.19, 1.0],
        "fps_wall" => [0.30, 0.32, 0.34, 1.0],
        "fps_cover" | "fps_cover_wood" => [0.42, 0.36, 0.24, 1.0],
        "fps_cover_stone" => [0.28, 0.30, 0.31, 1.0],
        "fps_cover_ore" => [0.24, 0.32, 0.38, 1.0],
        "fps_dirt_block" => [0.34, 0.20, 0.11, 1.0],
        "fps_grass_block" => [0.08, 0.36, 0.12, 1.0],
        "fps_stone_block" => [0.38, 0.40, 0.39, 1.0],
        "fps_ore_block" => [0.12, 0.52, 0.66, 1.0],
        "fps_crate_block" => [0.48, 0.30, 0.14, 1.0],
        "fps_arm_left" => [0.62, 0.44, 0.31, 1.0],
        "fps_arm_right" => [0.58, 0.40, 0.29, 1.0],
        "fps_weapon_body" => [0.08, 0.10, 0.12, 1.0],
        "fps_weapon_barrel" => [0.02, 0.03, 0.04, 1.0],
        "fps_weapon_sight" => [0.02, 0.62, 0.78, 1.0],
        "fps_muzzle_flash" => [1.0, 0.66, 0.08, 1.0],
        "fps_player_sword" => [0.78, 0.84, 0.86, 1.0],
        "fps_player_guard" => [0.58, 0.42, 0.18, 1.0],
        "fps_player_slash" => [0.82, 0.94, 1.0, 1.0],
        "fps_player_projectile" => [1.0, 0.92, 0.12, 1.0],
        "fps_tracer" => [0.26, 0.84, 1.0, 1.0],
        "fps_tracer_hit" => [1.0, 0.86, 0.15, 1.0],
        "fps_enemy_grunt" => [0.88, 0.08, 0.045, 1.0],
        "fps_enemy_shooter" => [0.95, 0.38, 0.06, 1.0],
        "fps_enemy_brute" => [0.55, 0.02, 0.015, 1.0],
        "fps_enemy_footman" => [0.88, 0.08, 0.045, 1.0],
        "fps_enemy_duelist" => [0.95, 0.38, 0.06, 1.0],
        "fps_enemy_champion" => [0.55, 0.02, 0.015, 1.0],
        "fps_enemy_arm" => [0.72, 0.06, 0.04, 1.0],
        "fps_enemy_weapon" => [0.06, 0.035, 0.03, 1.0],
        "fps_enemy_muzzle_flash" => [1.0, 0.28, 0.08, 1.0],
        "fps_enemy_sword" => [0.70, 0.72, 0.74, 1.0],
        "fps_enemy_slash" => [1.0, 0.20, 0.08, 1.0],
        "fps_enemy_projectile" => [1.0, 0.16, 0.04, 1.0],
        "fps_ally_rifleman" => [0.04, 0.34, 0.88, 1.0],
        "fps_ally_vanguard" => [0.04, 0.34, 0.88, 1.0],
        "fps_ally_medic" => [0.05, 0.60, 0.54, 1.0],
        "fps_ally_heavy" => [0.04, 0.18, 0.58, 1.0],
        "fps_ally_guardian" => [0.04, 0.18, 0.58, 1.0],
        "fps_ally_arm" => [0.10, 0.42, 0.84, 1.0],
        "fps_ally_weapon" => [0.035, 0.075, 0.12, 1.0],
        "fps_ally_muzzle_flash" => [0.20, 0.86, 1.0, 1.0],
        "fps_ally_sword" => [0.68, 0.80, 0.88, 1.0],
        "fps_ally_slash" => [0.22, 0.92, 1.0, 1.0],
        "fps_ally_projectile" => [0.12, 0.92, 1.0, 1.0],
        "fps_ally_heal" => [0.20, 1.0, 0.56, 1.0],
        "fps_pickup_health" => [0.02, 0.8, 0.22, 1.0],
        "fps_pickup_ammo" => [0.9, 0.72, 0.06, 1.0],
        "fps_pickup_stamina" => [0.95, 0.78, 0.10, 1.0],
        "fps_goal" => [0.04, 0.6, 0.95, 1.0],
        "fps_hit_marker" => [0.95, 0.92, 0.08, 1.0],
        "neutral" => [0.48, 0.44, 0.34, 1.0],
        _ => return None,
    };

    Some(MaterialProperties::new(color))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_material_overrides_builtin_color() {
        let override_material = MaterialProperties::new([1.0, 0.0, 0.8, 1.0]).with_roughness(0.2);
        let registry = MaterialRegistry::new().with_material("grass", override_material);

        assert_eq!(registry.resolve(Some("grass")), override_material);
        assert_eq!(registry.resolve(Some("GRASS")), override_material);
    }

    #[test]
    fn registry_extends_material_ids() {
        let ai_material = MaterialProperties::new([0.2, 0.9, 1.0, 0.75]).with_metallic(0.8);
        let registry = MaterialRegistry::new().with_material("ai_force_field", ai_material);

        assert_eq!(registry.resolve(Some("ai_force_field")), ai_material);
    }

    #[test]
    fn builtins_fallback_without_registry() {
        assert_eq!(
            MaterialRegistry::resolve_from(None, Some("grass")).color,
            [0.045, 0.23, 0.075, 1.0],
        );
    }

    #[test]
    fn unknown_material_uses_neutral_default() {
        let registry = MaterialRegistry::new();

        assert_eq!(
            registry.resolve(Some("missing_material")),
            MaterialProperties::default(),
        );
        assert_eq!(registry.resolve(None), MaterialProperties::default());
    }

    #[test]
    fn material_registry_serde_roundtrip() {
        use crate::test_utils::assert_json_roundtrip;

        let registry = MaterialRegistry::new().with_material(
            "ai_glass",
            MaterialProperties::new([0.6, 0.9, 1.0, 0.35])
                .with_metallic(0.1)
                .with_roughness(0.05),
        );

        assert_json_roundtrip!(registry, MaterialRegistry);
    }

    #[test]
    fn authored_json_can_use_base_color_alias() {
        let registry: MaterialRegistry = serde_json::from_str(
            r#"{
                "materials": {
                    "AI_Stone": {
                        "base_color": [0.3, 0.4, 0.5, 1.0]
                    }
                }
            }"#,
        )
        .expect("deserialize registry");

        assert_eq!(
            registry.resolve(Some("ai_stone")),
            MaterialProperties::new([0.3, 0.4, 0.5, 1.0]),
        );
    }
}
