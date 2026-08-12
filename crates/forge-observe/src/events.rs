use serde::{Deserialize, Serialize};

/// Typed gameplay events emitted by systems and consumed by AI agents via the
/// CLI observability dump (`observe_dump` → `--observe`) and `EventBuffer::since_tick`.
/// Distinct from `tracing` log lines — these are structured and queryable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GameplayEvent {
    Collision { tick: u64, a: u32, b: u32 },
    Damage    { tick: u64, target: u32, amount: f32, source: Option<u32> },
    Death     { tick: u64, entity: u32 },
    Spawn     { tick: u64, entity: u32, archetype: String },
    Despawn   { tick: u64, entity: u32 },
    Score     { tick: u64, value: i32 },
    Win       { tick: u64 },
    Lose      { tick: u64 },
    SceneLoad { tick: u64, path: String },
    AssetReload { tick: u64, path: String },
    /// Open-ended, structured event for game-specific telemetry the fixed
    /// variants don't cover (e.g. combat hits with angle/impact, voxel edits,
    /// orders). `kind` is a stable string discriminator; `data` is arbitrary JSON.
    Detail {
        tick: u64,
        kind: String,
        data: serde_json::Value,
    },
}

impl GameplayEvent {
    pub fn tick(&self) -> u64 {
        match self {
            Self::Collision { tick, .. } | Self::Damage { tick, .. }
            | Self::Death { tick, .. } | Self::Spawn { tick, .. }
            | Self::Despawn { tick, .. } | Self::Score { tick, .. }
            | Self::Win { tick } | Self::Lose { tick }
            | Self::SceneLoad { tick, .. } | Self::AssetReload { tick, .. }
            | Self::Detail { tick, .. } => *tick,
        }
    }
}

/// Emit a structured [`GameplayEvent::Detail`] into the world's [`EventBuffer`],
/// stamping the current `SimulationTick`. No-op if no `EventBuffer` resource
/// exists. This is the ergonomic entry point for gameplay systems producing
/// agent-readable telemetry.
pub fn emit(world: &mut forge_ecs::World, kind: &str, data: serde_json::Value) {
    let tick = world
        .resource::<forge_core::SimulationTick>()
        .map(|t| t.0)
        .unwrap_or(0);
    if let Some(buf) = world.resource_mut::<EventBuffer>() {
        buf.push(GameplayEvent::Detail {
            tick,
            kind: kind.to_string(),
            data,
        });
    }
}

/// Ring buffer of gameplay events. Fixed capacity 1024; oldest drop first.
/// Stored as an ECS resource.
#[derive(Debug, Clone)]
pub struct EventBuffer {
    events: std::collections::VecDeque<GameplayEvent>,
    capacity: usize,
}

impl Default for EventBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBuffer {
    pub fn new() -> Self { Self::with_capacity(1024) }
    pub fn with_capacity(cap: usize) -> Self {
        Self { events: std::collections::VecDeque::with_capacity(cap), capacity: cap }
    }
    pub fn push(&mut self, ev: GameplayEvent) {
        if self.events.len() == self.capacity { self.events.pop_front(); }
        self.events.push_back(ev);
    }
    pub fn since_tick(&self, tick: u64) -> Vec<GameplayEvent> {
        self.events.iter().filter(|e| e.tick() > tick).cloned().collect()
    }
    pub fn clear(&mut self) { self.events.clear(); }
    pub fn len(&self) -> usize { self.events.len() }
    pub fn is_empty(&self) -> bool { self.events.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_rotates_at_capacity() {
        let mut buf = EventBuffer::with_capacity(3);
        buf.push(GameplayEvent::Win { tick: 1 });
        buf.push(GameplayEvent::Win { tick: 2 });
        buf.push(GameplayEvent::Win { tick: 3 });
        // At capacity — pushing a fourth should evict tick 1
        buf.push(GameplayEvent::Win { tick: 4 });
        assert_eq!(buf.len(), 3);
        assert_eq!(buf.events.front().unwrap().tick(), 2);
    }

    #[test]
    fn since_tick_filters_correctly() {
        let mut buf = EventBuffer::new();
        buf.push(GameplayEvent::Score { tick: 5, value: 10 });
        buf.push(GameplayEvent::Score { tick: 10, value: 20 });
        buf.push(GameplayEvent::Score { tick: 15, value: 30 });
        let after_8 = buf.since_tick(8);
        assert_eq!(after_8.len(), 2);
        assert_eq!(after_8[0].tick(), 10);
        assert_eq!(after_8[1].tick(), 15);
    }

    #[test]
    fn since_tick_empty_when_all_old() {
        let mut buf = EventBuffer::new();
        buf.push(GameplayEvent::Death { tick: 1, entity: 42 });
        let result = buf.since_tick(100);
        assert!(result.is_empty());
    }
}
