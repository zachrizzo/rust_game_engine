//! Spawning CharacterDef into a World and syncing child transforms.

use forge_ecs::{Component, Entity, QueryState, World};
use forge_math::Transform;
use forge_renderer::mesh::MeshRenderer;
use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::def::CharacterDef;

// ── CharacterPart ─────────────────────────────────────────────────────────────

/// Component attached to each child part entity spawned by [`build_character`].
///
/// `Entity` derives `Serialize/Deserialize` in forge-ecs, so this component
/// derives it cleanly with no workaround needed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterPart {
    /// The owner entity this part is attached to.
    pub owner: Entity,
    /// Semantic role (matches the `PartDef.role`).
    pub role: String,
    /// Part centre offset in owner-local space (already scaled).
    pub base_offset: Vec3,
    /// Part half-extents (= `size * scale`).
    pub local_scale: Vec3,
}

impl Component for CharacterPart {}

// ── build_character ───────────────────────────────────────────────────────────

/// Instantiates a [`CharacterDef`] in `world`.
///
/// For each [`PartDef`]:
/// - Resolves the anchor offset from the skeleton.
/// - Computes `base_offset = (anchor + part.local_offset) * scale`.
/// - Computes `local_scale = part.size * scale`.
/// - Spawns a child entity with **exactly** `(Transform, MeshRenderer, CharacterPart)`.
/// - If `Symmetry::MirrorX`, also spawns a mirrored child (−x on base_offset).
///
/// Returns `owner` unchanged (the caller is responsible for its other components).
pub fn build_character(
    world: &mut World,
    def: &CharacterDef,
    _owner_transform: Transform,
    owner: Entity,
) -> Entity {
    for part in &def.parts {
        // Placement comes from the shared resolver so the spawned parts and
        // the verification manifest (`character_manifest`) always agree.
        let (base_offset, local_scale, mirrored_offset) = def.resolve_part(part);

        // Spawn the primary child.
        world.spawn((
            Transform::default(),
            MeshRenderer::new("cube").with_material(&part.material),
            CharacterPart {
                owner,
                role: part.role.clone(),
                base_offset,
                local_scale,
            },
        ));

        // Spawn a mirrored child when symmetry demands it.
        if let Some(mirrored_offset) = mirrored_offset {
            world.spawn((
                Transform::default(),
                MeshRenderer::new("cube").with_material(&part.material),
                CharacterPart {
                    owner,
                    role: part.role.clone(),
                    base_offset: mirrored_offset,
                    local_scale,
                },
            ));
        }
    }

    owner
}

// ── character_part_sync_system ────────────────────────────────────────────────

/// POST_UPDATE system: updates each `CharacterPart` child's `Transform` to
/// follow its owner.
///
/// Collect owner transforms first to avoid aliased borrow conflicts, then
/// write the child transforms.
pub fn character_part_sync_system(world: &mut World) {
    // Phase 1 — gather all (owner_entity → Transform) pairs that we need.
    let owner_transforms: std::collections::HashMap<Entity, Transform> = {
        let mut q = QueryState::<(Entity, &CharacterPart)>::new(world);
        let pairs = q.collect(world);
        let needed_owners: std::collections::HashSet<Entity> =
            pairs.iter().map(|(_, cp)| cp.owner).collect();

        needed_owners
            .into_iter()
            .filter_map(|e| world.get::<Transform>(e).copied().map(|t| (e, t)))
            .collect()
    };

    // Phase 2 — gather all (child_entity, CharacterPart) pairs.
    let parts: Vec<(Entity, CharacterPart)> = {
        let mut q = QueryState::<(Entity, &CharacterPart)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, cp)| (e, cp.clone()))
            .collect()
    };

    // Phase 3 — write child transforms.
    for (child_entity, cp) in parts {
        if let Some(owner_t) = owner_transforms.get(&cp.owner) {
            let world_translation = owner_t.translation + owner_t.rotation * cp.base_offset;
            if let Some(child_t) = world.get_mut::<Transform>(child_entity) {
                child_t.translation = world_translation;
                child_t.scale = cp.local_scale;
                child_t.rotation = owner_t.rotation;
            }
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::def::{PartDef, Symmetry};
    use crate::skeleton::Skeleton;
    use crate::CharacterDef;
    use forge_ecs::World;
    use forge_math::Transform;
    use glam::{Quat, Vec3};
    use std::f32::consts::FRAC_PI_2;

    fn simple_def() -> CharacterDef {
        CharacterDef {
            label: "TestChar".into(),
            skeleton: Skeleton::humanoid(),
            // Use a part with a non-zero X offset so rotation is discriminating.
            parts: vec![PartDef {
                role: "torso".into(),
                anchor: "torso".into(),
                local_offset: [0.3, 0.0, 0.0], // X offset → rotated to Z by Y-rotation
                size: [0.5, 0.6, 0.3],
                material: "metal".into(),
                color: [0.5, 0.5, 0.5, 1.0],
                symmetry: Symmetry::None,
                layer: 0,
            }],
            scale: 1.0,
            expected_spec: None,
        }
    }

    #[test]
    fn build_character_children_have_exactly_three_components() {
        let mut world = World::new();
        let owner = world.spawn_empty();
        world.insert(owner, Transform::default());

        let def = simple_def();
        build_character(&mut world, &def, Transform::default(), owner);

        // Query all CharacterPart children.
        let mut q = QueryState::<(Entity, &CharacterPart)>::new(&world);
        let children: Vec<Entity> = q.collect(&world).into_iter().map(|(e, _)| e).collect();
        assert_eq!(
            children.len(),
            1,
            "should have 1 child for 1 non-mirrored part"
        );

        let child = children[0];
        assert!(world.has::<Transform>(child), "child must have Transform");
        assert!(
            world.has::<MeshRenderer>(child),
            "child must have MeshRenderer"
        );
        assert!(
            world.has::<CharacterPart>(child),
            "child must have CharacterPart"
        );

        // Verify NO stray components by checking absence of known other types.
        use forge_math::GlobalTransform;
        assert!(
            !world.has::<GlobalTransform>(child),
            "child should NOT have GlobalTransform"
        );
    }

    #[test]
    fn mirror_x_produces_two_parts_at_opposite_x() {
        let mut world = World::new();
        let owner = world.spawn_empty();

        let def = CharacterDef {
            label: "MirrorTest".into(),
            skeleton: Skeleton::humanoid(),
            parts: vec![PartDef {
                role: "shield".into(),
                anchor: "torso".into(),
                local_offset: [0.3, 0.0, 0.2],
                size: [0.1, 0.5, 0.05],
                material: "wood".into(),
                color: [0.6, 0.4, 0.2, 1.0],
                symmetry: Symmetry::MirrorX,
                layer: 0,
            }],
            scale: 1.0,
            expected_spec: None,
        };
        build_character(&mut world, &def, Transform::default(), owner);

        let mut q = QueryState::<(Entity, &CharacterPart)>::new(&world);
        let parts: Vec<(Entity, CharacterPart)> = q
            .collect(&world)
            .into_iter()
            .map(|(e, cp)| (e, cp.clone()))
            .collect();
        assert_eq!(parts.len(), 2, "MirrorX should produce exactly 2 parts");

        let xs: Vec<f32> = parts.iter().map(|(_, cp)| cp.base_offset.x).collect();
        let positive = xs.iter().any(|&x| x > 0.0);
        let negative = xs.iter().any(|&x| x < 0.0);
        assert!(
            positive && negative,
            "MirrorX parts should be at +x and −x, got {:?}",
            xs
        );
    }

    #[test]
    fn part_sync_updates_child_world_translation() {
        // Owner is at (5, 0, 0) rotated 90° about Y.
        // Quat::from_rotation_y(π/2) maps (x, y, z) → (z, y, −x).
        // simple_def has local_offset [0.3, 0.0, 0.0] on the torso anchor (0, 0.9, 0).
        // base_offset = (0 + 0.3, 0.9 + 0.0, 0 + 0.0) * 1.0 = (0.3, 0.9, 0.0).
        // Rotated: (0.0, 0.9, −0.3).
        // World translation: owner.t + rotated = (5.0, 0.9, −0.3).
        let mut world = World::new();

        let owner_t = Transform {
            translation: Vec3::new(5.0, 0.0, 0.0),
            rotation: Quat::from_rotation_y(FRAC_PI_2),
            scale: Vec3::ONE,
        };
        let owner = world.spawn(owner_t);

        let def = simple_def();
        build_character(&mut world, &def, owner_t, owner);

        let child_entity = {
            let mut q = QueryState::<(Entity, &CharacterPart)>::new(&world);
            let parts = q.collect(&world);
            assert_eq!(parts.len(), 1);
            parts[0].0
        };

        character_part_sync_system(&mut world);

        let child_t = world.get::<Transform>(child_entity).unwrap();
        // Hardcoded expected: (5.0 + 0.0, 0.0 + 0.9, 0.0 + (−0.3)) = (5.0, 0.9, −0.3).
        let expected = Vec3::new(5.0, 0.9, -0.3);

        assert!(
            (child_t.translation - expected).length() < 1e-3,
            "child translation should be (5.0, 0.9, -0.3) after 90° Y rotation; got {:?}",
            child_t.translation
        );
    }
}
