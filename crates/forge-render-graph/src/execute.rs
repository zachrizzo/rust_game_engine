//! Render graph execution — runs compiled passes in order.

use tracing::{debug, trace};

use crate::builder::PassContext;
use crate::compile::CompiledRenderGraph;

impl CompiledRenderGraph {
    /// Execute all passes in the compiled graph in topological order.
    ///
    /// Each pass's execute closure is called with a `PassContext` providing
    /// the pass index and label. Passes are consumed (execute closures are `FnOnce`).
    pub fn execute(&mut self) {
        debug!(
            "Executing render graph ({} passes)",
            self.execution_order.len()
        );

        for (exec_idx, &pass_idx) in self.execution_order.iter().enumerate() {
            let pass = &mut self.passes[pass_idx];
            let label = pass.label.clone();

            // Log barriers.
            if let Some(barrier_resources) = self.barriers.get(&exec_idx) {
                trace!(
                    "Pass '{}': inserting {} barrier(s)",
                    label,
                    barrier_resources.len()
                );
            }

            // Execute the pass closure.
            if let Some(execute_fn) = pass.execute.take() {
                trace!("Executing pass '{}'", label);
                let mut ctx = PassContext {
                    pass_index: pass_idx,
                    label,
                };
                execute_fn(&mut ctx);
            }
        }

        debug!("Render graph execution complete");
    }
}
