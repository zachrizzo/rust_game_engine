//! Forge Engine scripting (Rhai integration).
//!
//! Provides a Rhai scripting engine with game API bindings,
//! script components for the ECS, and hot-reloading support.

pub mod api;
pub mod components;
pub mod engine;
pub mod hot_reload;
pub mod plugin;
pub mod systems;

pub use components::{Script, ScriptState};
pub use engine::ScriptEngine;
pub use hot_reload::{ScriptChanged, ScriptWatcher};
pub use plugin::ScriptingPlugin;
pub use systems::ScriptingActive;
