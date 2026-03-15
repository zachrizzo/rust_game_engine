//! Schedule — organizes systems into stages and runs them.

use crate::schedule::executor::SingleThreadedExecutor;
use crate::system::{BoxedSystem, IntoSystem, into_boxed_system};
use crate::world::World;

/// A named stage in the schedule.
pub struct Stage {
    name: String,
    systems: Vec<BoxedSystem>,
}

impl Stage {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            systems: Vec::new(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn add_system<P>(&mut self, system: impl IntoSystem<P>) {
        self.systems.push(into_boxed_system(system));
    }
}

/// Default stage labels.
pub mod stage_label {
    pub const FIRST: &str = "First";
    pub const PRE_UPDATE: &str = "PreUpdate";
    pub const UPDATE: &str = "Update";
    pub const POST_UPDATE: &str = "PostUpdate";
    pub const LAST: &str = "Last";
}

/// A schedule that organizes systems into ordered stages.
pub struct Schedule {
    stages: Vec<Stage>,
    executor: SingleThreadedExecutor,
}

impl Schedule {
    /// Creates a new schedule with the default stages.
    pub fn new() -> Self {
        Self {
            stages: vec![
                Stage::new(stage_label::FIRST),
                Stage::new(stage_label::PRE_UPDATE),
                Stage::new(stage_label::UPDATE),
                Stage::new(stage_label::POST_UPDATE),
                Stage::new(stage_label::LAST),
            ],
            executor: SingleThreadedExecutor::new(),
        }
    }

    /// Creates an empty schedule with no stages.
    pub fn empty() -> Self {
        Self {
            stages: Vec::new(),
            executor: SingleThreadedExecutor::new(),
        }
    }

    /// Adds a custom stage.
    pub fn add_stage(&mut self, name: impl Into<String>) -> &mut Self {
        self.stages.push(Stage::new(name));
        self
    }

    /// Adds a system to the named stage.
    pub fn add_system_to_stage<P>(
        &mut self,
        stage_name: &str,
        system: impl IntoSystem<P>,
    ) -> &mut Self {
        if let Some(stage) = self.stages.iter_mut().find(|s| s.name() == stage_name) {
            stage.add_system(system);
        } else {
            panic!("Stage '{}' not found in schedule", stage_name);
        }
        self
    }

    /// Adds a system to the default Update stage.
    pub fn add_system<P>(&mut self, system: impl IntoSystem<P>) -> &mut Self {
        self.add_system_to_stage(stage_label::UPDATE, system)
    }

    /// Runs all stages in order.
    pub fn run(&mut self, world: &mut World) {
        for stage in &mut self.stages {
            self.executor.run(&mut stage.systems, world);
        }
        // Advance change tick for the next frame.
        let tick = world.increment_change_tick();
        world.set_last_change_tick(tick);
    }

    /// Returns the number of stages.
    pub fn stage_count(&self) -> usize {
        self.stages.len()
    }
}

impl Default for Schedule {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_schedule_runs_systems() {
        let mut world = World::new();
        world.insert_resource(0u32);

        let mut schedule = Schedule::new();
        schedule.add_system(|world: &mut World| {
            *world.resource_mut::<u32>().unwrap() += 1;
        });

        schedule.run(&mut world);
        assert_eq!(*world.resource::<u32>().unwrap(), 1);

        schedule.run(&mut world);
        assert_eq!(*world.resource::<u32>().unwrap(), 2);
    }

    #[test]
    fn test_schedule_stage_ordering() {
        let mut world = World::new();
        world.insert_resource(Vec::<&'static str>::new());

        let mut schedule = Schedule::new();

        schedule.add_system_to_stage(stage_label::POST_UPDATE, |world: &mut World| {
            world.resource_mut::<Vec<&str>>().unwrap().push("post");
        });

        schedule.add_system_to_stage(stage_label::PRE_UPDATE, |world: &mut World| {
            world.resource_mut::<Vec<&str>>().unwrap().push("pre");
        });

        schedule.add_system(|world: &mut World| {
            world.resource_mut::<Vec<&str>>().unwrap().push("update");
        });

        schedule.run(&mut world);

        let order = world.resource::<Vec<&str>>().unwrap();
        assert_eq!(*order, vec!["pre", "update", "post"]);
    }
}
