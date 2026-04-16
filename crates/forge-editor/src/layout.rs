//! Layout configuration and persistence for the editor.

use serde::{Deserialize, Serialize};

/// Persisted layout preferences.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutConfig {
    pub right_panel_width_frac: f32,
    pub outliner_height_frac: f32,
    pub output_log_expanded: bool,
    pub output_log_height: f32,
    pub content_drawer_open: bool,
    pub content_drawer_height: f32,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            right_panel_width_frac: 0.22,
            outliner_height_frac: 0.35,
            output_log_expanded: false,
            output_log_height: 200.0,
            content_drawer_open: false,
            content_drawer_height: 260.0,
        }
    }
}
