//! Selection state for tracking which entities are selected in the editor.

use forge_ecs::Entity;

/// Tracks the current entity selection in the editor.
#[derive(Debug, Default)]
pub struct SelectionState {
    /// Currently selected entities (ordered by selection time).
    selected: Vec<Entity>,
}

impl SelectionState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Select a single entity, clearing any previous selection.
    pub fn select(&mut self, entity: Entity) {
        self.selected.clear();
        self.selected.push(entity);
    }

    /// Add an entity to the selection (multi-select).
    pub fn add_to_selection(&mut self, entity: Entity) {
        if !self.selected.contains(&entity) {
            self.selected.push(entity);
        }
    }

    /// Remove an entity from the selection.
    pub fn deselect(&mut self, entity: Entity) {
        self.selected.retain(|e| *e != entity);
    }

    /// Toggle an entity's selection state.
    pub fn toggle(&mut self, entity: Entity) {
        if self.is_selected(entity) {
            self.deselect(entity);
        } else {
            self.add_to_selection(entity);
        }
    }

    /// Clear the entire selection.
    pub fn clear(&mut self) {
        self.selected.clear();
    }

    /// Returns the primary (most recently selected) entity.
    pub fn primary(&self) -> Option<Entity> {
        self.selected.last().copied()
    }

    /// Returns all selected entities.
    pub fn selected(&self) -> &[Entity] {
        &self.selected
    }

    /// Returns the number of selected entities.
    pub fn count(&self) -> usize {
        self.selected.len()
    }

    /// Returns true if nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    /// Returns true if the given entity is selected.
    pub fn is_selected(&self, entity: Entity) -> bool {
        self.selected.contains(&entity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(index: u32) -> Entity {
        Entity::from_raw_parts(index, 0)
    }

    #[test]
    fn test_select_single() {
        let mut sel = SelectionState::new();
        sel.select(entity(1));
        assert_eq!(sel.count(), 1);
        assert_eq!(sel.primary(), Some(entity(1)));
    }

    #[test]
    fn test_select_replaces_previous() {
        let mut sel = SelectionState::new();
        sel.select(entity(1));
        sel.select(entity(2));
        assert_eq!(sel.count(), 1);
        assert_eq!(sel.primary(), Some(entity(2)));
        assert!(!sel.is_selected(entity(1)));
    }

    #[test]
    fn test_multi_select() {
        let mut sel = SelectionState::new();
        sel.add_to_selection(entity(1));
        sel.add_to_selection(entity(2));
        sel.add_to_selection(entity(3));
        assert_eq!(sel.count(), 3);
        assert_eq!(sel.primary(), Some(entity(3)));
    }

    #[test]
    fn test_deselect() {
        let mut sel = SelectionState::new();
        sel.add_to_selection(entity(1));
        sel.add_to_selection(entity(2));
        sel.deselect(entity(1));
        assert_eq!(sel.count(), 1);
        assert!(!sel.is_selected(entity(1)));
        assert!(sel.is_selected(entity(2)));
    }

    #[test]
    fn test_toggle() {
        let mut sel = SelectionState::new();
        sel.toggle(entity(5));
        assert!(sel.is_selected(entity(5)));
        sel.toggle(entity(5));
        assert!(!sel.is_selected(entity(5)));
    }

    #[test]
    fn test_clear() {
        let mut sel = SelectionState::new();
        sel.add_to_selection(entity(1));
        sel.add_to_selection(entity(2));
        sel.clear();
        assert!(sel.is_empty());
        assert_eq!(sel.primary(), None);
    }

    #[test]
    fn test_no_duplicate_add() {
        let mut sel = SelectionState::new();
        sel.add_to_selection(entity(1));
        sel.add_to_selection(entity(1));
        assert_eq!(sel.count(), 1);
    }
}
