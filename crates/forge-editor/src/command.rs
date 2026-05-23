//! Undo/redo system with the EditorCommand trait.

use forge_ecs::{Entity, World};
use forge_math::Transform;
use forge_scene::EntityName;

/// A reversible editor command that can be applied and undone.
pub trait EditorCommand: Send + Sync + 'static {
    /// Human-readable description of the command.
    fn description(&self) -> &str;

    /// Apply the command to the world.
    fn execute(&mut self, world: &mut World);

    /// Reverse the command.
    fn undo(&mut self, world: &mut World);
}

/// Stores a history of executed commands for undo/redo.
pub struct UndoStack {
    /// Commands that have been executed (most recent last).
    undo_stack: Vec<Box<dyn EditorCommand>>,
    /// Commands that have been undone (most recent last).
    redo_stack: Vec<Box<dyn EditorCommand>>,
    /// Maximum number of commands to keep in history.
    max_history: usize,
}

impl UndoStack {
    pub fn new() -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_history: 256,
        }
    }

    pub fn with_max_history(mut self, max: usize) -> Self {
        self.max_history = max;
        self
    }

    /// Execute a command and push it onto the undo stack.
    /// Clears the redo stack (new action invalidates the redo history).
    pub fn execute(&mut self, mut command: Box<dyn EditorCommand>, world: &mut World) {
        tracing::debug!("Execute: {}", command.description());
        command.execute(world);
        self.push_executed(command);
    }

    /// Push a command that has *already been applied* (without calling `execute` again).
    /// Use this when the action was performed incrementally (e.g. gizmo drag) and
    /// you only want to record it for undo/redo purposes.
    pub fn push_executed(&mut self, command: Box<dyn EditorCommand>) {
        self.undo_stack.push(command);
        self.redo_stack.clear();

        // Trim history if it exceeds the limit.
        if self.undo_stack.len() > self.max_history {
            self.undo_stack.remove(0);
        }
    }

    /// Undo the most recent command.
    pub fn undo(&mut self, world: &mut World) -> bool {
        if let Some(mut command) = self.undo_stack.pop() {
            tracing::debug!("Undo: {}", command.description());
            command.undo(world);
            self.redo_stack.push(command);
            true
        } else {
            false
        }
    }

    /// Redo the most recently undone command.
    pub fn redo(&mut self, world: &mut World) -> bool {
        if let Some(mut command) = self.redo_stack.pop() {
            tracing::debug!("Redo: {}", command.description());
            command.execute(world);
            self.undo_stack.push(command);
            true
        } else {
            false
        }
    }

    /// Returns true if there are commands to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Returns true if there are commands to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Returns the description of the next command to undo, if any.
    pub fn undo_description(&self) -> Option<&str> {
        self.undo_stack.last().map(|c| c.description())
    }

    /// Returns the description of the next command to redo, if any.
    pub fn redo_description(&self) -> Option<&str> {
        self.redo_stack.last().map(|c| c.description())
    }

    /// Returns the number of commands in the undo history.
    pub fn undo_count(&self) -> usize {
        self.undo_stack.len()
    }

    /// Returns the number of commands in the redo history.
    pub fn redo_count(&self) -> usize {
        self.redo_stack.len()
    }

    /// Clears all undo/redo history.
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Concrete commands
// ---------------------------------------------------------------------------

/// Records a transform change on a single entity for undo/redo.
pub struct TransformCommand {
    entity: Entity,
    old_transform: Transform,
    new_transform: Transform,
    desc: String,
}

impl TransformCommand {
    pub fn new(entity: Entity, old_transform: Transform, new_transform: Transform) -> Self {
        Self {
            entity,
            old_transform,
            new_transform,
            desc: "Move entity".to_string(),
        }
    }

    pub fn with_description(mut self, desc: impl Into<String>) -> Self {
        self.desc = desc.into();
        self
    }
}

impl TransformCommand {
    /// Apply `transform` to the entity if it still exists with a `Transform`,
    /// otherwise log a warning and do nothing.
    fn apply(&self, world: &mut World, transform: Transform, op: &str) {
        if let Some(t) = world.get_mut::<Transform>(self.entity) {
            *t = transform;
        } else {
            tracing::warn!(
                entity = ?self.entity,
                desc = %self.desc,
                "TransformCommand::{op} — entity missing or lacks Transform; skipping"
            );
        }
    }
}

impl EditorCommand for TransformCommand {
    fn description(&self) -> &str {
        &self.desc
    }

    fn execute(&mut self, world: &mut World) {
        self.apply(world, self.new_transform, "execute");
    }

    fn undo(&mut self, world: &mut World) {
        self.apply(world, self.old_transform, "undo");
    }
}

/// Records an entity-name change for undo/redo.
///
/// Used by the details-panel name field. The panel snapshots the name on
/// focus-gained and submits this command on focus-lost if the name changed,
/// yielding exactly one undo entry per edit (not one per keystroke).
pub struct EntityNameCommand {
    entity: Entity,
    old_name: String,
    new_name: String,
    desc: String,
}

impl EntityNameCommand {
    pub fn new(entity: Entity, old_name: String, new_name: String) -> Self {
        Self {
            entity,
            old_name,
            new_name,
            desc: "Rename entity".to_string(),
        }
    }
}

impl EditorCommand for EntityNameCommand {
    fn description(&self) -> &str {
        &self.desc
    }

    fn execute(&mut self, world: &mut World) {
        if let Some(n) = world.get_mut::<EntityName>(self.entity) {
            n.0 = self.new_name.clone();
        } else {
            // Entity has no EntityName yet — insert one.
            world.insert(self.entity, EntityName(self.new_name.clone()));
        }
    }

    fn undo(&mut self, world: &mut World) {
        if let Some(n) = world.get_mut::<EntityName>(self.entity) {
            n.0 = self.old_name.clone();
        } else {
            tracing::warn!(
                entity = ?self.entity,
                "EntityNameCommand::undo — entity missing; skipping"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A simple test command that sets a resource value.
    struct SetValueCommand {
        new_value: u32,
        old_value: u32,
    }

    impl SetValueCommand {
        fn new(value: u32) -> Self {
            Self {
                new_value: value,
                old_value: 0,
            }
        }
    }

    impl EditorCommand for SetValueCommand {
        fn description(&self) -> &str {
            "Set value"
        }

        fn execute(&mut self, world: &mut World) {
            if let Some(v) = world.resource::<u32>() {
                self.old_value = *v;
            }
            world.insert_resource(self.new_value);
        }

        fn undo(&mut self, world: &mut World) {
            world.insert_resource(self.old_value);
        }
    }

    #[test]
    fn test_execute_and_undo() {
        let mut world = World::new();
        world.insert_resource(0u32);
        let mut stack = UndoStack::new();

        stack.execute(Box::new(SetValueCommand::new(42)), &mut world);
        assert_eq!(*world.resource::<u32>().unwrap(), 42);
        assert!(stack.can_undo());
        assert!(!stack.can_redo());

        stack.undo(&mut world);
        assert_eq!(*world.resource::<u32>().unwrap(), 0);
        assert!(!stack.can_undo());
        assert!(stack.can_redo());
    }

    #[test]
    fn test_redo() {
        let mut world = World::new();
        world.insert_resource(0u32);
        let mut stack = UndoStack::new();

        stack.execute(Box::new(SetValueCommand::new(10)), &mut world);
        stack.undo(&mut world);
        stack.redo(&mut world);
        assert_eq!(*world.resource::<u32>().unwrap(), 10);
        assert!(stack.can_undo());
        assert!(!stack.can_redo());
    }

    #[test]
    fn test_new_command_clears_redo() {
        let mut world = World::new();
        world.insert_resource(0u32);
        let mut stack = UndoStack::new();

        stack.execute(Box::new(SetValueCommand::new(10)), &mut world);
        stack.execute(Box::new(SetValueCommand::new(20)), &mut world);
        stack.undo(&mut world);
        assert!(stack.can_redo());

        // New command clears redo.
        stack.execute(Box::new(SetValueCommand::new(30)), &mut world);
        assert!(!stack.can_redo());
        assert_eq!(*world.resource::<u32>().unwrap(), 30);
    }

    #[test]
    fn test_multiple_undo_redo() {
        let mut world = World::new();
        world.insert_resource(0u32);
        let mut stack = UndoStack::new();

        stack.execute(Box::new(SetValueCommand::new(1)), &mut world);
        stack.execute(Box::new(SetValueCommand::new(2)), &mut world);
        stack.execute(Box::new(SetValueCommand::new(3)), &mut world);
        assert_eq!(stack.undo_count(), 3);

        stack.undo(&mut world);
        assert_eq!(*world.resource::<u32>().unwrap(), 2);
        stack.undo(&mut world);
        assert_eq!(*world.resource::<u32>().unwrap(), 1);
        stack.undo(&mut world);
        assert_eq!(*world.resource::<u32>().unwrap(), 0);
        assert!(!stack.can_undo());
    }

    #[test]
    fn test_max_history() {
        let mut world = World::new();
        world.insert_resource(0u32);
        let mut stack = UndoStack::new().with_max_history(3);

        for i in 1..=5 {
            stack.execute(Box::new(SetValueCommand::new(i)), &mut world);
        }
        assert_eq!(stack.undo_count(), 3);
    }

    #[test]
    fn test_descriptions() {
        let mut world = World::new();
        world.insert_resource(0u32);
        let mut stack = UndoStack::new();

        assert_eq!(stack.undo_description(), None);
        stack.execute(Box::new(SetValueCommand::new(1)), &mut world);
        assert_eq!(stack.undo_description(), Some("Set value"));

        stack.undo(&mut world);
        assert_eq!(stack.redo_description(), Some("Set value"));
    }
}
