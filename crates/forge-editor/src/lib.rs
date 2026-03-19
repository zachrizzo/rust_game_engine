//! Forge Engine editor (egui-based).
//!
//! Provides a dockable panel editor built on egui and egui_dock, with:
//!
//! - **EditorApp**: Main editor state holding the dock layout and ECS world
//! - **EditorTab**: Enumeration of editor panels (Viewport, SceneHierarchy, etc.)
//! - **SelectionState**: Tracks which entities are selected
//! - **UndoStack**: Undo/redo system with the `EditorCommand` trait
//! - **Panel stubs**: Rendering stubs for each editor panel

pub mod command;
pub mod component_cards;
pub mod editor_app;
pub mod editor_mode;
pub mod hot_reload;
pub mod panels;
pub mod play_mode;
pub mod selection;
pub mod tab;
pub mod theme;

pub use command::{EditorCommand, UndoStack};
pub use editor_mode::EditorMode;
pub use editor_app::{EditorApp, VoxelWorldResource};
pub use hot_reload::{HotReloadEvent, HotReloadState};
pub use play_mode::{PlayMode, PlayModeState};
pub use selection::SelectionState;
pub use tab::EditorTab;
