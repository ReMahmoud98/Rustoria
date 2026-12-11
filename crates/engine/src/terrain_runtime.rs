//! Budgeted terrain runtime that joins the world streamer, deterministic
//! generator, world store, and bounded background CPU meshing.
//!
//! Terrain generation workers receive cancellation-aware jobs and return owned
//! chunks; mesh workers receive immutable snapshots and return revision-stamped
//! CPU results. GPU resources, persistence, and player input remain external.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use rustoria_content_registry::BaseGameContent;
use rustoria_gameplay::{GameplayWorldAccess, GameplayWorldEditError};
use rustoria_renderer::{
    ChunkMesh, MeshBuildQueue, Particle, ParticleSettings, ParticleSystem, ParticleTickReport,
};
use rustoria_world::{
    Block, BlockEditError, BlockEditImpact, BlockEditResult, ChunkLifecycle, ChunkPosition,
    ChunkStreamingManager, ChunkTopologyImpact, GenerationJob, LightingWorkQueue, StreamingConfig,
    TerrainConfig, TerrainConfigError, TerrainGenerationError, TerrainGenerator, World,
    WorldLightingReport, WorldMetadata, WorldPersistenceError, WorldSession, WorldSessionError,
    WorldStorage,
};

const LIGHTING_WORK_BUDGET_PER_TICK: usize = 4_096;

use crate::{
    generation_worker_pool::{
        GenerationWorkerPool, GenerationWorkerResult, MAX_GENERATION_WORKERS,
        MAX_QUEUED_GENERATION_JOBS,
    },
    MeshBuildInput, MeshBuildResult, MeshWorkerPool, MAX_MESH_WORKERS,
};

/// User-facing performance controls connected to actual engine work.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PerformanceSettings {
    pub render_distance_chunks: u32,
    pub generation_budget_per_tick: usize,
    pub mesh_budget_per_tick: usize,
    /// Approximate CPU payload budget for loaded chunks, meshes, and particles.
    pub memory_budget_bytes: usize,
    pub particles: ParticleSettings,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            render_distance_chunks: 4,
            generation_budget_per_tick: 2,
            mesh_budget_per_tick: 2,
            memory_budget_bytes: 64 * 1024 * 1024,
            particles: ParticleSettings::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerrainTickReport {
    pub requested_chunks: usize,
    pub generated_chunks: usize,
    pub generation_jobs_submitted: usize,
    pub cancelled_chunks: usize,
    pub failed_chunks: usize,
    pub meshes_built: usize,
    pub mesh_jobs_submitted: usize,
    pub loaded_chunks: usize,
    pub queued_meshes: usize,
    pub evicted_chunks: usize,
    /// Dirty chunk positions still queued for incremental lighting.
    pub pending_lighting_chunks: usize,
    /// True when queue overflow requires an authoritative resident-world rescan.
    pub lighting_rescan_required: bool,
    /// Voxel scan/frontier units consumed by the incremental light solver this tick.
    pub lighting_processed_units: usize,
    /// Chunks whose authoritative lighting was published this tick.
    pub lighting_changed_chunks: usize,
    /// True while a revision-safe lighting job still has unfinished work.
    pub lighting_in_progress: bool,
    pub memory_bytes: usize,
    pub memory_budget_exceeded: bool,
}

/// Approximate CPU payload accounting, not process RSS/PSS.
///
/// Chunk, mesh, and particle fields use backing-vector capacities. Worker
/// payloads are conservative bounded estimates. Runtime scratch vectors,
/// HashMap/VecDeque metadata, thread stacks, allocator fragmentation, Java-owned
/// direct-buffer memory, and GPU driver allocations are excluded and must be
/// measured separately.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TerrainMemoryStats {
    pub chunk_payload_bytes: usize,
    pub mesh_payload_bytes: usize,
    pub particle_payload_bytes: usize,
    /// Conservative estimate for worker-owned inputs and bounded mesh results.
    pub worker_payload_bytes: usize,
    pub total_payload_bytes: usize,
    pub loaded_chunks: usize,
    pub meshes: usize,
}

/// Why a decoded world could not be restored into this bounded runtime.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerrainRestoreError {
    RuntimeNotEmpty,
    TooManyChunks { found: usize, maximum: usize },
    SessionRestoreFailed,
    TrackingFailed { position: ChunkPosition },
}

/// Why a runtime block edit could not be safely applied.
#[derive(Debug, PartialEq)]
pub enum TerrainEditError {
    Block(BlockEditError),
    Session(WorldSessionError<()>),
    ChunkNotEditable {
        position: ChunkPosition,
        lifecycle: Option<ChunkLifecycle>,
    },
}

impl From<BlockEditError> for TerrainEditError {
    fn from(error: BlockEditError) -> Self {
        Self::Block(error)
    }
}

const MOBILE_MESH_WORKERS: usize = 2;
const MOBILE_MESH_QUEUE_CAPACITY: usize = 8;
// One chunk reserves 128 KiB of u16 block data plus 64 KiB of packed sky/block light.
const ESTIMATED_CHUNK_PAYLOAD_BYTES: usize = 192 * 1024;
const ESTIMATED_MESH_RESULT_BYTES: usize = 8 * 1024 * 1024;
/// Maximum expanded XYZ/RGB mesh payload transferred for one chunk.
pub const MAX_PACKED_MESH_BYTES_PER_CHUNK: usize =
    rustoria_renderer::MAX_PACKED_MESH_BYTES_PER_CHUNK;

/// Owns the first end-to-end CPU terrain pipeline.
///
/// Work is explicitly budgeted per call. Generation and CPU meshing run on
/// bounded worker pools; world mutation remains on the owning thread.
pub struct TerrainRuntime {
    generation_workers: GenerationWorkerPool,
    generation_jobs_in_flight: HashSet<ChunkPosition>,
    streaming: ChunkStreamingManager,
    session: WorldSession,
    mesh_queue: MeshBuildQueue,
    /// Coalesced dirty-light positions consumed by the bounded world lighting executor.
    lighting_work_queue: LightingWorkQueue,
    mesh_workers: MeshWorkerPool,
    mesh_jobs_in_flight: HashMap<ChunkPosition, u64>,
    generation_result_scratch: Vec<GenerationWorkerResult>,
    generation_job_scratch: Vec<GenerationJob>,
    mesh_result_scratch: Vec<MeshBuildResult>,
    pending_mesh_scratch: Vec<ChunkPosition>,
    chunk_position_scratch: Vec<ChunkPosition>,
    full_mesh_rescan_positions: Vec<ChunkPosition>,
    full_mesh_rescan_cursor: usize,
    mesh_epochs: HashMap<ChunkPosition, u64>,
    next_mesh_epoch: u64,
    pub(super) meshes: HashMap<ChunkPosition, ChunkMesh>,
    pub(super) mesh_revisions: HashMap<ChunkPosition, u64>,
    next_mesh_revision: u64,
    particles: ParticleSystem,
    generation_budget: usize,
    mesh_budget: usize,
    memory_budget_bytes: usize,
}

impl TerrainRuntime {
    pub fn new(seed: u64, config: StreamingConfig, mesh_budget: usize) -> Self {
        Self::from_session(
            WorldSession::create(WorldMetadata::default_for_seed(seed)),
            config,
            mesh_budget,
        )
    }

    /// Creates an empty runtime using the terrain settings stored with the world.
    pub fn new_with_terrain_config(
        seed: u64,
        terrain_config: TerrainConfig,
        config: StreamingConfig,
        mesh_budget: usize,
    ) -> Result<Self, TerrainConfigError> {
        let _validated = TerrainGenerator::with_config(seed, terrain_config)?;
        let mut metadata = WorldMetadata::default_for_seed(seed);
        metadata.terrain_config = terrain_config;
        Ok(Self::from_session(
            WorldSession::create(metadata),
            config,
            mesh_budget,
        ))
    }

    /// Creates a runtime around an existing authoritative session, including
    /// a world loaded from the generation-manifest persistence API.
    pub fn from_session(
        session: WorldSession,
        config: StreamingConfig,
        mesh_budget: usize,
    ) -> Self {
        let config = config.normalized();
        let mesh_capacity = config.max_loaded_chunks.saturating_mul(5);
        let metadata = session.metadata();
        let generator = TerrainGenerator::with_config_and_version(
            metadata.seed,
            metadata.terrain_config,
            metadata.terrain_algorithm_version,
        )
        .expect("WorldSession metadata contains validated terrain settings and version");
        Self {
            generation_workers: GenerationWorkerPool::new(generator),
            generation_jobs_in_flight: HashSet::with_capacity(
                MAX_GENERATION_WORKERS + MAX_QUEUED_GENERATION_JOBS,
            ),
            streaming: ChunkStreamingManager::new(config),
            session,
            mesh_queue: MeshBuildQueue::new(mesh_capacity),
            lighting_work_queue: LightingWorkQueue::new(),
            // Two workers limit CPU contention and cloned chunk memory on ARMv7.
            mesh_workers: MeshWorkerPool::new(
                MOBILE_MESH_WORKERS.min(MAX_MESH_WORKERS),
                MOBILE_MESH_QUEUE_CAPACITY,
            ),
            mesh_jobs_in_flight: HashMap::with_capacity(
                MOBILE_MESH_WORKERS + MOBILE_MESH_QUEUE_CAPACITY,
            ),
            generation_result_scratch: Vec::with_capacity(
                MAX_GENERATION_WORKERS + MAX_QUEUED_GENERATION_JOBS,
            ),
            generation_job_scratch: Vec::with_capacity(
                MAX_GENERATION_WORKERS + MAX_QUEUED_GENERATION_JOBS,
            ),
            mesh_result_scratch: Vec::with_capacity(MOBILE_MESH_WORKERS),
            pending_mesh_scratch: Vec::with_capacity(mesh_capacity),
            chunk_position_scratch: Vec::with_capacity(config.max_loaded_chunks),
            full_mesh_rescan_positions: Vec::with_capacity(config.max_loaded_chunks),
            full_mesh_rescan_cursor: 0,
            mesh_epochs: HashMap::with_capacity(config.max_loaded_chunks),
            next_mesh_epoch: 0,
            meshes: HashMap::with_capacity(config.max_loaded_chunks),
            mesh_revisions: HashMap::with_capacity(config.max_loaded_chunks),
            next_mesh_revision: 0,
            particles: ParticleSystem::new(ParticleSettings::default()),
            generation_budget: config.max_generation_jobs,
            mesh_budget,
            memory_budget_bytes: 64 * 1024 * 1024,
        }
    }

    /// Restores decoded chunks into an empty session and queues their initial meshes.
    /// The snapshot must fit the runtime's bounded resident-chunk budget.
    pub fn restore_world(
        &mut self,
        world: World,
        center: ChunkPosition,
    ) -> Result<(), TerrainRestoreError> {
        if self.session.world().chunk_count() != 0 || self.streaming.tracked_count() != 0 {
            return Err(TerrainRestoreError::RuntimeNotEmpty);
        }
        let count = world.chunk_count();
        let maximum = self.streaming.config().max_loaded_chunks;
        if count > maximum {
            return Err(TerrainRestoreError::TooManyChunks {
                found: count,
                maximum,
            });
        }
        let positions = world.chunk_positions();
        if !self.session.restore_world(world) {
            return Err(TerrainRestoreError::SessionRestoreFailed);
        }
        for position in positions {
            if !self.streaming.restore_resident(position, center) {
                return Err(TerrainRestoreError::TrackingFailed { position });
            }
            self.bump_mesh_epoch(position);
            self.mesh_queue.enqueue(position);
            self.lighting_work_queue.enqueue(position);
        }
        Ok(())
    }

    /// Creates an empty runtime while preserving every saved world setting,
    /// including its terrain algorithm and content fingerprint.
    pub fn new_with_metadata(
        metadata: WorldMetadata,
        config: StreamingConfig,
        mesh_budget: usize,
    ) -> Result<Self, TerrainConfigError> {
        TerrainGenerator::with_config_and_version(
            metadata.seed,
            metadata.terrain_config,
            metadata.terrain_algorithm_version,
        )?;
        Ok(Self::from_session(
            WorldSession::create(metadata),
            config,
            mesh_budget,
        ))
    }

    /// Builds a runtime around a committed session and queues meshes for its
    /// already-loaded chunks. Oversized saves are rejected before any state changes.
    pub fn from_session_with_restore(
        session: WorldSession,
        config: StreamingConfig,
        mesh_budget: usize,
    ) -> Result<Self, TerrainRestoreError> {
        let config = config.normalized();
        let count = session.world().chunk_count();
        if count > config.max_loaded_chunks {
            return Err(TerrainRestoreError::TooManyChunks {
                found: count,
                maximum: config.max_loaded_chunks,
            });
        }
        let metadata = session.metadata();
        let player = metadata.player_state();
        let position = player.position();
        let center =
            ChunkPosition::from_block(position[0].floor() as i32, position[2].floor() as i32);
        let mut runtime = Self::from_session(session, config, mesh_budget);
        let positions = runtime.session.world().chunk_positions();
        for position in positions {
            if !runtime.streaming.restore_resident(position, center) {
                return Err(TerrainRestoreError::TrackingFailed { position });
            }
            runtime.bump_mesh_epoch(position);
            runtime.mesh_queue.enqueue(position);
            runtime.lighting_work_queue.enqueue(position);
        }
        Ok(runtime)
    }

    /// Applies validated settings to streaming, meshing, and particle systems.
    pub fn apply_performance_settings(
        &mut self,
        mut settings: PerformanceSettings,
    ) -> PerformanceSettings {
        settings.render_distance_chunks = settings.render_distance_chunks.clamp(2, 16);
        settings.generation_budget_per_tick = settings.generation_budget_per_tick.clamp(1, 4);
        settings.mesh_budget_per_tick = settings.mesh_budget_per_tick.clamp(1, 8);
        settings.memory_budget_bytes = settings
            .memory_budget_bytes
            .clamp(64 * 1024, 512 * 1024 * 1024);
        let effective_distance = self
            .streaming
            .set_view_distance(settings.render_distance_chunks);
        settings.render_distance_chunks = effective_distance;
        self.generation_budget = settings.generation_budget_per_tick;
        self.mesh_budget = settings.mesh_budget_per_tick;
        self.memory_budget_bytes = settings.memory_budget_bytes;
        self.particles.set_settings(settings.particles);
        settings.particles = self.particles.settings();
        settings
    }

    pub fn spawn_particle(&mut self, particle: Particle) -> bool {
        self.particles.spawn(particle)
    }

    pub fn tick_particles(&mut self, delta_seconds: f32) -> ParticleTickReport {
        self.particles.tick(delta_seconds)
    }

    pub fn particles(&self) -> &ParticleSystem {
        &self.particles
    }

    pub fn set_view_distance(&mut self, chunks: u32) -> u32 {
        self.streaming.set_view_distance(chunks)
    }

    pub fn set_generation_budget(&mut self, budget: usize) {
        self.generation_budget = budget;
    }

    pub fn set_mesh_budget(&mut self, budget: usize) {
        self.mesh_budget = budget;
    }

    pub fn world(&self) -> &World {
        self.session.world()
    }

    /// Rebuilds the current loaded world's lighting from the compiled base-game
    /// block registry. The operation is explicit so callers can schedule it
    /// outside latency-sensitive frame work.
    pub fn rebuild_lighting(&mut self) -> Result<WorldLightingReport, WorldSessionError<()>> {
        static CONTENT: OnceLock<BaseGameContent> = OnceLock::new();
        let content = CONTENT.get_or_init(BaseGameContent::new);
        // Capture revisions before the explicit maintenance operation so only
        // chunks whose persisted light data actually changed are remeshed.
        let previous_revisions: Vec<_> = self
            .session
            .world()
            .chunk_positions()
            .into_iter()
            .filter_map(|position| {
                self.session
                    .world()
                    .get_chunk(position)
                    .map(|chunk| (position, chunk.revision()))
            })
            .collect();
        let report = self.session.rebuild_lighting_with(|block| {
            content
                .block_light_properties(block)
                .unwrap_or(rustoria_world::LightBlockProperties::OPAQUE)
        })?;

        // Do not clear the queue here: it may also contain positions for
        // chunks evicted from the resident world. A loaded-world rebuild cannot
        // prove those persisted chunks were covered. The incremental executor
        // can cheaply skip positions whose lighting is already valid.

        if report.changed_chunks > 0 {
            let changed_positions: Vec<_> = previous_revisions
                .into_iter()
                .filter_map(|(position, revision)| {
                    self.session
                        .world()
                        .get_chunk(position)
                        .filter(|chunk| chunk.revision() != revision)
                        .map(|_| position)
                })
                .collect();

            // Lighting is part of the durable chunk snapshot. Protect changed
            // chunks until their new revisions are saved, just like block edits.
            for position in &changed_positions {
                if matches!(
                    self.streaming.lifecycle(*position),
                    Some(ChunkLifecycle::Ready | ChunkLifecycle::Resident)
                ) {
                    let _ = self.streaming.mark_dirty(*position);
                }
            }
            // Mesh workers consume immutable chunk copies. Enqueueing the
            // changed chunks invalidates in-flight stale meshes via the
            // existing mesh epoch and keeps rebuild work within the normal
            // per-tick mesh budget.
            self.enqueue_mesh_positions(changed_positions);
        }
        Ok(report)
    }

    /// Number of coalesced chunk positions awaiting incremental light work.
    pub fn pending_lighting_chunks(&self) -> usize {
        self.lighting_work_queue.len()
    }

    /// Whether queue overflow requires a full authoritative resident-world rescan.
    pub fn lighting_rescan_required(&self) -> bool {
        self.lighting_work_queue.rescan_required()
    }

    /// Returns the authoritative gameplay and persistence owner.
    pub fn session(&self) -> &WorldSession {
        &self.session
    }

    /// Returns mutable access only to the session facade, never to its World.
    pub fn session_mut(&mut self) -> &mut WorldSession {
        &mut self.session
    }

    pub fn mesh(&self, position: ChunkPosition) -> Option<&ChunkMesh> {
        self.meshes.get(&position)
    }

    pub fn mesh_count(&self) -> usize {
        self.meshes.len()
    }

    /// Monotonic content revision for a ready CPU mesh. A renderer can retain
    /// its GPU buffer until this value changes instead of re-uploading every frame.
    pub fn mesh_revision(&self, position: ChunkPosition) -> Option<u64> {
        self.mesh_revisions.get(&position).copied()
    }

    /// Copies a ready chunk mesh into a reusable, non-indexed GLES-friendly
    /// vertex buffer. Each vertex is XYZ (three native-endian u16 values) + RGB + one zero padding byte (ten bytes total); indices are
    /// expanded in triangle order so the Android side can use glDrawArrays.
    ///
    /// The caller owns and reuses `output` across frames. This avoids a new
    /// allocation for every upload and keeps GPU/JNI work outside the engine.
    /// Returns false when the mesh is not ready or exceeds the per-chunk cap.
    pub fn copy_mesh_vertices_packed(&self, position: ChunkPosition, output: &mut Vec<u8>) -> bool {
        output.clear();
        let Some(mesh) = self.meshes.get(&position) else {
            return false;
        };
        let Some(required) = mesh
            .indices
            .len()
            .checked_mul(rustoria_renderer::PACKED_VERTEX_STRIDE)
        else {
            return false;
        };
        if required == 0 || required > MAX_PACKED_MESH_BYTES_PER_CHUNK {
            return false;
        }
        if output.capacity() < required {
            output.reserve(required);
        }
        for &index in &mesh.indices {
            let Some(vertex) = mesh.vertices.get(index as usize) else {
                output.clear();
                return false;
            };
            for coordinate in vertex.position {
                output.extend_from_slice(&coordinate.to_ne_bytes());
            }
            output.extend_from_slice(&vertex.color);
            output.push(vertex.atlas_tile_index);
        }
        output.len() == required
    }

    /// Packs a mesh directly into caller-owned storage without an intermediate Vec.
    /// Returns the number of bytes written, or None if the mesh is missing, invalid,
    /// empty, or larger than the shared transfer limit/output slice.
    pub fn copy_mesh_vertices_packed_into(
        &self,
        position: ChunkPosition,
        output: &mut [u8],
    ) -> Option<usize> {
        let mesh = self.meshes.get(&position)?;
        let required = mesh
            .indices
            .len()
            .checked_mul(rustoria_renderer::PACKED_VERTEX_STRIDE)?;
        if required == 0 || required > MAX_PACKED_MESH_BYTES_PER_CHUNK || required > output.len() {
            return None;
        }

        for (vertex_index, &index) in mesh.indices.iter().enumerate() {
            let vertex = mesh.vertices.get(index as usize)?;
            let offset = vertex_index * rustoria_renderer::PACKED_VERTEX_STRIDE;
            for (axis, coordinate) in vertex.position.iter().enumerate() {
                let coordinate_offset =
                    offset + rustoria_renderer::PACKED_POSITION_OFFSET + axis * 2;
                output[coordinate_offset..coordinate_offset + 2]
                    .copy_from_slice(&coordinate.to_ne_bytes());
            }
            let color_start = offset + rustoria_renderer::PACKED_COLOR_OFFSET;
            let color_end = color_start + rustoria_renderer::PACKED_COLOR_COMPONENTS;
            output[color_start..color_end].copy_from_slice(&vertex.color);
            output[offset + rustoria_renderer::PACKED_ATLAS_TILE_OFFSET] = vertex.atlas_tile_index;
        }
        Some(required)
    }

    /// Appends ready mesh positions to a caller-owned reusable vector.
    /// Sorting makes upload order stable despite the backing HashMap.
    pub fn mesh_positions_into(&self, output: &mut Vec<ChunkPosition>) {
        output.clear();
        output.extend(self.meshes.keys().copied());
        output.sort_unstable_by_key(|position| (position.x, position.z));
    }

    /// Edits a loaded block and schedules the changed chunk plus affected
    /// loaded neighbors for bounded remeshing. Successful edits protect the
    /// chunk from eviction until the caller acknowledges a completed save.
    pub fn set_block(
        &mut self,
        x: i32,
        y: usize,
        z: i32,
        block: Block,
    ) -> Result<BlockEditResult, TerrainEditError> {
        let position = ChunkPosition::from_block(x, z);
        if self.session.world().get_chunk(position).is_none() {
            return Err(BlockEditError::MissingChunk { position }.into());
        }

        // Do not mutate world data unless the streaming lifecycle can protect
        // the edited chunk from eviction until a durable save is acknowledged.
        let lifecycle = self.streaming.lifecycle(position);
        if !matches!(
            lifecycle,
            Some(ChunkLifecycle::Ready | ChunkLifecycle::Resident | ChunkLifecycle::Dirty)
        ) {
            return Err(TerrainEditError::ChunkNotEditable {
                position,
                lifecycle,
            });
        }

        let result = self
            .session
            .edit_block_with_impact(x, y, z, block)
            .map_err(TerrainEditError::Session)?;
        if let Some(changed_position) = result.impact.changed_chunk {
            if matches!(
                lifecycle,
                Some(ChunkLifecycle::Ready | ChunkLifecycle::Resident)
            ) && !self.streaming.mark_dirty(changed_position)
            {
                return Err(TerrainEditError::ChunkNotEditable {
                    position: changed_position,
                    lifecycle: self.streaming.lifecycle(changed_position),
                });
            }
            self.enqueue_edit_impact(result.impact);
        }
        Ok(result)
    }

    /// Synchronously persists dirty chunks through the supplied storage backend.
    ///
    /// Call this from a storage worker, not the render thread. Each successful
    /// per-chunk atomic write is acknowledged even if a later chunk write fails.
    /// This does not save world metadata or player state.
    pub fn save_dirty_chunks<S: WorldStorage>(
        &mut self,
        storage: &mut S,
    ) -> Result<usize, WorldPersistenceError<S::Error>> {
        let result = self.session.save_dirty_chunks_legacy(storage);

        // The persistence routine acknowledges each completed file write.
        // Reconcile the streaming lifecycle even when a later write failed.
        for position in self.session.world().chunk_positions() {
            if self.session.world().chunk_is_dirty(position) == Some(false)
                && self.streaming.lifecycle(position) == Some(ChunkLifecycle::Dirty)
            {
                self.streaming.mark_saved(position);
            }
        }

        result
    }

    /// Acknowledges a revision only after its snapshot has been persisted.
    /// If newer edits exist, the chunk remains dirty and cannot be evicted.
    pub fn mark_chunk_saved(&mut self, position: ChunkPosition, revision: u64) -> bool {
        if !self.session.mark_chunk_saved(position, revision) {
            return false;
        }
        if self.session.world().chunk_is_dirty(position) == Some(false) {
            self.streaming.mark_saved(position);
        }
        true
    }

    /// Returns true when tracked CPU payloads approach the configured memory ceiling.
    /// In-flight worker payloads are conservatively estimated; allocator overhead is excluded.
    pub fn memory_pressure(&self) -> bool {
        let stats = self.memory_stats();
        stats.total_payload_bytes >= self.memory_budget_bytes.saturating_mul(4) / 5
    }

    /// Number of additional generation jobs whose chunk payload reservations
    /// fit within the remaining CPU payload budget.
    fn available_generation_memory_slots(&self) -> usize {
        self.memory_budget_bytes
            .saturating_sub(self.memory_stats().total_payload_bytes)
            / ESTIMATED_CHUNK_PAYLOAD_BYTES
    }

    /// Returns whether one more immutable mesh snapshot and its bounded
    /// result allowance fit inside the runtime CPU payload budget.
    ///
    /// This check happens before cloning the target and neighbor chunks. The
    /// reservation mirrors memory_stats(): five chunk snapshots plus one
    /// conservative mesh-result allowance until the bounded result slots are
    /// fully accounted for.
    fn can_submit_mesh_job(&self) -> bool {
        let current_jobs = self.mesh_jobs_in_flight.len();
        let result_slots = MOBILE_MESH_WORKERS.saturating_mul(2);
        let current_results = current_jobs.min(result_slots);
        let projected_results = current_jobs.saturating_add(1).min(result_slots);
        let additional_result_bytes = projected_results
            .saturating_sub(current_results)
            .saturating_mul(ESTIMATED_MESH_RESULT_BYTES);
        let additional_snapshot_bytes = ESTIMATED_CHUNK_PAYLOAD_BYTES.saturating_mul(5);
        let reservation = additional_snapshot_bytes.saturating_add(additional_result_bytes);
        self.memory_stats()
            .total_payload_bytes
            .saturating_add(reservation)
            <= self.memory_budget_bytes
    }

    /// Reports CPU payload capacities and conservative worker estimates.
    /// Runtime scratch, allocator/map overhead, and GPU copies are excluded.
    pub fn memory_stats(&self) -> TerrainMemoryStats {
        let chunk_payload_bytes = self.session.world().allocated_chunk_payload_bytes();
        let mesh_payload_bytes = self.meshes.values().fold(0usize, |total, mesh| {
            total.saturating_add(mesh.allocated_bytes())
        });
        let particle_payload_bytes = self.particles.allocated_bytes();
        // Every queued/active mesh job owns up to five chunk snapshots.
        // The result channel buffers one completed mesh per worker, while each
        // worker may also hold one result blocked on publication. Reserve for
        // both bounded groups, not for every queued input job.
        let mesh_jobs = self.mesh_jobs_in_flight.len();
        let mesh_snapshot_bytes =
            mesh_jobs.saturating_mul(ESTIMATED_CHUNK_PAYLOAD_BYTES.saturating_mul(5));
        let active_mesh_results = mesh_jobs.min(MOBILE_MESH_WORKERS.saturating_mul(2));
        let mesh_result_bytes = active_mesh_results.saturating_mul(ESTIMATED_MESH_RESULT_BYTES);
        let worker_payload_bytes = self
            .generation_jobs_in_flight
            .len()
            .saturating_mul(ESTIMATED_CHUNK_PAYLOAD_BYTES)
            .saturating_add(mesh_snapshot_bytes)
            .saturating_add(mesh_result_bytes);
        TerrainMemoryStats {
            chunk_payload_bytes,
            mesh_payload_bytes,
            particle_payload_bytes,
            worker_payload_bytes,
            total_payload_bytes: chunk_payload_bytes
                .saturating_add(mesh_payload_bytes)
                .saturating_add(particle_payload_bytes)
                .saturating_add(worker_payload_bytes),
            loaded_chunks: self.session.world().chunk_count(),
            meshes: self.meshes.len(),
        }
    }

    fn bump_mesh_epoch(&mut self, position: ChunkPosition) -> u64 {
        self.next_mesh_epoch = self.next_mesh_epoch.wrapping_add(1);
        if self.next_mesh_epoch == 0 {
            self.next_mesh_epoch = 1;
        }
        self.mesh_epochs.insert(position, self.next_mesh_epoch);
        self.next_mesh_epoch
    }

    fn enqueue_mesh_positions(
        &mut self,
        positions: impl IntoIterator<Item = ChunkPosition>,
    ) -> usize {
        let mut added = 0;
        for position in positions {
            self.bump_mesh_epoch(position);
            if self.mesh_queue.enqueue(position) {
                added += 1;
            }
        }
        added
    }

    fn enqueue_edit_impact(&mut self, impact: BlockEditImpact) -> usize {
        let positions = impact
            .changed_chunk
            .into_iter()
            .chain(impact.neighbor_chunks_to_remesh.into_iter().flatten());
        let added = self.enqueue_mesh_positions(positions);
        if let Some(position) = impact.changed_chunk {
            let lighting_neighbors = self.session.world().loaded_horizontal_neighbors(position);
            for neighbor in lighting_neighbors.into_iter().flatten() {
                if matches!(
                    self.streaming.lifecycle(neighbor),
                    Some(ChunkLifecycle::Ready | ChunkLifecycle::Resident)
                ) {
                    let _ = self.streaming.mark_dirty(neighbor);
                }
            }
            self.lighting_work_queue
                .enqueue_with_neighbors(position, lighting_neighbors);
        }
        added
    }

    fn enqueue_topology_impact(&mut self, impact: ChunkTopologyImpact) -> usize {
        let positions = impact
            .chunk_to_build
            .into_iter()
            .chain(impact.neighbors_to_remesh.into_iter().flatten());
        let added = self.enqueue_mesh_positions(positions);
        if let Some(position) = impact.chunk_to_build {
            self.lighting_work_queue
                .enqueue_with_neighbors(position, impact.neighbors_to_remesh);
        } else {
            for position in impact.neighbors_to_remesh.into_iter().flatten() {
                self.lighting_work_queue.enqueue(position);
            }
        }
        for position in impact.neighbors_to_remesh.into_iter().flatten() {
            if matches!(
                self.streaming.lifecycle(position),
                Some(ChunkLifecycle::Ready | ChunkLifecycle::Resident)
            ) {
                let _ = self.streaming.mark_dirty(position);
            }
        }
        added
    }

    /// Releases clean chunks that have left the complete view + preload window.
    ///
    /// This runs independently of memory pressure: otherwise clean resident
    /// chunks from old player locations could occupy the tracked-chunk budget
    /// forever and prevent new terrain from being requested.
    fn start_full_mesh_rescan_if_needed(&mut self) {
        if !self.mesh_queue.begin_full_rescan() {
            return;
        }
        self.full_mesh_rescan_positions.clear();
        self.session
            .world()
            .chunk_positions_into(&mut self.full_mesh_rescan_positions);
        self.full_mesh_rescan_positions.retain(|position| {
            matches!(
                self.streaming.lifecycle(*position),
                Some(ChunkLifecycle::Ready | ChunkLifecycle::Resident | ChunkLifecycle::Dirty)
            )
        });
        self.full_mesh_rescan_positions
            .sort_unstable_by_key(|position| (position.x, position.z));
        self.full_mesh_rescan_cursor = 0;
    }

    /// Drops derived CPU mesh state without touching authoritative chunk data.
    fn evict_transient_mesh(&mut self, position: ChunkPosition) {
        self.bump_mesh_epoch(position);
        self.mesh_queue.remove(position);
        let has_in_flight_mesh = self.mesh_jobs_in_flight.contains_key(&position);
        self.meshes.remove(&position);
        self.mesh_revisions.remove(&position);
        if !has_in_flight_mesh {
            self.mesh_epochs.remove(&position);
        }
    }

    fn fill_mesh_queue_from_full_rescan(&mut self) {
        while self.full_mesh_rescan_cursor < self.full_mesh_rescan_positions.len()
            && !self.mesh_queue.is_full()
        {
            let position = self.full_mesh_rescan_positions[self.full_mesh_rescan_cursor];
            if self.streaming.lifecycle(position).is_some() {
                self.mesh_queue.enqueue(position);
            }
            self.full_mesh_rescan_cursor += 1;
        }
        if self.full_mesh_rescan_cursor >= self.full_mesh_rescan_positions.len() {
            self.full_mesh_rescan_positions.clear();
            self.full_mesh_rescan_cursor = 0;
        }
    }

    fn evict_out_of_range(&mut self, center: ChunkPosition) -> usize {
        let config = self.streaming.config();
        let radius = config
            .effective_view_distance()
            .saturating_add(config.preload_margin_chunks)
            .min(rustoria_world::MAX_STREAM_RADIUS) as u64;
        let radius_squared = radius.saturating_mul(radius);

        self.session
            .world()
            .chunk_positions_into(&mut self.chunk_position_scratch);
        let candidate_count = self.chunk_position_scratch.len();
        let mut evicted = 0;
        for index in 0..candidate_count {
            let position = self.chunk_position_scratch[index];
            let dx = u64::from(position.x.abs_diff(center.x));
            let dz = u64::from(position.z.abs_diff(center.z));
            if dx.saturating_mul(dx).saturating_add(dz.saturating_mul(dz)) <= radius_squared
                || self.session.world().chunk_is_dirty(position) != Some(false)
                || !matches!(
                    self.streaming.lifecycle(position),
                    Some(ChunkLifecycle::Ready | ChunkLifecycle::Resident)
                )
            {
                continue;
            }
            if !self.streaming.begin_eviction(position) {
                continue;
            }
            self.evict_transient_mesh(position);
            if self.streaming.finish_eviction(position) {
                evicted += 1;
            }
        }
        self.chunk_position_scratch.clear();
        evicted
    }

    fn trim_memory(&mut self, center: ChunkPosition) -> usize {
        let mut evicted = 0;
        while self.memory_stats().total_payload_bytes > self.memory_budget_bytes {
            self.session
                .world()
                .chunk_positions_into(&mut self.chunk_position_scratch);
            let radius = u64::from(self.streaming.config().effective_view_distance());
            let radius_squared = radius.saturating_mul(radius);
            let mut candidate: Option<(ChunkPosition, u64)> = None;

            for index in 0..self.chunk_position_scratch.len() {
                let position = self.chunk_position_scratch[index];
                if position == center
                    || self.session.world().chunk_is_dirty(position) != Some(false)
                    || !matches!(
                        self.streaming.lifecycle(position),
                        Some(ChunkLifecycle::Ready | ChunkLifecycle::Resident)
                    )
                {
                    continue;
                }
                let dx = u64::from(position.x.abs_diff(center.x));
                let dz = u64::from(position.z.abs_diff(center.z));
                let distance_squared = dx.saturating_mul(dx).saturating_add(dz.saturating_mul(dz));
                // Keep chunks inside the active view radius to avoid eviction/reload churn.
                if distance_squared <= radius_squared {
                    continue;
                }
                if candidate.map_or(true, |(_, farthest)| distance_squared > farthest) {
                    candidate = Some((position, distance_squared));
                }
            }
            self.chunk_position_scratch.clear();

            let Some((position, _)) = candidate else {
                let current_distance = self.streaming.config().effective_view_distance();
                if current_distance > 2 {
                    self.streaming.set_view_distance(current_distance - 1);
                    self.streaming.refresh(center);
                    continue;
                }
                break;
            };
            if !self.streaming.begin_eviction(position) {
                break;
            }
            self.evict_transient_mesh(position);
            if !self.streaming.finish_eviction(position) {
                break;
            }
            evicted += 1;
        }
        evicted
    }

    pub fn streaming_lifecycle(&self, position: ChunkPosition) -> Option<ChunkLifecycle> {
        self.streaming.lifecycle(position)
    }

    /// Advances bounded generation and mesh work around the current player chunk.
    pub fn tick(&mut self, center: ChunkPosition) -> TerrainTickReport {
        let requested_chunks = self.streaming.refresh(center);
        // Process worker completions before scheduling more work so manager
        // slots are released promptly, including cancelled and failed jobs.
        self.generation_workers.drain_completed_into(
            MAX_GENERATION_WORKERS + MAX_QUEUED_GENERATION_JOBS,
            &mut self.generation_result_scratch,
        );
        let mut generated_chunks = 0;
        let mut generation_jobs_submitted = 0;
        let mut cancelled_chunks = 0;
        let mut failed_chunks = 0;

        while let Some(completed) = self.generation_result_scratch.pop() {
            let job = completed.job;
            let position = job.request.position;
            self.generation_jobs_in_flight.remove(&position);
            match completed.result {
                Ok(chunk) => {
                    if self.streaming.complete_generation(&job) {
                        match self.session.insert_chunk_with_impact(chunk) {
                            Ok(impact) => {
                                self.enqueue_topology_impact(impact);
                                generated_chunks += 1;
                            }
                            Err(_) => {
                                // The authoritative session enforces the snapshot
                                // chunk cap. Release this transient tracking slot;
                                // never discard or replace existing world data.
                                if self.streaming.begin_eviction(position) {
                                    self.streaming.finish_eviction(position);
                                }
                                failed_chunks += 1;
                            }
                        }
                    } else if self.streaming.lifecycle(position)
                        == Some(ChunkLifecycle::CancelPending)
                    {
                        self.streaming.finish_cancelled_job(&job);
                        cancelled_chunks += 1;
                    }
                }
                Err(TerrainGenerationError::Cancelled) => {
                    if self.streaming.lifecycle(position) == Some(ChunkLifecycle::CancelPending) {
                        self.streaming.finish_cancelled_job(&job);
                    } else {
                        self.streaming.fail_generation_job(&job);
                        failed_chunks += 1;
                    }
                    cancelled_chunks += 1;
                }
                Err(TerrainGenerationError::ChunkCoordinateOverflow { .. }) => {
                    if self.streaming.lifecycle(position) == Some(ChunkLifecycle::CancelPending) {
                        self.streaming.finish_cancelled_job(&job);
                        cancelled_chunks += 1;
                    } else {
                        self.streaming.fail_generation_job(&job);
                        failed_chunks += 1;
                    }
                }
            }
        }

        // The pool has two workers and two queued slots. Count both active and
        // queued submissions so the manager never hands out more work than the
        // executor can retain without blocking or losing cancellation ownership.
        let generation_capacity = MAX_GENERATION_WORKERS + MAX_QUEUED_GENERATION_JOBS;
        let available_generation_slots =
            generation_capacity.saturating_sub(self.generation_jobs_in_flight.len());
        let generation_limit = self
            .generation_budget
            .min(available_generation_slots)
            .min(self.available_generation_memory_slots());
        self.streaming
            .take_generation_jobs_into(generation_limit, &mut self.generation_job_scratch);
        // Preserve the manager's nearest-first request order when dispatching.
        // Popping from the end here would reverse the priority of each batch.
        let generation_job_count = self.generation_job_scratch.len();
        for index in 0..generation_job_count {
            // Clone only the small request/token handle so the reusable scratch
            // vector is not mutably borrowed while runtime state is updated.
            let job = self.generation_job_scratch[index].clone();
            let position = job.request.position;
            // Re-entering a previously visited area reuses its authoritative
            // chunk. Only transient streaming/mesh state was evicted.
            if self.session.world().get_chunk(position).is_some() {
                if self.streaming.complete_generation(&job) {
                    self.streaming.mark_resident(position);
                    self.lighting_work_queue.enqueue(position);
                    if !self.meshes.contains_key(&position) {
                        self.enqueue_mesh_positions([position]);
                    }
                } else if self.streaming.lifecycle(position) == Some(ChunkLifecycle::CancelPending)
                {
                    self.streaming.finish_cancelled_job(&job);
                    cancelled_chunks += 1;
                }
                continue;
            }
            match self.generation_workers.try_submit(job) {
                Ok(()) => {
                    self.generation_jobs_in_flight.insert(position);
                    generation_jobs_submitted += 1;
                }
                Err(job) => {
                    // This should only occur if the executor has disconnected or
                    // saturated unexpectedly. Release the manager slot; refresh()
                    // will request the still-needed chunk again on the next tick.
                    if self.streaming.lifecycle(position) == Some(ChunkLifecycle::CancelPending) {
                        self.streaming.finish_cancelled_job(&job);
                        cancelled_chunks += 1;
                    } else {
                        self.streaming.fail_generation_job(&job);
                    }
                }
            }
        }
        self.generation_job_scratch.clear();

        let mut lighting_processed_units = 0;
        let mut lighting_changed_chunks = 0;
        let mut lighting_in_progress = false;
        if self.session.world().chunk_count() > 0
            && (!self.lighting_work_queue.is_empty() || self.lighting_work_queue.rescan_required())
        {
            static CONTENT: OnceLock<BaseGameContent> = OnceLock::new();
            let content = CONTENT.get_or_init(BaseGameContent::new);
            if let Ok(report) =
                self.session
                    .step_incremental_lighting(LIGHTING_WORK_BUDGET_PER_TICK, |block| {
                        content
                            .block_light_properties(block)
                            .unwrap_or(rustoria_world::LightBlockProperties::OPAQUE)
                    })
            {
                lighting_processed_units = report.processed_units;
                lighting_changed_chunks = report.changed_positions.len();
                if report.complete {
                    // The solver committed only after validating every captured
                    // chunk revision and the complete resident topology. Acknowledge
                    // only covered resident coordinates; evicted work remains queued.
                    self.lighting_work_queue
                        .acknowledge_resident_rebuild(&report.covered_positions);
                    for position in &report.changed_positions {
                        if matches!(
                            self.streaming.lifecycle(*position),
                            Some(ChunkLifecycle::Ready | ChunkLifecycle::Resident)
                        ) {
                            let _ = self.streaming.mark_dirty(*position);
                        }
                    }
                    self.enqueue_mesh_positions(report.changed_positions);
                } else {
                    // Stale snapshots are discarded by WorldSession; queued dirty
                    // positions remain latched and a fresh snapshot starts next tick.
                    lighting_in_progress = !report.stale;
                }
            } else {
                lighting_in_progress = true;
            }
        }

        // Commit only completed results whose target and neighbor revisions still
        // match the live world. A stale result is discarded and queued again.
        self.mesh_workers
            .drain_completed_into(self.mesh_budget, &mut self.mesh_result_scratch);
        let mut meshes_built = 0;
        while let Some(result) = self.mesh_result_scratch.pop() {
            let position = result.position();
            let submitted_epoch = self.mesh_jobs_in_flight.remove(&position);
            let current_epoch = self.mesh_epochs.get(&position).copied();
            if submitted_epoch.is_some()
                && submitted_epoch == current_epoch
                && result.is_current(self.session.world())
            {
                self.meshes.insert(position, result.into_mesh());
                self.next_mesh_revision = self.next_mesh_revision.wrapping_add(1).max(1);
                self.mesh_revisions
                    .insert(position, self.next_mesh_revision);
                self.streaming.mark_resident(position);
                meshes_built += 1;
            } else if self.session.world().get_chunk(position).is_some()
                && self.streaming.lifecycle(position).is_some()
            {
                // Requeue only while the chunk is still tracked for the active
                // view. A stale result for an evicted mesh is simply discarded.
                self.mesh_queue.enqueue(position);
            } else {
                self.mesh_epochs.remove(&position);
            }
        }

        // Queue overflow requests an authoritative rebuild of every loaded
        // chunk. Refill in bounded batches so even worlds larger than the queue
        // capacity cannot permanently lose a mesh update.
        self.start_full_mesh_rescan_if_needed();
        self.fill_mesh_queue_from_full_rescan();

        // Snapshot and submit bounded jobs. The authoritative WorldSession
        // remains owner-thread confined; workers receive immutable chunk copies.
        self.pending_mesh_scratch.clear();
        self.mesh_queue
            .drain_budget_into(self.mesh_budget, &mut self.pending_mesh_scratch);
        let mut mesh_jobs_submitted = 0;
        let pending_count = self.pending_mesh_scratch.len();
        for index in 0..pending_count {
            let position = self.pending_mesh_scratch[index];
            if self.mesh_jobs_in_flight.contains_key(&position) {
                continue;
            }
            if !self.can_submit_mesh_job() {
                // Keep the work queued without allocating five cloned chunk
                // snapshots when the projected worker payload would exceed
                // the CPU memory budget. Retry after memory pressure subsides.
                for pending_index in index..pending_count {
                    self.mesh_queue
                        .enqueue(self.pending_mesh_scratch[pending_index]);
                }
                break;
            }
            let Some(input) = MeshBuildInput::capture(self.session.world(), position) else {
                continue;
            };
            match self.mesh_workers.try_submit(input) {
                Ok(()) => {
                    let epoch = self.mesh_epochs.get(&position).copied().unwrap_or(0);
                    self.mesh_jobs_in_flight.insert(position, epoch);
                    mesh_jobs_submitted += 1;
                }
                Err(_error) => {
                    // Return this item and every not-yet-visited item. A
                    // saturated worker queue must never silently drop meshes.
                    for pending_index in index..pending_count {
                        self.mesh_queue
                            .enqueue(self.pending_mesh_scratch[pending_index]);
                    }
                    break;
                }
            }
        }
        self.pending_mesh_scratch.clear();

        let out_of_range_evictions = self.evict_out_of_range(center);
        let budget_evictions = self.trim_memory(center);
        let evicted_chunks = out_of_range_evictions.saturating_add(budget_evictions);
        self.start_full_mesh_rescan_if_needed();
        self.fill_mesh_queue_from_full_rescan();
        let memory = self.memory_stats();
        TerrainTickReport {
            requested_chunks,
            generated_chunks,
            generation_jobs_submitted,
            cancelled_chunks,
            failed_chunks,
            meshes_built,
            mesh_jobs_submitted,
            loaded_chunks: self.session.world().chunk_count(),
            queued_meshes: self.mesh_queue.len().saturating_add(
                self.full_mesh_rescan_positions
                    .len()
                    .saturating_sub(self.full_mesh_rescan_cursor),
            ),
            evicted_chunks,
            pending_lighting_chunks: self.lighting_work_queue.len(),
            lighting_rescan_required: self.lighting_work_queue.rescan_required(),
            lighting_processed_units,
            lighting_changed_chunks,
            lighting_in_progress,
            memory_bytes: memory.total_payload_bytes,
            memory_budget_exceeded: memory.total_payload_bytes > self.memory_budget_bytes,
        }
    }
}

/// Requests cooperative cancellation before worker pools are dropped and joined.
/// This keeps pause/close from waiting for generation jobs that no longer have
/// a consumer on the Android side.
impl GameplayWorldAccess for TerrainRuntime {
    fn world(&self) -> &World {
        self.session.world()
    }

    fn edit_block(
        &mut self,
        x: i32,
        y: usize,
        z: i32,
        block: Block,
    ) -> Result<rustoria_world::BlockEditOutcome, GameplayWorldEditError> {
        self.set_block(x, y, z, block)
            .map(|result| result.outcome)
            .map_err(|error| match error {
                TerrainEditError::Block(error) => GameplayWorldEditError::Block(error),
                TerrainEditError::ChunkNotEditable { .. } | TerrainEditError::Session(_) => {
                    GameplayWorldEditError::ChunkNotEditable
                }
            })
    }
}

impl Drop for TerrainRuntime {
    fn drop(&mut self) {
        self.streaming.cancel_all_generation_jobs();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_world::{Chunk, World, WorldFile, WorldMetadata, WorldSession};

    fn compact_config() -> StreamingConfig {
        StreamingConfig {
            view_distance_chunks: 2,
            preload_margin_chunks: 0,
            max_loaded_chunks: 64,
            max_generation_jobs: 2,
        }
    }

    #[test]
    fn terrain_tick_runs_incremental_lighting_with_a_hard_work_budget() {
        let mut runtime = TerrainRuntime::new(93, compact_config(), 4);
        let center = ChunkPosition::default();
        let mut world = World::new();
        world.insert_chunk(Chunk::new(center));
        runtime.restore_world(world, center).unwrap();

        let report = runtime.tick(center);
        assert!(report.lighting_processed_units <= LIGHTING_WORK_BUDGET_PER_TICK);
        assert!(report.lighting_processed_units > 0);
        assert!(report.lighting_in_progress);
        assert_eq!(report.pending_lighting_chunks, 1);
    }

    #[test]
    fn lighting_queue_tracks_every_restored_chunk_for_the_integrated_executor() {
        let mut runtime = TerrainRuntime::new(91, compact_config(), 4);
        let center = ChunkPosition::default();
        let mut world = World::new();
        world.insert_chunk(Chunk::new(center));
        world.insert_chunk(Chunk::new(ChunkPosition { x: 1, z: 0 }));
        world.insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 1 }));
        runtime.restore_world(world, center).unwrap();

        assert_eq!(runtime.pending_lighting_chunks(), 3);
        let report = runtime.tick(center);
        assert!(report.lighting_processed_units <= LIGHTING_WORK_BUDGET_PER_TICK);
        assert!(report.lighting_processed_units > 0);
        assert!(runtime.pending_lighting_chunks() > 0);
    }

    #[test]
    fn successful_block_edit_schedules_lighting_and_resident_rebuild_preserves_queue() {
        let mut runtime = TerrainRuntime::new(92, compact_config(), 4);
        let center = ChunkPosition::default();
        tick_until_chunk_loaded(&mut runtime, center, center);

        let edit = runtime.set_block(1, 200, 1, Block::STONE).unwrap();
        assert!(matches!(
            edit.outcome,
            rustoria_world::BlockEditOutcome::Changed { .. }
        ));
        assert!(runtime.pending_lighting_chunks() > 0);

        runtime.rebuild_lighting().unwrap();
        // Full rebuild covers loaded chunks but must not discard queued work
        // for positions that may have been evicted before the rebuild.
        assert!(runtime.pending_lighting_chunks() > 0);
    }

    fn tick_until_loaded_chunks(
        runtime: &mut TerrainRuntime,
        center: ChunkPosition,
        target: usize,
    ) {
        for _ in 0..10_000 {
            if runtime.world().chunk_count() >= target {
                return;
            }
            runtime.tick(center);
            std::thread::yield_now();
        }
        assert!(
            runtime.world().chunk_count() >= target,
            "background generation did not produce enough chunks"
        );
    }

    fn tick_until_chunk_loaded(
        runtime: &mut TerrainRuntime,
        center: ChunkPosition,
        target: ChunkPosition,
    ) {
        for _ in 0..10_000 {
            if runtime.world().get_chunk(target).is_some() {
                return;
            }
            runtime.tick(center);
            std::thread::yield_now();
        }
        assert!(
            runtime.world().get_chunk(target).is_some(),
            "target chunk was not generated"
        );
    }

    fn tick_until_mesh_count(runtime: &mut TerrainRuntime, center: ChunkPosition, target: usize) {
        for _ in 0..10_000 {
            if runtime.mesh_count() >= target {
                return;
            }
            runtime.tick(center);
            std::thread::yield_now();
        }
        assert!(
            runtime.mesh_count() >= target,
            "background mesh result did not arrive"
        );
    }

    #[test]
    fn packed_mesh_upload_rejects_payloads_over_the_shared_limit() {
        let mut runtime = TerrainRuntime::new(41, compact_config(), 1);
        let position = ChunkPosition::default();
        let vertex_count =
            MAX_PACKED_MESH_BYTES_PER_CHUNK / rustoria_renderer::PACKED_VERTEX_STRIDE + 1;
        let vertex = rustoria_renderer::PackedMeshVertex {
            position: [0, 0, 0],
            color: [255, 255, 255],
            atlas_tile_index: rustoria_renderer::NO_ATLAS_TILE,
        };
        runtime.meshes.insert(
            position,
            ChunkMesh {
                vertices: vec![vertex; vertex_count],
                indices: (0..vertex_count as u32).collect(),
            },
        );

        let mut output = Vec::with_capacity(64);
        output.extend_from_slice(&[1, 2, 3]);
        assert!(!runtime.copy_mesh_vertices_packed(position, &mut output));
        assert!(output.is_empty());
    }

    #[test]
    fn packed_mesh_upload_writes_directly_into_caller_slice_in_index_order() {
        let mut runtime = TerrainRuntime::new(41, compact_config(), 1);
        let position = ChunkPosition::default();
        runtime.meshes.insert(
            position,
            ChunkMesh {
                vertices: vec![
                    rustoria_renderer::PackedMeshVertex {
                        position: [1, 2, 3],
                        color: [4, 5, 6],
                        atlas_tile_index: 7,
                    },
                    rustoria_renderer::PackedMeshVertex {
                        position: [7, 8, 9],
                        color: [10, 11, 12],
                        atlas_tile_index: 8,
                    },
                    rustoria_renderer::PackedMeshVertex {
                        position: [13, 14, 15],
                        color: [16, 17, 18],
                        atlas_tile_index: 9,
                    },
                ],
                indices: vec![2, 0, 1],
            },
        );

        let mut output = [0xAA; 36];
        assert_eq!(
            runtime.copy_mesh_vertices_packed_into(position, &mut output),
            Some(30)
        );
        assert_eq!(
            &output[..30],
            &[
                13, 0, 14, 0, 15, 0, 16, 17, 18, 9, 1, 0, 2, 0, 3, 0, 4, 5, 6, 7, 7, 0, 8, 0, 9, 0,
                10, 11, 12, 8
            ]
        );
        assert_eq!(&output[30..], &[0xAA; 6]);
    }

    #[test]
    fn packed_mesh_upload_rejects_too_small_direct_output_slice() {
        let mut runtime = TerrainRuntime::new(41, compact_config(), 1);
        let position = ChunkPosition::default();
        runtime.meshes.insert(
            position,
            ChunkMesh {
                vertices: vec![
                    rustoria_renderer::PackedMeshVertex {
                        position: [1, 2, 3],
                        color: [4, 5, 6],
                        atlas_tile_index: rustoria_renderer::NO_ATLAS_TILE,
                    };
                    3
                ],
                indices: vec![0, 1, 2],
            },
        );
        let mut output = [0u8; 29];
        assert_eq!(
            runtime.copy_mesh_vertices_packed_into(position, &mut output),
            None
        );
    }

    #[test]
    fn packed_mesh_upload_clears_reusable_buffer_when_mesh_is_missing() {
        let runtime = TerrainRuntime::new(41, compact_config(), 1);
        let mut output = Vec::with_capacity(128);
        output.extend_from_slice(&[1, 2, 3]);
        assert!(!runtime.copy_mesh_vertices_packed(ChunkPosition::default(), &mut output));
        assert!(output.is_empty());
        assert!(output.capacity() >= 128);
    }

    #[test]
    fn mesh_positions_are_sorted_for_stable_upload_order() {
        let mut runtime = TerrainRuntime::new(41, compact_config(), 1);
        let a = ChunkPosition { x: 2, z: -1 };
        let b = ChunkPosition { x: -1, z: 4 };
        runtime.meshes.insert(a, ChunkMesh::default());
        runtime.meshes.insert(b, ChunkMesh::default());
        let mut positions = Vec::with_capacity(8);
        runtime.mesh_positions_into(&mut positions);
        assert_eq!(positions, vec![b, a]);
    }

    #[test]
    fn mesh_epoch_rejects_a_result_from_before_chunk_reinsertion() {
        let mut runtime = TerrainRuntime::new(41, compact_config(), 1);
        let position = ChunkPosition::default();
        let submitted_epoch = runtime.bump_mesh_epoch(position);
        runtime
            .mesh_jobs_in_flight
            .insert(position, submitted_epoch);

        // Model unload/reinsert: content revisions may restart at the same
        // number, but topology invalidation must still advance the epoch.
        runtime.bump_mesh_epoch(position);
        let completed_epoch = runtime.mesh_jobs_in_flight.remove(&position).unwrap();
        assert_ne!(
            completed_epoch,
            runtime.mesh_epochs.get(&position).copied().unwrap()
        );
    }

    #[test]
    fn tick_schedules_bounded_generation_and_mesh_work_asynchronously() {
        let mut runtime = TerrainRuntime::new(42, compact_config(), 1);
        let center = ChunkPosition::default();

        let first = runtime.tick(center);
        assert!(first.generated_chunks <= 2);
        assert!(first.generation_jobs_submitted <= 2);
        assert!(first.mesh_jobs_submitted <= 1);
        tick_until_loaded_chunks(&mut runtime, center, 4);
        tick_until_mesh_count(&mut runtime, center, 2);
        assert_eq!(runtime.mesh_count(), 2);
    }

    #[test]
    fn cancelled_generation_result_is_discarded_and_releases_worker_slot() {
        let mut runtime = TerrainRuntime::new(43, compact_config(), 0);
        let original_center = ChunkPosition::default();
        runtime.streaming.refresh(original_center);
        let job = runtime.streaming.take_generation_jobs(1).remove(0);
        let obsolete_position = job.request.position;

        runtime.streaming.refresh(ChunkPosition { x: 100, z: 100 });
        assert_eq!(
            runtime.streaming.lifecycle(obsolete_position),
            Some(ChunkLifecycle::CancelPending)
        );

        // Model a worker returning a valid chunk after cancellation was requested.
        let chunk = TerrainGenerator::new(43)
            .generate_chunk(obsolete_position)
            .unwrap();
        assert!(!runtime.streaming.complete_generation(&job));
        assert!(runtime.streaming.finish_cancelled_job(&job));
        assert!(runtime.world().get_chunk(obsolete_position).is_none());
        assert_eq!(runtime.streaming.generating_count(), 0);
        drop(chunk);
    }

    #[test]
    fn center_movement_reprioritizes_generation_toward_new_location() {
        let mut runtime = TerrainRuntime::new(42, compact_config(), 0);
        let first_center = ChunkPosition { x: 0, z: 0 };
        let next_center = ChunkPosition { x: 30, z: -12 };

        runtime.tick(first_center);
        let moved = runtime.tick(next_center);

        assert!(moved.requested_chunks > 0);
        tick_until_chunk_loaded(&mut runtime, next_center, next_center);
    }

    #[test]
    fn mesh_build_inputs_produce_same_mesh_for_identical_seeded_world_chunks() {
        let mut first = TerrainRuntime::new(123, compact_config(), 8);
        let mut second = TerrainRuntime::new(123, compact_config(), 8);
        let position = ChunkPosition::default();
        let neighbors = [
            position,
            ChunkPosition { x: -1, z: 0 },
            ChunkPosition { x: 1, z: 0 },
            ChunkPosition { x: 0, z: -1 },
            ChunkPosition { x: 0, z: 1 },
        ];
        let generator = TerrainGenerator::new(123);
        for neighbor in neighbors {
            let chunk = generator.generate_chunk(neighbor).unwrap();
            first.session_mut().insert_chunk(chunk.clone()).unwrap();
            second.session_mut().insert_chunk(chunk).unwrap();
        }

        let first_mesh = MeshBuildInput::capture(first.world(), position)
            .unwrap()
            .build()
            .into_mesh();
        let second_mesh = MeshBuildInput::capture(second.world(), position)
            .unwrap()
            .build()
            .into_mesh();
        assert_eq!(first_mesh, second_mesh);
    }

    #[test]
    fn performance_settings_change_real_streaming_mesh_and_particle_limits() {
        let mut runtime = TerrainRuntime::new(7, compact_config(), 0);
        let applied = runtime.apply_performance_settings(PerformanceSettings {
            render_distance_chunks: 99,
            generation_budget_per_tick: 99,
            mesh_budget_per_tick: 99,
            memory_budget_bytes: 1,
            particles: ParticleSettings {
                max_particles: 12,
                spawn_budget_per_tick: 3,
                ..ParticleSettings::default()
            },
        });
        assert_eq!(applied.render_distance_chunks, 16);
        assert_eq!(applied.generation_budget_per_tick, 4);
        assert_eq!(applied.mesh_budget_per_tick, 8);
        assert_eq!(applied.memory_budget_bytes, 64 * 1024);
        assert_eq!(runtime.particles().capacity(), 12);
        let report = runtime.tick(ChunkPosition::default());
        assert!(report.generated_chunks <= 4);
        assert!(report.meshes_built <= 8);
    }

    #[test]
    fn particle_simulation_is_available_through_engine_runtime() {
        let mut runtime = TerrainRuntime::new(1, compact_config(), 1);
        let particle = Particle {
            position: [0.0, 1.0, 0.0],
            velocity: [0.0, 1.0, 0.0],
            age_seconds: 0.0,
            lifetime_seconds: 1.0,
            size: 0.1,
        };
        assert!(runtime.spawn_particle(particle));
        let report = runtime.tick_particles(0.016);
        assert_eq!(report.updated, 1);
        assert_eq!(runtime.particles().len(), 1);
    }

    #[test]
    fn block_edits_mark_chunks_dirty_and_require_save_acknowledgement() {
        let mut runtime = TerrainRuntime::new(13, compact_config(), 8);
        for _ in 0..8 {
            runtime.tick(ChunkPosition::default());
        }
        let center = ChunkPosition::default();
        tick_until_loaded_chunks(&mut runtime, center, 8);
        assert!(runtime.world().get_chunk(center).is_some());
        let edit = runtime.set_block(1, 200, 1, Block::STONE).unwrap();
        assert!(matches!(
            edit.outcome,
            rustoria_world::BlockEditOutcome::Changed { .. }
        ));
        assert_eq!(
            runtime.streaming_lifecycle(center),
            Some(ChunkLifecycle::Dirty)
        );
        assert_eq!(runtime.world().chunk_is_dirty(center), Some(true));
        let revision = runtime.world().get_chunk(center).unwrap().revision();
        assert!(runtime.mark_chunk_saved(center, revision));
        assert_eq!(
            runtime.streaming_lifecycle(center),
            Some(ChunkLifecycle::Resident)
        );
        assert_eq!(runtime.world().chunk_is_dirty(center), Some(false));
    }

    #[test]
    fn older_save_acknowledgement_does_not_clear_newer_edits() {
        let mut runtime = TerrainRuntime::new(14, compact_config(), 8);
        for _ in 0..8 {
            runtime.tick(ChunkPosition::default());
        }
        let center = ChunkPosition::default();
        tick_until_chunk_loaded(&mut runtime, center, center);
        runtime.set_block(1, 2, 1, Block::STONE).unwrap();
        let first_revision = runtime.world().get_chunk(center).unwrap().revision();
        runtime.set_block(2, 2, 1, Block::DIRT).unwrap();
        assert!(runtime.mark_chunk_saved(center, first_revision));
        assert_eq!(
            runtime.streaming_lifecycle(center),
            Some(ChunkLifecycle::Dirty)
        );
        assert_eq!(runtime.world().chunk_is_dirty(center), Some(true));
    }

    #[test]
    fn editing_missing_chunk_returns_error_without_mutating_world() {
        let mut runtime = TerrainRuntime::new(15, compact_config(), 8);
        assert!(runtime.set_block(0, 1, 0, Block::STONE).is_err());
        assert_eq!(runtime.world().chunk_count(), 0);
    }

    #[test]
    fn memory_pressure_never_evicts_a_dirty_chunk_outside_view_radius() {
        let mut runtime = TerrainRuntime::new(16, compact_config(), 8);
        let remote_center = ChunkPosition { x: 6, z: 0 };
        runtime.tick(remote_center);
        tick_until_chunk_loaded(&mut runtime, remote_center, remote_center);

        let world_x = remote_center.x * 16 + 1;
        runtime.set_block(world_x, 200, 1, Block::STONE).unwrap();
        runtime.apply_performance_settings(PerformanceSettings {
            memory_budget_bytes: 64 * 1024,
            ..PerformanceSettings::default()
        });

        for _ in 0..4 {
            runtime.tick(ChunkPosition::default());
        }

        assert!(runtime.world().get_chunk(remote_center).is_some());
        assert_eq!(runtime.world().chunk_is_dirty(remote_center), Some(true));
        assert_eq!(
            runtime.streaming_lifecycle(remote_center),
            Some(ChunkLifecycle::Dirty)
        );
    }

    #[derive(Default)]
    struct TestStorage {
        files: std::collections::HashMap<WorldFile, Vec<u8>>,
        fail_writes: bool,
    }

    impl WorldStorage for TestStorage {
        type Error = &'static str;

        fn read(&mut self, file: WorldFile) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(self.files.get(&file).cloned())
        }

        fn write_atomic(&mut self, file: WorldFile, bytes: &[u8]) -> Result<(), Self::Error> {
            if self.fail_writes {
                return Err("write failed");
            }
            self.files.insert(file, bytes.to_vec());
            Ok(())
        }

        fn list_chunks(&mut self) -> Result<Vec<ChunkPosition>, Self::Error> {
            Ok(self
                .files
                .keys()
                .filter_map(|file| match file {
                    WorldFile::Chunk(position) => Some(*position),
                    WorldFile::Metadata => None,
                })
                .collect())
        }
    }

    #[test]
    fn runtime_save_acknowledges_only_chunks_written_successfully() {
        let mut runtime = TerrainRuntime::new(21, compact_config(), 8);
        for _ in 0..8 {
            runtime.tick(ChunkPosition::default());
        }
        let center = ChunkPosition::default();
        tick_until_loaded_chunks(&mut runtime, center, 8);
        runtime.set_block(1, 200, 1, Block::STONE).unwrap();
        assert_eq!(
            runtime.streaming_lifecycle(center),
            Some(ChunkLifecycle::Dirty)
        );

        // Newly generated terrain chunks are dirty too: they have never
        // been persisted, so a full save must write every dirty chunk.
        let dirty_before_save = runtime.world().dirty_chunk_count();
        assert!(dirty_before_save > 1);

        let mut storage = TestStorage::default();
        assert_eq!(
            runtime.save_dirty_chunks(&mut storage),
            Ok(dirty_before_save)
        );
        assert_eq!(runtime.world().dirty_chunk_count(), 0);
        assert_eq!(runtime.world().chunk_is_dirty(center), Some(false));
        assert!(matches!(
            runtime.streaming_lifecycle(center),
            Some(ChunkLifecycle::Ready | ChunkLifecycle::Resident)
        ));
        assert_eq!(storage.files.len(), dirty_before_save);
        assert!(storage.files.contains_key(&WorldFile::Chunk(center)));
    }

    #[test]
    fn failed_runtime_save_keeps_chunk_dirty_and_protected() {
        let mut runtime = TerrainRuntime::new(22, compact_config(), 8);
        for _ in 0..8 {
            runtime.tick(ChunkPosition::default());
        }
        let center = ChunkPosition::default();
        tick_until_chunk_loaded(&mut runtime, center, center);
        runtime.set_block(1, 200, 1, Block::STONE).unwrap();

        let mut storage = TestStorage {
            fail_writes: true,
            ..TestStorage::default()
        };
        assert!(runtime.save_dirty_chunks(&mut storage).is_err());
        assert_eq!(runtime.world().chunk_is_dirty(center), Some(true));
        assert_eq!(
            runtime.streaming_lifecycle(center),
            Some(ChunkLifecycle::Dirty)
        );
    }

    #[test]
    fn memory_stats_account_for_chunk_mesh_and_particle_payloads() {
        let mut runtime = TerrainRuntime::new(11, compact_config(), 8);
        let particle = Particle {
            position: [0.0, 0.0, 0.0],
            velocity: [0.0, 0.0, 0.0],
            age_seconds: 0.0,
            lifetime_seconds: 2.0,
            size: 0.2,
        };
        runtime.spawn_particle(particle);
        runtime.tick(ChunkPosition::default());
        tick_until_mesh_count(&mut runtime, ChunkPosition::default(), 1);
        let stats = runtime.memory_stats();
        assert!(stats.chunk_payload_bytes > 0);
        assert!(stats.mesh_payload_bytes > 0);
        assert!(stats.particle_payload_bytes > 0);
        assert_eq!(
            stats.total_payload_bytes,
            stats.chunk_payload_bytes
                + stats.mesh_payload_bytes
                + stats.particle_payload_bytes
                + stats.worker_payload_bytes
        );
    }

    #[test]
    fn memory_stats_include_packed_sky_and_block_light_channels() {
        let mut runtime = TerrainRuntime::new(11, compact_config(), 0);
        runtime
            .session_mut()
            .insert_chunk(rustoria_world::Chunk::new(ChunkPosition::default()))
            .unwrap();

        let stats = runtime.memory_stats();
        assert_eq!(stats.chunk_payload_bytes, 192 * 1024);
        assert_eq!(stats.loaded_chunks, 1);
    }

    #[test]
    fn generation_dispatch_respects_remaining_chunk_memory_budget() {
        let mut runtime = TerrainRuntime::new(7, compact_config(), 1);
        let baseline_payload_bytes = runtime.memory_stats().total_payload_bytes;
        runtime.memory_budget_bytes =
            baseline_payload_bytes.saturating_add(ESTIMATED_CHUNK_PAYLOAD_BYTES);
        let report = runtime.tick(ChunkPosition::default());

        assert_eq!(report.generation_jobs_submitted, 1);
        assert_eq!(runtime.available_generation_memory_slots(), 0);
    }

    #[test]
    fn mesh_job_reservation_is_checked_before_snapshot_allocation() {
        let mut runtime = TerrainRuntime::new(7, compact_config(), 1);
        runtime.memory_budget_bytes = 64 * 1024;
        assert!(!runtime.can_submit_mesh_job());

        runtime.memory_budget_bytes = 16 * 1024 * 1024;
        assert!(runtime.can_submit_mesh_job());
    }

    #[test]
    fn memory_stats_include_conservative_in_flight_mesh_result_allowance() {
        let mut runtime = TerrainRuntime::new(23, compact_config(), 8);
        let baseline = runtime.memory_stats().worker_payload_bytes;
        runtime
            .mesh_jobs_in_flight
            .insert(ChunkPosition::default(), 1);
        let with_mesh_job = runtime.memory_stats().worker_payload_bytes;

        assert!(
            with_mesh_job >= baseline + 8 * 1024 * 1024,
            "one active mesh job must reserve its result allowance"
        );

        for index in 1..6 {
            runtime
                .mesh_jobs_in_flight
                .insert(ChunkPosition { x: index, z: 0 }, 1);
        }
        let with_queued_jobs = runtime.memory_stats().worker_payload_bytes;
        let expected_result_reserve = MOBILE_MESH_WORKERS * 2 * 8 * 1024 * 1024;
        assert!(
            with_queued_jobs >= baseline + expected_result_reserve,
            "result allowance must cover every active worker"
        );
        assert!(
            with_queued_jobs < baseline + 6 * 8 * 1024 * 1024,
            "queued jobs must not be charged as active mesh results"
        );
    }

    #[test]
    fn mesh_queue_overflow_rescans_loaded_chunks_in_bounded_batches() {
        let mut runtime = TerrainRuntime::new(31, compact_config(), 8);
        runtime.mesh_queue = MeshBuildQueue::new(2);
        let expected: Vec<_> = (0..3).map(|x| ChunkPosition { x, z: 0 }).collect();
        runtime.streaming.set_view_distance(4);
        runtime.streaming.refresh(ChunkPosition::default());
        loop {
            let tracked_jobs = runtime.streaming.take_generation_jobs(64);
            if tracked_jobs.is_empty() {
                break;
            }
            for job in tracked_jobs {
                let position = job.request.position;
                assert!(runtime.streaming.complete_generation(&job));
                assert!(runtime.streaming.mark_resident(position));
            }
        }
        for position in expected.iter().copied() {
            runtime
                .session_mut()
                .insert_chunk(rustoria_world::Chunk::new(position))
                .unwrap();
        }

        assert!(runtime.mesh_queue.enqueue(ChunkPosition { x: 90, z: 0 }));
        assert!(runtime.mesh_queue.enqueue(ChunkPosition { x: 91, z: 0 }));
        assert!(!runtime.mesh_queue.enqueue(ChunkPosition { x: 92, z: 0 }));
        runtime.start_full_mesh_rescan_if_needed();

        let mut seen = Vec::new();
        while !runtime.full_mesh_rescan_positions.is_empty() || !runtime.mesh_queue.is_empty() {
            runtime.fill_mesh_queue_from_full_rescan();
            seen.extend(runtime.mesh_queue.take_budget(2));
        }
        seen.sort_unstable_by_key(|position| (position.x, position.z));
        assert_eq!(seen, expected);
    }

    #[test]
    fn memory_pressure_evicts_farthest_clean_chunks_but_keeps_center() {
        let mut config = compact_config();
        config.view_distance_chunks = 4;
        let mut runtime = TerrainRuntime::new(12, config, 8);
        for _ in 0..12 {
            runtime.tick(ChunkPosition::default());
        }
        // Load and save a stable set before applying pressure, so the runtime
        // has clean candidates outside the minimum view radius to evict.
        tick_until_loaded_chunks(&mut runtime, ChunkPosition::default(), 20);
        let mut storage = TestStorage::default();
        runtime.save_dirty_chunks(&mut storage).unwrap();
        runtime.apply_performance_settings(PerformanceSettings {
            memory_budget_bytes: 4 * 1024 * 1024,
            ..PerformanceSettings::default()
        });
        let report = runtime.tick(ChunkPosition::default());
        assert!(runtime
            .world()
            .get_chunk(ChunkPosition::default())
            .is_some());
        assert!(report.evicted_chunks > 0 || !report.memory_budget_exceeded);
    }

    #[test]
    fn view_distance_setting_changes_future_loaded_work() {
        let mut runtime = TerrainRuntime::new(7, compact_config(), 0);
        runtime.set_generation_budget(1);
        runtime.tick(ChunkPosition::default());
        assert_eq!(runtime.set_view_distance(4), 4);
        let report = runtime.tick(ChunkPosition::default());
        assert!(report.requested_chunks > 0);
    }
    #[test]
    fn clean_chunks_outside_stream_window_are_evicted_without_memory_pressure() {
        let mut runtime = TerrainRuntime::new(31, compact_config(), 8);
        for _ in 0..8 {
            runtime.tick(ChunkPosition::default());
        }
        let old_center = ChunkPosition::default();
        tick_until_chunk_loaded(&mut runtime, old_center, old_center);
        runtime.set_block(1, 200, 1, Block::STONE).unwrap();
        let mut storage = TestStorage::default();
        runtime.save_dirty_chunks(&mut storage).unwrap();

        let moved_center = ChunkPosition { x: 40, z: -20 };
        runtime.tick(moved_center);
        tick_until_chunk_loaded(&mut runtime, moved_center, moved_center);

        // Only transient mesh/streaming state is evicted; the authoritative
        // chunk and its saved edit remain in the session.
        assert!(runtime.world().get_chunk(old_center).is_some());
        assert!(runtime.mesh(old_center).is_none());
        assert!(runtime.world().get_chunk(moved_center).is_some());
        assert_eq!(runtime.streaming_lifecycle(old_center), None);

        // Returning to the old area reuses its existing chunk and rebuilds
        // its mesh without generating over the saved edit.
        for _ in 0..10_000 {
            runtime.tick(old_center);
            if runtime.mesh(old_center).is_some() {
                break;
            }
            std::thread::yield_now();
        }
        assert!(runtime.mesh(old_center).is_some());
        assert_eq!(runtime.world().get_block(1, 200, 1), Some(Block::STONE));
    }

    #[test]
    fn runtime_reuses_existing_session_chunks_instead_of_regenerating_them() {
        let position = ChunkPosition::default();
        let mut session = WorldSession::create(WorldMetadata::default_for_seed(77));
        session
            .insert_chunk(rustoria_world::Chunk::new(position))
            .unwrap();
        session.edit_block(1, 63, 1, Block::STONE).unwrap();
        let mut runtime = TerrainRuntime::from_session(session, compact_config(), 8);
        let first_tick = runtime.tick(position);
        assert!(first_tick.lighting_processed_units > 0);

        // Mesh construction runs on a bounded background worker. A fixed
        // number of yield-only iterations depends on runner scheduling and can
        // expire before the worker is scheduled on a busy CI host.
        let mesh_deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while runtime.mesh(position).is_none() && std::time::Instant::now() < mesh_deadline {
            runtime.tick(position);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }

        assert!(
            runtime.mesh(position).is_some(),
            "the existing session chunk should produce a mesh before the bounded deadline"
        );
        assert_eq!(runtime.world().get_block(1, 63, 1), Some(Block::STONE));
        assert_eq!(
            runtime.world().get_chunk(position).unwrap().revision(),
            1,
            "the existing edited chunk must not be replaced by a generated chunk"
        );
    }

    #[test]
    fn explicit_lighting_rebuild_marks_chunks_dirty_and_queues_bounded_remeshing() {
        let mut runtime = TerrainRuntime::new(123, compact_config(), 8);
        let center = ChunkPosition::default();
        for _ in 0..8 {
            runtime.tick(center);
        }
        tick_until_chunk_loaded(&mut runtime, center, center);
        tick_until_mesh_count(&mut runtime, center, 1);

        // The automatic incremental solver may finish after the first mesh
        // appears and correctly mark that mesh stale. Wait for the remesh to
        // settle before exercising the explicit maintenance API.
        let lifecycle_deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !matches!(
            runtime.streaming_lifecycle(center),
            Some(ChunkLifecycle::Ready | ChunkLifecycle::Resident)
        ) && std::time::Instant::now() < lifecycle_deadline
        {
            runtime.tick(center);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(matches!(
            runtime.streaming_lifecycle(center),
            Some(ChunkLifecycle::Ready | ChunkLifecycle::Resident)
        ));

        // Make lighting dirty after the automatic pass so this test verifies
        // that the explicit rebuild still publishes a new authoritative result.
        let current = runtime.world().get_block(1, 200, 1).unwrap();
        let edited = if current == Block::AIR {
            Block::STONE
        } else {
            Block::AIR
        };
        runtime.set_block(1, 200, 1, edited).unwrap();
        let before_revision = runtime.world().get_chunk(center).unwrap().revision();
        let report = runtime.rebuild_lighting().unwrap();
        assert!(report.changed_chunks > 0);
        assert!(runtime.world().get_chunk(center).unwrap().revision() > before_revision);
        assert_eq!(runtime.world().chunk_is_dirty(center), Some(true));
        assert_eq!(
            runtime.streaming_lifecycle(center),
            Some(ChunkLifecycle::Dirty)
        );
        assert!(!runtime.mesh_queue.is_empty());

        // Once the light data is stable, rebuilding again is a no-op and does
        // not manufacture another dirty revision or mesh invalidation.
        let _ = runtime.mesh_queue.take_budget(usize::MAX);
        let stable_revision = runtime.world().get_chunk(center).unwrap().revision();
        let second = runtime.rebuild_lighting().unwrap();
        assert_eq!(second.changed_chunks, 0);
        assert_eq!(
            runtime.world().get_chunk(center).unwrap().revision(),
            stable_revision
        );
        assert!(runtime.mesh_queue.is_empty());
    }

    #[test]
    fn out_of_range_dirty_chunks_remain_resident_until_saved() {
        let mut runtime = TerrainRuntime::new(32, compact_config(), 8);
        for _ in 0..8 {
            runtime.tick(ChunkPosition::default());
        }
        let old_center = ChunkPosition::default();
        tick_until_chunk_loaded(&mut runtime, old_center, old_center);
        runtime.set_block(1, 200, 1, Block::STONE).unwrap();

        let moved_center = ChunkPosition { x: 40, z: -20 };
        for _ in 0..3 {
            runtime.tick(moved_center);
        }

        assert!(runtime.world().get_chunk(old_center).is_some());
        assert_eq!(runtime.world().chunk_is_dirty(old_center), Some(true));
        assert_eq!(
            runtime.streaming_lifecycle(old_center),
            Some(ChunkLifecycle::Dirty)
        );
    }
}
