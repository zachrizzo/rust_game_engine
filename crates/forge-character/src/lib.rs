//! `forge-character` — AI-first declarative voxel character builder.
//!
//! Build and verify headless (no GPU needed) character definitions, spawn them
//! into a [`forge_ecs::World`], and obtain structured [`forge_observe::VisualManifest`]s
//! for AI verification and ASCII preview.
//!
//! # Quick start
//! ```rust,ignore
//! use forge_character::{CharacterDef, character_manifest, ascii_silhouette, View};
//! use forge_character::skeleton::Skeleton;
//!
//! let def = CharacterDef { label: "Hero".into(), skeleton: Skeleton::humanoid(), ... };
//! let manifest = character_manifest(&def);
//! println!("{}", ascii_silhouette(&manifest, View::Front, 20, 28));
//! let png = render_manifest_preview_png(&manifest, View::Front, 512, 512, [238, 241, 245, 255])?;
//! ```

pub mod ascii;
pub mod def;
pub mod manifest;
pub mod preview;
pub mod skeleton;
pub mod spawn;

// ── Public re-exports ─────────────────────────────────────────────────────────

pub use ascii::{ascii_silhouette, View};
pub use def::{CharacterDef, PartDef, PartRuleDef, SpecDef, Symmetry};
pub use manifest::{character_manifest, manifest_from_world};
pub use preview::{
    render_manifest_preview_png, render_manifest_preview_rgba, save_manifest_preview_png,
};
pub use skeleton::{Anchor, Skeleton};
pub use spawn::{build_character, character_part_sync_system, CharacterPart};

// ── CharacterPlugin ───────────────────────────────────────────────────────────

/// Plugin entry point for `forge-character`.
///
/// Call [`CharacterPlugin::build`] to reserve the plugin's slot in the world,
/// and [`CharacterPlugin::register_observers`] to expose `CharacterPart` to the
/// observe pipeline.
///
/// System scheduling is provided separately by
/// [`add_forge_character_systems`] so that games can wire it without
/// pulling `forge-app` into this crate.
pub struct CharacterPlugin;

impl CharacterPlugin {
    /// Reserved — currently a no-op; kept for forward compatibility.
    pub fn build(&self, _world: &mut forge_ecs::World) {}

    /// Registers `CharacterPart` as an observable component named `"CharacterPart"`.
    ///
    /// Call this after inserting an [`forge_observe::ObserveRegistry`] resource
    /// into the world (e.g. after `ForgeObservePlugin::build`).
    pub fn register_observers(&self, reg: &mut forge_observe::ObserveRegistry) {
        reg.register::<CharacterPart>("CharacterPart");
    }
}

// ── add_forge_character_systems ───────────────────────────────────────────────

/// Schedules `character_part_sync_system` in the `POST_UPDATE` stage.
///
/// Call once during app setup, after the schedule is created.
pub fn add_forge_character_systems(schedule: &mut forge_ecs::Schedule) {
    schedule.add_system_to_stage(
        forge_ecs::stage_label::POST_UPDATE,
        character_part_sync_system,
    );
}

// ── apply_faction_palette ─────────────────────────────────────────────────────

/// Recolour and/or retarget materials on a `CharacterDef` based on a faction palette.
///
/// - `trim`: the faction accent colour applied to all parts (replaces `color` on
///   every part whose `material` matches any key in `material_overrides`).
/// - `material_overrides`: list of `(old_material, new_material)` pairs; any part
///   whose current `material` matches `old_material` is updated to `new_material`
///   and tinted with `trim`.
pub fn apply_faction_palette(
    def: &mut CharacterDef,
    trim: [f32; 4],
    material_overrides: &[(&str, &str)],
) {
    for part in &mut def.parts {
        for (from, to) in material_overrides {
            if part.material == *from {
                part.material = (*to).to_string();
                part.color = trim;
            }
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use def::{PartDef, PartRuleDef, SpecDef};
    use skeleton::Skeleton;

    fn legionary_def() -> CharacterDef {
        CharacterDef {
            label: "Legionary".into(),
            skeleton: Skeleton::humanoid(),
            scale: 1.0,
            parts: vec![
                PartDef {
                    role: "head".into(),
                    anchor: "head".into(),
                    local_offset: [0.0, 0.0, 0.0],
                    size: [0.25, 0.25, 0.25],
                    material: "vk_skin".into(),
                    color: [0.9, 0.7, 0.6, 1.0],
                    symmetry: Symmetry::None,
                    layer: 0,
                },
                PartDef {
                    role: "helmet".into(),
                    anchor: "head".into(),
                    local_offset: [0.0, 0.15, 0.0],
                    size: [0.28, 0.18, 0.28],
                    material: "bronze".into(),
                    color: [0.8, 0.5, 0.1, 1.0],
                    symmetry: Symmetry::None,
                    layer: 1,
                },
                PartDef {
                    role: "torso".into(),
                    anchor: "torso".into(),
                    local_offset: [0.0, 0.0, 0.0],
                    size: [0.5, 0.55, 0.3],
                    material: "lorica".into(),
                    color: [0.6, 0.5, 0.3, 1.0],
                    symmetry: Symmetry::None,
                    layer: 0,
                },
                PartDef {
                    role: "shield".into(),
                    anchor: "l_shoulder".into(),
                    local_offset: [-0.1, -0.1, 0.25],
                    size: [0.12, 0.7, 0.06],
                    material: "scutum".into(),
                    color: [0.7, 0.1, 0.1, 1.0],
                    symmetry: Symmetry::None,
                    layer: 2,
                },
            ],
            expected_spec: Some(SpecDef {
                label: "LegionarySpec".into(),
                required: vec![
                    PartRuleDef {
                        role: "helmet".into(),
                        min_count: 1,
                        material_contains: Some("bronze".into()),
                        above_y: Some(1.3),
                    },
                    PartRuleDef {
                        role: "shield".into(),
                        min_count: 1,
                        material_contains: None,
                        above_y: None,
                    },
                ],
            }),
        }
    }

    #[test]
    fn spec_passes_full_legionary() {
        let def = legionary_def();
        let manifest = character_manifest(&def);
        let spec = def.expected_spec.as_ref().unwrap().to_spec();
        let report = spec.check(&manifest);
        assert!(
            report.matched,
            "full legionary must pass the spec; missing: {:?}",
            report.missing
        );
    }

    #[test]
    fn spec_fails_when_shield_removed() {
        let mut def = legionary_def();
        def.parts.retain(|p| p.role != "shield");
        let manifest = character_manifest(&def);
        let spec = def.expected_spec.as_ref().unwrap().to_spec();
        let report = spec.check(&manifest);
        assert!(!report.matched, "should fail without shield");
        assert!(
            report.missing.iter().any(|m| m.contains("shield")),
            "missing list must mention shield; got {:?}",
            report.missing
        );
    }

    #[test]
    fn apply_faction_palette_retargets_material() {
        let mut def = legionary_def();
        apply_faction_palette(
            &mut def,
            [0.0, 0.3, 0.9, 1.0],
            &[("scutum", "painted_scutum")],
        );
        let shield = def.parts.iter().find(|p| p.role == "shield").unwrap();
        assert_eq!(shield.material, "painted_scutum");
        assert_eq!(shield.color, [0.0, 0.3, 0.9, 1.0]);
    }
}
