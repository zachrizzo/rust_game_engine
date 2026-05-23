//! Attack component + damage events. Pure data — wiring systems live in the
//! consumer (editor play mode / example / game binary) because they need to
//! interleave with physics and pathfinding schedules.

use forge_ecs::{Component, Entity};
use serde::{Deserialize, Serialize};

/// Armed attacker. `last_fired` is engine-time of the most recent shot, used
/// by the attack system to enforce `cooldown`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Attack {
    pub range: f32,
    pub damage: f32,
    pub cooldown: f32,
    pub last_fired: f32,
}

impl Component for Attack {}

impl Attack {
    pub fn new(range: f32, damage: f32, cooldown: f32) -> Self {
        Self {
            range,
            damage,
            cooldown,
            last_fired: f32::NEG_INFINITY,
        }
    }

    pub fn ready(&self, now: f32) -> bool {
        now - self.last_fired >= self.cooldown
    }
}

/// Deferred damage event. Emit from gameplay systems; consumed by a dedicated
/// damage-application system in the main schedule so death handling is atomic.
///
/// Not serialized: `target` / `source` are runtime entity handles.
#[derive(Debug, Clone, Copy)]
pub struct DamageEvent {
    pub target: Entity,
    pub amount: f32,
    pub source: Option<Entity>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooldown_gates_firing() {
        let mut a = Attack::new(10.0, 5.0, 1.0);
        assert!(a.ready(0.0));
        a.last_fired = 0.5;
        assert!(!a.ready(1.0));
        assert!(a.ready(1.5));
    }
}
