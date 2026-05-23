//! Gameplay interaction primitives.
//!
//! This module stays deliberately input/physics/rendering agnostic. Window,
//! controller, raycast, or script layers translate their domain into
//! [`PlayerIntent`], while these systems resolve nearby interactables and emit
//! semantic [`InteractionEvent`]s for game-specific handlers.

use forge_ecs::{Component, Entity, QueryState, World};
use forge_math::Transform;
use serde::{Deserialize, Serialize};

/// Stable interaction categories understood by gameplay systems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum InteractionKind {
    #[default]
    Use,
    Pickup,
    Talk,
    Harvest,
    Custom(String),
}

/// Marks an entity as something a player or agent can interact with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Interactable {
    pub prompt: String,
    pub range: f32,
    pub priority: i32,
    pub kind: InteractionKind,
    pub enabled: bool,
}

impl Component for Interactable {}

impl Interactable {
    pub fn new(prompt: impl Into<String>, kind: InteractionKind) -> Self {
        Self {
            prompt: prompt.into(),
            kind,
            ..Default::default()
        }
    }

    pub fn with_range(mut self, range: f32) -> Self {
        self.range = range.max(0.0);
        self
    }

    pub fn with_priority(mut self, priority: i32) -> Self {
        self.priority = priority;
        self
    }
}

impl Default for Interactable {
    fn default() -> Self {
        Self {
            prompt: "Interact".to_string(),
            range: 2.0,
            priority: 0,
            kind: InteractionKind::Use,
            enabled: true,
        }
    }
}

/// Marks an entity as capable of initiating interactions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Interactor {
    pub range: f32,
}

impl Component for Interactor {}

impl Default for Interactor {
    fn default() -> Self {
        Self { range: 2.5 }
    }
}

/// Frame-local semantic gameplay intent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerIntent {
    pub interact_pressed: bool,
    pub primary_pressed: bool,
    pub secondary_pressed: bool,
}

impl PlayerIntent {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Preferred actor for player-driven interaction.
///
/// When present, [`interaction_target_system`] only resolves targets for this
/// actor. This prevents AI/NPC interactors from stealing the single frame-local
/// [`InteractionTarget`] used by player input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionActor {
    pub entity: Entity,
}

impl InteractionActor {
    pub fn new(entity: Entity) -> Self {
        Self { entity }
    }
}

/// Best interaction candidate for the current frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InteractionTarget {
    pub actor: Option<Entity>,
    pub target: Option<Entity>,
    pub distance: f32,
    pub prompt: Option<String>,
    pub kind: Option<InteractionKind>,
}

impl InteractionTarget {
    pub fn none() -> Self {
        Self::default()
    }

    pub fn is_some(&self) -> bool {
        self.actor.is_some() && self.target.is_some()
    }
}

impl Default for InteractionTarget {
    fn default() -> Self {
        Self {
            actor: None,
            target: None,
            distance: f32::INFINITY,
            prompt: None,
            kind: None,
        }
    }
}

/// Event emitted when an actor activates an interaction target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InteractionEvent {
    pub actor: Entity,
    pub target: Entity,
    pub kind: InteractionKind,
}

/// Install resources and events used by the interaction systems.
pub fn init_interaction_system(world: &mut World) {
    if world.resource::<PlayerIntent>().is_none() {
        world.insert_resource(PlayerIntent::default());
    }
    if world.resource::<InteractionTarget>().is_none() {
        world.insert_resource(InteractionTarget::default());
    }
    world.add_event::<InteractionEvent>();
}

/// Resolve the nearest highest-priority interactable in range.
pub fn interaction_target_system(world: &mut World) {
    let preferred_actor = world
        .resource::<InteractionActor>()
        .map(|actor| actor.entity);

    let interactors = {
        let mut query = QueryState::<(Entity, &Interactor, &Transform)>::new(world);
        query
            .collect(world)
            .into_iter()
            .filter(|(entity, _, _)| preferred_actor.is_none_or(|actor| actor == *entity))
            .map(|(entity, interactor, transform)| (entity, *interactor, transform.translation))
            .collect::<Vec<_>>()
    };

    let interactables = {
        let mut query = QueryState::<(Entity, &Interactable, &Transform)>::new(world);
        query
            .collect(world)
            .into_iter()
            .map(|(entity, interactable, transform)| {
                (entity, interactable.clone(), transform.translation)
            })
            .collect::<Vec<_>>()
    };

    // Build spatial hash for interactable positions.
    use std::collections::HashMap;
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    const CELL_SIZE: f32 = 10.0;

    let get_cell = |pos: glam::Vec3| -> (i32, i32) {
        ((pos.x / CELL_SIZE).floor() as i32, (pos.z / CELL_SIZE).floor() as i32)
    };

    for (idx, (_, _, pos)) in interactables.iter().enumerate() {
        let cell = get_cell(*pos);
        grid.entry(cell).or_default().push(idx);
    }

    let mut best: Option<(Entity, Entity, f32, Interactable)> = None;
    for (actor, interactor, actor_pos) in interactors {
        let actor_cell = get_cell(actor_pos);
        let range = if interactor.range.is_finite() { interactor.range.max(0.0) } else { 0.0 };
        let cell_radius = (range / CELL_SIZE).ceil() as i32;

        for dx in -cell_radius..=cell_radius {
            for dz in -cell_radius..=cell_radius {
                let cell = (actor_cell.0 + dx, actor_cell.1 + dz);
                if let Some(indices) = grid.get(&cell) {
                    for &idx in indices {
                        let (target, interactable, target_pos) = &interactables[idx];
                        if actor == *target || !interactable.enabled {
                            continue;
                        }

                        let allowed_range = interactor.range.min(interactable.range).max(0.0);
                        let distance = actor_pos.distance(*target_pos);
                        if distance > allowed_range {
                            continue;
                        }

                        let replace = best
                            .as_ref()
                            .is_none_or(|(_, _, best_distance, best_interactable)| {
                                interactable.priority > best_interactable.priority
                                    || (interactable.priority == best_interactable.priority
                                        && distance < *best_distance)
                            });
                        if replace {
                            best = Some((actor, *target, distance, interactable.clone()));
                        }
                    }
                }
            }
        }
    }

    let resolved = best
        .map(
            |(actor, target, distance, interactable)| InteractionTarget {
                actor: Some(actor),
                target: Some(target),
                distance,
                prompt: Some(interactable.prompt),
                kind: Some(interactable.kind),
            },
        )
        .unwrap_or_default();

    world.insert_resource(resolved);
}

/// Emit an [`InteractionEvent`] when the current intent activates a target.
pub fn interaction_dispatch_system(world: &mut World) {
    let interact_pressed = world
        .resource::<PlayerIntent>()
        .is_some_and(|intent| intent.interact_pressed);
    if !interact_pressed {
        return;
    }

    let event = world.resource::<InteractionTarget>().and_then(|selection| {
        Some(InteractionEvent {
            actor: selection.actor?,
            target: selection.target?,
            kind: selection.kind.clone().unwrap_or_default(),
        })
    });

    if let Some(event) = event {
        world.send_event(event);
    }
}

/// Clear frame-local intent after gameplay systems have consumed it.
pub fn clear_player_intent_system(world: &mut World) {
    if let Some(intent) = world.resource_mut::<PlayerIntent>() {
        intent.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn spawn_at(world: &mut World, name: &str, position: Vec3) -> Entity {
        let entity = world.spawn(Transform::from_translation(position));
        world.insert(entity, crate::selection::Selectable::default());
        let _ = name;
        entity
    }

    #[test]
    fn target_system_selects_nearest_in_range() {
        let mut world = World::new();
        init_interaction_system(&mut world);

        let actor = spawn_at(&mut world, "actor", Vec3::ZERO);
        world.insert(actor, Interactor { range: 3.0 });

        let near = spawn_at(&mut world, "near", Vec3::new(1.0, 0.0, 0.0));
        world.insert(near, Interactable::new("Open", InteractionKind::Use));

        let far = spawn_at(&mut world, "far", Vec3::new(2.0, 0.0, 0.0));
        world.insert(far, Interactable::new("Take", InteractionKind::Pickup));

        interaction_target_system(&mut world);

        let target = world.resource::<InteractionTarget>().unwrap();
        assert_eq!(target.actor, Some(actor));
        assert_eq!(target.target, Some(near));
        assert_eq!(target.prompt.as_deref(), Some("Open"));
    }

    #[test]
    fn target_system_prefers_priority_over_distance() {
        let mut world = World::new();
        init_interaction_system(&mut world);

        let actor = spawn_at(&mut world, "actor", Vec3::ZERO);
        world.insert(actor, Interactor { range: 5.0 });

        let near = spawn_at(&mut world, "near", Vec3::new(1.0, 0.0, 0.0));
        world.insert(near, Interactable::new("Open", InteractionKind::Use));

        let important = spawn_at(&mut world, "important", Vec3::new(2.0, 0.0, 0.0));
        world.insert(
            important,
            Interactable::new("Talk", InteractionKind::Talk).with_priority(10),
        );

        interaction_target_system(&mut world);

        let target = world.resource::<InteractionTarget>().unwrap();
        assert_eq!(target.target, Some(important));
        assert_eq!(target.prompt.as_deref(), Some("Talk"));
    }

    #[test]
    fn dispatch_system_emits_interaction_event() {
        let mut world = World::new();
        init_interaction_system(&mut world);

        let actor = spawn_at(&mut world, "actor", Vec3::ZERO);
        world.insert(actor, Interactor { range: 3.0 });
        let target = spawn_at(&mut world, "target", Vec3::new(1.0, 0.0, 0.0));
        world.insert(target, Interactable::new("Take", InteractionKind::Pickup));
        world
            .resource_mut::<PlayerIntent>()
            .unwrap()
            .interact_pressed = true;

        interaction_target_system(&mut world);
        interaction_dispatch_system(&mut world);

        let events = world.events::<InteractionEvent>().unwrap();
        let emitted = events.iter().next().unwrap();
        assert_eq!(
            emitted,
            &InteractionEvent {
                actor,
                target,
                kind: InteractionKind::Pickup,
            }
        );
    }

    #[test]
    fn disabled_or_out_of_range_targets_are_ignored() {
        let mut world = World::new();
        init_interaction_system(&mut world);

        let actor = spawn_at(&mut world, "actor", Vec3::ZERO);
        world.insert(actor, Interactor { range: 1.0 });

        let disabled = spawn_at(&mut world, "disabled", Vec3::new(0.5, 0.0, 0.0));
        world.insert(
            disabled,
            Interactable {
                enabled: false,
                ..Interactable::new("Nope", InteractionKind::Use)
            },
        );

        let far = spawn_at(&mut world, "far", Vec3::new(2.0, 0.0, 0.0));
        world.insert(far, Interactable::new("Far", InteractionKind::Use));

        interaction_target_system(&mut world);

        assert!(!world.resource::<InteractionTarget>().unwrap().is_some());
    }

    #[test]
    fn target_system_uses_preferred_interaction_actor() {
        let mut world = World::new();
        init_interaction_system(&mut world);

        let player = spawn_at(&mut world, "player", Vec3::ZERO);
        world.insert(player, Interactor { range: 3.0 });
        world.insert_resource(InteractionActor::new(player));

        let npc = spawn_at(&mut world, "npc", Vec3::new(10.0, 0.0, 0.0));
        world.insert(npc, Interactor { range: 3.0 });

        let player_target = spawn_at(&mut world, "player target", Vec3::new(1.0, 0.0, 0.0));
        world.insert(
            player_target,
            Interactable::new("Use", InteractionKind::Use),
        );

        let npc_target = spawn_at(&mut world, "npc target", Vec3::new(10.5, 0.0, 0.0));
        world.insert(
            npc_target,
            Interactable::new("Talk", InteractionKind::Talk).with_priority(100),
        );

        interaction_target_system(&mut world);

        let target = world.resource::<InteractionTarget>().unwrap();
        assert_eq!(target.actor, Some(player));
        assert_eq!(target.target, Some(player_target));
    }
}
