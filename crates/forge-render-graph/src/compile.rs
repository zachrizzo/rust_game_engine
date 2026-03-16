//! Render graph compilation — DAG construction, dead-pass culling, topological sort,
//! resource lifetime analysis, and barrier insertion.

use forge_core::{ForgeError, ForgeResult};
use rustc_hash::{FxHashMap, FxHashSet};
use tracing::debug;

use crate::builder::{PassData, RenderGraphBuilder};
use crate::resource::{ResourceData, ResourceHandle};

/// A compiled render graph ready for execution.
pub struct CompiledRenderGraph {
    /// Passes in execution order (after topological sort and culling).
    pub(crate) passes: Vec<PassData>,
    /// Resources referenced by the graph.
    #[allow(dead_code)]
    pub(crate) resources: Vec<ResourceData>,
    /// Execution order: indices into `passes`.
    pub(crate) execution_order: Vec<usize>,
    /// Resource lifetimes: (first_pass_index, last_pass_index) in execution order.
    pub(crate) resource_lifetimes: FxHashMap<ResourceHandle, (usize, usize)>,
    /// Barriers to insert before each pass: pass_index -> list of resources needing barriers.
    pub(crate) barriers: FxHashMap<usize, Vec<ResourceHandle>>,
}

impl std::fmt::Debug for CompiledRenderGraph {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompiledRenderGraph")
            .field("pass_count", &self.execution_order.len())
            .field("pass_labels", &self.pass_labels())
            .finish()
    }
}

impl CompiledRenderGraph {
    /// Returns the number of passes that will execute (after culling).
    pub fn pass_count(&self) -> usize {
        self.execution_order.len()
    }

    /// Returns the labels of passes in execution order.
    pub fn pass_labels(&self) -> Vec<&str> {
        self.execution_order
            .iter()
            .map(|&i| self.passes[i].label.as_str())
            .collect()
    }

    /// Returns the resource lifetime (first use, last use) in execution-order indices.
    pub fn resource_lifetime(&self, handle: ResourceHandle) -> Option<(usize, usize)> {
        self.resource_lifetimes.get(&handle).copied()
    }
}

/// Compile a render graph builder into a compiled graph.
///
/// Compilation steps:
/// 1. Build a DAG from resource read/write declarations
/// 2. Dead-pass culling (backward walk from side-effect passes)
/// 3. Topological sort (Kahn's algorithm)
/// 4. Resource lifetime analysis
/// 5. Barrier insertion
///
/// Returns an error if the graph contains a cycle among alive passes.
pub fn compile(mut builder: RenderGraphBuilder) -> ForgeResult<CompiledRenderGraph> {
    let num_passes = builder.passes.len();

    if num_passes == 0 {
        return Ok(CompiledRenderGraph {
            passes: Vec::new(),
            resources: builder.resources,
            execution_order: Vec::new(),
            resource_lifetimes: FxHashMap::default(),
            barriers: FxHashMap::default(),
        });
    }

    // Step 1: Build adjacency from resource dependencies.
    let (adjacency, in_degree) = build_dag(&builder.passes);

    // Step 2: Dead-pass culling.
    let alive = cull_dead_passes(&builder.passes, &adjacency);

    // Step 3: Topological sort with culling applied.
    let execution_order = topological_sort(num_passes, &adjacency, &in_degree, &alive);

    // Cycle detection: if we couldn't sort all alive passes, there's a cycle.
    if execution_order.len() != alive.len() {
        let sorted_set: FxHashSet<usize> = execution_order.iter().copied().collect();
        let stuck: Vec<&str> = alive
            .iter()
            .filter(|i| !sorted_set.contains(i))
            .map(|&i| builder.passes[i].label.as_str())
            .collect();
        return Err(ForgeError::Render(format!(
            "Render graph contains a cycle involving passes: {:?}",
            stuck
        )));
    }

    debug!(
        "Render graph compiled: {}/{} passes alive, execution order: {:?}",
        execution_order.len(),
        num_passes,
        execution_order
            .iter()
            .map(|&i| builder.passes[i].label.as_str())
            .collect::<Vec<_>>()
    );

    // Step 4: Resource lifetime analysis.
    let resource_lifetimes =
        analyze_lifetimes(&builder.passes, &builder.resources, &execution_order);

    // Step 5: Barrier insertion.
    let barriers = insert_barriers(&builder.passes, &execution_order);

    let passes = std::mem::take(&mut builder.passes);
    let resources = std::mem::take(&mut builder.resources);

    Ok(CompiledRenderGraph {
        passes,
        resources,
        execution_order,
        resource_lifetimes,
        barriers,
    })
}

/// Build a DAG: adjacency list and in-degree for each pass.
///
/// An edge from pass A to pass B exists when A is the most recent prior writer
/// of a resource that B reads.
fn build_dag(passes: &[PassData]) -> (Vec<Vec<usize>>, Vec<u32>) {
    let num_passes = passes.len();
    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); num_passes];
    let mut in_degree: Vec<u32> = vec![0; num_passes];

    // Track only the most recent writer for each resource as we walk in order.
    let mut last_writer: FxHashMap<ResourceHandle, usize> = FxHashMap::default();

    for (pass_idx, pass) in passes.iter().enumerate() {
        // Add dependencies for reads: only the most recent prior writer.
        for &res in &pass.reads {
            if let Some(&writer_idx) = last_writer.get(&res) {
                if writer_idx != pass_idx {
                    adjacency[writer_idx].push(pass_idx);
                }
            }
        }

        // Update last writer after processing reads.
        for &res in &pass.writes {
            last_writer.insert(res, pass_idx);
        }
    }

    // Deduplicate adjacency edges.
    for adj in &mut adjacency {
        adj.sort_unstable();
        adj.dedup();
    }

    // Recount in-degrees after dedup.
    in_degree.fill(0);
    for adj in &adjacency {
        for &to in adj {
            in_degree[to] += 1;
        }
    }

    (adjacency, in_degree)
}

/// Dead-pass culling: walk backwards from side-effect passes and mark
/// all passes that contribute to them as alive.
fn cull_dead_passes(passes: &[PassData], adjacency: &[Vec<usize>]) -> FxHashSet<usize> {
    let num_passes = passes.len();

    // Build reverse adjacency (who depends on me -> who do I depend on).
    let mut reverse_adj: Vec<Vec<usize>> = vec![Vec::new(); num_passes];
    for (from, targets) in adjacency.iter().enumerate() {
        for &to in targets {
            reverse_adj[to].push(from);
        }
    }

    // Start from all side-effect passes.
    let mut alive = FxHashSet::default();
    let mut stack: Vec<usize> = Vec::new();

    for (i, pass) in passes.iter().enumerate() {
        if pass.has_side_effects {
            alive.insert(i);
            stack.push(i);
        }
    }

    // Walk backwards through dependencies.
    while let Some(current) = stack.pop() {
        for &dep in &reverse_adj[current] {
            if alive.insert(dep) {
                stack.push(dep);
            }
        }
    }

    alive
}

/// Topological sort using Kahn's algorithm, respecting the alive set.
fn topological_sort(
    num_passes: usize,
    adjacency: &[Vec<usize>],
    _in_degree: &[u32],
    alive: &FxHashSet<usize>,
) -> Vec<usize> {
    // Recompute in-degrees considering only alive passes.
    let mut local_in_degree = vec![0u32; num_passes];
    for (from, targets) in adjacency.iter().enumerate() {
        if !alive.contains(&from) {
            continue;
        }
        for &to in targets {
            if alive.contains(&to) {
                local_in_degree[to] += 1;
            }
        }
    }

    // Seed the queue with alive passes that have no incoming edges.
    let mut queue: Vec<usize> = (0..num_passes)
        .filter(|i| alive.contains(i) && local_in_degree[*i] == 0)
        .collect();

    // Sort the initial queue for deterministic output.
    queue.sort_unstable();

    let mut result = Vec::with_capacity(alive.len());
    let mut head = 0;

    while head < queue.len() {
        let current = queue[head];
        head += 1;
        result.push(current);

        // Collect and sort neighbors for deterministic ordering.
        let mut neighbors: Vec<usize> = adjacency[current]
            .iter()
            .copied()
            .filter(|to| alive.contains(to))
            .collect();
        neighbors.sort_unstable();

        for to in neighbors {
            local_in_degree[to] -= 1;
            if local_in_degree[to] == 0 {
                queue.push(to);
            }
        }
    }

    result
}

/// Analyze resource lifetimes: for each resource, find the first and last
/// pass (in execution order) that references it.
fn analyze_lifetimes(
    passes: &[PassData],
    resources: &[ResourceData],
    execution_order: &[usize],
) -> FxHashMap<ResourceHandle, (usize, usize)> {
    let mut lifetimes: FxHashMap<ResourceHandle, (usize, usize)> = FxHashMap::default();

    for (exec_idx, &pass_idx) in execution_order.iter().enumerate() {
        let pass = &passes[pass_idx];
        for &res in pass.reads.iter().chain(pass.writes.iter()) {
            lifetimes
                .entry(res)
                .and_modify(|(_, last)| *last = exec_idx)
                .or_insert((exec_idx, exec_idx));
        }
    }

    // Imported resources live for the entire graph.
    for (i, res) in resources.iter().enumerate() {
        let handle = ResourceHandle(i as u32);
        match res {
            ResourceData::ImportedTexture { .. } | ResourceData::ImportedBuffer { .. } => {
                if let Some((first, last)) = lifetimes.get_mut(&handle) {
                    *first = 0;
                    *last = execution_order.len().saturating_sub(1);
                }
            }
            _ => {}
        }
    }

    lifetimes
}

/// Insert barriers: if a resource transitions from being written by one pass
/// to being read by the next, we record a barrier.
fn insert_barriers(
    passes: &[PassData],
    execution_order: &[usize],
) -> FxHashMap<usize, Vec<ResourceHandle>> {
    let mut barriers: FxHashMap<usize, Vec<ResourceHandle>> = FxHashMap::default();

    // Track last writer for each resource.
    let mut last_writer: FxHashMap<ResourceHandle, usize> = FxHashMap::default();

    for (exec_idx, &pass_idx) in execution_order.iter().enumerate() {
        let pass = &passes[pass_idx];

        // Check reads: if we read something that was written by a previous pass, insert barrier.
        for &res in &pass.reads {
            if let Some(&writer_exec_idx) = last_writer.get(&res) {
                if writer_exec_idx < exec_idx {
                    barriers.entry(exec_idx).or_default().push(res);
                }
            }
        }

        // Update last writer.
        for &res in &pass.writes {
            last_writer.insert(res, exec_idx);
        }
    }

    barriers
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::RenderGraphBuilder;
    use crate::resource::TextureDesc;
    use forge_render_backend::TextureFormat;

    #[test]
    fn test_empty_graph() {
        let builder = RenderGraphBuilder::new();
        let compiled = compile(builder).unwrap();
        assert_eq!(compiled.pass_count(), 0);
    }

    #[test]
    fn test_single_pass_with_side_effects() {
        let mut builder = RenderGraphBuilder::new();
        let mut pass = builder.add_pass("present");
        pass.has_side_effects();
        pass.set_execute(|_ctx| {});

        let compiled = compile(builder).unwrap();
        assert_eq!(compiled.pass_count(), 1);
        assert_eq!(compiled.pass_labels(), vec!["present"]);
    }

    #[test]
    fn test_dead_pass_culling() {
        let mut builder = RenderGraphBuilder::new();

        // Pass 0: writes texture A (no side effects, no downstream reader -> dead)
        let mut pass0 = builder.add_pass("dead_pass");
        pass0.create_texture(TextureDesc {
            label: "unused".to_string(),
            ..Default::default()
        });
        pass0.set_execute(|_ctx| {});

        // Pass 1: has side effects -> alive
        let mut pass1 = builder.add_pass("present");
        pass1.has_side_effects();
        pass1.set_execute(|_ctx| {});

        let compiled = compile(builder).unwrap();
        // Only the side-effect pass should survive.
        assert_eq!(compiled.pass_count(), 1);
        assert_eq!(compiled.pass_labels(), vec!["present"]);
    }

    #[test]
    fn test_linear_dependency_chain() {
        let mut builder = RenderGraphBuilder::new();

        // Pass 0 writes texture A.
        let mut pass0 = builder.add_pass("gbuffer");
        let tex_a = pass0.create_texture(TextureDesc {
            label: "gbuffer_color".to_string(),
            ..Default::default()
        });
        pass0.set_execute(|_ctx| {});

        // Pass 1 reads texture A, writes texture B.
        let mut pass1 = builder.add_pass("lighting");
        pass1.read(tex_a);
        let tex_b = pass1.create_texture(TextureDesc {
            label: "lit_result".to_string(),
            ..Default::default()
        });
        pass1.set_execute(|_ctx| {});

        // Pass 2 reads texture B, has side effects (present).
        let mut pass2 = builder.add_pass("present");
        pass2.read(tex_b);
        pass2.has_side_effects();
        pass2.set_execute(|_ctx| {});

        let compiled = compile(builder).unwrap();
        assert_eq!(compiled.pass_count(), 3);
        assert_eq!(
            compiled.pass_labels(),
            vec!["gbuffer", "lighting", "present"]
        );
    }

    #[test]
    fn test_diamond_dependency() {
        let mut builder = RenderGraphBuilder::new();

        // Pass 0: writes A.
        let mut pass0 = builder.add_pass("source");
        let tex_a = pass0.create_texture(TextureDesc {
            label: "source_tex".to_string(),
            ..Default::default()
        });
        pass0.set_execute(|_ctx| {});

        // Pass 1: reads A, writes B.
        let mut pass1 = builder.add_pass("branch_left");
        pass1.read(tex_a);
        let tex_b = pass1.create_texture(TextureDesc {
            label: "left_tex".to_string(),
            ..Default::default()
        });
        pass1.set_execute(|_ctx| {});

        // Pass 2: reads A, writes C.
        let mut pass2 = builder.add_pass("branch_right");
        pass2.read(tex_a);
        let tex_c = pass2.create_texture(TextureDesc {
            label: "right_tex".to_string(),
            ..Default::default()
        });
        pass2.set_execute(|_ctx| {});

        // Pass 3: reads B and C, has side effects.
        let mut pass3 = builder.add_pass("merge");
        pass3.read(tex_b);
        pass3.read(tex_c);
        pass3.has_side_effects();
        pass3.set_execute(|_ctx| {});

        let compiled = compile(builder).unwrap();
        assert_eq!(compiled.pass_count(), 4);

        // source must come first, merge must come last.
        let labels = compiled.pass_labels();
        assert_eq!(labels[0], "source");
        assert_eq!(labels[3], "merge");
        // branch_left and branch_right can be in either order.
        assert!(labels[1..3].contains(&"branch_left"));
        assert!(labels[1..3].contains(&"branch_right"));
    }

    #[test]
    fn test_partial_culling() {
        let mut builder = RenderGraphBuilder::new();

        // Chain: A -> B -> C (side effects)
        let mut pass_a = builder.add_pass("a");
        let tex = pass_a.create_texture(TextureDesc {
            label: "tex".to_string(),
            ..Default::default()
        });
        pass_a.set_execute(|_ctx| {});

        let mut pass_b = builder.add_pass("b");
        pass_b.read(tex);
        let tex2 = pass_b.create_texture(TextureDesc {
            label: "tex2".to_string(),
            ..Default::default()
        });
        pass_b.set_execute(|_ctx| {});

        let mut pass_c = builder.add_pass("c");
        pass_c.read(tex2);
        pass_c.has_side_effects();
        pass_c.set_execute(|_ctx| {});

        // Disconnected dead pass.
        let mut pass_d = builder.add_pass("dead");
        pass_d.create_texture(TextureDesc {
            label: "dead_tex".to_string(),
            ..Default::default()
        });
        pass_d.set_execute(|_ctx| {});

        let compiled = compile(builder).unwrap();
        assert_eq!(compiled.pass_count(), 3);
        let labels = compiled.pass_labels();
        assert!(!labels.contains(&"dead"));
        assert_eq!(labels, vec!["a", "b", "c"]);
    }

    #[test]
    fn test_dag_uses_latest_writer_only() {
        let mut builder = RenderGraphBuilder::new();

        let mut pass0 = builder.add_pass("write_a");
        let tex = pass0.create_texture(TextureDesc {
            label: "tex".to_string(),
            ..Default::default()
        });
        pass0.set_execute(|_ctx| {});

        let mut pass1 = builder.add_pass("write_b");
        pass1.write(tex);
        pass1.set_execute(|_ctx| {});

        let mut pass2 = builder.add_pass("read");
        pass2.read(tex);
        pass2.has_side_effects();
        pass2.set_execute(|_ctx| {});

        let (adjacency, _in_degree) = build_dag(&builder.passes);

        assert!(
            adjacency[1].contains(&2),
            "reader should depend on the most recent prior writer"
        );
        assert!(
            !adjacency[0].contains(&2),
            "reader should not depend on older writers"
        );
    }

    #[test]
    fn test_resource_lifetimes() {
        let mut builder = RenderGraphBuilder::new();

        let mut pass0 = builder.add_pass("producer");
        let tex = pass0.create_texture(TextureDesc {
            label: "transient".to_string(),
            ..Default::default()
        });
        pass0.set_execute(|_ctx| {});

        let mut pass1 = builder.add_pass("consumer");
        pass1.read(tex);
        pass1.has_side_effects();
        pass1.set_execute(|_ctx| {});

        let compiled = compile(builder).unwrap();
        let lifetime = compiled.resource_lifetime(tex).unwrap();
        assert_eq!(lifetime, (0, 1));
    }

    #[test]
    fn test_barrier_insertion() {
        let mut builder = RenderGraphBuilder::new();

        let mut pass0 = builder.add_pass("writer");
        let tex = pass0.create_texture(TextureDesc {
            label: "tex".to_string(),
            ..Default::default()
        });
        pass0.set_execute(|_ctx| {});

        let mut pass1 = builder.add_pass("reader");
        pass1.read(tex);
        pass1.has_side_effects();
        pass1.set_execute(|_ctx| {});

        let compiled = compile(builder).unwrap();

        // The reader (exec_idx=1) should have a barrier for the texture.
        let barriers = compiled.barriers.get(&1);
        assert!(barriers.is_some());
        assert!(barriers.unwrap().contains(&tex));
    }

    #[test]
    fn test_imported_texture() {
        let mut builder = RenderGraphBuilder::new();
        let backbuffer = builder.import_texture("backbuffer");

        let mut pass0 = builder.add_pass("render");
        pass0.write(backbuffer);
        pass0.has_side_effects();
        pass0.set_execute(|_ctx| {});

        let compiled = compile(builder).unwrap();
        assert_eq!(compiled.pass_count(), 1);
        assert_eq!(compiled.pass_labels(), vec!["render"]);
    }

    /// Classic deferred rendering pipeline: depth prepass -> lighting -> present.
    #[test]
    fn test_depth_lighting_present_pipeline() {
        let mut builder = RenderGraphBuilder::new();
        let backbuffer = builder.import_texture("backbuffer");

        // Depth prepass: writes depth buffer.
        let mut depth_pass = builder.add_pass("depth_prepass");
        let depth_tex = depth_pass.create_texture(TextureDesc {
            label: "depth_buffer".to_string(),
            format: TextureFormat::Depth32Float,
            width: 1920,
            height: 1080,
            ..Default::default()
        });
        let gbuffer_color = depth_pass.create_texture(TextureDesc {
            label: "gbuffer_color".to_string(),
            format: TextureFormat::Rgba16Float,
            width: 1920,
            height: 1080,
            ..Default::default()
        });
        depth_pass.set_execute(|ctx| {
            assert_eq!(ctx.label, "depth_prepass");
        });

        // Lighting: reads depth + gbuffer, writes lit result.
        let mut lighting_pass = builder.add_pass("lighting");
        lighting_pass.read(depth_tex);
        lighting_pass.read(gbuffer_color);
        let lit_result = lighting_pass.create_texture(TextureDesc {
            label: "lit_result".to_string(),
            format: TextureFormat::Rgba16Float,
            width: 1920,
            height: 1080,
            ..Default::default()
        });
        lighting_pass.set_execute(|ctx| {
            assert_eq!(ctx.label, "lighting");
        });

        // Present: reads lit result, writes to backbuffer, has side effects.
        let mut present_pass = builder.add_pass("present");
        present_pass.read(lit_result);
        present_pass.write(backbuffer);
        present_pass.has_side_effects();
        present_pass.set_execute(|ctx| {
            assert_eq!(ctx.label, "present");
        });

        let mut compiled = compile(builder).unwrap();

        // Verify ordering.
        assert_eq!(compiled.pass_count(), 3);
        assert_eq!(
            compiled.pass_labels(),
            vec!["depth_prepass", "lighting", "present"]
        );

        // Verify resource lifetimes.
        let depth_life = compiled.resource_lifetime(depth_tex).unwrap();
        assert_eq!(depth_life.0, 0); // first used in depth_prepass (exec 0)
        assert_eq!(depth_life.1, 1); // last used in lighting (exec 1)

        let lit_life = compiled.resource_lifetime(lit_result).unwrap();
        assert_eq!(lit_life.0, 1); // first used in lighting (exec 1)
        assert_eq!(lit_life.1, 2); // last used in present (exec 2)

        // Verify barriers: lighting should barrier on depth_tex and gbuffer_color.
        let lighting_barriers = compiled.barriers.get(&1).unwrap();
        assert!(lighting_barriers.contains(&depth_tex));
        assert!(lighting_barriers.contains(&gbuffer_color));

        // present should barrier on lit_result.
        let present_barriers = compiled.barriers.get(&2).unwrap();
        assert!(present_barriers.contains(&lit_result));

        // Execute and verify closures run (assertions inside closures).
        compiled.execute();
    }

    /// Imported resources read before later writes should not create a cycle.
    #[test]
    fn test_imported_reads_do_not_cycle() {
        let mut builder = RenderGraphBuilder::new();

        // Create two resources manually via import so both exist before passes.
        let res_a = builder.import_texture("res_a");
        let res_b = builder.import_texture("res_b");

        // Pass 0: reads B, writes A.
        let mut pass0 = builder.add_pass("cycle_a");
        pass0.read(res_b);
        pass0.write(res_a);
        pass0.has_side_effects();
        pass0.set_execute(|_ctx| {});

        // Pass 1: reads A, writes B.
        let mut pass1 = builder.add_pass("cycle_b");
        pass1.read(res_a);
        pass1.write(res_b);
        pass1.has_side_effects();
        pass1.set_execute(|_ctx| {});

        let result = compile(builder);
        assert!(result.is_ok());
    }

    /// Test that execute() runs pass closures in the correct order.
    #[test]
    fn test_execution_order() {
        use std::sync::{Arc, Mutex};

        let mut builder = RenderGraphBuilder::new();
        let log = Arc::new(Mutex::new(Vec::<String>::new()));

        let mut pass0 = builder.add_pass("first");
        let tex = pass0.create_texture(TextureDesc {
            label: "tex".to_string(),
            ..Default::default()
        });
        let log0 = log.clone();
        pass0.set_execute(move |ctx| {
            log0.lock().unwrap().push(ctx.label.clone());
        });

        let mut pass1 = builder.add_pass("second");
        pass1.read(tex);
        let tex2 = pass1.create_texture(TextureDesc {
            label: "tex2".to_string(),
            ..Default::default()
        });
        let log1 = log.clone();
        pass1.set_execute(move |ctx| {
            log1.lock().unwrap().push(ctx.label.clone());
        });

        let mut pass2 = builder.add_pass("third");
        pass2.read(tex2);
        pass2.has_side_effects();
        let log2 = log.clone();
        pass2.set_execute(move |ctx| {
            log2.lock().unwrap().push(ctx.label.clone());
        });

        let mut compiled = compile(builder).unwrap();
        compiled.execute();

        let executed = log.lock().unwrap();
        assert_eq!(*executed, vec!["first", "second", "third"]);
    }
}
