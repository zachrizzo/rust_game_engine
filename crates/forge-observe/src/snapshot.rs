use serde::{Deserialize, Serialize};

/// Compact, token-efficient game state snapshot. ~400 bytes JSON.
///
/// Includes the simulation tick (the agent's ground-truth that frames
/// actually advanced), the active play mode + time scale, the player
/// (if any — RTS games may set this to None), the active camera,
/// and selection state for RTS contexts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Observation {
    pub tick: u64,
    pub sim_time: f32,
    pub real_time: f32,
    pub play_mode: String,         // "Editing"|"Playing"|"Paused"
    pub time_scale: f32,
    pub player: Option<PlayerState>,
    pub camera: CameraState,
    pub selection: Vec<u32>,       // entity ids (RTS)
    pub entities_visible: u32,
    pub recent_events: u32,        // count since last observe (delta source-of-truth)
    pub flags: Flags,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerState {
    pub entity: u32,
    pub name: String,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub grounded: bool,
    pub health: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CameraState {
    pub pos: [f32; 3],
    pub fwd: [f32; 3],
    pub mode: String, // "FirstPerson"|"ThirdPerson"|"TopDown"
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Flags {
    pub win: bool,
    pub lose: bool,
    pub score: i32,
}

/// Delta-only observation. ~80 bytes idle when most fields are unchanged.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ObservationDiff {
    pub from_tick: u64,
    pub to_tick: u64,
    /// Position delta if |Δ| > epsilon (0.001 m), else None.
    pub player_pos_delta: Option<[f32; 3]>,
    pub player_vel_delta: Option<[f32; 3]>,
    pub events_since: u32,
    pub selection_changed: bool,
    pub play_mode_changed: bool,
}

impl Observation {
    pub fn diff(&self, prior_tick: u64, prior: &Observation) -> ObservationDiff {
        let eps = 0.001;
        let player_pos_delta = match (&self.player, &prior.player) {
            (Some(a), Some(b)) => {
                let d = [a.pos[0]-b.pos[0], a.pos[1]-b.pos[1], a.pos[2]-b.pos[2]];
                if d[0].abs() + d[1].abs() + d[2].abs() > eps { Some(d) } else { None }
            }
            _ => None,
        };
        let player_vel_delta = match (&self.player, &prior.player) {
            (Some(a), Some(b)) => {
                let d = [a.vel[0]-b.vel[0], a.vel[1]-b.vel[1], a.vel[2]-b.vel[2]];
                if d[0].abs() + d[1].abs() + d[2].abs() > eps { Some(d) } else { None }
            }
            _ => None,
        };
        ObservationDiff {
            from_tick: prior_tick,
            to_tick: self.tick,
            player_pos_delta,
            player_vel_delta,
            events_since: self.recent_events,
            selection_changed: self.selection != prior.selection,
            play_mode_changed: self.play_mode != prior.play_mode,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_obs_with_pos(tick: u64, pos: [f32; 3]) -> Observation {
        Observation {
            tick,
            player: Some(PlayerState {
                entity: 1,
                name: "player".into(),
                pos,
                vel: [0.0; 3],
                yaw: 0.0,
                pitch: 0.0,
                grounded: true,
                health: Some(100.0),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn diff_no_movement_returns_none() {
        let prior = make_obs_with_pos(0, [1.0, 0.0, 0.0]);
        let current = make_obs_with_pos(1, [1.0, 0.0, 0.0]);
        let diff = current.diff(0, &prior);
        assert!(diff.player_pos_delta.is_none());
        assert!(diff.player_vel_delta.is_none());
    }

    #[test]
    fn diff_movement_above_epsilon_returns_some() {
        let prior = make_obs_with_pos(0, [0.0, 0.0, 0.0]);
        let current = make_obs_with_pos(5, [1.0, 0.0, 0.0]);
        let diff = current.diff(0, &prior);
        assert_eq!(diff.player_pos_delta, Some([1.0, 0.0, 0.0]));
        assert_eq!(diff.from_tick, 0);
        assert_eq!(diff.to_tick, 5);
    }

    #[test]
    fn diff_play_mode_changed_flag() {
        let prior = Observation { play_mode: "Paused".into(), ..Default::default() };
        let current = Observation { play_mode: "Playing".into(), ..Default::default() };
        let diff = current.diff(0, &prior);
        assert!(diff.play_mode_changed);
    }
}
