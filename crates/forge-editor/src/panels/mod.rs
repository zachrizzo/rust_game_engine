//! Editor panel rendering stubs.

// Old panels kept as files for reference but no longer re-exported:
// asset_browser, console, environment, inspector
pub mod content_drawer;
pub mod details_panel;
pub mod landscape_panel;
pub mod mode_bar;
pub mod outliner;
pub mod output_log;
pub mod placement_panel;
pub mod profiler;
pub mod scene_hierarchy;
pub mod settings_panel;
pub mod viewport;
pub mod status_bar;
pub mod viewport_toolbar;
pub mod world_panel;

pub use content_drawer::ContentDrawer;
pub use details_panel::DetailsPanel;
pub use landscape_panel::LandscapePanel;
pub use mode_bar::ModeBarPanel;
pub use outliner::OutlinerPanel;
pub use output_log::OutputLog;
pub use placement_panel::PlacementPanel;
pub use profiler::ProfilerPanel;
pub use scene_hierarchy::EntityPreset;
pub use settings_panel::SettingsPanel;
pub use viewport::ViewportPanel;
pub use viewport_toolbar::ViewportToolbar;
pub use world_panel::WorldPanel;
