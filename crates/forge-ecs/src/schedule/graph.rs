//! System dependency graph.

use std::collections::HashMap;

/// A dependency graph for systems within a stage.
/// Systems are identified by index.
pub struct SystemGraph {
    /// For each system, the set of systems it depends on (must run before it).
    dependencies: HashMap<usize, Vec<usize>>,
    /// Total number of systems.
    system_count: usize,
}

impl SystemGraph {
    pub fn new(system_count: usize) -> Self {
        Self {
            dependencies: HashMap::new(),
            system_count,
        }
    }

    /// Adds a dependency: `system` must run after `dependency`.
    pub fn add_dependency(&mut self, system: usize, dependency: usize) {
        self.dependencies
            .entry(system)
            .or_default()
            .push(dependency);
    }

    /// Returns a topological ordering of system indices.
    /// Returns None if there is a cycle.
    pub fn topological_sort(&self) -> Option<Vec<usize>> {
        let mut in_degree = vec![0usize; self.system_count];
        let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); self.system_count];

        for (&system, deps) in &self.dependencies {
            in_degree[system] = deps.len();
            for &dep in deps {
                adjacency[dep].push(system);
            }
        }

        let mut queue: Vec<usize> = (0..self.system_count)
            .filter(|&i| in_degree[i] == 0)
            .collect();
        let mut order = Vec::with_capacity(self.system_count);

        while let Some(node) = queue.pop() {
            order.push(node);
            for &next in &adjacency[node] {
                in_degree[next] -= 1;
                if in_degree[next] == 0 {
                    queue.push(next);
                }
            }
        }

        if order.len() == self.system_count {
            Some(order)
        } else {
            None // Cycle detected.
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_topological_sort() {
        let mut graph = SystemGraph::new(4);
        // 0 -> 1 -> 2, 0 -> 3
        graph.add_dependency(1, 0);
        graph.add_dependency(2, 1);
        graph.add_dependency(3, 0);

        let order = graph.topological_sort().unwrap();
        assert_eq!(order[0], 0); // 0 must be first.

        let pos_1 = order.iter().position(|&x| x == 1).unwrap();
        let pos_2 = order.iter().position(|&x| x == 2).unwrap();
        let pos_3 = order.iter().position(|&x| x == 3).unwrap();
        assert!(pos_1 < pos_2); // 1 before 2.
        assert!(order.iter().position(|&x| x == 0).unwrap() < pos_3); // 0 before 3.
    }

    #[test]
    fn test_cycle_detection() {
        let mut graph = SystemGraph::new(3);
        graph.add_dependency(0, 1);
        graph.add_dependency(1, 2);
        graph.add_dependency(2, 0);
        assert!(graph.topological_sort().is_none());
    }
}
