//! Time resource for tracking frame timing.

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Global time resource, updated each frame.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Time {
    /// Time elapsed since last frame.
    #[serde(skip)]
    delta: Duration,
    /// Total time elapsed since engine start.
    #[serde(skip)]
    elapsed: Duration,
    /// Fixed timestep for physics (default 1/60).
    fixed_timestep: Duration,
    /// Frame count since engine start.
    frame_count: u64,
    /// Time scale (1.0 = normal, 0.0 = paused).
    time_scale: f64,
    /// Startup instant.
    #[serde(skip)]
    startup: Option<Instant>,
    /// Last frame instant.
    #[serde(skip)]
    last_frame: Option<Instant>,
}

impl Default for Time {
    fn default() -> Self {
        Self {
            delta: Duration::ZERO,
            elapsed: Duration::ZERO,
            fixed_timestep: Duration::from_secs_f64(1.0 / 60.0),
            frame_count: 0,
            time_scale: 1.0,
            startup: None,
            last_frame: None,
        }
    }
}

impl Time {
    pub fn new() -> Self {
        Self::default()
    }

    /// Call at the start of each frame to update timing.
    pub fn update(&mut self) {
        let now = Instant::now();
        if let Some(last) = self.last_frame {
            self.delta = (now - last).min(std::time::Duration::from_secs_f64(0.1));
        }
        if self.startup.is_none() {
            self.startup = Some(now);
        }
        if let Some(startup) = self.startup {
            self.elapsed = now - startup;
        }
        self.last_frame = Some(now);
        self.frame_count += 1;
    }

    /// Delta time in seconds (scaled by time_scale).
    pub fn delta_seconds(&self) -> f32 {
        (self.delta.as_secs_f64() * self.time_scale) as f32
    }

    /// Raw delta time in seconds (ignores time_scale).
    pub fn raw_delta_seconds(&self) -> f32 {
        self.delta.as_secs_f32()
    }

    /// Total elapsed time since startup.
    pub fn elapsed_seconds(&self) -> f64 {
        self.elapsed.as_secs_f64()
    }

    /// Fixed timestep duration.
    pub fn fixed_timestep(&self) -> Duration {
        self.fixed_timestep
    }

    /// Current frame count.
    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    /// Get/set time scale.
    pub fn time_scale(&self) -> f64 {
        self.time_scale
    }

    pub fn set_time_scale(&mut self, scale: f64) {
        self.time_scale = scale.max(0.0);
    }

    /// Override the delta for this frame. Used by `App::step` / `FixedDt` to
    /// make the simulation deterministic without relying on wall-clock timing.
    pub fn set_delta_seconds(&mut self, dt: f32) {
        self.delta = Duration::from_secs_f64(dt as f64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_is_capped_at_100ms() {
        use std::thread;
        let mut time = Time::new();
        // First update establishes last_frame — no delta yet.
        time.update();
        // Simulate a long stall.
        thread::sleep(std::time::Duration::from_millis(250));
        time.update();
        // Delta must be capped, regardless of real elapsed time.
        assert!(
            time.delta_seconds() <= 0.1 + 1e-6,
            "delta_seconds() was {} — should be capped at 0.1",
            time.delta_seconds()
        );
    }
}
