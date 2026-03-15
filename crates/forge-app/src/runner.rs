//! Runner trait for driving the main application loop.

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
