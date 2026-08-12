//! Headless preview of a Roman legionary character definition.
//!
//! Prints ASCII front and side silhouettes, a JSON manifest excerpt,
//! and the VisualSpec verification report — no GPU or window required.

use forge_character::skeleton::Skeleton;
use forge_character::{
    ascii_silhouette, character_manifest, CharacterDef, PartDef, PartRuleDef, SpecDef, Symmetry,
    View,
};

fn main() {
    // ── Build the legionary definition ────────────────────────────────────────

    let def = CharacterDef {
        label: "Roman Legionary".into(),
        skeleton: Skeleton::humanoid(),
        scale: 1.0,
        parts: vec![
            // Head / skin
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
            // Helmet
            PartDef {
                role: "helmet".into(),
                anchor: "head".into(),
                local_offset: [0.0, 0.16, 0.0],
                size: [0.30, 0.20, 0.30],
                material: "bronze".into(),
                color: [0.8, 0.5, 0.1, 1.0],
                symmetry: Symmetry::None,
                layer: 1,
            },
            // Red crest above helmet
            PartDef {
                role: "crest".into(),
                anchor: "head".into(),
                local_offset: [0.0, 0.36, 0.0],
                size: [0.06, 0.18, 0.28],
                material: "red_feather".into(),
                color: [0.9, 0.1, 0.1, 1.0],
                symmetry: Symmetry::None,
                layer: 2,
            },
            // Torso (lorica segmentata)
            PartDef {
                role: "torso".into(),
                anchor: "torso".into(),
                local_offset: [0.0, 0.0, 0.0],
                size: [0.50, 0.55, 0.30],
                material: "lorica".into(),
                color: [0.6, 0.5, 0.3, 1.0],
                symmetry: Symmetry::None,
                layer: 0,
            },
            // Left arm
            PartDef {
                role: "arm".into(),
                anchor: "l_shoulder".into(),
                local_offset: [0.0, -0.15, 0.0],
                size: [0.18, 0.45, 0.18],
                material: "lorica".into(),
                color: [0.6, 0.5, 0.3, 1.0],
                symmetry: Symmetry::MirrorX,
                layer: 0,
            },
            // Shield (scutum) — held on the left
            PartDef {
                role: "shield".into(),
                anchor: "l_shoulder".into(),
                local_offset: [-0.22, -0.05, 0.28],
                size: [0.10, 0.72, 0.06],
                material: "scutum".into(),
                color: [0.7, 0.1, 0.1, 1.0],
                symmetry: Symmetry::None,
                layer: 3,
            },
            // Gladius (short sword) — right hand
            PartDef {
                role: "gladius".into(),
                anchor: "r_hand".into(),
                local_offset: [0.10, -0.10, 0.05],
                size: [0.04, 0.55, 0.04],
                material: "iron_blade".into(),
                color: [0.8, 0.8, 0.9, 1.0],
                symmetry: Symmetry::None,
                layer: 3,
            },
            // Legs
            PartDef {
                role: "leg".into(),
                anchor: "pelvis".into(),
                local_offset: [-0.12, -0.3, 0.0],
                size: [0.20, 0.55, 0.20],
                material: "subarmalis".into(),
                color: [0.5, 0.4, 0.3, 1.0],
                symmetry: Symmetry::MirrorX,
                layer: 0,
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
    };

    // ── Build the manifest (pure-data, no World) ──────────────────────────────

    let manifest = character_manifest(&def);

    // ── ASCII silhouettes ─────────────────────────────────────────────────────

    println!("=== FRONT ===");
    println!("{}", ascii_silhouette(&manifest, View::Front, 20, 28));
    println!();

    println!("=== SIDE ===");
    println!("{}", ascii_silhouette(&manifest, View::Side, 20, 28));
    println!();

    // ── Manifest JSON (first 20 lines) ────────────────────────────────────────

    println!("=== MANIFEST ===");
    let json = serde_json::to_string_pretty(&manifest).expect("manifest must serialize");
    // Print just the first 30 lines to keep the output readable.
    for (i, line) in json.lines().enumerate() {
        if i >= 30 {
            println!("  ... (truncated)");
            break;
        }
        println!("{}", line);
    }
    println!();

    // ── Spec report ───────────────────────────────────────────────────────────

    println!("=== SPEC ===");
    if let Some(spec_def) = &def.expected_spec {
        let spec = spec_def.to_spec();
        let report = spec.check(&manifest);
        println!(
            "{}",
            serde_json::to_string_pretty(&report).expect("report must serialize")
        );
    } else {
        println!("(no expected_spec defined)");
    }
}
