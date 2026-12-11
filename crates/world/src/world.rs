//! In-memory chunk storage and world-coordinate block access.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::{
    Block, Chunk, ChunkLighting, ChunkPosition, LightBlockProperties, CHUNK_DEPTH, CHUNK_HEIGHT,
    CHUNK_WIDTH, LIGHT_CELL_COUNT, LIGHT_LEVEL_MAX,
};

/// Result of attempting to edit a block in a loaded chunk.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockEditOutcome {
    Unchanged {
        block: Block,
    },
    Changed {
        previous: Block,
        current: Block,
        revision: u64,
    },
}

/// Why a world-coordinate block edit could not be applied.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockEditError {
    MissingChunk { position: ChunkPosition },
    YOutOfBounds { y: usize },
}

/// Mesh work made necessary by one successful block edit.
///
/// Only already-loaded horizontal neighbors are included. A neighbor loaded
/// later must build its initial mesh against the current world boundary.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BlockEditImpact {
    pub changed_chunk: Option<ChunkPosition>,
    pub neighbor_chunks_to_remesh: [Option<ChunkPosition>; 2],
}

/// A block edit together with the minimum mesh invalidation hints.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BlockEditResult {
    pub outcome: BlockEditOutcome,
    pub impact: BlockEditImpact,
}

/// Mesh work caused by a chunk entering or leaving the loaded world.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ChunkTopologyImpact {
    /// The newly inserted chunk needs its initial mesh. None on removal.
    pub chunk_to_build: Option<ChunkPosition>,
    /// Loaded horizontal neighbors whose shared boundary visibility changed.
    pub neighbors_to_remesh: [Option<ChunkPosition>; 4],
}

/// The first non-air block intersected by a world-space ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockRaycastHit {
    pub block_position: [i32; 3],
    /// The previous traversed voxel, suitable as a candidate placement cell.
    pub adjacent_position: Option<[i32; 3]>,
    pub block: Block,
    pub distance: f32,
}

/// Invalid ray input rejected before voxel traversal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockRaycastError {
    NonFiniteOrigin,
    OriginOutOfRange,
    NonFiniteDirection,
    ZeroDirection,
    InvalidMaximumDistance,
}

/// Authoritative light sample at a loaded world-space voxel.
///
/// Samples are available only after the owning chunk has completed a lighting
/// rebuild; callers must not mistake uninitialized preview lighting for darkness.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorldLightSample {
    pub sky: u8,
    pub block: u8,
}

impl WorldLightSample {
    pub const fn combined(self) -> u8 {
        if self.sky > self.block {
            self.sky
        } else {
            self.block
        }
    }
}

/// Summary of one complete lighting rebuild over the currently loaded chunks.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WorldLightingReport {
    pub lit_sky_cells: usize,
    pub lit_block_cells: usize,
    /// Number of chunks whose persisted lighting changed during this rebuild.
    pub changed_chunks: usize,
    /// Number of chunk work passes performed across both light channels.
    pub processed_chunk_passes: usize,
}

/// Result of one bounded incremental lighting step.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WorldLightingStepReport {
    /// Number of voxel scan or propagation-frontier units consumed.
    pub processed_units: usize,
    /// True only after every resident chunk has been rebuilt and published.
    pub complete: bool,
    /// The job was invalidated by a chunk insertion/removal or block revision change.
    pub stale: bool,
    /// Chunks whose authoritative persisted light changed at commit.
    pub changed_positions: Vec<ChunkPosition>,
    /// Every resident chunk included in the completed, revision-checked snapshot.
    pub covered_positions: Vec<ChunkPosition>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum IncrementalLightingPhase {
    SkyDirect,
    SkySeedScan,
    SkyPropagation,
    BlockEmission,
    BlockPropagation,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct LightFrontierNode {
    position: ChunkPosition,
    index: usize,
}

#[derive(Debug)]
struct IncrementalLightingJob {
    positions: Vec<ChunkPosition>,
    revisions: Vec<(ChunkPosition, u64)>,
    working: HashMap<ChunkPosition, ChunkLighting>,
    phase: IncrementalLightingPhase,
    chunk_cursor: usize,
    column_cursor: usize,
    y_cursor: usize,
    sky_level: u8,
    cell_cursor: usize,
    frontier: VecDeque<LightFrontierNode>,
    queued: HashSet<LightFrontierNode>,
    mutation_epoch: u64,
}

impl IncrementalLightingJob {
    fn new(chunks: &HashMap<ChunkPosition, Chunk>, mutation_epoch: u64) -> Self {
        let mut positions: Vec<_> = chunks.keys().copied().collect();
        positions.sort_unstable_by_key(|position| (position.x, position.z));
        let revisions = positions
            .iter()
            .filter_map(|position| {
                chunks
                    .get(position)
                    .map(|chunk| (*position, chunk.revision()))
            })
            .collect();
        Self {
            positions,
            revisions,
            working: HashMap::new(),
            phase: IncrementalLightingPhase::SkyDirect,
            chunk_cursor: 0,
            column_cursor: 0,
            y_cursor: 0,
            sky_level: LIGHT_LEVEL_MAX,
            cell_cursor: 0,
            frontier: VecDeque::new(),
            queued: HashSet::new(),
            mutation_epoch,
        }
    }

    fn matches_world(&self, chunks: &HashMap<ChunkPosition, Chunk>, mutation_epoch: u64) -> bool {
        if mutation_epoch != self.mutation_epoch || chunks.len() != self.positions.len() {
            return false;
        }
        self.revisions.iter().all(|(position, revision)| {
            chunks
                .get(position)
                .is_some_and(|chunk| chunk.revision() == *revision)
        })
    }

    fn queue(&mut self, node: LightFrontierNode) {
        if self.queued.insert(node) {
            self.frontier.push_back(node);
        }
    }
}

/// Owns loaded chunks. It does not perform generation, saving, or eviction.
#[derive(Debug, Default)]
pub struct World {
    chunks: HashMap<ChunkPosition, Chunk>,
    incremental_lighting: Option<IncrementalLightingJob>,
    mutation_epoch: u64,
}

impl World {
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a world with reserved chunk-map capacity for a bounded runtime.
    pub fn with_capacity(max_chunks: usize) -> Self {
        Self {
            chunks: HashMap::with_capacity(max_chunks),
            incremental_lighting: None,
            mutation_epoch: 0,
        }
    }

    /// Insert or replace a chunk, using the position stored in that chunk.
    pub fn insert_chunk(&mut self, chunk: Chunk) -> Option<Chunk> {
        self.insert_chunk_with_impact(chunk).0
    }

    /// Insert a chunk and report its initial mesh plus loaded neighbors to remesh.
    pub fn insert_chunk_with_impact(
        &mut self,
        chunk: Chunk,
    ) -> (Option<Chunk>, ChunkTopologyImpact) {
        let position = chunk.position();
        let previous = self.chunks.insert(position, chunk);
        self.mutation_epoch = self.mutation_epoch.wrapping_add(1);
        let impact = ChunkTopologyImpact {
            chunk_to_build: Some(position),
            neighbors_to_remesh: self.loaded_horizontal_neighbors(position),
        };
        if let Some(inserted) = self.chunks.get_mut(&position) {
            inserted.invalidate_lighting();
        }
        for neighbor in impact.neighbors_to_remesh.into_iter().flatten() {
            if let Some(chunk) = self.chunks.get_mut(&neighbor) {
                chunk.invalidate_lighting();
            }
        }
        (previous, impact)
    }

    pub fn get_chunk(&self, position: ChunkPosition) -> Option<&Chunk> {
        self.chunks.get(&position)
    }

    /// Returns mutable chunk access while invalidating any in-flight lighting
    /// snapshot. Callers that only acknowledge persistence should use
    /// `mark_chunk_saved` instead, which does not mutate world geometry.
    pub fn get_chunk_mut(&mut self, position: ChunkPosition) -> Option<&mut Chunk> {
        self.mutation_epoch = self.mutation_epoch.wrapping_add(1);
        let chunk = self.chunks.get_mut(&position)?;
        chunk.invalidate_lighting();
        Some(chunk)
    }

    /// Acknowledges a durable chunk write without invalidating derived lighting.
    pub fn mark_chunk_saved(&mut self, position: ChunkPosition, revision: u64) -> bool {
        self.chunks
            .get_mut(&position)
            .is_some_and(|chunk| chunk.mark_saved(revision))
    }

    /// Reads persisted sky/block light at world coordinates.
    /// Returns None for unloaded chunks, out-of-range Y, or chunks whose light
    /// has not yet been authoritatively rebuilt.
    pub fn light_at_world(&self, x: i32, y: usize, z: i32) -> Option<WorldLightSample> {
        if y >= CHUNK_HEIGHT {
            return None;
        }
        let position = ChunkPosition::from_block(x, z);
        let chunk = self.chunks.get(&position)?;
        if !chunk.lighting_is_valid() {
            return None;
        }
        let (local_x, local_z) = ChunkPosition::local_block(x, z);
        let index = light_index(local_x, y, local_z);
        Some(WorldLightSample {
            sky: chunk.lighting().sky().get(index)?,
            block: chunk.lighting().block().get(index)?,
        })
    }

    pub fn remove_chunk(&mut self, position: ChunkPosition) -> Option<Chunk> {
        self.remove_chunk_with_impact(position).0
    }

    /// Remove a chunk and report loaded neighbors that now expose boundary faces.
    pub fn remove_chunk_with_impact(
        &mut self,
        position: ChunkPosition,
    ) -> (Option<Chunk>, ChunkTopologyImpact) {
        let removed = self.chunks.remove(&position);
        if removed.is_some() {
            self.mutation_epoch = self.mutation_epoch.wrapping_add(1);
        }
        let impact = if removed.is_some() {
            let impact = ChunkTopologyImpact {
                chunk_to_build: None,
                neighbors_to_remesh: self.loaded_horizontal_neighbors(position),
            };
            for neighbor in impact.neighbors_to_remesh.into_iter().flatten() {
                if let Some(chunk) = self.chunks.get_mut(&neighbor) {
                    chunk.invalidate_lighting();
                }
            }
            impact
        } else {
            ChunkTopologyImpact::default()
        };
        (removed, impact)
    }

    pub fn loaded_horizontal_neighbors(
        &self,
        position: ChunkPosition,
    ) -> [Option<ChunkPosition>; 4] {
        let candidates = [
            position
                .x
                .checked_sub(1)
                .map(|x| ChunkPosition { x, z: position.z }),
            position
                .x
                .checked_add(1)
                .map(|x| ChunkPosition { x, z: position.z }),
            position
                .z
                .checked_sub(1)
                .map(|z| ChunkPosition { x: position.x, z }),
            position
                .z
                .checked_add(1)
                .map(|z| ChunkPosition { x: position.x, z }),
        ];
        let mut loaded = [None; 4];
        for (slot, candidate) in loaded.iter_mut().zip(candidates) {
            *slot = candidate.filter(|neighbor| self.chunks.contains_key(neighbor));
        }
        loaded
    }

    /// Read a block by world coordinates. Returns None if its chunk is not loaded
    /// or the vertical coordinate is outside the configured chunk height.
    pub fn get_block(&self, x: i32, y: usize, z: i32) -> Option<Block> {
        let position = ChunkPosition::from_block(x, z);
        self.chunks.get(&position)?.get_world(x, y, z)
    }

    /// Traverses loaded voxels using a bounded 3D DDA ray.
    ///
    /// Direction is normalized internally. Unloaded chunks stop the ray rather
    /// than allowing it to select blocks through data that is not resident.
    pub fn raycast(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        max_distance: f32,
    ) -> Result<Option<BlockRaycastHit>, BlockRaycastError> {
        if !origin.iter().all(|value| value.is_finite()) {
            return Err(BlockRaycastError::NonFiniteOrigin);
        }
        if origin
            .iter()
            .any(|value| *value < i32::MIN as f32 || *value > i32::MAX as f32)
        {
            return Err(BlockRaycastError::OriginOutOfRange);
        }
        if !direction.iter().all(|value| value.is_finite()) {
            return Err(BlockRaycastError::NonFiniteDirection);
        }
        if !max_distance.is_finite() || max_distance <= 0.0 || max_distance > 128.0 {
            return Err(BlockRaycastError::InvalidMaximumDistance);
        }

        let length_squared =
            direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2];
        if !length_squared.is_finite() || length_squared <= f32::EPSILON {
            return Err(BlockRaycastError::ZeroDirection);
        }
        let inverse_length = length_squared.sqrt().recip();
        let direction = [
            direction[0] * inverse_length,
            direction[1] * inverse_length,
            direction[2] * inverse_length,
        ];

        let mut cell = [
            origin[0].floor() as i32,
            origin[1].floor() as i32,
            origin[2].floor() as i32,
        ];
        let step = direction.map(|axis| {
            if axis > 0.0 {
                1
            } else if axis < 0.0 {
                -1
            } else {
                0
            }
        });
        let mut delta = [f32::INFINITY; 3];
        let mut next = [f32::INFINITY; 3];
        for axis in 0..3 {
            if step[axis] > 0 {
                delta[axis] = direction[axis].recip();
                next[axis] = (cell[axis] as f32 + 1.0 - origin[axis]) / direction[axis];
            } else if step[axis] < 0 {
                delta[axis] = -direction[axis].recip();
                next[axis] = (origin[axis] - cell[axis] as f32) / -direction[axis];
            }
        }

        let mut adjacent = None;
        let mut distance = 0.0_f32;
        loop {
            let chunk_position = ChunkPosition::from_block(cell[0], cell[2]);
            if !self.chunks.contains_key(&chunk_position) {
                return Ok(None);
            }
            if cell[1] >= 0 && cell[1] < CHUNK_HEIGHT as i32 {
                let block = self
                    .get_block(cell[0], cell[1] as usize, cell[2])
                    .unwrap_or(Block::AIR);
                if !block.is_air() {
                    return Ok(Some(BlockRaycastHit {
                        block_position: cell,
                        adjacent_position: adjacent,
                        block,
                        distance,
                    }));
                }
            }
            let axis = if next[0] <= next[1] && next[0] <= next[2] {
                0
            } else if next[1] <= next[2] {
                1
            } else {
                2
            };
            distance = next[axis];
            if !distance.is_finite() || distance > max_distance {
                return Ok(None);
            }
            adjacent = Some(cell);
            let Some(next_cell) = cell[axis].checked_add(step[axis]) else {
                return Ok(None);
            };
            cell[axis] = next_cell;
            next[axis] += delta[axis];
        }
    }

    /// Edit a block by world coordinates without implicitly generating chunks.
    pub fn set_block(
        &mut self,
        x: i32,
        y: usize,
        z: i32,
        block: Block,
    ) -> Result<BlockEditOutcome, BlockEditError> {
        self.set_block_with_impact(x, y, z, block)
            .map(|result| result.outcome)
    }

    /// Edit a block and report which loaded chunk meshes need rebuilding.
    pub fn set_block_with_impact(
        &mut self,
        x: i32,
        y: usize,
        z: i32,
        block: Block,
    ) -> Result<BlockEditResult, BlockEditError> {
        let position = ChunkPosition::from_block(x, z);
        let Some(chunk) = self.chunks.get_mut(&position) else {
            return Err(BlockEditError::MissingChunk { position });
        };
        if y >= CHUNK_HEIGHT {
            return Err(BlockEditError::YOutOfBounds { y });
        }

        let previous = chunk
            .get_world(x, y, z)
            .expect("validated chunk position and vertical coordinate");
        if previous == block {
            return Ok(BlockEditResult {
                outcome: BlockEditOutcome::Unchanged { block },
                impact: BlockEditImpact::default(),
            });
        }

        let changed = chunk.set_world(x, y, z, block);
        debug_assert!(changed, "validated world coordinates must fit the chunk");
        self.mutation_epoch = self.mutation_epoch.wrapping_add(1);
        let revision = chunk.revision();
        let impact = if previous.is_air() != block.is_air() {
            self.mesh_invalidation_for(position, x, z)
        } else {
            BlockEditImpact {
                changed_chunk: Some(position),
                neighbor_chunks_to_remesh: [None, None],
            }
        };
        for neighbor in self
            .loaded_horizontal_neighbors(position)
            .into_iter()
            .flatten()
        {
            if let Some(chunk) = self.chunks.get_mut(&neighbor) {
                chunk.invalidate_lighting();
            }
        }
        Ok(BlockEditResult {
            outcome: BlockEditOutcome::Changed {
                previous,
                current: block,
                revision,
            },
            impact,
        })
    }

    fn mesh_invalidation_for(&self, position: ChunkPosition, x: i32, z: i32) -> BlockEditImpact {
        let (local_x, local_z) = ChunkPosition::local_block(x, z);
        let mut candidates = [None, None];

        if local_x == 0 {
            candidates[0] = position
                .x
                .checked_sub(1)
                .map(|x| ChunkPosition { x, z: position.z });
        } else if local_x == CHUNK_WIDTH - 1 {
            candidates[0] = position
                .x
                .checked_add(1)
                .map(|x| ChunkPosition { x, z: position.z });
        }

        if local_z == 0 {
            candidates[1] = position
                .z
                .checked_sub(1)
                .map(|z| ChunkPosition { x: position.x, z });
        } else if local_z == CHUNK_DEPTH - 1 {
            candidates[1] = position
                .z
                .checked_add(1)
                .map(|z| ChunkPosition { x: position.x, z });
        }

        let mut neighbors = [None, None];
        let mut next = 0;
        for candidate in candidates.into_iter().flatten() {
            if self.chunks.contains_key(&candidate) {
                neighbors[next] = Some(candidate);
                next += 1;
            }
        }

        BlockEditImpact {
            changed_chunk: Some(position),
            neighbor_chunks_to_remesh: neighbors,
        }
    }

    /// Returns loaded chunk coordinates in stable lexicographic order.
    pub fn chunk_positions(&self) -> Vec<ChunkPosition> {
        let mut positions = Vec::with_capacity(self.chunks.len());
        self.chunk_positions_into(&mut positions);
        positions.sort_unstable_by_key(|position| (position.x, position.z));
        positions
    }

    /// Copies loaded coordinates into reusable caller-owned storage without
    /// sorting. Hot-path callers should not pay for an ordering they do not use.
    pub fn chunk_positions_into(&self, positions: &mut Vec<ChunkPosition>) {
        positions.clear();
        positions.extend(self.chunks.keys().copied());
    }

    /// Rebuilds sky and block lighting for every currently loaded chunk.
    /// Built-in leaves and water attenuate light; unknown block IDs are opaque.
    pub fn rebuild_lighting(&mut self) -> WorldLightingReport {
        self.rebuild_lighting_with(LightBlockProperties::for_builtin_block)
    }

    /// Rebuilds lighting using caller-supplied optical properties, allowing the
    /// content registry to remain the authority for custom block definitions.
    ///
    /// Propagation crosses loaded horizontal chunk boundaries. Unloaded chunks
    /// are treated as absent, so their light is neither fabricated nor cached.
    pub fn rebuild_lighting_with<F>(&mut self, properties: F) -> WorldLightingReport
    where
        F: Fn(Block) -> LightBlockProperties + Copy,
    {
        self.incremental_lighting = None;
        let positions = self.chunk_positions();
        // Keep the persisted baseline while the solver temporarily replaces
        // direct and propagated channels. Only the final result may advance a
        // chunk revision; otherwise every rebuild of a shaded world dirties
        // chunks even when the resulting lighting is byte-for-byte identical.
        let previous_lighting: HashMap<_, _> = positions
            .iter()
            .filter_map(|position| {
                self.chunks.get(position).map(|chunk| {
                    (
                        *position,
                        (chunk.lighting().clone(), chunk.lighting_is_valid()),
                    )
                })
            })
            .collect();

        for position in &positions {
            let block_properties: Vec<_> = self
                .chunks
                .get(position)
                .expect("position snapshot contains only loaded chunks")
                .blocks()
                .iter()
                .copied()
                .map(properties)
                .collect();

            let mut lighting = ChunkLighting::default();

            // Direct skylight is evaluated top-down independently for each
            // loaded column. Horizontal propagation below fills shaded cells.
            for z in 0..CHUNK_DEPTH {
                for x in 0..CHUNK_WIDTH {
                    let mut level = LIGHT_LEVEL_MAX;
                    for y in (0..CHUNK_HEIGHT).rev() {
                        let index = light_index(x, y, z);
                        let opacity = block_properties[index].opacity.min(LIGHT_LEVEL_MAX);
                        if opacity >= LIGHT_LEVEL_MAX {
                            level = 0;
                        } else if opacity > 0 {
                            level = level.saturating_sub(opacity);
                        }
                        let _ = lighting.sky_mut().set(index, level);
                    }
                }
            }

            for (index, block_properties) in block_properties.iter().enumerate() {
                let emission = block_properties.emission.min(LIGHT_LEVEL_MAX);
                if emission > 0 {
                    let _ = lighting.block_mut().set(index, emission);
                }
            }
            self.chunks
                .get_mut(position)
                .expect("position snapshot contains only loaded chunks")
                .replace_lighting_untracked(lighting);
        }

        let sky_passes = self.propagate_world_light(true, properties);
        let block_passes = self.propagate_world_light(false, properties);

        let mut changed_positions = HashSet::new();
        for position in &positions {
            let Some(previous) = previous_lighting.get(position) else {
                continue;
            };
            let Some(chunk) = self.chunks.get_mut(position) else {
                continue;
            };
            if chunk.lighting() != &previous.0 || !previous.1 {
                chunk.mark_lighting_rebuilt();
                changed_positions.insert(*position);
            }
        }

        WorldLightingReport {
            lit_sky_cells: self.count_lit_world_cells(true),
            lit_block_cells: self.count_lit_world_cells(false),
            changed_chunks: changed_positions.len(),
            processed_chunk_passes: sky_passes.saturating_add(block_passes),
        }
    }

    /// Advances a full resident-world lighting rebuild by at most `budget`
    /// voxel scan/frontier units. Results remain private until every phase is
    /// complete and all captured chunk revisions still match.
    ///
    /// The working channels start dark, so source removal and newly placed
    /// occluders remove stale light naturally. Propagation crosses loaded
    /// horizontal chunk boundaries. A stale job is discarded without
    /// publishing partial data; the caller keeps its dirty-chunk queue and
    /// starts a fresh snapshot on the next step.
    pub fn step_incremental_lighting<F>(
        &mut self,
        budget: usize,
        properties: F,
    ) -> WorldLightingStepReport
    where
        F: Fn(Block) -> LightBlockProperties + Copy,
    {
        if budget == 0 {
            return WorldLightingStepReport::default();
        }

        if self.incremental_lighting.is_none() {
            if self.chunks.is_empty() {
                return WorldLightingStepReport {
                    complete: true,
                    ..WorldLightingStepReport::default()
                };
            }
            self.incremental_lighting = Some(IncrementalLightingJob::new(
                &self.chunks,
                self.mutation_epoch,
            ));
        }

        if !self
            .incremental_lighting
            .as_ref()
            .is_some_and(|job| job.matches_world(&self.chunks, self.mutation_epoch))
        {
            self.incremental_lighting = None;
            return WorldLightingStepReport {
                stale: true,
                ..WorldLightingStepReport::default()
            };
        }

        let mut processed_units = 0;
        while processed_units < budget {
            let phase = self
                .incremental_lighting
                .as_ref()
                .expect("incremental lighting job is initialized")
                .phase;

            match phase {
                IncrementalLightingPhase::SkyDirect => {
                    let (position, index, opacity, finished) = {
                        let job = self
                            .incremental_lighting
                            .as_mut()
                            .expect("incremental lighting job is initialized");
                        if job.chunk_cursor >= job.positions.len() {
                            job.phase = IncrementalLightingPhase::SkySeedScan;
                            job.chunk_cursor = 0;
                            job.cell_cursor = 0;
                            continue;
                        }
                        let position = job.positions[job.chunk_cursor];
                        let x = job.column_cursor % CHUNK_WIDTH;
                        let z = job.column_cursor / CHUNK_WIDTH;
                        let y = CHUNK_HEIGHT - 1 - job.y_cursor;
                        let index = light_index(x, y, z);
                        let opacity = self
                            .chunks
                            .get(&position)
                            .and_then(|chunk| chunk.blocks().get(index))
                            .copied()
                            .map(properties)
                            .unwrap_or(LightBlockProperties::OPAQUE)
                            .opacity
                            .min(LIGHT_LEVEL_MAX);
                        let level = if opacity >= LIGHT_LEVEL_MAX {
                            job.sky_level = 0;
                            0
                        } else {
                            job.sky_level = job.sky_level.saturating_sub(opacity);
                            job.sky_level
                        };
                        let working = job.working.entry(position).or_default();
                        let _ = working.sky_mut().set(index, level);

                        job.y_cursor += 1;
                        let mut finished = false;
                        if job.y_cursor == CHUNK_HEIGHT {
                            job.y_cursor = 0;
                            job.sky_level = LIGHT_LEVEL_MAX;
                            job.column_cursor += 1;
                            if job.column_cursor == CHUNK_WIDTH * CHUNK_DEPTH {
                                job.column_cursor = 0;
                                job.chunk_cursor += 1;
                                finished = job.chunk_cursor == job.positions.len();
                            }
                        }
                        (position, index, opacity, finished)
                    };
                    let _ = (position, index, opacity, finished);
                    processed_units += 1;
                }
                IncrementalLightingPhase::SkySeedScan => {
                    let (position, index, x, y, z) = {
                        let job = self
                            .incremental_lighting
                            .as_mut()
                            .expect("incremental lighting job is initialized");
                        if job.chunk_cursor >= job.positions.len() {
                            job.phase = IncrementalLightingPhase::SkyPropagation;
                            continue;
                        }
                        let position = job.positions[job.chunk_cursor];
                        let index = job.cell_cursor;
                        let x = index % CHUNK_WIDTH;
                        let z = (index / CHUNK_WIDTH) % CHUNK_DEPTH;
                        let y = index / (CHUNK_WIDTH * CHUNK_DEPTH);
                        job.cell_cursor += 1;
                        if job.cell_cursor == LIGHT_CELL_COUNT {
                            job.cell_cursor = 0;
                            job.chunk_cursor += 1;
                        }
                        (position, index, x, y, z)
                    };
                    let current = self
                        .incremental_lighting
                        .as_ref()
                        .and_then(|job| job.working.get(&position))
                        .and_then(|lighting| lighting.sky().get(index))
                        .unwrap_or(0);
                    if current > 1 {
                        let neighbors = [
                            horizontal_neighbor(position, x, y, z, -1, 0),
                            horizontal_neighbor(position, x, y, z, 1, 0),
                            vertical_neighbor(position, x, y, z, -1),
                            vertical_neighbor(position, x, y, z, 1),
                            horizontal_neighbor(position, x, y, z, 0, -1),
                            horizontal_neighbor(position, x, y, z, 0, 1),
                        ];
                        let mut can_spread = false;
                        for (target_position, target_index, target_x, target_y, target_z) in
                            neighbors.into_iter().flatten()
                        {
                            let Some(target_chunk) = self.chunks.get(&target_position) else {
                                continue;
                            };
                            let target_block = target_chunk
                                .get(target_x, target_y, target_z)
                                .unwrap_or(Block::AIR);
                            let opacity = properties(target_block).opacity.min(LIGHT_LEVEL_MAX);
                            if opacity >= LIGHT_LEVEL_MAX {
                                continue;
                            }
                            let candidate = current.saturating_sub(opacity.max(1));
                            let target = self
                                .incremental_lighting
                                .as_ref()
                                .and_then(|job| job.working.get(&target_position))
                                .and_then(|lighting| lighting.sky().get(target_index))
                                .unwrap_or(0);
                            if candidate > target {
                                can_spread = true;
                                break;
                            }
                        }
                        if can_spread {
                            self.incremental_lighting
                                .as_mut()
                                .expect("incremental lighting job is initialized")
                                .queue(LightFrontierNode { position, index });
                        }
                    }
                    processed_units += 1;
                }
                IncrementalLightingPhase::SkyPropagation
                | IncrementalLightingPhase::BlockPropagation => {
                    let sky = phase == IncrementalLightingPhase::SkyPropagation;
                    let node = self
                        .incremental_lighting
                        .as_mut()
                        .expect("incremental lighting job is initialized")
                        .frontier
                        .pop_front();
                    let Some(node) = node else {
                        let job = self
                            .incremental_lighting
                            .as_mut()
                            .expect("incremental lighting job is initialized");
                        job.queued.clear();
                        if sky {
                            job.phase = IncrementalLightingPhase::BlockEmission;
                            job.chunk_cursor = 0;
                            job.cell_cursor = 0;
                        } else {
                            break;
                        }
                        continue;
                    };
                    self.incremental_lighting
                        .as_mut()
                        .expect("incremental lighting job is initialized")
                        .queued
                        .remove(&node);
                    let current = self
                        .incremental_lighting
                        .as_ref()
                        .and_then(|job| job.working.get(&node.position))
                        .and_then(|lighting| {
                            if sky {
                                lighting.sky().get(node.index)
                            } else {
                                lighting.block().get(node.index)
                            }
                        })
                        .unwrap_or(0);
                    if current > 1 {
                        let x = node.index % CHUNK_WIDTH;
                        let z = (node.index / CHUNK_WIDTH) % CHUNK_DEPTH;
                        let y = node.index / (CHUNK_WIDTH * CHUNK_DEPTH);
                        let neighbors = [
                            horizontal_neighbor(node.position, x, y, z, -1, 0),
                            horizontal_neighbor(node.position, x, y, z, 1, 0),
                            vertical_neighbor(node.position, x, y, z, -1),
                            vertical_neighbor(node.position, x, y, z, 1),
                            horizontal_neighbor(node.position, x, y, z, 0, -1),
                            horizontal_neighbor(node.position, x, y, z, 0, 1),
                        ];
                        for (target_position, target_index, target_x, target_y, target_z) in
                            neighbors.into_iter().flatten()
                        {
                            let Some(target_chunk) = self.chunks.get(&target_position) else {
                                continue;
                            };
                            let target_block = target_chunk
                                .get(target_x, target_y, target_z)
                                .unwrap_or(Block::AIR);
                            let opacity = properties(target_block).opacity.min(LIGHT_LEVEL_MAX);
                            if opacity >= LIGHT_LEVEL_MAX {
                                continue;
                            }
                            let candidate = current.saturating_sub(opacity.max(1));
                            let target = self
                                .incremental_lighting
                                .as_ref()
                                .and_then(|job| job.working.get(&target_position))
                                .and_then(|lighting| {
                                    if sky {
                                        lighting.sky().get(target_index)
                                    } else {
                                        lighting.block().get(target_index)
                                    }
                                })
                                .unwrap_or(0);
                            if candidate <= target {
                                continue;
                            }
                            let job = self
                                .incremental_lighting
                                .as_mut()
                                .expect("incremental lighting job is initialized");
                            let target_lighting = job.working.entry(target_position).or_default();
                            let channel = if sky {
                                target_lighting.sky_mut()
                            } else {
                                target_lighting.block_mut()
                            };
                            if channel.set(target_index, candidate) {
                                job.queue(LightFrontierNode {
                                    position: target_position,
                                    index: target_index,
                                });
                            }
                        }
                    }
                    processed_units += 1;
                }
                IncrementalLightingPhase::BlockEmission => {
                    let (position, index, finished) = {
                        let job = self
                            .incremental_lighting
                            .as_mut()
                            .expect("incremental lighting job is initialized");
                        if job.chunk_cursor >= job.positions.len() {
                            job.phase = IncrementalLightingPhase::BlockPropagation;
                            continue;
                        }
                        let position = job.positions[job.chunk_cursor];
                        let index = job.cell_cursor;
                        job.cell_cursor += 1;
                        let mut finished = false;
                        if job.cell_cursor == LIGHT_CELL_COUNT {
                            job.cell_cursor = 0;
                            job.chunk_cursor += 1;
                            finished = job.chunk_cursor == job.positions.len();
                        }
                        (position, index, finished)
                    };
                    let emission = self
                        .chunks
                        .get(&position)
                        .and_then(|chunk| chunk.blocks().get(index))
                        .copied()
                        .map(properties)
                        .unwrap_or(LightBlockProperties::OPAQUE)
                        .emission
                        .min(LIGHT_LEVEL_MAX);
                    if emission > 0 {
                        let job = self
                            .incremental_lighting
                            .as_mut()
                            .expect("incremental lighting job is initialized");
                        let lighting = job.working.entry(position).or_default();
                        let _ = lighting.block_mut().set(index, emission);
                        job.queue(LightFrontierNode { position, index });
                    }
                    let _ = finished;
                    processed_units += 1;
                }
            }
        }

        let finished = self.incremental_lighting.as_ref().is_some_and(|job| {
            job.phase == IncrementalLightingPhase::BlockPropagation && job.frontier.is_empty()
        });
        if !finished {
            return WorldLightingStepReport {
                processed_units,
                ..WorldLightingStepReport::default()
            };
        }

        let job = self
            .incremental_lighting
            .take()
            .expect("completed incremental lighting job exists");
        if !job.matches_world(&self.chunks, self.mutation_epoch) {
            return WorldLightingStepReport {
                processed_units,
                stale: true,
                ..WorldLightingStepReport::default()
            };
        }

        let mut changed_positions = Vec::new();
        for position in &job.positions {
            let Some(chunk) = self.chunks.get_mut(position) else {
                continue;
            };
            let Some(lighting) = job.working.get(position) else {
                continue;
            };
            if chunk.lighting() != lighting || !chunk.lighting_is_valid() {
                chunk.replace_lighting_untracked(lighting.clone());
                chunk.mark_lighting_rebuilt();
                changed_positions.push(*position);
            }
        }

        WorldLightingStepReport {
            processed_units,
            complete: true,
            stale: false,
            changed_positions,
            covered_positions: job.positions,
        }
    }

    fn propagate_world_light<F>(&mut self, sky: bool, properties: F) -> usize
    where
        F: Fn(Block) -> LightBlockProperties + Copy,
    {
        let initial_positions = self.chunk_positions();
        let mut pending: VecDeque<_> = initial_positions.iter().copied().collect();
        let mut scheduled: HashSet<_> = initial_positions.into_iter().collect();
        let mut processed_passes = 0usize;

        while let Some(position) = pending.pop_front() {
            scheduled.remove(&position);
            let Some(chunk) = self.chunks.get(&position) else {
                continue;
            };

            // Work on one chunk at a time. This bounds the voxel frontier to
            // one chunk independently of the total loaded-world size.
            let mut queue = VecDeque::with_capacity(LIGHT_CELL_COUNT.min(4096));
            let mut queued = vec![false; LIGHT_CELL_COUNT];
            let channel = if sky {
                chunk.lighting().sky()
            } else {
                chunk.lighting().block()
            };
            for (index, is_queued) in queued.iter_mut().enumerate() {
                if channel.get(index).unwrap_or(0) > 0 {
                    queue.push_back(index);
                    *is_queued = true;
                }
            }
            processed_passes = processed_passes.saturating_add(1);

            while let Some(index) = queue.pop_front() {
                queued[index] = false;
                let current = self
                    .chunks
                    .get(&position)
                    .map(|chunk| {
                        if sky {
                            chunk.lighting().sky().get(index).unwrap_or(0)
                        } else {
                            chunk.lighting().block().get(index).unwrap_or(0)
                        }
                    })
                    .unwrap_or(0);
                if current <= 1 {
                    continue;
                }

                let x = index % CHUNK_WIDTH;
                let z = (index / CHUNK_WIDTH) % CHUNK_DEPTH;
                let y = index / (CHUNK_WIDTH * CHUNK_DEPTH);
                let neighbors = [
                    horizontal_neighbor(position, x, y, z, -1, 0),
                    horizontal_neighbor(position, x, y, z, 1, 0),
                    vertical_neighbor(position, x, y, z, -1),
                    vertical_neighbor(position, x, y, z, 1),
                    horizontal_neighbor(position, x, y, z, 0, -1),
                    horizontal_neighbor(position, x, y, z, 0, 1),
                ];

                for (target_position, target_index, target_x, target_y, target_z) in
                    neighbors.into_iter().flatten()
                {
                    let Some(target_chunk) = self.chunks.get(&target_position) else {
                        continue;
                    };
                    let Some(target_block) = target_chunk.get(target_x, target_y, target_z) else {
                        continue;
                    };
                    let opacity = properties(target_block).opacity.min(LIGHT_LEVEL_MAX);
                    if opacity >= LIGHT_LEVEL_MAX {
                        continue;
                    }
                    let candidate = current.saturating_sub(opacity.max(1));
                    let current_target = if sky {
                        target_chunk.lighting().sky().get(target_index).unwrap_or(0)
                    } else {
                        target_chunk
                            .lighting()
                            .block()
                            .get(target_index)
                            .unwrap_or(0)
                    };
                    if candidate <= current_target {
                        continue;
                    }

                    let Some(target_chunk) = self.chunks.get_mut(&target_position) else {
                        continue;
                    };
                    if target_chunk.set_light_level_untracked(sky, target_index, candidate) {
                        if target_position == position {
                            if !queued[target_index] {
                                queue.push_back(target_index);
                                queued[target_index] = true;
                            }
                        } else if scheduled.insert(target_position) {
                            pending.push_back(target_position);
                        }
                    }
                }
            }
        }

        processed_passes
    }

    fn count_lit_world_cells(&self, sky: bool) -> usize {
        self.chunks
            .values()
            .map(|chunk| {
                let channel = if sky {
                    chunk.lighting().sky()
                } else {
                    chunk.lighting().block()
                };
                (0..LIGHT_CELL_COUNT)
                    .filter(|index| channel.get(*index).is_some_and(|level| level > 0))
                    .count()
            })
            .sum()
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// Returns whether a loaded chunk has unsaved edits.
    pub fn chunk_is_dirty(&self, position: ChunkPosition) -> Option<bool> {
        self.chunks.get(&position).map(Chunk::is_dirty)
    }

    /// Sum of reserved block-vector payloads; excludes HashMap, allocator,
    /// chunk structs, and mesh/GPU memory.
    pub fn allocated_block_bytes(&self) -> usize {
        self.chunks.values().fold(0usize, |total, chunk| {
            total.saturating_add(chunk.allocated_block_bytes())
        })
    }

    /// Sum of packed sky/block-light channel allocations for loaded chunks.
    pub fn allocated_lighting_bytes(&self) -> usize {
        let chunk_bytes = self.chunks.values().fold(0usize, |total, chunk| {
            total.saturating_add(chunk.allocated_lighting_bytes())
        });
        let Some(job) = self.incremental_lighting.as_ref() else {
            return chunk_bytes;
        };
        let working_bytes = job.working.values().fold(0usize, |total, lighting| {
            total.saturating_add(lighting.allocated_bytes())
        });
        let frontier_bytes = job
            .frontier
            .capacity()
            .saturating_mul(std::mem::size_of::<LightFrontierNode>())
            .saturating_add(
                job.queued
                    .capacity()
                    .saturating_mul(std::mem::size_of::<LightFrontierNode>()),
            );
        let snapshot_bytes = job
            .positions
            .capacity()
            .saturating_mul(std::mem::size_of::<ChunkPosition>())
            .saturating_add(
                job.revisions
                    .capacity()
                    .saturating_mul(std::mem::size_of::<(ChunkPosition, u64)>()),
            );
        chunk_bytes
            .saturating_add(working_bytes)
            .saturating_add(frontier_bytes)
            .saturating_add(snapshot_bytes)
    }

    /// Total reserved block and lighting payload for loaded chunks.
    pub fn allocated_chunk_payload_bytes(&self) -> usize {
        self.allocated_block_bytes()
            .saturating_add(self.allocated_lighting_bytes())
    }

    pub fn dirty_chunk_count(&self) -> usize {
        self.chunks
            .values()
            .filter(|chunk| chunk.is_dirty())
            .count()
    }
}

fn light_index(x: usize, y: usize, z: usize) -> usize {
    (y * CHUNK_DEPTH + z) * CHUNK_WIDTH + x
}

fn horizontal_neighbor(
    position: ChunkPosition,
    x: usize,
    y: usize,
    z: usize,
    dx: i32,
    dz: i32,
) -> Option<(ChunkPosition, usize, usize, usize, usize)> {
    let (target_position, target_x, target_z) = match (dx, dz) {
        (-1, 0) if x == 0 => (
            ChunkPosition {
                x: position.x.checked_sub(1)?,
                z: position.z,
            },
            CHUNK_WIDTH - 1,
            z,
        ),
        (1, 0) if x + 1 == CHUNK_WIDTH => (
            ChunkPosition {
                x: position.x.checked_add(1)?,
                z: position.z,
            },
            0,
            z,
        ),
        (0, -1) if z == 0 => (
            ChunkPosition {
                x: position.x,
                z: position.z.checked_sub(1)?,
            },
            x,
            CHUNK_DEPTH - 1,
        ),
        (0, 1) if z + 1 == CHUNK_DEPTH => (
            ChunkPosition {
                x: position.x,
                z: position.z.checked_add(1)?,
            },
            x,
            0,
        ),
        (-1, 0) => (position, x - 1, z),
        (1, 0) => (position, x + 1, z),
        (0, -1) => (position, x, z - 1),
        (0, 1) => (position, x, z + 1),
        _ => return None,
    };
    Some((
        target_position,
        light_index(target_x, y, target_z),
        target_x,
        y,
        target_z,
    ))
}

fn vertical_neighbor(
    position: ChunkPosition,
    x: usize,
    y: usize,
    z: usize,
    dy: i32,
) -> Option<(ChunkPosition, usize, usize, usize, usize)> {
    let target_y = match dy {
        -1 if y > 0 => y - 1,
        1 if y + 1 < CHUNK_HEIGHT => y + 1,
        _ => return None,
    };
    Some((position, light_index(x, target_y, z), x, target_y, z))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CHUNK_WIDTH;

    #[test]
    fn incremental_lighting_obeys_budget_and_propagates_across_chunk_edges() {
        let west_position = ChunkPosition { x: 0, z: 0 };
        let east_position = ChunkPosition { x: 1, z: 0 };
        let mut west = Chunk::new(west_position);
        let east = Chunk::new(east_position);
        assert!(west.set(CHUNK_WIDTH - 1, 80, 8, Block::GOLD_ORE));

        let mut world = World::with_capacity(2);
        world.insert_chunk(west);
        world.insert_chunk(east);
        let properties = |block: Block| {
            if block == Block::GOLD_ORE {
                LightBlockProperties::new(15, 15)
            } else if block.is_air() {
                LightBlockProperties::AIR
            } else {
                LightBlockProperties::OPAQUE
            }
        };

        let mut total_units = 0;
        let mut completed = false;
        for _ in 0..256 {
            let report = world.step_incremental_lighting(8_192, properties);
            assert!(report.processed_units <= 8_192);
            assert!(!report.stale);
            total_units += report.processed_units;
            if report.complete {
                completed = true;
                assert_eq!(report.changed_positions.len(), 2);
                break;
            }
        }

        assert!(completed, "bounded lighting job should eventually finish");
        assert!(total_units > 2 * LIGHT_CELL_COUNT);
        let east_sample = world.light_at_world(16, 80, 8).unwrap();
        assert_eq!(east_sample.block, 14);
        assert_eq!(world.light_at_world(17, 80, 8).unwrap().block, 13);

        // Re-running after removing the source rebuilds from a clean working
        // state, so old block light is removed instead of lingering.
        world
            .set_block(15, 80, 8, Block::AIR)
            .expect("source chunk remains loaded");
        assert_eq!(world.light_at_world(16, 80, 8), None);
        let mut removed_source = false;
        for _ in 0..256 {
            let report = world.step_incremental_lighting(8_192, properties);
            assert!(report.processed_units <= 8_192);
            if report.complete {
                removed_source = true;
                break;
            }
        }
        assert!(removed_source, "source-removal rebuild should finish");
        assert_eq!(world.light_at_world(16, 80, 8).unwrap().block, 0);
    }

    #[test]
    fn chunk_topology_changes_invalidate_neighbor_light_until_rebuilt() {
        let west_position = ChunkPosition { x: 0, z: 0 };
        let east_position = ChunkPosition { x: 1, z: 0 };
        let mut world = World::new();
        world.insert_chunk(Chunk::new(west_position));
        world.rebuild_lighting();
        assert!(world.light_at_world(15, 100, 8).is_some());

        world.insert_chunk(Chunk::new(east_position));
        assert_eq!(world.light_at_world(15, 100, 8), None);

        let mut completed = false;
        for _ in 0..128 {
            let report =
                world.step_incremental_lighting(8_192, LightBlockProperties::for_builtin_block);
            if report.complete {
                completed = true;
                break;
            }
        }
        assert!(completed);
        assert!(world.light_at_world(15, 100, 8).is_some());
    }

    #[test]
    fn mutable_chunk_access_invalidates_an_in_flight_lighting_snapshot() {
        let position = ChunkPosition::default();
        let mut world = World::new();
        world.insert_chunk(Chunk::new(position));

        let first = world.step_incremental_lighting(1, LightBlockProperties::for_builtin_block);
        assert_eq!(first.processed_units, 1);
        assert!(!first.complete);

        let chunk = world.get_chunk_mut(position).expect("chunk remains loaded");
        assert!(chunk.set(3, 90, 3, Block::GOLD_ORE));

        let stale = world.step_incremental_lighting(32, LightBlockProperties::for_builtin_block);
        assert!(stale.stale);
        assert!(!stale.complete);
    }

    #[test]
    fn save_acknowledgement_does_not_invalidate_incremental_lighting_snapshot() {
        let position = ChunkPosition::default();
        let mut world = World::new();
        world.insert_chunk(Chunk::new(position));
        world
            .set_block(3, 90, 3, Block::GOLD_ORE)
            .expect("chunk remains loaded");
        let revision = world.get_chunk(position).unwrap().revision();
        let properties = |block: Block| {
            if block == Block::GOLD_ORE {
                LightBlockProperties::new(15, 15)
            } else if block.is_air() {
                LightBlockProperties::AIR
            } else {
                LightBlockProperties::OPAQUE
            }
        };

        let first = world.step_incremental_lighting(1, properties);
        assert_eq!(first.processed_units, 1);
        assert!(!first.complete);
        assert!(world.mark_chunk_saved(position, revision));

        let mut completed = false;
        for _ in 0..256 {
            let report = world.step_incremental_lighting(8_192, properties);
            assert!(!report.stale);
            if report.complete {
                completed = true;
                break;
            }
        }
        assert!(
            completed,
            "persistence acknowledgement must not stale the job"
        );
        assert!(world.light_at_world(3, 90, 3).unwrap().block > 0);
    }

    #[test]
    fn incremental_lighting_discards_jobs_when_chunk_revisions_change() {
        let position = ChunkPosition::default();
        let mut world = World::new();
        world.insert_chunk(Chunk::new(position));

        let first = world.step_incremental_lighting(1, LightBlockProperties::for_builtin_block);
        assert_eq!(first.processed_units, 1);
        assert!(!first.complete);

        world
            .set_block(2, 100, 2, Block::GOLD_ORE)
            .expect("chunk remains loaded");
        let stale = world.step_incremental_lighting(32, LightBlockProperties::for_builtin_block);
        assert!(stale.stale);
        assert!(!stale.complete);
    }

    #[test]
    fn unchanged_lighting_rebuild_does_not_dirty_a_clean_chunk() {
        let position = ChunkPosition::default();
        let chunk = Chunk::new(position);
        let mut world = World::new();
        world.insert_chunk(chunk);
        let first_report = world.rebuild_lighting();
        assert_eq!(first_report.changed_chunks, 1);
        let first_revision = world.get_chunk(position).unwrap().revision();
        assert!(world.get_chunk(position).unwrap().is_dirty());
        assert!(world.mark_chunk_saved(position, first_revision));
        assert!(!world.get_chunk(position).unwrap().is_dirty());

        let second_report = world.rebuild_lighting();
        assert_eq!(second_report.changed_chunks, 0);
        assert_eq!(
            world.get_chunk(position).unwrap().revision(),
            first_revision
        );
        assert!(!world.get_chunk(position).unwrap().is_dirty());
    }

    #[test]
    fn unchanged_multichunk_lighting_rebuild_does_not_publish_transient_changes() {
        let west_position = ChunkPosition { x: 0, z: 0 };
        let east_position = ChunkPosition { x: 1, z: 0 };
        let mut west = Chunk::new(west_position);
        let mut east = Chunk::new(east_position);
        for z in 0..CHUNK_DEPTH {
            for x in 0..CHUNK_WIDTH {
                assert!(west.set(x, 100, z, Block::STONE));
                assert!(east.set(x, 100, z, Block::STONE));
            }
        }

        let mut world = World::with_capacity(2);
        world.insert_chunk(west);
        world.insert_chunk(east);
        let first = world.rebuild_lighting();
        assert_eq!(first.changed_chunks, 2);

        let saved_revisions: Vec<_> = world
            .chunk_positions()
            .into_iter()
            .map(|position| {
                let chunk = world.get_chunk(position).unwrap();
                (position, chunk.revision())
            })
            .collect();
        for (position, revision) in &saved_revisions {
            assert!(world.mark_chunk_saved(*position, *revision));
        }

        let second = world.rebuild_lighting();
        assert_eq!(second.changed_chunks, 0);
        for (position, revision) in saved_revisions {
            let chunk = world.get_chunk(position).unwrap();
            assert_eq!(chunk.revision(), revision);
            assert!(!chunk.is_dirty());
        }
    }

    #[test]
    fn block_light_propagates_across_loaded_chunk_boundaries() {
        let west_position = ChunkPosition { x: 0, z: 0 };
        let east_position = ChunkPosition { x: 1, z: 0 };
        let mut west = Chunk::new(west_position);
        let east = Chunk::new(east_position);
        assert!(west.set(CHUNK_WIDTH - 1, 80, 8, Block::GOLD_ORE));

        let mut world = World::with_capacity(2);
        world.insert_chunk(west);
        world.insert_chunk(east);

        let report = world.rebuild_lighting_with(|block| {
            if block == Block::GOLD_ORE {
                LightBlockProperties::new(15, 15)
            } else if block.is_air() {
                LightBlockProperties::AIR
            } else {
                LightBlockProperties::OPAQUE
            }
        });

        let east = world.get_chunk(east_position).unwrap();
        assert_eq!(east.lighting().block().get(light_index(0, 80, 8)), Some(14));
        assert_eq!(east.lighting().block().get(light_index(1, 80, 8)), Some(13));
        assert!(report.lit_block_cells >= 3);
    }

    #[test]
    fn opaque_chunk_boundary_blocks_block_light() {
        let west_position = ChunkPosition { x: 0, z: 0 };
        let east_position = ChunkPosition { x: 1, z: 0 };
        let mut west = Chunk::new(west_position);
        let mut east = Chunk::new(east_position);
        assert!(west.set(CHUNK_WIDTH - 1, 80, 8, Block::GOLD_ORE));
        assert!(east.set(0, 80, 8, Block::STONE));

        let mut world = World::with_capacity(2);
        world.insert_chunk(west);
        world.insert_chunk(east);
        world.rebuild_lighting_with(|block| {
            if block == Block::GOLD_ORE {
                LightBlockProperties::new(15, 15)
            } else if block.is_air() {
                LightBlockProperties::AIR
            } else {
                LightBlockProperties::OPAQUE
            }
        });

        let east = world.get_chunk(east_position).unwrap();
        assert_eq!(east.lighting().block().get(light_index(0, 80, 8)), Some(0));
    }

    #[test]
    fn skylight_diffuses_across_chunk_edge_below_an_opaque_roof() {
        let west_position = ChunkPosition { x: 0, z: 0 };
        let east_position = ChunkPosition { x: 1, z: 0 };
        let west = Chunk::new(west_position);
        let mut east = Chunk::new(east_position);
        for z in 0..CHUNK_DEPTH {
            for x in 0..CHUNK_WIDTH {
                assert!(east.set(x, 100, z, Block::STONE));
            }
        }

        let mut world = World::with_capacity(2);
        world.insert_chunk(west);
        world.insert_chunk(east);
        let report = world.rebuild_lighting();

        let east = world.get_chunk(east_position).unwrap();
        assert_eq!(east.lighting().sky().get(light_index(0, 99, 5)), Some(14));
        assert!(report.lit_sky_cells > 0);
    }

    #[test]
    fn rebuilding_lighting_clears_stale_emission_after_source_removal() {
        let position = ChunkPosition::default();
        let mut chunk = Chunk::new(position);
        assert!(chunk.set(8, 80, 8, Block::GOLD_ORE));
        let mut world = World::new();
        world.insert_chunk(chunk);

        let properties = |block: Block| {
            if block == Block::GOLD_ORE {
                LightBlockProperties::new(15, 15)
            } else if block.is_air() {
                LightBlockProperties::AIR
            } else {
                LightBlockProperties::OPAQUE
            }
        };
        world.rebuild_lighting_with(properties);
        assert_eq!(
            world
                .get_chunk(position)
                .unwrap()
                .lighting()
                .block()
                .get(light_index(9, 80, 8)),
            Some(14)
        );

        world.set_block(8, 80, 8, Block::AIR).unwrap();
        world.rebuild_lighting_with(properties);
        assert_eq!(
            world
                .get_chunk(position)
                .unwrap()
                .lighting()
                .block()
                .get(light_index(9, 80, 8)),
            Some(0)
        );
    }

    #[test]
    fn chunk_insert_and_remove_report_neighbor_mesh_work() {
        let mut world = World::new();
        let center = ChunkPosition { x: 0, z: 0 };
        let east = ChunkPosition { x: 1, z: 0 };
        let north = ChunkPosition { x: 0, z: -1 };
        world.insert_chunk(Chunk::new(east));
        world.insert_chunk(Chunk::new(north));

        let (_, inserted) = world.insert_chunk_with_impact(Chunk::new(center));
        assert_eq!(inserted.chunk_to_build, Some(center));
        assert_eq!(
            inserted.neighbors_to_remesh,
            [None, Some(east), Some(north), None]
        );

        let (removed, removal) = world.remove_chunk_with_impact(center);
        assert!(removed.is_some());
        assert_eq!(removal.chunk_to_build, None);
        assert_eq!(
            removal.neighbors_to_remesh,
            [None, Some(east), Some(north), None]
        );

        let (_, missing) = world.remove_chunk_with_impact(center);
        assert_eq!(missing, ChunkTopologyImpact::default());
    }

    #[test]
    fn reads_and_edits_blocks_across_loaded_chunks() {
        let mut world = World::new();
        let left = ChunkPosition { x: 0, z: 0 };
        let right = ChunkPosition { x: 1, z: 0 };
        world.insert_chunk(Chunk::new(left));
        world.insert_chunk(Chunk::new(right));

        assert_eq!(world.get_block(15, 2, 0), Some(Block::AIR));
        assert_eq!(world.get_block(16, 2, 0), Some(Block::AIR));

        assert_eq!(
            world.set_block(15, 2, 0, Block::STONE),
            Ok(BlockEditOutcome::Changed {
                previous: Block::AIR,
                current: Block::STONE,
                revision: 1,
            })
        );
        assert_eq!(
            world.set_block(16, 2, 0, Block::DIRT),
            Ok(BlockEditOutcome::Changed {
                previous: Block::AIR,
                current: Block::DIRT,
                revision: 1,
            })
        );
        assert_eq!(world.get_block(15, 2, 0), Some(Block::STONE));
        assert_eq!(world.get_block(16, 2, 0), Some(Block::DIRT));
        assert_eq!(world.dirty_chunk_count(), 2);
        let block_bytes =
            2 * CHUNK_WIDTH * CHUNK_DEPTH * CHUNK_HEIGHT * std::mem::size_of::<Block>();
        let lighting_bytes = 2 * 64 * 1024;
        assert_eq!(world.allocated_block_bytes(), block_bytes);
        assert_eq!(world.allocated_lighting_bytes(), lighting_bytes);
        assert_eq!(
            world.allocated_chunk_payload_bytes(),
            block_bytes + lighting_bytes
        );
    }

    #[test]
    fn negative_world_coordinates_select_the_correct_chunk() {
        let mut world = World::new();
        let position = ChunkPosition { x: -1, z: -2 };
        world.insert_chunk(Chunk::new(position));

        assert_eq!(
            world.set_block(-1, 5, -17, Block::GRASS),
            Ok(BlockEditOutcome::Changed {
                previous: Block::AIR,
                current: Block::GRASS,
                revision: 1,
            })
        );
        assert_eq!(world.get_block(-1, 5, -17), Some(Block::GRASS));
        assert_eq!(world.get_block(0, 5, -17), None);
    }

    #[test]
    fn missing_chunks_are_not_generated_implicitly() {
        let mut world = World::new();
        let result = world.set_block(100, 0, 100, Block::STONE);
        assert_eq!(
            result,
            Err(BlockEditError::MissingChunk {
                position: ChunkPosition { x: 6, z: 6 },
            })
        );
        assert_eq!(world.chunk_count(), 0);
    }

    #[test]
    fn invalid_height_and_unchanged_edits_are_reported() {
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));

        assert_eq!(
            world.set_block(0, CHUNK_HEIGHT, 0, Block::STONE),
            Err(BlockEditError::YOutOfBounds { y: CHUNK_HEIGHT })
        );
        assert_eq!(
            world.set_block(0, 0, 0, Block::AIR),
            Ok(BlockEditOutcome::Unchanged { block: Block::AIR })
        );
        assert_eq!(world.dirty_chunk_count(), 0);
    }

    #[test]
    fn inserting_replacing_and_removing_chunks_updates_store() {
        let mut world = World::new();
        let position = ChunkPosition::default();
        assert!(world.insert_chunk(Chunk::new(position)).is_none());
        assert!(world.insert_chunk(Chunk::new(position)).is_some());
        assert_eq!(world.chunk_count(), 1);
        assert!(world.remove_chunk(position).is_some());
        assert_eq!(world.chunk_count(), 0);
    }

    #[test]
    fn interior_edit_invalidates_only_the_edited_chunk() {
        let mut world = World::new();
        let position = ChunkPosition::default();
        world.insert_chunk(Chunk::new(position));

        let result = world.set_block_with_impact(5, 3, 7, Block::STONE).unwrap();
        assert_eq!(
            result.impact,
            BlockEditImpact {
                changed_chunk: Some(position),
                neighbor_chunks_to_remesh: [None, None],
            }
        );
    }

    #[test]
    fn boundary_edit_invalidates_loaded_neighbor_only() {
        let mut world = World::new();
        let center = ChunkPosition::default();
        let east = ChunkPosition { x: 1, z: 0 };
        let north = ChunkPosition { x: 0, z: -1 };
        world.insert_chunk(Chunk::new(center));
        world.insert_chunk(Chunk::new(east));
        world.insert_chunk(Chunk::new(north));

        let result = world.set_block_with_impact(15, 2, 5, Block::STONE).unwrap();
        assert_eq!(result.impact.changed_chunk, Some(center));
        assert_eq!(result.impact.neighbor_chunks_to_remesh, [Some(east), None]);

        let corner = world.set_block_with_impact(15, 2, 0, Block::DIRT).unwrap();
        assert_eq!(
            corner.impact.neighbor_chunks_to_remesh,
            [Some(east), Some(north)]
        );
    }

    #[test]
    fn negative_coordinate_boundary_finds_negative_axis_neighbors() {
        let mut world = World::new();
        let center = ChunkPosition { x: -1, z: -1 };
        let west = ChunkPosition { x: -2, z: -1 };
        let north = ChunkPosition { x: -1, z: -2 };
        world.insert_chunk(Chunk::new(center));
        world.insert_chunk(Chunk::new(west));
        world.insert_chunk(Chunk::new(north));

        let result = world
            .set_block_with_impact(-16, 2, -16, Block::GRASS)
            .unwrap();
        assert_eq!(
            result.impact.neighbor_chunks_to_remesh,
            [Some(west), Some(north)]
        );
    }

    #[test]
    fn unchanged_edit_does_not_request_mesh_invalidation() {
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));

        let result = world.set_block_with_impact(15, 2, 0, Block::AIR).unwrap();
        assert_eq!(
            result.impact,
            BlockEditImpact {
                changed_chunk: None,
                neighbor_chunks_to_remesh: [None, None],
            }
        );
    }

    #[test]
    fn opaque_material_change_does_not_invalidate_neighbor_mesh() {
        let mut world = World::new();
        let center = ChunkPosition::default();
        let east = ChunkPosition { x: 1, z: 0 };
        world.insert_chunk(Chunk::new(center));
        world.insert_chunk(Chunk::new(east));

        assert!(world.set_block(15, 2, 5, Block::STONE).is_ok());
        let result = world.set_block_with_impact(15, 2, 5, Block::DIRT).unwrap();
        assert_eq!(result.impact.changed_chunk, Some(center));
        assert_eq!(result.impact.neighbor_chunks_to_remesh, [None, None]);
    }

    #[test]
    fn authoritative_world_light_sampling_respects_validity_and_negative_coordinates() {
        let position = ChunkPosition { x: -1, z: 0 };
        let mut world = World::new();
        world.insert_chunk(Chunk::new(position));

        assert_eq!(world.light_at_world(-1, 100, 0), None);
        assert_eq!(world.light_at_world(-17, 100, 0), None);
        assert_eq!(world.light_at_world(-1, CHUNK_HEIGHT, 0), None);

        world.rebuild_lighting();
        let sample = world.light_at_world(-1, 100, 0).unwrap();
        assert_eq!(sample.sky, LIGHT_LEVEL_MAX);
        assert_eq!(sample.block, 0);
        assert_eq!(sample.combined(), LIGHT_LEVEL_MAX);

        world.set_block(-1, 100, 0, Block::STONE).unwrap();
        assert_eq!(world.light_at_world(-1, 100, 0), None);
        world.rebuild_lighting();
        let dark = world.light_at_world(-1, 100, 0).unwrap();
        assert_eq!(dark.sky, 0);
        assert_eq!(dark.combined(), 0);
    }

    #[test]
    fn raycast_finds_first_solid_voxel_and_previous_air_cell() {
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        chunk.set(3, 5, 0, Block::STONE);
        chunk.set(5, 5, 0, Block::DIRT);
        world.insert_chunk(chunk);

        let hit = world
            .raycast([0.5, 5.5, 0.5], [8.0, 0.0, 0.0], 5.0)
            .unwrap()
            .unwrap();
        assert_eq!(hit.block_position, [3, 5, 0]);
        assert_eq!(hit.adjacent_position, Some([2, 5, 0]));
        assert_eq!(hit.block, Block::STONE);
        assert!((hit.distance - 2.5).abs() < 0.001);
    }

    #[test]
    fn raycast_handles_negative_axes_and_player_eye_above_chunk_height() {
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        chunk.set(2, 5, 2, Block::OAK_LOG);
        world.insert_chunk(chunk);

        let horizontal = world
            .raycast([5.5, 5.5, 2.5], [-1.0, 0.0, 0.0], 5.0)
            .unwrap()
            .unwrap();
        assert_eq!(horizontal.block_position, [2, 5, 2]);
        assert_eq!(horizontal.adjacent_position, Some([3, 5, 2]));

        let vertical = world
            .raycast([2.5, 66.0, 2.5], [0.0, -1.0, 0.0], 64.0)
            .unwrap()
            .unwrap();
        assert_eq!(vertical.block_position, [2, 5, 2]);
        assert_eq!(vertical.adjacent_position, Some([2, 6, 2]));
    }

    #[test]
    fn raycast_stops_at_unloaded_chunks_and_rejects_invalid_queries() {
        let world = World::new();
        assert_eq!(
            world.raycast([0.5, 5.0, 0.5], [1.0, 0.0, 0.0], 5.0),
            Ok(None)
        );
        assert_eq!(
            world.raycast([0.0, 0.0, 0.0], [0.0; 3], 5.0),
            Err(BlockRaycastError::ZeroDirection)
        );
        assert_eq!(
            world.raycast([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], f32::INFINITY),
            Err(BlockRaycastError::InvalidMaximumDistance)
        );
    }
}
