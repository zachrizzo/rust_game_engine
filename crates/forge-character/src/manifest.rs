//! Manifests — build `VisualManifest` from a `CharacterDef` or a live `World`.

use forge_ecs::{Entity, QueryState, World};
use forge_observe::{VisualManifest, VisualPart};

use crate::def::CharacterDef;
use crate::spawn::CharacterPart;

// ── character_manifest ────────────────────────────────────────────────────────

/// Builds a [`VisualManifest`] purely from a [`CharacterDef`] (no world needed).
///
/// Mirrored parts (`Symmetry::MirrorX`) produce two [`VisualPart`]s. Placement
/// comes from [`CharacterDef::resolve_part`] — the same resolver
/// `build_character` spawns with — so the manifest verifies exactly what is
/// rendered.
pub fn character_manifest(def: &CharacterDef) -> VisualManifest {
    let mut parts = Vec::new();

    for part in &def.parts {
        let (offset, size, mirrored_offset) = def.resolve_part(part);
        let (offset, size): ([f32; 3], [f32; 3]) = (offset.into(), size.into());

        parts.push(VisualPart {
            role: part.role.clone(),
            offset,
            size,
            material: part.material.clone(),
            color: part.color,
        });

        if let Some(mirrored_offset) = mirrored_offset {
            parts.push(VisualPart {
                role: part.role.clone(),
                offset: mirrored_offset.into(),
                size,
                material: part.material.clone(),
                color: part.color,
            });
        }
    }

    // entity = 0 for a pure-def manifest (no real entity exists).
    VisualManifest::from_parts(0, &def.label, parts)
}

// ── manifest_from_world ───────────────────────────────────────────────────────

/// Builds a [`VisualManifest`] by querying the world for all [`CharacterPart`]
/// children whose `owner` matches the given entity.
///
/// Color and material come from the child `MeshRenderer`.
/// **Note:** `VisualPart.color` is set to `[0.0; 4]` since `MeshRenderer` carries
/// no color data — equality against `character_manifest` should compare only
/// role/offset/size/material fields (see the test).
pub fn manifest_from_world(world: &World, owner: Entity) -> VisualManifest {
    let mut q = QueryState::<(Entity, &CharacterPart)>::new(world);
    let pairs: Vec<(Entity, CharacterPart)> = q
        .collect(world)
        .into_iter()
        .filter(|(_, cp)| cp.owner == owner)
        .map(|(e, cp)| (e, cp.clone()))
        .collect();

    let mut parts: Vec<VisualPart> = pairs
        .into_iter()
        .map(|(child_e, cp)| {
            let material = world
                .get::<forge_renderer::mesh::MeshRenderer>(child_e)
                .and_then(|mr| mr.material.clone())
                .unwrap_or_default();

            VisualPart {
                role: cp.role.clone(),
                offset: cp.base_offset.into(),
                size: cp.local_scale.into(),
                material,
                color: [0.0; 4], // MeshRenderer carries no color
            }
        })
        .collect();

    // Sort for deterministic ordering (query order is insertion-dependent).
    parts.sort_by(|a, b| {
        a.role.cmp(&b.role).then(
            a.offset[0]
                .partial_cmp(&b.offset[0])
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });

    VisualManifest::from_parts(owner.index(), "world_manifest", parts)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::def::{PartDef, Symmetry};
    use crate::skeleton::Skeleton;
    use crate::spawn::build_character;
    use crate::CharacterDef;
    use forge_ecs::World;
    use forge_math::Transform;

    fn test_def() -> CharacterDef {
        CharacterDef {
            label: "TestChar".into(),
            skeleton: Skeleton::humanoid(),
            parts: vec![
                PartDef {
                    role: "torso".into(),
                    anchor: "torso".into(),
                    local_offset: [0.0, 0.0, 0.0],
                    size: [0.5, 0.6, 0.3],
                    material: "metal".into(),
                    color: [0.5, 0.5, 0.5, 1.0],
                    symmetry: Symmetry::None,
                    layer: 0,
                },
                PartDef {
                    role: "shield".into(),
                    anchor: "l_shoulder".into(),
                    local_offset: [0.0, 0.0, 0.2],
                    size: [0.1, 0.6, 0.05],
                    material: "wood".into(),
                    color: [0.6, 0.4, 0.2, 1.0],
                    symmetry: Symmetry::MirrorX,
                    layer: 1,
                },
            ],
            scale: 1.0,
            expected_spec: None,
        }
    }

    /// Helper: compare role+offset+size+material, ignoring color (world has no source).
    fn parts_agree(def_parts: &[VisualPart], world_parts: &[VisualPart]) -> bool {
        if def_parts.len() != world_parts.len() {
            return false;
        }

        // Sort both by role then offset-x for order-independent comparison.
        let mut a: Vec<&VisualPart> = def_parts.iter().collect();
        let mut b: Vec<&VisualPart> = world_parts.iter().collect();
        let key = |p: &&VisualPart| (p.role.clone(), ordered_float_bits(p.offset[0]));
        a.sort_by_key(&key);
        b.sort_by_key(&key);

        a.iter().zip(b.iter()).all(|(p, q)| {
            p.role == q.role
                && approx_eq_arr3(p.offset, q.offset)
                && approx_eq_arr3(p.size, q.size)
                && p.material == q.material
        })
    }

    fn ordered_float_bits(f: f32) -> u64 {
        // Sort floats: map sign-magnitude to twos-complement-comparable integer.
        let bits = f.to_bits();
        if bits >> 31 == 0 {
            bits as u64 | 0x8000_0000_0000_0000
        } else {
            (!bits) as u64
        }
    }

    fn approx_eq_arr3(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < 1e-4)
    }

    #[test]
    fn character_manifest_and_world_manifest_agree() {
        let def = test_def();
        let def_manifest = character_manifest(&def);

        let mut world = World::new();
        let owner = world.spawn(Transform::default());
        build_character(&mut world, &def, Transform::default(), owner);

        let world_manifest = manifest_from_world(&world, owner);

        assert!(
            parts_agree(&def_manifest.parts, &world_manifest.parts),
            "def manifest and world manifest must agree on role/offset/size/material.\n\
             def:   {:?}\n\
             world: {:?}",
            def_manifest
                .parts
                .iter()
                .map(|p| (&p.role, p.offset, p.size, &p.material))
                .collect::<Vec<_>>(),
            world_manifest
                .parts
                .iter()
                .map(|p| (&p.role, p.offset, p.size, &p.material))
                .collect::<Vec<_>>(),
        );
    }
}
