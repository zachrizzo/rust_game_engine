//! Commands buffer for deferred world mutations.

use crate::bundle::Bundle;
use crate::component::Component;
use crate::entity::Entity;
use crate::world::World;

/// A command that can be applied to the world.
trait Command: Send + Sync + 'static {
    fn apply(self: Box<Self>, world: &mut World);
}

/// A buffer of deferred commands to be applied to the world.
pub struct Commands {
    queue: Vec<Box<dyn Command>>,
}

impl Commands {
    pub fn new() -> Self {
        Self { queue: Vec::new() }
    }

    /// Queues spawning a new entity with a bundle.
    pub fn spawn<B: Bundle>(&mut self, bundle: B) -> &mut Self {
        self.queue.push(Box::new(SpawnCommand(bundle)));
        self
    }

    /// Queues despawning an entity.
    pub fn despawn(&mut self, entity: Entity) -> &mut Self {
        self.queue.push(Box::new(DespawnCommand(entity)));
        self
    }

    /// Queues inserting a component on an entity.
    pub fn insert<T: Component>(&mut self, entity: Entity, component: T) -> &mut Self {
        self.queue
            .push(Box::new(InsertCommand(entity, component)));
        self
    }

    /// Queues removing a component from an entity.
    pub fn remove<T: Component>(&mut self, entity: Entity) -> &mut Self {
        self.queue.push(Box::new(RemoveCommand::<T> {
            entity,
            _marker: std::marker::PhantomData,
        }));
        self
    }

    /// Queues inserting a resource.
    pub fn insert_resource<T: Send + Sync + 'static>(&mut self, value: T) -> &mut Self {
        self.queue.push(Box::new(InsertResourceCommand(value)));
        self
    }

    /// Queues a custom command closure.
    pub fn add<F: FnOnce(&mut World) + Send + Sync + 'static>(&mut self, func: F) -> &mut Self {
        self.queue.push(Box::new(ClosureCommand(func)));
        self
    }

    /// Applies all queued commands to the world.
    pub fn apply(self, world: &mut World) {
        for command in self.queue {
            command.apply(world);
        }
    }

    /// Returns whether the command queue is empty.
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Returns the number of queued commands.
    pub fn len(&self) -> usize {
        self.queue.len()
    }
}

impl Default for Commands {
    fn default() -> Self {
        Self::new()
    }
}

// ── Command implementations ──

struct SpawnCommand<B: Bundle>(B);

impl<B: Bundle> Command for SpawnCommand<B> {
    fn apply(self: Box<Self>, world: &mut World) {
        world.spawn(self.0);
    }
}

struct DespawnCommand(Entity);

impl Command for DespawnCommand {
    fn apply(self: Box<Self>, world: &mut World) {
        world.despawn(self.0);
    }
}

struct InsertCommand<T: Component>(Entity, T);

impl<T: Component> Command for InsertCommand<T> {
    fn apply(self: Box<Self>, world: &mut World) {
        world.insert(self.0, self.1);
    }
}

struct RemoveCommand<T: Component> {
    entity: Entity,
    _marker: std::marker::PhantomData<T>,
}

impl<T: Component> Command for RemoveCommand<T> {
    fn apply(self: Box<Self>, world: &mut World) {
        world.remove::<T>(self.entity);
    }
}

struct InsertResourceCommand<T: Send + Sync + 'static>(T);

impl<T: Send + Sync + 'static> Command for InsertResourceCommand<T> {
    fn apply(self: Box<Self>, world: &mut World) {
        world.insert_resource(self.0);
    }
}

struct ClosureCommand<F: FnOnce(&mut World) + Send + Sync + 'static>(F);

impl<F: FnOnce(&mut World) + Send + Sync + 'static> Command for ClosureCommand<F> {
    fn apply(self: Box<Self>, world: &mut World) {
        (self.0)(world);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Name(String);
    impl crate::component::Component for Name {}

    #[test]
    fn test_commands_spawn_and_apply() {
        let mut world = World::new();
        let mut commands = Commands::new();

        commands.spawn(Name("Alice".into()));
        commands.spawn(Name("Bob".into()));

        assert_eq!(world.entity_count(), 0);
        commands.apply(&mut world);
        assert_eq!(world.entity_count(), 2);
    }

    #[test]
    fn test_commands_despawn() {
        let mut world = World::new();
        let e = world.spawn(Name("Alice".into()));

        let mut commands = Commands::new();
        commands.despawn(e);
        commands.apply(&mut world);

        assert!(!world.is_alive(e));
    }
}
