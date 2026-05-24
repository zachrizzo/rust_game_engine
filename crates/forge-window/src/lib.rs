//! Forge Engine windowing (winit integration).
//!
//! Provides:
//! - **WindowDescriptor** resource for configuring the primary window
//! - **WindowState** resource holding the current window handle and metadata
//! - **Window events**: Resized, CloseRequested, Focused, etc.
//! - **WinitRunner** that drives the app via winit's event loop

pub mod descriptor;
pub mod events;
pub mod runner;
pub mod state;

pub use descriptor::{PresentMode, WindowDescriptor, WindowMode};
pub use events::{WindowCloseRequested, WindowFocused, WindowResized};
pub use runner::{WinitRunner, WinitRunnerWithHud};
pub use state::WindowState;
