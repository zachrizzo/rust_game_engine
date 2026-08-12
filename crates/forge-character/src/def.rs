//! Character definition types — fully serializable declarative descriptions.

use serde::{Deserialize, Serialize};

use crate::skeleton::Skeleton;

// ── PartDef ───────────────────────────────────────────────────────────────────

/// Describes a single visual box-part of a character.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartDef {
    /// Semantic role (e.g. "torso", "helmet", "shield").
    pub role: String,
    /// Name of the skeleton anchor this part attaches to.
    pub anchor: String,
    /// Offset in local space relative to the anchor (unscaled).
    pub local_offset: [f32; 3],
    /// Size of the box (width, height, depth) in unscaled units.
    pub size: [f32; 3],
    /// Material identifier.
    pub material: String,
    /// Base colour [R, G, B, A] in linear 0–1 space.
    pub color: [f32; 4],
    /// Mirror symmetry mode.
    pub symmetry: Symmetry,
    /// Draw order hint (higher = drawn later / on top).
    pub layer: i32,
}

// ── Symmetry ──────────────────────────────────────────────────────────────────

/// Mirror symmetry for a part.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Symmetry {
    /// No mirroring — the part appears once.
    None,
    /// Mirror across the X axis — the part appears twice (+x and −x).
    MirrorX,
}

// ── SpecDef / PartRuleDef ─────────────────────────────────────────────────────

/// Serializable counterpart of `forge_observe::PartRule`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartRuleDef {
    pub role: String,
    pub min_count: u32,
    pub material_contains: Option<String>,
    pub above_y: Option<f32>,
}

/// Serializable counterpart of `forge_observe::VisualSpec`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpecDef {
    pub label: String,
    pub required: Vec<PartRuleDef>,
}

impl SpecDef {
    /// Convert to a live `VisualSpec` for checking.
    pub fn to_spec(&self) -> forge_observe::VisualSpec {
        forge_observe::VisualSpec {
            label: self.label.clone(),
            required: self
                .required
                .iter()
                .map(|r| forge_observe::PartRule {
                    role: r.role.clone(),
                    min_count: r.min_count,
                    material_contains: r.material_contains.clone(),
                    above_y: r.above_y,
                })
                .collect(),
        }
    }
}

// ── CharacterDef ──────────────────────────────────────────────────────────────

/// A complete, declarative description of a character's appearance.
///
/// Construct one in code (or deserialize from RON/JSON), then call
/// [`crate::spawn::build_character`] to instantiate it in a [`forge_ecs::World`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterDef {
    /// Human-readable label (used in manifests and spec reports).
    pub label: String,
    /// Skeleton defining the named attachment anchors.
    pub skeleton: Skeleton,
    /// Visual parts that make up this character.
    pub parts: Vec<PartDef>,
    /// Uniform scale applied to all offsets and sizes.
    pub scale: f32,
    /// Optional declarative spec that `VisualSpec::check` should pass.
    pub expected_spec: Option<SpecDef>,
}

impl CharacterDef {
    /// Resolve a part's placement: `offset = (anchor + local_offset) * scale`,
    /// `size = part.size * scale`, plus the mirrored offset when
    /// `Symmetry::MirrorX`.
    ///
    /// Single source of truth shared by spawning (`build_character`) and
    /// manifest building (`character_manifest`) — the manifest exists to
    /// verify what was spawned, so the two must never compute placement
    /// independently.
    pub fn resolve_part(&self, part: &PartDef) -> (glam::Vec3, glam::Vec3, Option<glam::Vec3>) {
        let anchor = self
            .skeleton
            .anchor_offset(&part.anchor)
            .unwrap_or(glam::Vec3::ZERO);
        let offset = (anchor + glam::Vec3::from(part.local_offset)) * self.scale;
        let size = glam::Vec3::from(part.size) * self.scale;
        let mirrored = (part.symmetry == Symmetry::MirrorX)
            .then(|| glam::Vec3::new(-offset.x, offset.y, offset.z));
        (offset, size, mirrored)
    }
}
