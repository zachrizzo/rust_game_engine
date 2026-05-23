//! Forge Engine editor (egui-based).
//!
//! Provides a fixed-layout panel editor built on egui with a UE5-style design:
//!
//! - **EditorApp**: Main editor state holding the fixed layout and ECS world
//! - **SelectionState**: Tracks which entities are selected
//! - **UndoStack**: Undo/redo system with the `EditorCommand` trait
//! - **LayoutConfig**: Persisted layout preferences
//! - **Panel modules**: Mode bar, outliner, details, settings, landscape, placement, etc.

pub mod command;
pub mod component_cards;
pub mod editor_app;
pub mod editor_mode;
pub mod gizmo_controller;
pub mod hot_reload;
pub mod layout;
pub mod panels;
pub mod play_mode;
pub mod script_graph;
pub mod selection;
pub mod theme;
pub mod widgets;

pub use command::{EditorCommand, EntityNameCommand, TransformCommand, UndoStack};
pub use editor_app::{EditorApp, PlacementDrag, VoxelWorldResource};
pub use editor_mode::EditorMode;
pub use gizmo_controller::GizmoController;
pub use hot_reload::{HotReloadEvent, HotReloadState};
pub use layout::LayoutConfig;
pub use play_mode::{EditorPlayState, PlayMode, PlayModeState};
pub use selection::SelectionState;
