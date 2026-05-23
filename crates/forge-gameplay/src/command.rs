//! Per-entity command queue and orders.

use std::collections::VecDeque;

use forge_ecs::{Component, Entity};
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// A build request for [`Order::Build`]. `prefab` is a string key resolved by
/// the caller (scene prefab registry, script id, etc.) — kept opaque so this
/// crate stays free of asset-pipeline deps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildRequest {
    pub prefab: String,
    pub site: Vec3,
}

/// A single command issued to an entity. Unit kinds that can't satisfy a
/// given order should skip it (e.g. a builder ignoring `Attack`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Order {
    /// Move to a world point.
    MoveTo(Vec3),
    /// Move toward a world point, engaging hostiles encountered en route.
    AttackMove(Vec3),
    /// Pursue and attack a specific entity.
    Attack(Entity),
    /// Gather from a resource node entity.
    Gather(Entity),
    /// Build a structure at a specific location.
    Build(BuildRequest),
    /// Stop at the current position and hold ground.
    Hold,
    /// Cancel the current order and clear the queue.
    Stop,
}

/// A FIFO queue of pending orders plus the currently-executing one.
///
/// Systems should:
/// 1. If `current` is `None`, pop from `queue` into `current`.
/// 2. While executing `current`, check for completion and set it back to `None`.
/// 3. Shift-clicking in UI typically appends; plain clicks typically replace.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CommandQueue {
    /// Runtime-only pending orders.
    ///
    /// Orders may reference live [`Entity`] handles, so saving them into scene
    /// files would make them stale after reload.
    #[serde(skip)]
    pub queue: VecDeque<Order>,
    /// Runtime-only in-flight order.
    #[serde(skip)]
    pub current: Option<Order>,
}

impl Component for CommandQueue {}

impl CommandQueue {
    pub fn push(&mut self, order: Order) {
        self.queue.push_back(order);
    }

    /// Replace the queue with a single order, cancelling anything in-flight.
    pub fn replace(&mut self, order: Order) {
        self.queue.clear();
        self.current = Some(order);
    }

    pub fn clear(&mut self) {
        self.queue.clear();
        self.current = None;
    }

    /// Advance the queue: if nothing is in flight, pop the next pending order.
    /// Returns a reference to the (possibly updated) current order, if any.
    pub fn advance(&mut self) -> Option<&Order> {
        if self.current.is_none() {
            self.current = self.queue.pop_front();
        }
        self.current.as_ref()
    }

    pub fn finish_current(&mut self) {
        self.current = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_cancels_queue_and_sets_current() {
        let mut q = CommandQueue::default();
        q.push(Order::MoveTo(Vec3::ZERO));
        q.push(Order::Hold);
        q.replace(Order::Stop);
        assert!(q.queue.is_empty());
        assert_eq!(q.current, Some(Order::Stop));
    }

    #[test]
    fn advance_pops_queue_when_idle() {
        let mut q = CommandQueue::default();
        q.push(Order::MoveTo(Vec3::new(1.0, 0.0, 0.0)));
        q.push(Order::MoveTo(Vec3::new(2.0, 0.0, 0.0)));

        assert_eq!(q.advance(), Some(&Order::MoveTo(Vec3::new(1.0, 0.0, 0.0))));
        q.finish_current();
        assert_eq!(q.advance(), Some(&Order::MoveTo(Vec3::new(2.0, 0.0, 0.0))));
        q.finish_current();
        assert!(q.advance().is_none());
    }

    #[test]
    fn command_queue_keeps_runtime_orders_out_of_ron() {
        let target = Entity::from_raw_parts(7, 2);
        let mut q = CommandQueue::default();
        q.current = Some(Order::Attack(target));
        q.push(Order::Build(BuildRequest {
            prefab: "barracks".into(),
            site: Vec3::new(4.0, 0.0, 8.0),
        }));

        let ron = ron::ser::to_string(&q).expect("serialize command queue");
        let decoded: CommandQueue = ron::from_str(&ron).expect("deserialize command queue");

        assert!(
            decoded.current.is_none(),
            "live entity-handle orders must not be persisted"
        );
        assert!(
            decoded.queue.is_empty(),
            "pending runtime orders must not be persisted"
        );
    }
}
