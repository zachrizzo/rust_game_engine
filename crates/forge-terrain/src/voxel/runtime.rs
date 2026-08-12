use std::collections::{BTreeMap, HashSet};

use glam::{IVec3, Vec3};
use serde::{Deserialize, Serialize};

use super::chunk::VoxelChunk;
use super::config::VoxelWorldConfig;
use super::generation::{
    chunk_world_origin, generate_chunk_with_resolution, replay_fill_region_edit,
    replay_sculpt_sphere_edit, replay_set_voxel_edit,
};
use super::settings::{VoxelEditOp, VoxelWorldSettings};
use super::world::VoxelWorld;
use super::{
    Voxel, VoxelMaterial, VoxelMaterialId, clamp01, default_materials, safe_voxel_scale,
    world_to_chunk_local,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoxelRuntimeState {
    pub settings: VoxelWorldSettings,
    pub world: VoxelWorld,
    pub loaded_chunks: HashSet<IVec3>,
    pub dirty_chunks: HashSet<IVec3>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoxelRaycastHit {
    pub voxel_position: IVec3,
    pub material_id: VoxelMaterialId,
    pub material_name: Option<String>,
    pub hit_point: Vec3,
    pub face_normal: IVec3,
    pub distance: f32,
    pub adjacent_cell: IVec3,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VoxelEditRequest {
    SetVoxel {
        position: IVec3,
        voxel: Voxel,
    },
    FillRegion {
        min: IVec3,
        max: IVec3,
        voxel: Voxel,
    },
    SculptSphere {
        center: Vec3,
        radius: f32,
        voxel: Voxel,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoxelEditResult {
    pub changed_voxels: usize,
    pub dirty_chunks: Vec<IVec3>,
    pub edit: VoxelEditOp,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoxelSaveData {
    pub settings: VoxelWorldSettings,
    pub seed: u64,
    pub edits: Vec<VoxelEditOp>,
    pub loaded_chunks: Vec<IVec3>,
    pub dirty_chunks: Vec<IVec3>,
    pub metadata: BTreeMap<String, String>,
}

impl Default for VoxelSaveData {
    fn default() -> Self {
        let settings = VoxelWorldSettings::default();
        Self {
            seed: settings.world_gen.seed,
            edits: settings.edits.clone(),
            settings,
            loaded_chunks: Vec::new(),
            dirty_chunks: Vec::new(),
            metadata: BTreeMap::new(),
        }
    }
}

impl VoxelRuntimeState {
    pub fn new(settings: VoxelWorldSettings) -> Self {
        Self::from_settings(settings)
    }

    pub fn from_settings(settings: VoxelWorldSettings) -> Self {
        let world = VoxelWorld::from_settings(&settings);
        let loaded_chunks = world.chunks.keys().copied().collect();
        Self {
            settings,
            world,
            loaded_chunks,
            dirty_chunks: HashSet::new(),
        }
    }

    pub fn seed(&self) -> u64 {
        self.settings.world_gen.seed
    }

    pub fn edits(&self) -> &[VoxelEditOp] {
        &self.settings.edits
    }

    pub fn loaded_chunk_count(&self) -> usize {
        self.loaded_chunks.len()
    }

    pub fn loaded_chunks(&self) -> Vec<IVec3> {
        sorted_ivec3s(self.loaded_chunks.iter().copied())
    }

    pub fn dirty_chunks(&self) -> Vec<IVec3> {
        sorted_ivec3s(self.dirty_chunks.iter().copied())
    }

    pub fn clear_dirty_chunks(&mut self) {
        self.dirty_chunks.clear();
    }

    pub fn stream_chunks_around(&mut self, center: Vec3, radius: u32) -> Vec<IVec3> {
        self.settings.chunk_load_radius = radius;
        self.world.config.chunk_load_radius = radius;
        let target = chunk_positions_around(&self.world.config, center, radius);
        self.set_loaded_chunks(target)
    }

    pub fn set_loaded_chunks(&mut self, positions: impl IntoIterator<Item = IVec3>) -> Vec<IVec3> {
        let target: HashSet<_> = positions.into_iter().collect();
        self.world.chunks.retain(|pos, _| target.contains(pos));

        let mut newly_loaded = Vec::new();
        for pos in &target {
            if self.world.chunks.contains_key(pos) {
                continue;
            }

            let chunk = generate_chunk_for_world(&self.world, *pos);
            let mut chunk = chunk;
            apply_edit_log_to_chunk(
                &mut chunk,
                *pos,
                &self.world.config,
                &self.world.materials,
                &self.settings.edits,
            );
            self.world.chunks.insert(*pos, chunk);
            self.dirty_chunks.insert(*pos);
            newly_loaded.push(*pos);
        }

        self.loaded_chunks = target;
        sorted_ivec3s(newly_loaded)
    }

    /// Grow-only, budgeted streaming. Ensures chunks within `radius` of `center`
    /// become loaded, but generates at most `max_new` chunks per call and NEVER
    /// unloads existing chunks. This avoids the per-frame stall caused by
    /// generating many 64³ chunks at once when the load window shifts across a
    /// chunk boundary (the cause of "the game freezes every time a chunk loads").
    /// Newly generated chunks are marked dirty; nearest-to-centre chunks are
    /// generated first. Returns the number of in-range chunks still not loaded,
    /// so callers can keep ticking each frame until it reaches 0.
    pub fn stream_chunks_budgeted(&mut self, center: Vec3, radius: u32, max_new: usize) -> usize {
        self.settings.chunk_load_radius = radius;
        self.world.config.chunk_load_radius = radius;
        let target = chunk_positions_around(&self.world.config, center, radius);

        // Centre chunk, for nearest-first ordering so the area around the player
        // fills in before distant edges.
        let span = self.world.config.chunk_world_span();
        let center_chunk = IVec3::new(
            (center.x / span).floor() as i32,
            0,
            (center.z / span).floor() as i32,
        );

        let mut missing: Vec<IVec3> = target
            .iter()
            .copied()
            .filter(|pos| !self.world.chunks.contains_key(pos))
            .collect();
        // Steady state (everything in range already loaded) is the common
        // per-frame case — skip the sort and bookkeeping entirely.
        if missing.is_empty() {
            return 0;
        }
        missing.sort_by_key(|p| {
            let d = *p - center_chunk;
            d.x * d.x + d.y * d.y + d.z * d.z
        });

        let mut generated = 0;
        for pos in missing.iter().copied() {
            if generated >= max_new {
                break;
            }
            let mut chunk = generate_chunk_for_world(&self.world, pos);
            apply_edit_log_to_chunk(
                &mut chunk,
                pos,
                &self.world.config,
                &self.world.materials,
                &self.settings.edits,
            );
            self.world.chunks.insert(pos, chunk);
            self.dirty_chunks.insert(pos);
            self.loaded_chunks.insert(pos);
            generated += 1;
        }

        missing.len() - generated
    }

    /// Return a snapshot of the current generation parameters for use in
    /// off-thread chunk generation. Uses `world.config` (not `settings`) so
    /// that fields like `smoothness` match the values already applied at
    /// runtime (see `as_world_config`).
    pub fn gen_snapshot(&self) -> ChunkGenSnapshot {
        ChunkGenSnapshot {
            config: self.world.config.clone(),
            world_gen: self.world.config.world_gen.clone(),
            materials: self.world.materials.clone(),
            edits: self.settings.edits.clone(),
        }
    }

    /// Insert a fully-generated chunk into the world without regenerating it.
    /// Marks it dirty so `voxel_chunk_render_system` meshes it next frame.
    /// Returns `true` if the chunk was inserted; `false` if it was already
    /// present (the caller can discard the duplicate in that case).
    pub fn insert_generated_chunk(&mut self, pos: IVec3, chunk: VoxelChunk) -> bool {
        if self.world.chunks.contains_key(&pos) {
            return false;
        }
        self.world.chunks.insert(pos, chunk);
        self.dirty_chunks.insert(pos);
        self.loaded_chunks.insert(pos);
        true
    }

    /// Return the set of chunk positions that should be loaded for the given
    /// player position and streaming radius — a public wrapper around the
    /// private `chunk_positions_around` helper.
    pub fn target_chunks_around(&self, center: Vec3, radius: u32) -> Vec<IVec3> {
        chunk_positions_around(&self.world.config, center, radius)
            .into_iter()
            .collect()
    }

    /// Returns `true` when the chunk at `pos` is already present in the world.
    pub fn is_chunk_loaded(&self, pos: IVec3) -> bool {
        self.world.chunks.contains_key(&pos)
    }
}

/// A cloneable, `Send + 'static` snapshot of world-generation parameters used
/// to drive off-thread chunk generation without touching `VoxelRuntimeState`.
#[derive(Clone, Debug)]
pub struct ChunkGenSnapshot {
    pub config: VoxelWorldConfig,
    pub world_gen: super::config::WorldGenConfig,
    pub materials: Vec<VoxelMaterial>,
    pub edits: Vec<VoxelEditOp>,
}

impl Default for ChunkGenSnapshot {
    fn default() -> Self {
        let config = VoxelWorldConfig::default();
        Self {
            world_gen: config.world_gen.clone(),
            config,
            materials: default_materials(),
            edits: Vec::new(),
        }
    }
}

/// Generate a chunk off the main thread from a `ChunkGenSnapshot`, then apply
/// the persisted edit log.  Mirrors the synchronous path in
/// `stream_chunks_budgeted` exactly: `generate_chunk_with_resolution` followed
/// by `apply_edit_log_to_chunk`.
pub fn generate_chunk_from_snapshot(pos: IVec3, snap: &ChunkGenSnapshot) -> VoxelChunk {
    let mut chunk = generate_chunk_with_resolution(
        pos,
        &snap.world_gen,
        snap.config.chunk_resolution(),
        snap.config.effective_voxel_scale(),
    );
    apply_edit_log_to_chunk(
        &mut chunk,
        pos,
        &snap.config,
        &snap.materials,
        &snap.edits,
    );
    chunk
}

pub fn raycast_voxels(
    world: &VoxelWorld,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
) -> Option<VoxelRaycastHit> {
    if !origin.is_finite() || !direction.is_finite() || max_distance <= 0.0 {
        return None;
    }

    let direction_length = direction.length();
    if direction_length <= f32::EPSILON {
        return None;
    }

    let dir = direction / direction_length;
    let voxel_scale = safe_voxel_scale(world.config.effective_voxel_scale());
    let mut cell = world_point_to_voxel_cell(origin, voxel_scale);
    let mut distance = 0.0;
    let mut face_normal = IVec3::ZERO;

    let step = IVec3::new(
        if dir.x > 0.0 { 1 } else { -1 },
        if dir.y > 0.0 { 1 } else { -1 },
        if dir.z > 0.0 { 1 } else { -1 },
    );

    let mut t_max = Vec3::new(
        axis_t_max(origin.x, dir.x, cell.x, step.x, voxel_scale),
        axis_t_max(origin.y, dir.y, cell.y, step.y, voxel_scale),
        axis_t_max(origin.z, dir.z, cell.z, step.z, voxel_scale),
    );
    let t_delta = Vec3::new(
        axis_t_delta(dir.x, voxel_scale),
        axis_t_delta(dir.y, voxel_scale),
        axis_t_delta(dir.z, voxel_scale),
    );

    while distance <= max_distance {
        let voxel = world.get_voxel(cell.x, cell.y, cell.z);
        if !voxel.is_air() {
            return Some(VoxelRaycastHit {
                voxel_position: cell,
                material_id: voxel.material,
                material_name: material_name_for_id_optional(&world.materials, voxel.material),
                hit_point: origin + dir * distance,
                face_normal,
                distance,
                adjacent_cell: cell + face_normal,
            });
        }

        if t_max.x <= t_max.y && t_max.x <= t_max.z {
            distance = t_max.x;
            if distance > max_distance {
                break;
            }
            cell.x += step.x;
            face_normal = IVec3::new(-step.x, 0, 0);
            t_max.x += t_delta.x;
        } else if t_max.y <= t_max.z {
            distance = t_max.y;
            if distance > max_distance {
                break;
            }
            cell.y += step.y;
            face_normal = IVec3::new(0, -step.y, 0);
            t_max.y += t_delta.y;
        } else {
            distance = t_max.z;
            if distance > max_distance {
                break;
            }
            cell.z += step.z;
            face_normal = IVec3::new(0, 0, -step.z);
            t_max.z += t_delta.z;
        }
    }

    None
}

pub fn apply_voxel_edit(
    runtime: &mut VoxelRuntimeState,
    request: VoxelEditRequest,
) -> VoxelEditResult {
    let result = apply_voxel_edit_to_world(&mut runtime.world, &request);
    runtime.settings.edits.push(result.edit.clone());
    runtime.loaded_chunks = runtime.world.chunks.keys().copied().collect();
    runtime
        .dirty_chunks
        .extend(result.dirty_chunks.iter().copied());
    result
}

pub fn apply_voxel_edit_to_world(
    world: &mut VoxelWorld,
    request: &VoxelEditRequest,
) -> VoxelEditResult {
    let edit = edit_op_from_request(world, request);
    let mut dirty_chunks = HashSet::new();
    let changed_voxels = match request {
        VoxelEditRequest::SetVoxel { position, voxel } => {
            set_world_voxel(world, *position, normalize_voxel(*voxel), &mut dirty_chunks)
        }
        VoxelEditRequest::FillRegion { min, max, voxel } => fill_world_region(
            world,
            *min,
            *max,
            normalize_voxel(*voxel),
            &mut dirty_chunks,
        ),
        VoxelEditRequest::SculptSphere {
            center,
            radius,
            voxel,
        } => sculpt_world_sphere(
            world,
            *center,
            *radius,
            normalize_voxel(*voxel),
            &mut dirty_chunks,
        ),
    };

    VoxelEditResult {
        changed_voxels,
        dirty_chunks: sorted_ivec3s(dirty_chunks),
        edit,
    }
}

pub fn save_seed_and_edits(
    runtime: &VoxelRuntimeState,
    metadata: Option<BTreeMap<String, String>>,
) -> VoxelSaveData {
    let settings = runtime.settings.clone();

    VoxelSaveData {
        seed: settings.world_gen.seed,
        edits: settings.edits.clone(),
        loaded_chunks: runtime.loaded_chunks(),
        dirty_chunks: runtime.dirty_chunks(),
        metadata: metadata.unwrap_or_default(),
        settings,
    }
}

pub fn load_seed_and_edits(save_data: &VoxelSaveData) -> VoxelRuntimeState {
    let mut settings = save_data.settings.clone();
    settings.world_gen.seed = save_data.seed;
    settings.edits = save_data.edits.clone();

    let mut runtime = VoxelRuntimeState::from_settings(settings);
    if !save_data.loaded_chunks.is_empty() {
        runtime.set_loaded_chunks(save_data.loaded_chunks.iter().copied());
    }
    runtime
        .dirty_chunks
        .extend(save_data.dirty_chunks.iter().copied());
    runtime
}

fn chunk_positions_around(config: &VoxelWorldConfig, center: Vec3, radius: u32) -> HashSet<IVec3> {
    let span = config.chunk_world_span();
    let center_chunk = IVec3::new(
        (center.x / span).floor() as i32,
        0,
        (center.z / span).floor() as i32,
    );
    let radius = radius as i32;
    let y_chunks = config.vertical_chunk_count() as i32;
    let mut positions = HashSet::new();

    for cx in center_chunk.x - radius..=center_chunk.x + radius {
        for cy in 0..y_chunks {
            for cz in center_chunk.z - radius..=center_chunk.z + radius {
                positions.insert(IVec3::new(cx, cy, cz));
            }
        }
    }

    positions
}

fn generate_chunk_for_world(world: &VoxelWorld, chunk_pos: IVec3) -> VoxelChunk {
    generate_chunk_with_resolution(
        chunk_pos,
        &world.config.world_gen,
        world.config.chunk_resolution(),
        world.config.effective_voxel_scale(),
    )
}

/// Replay the persisted edit log onto a single chunk. This is the one shared
/// edit-replay path — used both for full-world rebuilds
/// (`VoxelWorld::apply_edits`) and for chunks streamed in at runtime.
pub(crate) fn apply_edit_log_to_chunk(
    chunk: &mut VoxelChunk,
    chunk_pos: IVec3,
    config: &VoxelWorldConfig,
    materials: &[VoxelMaterial],
    edits: &[VoxelEditOp],
) {
    let origin = chunk_world_origin(chunk_pos);
    let resolution = config.chunk_resolution();
    let voxel_scale = config.effective_voxel_scale();

    for edit in edits {
        match edit {
            VoxelEditOp::SetVoxel {
                pos,
                material,
                density,
            } => replay_set_voxel_edit(
                chunk,
                origin,
                resolution,
                voxel_scale,
                *pos,
                material_id_by_name(materials, material),
                *density,
            ),
            VoxelEditOp::FillRegion {
                min,
                max,
                material,
                density,
            } => replay_fill_region_edit(
                chunk,
                origin,
                resolution,
                voxel_scale,
                *min,
                *max,
                material_id_by_name(materials, material),
                *density,
            ),
            VoxelEditOp::SculptSphere {
                center,
                radius,
                material,
                density,
            } => replay_sculpt_sphere_edit(
                chunk,
                origin,
                resolution,
                voxel_scale,
                *center,
                *radius,
                material_id_by_name(materials, material),
                *density,
            ),
        }
    }
}

fn set_world_voxel(
    world: &mut VoxelWorld,
    position: IVec3,
    voxel: Voxel,
    dirty_chunks: &mut HashSet<IVec3>,
) -> usize {
    // `position` is a voxel index (matching `VoxelWorld::get_voxel` and the cells
    // returned by `raycast_voxels`), so decompose it directly into chunk + local
    // indices. Do NOT route it through `world_point_to_chunk_local`, which expects a
    // world-space point in meters and would divide by `voxel_scale` — that only
    // coincides with index space when `voxel_scale == 1.0`.
    let resolution = world.config.chunk_resolution();
    let res_i = resolution as i32;
    let (cx, lx) = world_to_chunk_local(position.x, res_i);
    let (cy, ly) = world_to_chunk_local(position.y, res_i);
    let (cz, lz) = world_to_chunk_local(position.z, res_i);
    let chunk_pos = IVec3::new(cx, cy, cz);
    let chunk = ensure_generated_chunk(world, chunk_pos);
    let old = chunk.get_voxel(lx, ly, lz);
    if old == voxel {
        return 0;
    }

    chunk.set_voxel(lx, ly, lz, voxel);
    mark_dirty_for_local(dirty_chunks, chunk_pos, lx, ly, lz, resolution);
    1
}

fn fill_world_region(
    world: &mut VoxelWorld,
    min: IVec3,
    max: IVec3,
    voxel: Voxel,
    dirty_chunks: &mut HashSet<IVec3>,
) -> usize {
    let request_min = min;
    let request_max = max;
    let min = request_min.min(request_max);
    let max = request_min.max(request_max);
    mutate_voxel_aabb_chunks(world, min, max, dirty_chunks, |_| true, voxel)
}

fn sculpt_world_sphere(
    world: &mut VoxelWorld,
    center: Vec3,
    radius: f32,
    voxel: Voxel,
    dirty_chunks: &mut HashSet<IVec3>,
) -> usize {
    if !center.is_finite() || !radius.is_finite() {
        return 0;
    }

    let radius = radius.max(0.0);
    let min = IVec3::new(
        (center.x - radius).floor() as i32,
        (center.y - radius).floor() as i32,
        (center.z - radius).floor() as i32,
    );
    let max = IVec3::new(
        (center.x + radius).ceil() as i32,
        (center.y + radius).ceil() as i32,
        (center.z + radius).ceil() as i32,
    );
    let radius_sq = radius * radius;

    mutate_voxel_aabb_chunks(
        world,
        min,
        max,
        dirty_chunks,
        |world_pos| world_pos.as_vec3().distance_squared(center) <= radius_sq,
        voxel,
    )
}

fn mutate_voxel_aabb_chunks(
    world: &mut VoxelWorld,
    min: IVec3,
    max: IVec3,
    dirty_chunks: &mut HashSet<IVec3>,
    mut should_edit: impl FnMut(IVec3) -> bool,
    voxel: Voxel,
) -> usize {
    let resolution = world.config.chunk_resolution();
    let res_i = resolution as i32;
    let min_chunk = IVec3::new(
        min.x.div_euclid(res_i),
        min.y.div_euclid(res_i),
        min.z.div_euclid(res_i),
    );
    let max_chunk = IVec3::new(
        max.x.div_euclid(res_i),
        max.y.div_euclid(res_i),
        max.z.div_euclid(res_i),
    );
    let chunk_min = min_chunk.min(max_chunk);
    let chunk_max = min_chunk.max(max_chunk);
    let mut changed = 0;

    for cx in chunk_min.x..=chunk_max.x {
        for cy in chunk_min.y..=chunk_max.y {
            for cz in chunk_min.z..=chunk_max.z {
                let chunk_pos = IVec3::new(cx, cy, cz);
                let base = chunk_pos * res_i;
                let start_x = (min.x - base.x).clamp(0, res_i - 1) as usize;
                let end_x = (max.x - base.x).clamp(0, res_i - 1) as usize;
                let start_y = (min.y - base.y).clamp(0, res_i - 1) as usize;
                let end_y = (max.y - base.y).clamp(0, res_i - 1) as usize;
                let start_z = (min.z - base.z).clamp(0, res_i - 1) as usize;
                let end_z = (max.z - base.z).clamp(0, res_i - 1) as usize;
                let chunk = ensure_generated_chunk(world, chunk_pos);

                for lx in start_x..=end_x {
                    for ly in start_y..=end_y {
                        for lz in start_z..=end_z {
                            let world_pos = IVec3::new(
                                base.x + lx as i32,
                                base.y + ly as i32,
                                base.z + lz as i32,
                            );
                            if !should_edit(world_pos) {
                                continue;
                            }

                            let old = chunk.get_voxel(lx, ly, lz);
                            if old == voxel {
                                continue;
                            }

                            chunk.set_voxel(lx, ly, lz, voxel);
                            mark_dirty_for_local(dirty_chunks, chunk_pos, lx, ly, lz, resolution);
                            changed += 1;
                        }
                    }
                }
            }
        }
    }

    changed
}

fn ensure_generated_chunk(world: &mut VoxelWorld, chunk_pos: IVec3) -> &mut VoxelChunk {
    if !world.chunks.contains_key(&chunk_pos) {
        let chunk = generate_chunk_for_world(world, chunk_pos);
        world.chunks.insert(chunk_pos, chunk);
    }
    world
        .chunks
        .get_mut(&chunk_pos)
        .expect("chunk was inserted")
}

fn world_point_to_voxel_cell(point: Vec3, voxel_scale: f32) -> IVec3 {
    IVec3::new(
        (point.x / voxel_scale).floor() as i32,
        (point.y / voxel_scale).floor() as i32,
        (point.z / voxel_scale).floor() as i32,
    )
}

fn axis_t_max(origin: f32, direction: f32, cell: i32, step: i32, voxel_scale: f32) -> f32 {
    if direction.abs() <= f32::EPSILON {
        return f32::INFINITY;
    }

    let boundary = if step > 0 {
        (cell + 1) as f32 * voxel_scale
    } else {
        cell as f32 * voxel_scale
    };
    ((boundary - origin) / direction).max(0.0)
}

fn axis_t_delta(direction: f32, voxel_scale: f32) -> f32 {
    if direction.abs() <= f32::EPSILON {
        f32::INFINITY
    } else {
        voxel_scale / direction.abs()
    }
}

fn mark_dirty_for_local(
    dirty_chunks: &mut HashSet<IVec3>,
    chunk_pos: IVec3,
    lx: usize,
    ly: usize,
    lz: usize,
    resolution: usize,
) {
    dirty_chunks.insert(chunk_pos);

    if lx == 0 {
        dirty_chunks.insert(chunk_pos - IVec3::X);
    }
    if lx + 1 == resolution {
        dirty_chunks.insert(chunk_pos + IVec3::X);
    }
    if ly == 0 {
        dirty_chunks.insert(chunk_pos - IVec3::Y);
    }
    if ly + 1 == resolution {
        dirty_chunks.insert(chunk_pos + IVec3::Y);
    }
    if lz == 0 {
        dirty_chunks.insert(chunk_pos - IVec3::Z);
    }
    if lz + 1 == resolution {
        dirty_chunks.insert(chunk_pos + IVec3::Z);
    }
}

fn edit_op_from_request(world: &VoxelWorld, request: &VoxelEditRequest) -> VoxelEditOp {
    match request {
        VoxelEditRequest::SetVoxel { position, voxel } => VoxelEditOp::SetVoxel {
            pos: ivec3_to_array(*position),
            material: material_name_for_id(&world.materials, voxel.material),
            density: clamp01(voxel.density),
        },
        VoxelEditRequest::FillRegion { min, max, voxel } => VoxelEditOp::FillRegion {
            min: ivec3_to_array(*min),
            max: ivec3_to_array(*max),
            material: material_name_for_id(&world.materials, voxel.material),
            density: clamp01(voxel.density),
        },
        VoxelEditRequest::SculptSphere {
            center,
            radius,
            voxel,
        } => VoxelEditOp::SculptSphere {
            center: [center.x, center.y, center.z],
            radius: radius.max(0.0),
            material: material_name_for_id(&world.materials, voxel.material),
            density: clamp01(voxel.density),
        },
    }
}

fn normalize_voxel(voxel: Voxel) -> Voxel {
    Voxel {
        material: voxel.material,
        density: clamp01(voxel.density),
    }
}

fn material_id_by_name(materials: &[VoxelMaterial], name: &str) -> VoxelMaterialId {
    materials
        .iter()
        .find(|material| material.name.eq_ignore_ascii_case(name))
        .map(|material| material.id)
        .unwrap_or_else(|| {
            let normalized = name.to_ascii_lowercase();
            match normalized.as_str() {
                "air" => VoxelMaterialId::AIR,
                "stone" => VoxelMaterialId::STONE,
                "dirt" => VoxelMaterialId::DIRT,
                "grass" => VoxelMaterialId::GRASS,
                "sand" => VoxelMaterialId::SAND,
                "water" => VoxelMaterialId::WATER,
                "iron ore" | "iron_ore" => VoxelMaterialId::IRON_ORE,
                "gold ore" | "gold_ore" => VoxelMaterialId::GOLD_ORE,
                "diamond" => VoxelMaterialId::DIAMOND,
                "wood" => VoxelMaterialId::WOOD,
                "leaves" => VoxelMaterialId::LEAVES,
                "lava" => VoxelMaterialId::LAVA,
                other => other
                    .strip_prefix("material_")
                    .unwrap_or(other)
                    .parse::<u16>()
                    .map(VoxelMaterialId)
                    .unwrap_or(VoxelMaterialId::STONE),
            }
        })
}

fn material_name_for_id(materials: &[VoxelMaterial], id: VoxelMaterialId) -> String {
    material_name_for_id_optional(materials, id).unwrap_or_else(|| format!("material_{}", id.0))
}

fn material_name_for_id_optional(
    materials: &[VoxelMaterial],
    id: VoxelMaterialId,
) -> Option<String> {
    materials
        .iter()
        .find(|material| material.id == id)
        .map(|material| material.name.clone())
        .or_else(|| {
            default_materials()
                .into_iter()
                .find(|material| material.id == id)
                .map(|material| material.name)
        })
}

fn sorted_ivec3s(positions: impl IntoIterator<Item = IVec3>) -> Vec<IVec3> {
    let mut positions: Vec<_> = positions.into_iter().collect();
    positions.sort_by_key(|pos| (pos.x, pos.y, pos.z));
    positions
}

fn ivec3_to_array(value: IVec3) -> [i32; 3] {
    [value.x, value.y, value.z]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small_settings(radius: u32) -> VoxelWorldSettings {
        let mut settings = VoxelWorldSettings::default();
        settings.chunk_load_radius = radius;
        settings.voxel_size = 8.0;
        settings.world_gen.seed = 7;
        settings.world_gen.base_height = 1;
        settings.world_gen.height_amplitude = 0;
        settings.world_gen.sea_level = 0;
        settings.world_gen.ores.clear();
        for biome in &mut settings.world_gen.biomes {
            biome.tree_density = 0.0;
            biome.tree_config = None;
        }
        settings
    }

    #[test]
    fn streaming_chunk_count_changes_and_loads() {
        let settings = small_settings(0);
        let mut runtime = VoxelRuntimeState::from_settings(settings);

        assert_eq!(runtime.loaded_chunk_count(), 1);

        let newly_loaded = runtime.stream_chunks_around(Vec3::new(16.0, 0.0, 0.0), 1);

        assert_eq!(runtime.loaded_chunk_count(), 9);
        assert_eq!(newly_loaded.len(), 8);
        assert!(runtime.loaded_chunks.contains(&IVec3::new(1, 0, 0)));
        assert!(runtime.dirty_chunks.contains(&IVec3::new(1, 0, 0)));
    }

    #[test]
    fn stream_chunks_budgeted_caps_new_chunks_and_is_grow_only() {
        let settings = small_settings(0);
        let mut runtime = VoxelRuntimeState::from_settings(settings);
        let before = runtime.loaded_chunk_count(); // 1 (origin)

        // Budget of 2: a single call generates at most 2 new chunks even though the
        // target window has many missing — this is what prevents the per-frame
        // freeze (no big batch generated at once).
        let r1 = runtime.stream_chunks_budgeted(Vec3::new(64.0, 0.0, 0.0), 1, 2);
        assert!(
            runtime.loaded_chunk_count() <= before + 2,
            "must generate at most max_new=2 chunks per call"
        );
        assert!(r1 > 0, "should still report missing target chunks");
        // Grow-only: the origin chunk is outside the new (64,0,0) window but is NOT
        // unloaded (no re-generation churn when the player moves back).
        assert!(
            runtime.loaded_chunks.contains(&IVec3::ZERO),
            "grow-only streaming must not unload existing chunks"
        );

        // Repeated budgeted calls eventually load the whole window.
        let mut remaining = r1;
        for _ in 0..30 {
            remaining = runtime.stream_chunks_budgeted(Vec3::new(64.0, 0.0, 0.0), 1, 2);
            if remaining == 0 {
                break;
            }
        }
        assert_eq!(remaining, 0, "all target chunks load over multiple frames");
    }

    #[test]
    fn edit_changes_voxel_and_logs_op() {
        let settings = small_settings(0);
        let mut runtime = VoxelRuntimeState::from_settings(settings);
        let request = VoxelEditRequest::SetVoxel {
            position: IVec3::ZERO,
            voxel: Voxel::solid(VoxelMaterialId::DIRT),
        };

        let result = apply_voxel_edit(&mut runtime, request);

        assert_eq!(result.changed_voxels, 1);
        assert_eq!(
            runtime.world.get_voxel(0, 0, 0).material,
            VoxelMaterialId::DIRT
        );
        assert_eq!(runtime.settings.edits.len(), 1);
        assert!(runtime.dirty_chunks.contains(&IVec3::ZERO));
        assert!(runtime.dirty_chunks.contains(&IVec3::new(-1, 0, 0)));
    }

    #[test]
    fn fill_region_uses_voxel_grid_at_non_unit_scale() {
        let settings = small_settings(0);
        let mut runtime = VoxelRuntimeState::from_settings(settings);

        let result = apply_voxel_edit(
            &mut runtime,
            VoxelEditRequest::FillRegion {
                min: IVec3::new(1, 0, 0),
                max: IVec3::new(1, 0, 0),
                voxel: Voxel::solid(VoxelMaterialId::DIAMOND),
            },
        );

        assert_eq!(result.changed_voxels, 1);
        assert_eq!(
            runtime.world.get_voxel(1, 0, 0).material,
            VoxelMaterialId::DIAMOND
        );
        assert_ne!(
            runtime.world.get_voxel(0, 0, 0).material,
            VoxelMaterialId::DIAMOND
        );
    }

    #[test]
    fn sculpt_sphere_uses_voxel_grid_at_non_unit_scale() {
        let settings = small_settings(0);
        let mut runtime = VoxelRuntimeState::from_settings(settings);

        let result = apply_voxel_edit(
            &mut runtime,
            VoxelEditRequest::SculptSphere {
                center: Vec3::new(1.0, 0.0, 0.0),
                radius: 0.1,
                voxel: Voxel::solid(VoxelMaterialId::DIAMOND),
            },
        );

        assert_eq!(result.changed_voxels, 1);
        assert_eq!(
            runtime.world.get_voxel(1, 0, 0).material,
            VoxelMaterialId::DIAMOND
        );
        assert_ne!(
            runtime.world.get_voxel(0, 0, 0).material,
            VoxelMaterialId::DIAMOND
        );
    }

    #[test]
    fn raycast_hits_nearest_block_and_adjacent_cell() {
        let config = VoxelWorldConfig {
            chunk_load_radius: 0,
            voxel_scale: 1.0,
            ..Default::default()
        };
        let mut world = VoxelWorld::new(config);
        let mut chunk = VoxelChunk::with_resolution(IVec3::ZERO, 16);
        chunk.set_voxel(3, 1, 1, Voxel::solid(VoxelMaterialId::STONE));
        world.chunks.insert(IVec3::ZERO, chunk);

        let hit = raycast_voxels(&world, Vec3::new(0.25, 1.0, 1.0), Vec3::X, 10.0)
            .expect("ray should hit the stone voxel");

        assert_eq!(hit.voxel_position, IVec3::new(3, 1, 1));
        assert_eq!(hit.material_id, VoxelMaterialId::STONE);
        assert_eq!(hit.material_name.as_deref(), Some("Stone"));
        assert_eq!(hit.face_normal, IVec3::new(-1, 0, 0));
        assert_eq!(hit.adjacent_cell, IVec3::new(2, 1, 1));
        assert!((hit.distance - 2.75).abs() < 1e-6);
    }

    #[test]
    fn save_load_round_trip_preserves_non_unit_scale_cell_edits() {
        let settings = small_settings(0);
        let mut runtime = VoxelRuntimeState::from_settings(settings);
        apply_voxel_edit(
            &mut runtime,
            VoxelEditRequest::SetVoxel {
                position: IVec3::new(1, 0, 0),
                voxel: Voxel::solid(VoxelMaterialId::DIAMOND),
            },
        );

        let save_data = save_seed_and_edits(&runtime, None);
        let loaded = load_seed_and_edits(&save_data);

        assert_eq!(
            loaded.world.get_voxel(1, 0, 0).material,
            VoxelMaterialId::DIAMOND
        );
        assert_ne!(
            loaded.world.get_voxel(0, 0, 0).material,
            VoxelMaterialId::DIAMOND
        );
    }

    #[test]
    fn save_load_round_trip_restores_seed_edits_and_chunks() {
        let mut settings = small_settings(0);
        settings.world_gen.seed = 99;
        let mut runtime = VoxelRuntimeState::from_settings(settings);
        apply_voxel_edit(
            &mut runtime,
            VoxelEditRequest::SetVoxel {
                position: IVec3::ZERO,
                voxel: Voxel::solid(VoxelMaterialId::DIRT),
            },
        );
        runtime.stream_chunks_around(Vec3::new(16.0, 0.0, 0.0), 1);

        let mut metadata = BTreeMap::new();
        metadata.insert("player".to_string(), "test-runner".to_string());

        let save_data = save_seed_and_edits(&runtime, Some(metadata.clone()));
        let loaded = load_seed_and_edits(&save_data);

        assert_eq!(save_data.metadata, metadata);
        assert_eq!(loaded.seed(), 99);
        assert_eq!(loaded.edits(), runtime.edits());
        assert_eq!(loaded.loaded_chunks(), runtime.loaded_chunks());
        assert_eq!(loaded.dirty_chunks(), runtime.dirty_chunks());
        assert_eq!(
            loaded.world.get_voxel(0, 0, 0).material,
            VoxelMaterialId::DIRT
        );
    }

    /// Verifies that the async generation path (`gen_snapshot` +
    /// `generate_chunk_from_snapshot` + `insert_generated_chunk`) produces
    /// voxel data identical to the synchronous path used by
    /// `stream_chunks_budgeted` / `set_loaded_chunks`, and that
    /// `is_chunk_loaded` correctly reflects insertions.
    #[test]
    fn async_gen_path_matches_sync_path_and_is_chunk_loaded() {
        let settings = small_settings(0);

        // --- Sync reference: load the chunk through the existing sync path ---
        let mut sync_runtime = VoxelRuntimeState::from_settings(settings.clone());
        let target_pos = IVec3::new(1, 0, 0);
        sync_runtime.set_loaded_chunks(std::iter::once(target_pos));
        let sync_chunk = sync_runtime.world.chunks[&target_pos].clone();

        // --- Async path: snapshot → background thread → insert ---
        let mut async_runtime = VoxelRuntimeState::from_settings(settings);
        assert!(!async_runtime.is_chunk_loaded(target_pos));

        let snap = async_runtime.gen_snapshot();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let chunk = generate_chunk_from_snapshot(target_pos, &snap);
            tx.send(chunk).unwrap();
        });
        // Blocking recv is fine in tests (not flaky — deterministic noise gen).
        let async_chunk = rx.recv().expect("worker panicked");

        let inserted = async_runtime.insert_generated_chunk(target_pos, async_chunk.clone());
        assert!(inserted, "first insert should return true");

        // Duplicate insert must be rejected.
        let dup = async_runtime.insert_generated_chunk(target_pos, async_chunk.clone());
        assert!(!dup, "duplicate insert should return false");

        assert!(async_runtime.is_chunk_loaded(target_pos));
        assert!(async_runtime.dirty_chunks.contains(&target_pos));

        // The chunk must contain actual solid voxels (non-vacuous).
        assert!(
            async_chunk.voxels.iter().any(|v| !v.is_air()),
            "generated chunk should contain solid voxels"
        );

        // Voxel data must be bitwise identical to the sync path.
        assert_eq!(
            sync_chunk.voxels,
            async_chunk.voxels,
            "async chunk voxels differ from sync-generated chunk"
        );
    }
}
