//! RTS top-down controller. Filled in by workstream W4.
//! Will implement pan/zoom/rotate camera, selection, and click-to-move.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

/// RTS camera controller component.
///
/// Attach to an entity that acts as the RTS camera pivot.
/// Full implementation (pan/zoom/rotate + input system) is deferred to workstream W4.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RtsCameraController {
    pub pan_speed: f32,
    pub zoom_min: f32,
    pub zoom_max: f32,
    pub rotate_speed: f32,
}

impl Component for RtsCameraController {}

impl Default for RtsCameraController {
    fn default() -> Self {
        Self {
            pan_speed: 10.0,
            zoom_min: 5.0,
            zoom_max: 50.0,
            rotate_speed: 1.0,
        }
    }
}

/// Marker component for units controlled by the RTS player.
///
/// Attach to any unit entity that should receive move orders
/// from the RTS selection/command pipeline.
///
/// Full implementation (click-to-move, formation, pathfinding) is deferred to workstream W4.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RtsUnit {
    /// Index into the `FactionTable` for team assignment.
    pub faction: u32,
    pub move_speed: f32,
    pub selection_radius: f32,
}

impl Component for RtsUnit {}

impl Default for RtsUnit {
    fn default() -> Self {
        Self {
            faction: 0,
            move_speed: 4.0,
            selection_radius: 0.75,
        }
    }
}

/// Camera pan system for the RTS controller.
/// TODO(W4): Implement edge-scroll, WASD pan, and drag-pan input handling.
pub fn rts_camera_pan_system(_world: &mut forge_ecs::World) {
    // TODO(W4): read InputState, move camera pivot entity
}

/// Camera zoom system for the RTS controller.
/// TODO(W4): Implement mouse-wheel zoom with zoom_min/zoom_max clamping.
pub fn rts_camera_zoom_system(_world: &mut forge_ecs::World) {
    // TODO(W4): read scroll delta, adjust camera height
}

/// Click-to-move system for RTS units.
/// TODO(W4): Implement raycasting from cursor position to world plane, pathfinding dispatch.
pub fn rts_unit_move_system(_world: &mut forge_ecs::World) {
    // TODO(W4): process CommandQueue orders on RtsUnit entities
}
