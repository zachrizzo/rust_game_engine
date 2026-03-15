//! Function systems — turn plain functions into systems.

use crate::world::World;

/// A system that can be run on the world.
pub trait System: Send + Sync + 'static {
    /// The system's name, for debugging.
    fn name(&self) -> &str;

    /// Runs the system on the world.
    fn run(&mut self, world: &mut World);
}

/// Trait for converting functions into systems.
pub trait IntoSystem<Params> {
    type System: System;

    fn into_system(self) -> Self::System;
}

/// A system wrapping a function that takes `&mut World`.
pub struct FunctionSystem<F>
where
    F: FnMut(&mut World) + Send + Sync + 'static,
{
    func: F,
    name: String,
}

impl<F> System for FunctionSystem<F>
where
    F: FnMut(&mut World) + Send + Sync + 'static,
{
    fn name(&self) -> &str {
        &self.name
    }

    fn run(&mut self, world: &mut World) {
        (self.func)(world);
    }
}

/// Blanket impl: any `FnMut(&mut World) + Send + Sync + 'static` is a system.
impl<F> IntoSystem<()> for F
where
    F: FnMut(&mut World) + Send + Sync + 'static,
{
    type System = FunctionSystem<F>;

    fn into_system(self) -> Self::System {
        FunctionSystem {
            func: self,
            name: std::any::type_name::<F>().to_string(),
        }
    }
}

/// A boxed system for type-erased storage.
pub type BoxedSystem = Box<dyn System>;

/// Wraps any IntoSystem into a BoxedSystem.
pub fn into_boxed_system<P, S: IntoSystem<P>>(system: S) -> BoxedSystem {
    Box::new(system.into_system())
}
