//! Schedule executors.

use crate::system::BoxedSystem;
use crate::world::World;

/// Runs systems sequentially in the order provided.
pub struct SingleThreadedExecutor;

impl SingleThreadedExecutor {
    pub fn new() -> Self {
        Self
    }

    /// Runs the systems in order on the world.
    pub fn run(&self, systems: &mut [BoxedSystem], world: &mut World) {
        for system in systems.iter_mut() {
            system.run(world);
        }
    }
}

impl Default for SingleThreadedExecutor {
    fn default() -> Self {
        Self::new()
    }
}
