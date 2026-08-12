//! Roman-legionary `CharacterDef` helpers for Forge Voxel Knight.
//!
//! All definitions use the materials declared in `voxel_knight.game.json`:
//! `vk_skin, vk_bronze, vk_red_crest, vk_tunic_cream, vk_leather, vk_gladius,
//!  vk_shield, vk_gold, vk_player, vk_enemy, vk_wood, vk_roman_wall, vk_roman_roof`.

use forge_character::{
    CharacterDef, PartDef, PartRuleDef, SpecDef, Symmetry, apply_faction_palette,
    skeleton::Skeleton,
};

use super::PLAYER_FACTION;
use super::military::{BuildingKind, UnitTier};

// ── shared helpers ──────────────────────────────────────────────────────────────

/// Terse `PartDef` builder shared by the unit defs.
#[allow(clippy::too_many_arguments)]
fn p(
    role: &str,
    anchor: &str,
    off: [f32; 3],
    size: [f32; 3],
    mat: &str,
    col: [f32; 4],
    sym: Symmetry,
    layer: i32,
) -> PartDef {
    PartDef {
        role: role.into(),
        anchor: anchor.into(),
        local_offset: off,
        size,
        material: mat.into(),
        color: col,
        symmetry: sym,
        layer,
    }
}

// Shared colors (only used for ASCII/manifest; the renderer resolves materials).
const SKIN: [f32; 4] = [0.86, 0.66, 0.52, 1.0];
const BRONZE: [f32; 4] = [0.80, 0.52, 0.12, 1.0];
const CREAM: [f32; 4] = [0.95, 0.90, 0.75, 1.0];
const LEATHER: [f32; 4] = [0.55, 0.38, 0.22, 1.0];
const STEELY: [f32; 4] = [0.80, 0.80, 0.90, 1.0];
const REDC: [f32; 4] = [0.92, 0.10, 0.10, 1.0];
const GOLD: [f32; 4] = [0.90, 0.76, 0.20, 1.0];
const SHIELDC: [f32; 4] = [0.70, 0.10, 0.10, 1.0];
const EYEC: [f32; 4] = [0.10, 0.10, 0.12, 1.0];

/// Forward is −Z, so the face sits on the −Z side of the head.
const FACE_Z: f32 = -0.13;

/// Two dark eye cubes (MirrorX) + a neck — shared "face" detail. `head_w` is the
/// head width so the eyes are spaced sensibly.
fn face_parts(head_w: f32) -> Vec<PartDef> {
    let ex = head_w * 0.24;
    vec![
        p(
            "eye",
            "head",
            [-ex, 0.02, FACE_Z],
            [0.05, 0.05, 0.04],
            "vk_eye",
            EYEC,
            Symmetry::MirrorX,
            5,
        ),
        p(
            "neck",
            "head",
            [0.0, -0.16, 0.0],
            [0.13, 0.10, 0.13],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
    ]
}

// ── Legionary ─────────────────────────────────────────────────────────────────

/// Full Roman legionary definition (~12 parts).
///
/// Materials used: vk_skin, vk_bronze, vk_red_crest, vk_tunic_cream, vk_leather,
/// vk_gladius, vk_shield, vk_gold, vk_player (trim, swapped per faction).
pub fn legionary_def() -> CharacterDef {
    let trim: [f32; 4] = [0.25, 0.55, 0.85, 1.0];
    let mut parts = vec![
        p(
            "head",
            "head",
            [0.0, 0.0, 0.0],
            [0.25, 0.25, 0.25],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
        // Bronze galea + cheek-guards + tall red crest.
        p(
            "helmet",
            "head",
            [0.0, 0.16, 0.0],
            [0.30, 0.20, 0.30],
            "vk_bronze",
            BRONZE,
            Symmetry::None,
            1,
        ),
        p(
            "cheek",
            "head",
            [-0.135, -0.03, -0.04],
            [0.05, 0.15, 0.16],
            "vk_bronze",
            BRONZE,
            Symmetry::MirrorX,
            2,
        ),
        p(
            "crest",
            "head",
            [0.0, 0.36, 0.0],
            [0.06, 0.18, 0.30],
            "vk_red_crest",
            REDC,
            Symmetry::None,
            3,
        ),
        // Torso: faction-trim lorica + bronze shoulder strips + leather belt.
        p(
            "torso",
            "torso",
            [0.0, 0.0, 0.0],
            [0.50, 0.55, 0.30],
            "vk_player",
            trim,
            Symmetry::None,
            0,
        ),
        p(
            "pauldron",
            "torso",
            [0.0, 0.27, 0.0],
            [0.60, 0.10, 0.34],
            "vk_bronze",
            BRONZE,
            Symmetry::None,
            1,
        ),
        p(
            "belt",
            "torso",
            [0.0, -0.26, 0.0],
            [0.52, 0.08, 0.32],
            "vk_leather",
            LEATHER,
            Symmetry::None,
            1,
        ),
        // Tunic skirt (pteruges).
        p(
            "tunic",
            "pelvis",
            [0.0, 0.0, 0.0],
            [0.40, 0.32, 0.28],
            "vk_tunic_cream",
            CREAM,
            Symmetry::None,
            0,
        ),
        // Arms: cream sleeve + skin forearm (MirrorX → both).
        p(
            "arm",
            "l_shoulder",
            [0.0, -0.12, 0.0],
            [0.17, 0.30, 0.17],
            "vk_tunic_cream",
            CREAM,
            Symmetry::MirrorX,
            0,
        ),
        p(
            "forearm",
            "l_shoulder",
            [0.0, -0.36, 0.0],
            [0.15, 0.20, 0.15],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        // Legs + sandals (MirrorX → both).
        p(
            "leg",
            "l_foot",
            [0.0, 0.22, 0.0],
            [0.19, 0.46, 0.19],
            "vk_leather",
            LEATHER,
            Symmetry::MirrorX,
            0,
        ),
        p(
            "sandal",
            "l_foot",
            [0.0, 0.04, 0.02],
            [0.20, 0.10, 0.24],
            "vk_leather",
            LEATHER,
            Symmetry::MirrorX,
            1,
        ),
        // Scutum + gold boss (left), gladius (right).
        p(
            "shield",
            "l_shoulder",
            [-0.20, -0.05, 0.30],
            [0.10, 0.72, 0.06],
            "vk_shield",
            SHIELDC,
            Symmetry::None,
            3,
        ),
        p(
            "shield_boss",
            "l_shoulder",
            [-0.20, -0.05, 0.33],
            [0.08, 0.10, 0.04],
            "vk_gold",
            GOLD,
            Symmetry::None,
            4,
        ),
        p(
            "gladius",
            "r_hand",
            [0.10, -0.10, 0.05],
            [0.04, 0.55, 0.04],
            "vk_gladius",
            STEELY,
            Symmetry::None,
            3,
        ),
    ];
    parts.extend(face_parts(0.25));
    CharacterDef {
        label: "Roman Legionary".into(),
        skeleton: Skeleton::humanoid(),
        scale: 1.0,
        parts,
        expected_spec: Some(SpecDef {
            label: "LegionarySpec".into(),
            required: vec![
                PartRuleDef {
                    role: "helmet".into(),
                    min_count: 1,
                    material_contains: Some("vk_bronze".into()),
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

// ── Knight (heavy legionary) ──────────────────────────────────────────────────

/// Heavy knight definition: larger torso/sword, no crest.
pub fn knight_def() -> CharacterDef {
    let trim: [f32; 4] = [0.25, 0.55, 0.85, 1.0];
    let mut parts = vec![
        p(
            "head",
            "head",
            [0.0, 0.0, 0.0],
            [0.28, 0.28, 0.28],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
        // Heavy bronze helm with cheek-guards + brow ridge (no crest).
        p(
            "helmet",
            "head",
            [0.0, 0.18, 0.0],
            [0.34, 0.24, 0.34],
            "vk_bronze",
            BRONZE,
            Symmetry::None,
            1,
        ),
        p(
            "cheek",
            "head",
            [-0.15, -0.04, -0.05],
            [0.06, 0.18, 0.18],
            "vk_bronze",
            BRONZE,
            Symmetry::MirrorX,
            2,
        ),
        p(
            "brow",
            "head",
            [0.0, 0.06, -0.15],
            [0.30, 0.06, 0.05],
            "vk_bronze",
            BRONZE,
            Symmetry::None,
            3,
        ),
        // Heavy trim cuirass + bronze pauldrons + belt.
        p(
            "torso",
            "torso",
            [0.0, 0.0, 0.0],
            [0.60, 0.65, 0.35],
            "vk_player",
            trim,
            Symmetry::None,
            0,
        ),
        p(
            "pauldron",
            "torso",
            [0.0, 0.32, 0.0],
            [0.72, 0.12, 0.40],
            "vk_bronze",
            BRONZE,
            Symmetry::None,
            1,
        ),
        p(
            "belt",
            "torso",
            [0.0, -0.30, 0.0],
            [0.62, 0.10, 0.37],
            "vk_leather",
            LEATHER,
            Symmetry::None,
            1,
        ),
        p(
            "tunic",
            "pelvis",
            [0.0, 0.0, 0.0],
            [0.46, 0.30, 0.32],
            "vk_tunic_cream",
            CREAM,
            Symmetry::None,
            0,
        ),
        // Bronze arms + skin forearms.
        p(
            "arm",
            "l_shoulder",
            [0.0, -0.12, 0.0],
            [0.22, 0.34, 0.22],
            "vk_bronze",
            BRONZE,
            Symmetry::MirrorX,
            0,
        ),
        p(
            "forearm",
            "l_shoulder",
            [0.0, -0.38, 0.0],
            [0.18, 0.22, 0.18],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        // Legs + sandals.
        p(
            "leg",
            "l_foot",
            [0.0, 0.24, 0.0],
            [0.23, 0.50, 0.23],
            "vk_leather",
            LEATHER,
            Symmetry::MirrorX,
            0,
        ),
        p(
            "sandal",
            "l_foot",
            [0.0, 0.05, 0.02],
            [0.24, 0.12, 0.28],
            "vk_leather",
            LEATHER,
            Symmetry::MirrorX,
            1,
        ),
        // Big sword + tall shield + gold boss.
        p(
            "gladius",
            "r_hand",
            [0.12, -0.10, 0.05],
            [0.06, 0.75, 0.06],
            "vk_gladius",
            STEELY,
            Symmetry::None,
            3,
        ),
        p(
            "shield",
            "l_shoulder",
            [-0.22, -0.05, 0.32],
            [0.10, 0.80, 0.06],
            "vk_shield",
            SHIELDC,
            Symmetry::None,
            3,
        ),
        p(
            "shield_boss",
            "l_shoulder",
            [-0.22, -0.05, 0.36],
            [0.10, 0.12, 0.04],
            "vk_gold",
            GOLD,
            Symmetry::None,
            4,
        ),
    ];
    parts.extend(face_parts(0.28));
    CharacterDef {
        label: "Roman Knight".into(),
        skeleton: Skeleton::humanoid(),
        scale: 1.0,
        parts,
        expected_spec: None,
    }
}

// ── Archer ────────────────────────────────────────────────────────────────────

/// Archer: light tunic, bow at hand, leather quiver — no shield or crest.
///
/// Attack is ranged (long Attack.range in military.rs) — no projectile mesh
/// needed; ranged = long Attack.range handled by rts_combat_system's range check.
pub fn archer_def() -> CharacterDef {
    let trim: [f32; 4] = [0.25, 0.55, 0.85, 1.0];
    let mut parts = vec![
        p(
            "head",
            "head",
            [0.0, 0.0, 0.0],
            [0.24, 0.24, 0.24],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
        // Light leather cap (no bronze, no crest) + hair fringe.
        p(
            "helmet",
            "head",
            [0.0, 0.14, 0.0],
            [0.26, 0.16, 0.26],
            "vk_leather",
            LEATHER,
            Symmetry::None,
            1,
        ),
        p(
            "hair",
            "head",
            [0.0, 0.03, 0.12],
            [0.22, 0.14, 0.06],
            "vk_hair",
            [0.30, 0.18, 0.08, 1.0],
            Symmetry::None,
            1,
        ),
        // Trim tunic torso + belt + cream skirt.
        p(
            "torso",
            "torso",
            [0.0, 0.0, 0.0],
            [0.44, 0.50, 0.26],
            "vk_player",
            trim,
            Symmetry::None,
            0,
        ),
        p(
            "belt",
            "torso",
            [0.0, -0.24, 0.0],
            [0.46, 0.08, 0.28],
            "vk_leather",
            LEATHER,
            Symmetry::None,
            1,
        ),
        p(
            "tunic",
            "pelvis",
            [0.0, 0.0, 0.0],
            [0.38, 0.30, 0.26],
            "vk_tunic_cream",
            CREAM,
            Symmetry::None,
            0,
        ),
        // Cream sleeves + skin forearms.
        p(
            "arm",
            "l_shoulder",
            [0.0, -0.12, 0.0],
            [0.15, 0.28, 0.15],
            "vk_tunic_cream",
            CREAM,
            Symmetry::MirrorX,
            0,
        ),
        p(
            "forearm",
            "l_shoulder",
            [0.0, -0.34, 0.0],
            [0.13, 0.20, 0.13],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        // Legs + sandals.
        p(
            "leg",
            "l_foot",
            [0.0, 0.20, 0.0],
            [0.17, 0.46, 0.17],
            "vk_leather",
            LEATHER,
            Symmetry::MirrorX,
            0,
        ),
        p(
            "sandal",
            "l_foot",
            [0.0, 0.04, 0.02],
            [0.18, 0.10, 0.22],
            "vk_leather",
            LEATHER,
            Symmetry::MirrorX,
            1,
        ),
        // Bow (l_hand) + nocked arrow.
        p(
            "bow",
            "l_hand",
            [0.0, 0.0, 0.10],
            [0.04, 0.66, 0.04],
            "vk_wood",
            [0.55, 0.38, 0.22, 1.0],
            Symmetry::None,
            3,
        ),
        p(
            "arrow",
            "l_hand",
            [0.06, 0.0, 0.10],
            [0.40, 0.03, 0.03],
            "vk_wood",
            [0.55, 0.38, 0.22, 1.0],
            Symmetry::None,
            4,
        ),
        // Leather quiver + arrow fletchings poking out.
        p(
            "quiver",
            "torso",
            [0.0, 0.10, 0.22],
            [0.12, 0.42, 0.12],
            "vk_leather",
            LEATHER,
            Symmetry::None,
            2,
        ),
        p(
            "fletch",
            "torso",
            [0.0, 0.34, 0.22],
            [0.12, 0.12, 0.12],
            "vk_red_crest",
            REDC,
            Symmetry::None,
            3,
        ),
    ];
    parts.extend(face_parts(0.24));
    CharacterDef {
        label: "Roman Archer".into(),
        skeleton: Skeleton::humanoid(),
        scale: 1.0,
        parts,
        expected_spec: None,
    }
}

// ── Cavalry ───────────────────────────────────────────────────────────────────

/// Cavalry: larger legionary with sideways plume, bigger torso — ≤16 parts.
pub fn cavalry_def() -> CharacterDef {
    let trim: [f32; 4] = [0.25, 0.55, 0.85, 1.0];
    let mut parts = vec![
        p(
            "head",
            "head",
            [0.0, 0.0, 0.0],
            [0.26, 0.26, 0.26],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
        p(
            "helmet",
            "head",
            [0.0, 0.18, 0.0],
            [0.32, 0.22, 0.32],
            "vk_bronze",
            BRONZE,
            Symmetry::None,
            1,
        ),
        p(
            "cheek",
            "head",
            [-0.14, -0.03, -0.05],
            [0.05, 0.16, 0.17],
            "vk_bronze",
            BRONZE,
            Symmetry::MirrorX,
            2,
        ),
        // Sideways officer's plume (wide, low).
        p(
            "crest",
            "head",
            [0.0, 0.35, 0.0],
            [0.30, 0.08, 0.22],
            "vk_red_crest",
            REDC,
            Symmetry::None,
            3,
        ),
        // Larger trim cuirass + bronze pauldron + belt.
        p(
            "torso",
            "torso",
            [0.0, 0.0, 0.0],
            [0.58, 0.62, 0.34],
            "vk_player",
            trim,
            Symmetry::None,
            0,
        ),
        p(
            "pauldron",
            "torso",
            [0.0, 0.30, 0.0],
            [0.68, 0.12, 0.38],
            "vk_bronze",
            BRONZE,
            Symmetry::None,
            1,
        ),
        p(
            "belt",
            "torso",
            [0.0, -0.28, 0.0],
            [0.60, 0.10, 0.36],
            "vk_leather",
            LEATHER,
            Symmetry::None,
            1,
        ),
        p(
            "tunic",
            "pelvis",
            [0.0, 0.0, 0.0],
            [0.44, 0.30, 0.30],
            "vk_tunic_cream",
            CREAM,
            Symmetry::None,
            0,
        ),
        // Bronze arms + skin forearms.
        p(
            "arm",
            "l_shoulder",
            [0.0, -0.12, 0.0],
            [0.20, 0.32, 0.20],
            "vk_bronze",
            BRONZE,
            Symmetry::MirrorX,
            0,
        ),
        p(
            "forearm",
            "l_shoulder",
            [0.0, -0.36, 0.0],
            [0.16, 0.22, 0.16],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        // Long legs (riding) + sandals.
        p(
            "leg",
            "l_foot",
            [0.0, 0.24, 0.0],
            [0.22, 0.56, 0.22],
            "vk_leather",
            LEATHER,
            Symmetry::MirrorX,
            0,
        ),
        p(
            "sandal",
            "l_foot",
            [0.0, 0.05, 0.02],
            [0.23, 0.12, 0.26],
            "vk_leather",
            LEATHER,
            Symmetry::MirrorX,
            1,
        ),
        // Shield + gold boss + gladius.
        p(
            "shield",
            "l_shoulder",
            [-0.22, -0.05, 0.32],
            [0.10, 0.72, 0.06],
            "vk_shield",
            SHIELDC,
            Symmetry::None,
            3,
        ),
        p(
            "shield_boss",
            "l_shoulder",
            [-0.22, -0.05, 0.36],
            [0.09, 0.10, 0.04],
            "vk_gold",
            GOLD,
            Symmetry::None,
            4,
        ),
        p(
            "gladius",
            "r_hand",
            [0.12, -0.10, 0.05],
            [0.04, 0.65, 0.04],
            "vk_gladius",
            STEELY,
            Symmetry::None,
            3,
        ),
    ];
    parts.extend(face_parts(0.26));
    CharacterDef {
        label: "Roman Cavalry".into(),
        skeleton: Skeleton::humanoid(),
        scale: 1.1,
        parts,
        expected_spec: None,
    }
}

// ── Worker ────────────────────────────────────────────────────────────────────

/// Roman laborer: tunic, leather apron, sun hat, and a pickaxe. Faction sash
/// tints player (blue) vs rival (red). ~16 parts after MirrorX.
pub fn worker_def(faction: u16) -> CharacterDef {
    let trim_mat = if faction == PLAYER_FACTION {
        "vk_player"
    } else {
        "vk_enemy"
    };
    let trim_col: [f32; 4] = if faction == PLAYER_FACTION {
        [0.25, 0.55, 0.85, 1.0]
    } else {
        [0.80, 0.22, 0.18, 1.0]
    };
    let p = |role: &str,
             anchor: &str,
             off: [f32; 3],
             size: [f32; 3],
             mat: &str,
             col: [f32; 4],
             sym: Symmetry,
             layer: i32| PartDef {
        role: role.into(),
        anchor: anchor.into(),
        local_offset: off,
        size,
        material: mat.into(),
        color: col,
        symmetry: sym,
        layer,
    };
    let skin = [0.86, 0.66, 0.52, 1.0];
    let cream = [0.95, 0.90, 0.75, 1.0];
    let leather = [0.55, 0.38, 0.22, 1.0];
    let wood = [0.42, 0.26, 0.12, 1.0];
    CharacterDef {
        label: "Roman Worker".into(),
        skeleton: Skeleton::humanoid(),
        scale: 0.95,
        parts: vec![
            p(
                "head",
                "head",
                [0.0, 0.0, 0.0],
                [0.25, 0.25, 0.25],
                "vk_skin",
                skin,
                Symmetry::None,
                0,
            ),
            // Wide straw/leather sun hat.
            p(
                "hat",
                "head",
                [0.0, 0.15, 0.0],
                [0.40, 0.07, 0.40],
                "vk_leather",
                leather,
                Symmetry::None,
                2,
            ),
            p(
                "hat_top",
                "head",
                [0.0, 0.20, 0.0],
                [0.20, 0.10, 0.20],
                "vk_leather",
                leather,
                Symmetry::None,
                2,
            ),
            p(
                "eye",
                "head",
                [-0.065, 0.02, -0.13],
                [0.05, 0.05, 0.04],
                "vk_eye",
                [0.1, 0.1, 0.12, 1.0],
                Symmetry::MirrorX,
                5,
            ),
            p(
                "neck",
                "head",
                [0.0, -0.15, 0.0],
                [0.13, 0.10, 0.13],
                "vk_skin",
                skin,
                Symmetry::None,
                0,
            ),
            // Tunic torso + leather apron + faction sash.
            p(
                "torso",
                "torso",
                [0.0, 0.0, 0.0],
                [0.44, 0.52, 0.26],
                "vk_tunic_cream",
                cream,
                Symmetry::None,
                0,
            ),
            p(
                "apron",
                "torso",
                [0.0, -0.06, -0.12],
                [0.40, 0.42, 0.06],
                "vk_leather",
                leather,
                Symmetry::None,
                1,
            ),
            p(
                "sash",
                "torso",
                [0.0, 0.06, 0.0],
                [0.47, 0.10, 0.29],
                trim_mat,
                trim_col,
                Symmetry::None,
                2,
            ),
            p(
                "skirt",
                "pelvis",
                [0.0, 0.0, 0.0],
                [0.40, 0.28, 0.26],
                "vk_tunic_cream",
                cream,
                Symmetry::None,
                0,
            ),
            // Arms (skin).
            p(
                "arm",
                "l_shoulder",
                [0.0, -0.14, 0.0],
                [0.15, 0.44, 0.15],
                "vk_skin",
                skin,
                Symmetry::MirrorX,
                0,
            ),
            // Legs + sandals.
            p(
                "leg",
                "l_foot",
                [0.0, 0.22, 0.0],
                [0.17, 0.46, 0.17],
                "vk_skin",
                skin,
                Symmetry::MirrorX,
                0,
            ),
            p(
                "sandal",
                "l_foot",
                [0.0, 0.04, 0.02],
                [0.18, 0.10, 0.22],
                "vk_leather",
                leather,
                Symmetry::MirrorX,
                1,
            ),
            // Pickaxe: wood haft + iron head.
            p(
                "tool",
                "r_hand",
                [0.10, 0.0, 0.0],
                [0.05, 0.66, 0.05],
                "vk_wood",
                wood,
                Symmetry::None,
                3,
            ),
            p(
                "tool_head",
                "r_hand",
                [0.10, 0.30, 0.0],
                [0.05, 0.08, 0.34],
                "vk_iron_ore",
                [0.4, 0.45, 0.5, 1.0],
                Symmetry::None,
                4,
            ),
        ],
        expected_spec: Some(SpecDef {
            label: "WorkerSpec".into(),
            required: vec![PartRuleDef {
                role: "tool".into(),
                min_count: 1,
                material_contains: Some("vk_wood".into()),
                above_y: None,
            }],
        }),
    }
}

// ── Building defs ─────────────────────────────────────────────────────────────

/// Roman Town Center building definition.
///
/// Parts (11 total, ≤ 12 limit):
///   body      – cream `vk_roman_wall` base block  (2.0 × 1.2 × 2.0)
///   roof_lo   – red `vk_roman_roof` lower roof slab (2.2 × 0.22 × 2.2) at +1.35
///   roof_hi   – red `vk_roman_roof` upper pyramid hint (1.5 × 0.28 × 1.5) at +1.65
///   col_fl    – front-left column  (cream, 0.18 × 1.2 × 0.18) at (-0.80, +0.60, +0.90)  MirrorX → 4 columns
///   col_bl    – back-left column   (cream, 0.18 × 1.2 × 0.18) at (-0.80, +0.60, -0.90)  MirrorX
///   banner    – faction trim pennant (0.20 × 0.55 × 0.20) at top
pub fn town_center_def(faction: u16) -> CharacterDef {
    let trim_mat = if faction == PLAYER_FACTION {
        "vk_player"
    } else {
        "vk_enemy"
    };
    let trim_col: [f32; 4] = if faction == PLAYER_FACTION {
        [0.25, 0.55, 0.85, 1.0]
    } else {
        [0.80, 0.22, 0.18, 1.0]
    };
    CharacterDef {
        label: "Roman Town Center".into(),
        skeleton: building_skeleton(),
        scale: 1.0,
        parts: vec![
            // Main body
            PartDef {
                role: "body".into(),
                anchor: "base".into(),
                local_offset: [0.0, 0.60, 0.0],
                size: [2.0, 1.2, 2.0],
                material: "vk_roman_wall".into(),
                color: [0.96, 0.93, 0.82, 1.0],
                symmetry: Symmetry::None,
                layer: 0,
            },
            // Lower roof slab
            PartDef {
                role: "roof_lo".into(),
                anchor: "base".into(),
                local_offset: [0.0, 1.35, 0.0],
                size: [2.2, 0.22, 2.2],
                material: "vk_roman_roof".into(),
                color: [0.72, 0.18, 0.12, 1.0],
                symmetry: Symmetry::None,
                layer: 1,
            },
            // Upper pyramid hint
            PartDef {
                role: "roof_hi".into(),
                anchor: "base".into(),
                local_offset: [0.0, 1.65, 0.0],
                size: [1.5, 0.28, 1.5],
                material: "vk_roman_roof".into(),
                color: [0.72, 0.18, 0.12, 1.0],
                symmetry: Symmetry::None,
                layer: 2,
            },
            // Front columns (MirrorX gives front-left and front-right)
            PartDef {
                role: "col_front".into(),
                anchor: "base".into(),
                local_offset: [-0.80, 0.60, 0.90],
                size: [0.18, 1.2, 0.18],
                material: "vk_roman_wall".into(),
                color: [0.96, 0.93, 0.82, 1.0],
                symmetry: Symmetry::MirrorX,
                layer: 3,
            },
            // Back columns (MirrorX gives back-left and back-right)
            PartDef {
                role: "col_back".into(),
                anchor: "base".into(),
                local_offset: [-0.80, 0.60, -0.90],
                size: [0.18, 1.2, 0.18],
                material: "vk_roman_wall".into(),
                color: [0.96, 0.93, 0.82, 1.0],
                symmetry: Symmetry::MirrorX,
                layer: 3,
            },
            // Faction banner on top
            PartDef {
                role: "banner".into(),
                anchor: "base".into(),
                local_offset: [0.0, 2.00, 0.0],
                size: [0.20, 0.55, 0.20],
                material: trim_mat.into(),
                color: trim_col,
                symmetry: Symmetry::None,
                layer: 4,
            },
        ],
        expected_spec: None,
    }
}

/// Roman Barracks building definition.
///
/// Parts (10 total):
///   body         – cream `vk_roman_wall` wide block (2.4 × 1.4 × 1.8)
///   roof_lo      – red `vk_roman_roof` wide slab (2.6 × 0.22 × 2.0)
///   roof_hi      – red `vk_roman_roof` upper taper (1.8 × 0.25 × 1.4)
///   col_front    – front corner columns ×2 via MirrorX
///   banner       – faction trim pennant on top
pub fn barracks_def(faction: u16) -> CharacterDef {
    let trim_mat = if faction == PLAYER_FACTION {
        "vk_player"
    } else {
        "vk_enemy"
    };
    let trim_col: [f32; 4] = if faction == PLAYER_FACTION {
        [0.25, 0.55, 0.85, 1.0]
    } else {
        [0.80, 0.22, 0.18, 1.0]
    };
    CharacterDef {
        label: "Roman Barracks".into(),
        skeleton: building_skeleton(),
        scale: 1.0,
        parts: vec![
            // Main body
            PartDef {
                role: "body".into(),
                anchor: "base".into(),
                local_offset: [0.0, 0.70, 0.0],
                size: [2.4, 1.4, 1.8],
                material: "vk_roman_wall".into(),
                color: [0.96, 0.93, 0.82, 1.0],
                symmetry: Symmetry::None,
                layer: 0,
            },
            // Lower roof slab
            PartDef {
                role: "roof_lo".into(),
                anchor: "base".into(),
                local_offset: [0.0, 1.45, 0.0],
                size: [2.6, 0.22, 2.0],
                material: "vk_roman_roof".into(),
                color: [0.72, 0.18, 0.12, 1.0],
                symmetry: Symmetry::None,
                layer: 1,
            },
            // Upper taper
            PartDef {
                role: "roof_hi".into(),
                anchor: "base".into(),
                local_offset: [0.0, 1.72, 0.0],
                size: [1.8, 0.25, 1.4],
                material: "vk_roman_roof".into(),
                color: [0.72, 0.18, 0.12, 1.0],
                symmetry: Symmetry::None,
                layer: 2,
            },
            // Front corner columns
            PartDef {
                role: "col_front".into(),
                anchor: "base".into(),
                local_offset: [-1.0, 0.70, 0.85],
                size: [0.18, 1.4, 0.18],
                material: "vk_roman_wall".into(),
                color: [0.96, 0.93, 0.82, 1.0],
                symmetry: Symmetry::MirrorX,
                layer: 3,
            },
            // Faction banner
            PartDef {
                role: "banner".into(),
                anchor: "base".into(),
                local_offset: [0.0, 2.10, 0.0],
                size: [0.18, 0.50, 0.18],
                material: trim_mat.into(),
                color: trim_col,
                symmetry: Symmetry::None,
                layer: 4,
            },
        ],
        expected_spec: None,
    }
}

/// Roman House building definition.
///
/// Parts (7 total):
///   body      – cream `vk_roman_wall` compact block (1.6 × 1.0 × 1.6)
///   roof_lo   – red `vk_roman_roof` slab (1.8 × 0.20 × 1.8)
///   roof_hi   – red `vk_roman_roof` taper (1.2 × 0.22 × 1.2)
///   col_front – 2 front columns via MirrorX
///   banner    – small faction pennant
pub fn house_def(faction: u16) -> CharacterDef {
    let trim_mat = if faction == PLAYER_FACTION {
        "vk_player"
    } else {
        "vk_enemy"
    };
    let trim_col: [f32; 4] = if faction == PLAYER_FACTION {
        [0.25, 0.55, 0.85, 1.0]
    } else {
        [0.80, 0.22, 0.18, 1.0]
    };
    CharacterDef {
        label: "Roman House".into(),
        skeleton: building_skeleton(),
        scale: 1.0,
        parts: vec![
            // Main body
            PartDef {
                role: "body".into(),
                anchor: "base".into(),
                local_offset: [0.0, 0.50, 0.0],
                size: [1.6, 1.0, 1.6],
                material: "vk_roman_wall".into(),
                color: [0.96, 0.93, 0.82, 1.0],
                symmetry: Symmetry::None,
                layer: 0,
            },
            // Roof slab
            PartDef {
                role: "roof_lo".into(),
                anchor: "base".into(),
                local_offset: [0.0, 1.05, 0.0],
                size: [1.8, 0.20, 1.8],
                material: "vk_roman_roof".into(),
                color: [0.72, 0.18, 0.12, 1.0],
                symmetry: Symmetry::None,
                layer: 1,
            },
            // Roof taper
            PartDef {
                role: "roof_hi".into(),
                anchor: "base".into(),
                local_offset: [0.0, 1.28, 0.0],
                size: [1.2, 0.22, 1.2],
                material: "vk_roman_roof".into(),
                color: [0.72, 0.18, 0.12, 1.0],
                symmetry: Symmetry::None,
                layer: 2,
            },
            // Front corner columns
            PartDef {
                role: "col_front".into(),
                anchor: "base".into(),
                local_offset: [-0.65, 0.50, 0.75],
                size: [0.18, 1.0, 0.18],
                material: "vk_roman_wall".into(),
                color: [0.96, 0.93, 0.82, 1.0],
                symmetry: Symmetry::MirrorX,
                layer: 3,
            },
            // Faction banner
            PartDef {
                role: "banner".into(),
                anchor: "base".into(),
                local_offset: [0.0, 1.60, 0.0],
                size: [0.15, 0.42, 0.15],
                material: trim_mat.into(),
                color: trim_col,
                symmetry: Symmetry::None,
                layer: 4,
            },
        ],
        expected_spec: None,
    }
}

/// Dispatch: return the Roman building `CharacterDef` for `kind` and `faction`.
pub fn def_for_building(kind: BuildingKind, faction: u16) -> CharacterDef {
    match kind {
        BuildingKind::TownCenter => town_center_def(faction),
        BuildingKind::Barracks => barracks_def(faction),
        BuildingKind::House => house_def(faction),
    }
}

/// Minimal flat skeleton for buildings: a single "base" anchor at world origin.
fn building_skeleton() -> Skeleton {
    Skeleton {
        anchors: vec![forge_character::Anchor {
            name: "base".into(),
            offset: [0.0, 0.0, 0.0],
        }],
    }
}

// ── Commander ─────────────────────────────────────────────────────────────────

/// Roman Commander definition — a full-body distinguished officer, clearly
/// superior to a legionary (~15 spawned parts after MirrorX expansion).
///
/// Distinguishing marks over a legionary:
/// - Tall horsehair crest in `vk_red_crest` (larger than legionary)
/// - `vk_gold` cuirass (muscle-sculpted breastplate) instead of plain bronze
/// - Faction-tinted pauldrons (`vk_player` → blue/gold for player)
/// - `vk_red_crest` cape draped behind the shoulders
/// - `vk_bronze` arm guards with `vk_skin` forearms
/// - `vk_gladius` sword + ornate `vk_gold`-boss shield
///
/// Parts (13 def entries → 15 spawned after MirrorX expansion):
///  head, helmet, crest, torso, tunic, arm×MirrorX, cape, leg×MirrorX,
///  sandal×MirrorX, shield, shield_boss, gladius
pub fn commander_def(faction: u16) -> CharacterDef {
    let trim_mat = if faction == PLAYER_FACTION {
        "vk_player"
    } else {
        "vk_enemy"
    };
    let trim_col: [f32; 4] = if faction == PLAYER_FACTION {
        [0.25, 0.55, 0.85, 1.0]
    } else {
        [0.80, 0.22, 0.18, 1.0]
    };
    CharacterDef {
        label: "Roman Commander".into(),
        skeleton: Skeleton::humanoid(),
        scale: 1.0,
        parts: vec![
            // Head / skin
            PartDef {
                role: "head".into(),
                anchor: "head".into(),
                local_offset: [0.0, 0.0, 0.0],
                size: [0.28, 0.28, 0.28],
                material: "vk_skin".into(),
                color: [0.9, 0.7, 0.6, 1.0],
                symmetry: Symmetry::None,
                layer: 0,
            },
            // Gold-trimmed helmet (larger than legionary)
            PartDef {
                role: "helmet".into(),
                anchor: "head".into(),
                local_offset: [0.0, 0.20, 0.0],
                size: [0.34, 0.22, 0.34],
                material: "vk_gold".into(),
                color: [0.90, 0.76, 0.20, 1.0],
                symmetry: Symmetry::None,
                layer: 1,
            },
            // Tall horsehair crest — distinctly taller than legionary
            PartDef {
                role: "crest".into(),
                anchor: "head".into(),
                local_offset: [0.0, 0.50, 0.0],
                size: [0.08, 0.26, 0.30],
                material: "vk_red_crest".into(),
                color: [0.92, 0.10, 0.10, 1.0],
                symmetry: Symmetry::None,
                layer: 2,
            },
            // Gold cuirass (muscle-sculpted breastplate)
            PartDef {
                role: "torso".into(),
                anchor: "torso".into(),
                local_offset: [0.0, 0.0, 0.0],
                size: [0.56, 0.60, 0.32],
                material: "vk_gold".into(),
                color: [0.90, 0.76, 0.20, 1.0],
                symmetry: Symmetry::None,
                layer: 0,
            },
            // Pauldrons / shoulder trim (faction-tinted)
            PartDef {
                role: "pauldron".into(),
                anchor: "torso".into(),
                local_offset: [0.0, 0.32, 0.0],
                size: [0.68, 0.12, 0.34],
                material: trim_mat.into(),
                color: trim_col,
                symmetry: Symmetry::None,
                layer: 1,
            },
            // Cream tunic skirt below cuirass
            PartDef {
                role: "tunic".into(),
                anchor: "pelvis".into(),
                local_offset: [0.0, 0.0, 0.0],
                size: [0.46, 0.34, 0.30],
                material: "vk_tunic_cream".into(),
                color: [0.95, 0.90, 0.75, 1.0],
                symmetry: Symmetry::None,
                layer: 0,
            },
            // Cape — draped behind the shoulders (Z negative = behind)
            PartDef {
                role: "cape".into(),
                anchor: "torso".into(),
                local_offset: [0.0, 0.15, -0.24],
                size: [0.56, 0.70, 0.06],
                material: "vk_red_crest".into(),
                color: [0.85, 0.08, 0.08, 1.0],
                symmetry: Symmetry::None,
                layer: 1,
            },
            // Bronze arm guards (MirrorX → left & right arms)
            PartDef {
                role: "arm".into(),
                anchor: "l_shoulder".into(),
                local_offset: [0.0, -0.15, 0.0],
                size: [0.20, 0.44, 0.20],
                material: "vk_bronze".into(),
                color: [0.80, 0.52, 0.12, 1.0],
                symmetry: Symmetry::MirrorX,
                layer: 0,
            },
            // Leather-strapped legs (MirrorX → both legs)
            PartDef {
                role: "leg".into(),
                anchor: "l_foot".into(),
                local_offset: [0.0, 0.22, 0.0],
                size: [0.22, 0.52, 0.22],
                material: "vk_tunic_cream".into(),
                color: [0.95, 0.90, 0.75, 1.0],
                symmetry: Symmetry::MirrorX,
                layer: 0,
            },
            // Leather sandals / greaves (MirrorX → both feet)
            PartDef {
                role: "sandal".into(),
                anchor: "l_foot".into(),
                local_offset: [0.0, 0.05, 0.0],
                size: [0.24, 0.12, 0.26],
                material: "vk_leather".into(),
                color: [0.55, 0.38, 0.22, 1.0],
                symmetry: Symmetry::MirrorX,
                layer: 1,
            },
            // Ornate scutum (shield) — held at left shoulder
            PartDef {
                role: "shield".into(),
                anchor: "l_shoulder".into(),
                local_offset: [-0.22, -0.04, 0.34],
                size: [0.10, 0.78, 0.06],
                material: "vk_shield".into(),
                color: [0.65, 0.08, 0.08, 1.0],
                symmetry: Symmetry::None,
                layer: 3,
            },
            // Gold shield boss (ornate, larger than legionary)
            PartDef {
                role: "shield_boss".into(),
                anchor: "l_shoulder".into(),
                local_offset: [-0.22, -0.04, 0.38],
                size: [0.10, 0.10, 0.04],
                material: "vk_gold".into(),
                color: [0.90, 0.76, 0.20, 1.0],
                symmetry: Symmetry::None,
                layer: 4,
            },
            // Gladius short sword — right hand
            PartDef {
                role: "gladius".into(),
                anchor: "r_hand".into(),
                local_offset: [0.12, -0.10, 0.05],
                size: [0.05, 0.62, 0.05],
                material: "vk_gladius".into(),
                color: [0.80, 0.80, 0.90, 1.0],
                symmetry: Symmetry::None,
                layer: 3,
            },
            // Face + neck + gold cheek-guards + leather belt detail.
            p(
                "eye",
                "head",
                [-0.067, 0.02, -0.14],
                [0.05, 0.05, 0.04],
                "vk_eye",
                EYEC,
                Symmetry::MirrorX,
                5,
            ),
            p(
                "neck",
                "head",
                [0.0, -0.16, 0.0],
                [0.14, 0.10, 0.14],
                "vk_skin",
                SKIN,
                Symmetry::None,
                0,
            ),
            p(
                "cheek",
                "head",
                [-0.15, -0.03, -0.05],
                [0.05, 0.16, 0.18],
                "vk_gold",
                GOLD,
                Symmetry::MirrorX,
                2,
            ),
            p(
                "belt",
                "torso",
                [0.0, -0.27, 0.0],
                [0.58, 0.09, 0.34],
                "vk_leather",
                LEATHER,
                Symmetry::None,
                1,
            ),
        ],
        expected_spec: Some(SpecDef {
            label: "CommanderSpec".into(),
            required: vec![
                // Gold helmet must sit above the head anchor (head=1.45, +0.20 offset → 1.65)
                PartRuleDef {
                    role: "helmet".into(),
                    min_count: 1,
                    material_contains: Some("vk_gold".into()),
                    above_y: Some(1.5),
                },
                // Cape made of vk_red_crest material must exist
                PartRuleDef {
                    role: "cape".into(),
                    min_count: 1,
                    material_contains: Some("vk_red_crest".into()),
                    above_y: None,
                },
                // Shield must exist
                PartRuleDef {
                    role: "shield".into(),
                    min_count: 1,
                    material_contains: None,
                    above_y: None,
                },
                // Gladius must exist
                PartRuleDef {
                    role: "gladius".into(),
                    min_count: 1,
                    material_contains: Some("vk_gladius".into()),
                    above_y: None,
                },
            ],
        }),
    }
}

// ── def_for ───────────────────────────────────────────────────────────────────

/// Return the appropriate `CharacterDef` for a given `UnitTier` and faction,
/// with faction palette already applied.
///
/// - Player faction → trim `vk_player` (blue), keep gold boss on shield.
/// - Rival factions → trim `vk_enemy` (red), swap `vk_player` → `vk_enemy`.
pub fn def_for(tier: UnitTier, faction: u16) -> CharacterDef {
    let mut def = match tier {
        UnitTier::Basic => legionary_def(),
        UnitTier::Knight => knight_def(),
        UnitTier::Archer => archer_def(),
        UnitTier::Cavalry => cavalry_def(),
    };

    if faction != PLAYER_FACTION {
        // Rival: swap the trim material from vk_player to vk_enemy.
        let enemy_color = [0.80, 0.22, 0.18, 1.0];
        apply_faction_palette(&mut def, enemy_color, &[("vk_player", "vk_enemy")]);
    }
    def
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use forge_character::character_manifest;

    #[test]
    fn legionary_has_required_roman_materials() {
        let def = legionary_def();
        let materials: Vec<&str> = def.parts.iter().map(|p| p.material.as_str()).collect();
        assert!(
            materials.contains(&"vk_bronze"),
            "legionary must have vk_bronze helmet; got {materials:?}"
        );
        assert!(
            materials.contains(&"vk_red_crest"),
            "legionary must have vk_red_crest; got {materials:?}"
        );
        assert!(
            materials.contains(&"vk_gladius"),
            "legionary must have vk_gladius; got {materials:?}"
        );
        assert!(
            materials.contains(&"vk_shield"),
            "legionary must have vk_shield; got {materials:?}"
        );
    }

    #[test]
    fn legionary_spec_passes() {
        let def = legionary_def();
        let manifest = character_manifest(&def);
        let spec = def.expected_spec.as_ref().unwrap().to_spec();
        let report = spec.check(&manifest);
        assert!(
            report.matched,
            "legionary spec must pass; missing: {:?}",
            report.missing
        );
    }

    #[test]
    fn archer_has_bow_and_quiver_no_shield() {
        let def = archer_def();
        let roles: Vec<&str> = def.parts.iter().map(|p| p.role.as_str()).collect();
        assert!(
            roles.contains(&"bow"),
            "archer must have bow; roles: {roles:?}"
        );
        assert!(
            roles.contains(&"quiver"),
            "archer must have quiver; roles: {roles:?}"
        );
        assert!(
            !roles.contains(&"shield"),
            "archer must NOT have shield; roles: {roles:?}"
        );
        assert!(
            !roles.contains(&"crest"),
            "archer must NOT have red crest; roles: {roles:?}"
        );
    }

    #[test]
    fn cavalry_has_sideways_plume_and_large_torso() {
        let def = cavalry_def();
        let roles: Vec<&str> = def.parts.iter().map(|p| p.role.as_str()).collect();
        assert!(
            roles.contains(&"crest"),
            "cavalry must have plume/crest; roles: {roles:?}"
        );
        let torso = def
            .parts
            .iter()
            .find(|p| p.role == "torso")
            .expect("must have torso");
        // Cavalry torso is wider than legionary (0.58 vs 0.50)
        assert!(
            torso.size[0] >= 0.55,
            "cavalry torso should be wide; got {:?}",
            torso.size
        );
        assert!(
            def.parts.len() <= 24,
            "cavalry must have ≤24 parts; got {}",
            def.parts.len()
        );
    }

    #[test]
    fn def_for_player_keeps_vk_player_trim() {
        let def = def_for(UnitTier::Basic, PLAYER_FACTION);
        let has_player_mat = def.parts.iter().any(|p| p.material == "vk_player");
        assert!(
            has_player_mat,
            "player faction must keep vk_player trim material"
        );
    }

    #[test]
    fn def_for_rival_swaps_to_vk_enemy() {
        let rival_faction = 2u16;
        let def = def_for(UnitTier::Basic, rival_faction);
        // torso should now be vk_enemy
        let has_enemy = def.parts.iter().any(|p| p.material == "vk_enemy");
        assert!(
            has_enemy,
            "rival faction must have vk_enemy trim; parts: {:?}",
            def.parts.iter().map(|p| &p.material).collect::<Vec<_>>()
        );
        let has_player = def.parts.iter().any(|p| p.material == "vk_player");
        assert!(
            !has_player,
            "rival faction must not keep vk_player; parts: {:?}",
            def.parts.iter().map(|p| &p.material).collect::<Vec<_>>()
        );
    }

    #[test]
    fn cavalry_part_count_within_limit() {
        // MirrorX produces 2 parts each; count spawned = parts where MirrorX doubles
        let def = cavalry_def();
        // spec part count (before mirroring) must be ≤ 24
        assert!(
            def.parts.len() <= 24,
            "def has {} parts (> 24)",
            def.parts.len()
        );
    }

    // ── Building def tests ────────────────────────────────────────────────────

    #[test]
    fn town_center_def_has_roman_wall_and_roof() {
        let def = town_center_def(PLAYER_FACTION);
        let manifest = character_manifest(&def);
        let has_wall = manifest.parts.iter().any(|p| p.material == "vk_roman_wall");
        let has_roof = manifest.parts.iter().any(|p| p.material == "vk_roman_roof");
        assert!(
            has_wall,
            "town center must have vk_roman_wall parts; materials: {:?}",
            manifest
                .parts
                .iter()
                .map(|p| &p.material)
                .collect::<Vec<_>>()
        );
        assert!(
            has_roof,
            "town center must have vk_roman_roof parts; materials: {:?}",
            manifest
                .parts
                .iter()
                .map(|p| &p.material)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn town_center_has_at_least_four_character_parts_when_spawned() {
        use forge_character::{CharacterPart, build_character};
        use forge_ecs::{QueryState, World};
        use forge_math::Transform;

        let mut world = World::new();
        let owner = world.spawn(Transform::default());
        let def = town_center_def(PLAYER_FACTION);
        build_character(&mut world, &def, Transform::default(), owner);

        let mut q = QueryState::<(forge_ecs::Entity, &CharacterPart)>::new(&world);
        let parts: Vec<_> = q
            .collect(&world)
            .into_iter()
            .filter(|(_, cp)| cp.owner == owner)
            .collect();
        assert!(
            parts.len() >= 4,
            "town center must have ≥ 4 CharacterPart children; got {}",
            parts.len()
        );
    }

    #[test]
    fn barracks_def_has_roman_wall_and_roof() {
        let def = barracks_def(PLAYER_FACTION);
        let materials: Vec<&str> = def.parts.iter().map(|p| p.material.as_str()).collect();
        assert!(
            materials.contains(&"vk_roman_wall"),
            "barracks must have vk_roman_wall; got {materials:?}"
        );
        assert!(
            materials.contains(&"vk_roman_roof"),
            "barracks must have vk_roman_roof; got {materials:?}"
        );
    }

    #[test]
    fn house_def_has_roman_wall_and_roof() {
        let def = house_def(PLAYER_FACTION);
        let materials: Vec<&str> = def.parts.iter().map(|p| p.material.as_str()).collect();
        assert!(
            materials.contains(&"vk_roman_wall"),
            "house must have vk_roman_wall; got {materials:?}"
        );
        assert!(
            materials.contains(&"vk_roman_roof"),
            "house must have vk_roman_roof; got {materials:?}"
        );
    }

    #[test]
    fn building_defs_rival_faction_uses_vk_enemy_banner() {
        let rival = 2u16;
        let tc = town_center_def(rival);
        let bk = barracks_def(rival);
        let hs = house_def(rival);
        for (name, def) in [("town_center", tc), ("barracks", bk), ("house", hs)] {
            let has_enemy = def.parts.iter().any(|p| p.material == "vk_enemy");
            assert!(
                has_enemy,
                "{name} rival must have vk_enemy banner; got {:?}",
                def.parts.iter().map(|p| &p.material).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn building_part_counts_within_limit() {
        for (name, def) in [
            ("town_center", town_center_def(PLAYER_FACTION)),
            ("barracks", barracks_def(PLAYER_FACTION)),
            ("house", house_def(PLAYER_FACTION)),
        ] {
            assert!(
                def.parts.len() <= 12,
                "{name} must have ≤12 parts; got {}",
                def.parts.len()
            );
        }
    }

    #[test]
    fn town_center_silhouette_print() {
        use forge_character::{View, ascii_silhouette, character_manifest};
        let def = town_center_def(PLAYER_FACTION);
        let manifest = character_manifest(&def);
        let sil = ascii_silhouette(&manifest, View::Front, 24, 18);
        // Print for --nocapture inspection.
        println!("\n=== Town Center Silhouette (Front) ===");
        for line in sil.lines() {
            println!("|{line}|");
        }
        println!("=====================================");
        // At least some cells should be non-space.
        assert!(
            sil.chars().any(|c| c != ' ' && c != '\n'),
            "silhouette must not be blank"
        );
    }

    // ── Commander tests ───────────────────────────────────────────────────────

    /// Commander def must include a cape (vk_red_crest), a gold helmet, and a
    /// gladius. The expected_spec must pass against the manifest.
    #[test]
    fn commander_def_has_cape_helmet_gladius() {
        let def = commander_def(PLAYER_FACTION);
        let roles: Vec<&str> = def.parts.iter().map(|p| p.role.as_str()).collect();
        let materials: Vec<&str> = def.parts.iter().map(|p| p.material.as_str()).collect();

        assert!(
            roles.contains(&"cape"),
            "commander must have cape; roles: {roles:?}"
        );
        assert!(
            roles.contains(&"helmet"),
            "commander must have helmet; roles: {roles:?}"
        );
        assert!(
            roles.contains(&"gladius"),
            "commander must have gladius; roles: {roles:?}"
        );
        assert!(
            roles.contains(&"crest"),
            "commander must have crest; roles: {roles:?}"
        );

        assert!(
            materials.contains(&"vk_red_crest"),
            "commander must have vk_red_crest (crest/cape); got {materials:?}"
        );
        assert!(
            materials.contains(&"vk_gold"),
            "commander must have vk_gold (cuirass/helmet); got {materials:?}"
        );
        assert!(
            materials.contains(&"vk_gladius"),
            "commander must have vk_gladius; got {materials:?}"
        );
    }

    /// The expected_spec (helmet above 1.5, cape, shield, gladius) must pass
    /// when checked against the headless manifest.
    #[test]
    fn commander_spec_passes() {
        let def = commander_def(PLAYER_FACTION);
        let manifest = character_manifest(&def);
        let spec = def
            .expected_spec
            .as_ref()
            .expect("commander_def must have an expected_spec");
        let report = spec.to_spec().check(&manifest);
        assert!(
            report.matched,
            "commander spec must pass; missing: {:?}",
            report.missing
        );
    }

    /// After build_character the player entity must own ≥12 CharacterPart children.
    #[test]
    fn commander_spawns_at_least_12_parts() {
        use forge_character::{CharacterPart, build_character};
        use forge_ecs::{QueryState, World};
        use forge_math::Transform;

        let mut world = World::new();
        let owner = world.spawn(Transform::default());
        let def = commander_def(PLAYER_FACTION);
        build_character(&mut world, &def, Transform::default(), owner);

        let mut q = QueryState::<(forge_ecs::Entity, &CharacterPart)>::new(&world);
        let count = q
            .collect(&world)
            .into_iter()
            .filter(|(_, cp)| cp.owner == owner)
            .count();
        assert!(
            count >= 12,
            "commander must spawn ≥ 12 CharacterPart entities; got {count}"
        );
    }
}
