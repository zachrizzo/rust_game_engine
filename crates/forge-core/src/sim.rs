//! Simulation primitives shared by the editor, standalone runner, MCP server,
//! and any consumer that needs to reason about play state, tick count,
//! or fixed-step replay.

use serde::{Deserialize, Serialize};

/// Whether the engine is currently driving gameplay updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PlayMode {
    #[default]
    Editing,
    Playing,
    Paused,
}

/// Editor-agnostic play state. Holds the current mode and a snapshot of
/// the world taken on enter_play() so exit_play() can restore.
#[derive(Debug, Default)]
pub struct PlayModeState {
    pub mode: PlayMode,
    /// RON snapshot captured when entering play mode.
    pub snapshot: Option<String>,
}

/// Monotonic simulation tick — increments **once per App::update() invocation
/// while PlayMode::Playing**. Frozen during Editing and Paused. AI agents
/// observe this to verify frames advanced.
#[derive(Debug, Default, Clone, Copy)]
pub struct SimulationTick(pub u64);

/// Global time-scale multiplier. 1.0 = realtime. Applied to delta-time before
/// being fed to physics / scripts / animation.
#[derive(Debug, Clone, Copy)]
pub struct TimeScale(pub f32);

impl Default for TimeScale {
    fn default() -> Self {
        Self(1.0)
    }
}

/// Optional fixed delta-time override. When `Some(dt)`, `App::update` uses
/// exactly `dt` seconds regardless of wall-clock — required for deterministic
/// replay and AI test smoke tests.
#[derive(Debug, Default, Clone, Copy)]
pub struct FixedDt(pub Option<f32>);

/// Request counter used by the MCP `forge_step` tool. The engine's `App::update`
/// loop decrements this by 1 each iteration (while > 0) and runs an update even
/// if the sim is paused, advancing `SimulationTick` exactly the requested number
/// of frames. Set by the MCP executor; consumed by `App::update`.
#[derive(Debug, Default, Clone, Copy)]
pub struct AppStepRequest(pub u32);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_mode_default_is_editing() {
        assert_eq!(PlayMode::default(), PlayMode::Editing);
    }

    #[test]
    fn time_scale_default_is_one() {
        assert!((TimeScale::default().0 - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn simulation_tick_default_is_zero() {
        assert_eq!(SimulationTick::default().0, 0);
    }

    #[test]
    fn fixed_dt_default_is_none() {
        assert!(FixedDt::default().0.is_none());
    }

    #[test]
    fn play_mode_state_default() {
        let s = PlayModeState::default();
        assert_eq!(s.mode, PlayMode::Editing);
        assert!(s.snapshot.is_none());
    }
}
