//! Render graph builder — declarative pass and resource setup.

use crate::resource::*;

/// A closure that executes a render pass.
pub type PassExecuteFn = Box<dyn Fn(&mut PassContext) + Send + Sync>;

/// Context provided to a pass's execute closure.
pub struct PassContext {
    pub pass_index: usize,
    pub label: String,
}

/// Internal representation of a render pass.
pub(crate) struct PassData {
    pub label: String,
    pub reads: Vec<ResourceHandle>,
    pub writes: Vec<ResourceHandle>,
    pub has_side_effects: bool,
    pub execute: Option<PassExecuteFn>,
}

/// Builder for constructing individual passes within a render graph.
pub struct PassBuilder<'a> {
    graph: &'a mut RenderGraphBuilder,
    pass_index: usize,
}

impl<'a> PassBuilder<'a> {
    /// Create a new transient texture for this pass to write to.
    pub fn create_texture(&mut self, desc: TextureDesc) -> ResourceHandle {
        let handle = self
            .graph
            .add_resource(ResourceData::TransientTexture(desc));
        self.graph.passes[self.pass_index].writes.push(handle);
        handle
    }

    /// Create a new transient buffer for this pass to write to.
    pub fn create_buffer(&mut self, desc: BufferDesc) -> ResourceHandle {
        let handle = self.graph.add_resource(ResourceData::TransientBuffer(desc));
        self.graph.passes[self.pass_index].writes.push(handle);
        handle
    }

    /// Declare a read dependency on a resource.
    pub fn read(&mut self, handle: ResourceHandle) {
        self.graph.passes[self.pass_index].reads.push(handle);
    }

    /// Declare a write dependency on a resource.
    pub fn write(&mut self, handle: ResourceHandle) {
        self.graph.passes[self.pass_index].writes.push(handle);
    }

    /// Declare a read-write dependency on a resource.
    pub fn read_write(&mut self, handle: ResourceHandle) {
        let pass = &mut self.graph.passes[self.pass_index];
        pass.reads.push(handle);
        pass.writes.push(handle);
    }

    /// Mark this pass as having side effects (e.g., presenting to screen).
    /// Passes with side effects are never culled during dead-pass elimination.
    pub fn has_side_effects(&mut self) {
        self.graph.passes[self.pass_index].has_side_effects = true;
    }

    /// Set the execute closure for this pass.
    pub fn set_execute<F>(&mut self, f: F)
    where
        F: Fn(&mut PassContext) + Send + Sync + 'static,
    {
        self.graph.passes[self.pass_index].execute = Some(Box::new(f));
    }
}

/// Builder for constructing a render graph.
///
/// The render graph is built declaratively: passes declare which resources
/// they read and write, and the graph compiler determines execution order,
/// culls unused passes, and inserts barriers.
pub struct RenderGraphBuilder {
    pub(crate) passes: Vec<PassData>,
    pub(crate) resources: Vec<ResourceData>,
}

impl RenderGraphBuilder {
    /// Create a new empty render graph builder.
    pub fn new() -> Self {
        Self {
            passes: Vec::new(),
            resources: Vec::new(),
        }
    }

    /// Add a new render pass with the given label.
    /// Returns a `PassBuilder` for declaring resource dependencies.
    pub fn add_pass(&mut self, label: &str) -> PassBuilder<'_> {
        let pass_index = self.passes.len();
        self.passes.push(PassData {
            label: label.to_string(),
            reads: Vec::new(),
            writes: Vec::new(),
            has_side_effects: false,
            execute: None,
        });
        PassBuilder {
            graph: self,
            pass_index,
        }
    }

    /// Import an external texture into the graph.
    pub fn import_texture(&mut self, label: &str) -> ResourceHandle {
        self.add_resource(ResourceData::ImportedTexture {
            label: label.to_string(),
        })
    }

    /// Import an external buffer into the graph.
    pub fn import_buffer(&mut self, label: &str) -> ResourceHandle {
        self.add_resource(ResourceData::ImportedBuffer {
            label: label.to_string(),
        })
    }

    /// Internal: add a resource and return its handle.
    fn add_resource(&mut self, data: ResourceData) -> ResourceHandle {
        let index = self.resources.len() as u32;
        self.resources.push(data);
        ResourceHandle(index)
    }
}

impl Default for RenderGraphBuilder {
    fn default() -> Self {
        Self::new()
    }
}
