//! Runner trait for driving the main application loop.

use std::time::{Duration, Instant};

use crate::app::App;

/// Defines how the application's main loop is driven.
///
/// The default runner simply ticks the app in a loop until it signals exit.
/// Custom runners can integrate with windowing event loops (e.g. winit).
pub trait Runner: Send + Sync + 'static {
    /// Runs the application. Takes ownership of the App.
    fn run(&mut self, app: App) -> !;
}

/// A simple runner that calls `App::update()` in a loop.
pub struct DefaultRunner;

impl Runner for DefaultRunner {
    fn run(&mut self, mut app: App) -> ! {
        loop {
            if app.should_exit() {
                std::process::exit(0);
            }
            app.update();
        }
    }
}

/// Runs the App without a window at a fixed tick rate (default 60 Hz).
///
/// Drives `app.update()` at the configured `target_dt`, pacing with
/// `thread::sleep` to avoid burning CPU. Suitable for AI agent loops and CI.
///
/// `SimulationTick` is incremented by `App::update()` on every frame as long
/// as `PlayModeState.mode == PlayMode::Playing`.
///
/// # Stopping
/// - If `max_frames` is `Some(n)`, the runner exits after `n` frames.
/// - Otherwise it runs until `app.should_exit()` returns `true` or SIGINT.
pub struct HeadlessRunner {
    /// Wall-clock duration between ticks (default: 1/60 s).
    pub target_dt: Duration,
    /// Stop after this many frames. `None` = run until app signals exit.
    pub max_frames: Option<u64>,
}

impl Default for HeadlessRunner {
    fn default() -> Self {
        Self {
            target_dt: Duration::from_secs_f64(1.0 / 60.0),
            max_frames: None,
        }
    }
}

impl HeadlessRunner {
    /// Tick the app for up to `max_frames` frames (or until `app.should_exit()`)
    /// and **return** the App so callers can inspect resources afterward.
    ///
    /// This is the testable entry-point. The `Runner` trait impl delegates here
    /// and then terminates the process.
    pub fn run_returning(self, mut app: App) -> App {
        let dt = self.target_dt;
        let mut frames = 0u64;
        let mut last = Instant::now();

        loop {
            if app.should_exit() {
                break;
            }
            if let Some(max) = self.max_frames {
                if frames >= max {
                    break;
                }
            }

            // Pace to target_dt to avoid burning CPU.
            let now = Instant::now();
            let elapsed = now - last;
            if elapsed < dt {
                std::thread::sleep(dt - elapsed);
            }
            last = Instant::now();

            app.update();
            frames += 1;
        }

        app
    }
}

impl Runner for HeadlessRunner {
    fn run(&mut self, app: App) -> ! {
        let runner = HeadlessRunner {
            target_dt: self.target_dt,
            max_frames: self.max_frames,
        };
        runner.run_returning(app);
        std::process::exit(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::{PlayMode, PlayModeState, SimulationTick};

    #[test]
    fn headless_runner_ticks_simulation_tick_when_playing() {
        let mut app = App::new();

        // Set play mode to Playing so SimulationTick increments.
        app.insert_resource(PlayModeState {
            mode: PlayMode::Playing,
            snapshot: None,
        });

        let runner = HeadlessRunner {
            target_dt: Duration::ZERO, // no sleep in tests
            max_frames: Some(10),
        };

        let app = runner.run_returning(app);

        let tick = app.world().resource::<SimulationTick>().copied().unwrap();
        assert_eq!(
            tick.0, 10,
            "SimulationTick should advance to 10 after 10 frames of Playing"
        );
    }

    #[test]
    fn headless_runner_no_tick_when_editing() {
        let mut app = App::new();
        // Default PlayModeState is Editing — ticks must NOT advance.

        let runner = HeadlessRunner {
            target_dt: Duration::ZERO,
            max_frames: Some(5),
        };

        let app = runner.run_returning(app);

        let tick = app.world().resource::<SimulationTick>().copied().unwrap();
        assert_eq!(tick.0, 0, "SimulationTick must stay 0 when Editing");
    }
}
