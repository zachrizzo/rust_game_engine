//! Forge Engine core types, error handling, and utilities.

pub mod error;
pub mod id;
pub mod name;
pub mod project;
pub mod sim;
pub mod time;

pub use error::{ForgeError, ForgeResult};
pub use id::{Handle, HandleId};
pub use name::Name;
pub use project::{ForgeProject, ProjectConfig};
pub use sim::{AppStepRequest, FixedDt, PlayMode, PlayModeState, SimulationTick, TimeScale};
pub use time::Time;

// Re-export commonly used external types
pub use parking_lot::{Mutex, RwLock};
pub use rustc_hash::{FxHashMap, FxHashSet};
pub use smallvec::SmallVec;
pub use tracing;
