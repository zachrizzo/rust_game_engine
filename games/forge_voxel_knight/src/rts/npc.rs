//! First-person NPC `CharacterDef`s for Forge Voxel Knight.
//!
//! These are the close-up survival characters the player meets on foot:
//! - **Allies** (`guardian`, `scout`) — Roman auxiliaries, kin to the legion but
//!   distinct (steel + blue cloth), so they read as friendly.
//! - **Enemies** (`raider`, `duelist`, `brute`) — barbarians: fur, war-paint,
//!   horned/bone helms and crude axes/clubs, so they are instantly told apart
//!   from the Roman ranks at a glance and up close.
//!
//! All defs use `Skeleton::humanoid()` and the materials declared in
//! `voxel_knight.game.json`. Every def carries an `expected_spec` so the AI can
//! verify it headlessly via `character_manifest` + `ascii_silhouette`.

use forge_character::{CharacterDef, PartDef, PartRuleDef, SpecDef, Symmetry, skeleton::Skeleton};

use super::super::{ActorKind, Team};

// ── compact part constructor ────────────────────────────────────────────────────

/// Terse `PartDef` builder so the defs below stay readable and hard to typo.
#[allow(clippy::too_many_arguments)]
fn part(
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

// Shared colors (linear-ish; only used for ASCII/manifest — render uses material).
const SKIN: [f32; 4] = [0.86, 0.66, 0.52, 1.0];
const STEEL: [f32; 4] = [0.62, 0.66, 0.72, 1.0];
const LEATHER: [f32; 4] = [0.55, 0.38, 0.22, 1.0];
const FUR: [f32; 4] = [0.34, 0.24, 0.15, 1.0];
const FUR_DARK: [f32; 4] = [0.20, 0.14, 0.09, 1.0];
const BONE: [f32; 4] = [0.86, 0.82, 0.68, 1.0];
const WARPAINT: [f32; 4] = [0.58, 0.10, 0.10, 1.0];
const WOOD: [f32; 4] = [0.42, 0.26, 0.12, 1.0];
const AXE: [f32; 4] = [0.52, 0.55, 0.58, 1.0];
const HAIR: [f32; 4] = [0.30, 0.18, 0.08, 1.0];
const EYE: [f32; 4] = [0.10, 0.10, 0.12, 1.0];
const BLUE: [f32; 4] = [0.22, 0.34, 0.62, 1.0];
const CREAM: [f32; 4] = [0.95, 0.90, 0.75, 1.0];

// Eyes are placed on the FRONT of the head. Forward is −Z (see unit_facing_system,
// from_rotation_arc(NEG_Z, ..)), so the face is on the −Z side.
const FACE_Z: f32 = -0.13;

/// Two dark eye cubes + a neck — shared "face" detail for any humanoid head.
fn face_parts(head_w: f32) -> Vec<PartDef> {
    let ex = head_w * 0.26;
    vec![
        part(
            "eye",
            "head",
            [-ex, 0.02, FACE_Z],
            [0.05, 0.05, 0.04],
            "vk_eye",
            EYE,
            Symmetry::MirrorX,
            5,
        ),
        part(
            "neck",
            "head",
            [0.0, -0.16, 0.0],
            [0.14, 0.10, 0.14],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
    ]
}

// ── Guardian (Roman auxiliary — heavy ally) ─────────────────────────────────────

/// Heavy Roman auxiliary guardian: steel helm + cuirass, blue cloth, tower
/// shield, spear. Reads as a sturdier, blue-trimmed cousin of the legionary.
pub fn guardian_def() -> CharacterDef {
    let mut parts = vec![
        part(
            "head",
            "head",
            [0.0, 0.0, 0.0],
            [0.27, 0.27, 0.27],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
        // Steel helmet with cheek-guards + blue plume.
        part(
            "helmet",
            "head",
            [0.0, 0.17, 0.0],
            [0.32, 0.20, 0.32],
            "vk_steel",
            STEEL,
            Symmetry::None,
            1,
        ),
        part(
            "cheek",
            "head",
            [-0.15, -0.02, FACE_Z * 0.4],
            [0.05, 0.18, 0.18],
            "vk_steel",
            STEEL,
            Symmetry::MirrorX,
            2,
        ),
        part(
            "crest",
            "head",
            [0.0, 0.36, 0.0],
            [0.07, 0.20, 0.30],
            "vk_cloth_blue",
            BLUE,
            Symmetry::None,
            3,
        ),
        // Torso: steel cuirass + blue trim shoulders.
        part(
            "torso",
            "torso",
            [0.0, 0.0, 0.0],
            [0.56, 0.60, 0.32],
            "vk_steel",
            STEEL,
            Symmetry::None,
            0,
        ),
        part(
            "pauldron",
            "torso",
            [0.0, 0.30, 0.0],
            [0.66, 0.12, 0.36],
            "vk_cloth_blue",
            BLUE,
            Symmetry::None,
            1,
        ),
        part(
            "belt",
            "torso",
            [0.0, -0.28, 0.0],
            [0.58, 0.10, 0.34],
            "vk_leather",
            LEATHER,
            Symmetry::None,
            1,
        ),
        // Blue cape behind.
        part(
            "cape",
            "torso",
            [0.0, 0.12, 0.22],
            [0.54, 0.66, 0.05],
            "vk_cloth_blue",
            BLUE,
            Symmetry::None,
            1,
        ),
        // Tunic skirt.
        part(
            "tunic",
            "pelvis",
            [0.0, 0.0, 0.0],
            [0.46, 0.32, 0.30],
            "vk_cloth_blue",
            BLUE,
            Symmetry::None,
            0,
        ),
        // Arms: steel guards + skin forearms.
        part(
            "arm",
            "l_shoulder",
            [0.0, -0.10, 0.0],
            [0.18, 0.30, 0.18],
            "vk_steel",
            STEEL,
            Symmetry::MirrorX,
            0,
        ),
        part(
            "forearm",
            "l_shoulder",
            [0.0, -0.36, 0.0],
            [0.15, 0.22, 0.15],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        // Legs + sandals.
        part(
            "leg",
            "l_foot",
            [0.0, 0.26, 0.0],
            [0.21, 0.46, 0.21],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        part(
            "shin",
            "l_foot",
            [0.0, 0.18, FACE_Z * 0.3],
            [0.20, 0.26, 0.10],
            "vk_steel",
            STEEL,
            Symmetry::MirrorX,
            1,
        ),
        part(
            "sandal",
            "l_foot",
            [0.0, 0.04, 0.02],
            [0.23, 0.12, 0.27],
            "vk_leather",
            LEATHER,
            Symmetry::MirrorX,
            1,
        ),
        // Tower shield (left) + steel boss.
        part(
            "shield",
            "l_shoulder",
            [-0.22, -0.08, 0.30],
            [0.10, 0.86, 0.07],
            "vk_steel",
            STEEL,
            Symmetry::None,
            3,
        ),
        part(
            "shield_boss",
            "l_shoulder",
            [-0.22, -0.08, 0.34],
            [0.10, 0.12, 0.04],
            "vk_bronze",
            [0.8, 0.5, 0.1, 1.0],
            Symmetry::None,
            4,
        ),
        // Spear (right hand) — long shaft + steel tip.
        part(
            "spear",
            "r_hand",
            [0.12, 0.05, 0.0],
            [0.05, 1.10, 0.05],
            "vk_wood",
            WOOD,
            Symmetry::None,
            3,
        ),
        part(
            "spear_tip",
            "r_hand",
            [0.12, 0.62, 0.0],
            [0.07, 0.20, 0.07],
            "vk_steel",
            STEEL,
            Symmetry::None,
            4,
        ),
    ];
    parts.extend(face_parts(0.27));
    CharacterDef {
        label: "Roman Guardian".into(),
        skeleton: Skeleton::humanoid(),
        scale: 1.05,
        parts,
        expected_spec: Some(SpecDef {
            label: "GuardianSpec".into(),
            required: vec![
                PartRuleDef {
                    role: "helmet".into(),
                    min_count: 1,
                    material_contains: Some("vk_steel".into()),
                    above_y: Some(1.4),
                },
                PartRuleDef {
                    role: "shield".into(),
                    min_count: 1,
                    material_contains: None,
                    above_y: None,
                },
                PartRuleDef {
                    role: "spear".into(),
                    min_count: 1,
                    material_contains: None,
                    above_y: None,
                },
            ],
        }),
    }
}

// ── Scout (Roman auxiliary — light ally) ────────────────────────────────────────

/// Light Roman scout: leather cap, short blue cloak, round buckler, gladius.
/// Slim and quick-looking — clearly an ally but lighter than the guardian.
pub fn scout_def() -> CharacterDef {
    let mut parts = vec![
        part(
            "head",
            "head",
            [0.0, 0.0, 0.0],
            [0.25, 0.25, 0.25],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
        // Leather cap + short hair fringe.
        part(
            "cap",
            "head",
            [0.0, 0.15, 0.0],
            [0.27, 0.13, 0.27],
            "vk_leather",
            LEATHER,
            Symmetry::None,
            1,
        ),
        part(
            "hair",
            "head",
            [0.0, 0.04, 0.12],
            [0.24, 0.16, 0.06],
            "vk_hair",
            HAIR,
            Symmetry::None,
            1,
        ),
        // Slim torso w/ blue sash.
        part(
            "torso",
            "torso",
            [0.0, 0.0, 0.0],
            [0.42, 0.52, 0.24],
            "vk_leather",
            LEATHER,
            Symmetry::None,
            0,
        ),
        part(
            "sash",
            "torso",
            [0.0, 0.0, 0.0],
            [0.46, 0.12, 0.27],
            "vk_cloth_blue",
            BLUE,
            Symmetry::None,
            1,
        ),
        // Short cloak behind one shoulder.
        part(
            "cloak",
            "torso",
            [-0.10, 0.14, 0.18],
            [0.42, 0.52, 0.05],
            "vk_cloth_blue",
            BLUE,
            Symmetry::None,
            1,
        ),
        part(
            "tunic",
            "pelvis",
            [0.0, 0.0, 0.0],
            [0.38, 0.28, 0.24],
            "vk_tunic_cream",
            CREAM,
            Symmetry::None,
            0,
        ),
        // Bare-ish arms (skin) + leather bracers.
        part(
            "arm",
            "l_shoulder",
            [0.0, -0.14, 0.0],
            [0.15, 0.42, 0.15],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        part(
            "bracer",
            "l_shoulder",
            [0.0, -0.34, 0.0],
            [0.16, 0.14, 0.16],
            "vk_leather",
            LEATHER,
            Symmetry::MirrorX,
            1,
        ),
        // Legs + sandals.
        part(
            "leg",
            "l_foot",
            [0.0, 0.22, 0.0],
            [0.17, 0.46, 0.17],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        part(
            "sandal",
            "l_foot",
            [0.0, 0.04, 0.02],
            [0.18, 0.10, 0.22],
            "vk_leather",
            LEATHER,
            Symmetry::MirrorX,
            1,
        ),
        // Small round buckler (left) + gladius (right).
        part(
            "shield",
            "l_shoulder",
            [-0.20, -0.02, 0.26],
            [0.10, 0.42, 0.42],
            "vk_wood",
            WOOD,
            Symmetry::None,
            3,
        ),
        part(
            "buckler_boss",
            "l_shoulder",
            [-0.20, -0.02, 0.30],
            [0.10, 0.12, 0.12],
            "vk_bronze",
            [0.8, 0.5, 0.1, 1.0],
            Symmetry::None,
            4,
        ),
        part(
            "gladius",
            "r_hand",
            [0.10, -0.08, 0.0],
            [0.04, 0.52, 0.04],
            "vk_gladius",
            [0.8, 0.8, 0.9, 1.0],
            Symmetry::None,
            3,
        ),
    ];
    parts.extend(face_parts(0.25));
    CharacterDef {
        label: "Roman Scout".into(),
        skeleton: Skeleton::humanoid(),
        scale: 0.96,
        parts,
        expected_spec: Some(SpecDef {
            label: "ScoutSpec".into(),
            required: vec![
                PartRuleDef {
                    role: "gladius".into(),
                    min_count: 1,
                    material_contains: Some("vk_gladius".into()),
                    above_y: None,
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

// ── Raider (barbarian — basic enemy) ────────────────────────────────────────────

/// Barbarian raider: horned fur cap, bare war-painted chest under a fur vest,
/// crude hand-axe. Instantly distinct from any Roman.
pub fn raider_def() -> CharacterDef {
    let mut parts = vec![
        part(
            "head",
            "head",
            [0.0, 0.0, 0.0],
            [0.26, 0.26, 0.26],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
        // Fur cap + bone horns.
        part(
            "cap",
            "head",
            [0.0, 0.15, 0.0],
            [0.28, 0.14, 0.28],
            "vk_fur",
            FUR,
            Symmetry::None,
            1,
        ),
        part(
            "horn",
            "head",
            [-0.16, 0.22, 0.0],
            [0.07, 0.22, 0.07],
            "vk_bone",
            BONE,
            Symmetry::MirrorX,
            2,
        ),
        // War-paint stripe across the face.
        part(
            "warpaint",
            "head",
            [0.0, 0.0, FACE_Z],
            [0.24, 0.06, 0.05],
            "vk_warpaint",
            WARPAINT,
            Symmetry::None,
            4,
        ),
        part(
            "beard",
            "head",
            [0.0, -0.13, FACE_Z * 0.6],
            [0.18, 0.14, 0.10],
            "vk_hair",
            HAIR,
            Symmetry::None,
            3,
        ),
        // Bare painted chest + fur vest over it.
        part(
            "torso",
            "torso",
            [0.0, 0.0, 0.0],
            [0.52, 0.58, 0.30],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
        part(
            "vest",
            "torso",
            [0.0, 0.06, 0.0],
            [0.56, 0.40, 0.34],
            "vk_fur",
            FUR,
            Symmetry::None,
            1,
        ),
        part(
            "chest_paint",
            "torso",
            [0.0, -0.04, FACE_Z],
            [0.30, 0.30, 0.04],
            "vk_warpaint",
            WARPAINT,
            Symmetry::None,
            2,
        ),
        part(
            "belt",
            "torso",
            [0.0, -0.28, 0.0],
            [0.54, 0.10, 0.32],
            "vk_leather",
            LEATHER,
            Symmetry::None,
            2,
        ),
        // Fur kilt.
        part(
            "kilt",
            "pelvis",
            [0.0, 0.0, 0.0],
            [0.44, 0.34, 0.30],
            "vk_fur_dark",
            FUR_DARK,
            Symmetry::None,
            0,
        ),
        // Big bare arms.
        part(
            "arm",
            "l_shoulder",
            [0.0, -0.14, 0.0],
            [0.19, 0.46, 0.19],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        part(
            "armband",
            "l_shoulder",
            [0.0, -0.02, 0.0],
            [0.21, 0.08, 0.21],
            "vk_bone",
            BONE,
            Symmetry::MirrorX,
            1,
        ),
        // Legs wrapped in fur.
        part(
            "leg",
            "l_foot",
            [0.0, 0.24, 0.0],
            [0.20, 0.48, 0.20],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        part(
            "wrap",
            "l_foot",
            [0.0, 0.30, 0.0],
            [0.22, 0.24, 0.22],
            "vk_fur",
            FUR,
            Symmetry::MirrorX,
            1,
        ),
        part(
            "boot",
            "l_foot",
            [0.0, 0.05, 0.02],
            [0.21, 0.12, 0.24],
            "vk_fur_dark",
            FUR_DARK,
            Symmetry::MirrorX,
            1,
        ),
        // Crude hand-axe (right): wood haft + iron head.
        part(
            "axe_haft",
            "r_hand",
            [0.12, -0.05, 0.0],
            [0.05, 0.62, 0.05],
            "vk_wood",
            WOOD,
            Symmetry::None,
            3,
        ),
        part(
            "axe_head",
            "r_hand",
            [0.12, 0.26, 0.10],
            [0.06, 0.22, 0.18],
            "vk_axe",
            AXE,
            Symmetry::None,
            4,
        ),
    ];
    parts.extend(face_parts(0.26));
    CharacterDef {
        label: "Barbarian Raider".into(),
        skeleton: Skeleton::humanoid(),
        scale: 1.0,
        parts,
        expected_spec: Some(SpecDef {
            label: "RaiderSpec".into(),
            required: vec![
                PartRuleDef {
                    role: "horn".into(),
                    min_count: 2,
                    material_contains: Some("vk_bone".into()),
                    above_y: Some(1.5),
                },
                PartRuleDef {
                    role: "axe_head".into(),
                    min_count: 1,
                    material_contains: Some("vk_axe".into()),
                    above_y: None,
                },
            ],
        }),
    }
}

// ── Duelist (barbarian — agile enemy) ───────────────────────────────────────────

/// Barbarian duelist: topknot, painted face, twin short blades, light fur kilt.
/// Leaner and faster-looking than the raider.
pub fn duelist_def() -> CharacterDef {
    let mut parts = vec![
        part(
            "head",
            "head",
            [0.0, 0.0, 0.0],
            [0.25, 0.25, 0.25],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
        // Top-knot hair.
        part(
            "hair",
            "head",
            [0.0, 0.14, 0.04],
            [0.18, 0.14, 0.18],
            "vk_hair",
            HAIR,
            Symmetry::None,
            1,
        ),
        part(
            "topknot",
            "head",
            [0.0, 0.28, 0.04],
            [0.08, 0.18, 0.08],
            "vk_hair",
            HAIR,
            Symmetry::None,
            2,
        ),
        part(
            "warpaint",
            "head",
            [0.0, 0.02, FACE_Z],
            [0.22, 0.10, 0.05],
            "vk_warpaint",
            WARPAINT,
            Symmetry::None,
            4,
        ),
        // Lean torso, painted, leather straps cross-body.
        part(
            "torso",
            "torso",
            [0.0, 0.0, 0.0],
            [0.44, 0.54, 0.26],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
        part(
            "strap",
            "torso",
            [0.0, 0.04, FACE_Z * 0.7],
            [0.10, 0.56, 0.30],
            "vk_leather",
            LEATHER,
            Symmetry::None,
            1,
        ),
        part(
            "chest_paint",
            "torso",
            [0.10, 0.0, FACE_Z],
            [0.18, 0.34, 0.04],
            "vk_warpaint",
            WARPAINT,
            Symmetry::None,
            2,
        ),
        part(
            "kilt",
            "pelvis",
            [0.0, 0.0, 0.0],
            [0.40, 0.30, 0.26],
            "vk_fur",
            FUR,
            Symmetry::None,
            0,
        ),
        // Arms with leather wraps.
        part(
            "arm",
            "l_shoulder",
            [0.0, -0.15, 0.0],
            [0.15, 0.46, 0.15],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        part(
            "wrap",
            "l_shoulder",
            [0.0, -0.30, 0.0],
            [0.16, 0.18, 0.16],
            "vk_leather",
            LEATHER,
            Symmetry::MirrorX,
            1,
        ),
        // Legs.
        part(
            "leg",
            "l_foot",
            [0.0, 0.22, 0.0],
            [0.17, 0.48, 0.17],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        part(
            "boot",
            "l_foot",
            [0.0, 0.06, 0.02],
            [0.18, 0.14, 0.22],
            "vk_fur_dark",
            FUR_DARK,
            Symmetry::MirrorX,
            1,
        ),
        // Twin short blades — one each hand.
        part(
            "blade_r",
            "r_hand",
            [0.10, -0.06, 0.0],
            [0.04, 0.46, 0.04],
            "vk_axe",
            AXE,
            Symmetry::None,
            3,
        ),
        part(
            "blade_l",
            "l_hand",
            [-0.10, -0.06, 0.0],
            [0.04, 0.46, 0.04],
            "vk_axe",
            AXE,
            Symmetry::None,
            3,
        ),
    ];
    parts.extend(face_parts(0.25));
    CharacterDef {
        label: "Barbarian Duelist".into(),
        skeleton: Skeleton::humanoid(),
        scale: 0.98,
        parts,
        expected_spec: Some(SpecDef {
            label: "DuelistSpec".into(),
            required: vec![
                PartRuleDef {
                    role: "topknot".into(),
                    min_count: 1,
                    material_contains: Some("vk_hair".into()),
                    above_y: Some(1.5),
                },
                PartRuleDef {
                    role: "blade_r".into(),
                    min_count: 1,
                    material_contains: None,
                    above_y: None,
                },
                PartRuleDef {
                    role: "blade_l".into(),
                    min_count: 1,
                    material_contains: None,
                    above_y: None,
                },
            ],
        }),
    }
}

// ── Brute (barbarian — heavy enemy) ─────────────────────────────────────────────

/// Barbarian brute: hulking, broad fur-mantled shoulders, horned bone skull-helm,
/// massive two-handed maul. The biggest, heaviest silhouette on the field.
pub fn brute_def() -> CharacterDef {
    let mut parts = vec![
        part(
            "head",
            "head",
            [0.0, 0.0, 0.0],
            [0.30, 0.30, 0.30],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
        // Bone skull-helm + big horns.
        part(
            "helmet",
            "head",
            [0.0, 0.16, 0.0],
            [0.34, 0.20, 0.34],
            "vk_bone",
            BONE,
            Symmetry::None,
            1,
        ),
        part(
            "horn",
            "head",
            [-0.19, 0.20, 0.0],
            [0.09, 0.30, 0.09],
            "vk_bone",
            BONE,
            Symmetry::MirrorX,
            2,
        ),
        part(
            "warpaint",
            "head",
            [0.0, -0.02, FACE_Z],
            [0.28, 0.08, 0.05],
            "vk_warpaint",
            WARPAINT,
            Symmetry::None,
            4,
        ),
        part(
            "beard",
            "head",
            [0.0, -0.15, FACE_Z * 0.6],
            [0.22, 0.18, 0.12],
            "vk_hair",
            HAIR,
            Symmetry::None,
            3,
        ),
        // Huge torso + fur mantle over shoulders.
        part(
            "torso",
            "torso",
            [0.0, 0.0, 0.0],
            [0.72, 0.70, 0.42],
            "vk_skin",
            SKIN,
            Symmetry::None,
            0,
        ),
        part(
            "mantle",
            "torso",
            [0.0, 0.30, 0.0],
            [0.92, 0.24, 0.50],
            "vk_fur",
            FUR,
            Symmetry::None,
            1,
        ),
        part(
            "chest_paint",
            "torso",
            [0.0, -0.02, FACE_Z],
            [0.40, 0.40, 0.05],
            "vk_warpaint",
            WARPAINT,
            Symmetry::None,
            2,
        ),
        part(
            "belt",
            "torso",
            [0.0, -0.34, 0.0],
            [0.74, 0.14, 0.44],
            "vk_leather",
            LEATHER,
            Symmetry::None,
            2,
        ),
        // Fur kilt.
        part(
            "kilt",
            "pelvis",
            [0.0, 0.0, 0.0],
            [0.62, 0.40, 0.42],
            "vk_fur_dark",
            FUR_DARK,
            Symmetry::None,
            0,
        ),
        // Massive arms.
        part(
            "arm",
            "l_shoulder",
            [-0.04, -0.14, 0.0],
            [0.27, 0.54, 0.27],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        part(
            "armband",
            "l_shoulder",
            [-0.04, 0.02, 0.0],
            [0.29, 0.10, 0.29],
            "vk_bone",
            BONE,
            Symmetry::MirrorX,
            1,
        ),
        // Thick legs + fur boots.
        part(
            "leg",
            "l_foot",
            [0.0, 0.26, 0.0],
            [0.27, 0.50, 0.27],
            "vk_skin",
            SKIN,
            Symmetry::MirrorX,
            0,
        ),
        part(
            "boot",
            "l_foot",
            [0.0, 0.07, 0.02],
            [0.29, 0.16, 0.32],
            "vk_fur_dark",
            FUR_DARK,
            Symmetry::MirrorX,
            1,
        ),
        // Two-handed maul — long wood haft + big stone head.
        part(
            "maul_haft",
            "r_hand",
            [0.16, 0.0, 0.0],
            [0.07, 1.00, 0.07],
            "vk_wood",
            WOOD,
            Symmetry::None,
            3,
        ),
        part(
            "maul_head",
            "r_hand",
            [0.16, 0.52, 0.0],
            [0.26, 0.26, 0.26],
            "vk_stone",
            [0.45, 0.45, 0.48, 1.0],
            Symmetry::None,
            4,
        ),
    ];
    parts.extend(face_parts(0.30));
    CharacterDef {
        label: "Barbarian Brute".into(),
        skeleton: Skeleton::humanoid(),
        scale: 1.18,
        parts,
        expected_spec: Some(SpecDef {
            label: "BruteSpec".into(),
            required: vec![
                PartRuleDef {
                    role: "horn".into(),
                    min_count: 2,
                    material_contains: Some("vk_bone".into()),
                    above_y: Some(1.6),
                },
                PartRuleDef {
                    role: "maul_head".into(),
                    min_count: 1,
                    material_contains: None,
                    above_y: None,
                },
            ],
        }),
    }
}

// ── Dispatch ────────────────────────────────────────────────────────────────────

/// Return the FP-NPC `CharacterDef` for an `ActorKind`. `Team` is accepted for
/// future palette swaps but the defs already encode ally vs barbarian identity.
pub fn def_for_actor(kind: ActorKind, _team: Team) -> CharacterDef {
    match kind {
        ActorKind::Guardian => guardian_def(),
        ActorKind::Scout => scout_def(),
        ActorKind::Raider => raider_def(),
        ActorKind::Duelist => duelist_def(),
        ActorKind::Brute => brute_def(),
        // Player never routes here (it uses commander_def); fall back to guardian.
        ActorKind::Player => guardian_def(),
    }
}

// ── Tests ────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use forge_character::character_manifest;

    fn check_spec(def: &CharacterDef) {
        let manifest = character_manifest(def);
        let spec = def.expected_spec.as_ref().expect("def must have spec");
        let report = spec.to_spec().check(&manifest);
        assert!(
            report.matched,
            "{} spec must pass; missing: {:?}",
            def.label, report.missing
        );
    }

    #[test]
    fn all_npc_specs_pass() {
        check_spec(&guardian_def());
        check_spec(&scout_def());
        check_spec(&raider_def());
        check_spec(&duelist_def());
        check_spec(&brute_def());
    }

    #[test]
    fn enemies_use_barbarian_materials_not_roman_armor() {
        for def in [raider_def(), duelist_def(), brute_def()] {
            let mats: Vec<&str> = def.parts.iter().map(|p| p.material.as_str()).collect();
            let barbarian = mats.iter().any(|m| {
                *m == "vk_fur" || *m == "vk_fur_dark" || *m == "vk_bone" || *m == "vk_warpaint"
            });
            assert!(
                barbarian,
                "{} must use barbarian materials; got {mats:?}",
                def.label
            );
        }
    }

    #[test]
    fn allies_use_steel_or_cloth_blue() {
        for def in [guardian_def(), scout_def()] {
            let mats: Vec<&str> = def.parts.iter().map(|p| p.material.as_str()).collect();
            let allied = mats
                .iter()
                .any(|m| *m == "vk_steel" || *m == "vk_cloth_blue");
            assert!(
                allied,
                "{} must use allied materials; got {mats:?}",
                def.label
            );
        }
    }

    #[test]
    fn every_npc_has_eyes_and_neck() {
        for def in [
            guardian_def(),
            scout_def(),
            raider_def(),
            duelist_def(),
            brute_def(),
        ] {
            let roles: Vec<&str> = def.parts.iter().map(|p| p.role.as_str()).collect();
            assert!(roles.contains(&"eye"), "{} must have eyes", def.label);
            assert!(roles.contains(&"neck"), "{} must have a neck", def.label);
        }
    }

    #[test]
    fn part_counts_reasonable() {
        for def in [
            guardian_def(),
            scout_def(),
            raider_def(),
            duelist_def(),
            brute_def(),
        ] {
            assert!(
                def.parts.len() <= 24,
                "{} has too many parts ({}); keep ≤24 for perf",
                def.label,
                def.parts.len()
            );
        }
    }

    /// Prints front+side ASCII silhouettes for the WHOLE character roster so the
    /// silhouettes can be eyeballed headlessly. Run:
    ///   cargo test -p forge-voxel-knight-game print_full_roster_silhouettes -- --nocapture
    #[test]
    fn print_full_roster_silhouettes() {
        use super::super::PLAYER_FACTION;
        use super::super::military::UnitTier;
        use super::super::roman;
        use forge_character::{View, ascii_silhouette, character_manifest};

        let roster: Vec<(&str, CharacterDef)> = vec![
            ("Legionary", roman::def_for(UnitTier::Basic, PLAYER_FACTION)),
            ("Knight", roman::def_for(UnitTier::Knight, PLAYER_FACTION)),
            ("Archer", roman::def_for(UnitTier::Archer, PLAYER_FACTION)),
            ("Cavalry", roman::def_for(UnitTier::Cavalry, PLAYER_FACTION)),
            ("Worker", roman::worker_def(PLAYER_FACTION)),
            ("Commander", roman::commander_def(PLAYER_FACTION)),
            ("Guardian(ally)", guardian_def()),
            ("Scout(ally)", scout_def()),
            ("Raider(enemy)", raider_def()),
            ("Duelist(enemy)", duelist_def()),
            ("Brute(enemy)", brute_def()),
        ];
        for (name, def) in &roster {
            let m = character_manifest(def);
            let front = ascii_silhouette(&m, View::Front, 22, 22);
            let side = ascii_silhouette(&m, View::Side, 22, 22);
            println!("\n######## {name} ({} parts) ########", def.parts.len());
            let fl: Vec<&str> = front.lines().collect();
            let sl: Vec<&str> = side.lines().collect();
            println!("   FRONT                 SIDE");
            for i in 0..fl.len() {
                println!("|{}|   |{}|", fl[i], sl.get(i).unwrap_or(&""));
            }
        }
    }

    #[test]
    fn def_for_actor_maps_each_kind() {
        assert_eq!(
            def_for_actor(ActorKind::Guardian, Team::Ally).label,
            "Roman Guardian"
        );
        assert_eq!(
            def_for_actor(ActorKind::Scout, Team::Ally).label,
            "Roman Scout"
        );
        assert_eq!(
            def_for_actor(ActorKind::Raider, Team::Enemy).label,
            "Barbarian Raider"
        );
        assert_eq!(
            def_for_actor(ActorKind::Duelist, Team::Enemy).label,
            "Barbarian Duelist"
        );
        assert_eq!(
            def_for_actor(ActorKind::Brute, Team::Enemy).label,
            "Barbarian Brute"
        );
    }
}
