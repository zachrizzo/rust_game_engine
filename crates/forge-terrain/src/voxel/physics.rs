use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};

use glam::IVec3;

use super::{Voxel, VoxelMaterialId};

// ── Chunk size constant (must match config::CHUNK_WORLD_SPAN at default voxel scale) ──
const CHUNK_SIZE: i32 = 16;

// ── C1: Data types and configuration ──────────────────────────────────────────

/// Per-material physics behavior.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoxelPhysicsProperties {
    pub affected_by_gravity: bool,
    /// 0 = falls immediately, higher = more stable (supports arches).
    pub stability: u8,
    /// Always stable (bedrock).
    pub is_anchor: bool,
    /// Water/lava flow behavior.
    pub flows: bool,
}

/// Global physics configuration (serialized with scene).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoxelPhysicsConfig {
    pub enabled: bool,
    pub max_evaluations_per_tick: usize,
    pub max_collapses_per_tick: usize,
    /// Process every Nth frame (1 = every frame, 2 = every other frame).
    pub tick_interval: u32,
    pub validate_tree_placement: bool,
}

impl Default for VoxelPhysicsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_evaluations_per_tick: 512,
            max_collapses_per_tick: 64,
            tick_interval: 2,
            validate_tree_placement: true,
        }
    }
}

/// Return default physics properties for a given material id.
pub fn default_physics_for(mat: VoxelMaterialId) -> VoxelPhysicsProperties {
    match mat {
        VoxelMaterialId::AIR => VoxelPhysicsProperties {
            affected_by_gravity: false,
            stability: 0,
            is_anchor: false,
            flows: false,
        },
        VoxelMaterialId::STONE => VoxelPhysicsProperties {
            affected_by_gravity: true,
            stability: 3,
            is_anchor: false,
            flows: false,
        },
        VoxelMaterialId::DIRT => VoxelPhysicsProperties {
            affected_by_gravity: true,
            stability: 1,
            is_anchor: false,
            flows: false,
        },
        VoxelMaterialId::GRASS => VoxelPhysicsProperties {
            affected_by_gravity: true,
            stability: 1,
            is_anchor: false,
            flows: false,
        },
        VoxelMaterialId::SAND => VoxelPhysicsProperties {
            affected_by_gravity: true,
            stability: 0,
            is_anchor: false,
            flows: false,
        },
        VoxelMaterialId::WATER => VoxelPhysicsProperties {
            affected_by_gravity: false,
            stability: 0,
            is_anchor: false,
            flows: true,
        },
        VoxelMaterialId::IRON_ORE => VoxelPhysicsProperties {
            affected_by_gravity: true,
            stability: 3,
            is_anchor: false,
            flows: false,
        },
        VoxelMaterialId::GOLD_ORE => VoxelPhysicsProperties {
            affected_by_gravity: true,
            stability: 3,
            is_anchor: false,
            flows: false,
        },
        VoxelMaterialId::DIAMOND => VoxelPhysicsProperties {
            affected_by_gravity: true,
            stability: 4,
            is_anchor: false,
            flows: false,
        },
        VoxelMaterialId::WOOD => VoxelPhysicsProperties {
            affected_by_gravity: true,
            stability: 2,
            is_anchor: false,
            flows: false,
        },
        VoxelMaterialId::LEAVES => VoxelPhysicsProperties {
            affected_by_gravity: true,
            stability: 0,
            is_anchor: false,
            flows: false,
        },
        VoxelMaterialId::LAVA => VoxelPhysicsProperties {
            affected_by_gravity: false,
            stability: 0,
            is_anchor: false,
            flows: true,
        },
        // Unknown materials: treat as gravity-affected with stability 1
        _ => VoxelPhysicsProperties {
            affected_by_gravity: true,
            stability: 1,
            is_anchor: false,
            flows: false,
        },
    }
}

// ── C2: VoxelPhysicsState ─────────────────────────────────────────────────────

/// A voxel that has been dislodged and is falling through the world.
pub struct FallingVoxel {
    /// Current position (moves down each tick).
    pub position: IVec3,
    pub material: VoxelMaterialId,
    pub density: f32,
    pub ticks_falling: u32,
}

/// Runtime state for the voxel physics simulation.
pub struct VoxelPhysicsState {
    /// BFS evaluation queue (world coordinates).
    dirty_queue: VecDeque<IVec3>,
    /// Deduplication set for the dirty queue.
    dirty_set: HashSet<IVec3>,
    /// In-flight falling voxels.
    falling: Vec<FallingVoxel>,
    /// Chunks that have been modified and need remeshing.
    dirty_chunks: HashSet<IVec3>,
    /// Frame counter used to throttle ticks.
    tick_counter: u32,
}

impl VoxelPhysicsState {
    pub fn new() -> Self {
        Self {
            dirty_queue: VecDeque::new(),
            dirty_set: HashSet::new(),
            falling: Vec::new(),
            dirty_chunks: HashSet::new(),
            tick_counter: 0,
        }
    }

    /// Add a position to the dirty evaluation queue (deduplicated).
    pub fn enqueue(&mut self, pos: IVec3) {
        if self.dirty_set.insert(pos) {
            self.dirty_queue.push_back(pos);
        }
    }

    /// Enqueue the 6 face-adjacent neighbors of a position.
    pub fn enqueue_neighbors(&mut self, pos: IVec3) {
        for neighbor in face_adjacent_6(pos) {
            self.enqueue(neighbor);
        }
    }

    /// Number of positions waiting to be evaluated.
    pub fn queue_size(&self) -> usize {
        self.dirty_queue.len()
    }

    /// Number of voxels currently falling.
    pub fn falling_count(&self) -> usize {
        self.falling.len()
    }

    /// Drain and return the set of chunks that need remeshing.
    pub fn take_dirty_chunks(&mut self) -> HashSet<IVec3> {
        std::mem::take(&mut self.dirty_chunks)
    }

    /// Clear all physics state.
    pub fn reset(&mut self) {
        self.dirty_queue.clear();
        self.dirty_set.clear();
        self.falling.clear();
        self.dirty_chunks.clear();
        self.tick_counter = 0;
    }

    // ── C3: Support evaluation and tick logic ─────────────────────────────

    /// Advance the physics simulation by one tick.
    ///
    /// `get_voxel` reads the voxel at a world position.
    /// `set_voxel` writes a voxel at a world position.
    pub fn tick(
        &mut self,
        config: &VoxelPhysicsConfig,
        get_voxel: &impl Fn(IVec3) -> Voxel,
        set_voxel: &mut impl FnMut(IVec3, Voxel),
    ) {
        // Step 0: tick counter gating
        self.tick_counter = self.tick_counter.wrapping_add(1);
        let interval = config.tick_interval.max(1);
        if self.tick_counter % interval != 0 {
            return;
        }

        // Step 1: process dirty queue (budget-limited)
        let mut evaluations: usize = 0;
        let mut collapses: usize = 0;

        while let Some(pos) = self.dirty_queue.pop_front() {
            self.dirty_set.remove(&pos);

            let voxel = get_voxel(pos);
            if voxel.is_air() {
                evaluations += 1;
                if evaluations >= config.max_evaluations_per_tick {
                    break;
                }
                continue;
            }

            let props = default_physics_for(voxel.material);
            if !props.affected_by_gravity {
                evaluations += 1;
                if evaluations >= config.max_evaluations_per_tick {
                    break;
                }
                continue;
            }

            let supported = is_supported(pos, &props, get_voxel);

            if !supported {
                // Collapse: replace with air
                set_voxel(pos, Voxel::air());
                self.dirty_chunks.insert(world_pos_to_chunk(pos));

                // Spawn falling voxel one below
                self.falling.push(FallingVoxel {
                    position: pos - IVec3::Y,
                    material: voxel.material,
                    density: voxel.density,
                    ticks_falling: 0,
                });

                // Cascade: enqueue neighbors
                self.enqueue_neighbors(pos);

                collapses += 1;
            }

            evaluations += 1;
            if evaluations >= config.max_evaluations_per_tick
                || collapses >= config.max_collapses_per_tick
            {
                break;
            }
        }

        // Step 2: process falling voxels
        let mut i = 0;
        while i < self.falling.len() {
            let fv = &self.falling[i];
            let current_pos = fv.position;

            let below_is_blocked = current_pos.y <= 0 || !get_voxel(current_pos).is_air();

            if below_is_blocked {
                // Land one above current position
                let land_pos = current_pos + IVec3::Y;
                let material = fv.material;
                let density = fv.density;

                set_voxel(land_pos, Voxel { material, density });
                self.dirty_chunks.insert(world_pos_to_chunk(land_pos));
                // We need to collect neighbor enqueues, but can't borrow self mutably
                // while iterating, so collect the position first.
                let neighbors = face_adjacent_6(land_pos);
                self.falling.swap_remove(i);
                // Enqueue neighbors of the landing position
                for n in neighbors {
                    self.enqueue(n);
                }
                // Don't increment i because swap_remove moved the last element here
            } else {
                // Keep falling
                self.falling[i].position.y -= 1;
                self.falling[i].ticks_falling += 1;
                i += 1;
            }
        }
    }
}

impl Default for VoxelPhysicsState {
    fn default() -> Self {
        Self::new()
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Check whether a voxel at `pos` is structurally supported.
fn is_supported(
    pos: IVec3,
    props: &VoxelPhysicsProperties,
    get_voxel: &impl Fn(IVec3) -> Voxel,
) -> bool {
    // Anchors are always supported
    if props.is_anchor {
        return true;
    }

    // Y=0 is always supported (bedrock level)
    if pos.y <= 0 {
        return true;
    }

    // Directly supported by a solid block below
    let below = get_voxel(pos - IVec3::Y);
    if !below.is_air() {
        return true;
    }

    // Stability check: count solid face-adjacent neighbors
    if props.stability >= 1 {
        let mut solid_neighbors: u8 = 0;
        for neighbor_pos in face_adjacent_6(pos) {
            let neighbor = get_voxel(neighbor_pos);
            if !neighbor.is_air() {
                solid_neighbors += 1;
            }
        }
        if solid_neighbors >= props.stability {
            return true;
        }
    }

    false
}

/// Return the 6 face-adjacent positions (up, down, north, south, east, west).
fn face_adjacent_6(pos: IVec3) -> [IVec3; 6] {
    [
        pos + IVec3::Y,
        pos - IVec3::Y,
        pos + IVec3::X,
        pos - IVec3::X,
        pos + IVec3::Z,
        pos - IVec3::Z,
    ]
}

/// Convert a world-space voxel position to a chunk coordinate using integer floor division.
fn world_pos_to_chunk(pos: IVec3) -> IVec3 {
    IVec3::new(
        pos.x.div_euclid(CHUNK_SIZE),
        pos.y.div_euclid(CHUNK_SIZE),
        pos.z.div_euclid(CHUNK_SIZE),
    )
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// Helper to create a test world backed by a HashMap wrapped in RefCell.
    fn make_world() -> RefCell<HashMap<IVec3, Voxel>> {
        RefCell::new(HashMap::new())
    }

    /// Run a physics tick against a RefCell-wrapped world.
    fn run_tick(
        state: &mut VoxelPhysicsState,
        config: &VoxelPhysicsConfig,
        world: &RefCell<HashMap<IVec3, Voxel>>,
    ) {
        let getter =
            |pos: IVec3| -> Voxel { world.borrow().get(&pos).copied().unwrap_or_else(Voxel::air) };
        let mut setter = |pos: IVec3, v: Voxel| {
            world.borrow_mut().insert(pos, v);
        };
        state.tick(config, &getter, &mut setter);
    }

    fn test_config() -> VoxelPhysicsConfig {
        VoxelPhysicsConfig {
            enabled: true,
            max_evaluations_per_tick: 512,
            max_collapses_per_tick: 64,
            tick_interval: 1,
            validate_tree_placement: true,
        }
    }

    // ── default_physics_for tests ──

    #[test]
    fn test_default_physics_air() {
        let props = default_physics_for(VoxelMaterialId::AIR);
        assert!(!props.affected_by_gravity);
        assert_eq!(props.stability, 0);
        assert!(!props.is_anchor);
        assert!(!props.flows);
    }

    #[test]
    fn test_default_physics_stone() {
        let props = default_physics_for(VoxelMaterialId::STONE);
        assert!(props.affected_by_gravity);
        assert_eq!(props.stability, 3);
        assert!(!props.is_anchor);
        assert!(!props.flows);
    }

    #[test]
    fn test_default_physics_dirt() {
        let props = default_physics_for(VoxelMaterialId::DIRT);
        assert!(props.affected_by_gravity);
        assert_eq!(props.stability, 1);
    }

    #[test]
    fn test_default_physics_grass() {
        let props = default_physics_for(VoxelMaterialId::GRASS);
        assert!(props.affected_by_gravity);
        assert_eq!(props.stability, 1);
    }

    #[test]
    fn test_default_physics_sand() {
        let props = default_physics_for(VoxelMaterialId::SAND);
        assert!(props.affected_by_gravity);
        assert_eq!(props.stability, 0);
        assert!(!props.flows);
    }

    #[test]
    fn test_default_physics_water() {
        let props = default_physics_for(VoxelMaterialId::WATER);
        assert!(!props.affected_by_gravity);
        assert!(props.flows);
    }

    #[test]
    fn test_default_physics_iron_ore() {
        let props = default_physics_for(VoxelMaterialId::IRON_ORE);
        assert!(props.affected_by_gravity);
        assert_eq!(props.stability, 3);
    }

    #[test]
    fn test_default_physics_gold_ore() {
        let props = default_physics_for(VoxelMaterialId::GOLD_ORE);
        assert!(props.affected_by_gravity);
        assert_eq!(props.stability, 3);
    }

    #[test]
    fn test_default_physics_diamond() {
        let props = default_physics_for(VoxelMaterialId::DIAMOND);
        assert!(props.affected_by_gravity);
        assert_eq!(props.stability, 4);
    }

    #[test]
    fn test_default_physics_wood() {
        let props = default_physics_for(VoxelMaterialId::WOOD);
        assert!(props.affected_by_gravity);
        assert_eq!(props.stability, 2);
    }

    #[test]
    fn test_default_physics_leaves() {
        let props = default_physics_for(VoxelMaterialId::LEAVES);
        assert!(props.affected_by_gravity);
        assert_eq!(props.stability, 0);
    }

    #[test]
    fn test_default_physics_lava() {
        let props = default_physics_for(VoxelMaterialId::LAVA);
        assert!(!props.affected_by_gravity);
        assert!(props.flows);
    }

    // ── Enqueue deduplication test ──

    #[test]
    fn test_enqueue_deduplicates() {
        let mut state = VoxelPhysicsState::new();
        let pos = IVec3::new(1, 2, 3);

        state.enqueue(pos);
        assert_eq!(state.queue_size(), 1);

        state.enqueue(pos);
        assert_eq!(state.queue_size(), 1); // still 1, deduplicated

        state.enqueue(IVec3::new(4, 5, 6));
        assert_eq!(state.queue_size(), 2);
    }

    // ── Tick: unsupported voxel collapses ──

    #[test]
    fn test_tick_unsupported_voxel_collapses() {
        let world = make_world();
        // Place a sand voxel floating at y=10 with no neighbors
        let floating_pos = IVec3::new(0, 10, 0);
        world
            .borrow_mut()
            .insert(floating_pos, Voxel::solid(VoxelMaterialId::SAND));

        let mut state = VoxelPhysicsState::new();
        let config = test_config();

        state.enqueue(floating_pos);

        // Tick once
        run_tick(&mut state, &config, &world);

        // The original position should now be air
        assert!(
            world
                .borrow()
                .get(&floating_pos)
                .map_or(true, |v| v.is_air()),
            "Floating voxel should have been removed"
        );

        // There should be a falling voxel
        assert_eq!(state.falling_count(), 1, "Should have one falling voxel");
    }

    // ── Tick: supported voxel stays ──

    #[test]
    fn test_tick_supported_voxel_stays() {
        let world = make_world();
        // Place ground at y=0
        let ground_pos = IVec3::new(0, 0, 0);
        world
            .borrow_mut()
            .insert(ground_pos, Voxel::solid(VoxelMaterialId::STONE));

        // Place a dirt voxel on top at y=1
        let top_pos = IVec3::new(0, 1, 0);
        world
            .borrow_mut()
            .insert(top_pos, Voxel::solid(VoxelMaterialId::DIRT));

        let mut state = VoxelPhysicsState::new();
        let config = test_config();

        state.enqueue(top_pos);

        run_tick(&mut state, &config, &world);

        // The voxel should still be there (supported by ground below)
        let w = world.borrow();
        let v = w.get(&top_pos).expect("Voxel should still exist");
        assert_eq!(v.material, VoxelMaterialId::DIRT);

        // No falling voxels
        assert_eq!(state.falling_count(), 0);
    }

    // ── Tick: budget limits respected ──

    #[test]
    fn test_tick_respects_budget_limits() {
        let world = make_world();
        // Create many floating voxels
        for i in 0..100 {
            let pos = IVec3::new(i, 10, 0);
            world
                .borrow_mut()
                .insert(pos, Voxel::solid(VoxelMaterialId::SAND));
        }

        let mut state = VoxelPhysicsState::new();

        // Enqueue all
        for i in 0..100 {
            state.enqueue(IVec3::new(i, 10, 0));
        }

        let config = VoxelPhysicsConfig {
            enabled: true,
            max_evaluations_per_tick: 10,
            max_collapses_per_tick: 5,
            tick_interval: 1,
            validate_tree_placement: true,
        };

        run_tick(&mut state, &config, &world);

        // Should have at most 5 collapses (max_collapses_per_tick)
        assert!(
            state.falling_count() <= 5,
            "Should respect max_collapses_per_tick, got {}",
            state.falling_count()
        );
    }

    // ── Tick: falling voxel lands ──

    #[test]
    fn test_falling_voxel_lands() {
        let world = make_world();
        // Place ground at y=0
        world
            .borrow_mut()
            .insert(IVec3::new(0, 0, 0), Voxel::solid(VoxelMaterialId::STONE));

        // Place a sand voxel floating at y=3
        let floating_pos = IVec3::new(0, 3, 0);
        world
            .borrow_mut()
            .insert(floating_pos, Voxel::solid(VoxelMaterialId::SAND));

        let mut state = VoxelPhysicsState::new();
        let config = test_config();

        state.enqueue(floating_pos);

        // Tick multiple times until the falling voxel lands
        for _ in 0..10 {
            run_tick(&mut state, &config, &world);
        }

        // The sand should have landed at y=1 (on top of the stone at y=0)
        let w = world.borrow();
        let landed = w.get(&IVec3::new(0, 1, 0));
        assert!(
            landed.is_some() && landed.unwrap().material == VoxelMaterialId::SAND,
            "Sand should have landed at y=1"
        );

        // No more falling voxels
        assert_eq!(state.falling_count(), 0);
    }

    // ── Tick interval gating ──

    #[test]
    fn test_tick_interval_gating() {
        let world = make_world();
        let pos = IVec3::new(0, 10, 0);
        world
            .borrow_mut()
            .insert(pos, Voxel::solid(VoxelMaterialId::SAND));

        let mut state = VoxelPhysicsState::new();
        let config = VoxelPhysicsConfig {
            enabled: true,
            max_evaluations_per_tick: 512,
            max_collapses_per_tick: 64,
            tick_interval: 2,
            validate_tree_placement: true,
        };

        state.enqueue(pos);

        // First tick: counter becomes 1, 1 % 2 != 0, so nothing happens
        run_tick(&mut state, &config, &world);
        assert_eq!(state.falling_count(), 0, "First tick should be skipped");
        assert_eq!(state.queue_size(), 1, "Queue should still have the item");

        // Second tick: counter becomes 2, 2 % 2 == 0, processes
        run_tick(&mut state, &config, &world);
        assert_eq!(state.falling_count(), 1, "Second tick should process");
    }

    // ── Helper tests ──

    #[test]
    fn test_world_pos_to_chunk() {
        assert_eq!(world_pos_to_chunk(IVec3::new(0, 0, 0)), IVec3::ZERO);
        assert_eq!(world_pos_to_chunk(IVec3::new(15, 15, 15)), IVec3::ZERO);
        assert_eq!(
            world_pos_to_chunk(IVec3::new(16, 0, 0)),
            IVec3::new(1, 0, 0)
        );
        assert_eq!(
            world_pos_to_chunk(IVec3::new(-1, 0, 0)),
            IVec3::new(-1, 0, 0)
        );
        assert_eq!(
            world_pos_to_chunk(IVec3::new(-16, 0, 0)),
            IVec3::new(-1, 0, 0)
        );
        assert_eq!(
            world_pos_to_chunk(IVec3::new(-17, 0, 0)),
            IVec3::new(-2, 0, 0)
        );
    }

    #[test]
    fn test_face_adjacent_6() {
        let pos = IVec3::new(5, 5, 5);
        let neighbors = face_adjacent_6(pos);
        assert_eq!(neighbors.len(), 6);
        assert!(neighbors.contains(&IVec3::new(5, 6, 5))); // +Y
        assert!(neighbors.contains(&IVec3::new(5, 4, 5))); // -Y
        assert!(neighbors.contains(&IVec3::new(6, 5, 5))); // +X
        assert!(neighbors.contains(&IVec3::new(4, 5, 5))); // -X
        assert!(neighbors.contains(&IVec3::new(5, 5, 6))); // +Z
        assert!(neighbors.contains(&IVec3::new(5, 5, 4))); // -Z
    }

    #[test]
    fn test_reset_clears_all_state() {
        let mut state = VoxelPhysicsState::new();
        state.enqueue(IVec3::new(1, 2, 3));
        state.dirty_chunks.insert(IVec3::ZERO);
        state.falling.push(FallingVoxel {
            position: IVec3::new(0, 5, 0),
            material: VoxelMaterialId::SAND,
            density: 1.0,
            ticks_falling: 0,
        });
        state.tick_counter = 42;

        state.reset();

        assert_eq!(state.queue_size(), 0);
        assert_eq!(state.falling_count(), 0);
        assert!(state.take_dirty_chunks().is_empty());
        assert_eq!(state.tick_counter, 0);
    }

    // ── Stability support test (stone with neighbors) ──

    #[test]
    fn test_stability_support_from_neighbors() {
        let world = make_world();
        // Place stone at y=5 with no block below but 3 solid neighbors
        // Stone has stability=3, so 3 neighbors should be enough
        let pos = IVec3::new(5, 5, 5);
        world
            .borrow_mut()
            .insert(pos, Voxel::solid(VoxelMaterialId::STONE));
        world
            .borrow_mut()
            .insert(IVec3::new(6, 5, 5), Voxel::solid(VoxelMaterialId::STONE));
        world
            .borrow_mut()
            .insert(IVec3::new(4, 5, 5), Voxel::solid(VoxelMaterialId::STONE));
        world
            .borrow_mut()
            .insert(IVec3::new(5, 5, 6), Voxel::solid(VoxelMaterialId::STONE));

        let mut state = VoxelPhysicsState::new();
        let config = test_config();

        state.enqueue(pos);

        run_tick(&mut state, &config, &world);

        // Stone should remain (3 neighbors >= stability of 3)
        let w = world.borrow();
        let v = w.get(&pos).expect("Stone should still exist");
        assert_eq!(v.material, VoxelMaterialId::STONE);
        assert_eq!(state.falling_count(), 0);
    }
}
