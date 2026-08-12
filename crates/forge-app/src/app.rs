//! The App — high-level builder for constructing and running a Forge engine application.

use forge_core::{AppStepRequest, FixedDt, PlayMode, PlayModeState, SimulationTick, Time, TimeScale};
use forge_ecs::system::into_boxed_system;
use forge_ecs::{BoxedSystem, IntoSystem, Schedule, World};
use forge_observe::system::{init_observation, observation_update_system};

use crate::plugin::{Plugin, PluginGroup};
use crate::runner::{DefaultRunner, Runner};

/// Marker resource: when inserted, the app will exit on the next update.
pub struct AppExit;

/// The main application struct.
///
/// Use the builder pattern to add plugins, systems, resources, and events,
/// then call [`App::run`] to start the main loop.
pub struct App {
    /// The ECS world.
    world: World,
    /// The system schedule.
    schedule: Schedule,
    /// Startup systems to run exactly once.
    startup_systems: Vec<BoxedSystem>,
    /// Whether startup systems have already run.
    startup_ran: bool,
    /// Whether the app has been requested to exit.
    exit_requested: bool,
    /// Names of plugins that have been added (to prevent double-add).
    plugin_names: Vec<String>,
}

impl App {
    /// Creates a new App with the default schedule stages and a `Time` resource.
    pub fn new() -> Self {
        let mut world = World::new();
        world.insert_resource(Time::new());
        world.insert_resource(SimulationTick::default());
        world.insert_resource(TimeScale::default());
        world.insert_resource(FixedDt::default());
        world.insert_resource(PlayModeState::default());
        world.insert_resource(AppStepRequest::default());
        // Insert the observation snapshot resource so AI agents can query game state.
        init_observation(&mut world);
        // Install the general engine-wide observability layer by default: a
        // component-state registry (Transform pre-registered), per-tick
        // WorldObservation + diff snapshots, a visual-manifest registry, and the
        // structured EventBuffer. Every game gets full headless observability for
        // free; crates/games register their own components & manifests on top.
        forge_observe::ForgeObservePlugin.build(&mut world);

        let mut schedule = Schedule::new();
        // Register the observation producer in POST_UPDATE so it runs after physics and gameplay.
        schedule.add_system_to_stage(
            forge_ecs::stage_label::POST_UPDATE,
            observation_update_system,
        );
        // General world-observation producer, also in POST_UPDATE.
        forge_observe::add_forge_observe_systems(&mut schedule);

        Self {
            world,
            schedule,
            startup_systems: Vec::new(),
            startup_ran: false,
            exit_requested: false,
            plugin_names: Vec::new(),
        }
    }

    // ── Plugin management ──

    /// Adds a plugin to the app. Panics if the same plugin type is added twice.
    pub fn add_plugin<P: Plugin>(&mut self, plugin: P) -> &mut Self {
        let name = plugin.name().to_string();
        if self.plugin_names.contains(&name) {
            tracing::warn!("Plugin '{}' already added, skipping", name);
            return self;
        }
        self.plugin_names.push(name);
        plugin.build(self);
        self
    }

    /// Adds a group of plugins.
    pub fn add_plugins<G: PluginGroup>(&mut self, group: G) -> &mut Self {
        let plugins = group.build();
        for plugin in plugins {
            let name = plugin.name().to_string();
            if self.plugin_names.contains(&name) {
                tracing::warn!("Plugin '{}' already added, skipping", name);
                continue;
            }
            self.plugin_names.push(name);
            plugin.build(self);
        }
        self
    }

    // ── System registration ──

    /// Adds a system to the default Update stage.
    pub fn add_system<P>(&mut self, system: impl IntoSystem<P>) -> &mut Self {
        self.schedule.add_system(system);
        self
    }

    /// Adds a system to a named stage.
    pub fn add_system_to_stage<P>(
        &mut self,
        stage_name: &str,
        system: impl IntoSystem<P>,
    ) -> &mut Self {
        self.schedule.add_system_to_stage(stage_name, system);
        self
    }

    /// Adds a startup system that runs exactly once on the first update.
    pub fn add_startup_system<P>(&mut self, system: impl IntoSystem<P>) -> &mut Self {
        self.startup_systems.push(into_boxed_system(system));
        self
    }

    // ── Resource management ──

    /// Inserts a resource into the world.
    pub fn insert_resource<T: Send + Sync + 'static>(&mut self, value: T) -> &mut Self {
        self.world.insert_resource(value);
        self
    }

    /// Registers an event type.
    pub fn add_event<T: Send + Sync + 'static>(&mut self) -> &mut Self {
        self.world.add_event::<T>();
        self
    }

    // ── Execution ──

    /// Performs one tick: updates time, runs the schedule, checks for exit.
    pub fn update(&mut self) {
        // Advance event buffers before systems run so events from the previous
        // frame remain readable while older events expire.
        self.world.update_events();

        // Update the Time resource (establishes wall-clock delta).
        if let Some(time) = self.world.resource_mut::<Time>() {
            time.update();
        }

        // Apply TimeScale to the Time resource.
        let time_scale = self
            .world
            .resource::<TimeScale>()
            .copied()
            .unwrap_or_default();
        if let Some(time) = self.world.resource_mut::<Time>() {
            time.set_time_scale(time_scale.0 as f64);
        }

        // If FixedDt is set, override the wall-clock delta.
        let fixed_dt = self
            .world
            .resource::<FixedDt>()
            .copied()
            .unwrap_or_default();
        if let Some(dt) = fixed_dt.0 {
            if let Some(time) = self.world.resource_mut::<Time>() {
                time.set_delta_seconds(dt);
            }
        }

        if !self.startup_ran {
            for system in &mut self.startup_systems {
                system.run(&mut self.world);
            }
            self.startup_systems.clear();
            self.startup_ran = true;
        }

        // Run all systems in the schedule.
        self.schedule.run(&mut self.world);

        // Consume one step from AppStepRequest if pending (MCP forge_step tool).
        // When a step is pending, tick advances regardless of PlayMode — this
        // allows frame-stepping while paused.
        let step_pending = self
            .world
            .resource_mut::<AppStepRequest>()
            .map(|req| {
                if req.0 > 0 {
                    req.0 -= 1;
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);

        // Increment SimulationTick once per update while Playing, or when a
        // step was explicitly requested via AppStepRequest.
        let is_playing = self
            .world
            .resource::<PlayModeState>()
            .map(|s| s.mode == PlayMode::Playing)
            .unwrap_or(false);
        if is_playing || step_pending {
            if let Some(tick) = self.world.resource_mut::<SimulationTick>() {
                tick.0 += 1;
            }
        }

        // Check if an AppExit marker was inserted.
        if self.world.has_resource::<AppExit>() {
            self.exit_requested = true;
        }
    }

    /// Advance the simulation exactly `frames` ticks ignoring wall-clock.
    /// Used by AI test harnesses and MCP frame-stepping. Calls
    /// `self.update()` `frames` times with FixedDt forced to 1/60 unless
    /// the caller has already set it.
    pub fn step(&mut self, frames: u32) {
        // Use caller's FixedDt if already set; otherwise force 1/60.
        let prior = self
            .world
            .resource::<FixedDt>()
            .copied()
            .unwrap_or_default();
        let forced = prior.0.is_none();
        if forced {
            self.world.insert_resource(FixedDt(Some(1.0 / 60.0)));
        }

        for _ in 0..frames {
            self.update();
        }

        // Restore prior state (remove forced override).
        if forced {
            self.world.insert_resource(prior);
        }
    }

    /// Runs the app with the default runner (infinite loop).
    ///
    /// This consumes the App.
    pub fn run(self) -> ! {
        let mut runner = DefaultRunner;
        runner.run(self);
    }

    /// Runs the app with a custom runner.
    pub fn run_with(self, mut runner: impl Runner) -> ! {
        runner.run(self);
    }

    /// Returns whether the app has been requested to exit.
    pub fn should_exit(&self) -> bool {
        self.exit_requested
    }

    /// Requests the app to exit.
    pub fn request_exit(&mut self) {
        self.exit_requested = true;
    }

    // ── Accessors ──

    /// Returns a reference to the world.
    pub fn world(&self) -> &World {
        &self.world
    }

    /// Returns a mutable reference to the world.
    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    /// Returns a reference to the schedule.
    pub fn schedule(&self) -> &Schedule {
        &self.schedule
    }

    /// Returns a mutable reference to the schedule.
    pub fn schedule_mut(&mut self) -> &mut Schedule {
        &mut self.schedule
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::Plugin;
    use forge_ecs::stage_label;

    #[test]
    fn test_app_new_has_time() {
        let app = App::new();
        assert!(app.world().resource::<Time>().is_some());
    }

    #[test]
    fn test_app_insert_resource() {
        let mut app = App::new();
        app.insert_resource(42u32);
        assert_eq!(app.world().resource::<u32>(), Some(&42));
    }

    #[test]
    fn test_app_add_system_runs() {
        let mut app = App::new();
        app.insert_resource(0u32);
        app.add_system(|world: &mut World| {
            *world.resource_mut::<u32>().unwrap() += 1;
        });

        app.update();
        assert_eq!(app.world().resource::<u32>(), Some(&1));
        app.update();
        assert_eq!(app.world().resource::<u32>(), Some(&2));
    }

    #[test]
    fn test_startup_system_runs_once() {
        let mut app = App::new();
        app.insert_resource(0u32);

        app.add_startup_system(|world: &mut World| {
            *world.resource_mut::<u32>().unwrap() += 100;
        });
        app.add_system(|world: &mut World| {
            *world.resource_mut::<u32>().unwrap() += 1;
        });

        app.update();
        assert_eq!(app.world().resource::<u32>(), Some(&101));

        app.update();
        assert_eq!(app.world().resource::<u32>(), Some(&102));
    }

    #[test]
    fn test_app_stage_ordering() {
        let mut app = App::new();
        app.insert_resource(Vec::<&'static str>::new());

        app.add_system_to_stage(stage_label::POST_UPDATE, |world: &mut World| {
            world.resource_mut::<Vec<&str>>().unwrap().push("post");
        });
        app.add_system_to_stage(stage_label::PRE_UPDATE, |world: &mut World| {
            world.resource_mut::<Vec<&str>>().unwrap().push("pre");
        });
        app.add_system(|world: &mut World| {
            world.resource_mut::<Vec<&str>>().unwrap().push("update");
        });

        app.update();

        let order = app.world().resource::<Vec<&str>>().unwrap();
        assert_eq!(*order, vec!["pre", "update", "post"]);
    }

    struct CounterPlugin;
    impl Plugin for CounterPlugin {
        fn build(&self, app: &mut App) {
            app.insert_resource(100u32);
            app.add_system(|world: &mut World| {
                *world.resource_mut::<u32>().unwrap() += 10;
            });
        }
    }

    #[test]
    fn test_plugin() {
        let mut app = App::new();
        app.add_plugin(CounterPlugin);

        assert_eq!(app.world().resource::<u32>(), Some(&100));
        app.update();
        assert_eq!(app.world().resource::<u32>(), Some(&110));
    }

    #[test]
    fn test_app_exit() {
        let mut app = App::new();
        assert!(!app.should_exit());

        app.add_system(|world: &mut World| {
            world.insert_resource(AppExit);
        });

        app.update();
        assert!(app.should_exit());
    }

    #[test]
    fn test_duplicate_plugin_skipped() {
        let mut app = App::new();
        app.add_plugin(CounterPlugin);
        app.add_plugin(CounterPlugin); // should be skipped

        // Only one system should have been added.
        app.update();
        assert_eq!(app.world().resource::<u32>(), Some(&110));
    }
}
