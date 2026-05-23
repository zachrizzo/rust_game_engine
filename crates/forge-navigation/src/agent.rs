//! Path-following navigation agent component.

use forge_ecs::Component;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// A unit that follows a precomputed path. `path` is a sequence of world-space
/// waypoints (cell centers from A* typically). `index` is the next waypoint.
///
/// Steering / movement systems are intentionally not included here — they need
/// to integrate with the engine's physics schedule and live in the consumer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavAgent {
    /// Maximum world-units/sec.
    pub speed: f32,
    /// Separation radius used by steering to avoid overlap.
    pub radius: f32,
    /// Waypoint sequence; `index` points at the next unreached waypoint.
    pub path: Vec<Vec3>,
    pub index: usize,
    /// Seconds remaining before the unit is allowed to re-plan. Repathing is
    /// expensive; throttle per-agent to avoid every agent re-planning every tick.
    pub repath_cooldown: f32,
    /// Distance (world units) at which a waypoint is considered reached.
    pub arrive_threshold: f32,
}

impl Component for NavAgent {}

impl NavAgent {
    pub fn new(speed: f32, radius: f32) -> Self {
        Self {
            speed,
            radius,
            path: Vec::new(),
            index: 0,
            repath_cooldown: 0.0,
            arrive_threshold: 0.3,
        }
    }

    pub fn set_path(&mut self, path: Vec<Vec3>) {
        self.path = path;
        self.index = 0;
    }

    pub fn is_idle(&self) -> bool {
        self.index >= self.path.len()
    }

    pub fn current_waypoint(&self) -> Option<Vec3> {
        self.path.get(self.index).copied()
    }

    /// Advance `index` if the agent has reached the current waypoint. Returns
    /// `true` if the agent has reached the end of its path.
    pub fn advance_if_arrived(&mut self, position: Vec3) -> bool {
        while let Some(wp) = self.current_waypoint() {
            if (wp - position).length() <= self.arrive_threshold {
                self.index += 1;
            } else {
                break;
            }
        }
        self.is_idle()
    }

    pub fn clear_path(&mut self) {
        self.path.clear();
        self.index = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advance_skips_reached_waypoints() {
        let mut agent = NavAgent::new(5.0, 0.5);
        agent.arrive_threshold = 0.3;
        agent.set_path(vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
        ]);
        // Near waypoint 0, then near waypoint 1 — advances sequentially.
        agent.advance_if_arrived(Vec3::new(0.1, 0.0, 0.0));
        assert_eq!(agent.index, 1);
        agent.advance_if_arrived(Vec3::new(1.05, 0.0, 0.0));
        assert_eq!(agent.index, 2);
        assert_eq!(agent.current_waypoint(), Some(Vec3::new(2.0, 0.0, 0.0)));
    }

    #[test]
    fn idle_when_path_exhausted() {
        let mut agent = NavAgent::new(5.0, 0.5);
        agent.set_path(vec![Vec3::ZERO]);
        agent.advance_if_arrived(Vec3::new(0.01, 0.0, 0.0));
        assert!(agent.is_idle());
    }
}
