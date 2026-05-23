//! Forge Engine application framework and plugin system.
//!
//! This crate provides the high-level `App` builder pattern for constructing a Forge
//! game engine application, along with:
//!
//! - **Plugin** trait for modular engine extensions
//! - **PluginGroup** for bundling related plugins
//! - **Runner** trait for custom main loops
//! - **AppStage** labels matching the ECS schedule stages

pub mod app;
pub mod plugin;
pub mod runner;

pub use app::{App, AppExit};
pub use forge_core::{FixedDt, PlayMode, PlayModeState, SimulationTick, TimeScale};
pub use plugin::{Plugin, PluginGroup};
pub use runner::{DefaultRunner, HeadlessRunner, Runner};

/// Re-export common ECS types for convenience.
pub use forge_ecs::{self, Schedule, World, stage_label};
