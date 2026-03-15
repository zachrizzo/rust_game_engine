//! Plugin trait and PluginGroup for modular engine extensions.

use crate::app::App;

/// A plugin that configures the [`App`] during setup.
///
/// Plugins register systems, resources, events, and other plugins.
pub trait Plugin: Send + Sync + 'static {
    /// Called once when the plugin is added to the app.
    fn build(&self, app: &mut App);

    /// Human-readable name, defaults to the type name.
    fn name(&self) -> &str {
        std::any::type_name::<Self>()
    }
}

/// A group of plugins that can be added together.
pub trait PluginGroup: Send + Sync + 'static {
    /// Returns the plugins in this group.
    fn build(self) -> Vec<Box<dyn Plugin>>;
}

/// Blanket impl: a Vec of boxed plugins is itself a PluginGroup.
impl PluginGroup for Vec<Box<dyn Plugin>> {
    fn build(self) -> Vec<Box<dyn Plugin>> {
        self
    }
}
