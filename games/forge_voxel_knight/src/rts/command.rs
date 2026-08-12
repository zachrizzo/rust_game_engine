//! RTS player command system — second increment.
//!
//! Right-click issues `Order::MoveTo` (or `Order::Attack` if a hostile soldier
//! is near the cursor) to all selected units.
//!
//! Projection: in this first-person game we don't have an RTS camera, so we
//! use the RTS camera fallback defaults (pivot=ZERO, alt=40, yaw=0) which
//! gives a rough but functional top-down unproject. Selection itself is
//! handled by `rts_selection_system`.

use forge_ecs::{Entity, QueryState, World};
use forge_gameplay::{
    Attack, CommandQueue, Faction, Order, controllers::rts::unproject_to_ground,
    selection::SelectionSet,
};
use forge_input::{InputState, MouseButton};
use forge_math::Transform;
use glam::{Vec2, Vec3};

use forge_gameplay::{FactionTable, Stance};

use super::PLAYER_FACTION;
use super::military::Soldier;

/// Player right-click: issue `Order::MoveTo` (or `Order::Attack` for hostile
/// soldiers under the cursor) to all selected player-faction soldiers.
pub fn player_command_system(world: &mut World) {
    if !super::super::is_running(world) {
        return;
    }

    let (rmb, mouse_pos) = {
        let Some(input) = world.resource::<InputState>() else {
            return;
        };
        if input.viewport_consumed() {
            return;
        }
        let (mx, my) = input.mouse_position();
        (
            input.mouse_just_pressed(MouseButton::Right),
            Vec2::new(mx as f32, my as f32),
        )
    };

    if !rmb {
        return;
    }

    // Use RTS camera fallback: top-down at altitude 40 above origin.
    // In FP mode this is approximate but usable.
    let pivot = Vec3::ZERO;
    let altitude = 40.0_f32;
    let yaw = 0.0_f32;
    let pitch = -std::f32::consts::FRAC_PI_4;

    // Screen → NDC (assumes 1280×720 viewport).
    let ndc = Vec2::new(mouse_pos.x / 1280.0 - 0.5, 0.5 - mouse_pos.y / 720.0);

    let ground_pt =
        unproject_to_ground(pivot, altitude, yaw, pitch, ndc, 60.0_f32.to_radians(), 0.0);

    // Collect selected player units.
    let selected: Vec<Entity> = {
        world
            .resource::<SelectionSet>()
            .map(|s| s.entities().to_vec())
            .unwrap_or_default()
            .into_iter()
            .filter(|&e| {
                world
                    .get::<Soldier>(e)
                    .map(|s| s.faction == PLAYER_FACTION)
                    .unwrap_or(false)
            })
            .collect()
    };

    if selected.is_empty() {
        return;
    }

    // Check if cursor is near a hostile soldier.
    let hostile_target = find_hostile_near(world, ground_pt, 2.0);

    match hostile_target {
        Some(enemy_entity) => {
            // Resolve enemy position before any mutable borrows.
            let enemy_pos = world
                .get::<Transform>(enemy_entity)
                .map(|t| t.translation)
                .unwrap_or(ground_pt);

            // Issue Attack order to selected units that have Attack.
            for entity in &selected {
                let has_attack = world.get::<Attack>(*entity).is_some();
                if has_attack {
                    if let Some(q) = world.get_mut::<CommandQueue>(*entity) {
                        q.replace(Order::Attack(enemy_entity));
                    }
                } else if let Some(q) = world.get_mut::<CommandQueue>(*entity) {
                    q.replace(Order::MoveTo(enemy_pos));
                }
            }
            forge_observe::emit(
                world,
                "unit_order",
                serde_json::json!({
                    "order": "attack",
                    "unit_count": selected.len(),
                    "target": enemy_entity.index(),
                    "target_pos": [enemy_pos.x, enemy_pos.y, enemy_pos.z],
                }),
            );
        }
        None => {
            // Formation move: spread in a grid.
            let count = selected.len() as i32;
            let cols = (count as f32).sqrt().ceil() as i32;
            let spacing = 2.0_f32;
            for (i, entity) in selected.iter().enumerate() {
                let row = i as i32 / cols;
                let col = i as i32 % cols;
                let offset = Vec3::new(
                    (col - cols / 2) as f32 * spacing,
                    0.0,
                    (row - (count + cols - 1) / cols / 2) as f32 * spacing,
                );
                let dest = ground_pt + offset;
                if let Some(q) = world.get_mut::<CommandQueue>(*entity) {
                    q.replace(Order::MoveTo(dest));
                }
            }
            forge_observe::emit(
                world,
                "unit_order",
                serde_json::json!({
                    "order": "move",
                    "unit_count": selected.len(),
                    "dest": [ground_pt.x, ground_pt.y, ground_pt.z],
                }),
            );
        }
    }
}

/// Find the nearest hostile `Soldier` (any faction that is Hostile to PLAYER_FACTION)
/// within `radius` world units of `point`.
fn find_hostile_near(world: &World, point: Vec3, radius: f32) -> Option<Entity> {
    // Use FactionTable to identify hostiles if available; fall back to "any non-player".
    let is_hostile = |other_faction: u16| -> bool {
        world
            .resource::<FactionTable>()
            .map(|ft| ft.stance(Faction(PLAYER_FACTION), Faction(other_faction)) == Stance::Hostile)
            .unwrap_or(other_faction != PLAYER_FACTION)
    };

    let mut q = QueryState::<(Entity, &Transform, &Soldier, &Faction)>::new(world);
    let candidates: Vec<(Entity, Vec3, u16)> = q
        .collect(world)
        .into_iter()
        .map(|(e, t, _s, f)| (e, t.translation, f.0))
        .collect();

    candidates
        .into_iter()
        .filter(|(_, pos, faction)| {
            is_hostile(*faction)
                && Vec3::new(pos.x - point.x, 0.0, pos.z - point.z).length() <= radius
        })
        .min_by(|(_, a, _), (_, b, _)| {
            let da = Vec3::new(a.x - point.x, 0.0, a.z - point.z).length();
            let db = Vec3::new(b.x - point.x, 0.0, b.z - point.z).length();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(e, _, _)| e)
}
