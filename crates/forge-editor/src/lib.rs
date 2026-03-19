//! Forge Engine editor (egui-based).
//!
//! Provides a fixed-layout panel editor built on egui with a UE5-style design:
//!
//! - **EditorApp**: Main editor state holding the fixed layout and ECS world
//! - **EditorTab**: Enumeration of editor panels (legacy, kept for compatibility)
//! - **SelectionState**: Tracks which entities are selected
//! - **UndoStack**: Undo/redo system with the `EditorCommand` trait
//! - **LayoutConfig**: Persisted layout preferences
//! - **Panel modules**: Mode bar, outliner, details, settings, landscape, placement, etc.

pub mod command;
pub mod component_cards;
pub mod editor_app;
pub mod editor_mode;
pub mod hot_reload;
pub mod layout;
pub mod panels;
pub mod play_mode;
pub mod selection;
pub mod tab;
pub mod theme;
pub mod widgets;

pub use command::{EditorCommand, UndoStack};
pub use editor_mode::EditorMode;
pub use editor_app::{EditorApp, PlacementDrag, VoxelWorldResource};
pub use hot_reload::{HotReloadEvent, HotReloadState};
pub use layout::LayoutConfig;
pub use play_mode::{PlayMode, PlayModeState};
pub use selection::SelectionState;
pub use tab::EditorTab;
