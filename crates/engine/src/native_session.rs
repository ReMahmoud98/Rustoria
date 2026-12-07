//! Owner-thread terrain session facade for the future Android/JNI game loop.
//!
//! This type deliberately keeps the mutable world and TerrainRuntime inside
//! Rust. Android should pass camera/player chunk coordinates and consume
//! bounded packed-mesh uploads; it must not mirror world or meshing state.

use std::collections::{HashMap, VecDeque};

use rustoria_content_registry::{BaseGameContent, BlockRegistry};
use rustoria_gameplay::session::{AtomicSaveBuildError, CommittedSessionLoadError, GameSession};
use rustoria_gameplay::{GameFrameInput, GameFrameReport, GameplayController, Vec3};
use rustoria_world::{
    commit_next_snapshot, commit_snapshot, Block, BlockEditResult, ChunkPosition,
    GenerationWorldStorage, SnapshotCommitError, StreamingConfig, TerrainConfigError,
    WorldManifest, WorldMetadata, WorldSnapshot,
};

use crate::{
    FrameBudgetController, FrameMetrics, FrameTimeWindow, FrameWorkBudget, PerformanceSettings,
    TerrainEditError, TerrainMemoryStats, TerrainRestoreError, TerrainRuntime, TerrainTickReport,
    MAX_PACKED_MESH_BYTES_PER_CHUNK,
};

/// Native preview GPU budget, kept in sync with the Android GLES renderer.
pub const MAX_GPU_MESH_BYTES: usize = 24 * 1024 * 1024;
/// Keep one maximum-sized replacement slot free under the fixed GPU budget.
pub const MAX_GPU_RESIDENT_CHUNKS: usize = MAX_GPU_MESH_BYTES / MAX_PACKED_MESH_BYTES_PER_CHUNK - 1;
const MAX_PENDING_GPU_REMOVALS: usize = MAX_GPU_RESIDENT_CHUNKS;

const _: () =
    assert!((MAX_GPU_RESIDENT_CHUNKS + 1) * MAX_PACKED_MESH_BYTES_PER_CHUNK <= MAX_GPU_MESH_BYTES);

/// One native world session. All methods require exclusive mutable access,
/// which makes the owning-thread rule explicit and avoids cross-thread world
/// mutation from Java or GLES callbacks.
#[derive(Debug, PartialEq)]
pub enum NativeGameplaySaveError<E> {
    Build(AtomicSaveBuildError),
    Commit(SnapshotCommitError<E>),
}

#[derive(Debug, PartialEq)]
pub enum NativeGameplayLoadError<E> {
    Load(CommittedSessionLoadError<E>),
    TerrainConfig(TerrainConfigError),
    Runtime(TerrainRestoreError),
    MissingEmbeddedWorld,
}

pub struct NativeTerrainSession {
    runtime: TerrainRuntime,
    mesh_positions: Vec<ChunkPosition>,
    upload_cursor: usize,
    uploaded_mesh_revisions: HashMap<ChunkPosition, u64>,
    pending_mesh_uploads: HashMap<ChunkPosition, u64>,
    pending_gpu_removals: VecDeque<ChunkPosition>,
    frame_budget: FrameBudgetController,
    frame_metrics: FrameTimeWindow,
    gameplay: GameplayController,
    metadata: WorldMetadata,
    content: BaseGameContent,
}

impl NativeTerrainSession {
    /// Creates a bounded session using the engine's conservative mobile defaults.
    pub fn new(seed: u64) -> Self {
        let settings = PerformanceSettings::default();
        let config = StreamingConfig {
            view_distance_chunks: settings.render_distance_chunks,
            preload_margin_chunks: 1,
            max_loaded_chunks: 96,
            max_generation_jobs: settings.generation_budget_per_tick,
        };
        let mut runtime = TerrainRuntime::new(seed, config, settings.mesh_budget_per_tick);
        runtime.apply_performance_settings(settings);
        Self::from_parts(
            WorldMetadata::default_for_seed(seed),
            runtime,
            GameplayController::new(GameSession::new_without_world(Vec3::new(8.5, 40.0, 8.5))),
            config.max_loaded_chunks,
        )
    }

    fn from_parts(
        metadata: WorldMetadata,
        runtime: TerrainRuntime,
        gameplay: GameplayController,
        max_loaded_chunks: usize,
    ) -> Self {
        Self {
            runtime,
            // The CPU mesh set can cover every loaded chunk, not only GPU residents.
            mesh_positions: Vec::with_capacity(max_loaded_chunks),
            upload_cursor: 0,
            uploaded_mesh_revisions: HashMap::with_capacity(MAX_GPU_RESIDENT_CHUNKS),
            pending_mesh_uploads: HashMap::with_capacity(MAX_GPU_RESIDENT_CHUNKS),
            pending_gpu_removals: VecDeque::with_capacity(MAX_PENDING_GPU_REMOVALS),
            frame_budget: FrameBudgetController::default(),
            frame_metrics: FrameTimeWindow::default(),
            gameplay,
            metadata,
            content: BaseGameContent::new(),
        }
    }

    /// Opens a committed world/player generation using stable content keys.
    /// Legacy external-content IDs are rejected unless an explicit migration mapping is supplied.
    pub fn load_committed_stable<S: GenerationWorldStorage>(
        storage: &mut S,
        registry: &BlockRegistry,
    ) -> Result<(WorldMetadata, Self), NativeGameplayLoadError<S::Error>> {
        Self::load_committed_stable_with_legacy_mapping(storage, registry, &[])
    }

    /// Loads a generation, migrates any explicitly mapped legacy external-content IDs, and
    /// transfers the restored world into the authoritative TerrainRuntime.
    pub fn load_committed_stable_with_legacy_mapping<S: GenerationWorldStorage>(
        storage: &mut S,
        registry: &BlockRegistry,
        legacy_mapping: &[(Block, rustoria_content_registry::ContentKey)],
    ) -> Result<(WorldMetadata, Self), NativeGameplayLoadError<S::Error>> {
        let (metadata, mut gameplay_session) =
            GameSession::load_committed_content_with_legacy_mapping(
                storage,
                registry,
                &BaseGameContent::new().items,
                legacy_mapping,
            )
            .map_err(NativeGameplayLoadError::Load)?;
        let world = gameplay_session
            .take_embedded_world()
            .ok_or(NativeGameplayLoadError::MissingEmbeddedWorld)?;
        let player = gameplay_session.player();
        let center = ChunkPosition::from_block(
            player.position.x.floor() as i32,
            player.position.z.floor() as i32,
        );

        let settings = PerformanceSettings::default();
        let config = StreamingConfig {
            view_distance_chunks: settings.render_distance_chunks,
            preload_margin_chunks: 1,
            max_loaded_chunks: 96,
            max_generation_jobs: settings.generation_budget_per_tick,
        };
        let mut runtime = TerrainRuntime::new_with_terrain_config_and_version(
            metadata.seed,
            metadata.terrain_config,
            metadata.terrain_algorithm_version,
            config,
            settings.mesh_budget_per_tick,
        )
        .map_err(NativeGameplayLoadError::TerrainConfig)?;
        runtime.apply_performance_settings(settings);
        runtime
            .restore_world(world, center)
            .map_err(NativeGameplayLoadError::Runtime)?;

        let session = Self::from_parts(
            metadata,
            runtime,
            GameplayController::new(gameplay_session),
            config.max_loaded_chunks,
        );
        Ok((metadata, session))
    }

    /// Advances streaming, generation, meshing and eviction by one bounded tick.
    pub fn tick(&mut self, center: ChunkPosition) -> TerrainTickReport {
        let report = self.runtime.tick(center);
        self.runtime.mesh_positions_into(&mut self.mesh_positions);
        self.mesh_positions.sort_unstable_by_key(|position| {
            let dx = u64::from(position.x.abs_diff(center.x));
            let dz = u64::from(position.z.abs_diff(center.z));
            (
                dx.saturating_mul(dx).saturating_add(dz.saturating_mul(dz)),
                position.x,
                position.z,
            )
        });
        // Keep only the nearest GPU-resident set. Other CPU meshes remain in
        // the runtime and become eligible when the camera center moves.
        self.mesh_positions.truncate(MAX_GPU_RESIDENT_CHUNKS);

        // A previously uploaded chunk can leave the visible GPU set either
        // because streaming evicted it or because the nearest-resident window
        // moved. Queue deletion before forgetting its uploaded revision.
        for &position in self.uploaded_mesh_revisions.keys() {
            if !self.mesh_positions.contains(&position)
                && !self.pending_gpu_removals.contains(&position)
                && self.pending_gpu_removals.len() < MAX_PENDING_GPU_REMOVALS
            {
                self.pending_gpu_removals.push_back(position);
            }
        }
        // If the notification queue is full, retain the residency record so
        // the next tick can enqueue its deletion after GLES drains an earlier
        // notification. Never drop a required GPU deletion event.
        let visible_positions = &self.mesh_positions;
        let pending_removals = &self.pending_gpu_removals;
        self.uploaded_mesh_revisions.retain(|position, _| {
            visible_positions.contains(position) || !pending_removals.contains(position)
        });
        self.pending_mesh_uploads.clear();
        self.upload_cursor = 0;
        report
    }

    /// Feeds the latest GL-thread frame interval into Rust's scheduler,
    /// then advances bounded terrain work and returns the mesh-upload allowance.
    /// The interval is a frame-pacing signal, not a GPU timer measurement.
    pub fn tick_with_frame_interval(
        &mut self,
        center: ChunkPosition,
        frame_interval_ns: u64,
        target_frame_ns: u64,
    ) -> usize {
        let budget: FrameWorkBudget = self.frame_budget.update(
            frame_interval_ns,
            target_frame_ns,
            self.runtime.memory_pressure(),
        );
        self.runtime.set_generation_budget(budget.generation_jobs);
        self.runtime.set_mesh_budget(budget.mesh_jobs);
        let _ = self.tick(center);
        // Apply backpressure when the GLES deletion queue is saturated. This
        // prevents new GPU residency from growing stale bookkeeping while the
        // platform thread is unable to retire old buffers.
        if self.pending_gpu_removals.len() >= MAX_PENDING_GPU_REMOVALS {
            0
        } else {
            budget.mesh_uploads
        }
    }

    /// Advances player simulation and interactions against the same streamed
    /// world that supplies terrain meshes. Call on the native session owner thread.
    pub fn gameplay_frame(&mut self, input: GameFrameInput, delta_seconds: f32) -> GameFrameReport {
        self.gameplay.frame_with_content_world(
            input,
            delta_seconds,
            &mut self.runtime,
            &self.content.blocks,
            &self.content.items,
        )
    }

    /// Returns a compact renderer snapshot: nine [item index, count] pairs,
    /// followed by the matching recipe output [item index, count].
    pub fn crafting_state(&self) -> [i32; 20] {
        let mut state = [0i32; 20];
        let session = self.gameplay.session();
        for (slot, stack) in session.crafting_grid().iter().enumerate() {
            if let Some(stack) = stack {
                if let Some(index) = self.content.items.presentation_index(&stack.item) {
                    state[slot * 2] = i32::from(index);
                    state[slot * 2 + 1] = i32::from(stack.count);
                }
            }
        }
        if let Some(recipe) = session.matching_crafting_recipe(&self.content.items) {
            if let Some(index) = self.content.items.presentation_index(&recipe.output_item) {
                state[18] = i32::from(index);
                state[19] = i32::from(recipe.output_count);
            }
        }
        state
    }

    /// Moves an inventory stack into the temporary 3x3 crafting grid.
    pub fn move_inventory_to_crafting(
        &mut self,
        inventory_slot: usize,
        grid_slot: usize,
        amount: u16,
    ) -> bool {
        self.gameplay
            .session_mut()
            .move_inventory_to_crafting(inventory_slot, grid_slot, amount, &self.content.items)
            .is_ok()
    }

    /// Returns one crafting cell to the authoritative inventory.
    pub fn return_crafting_slot(&mut self, grid_slot: usize) -> bool {
        self.gameplay
            .session_mut()
            .return_crafting_to_inventory(grid_slot, &self.content.items)
            .is_ok()
    }

    /// Returns all crafting cells transactionally.
    pub fn return_all_crafting(&mut self) -> bool {
        self.gameplay
            .session_mut()
            .return_all_crafting_to_inventory(&self.content.items)
            .is_ok()
    }

    /// Executes one matching shapeless recipe and commits its output.
    pub fn craft_one(&mut self) -> bool {
        self.gameplay
            .session_mut()
            .craft_one(&self.content.items)
            .is_ok()
    }

    pub fn move_inventory_stack(&mut self, from: usize, to: usize) -> u16 {
        self.gameplay
            .session_mut()
            .move_inventory_stack(from, to, &self.content.items)
            .unwrap_or(0)
    }

    pub fn split_inventory_stack(&mut self, from: usize, to: usize, amount: u16) -> bool {
        self.gameplay
            .session_mut()
            .split_inventory_stack(from, to, amount, &self.content.items)
            .is_ok()
    }

    pub fn swap_inventory_slots(&mut self, first: usize, second: usize) -> bool {
        self.gameplay
            .session_mut()
            .swap_inventory_slots(first, second)
            .is_ok()
    }

    /// Builds the player/world snapshot from the same streamed world used by
    /// gameplay and rendering. The caller owns the durable commit operation.
    pub fn build_gameplay_save_snapshot(
        &self,
        metadata: &WorldMetadata,
        registry: &BlockRegistry,
    ) -> Result<WorldSnapshot, AtomicSaveBuildError> {
        let metadata = match metadata.content_fingerprint {
            Some(_) => *metadata,
            None => {
                let fingerprint = self.content.fingerprint();
                metadata.with_content_fingerprint(fingerprint.version, fingerprint.hash)
            }
        };
        self.gameplay.session().build_atomic_save_snapshot_from_world_content(
            &metadata,
            self.runtime.world(),
            registry,
            &self.content.items,
        )
    }

    /// Commits one complete generation from the authoritative runtime world.
    /// Dirty chunk revisions are acknowledged only after the manifest commit succeeds.
    pub fn commit_gameplay_save_snapshot<S: GenerationWorldStorage>(
        &mut self,
        storage: &mut S,
        generation: u64,
        metadata: &WorldMetadata,
        registry: &BlockRegistry,
    ) -> Result<WorldManifest, NativeGameplaySaveError<S::Error>> {
        let snapshot = self
            .build_gameplay_save_snapshot(metadata, registry)
            .map_err(NativeGameplaySaveError::Build)?;
        let saved_revisions: Vec<_> = snapshot
            .chunks
            .iter()
            .filter_map(|(position, _)| {
                self.runtime
                    .world()
                    .get_chunk(*position)
                    .map(|chunk| (*position, chunk.revision()))
            })
            .collect();
        let manifest = commit_snapshot(storage, generation, &snapshot)
            .map_err(NativeGameplaySaveError::Commit)?;

        for (position, revision) in saved_revisions {
            if self.runtime.world().chunk_is_dirty(position) == Some(true) {
                self.runtime.mark_chunk_saved(position, revision);
            }
        }
        Ok(manifest)
    }

    /// The built-in Rust content catalogue owned by this game session.
    pub fn content(&self) -> &BaseGameContent {
        &self.content
    }

    /// Metadata pinned to the currently open world generation.
    pub fn world_metadata(&self) -> &WorldMetadata {
        &self.metadata
    }

    /// Returns None for legacy/unbound worlds, otherwise whether the saved
    /// catalogue fingerprint matches this build. A mismatch is informational:
    /// loading remains allowed so callers can present a compatibility warning.
    pub fn content_fingerprint_matches(&self) -> Option<bool> {
        self.metadata.content_fingerprint.map(|(version, hash)| {
            let current = self.content.fingerprint();
            (version, hash) == (current.version, current.hash)
        })
    }

    /// Commits the current authoritative runtime world and player state using
    /// the metadata loaded with this session.
    pub fn commit_current_world<S: GenerationWorldStorage>(
        &mut self,
        storage: &mut S,
    ) -> Result<WorldManifest, NativeGameplaySaveError<S::Error>> {
        let snapshot = self
            .build_gameplay_save_snapshot(&self.metadata, &self.content.blocks)
            .map_err(NativeGameplaySaveError::Build)?;
        let saved_revisions: Vec<_> = snapshot
            .chunks
            .iter()
            .filter_map(|(position, _)| {
                self.runtime
                    .world()
                    .get_chunk(*position)
                    .map(|chunk| (*position, chunk.revision()))
            })
            .collect();
        let manifest =
            commit_next_snapshot(storage, &snapshot).map_err(NativeGameplaySaveError::Commit)?;
        for (position, revision) in saved_revisions {
            self.runtime.mark_chunk_saved(position, revision);
        }
        Ok(manifest)
    }

    pub fn gameplay_report_state(&self) -> (u64, rustoria_gameplay::PlayerState) {
        (
            self.gameplay.session().tick_number(),
            self.gameplay.session().player(),
        )
    }

    /// Applies a block edit on the session's owner thread.
    pub fn set_block(
        &mut self,
        x: i32,
        y: usize,
        z: i32,
        block: Block,
    ) -> Result<BlockEditResult, TerrainEditError> {
        self.runtime.set_block(x, y, z, block)
    }

    /// Returns the next currently-ready chunk mesh as packed XYZ/RGB bytes.
    ///
    /// The caller supplies a reusable vector and uploads the bytes to GLES on
    /// its context thread. Only meshes whose content revision changed are
    /// returned, so unchanged GPU buffers are not recopied every frame. The
    /// returned position identifies the GPU chunk buffer to replace.
    pub fn next_mesh_upload(&mut self, output: &mut Vec<u8>) -> Option<ChunkPosition> {
        while self.upload_cursor < self.mesh_positions.len() {
            let position = self.mesh_positions[self.upload_cursor];
            self.upload_cursor += 1;
            let Some(revision) = self.runtime.mesh_revision(position) else {
                continue;
            };
            if self.uploaded_mesh_revisions.get(&position).copied() == Some(revision) {
                continue;
            }
            if self.runtime.copy_mesh_vertices_packed(position, output) {
                self.pending_mesh_uploads.insert(position, revision);
                return Some(position);
            }
        }
        output.clear();
        None
    }

    /// Writes the next ready mesh directly into caller-owned storage.
    /// The Android JNI adapter supplies its reusable direct ByteBuffer slice,
    /// avoiding a second full-size Rust staging allocation and memory copy.
    pub fn next_mesh_upload_into(&mut self, output: &mut [u8]) -> Option<(ChunkPosition, usize)> {
        while self.upload_cursor < self.mesh_positions.len() {
            let position = self.mesh_positions[self.upload_cursor];
            self.upload_cursor += 1;
            let Some(revision) = self.runtime.mesh_revision(position) else {
                continue;
            };
            if self.uploaded_mesh_revisions.get(&position).copied() == Some(revision) {
                continue;
            }
            if let Some(byte_count) = self
                .runtime
                .copy_mesh_vertices_packed_into(position, output)
            {
                self.pending_mesh_uploads.insert(position, revision);
                return Some((position, byte_count));
            }
        }
        None
    }

    /// Confirms that GLES successfully replaced the chunk's GPU buffer.
    /// Failed uploads must not be acknowledged; they are offered again on a
    /// later tick. A stale acknowledgement is rejected if the CPU mesh changed.
    pub fn acknowledge_mesh_upload(&mut self, position: ChunkPosition) -> bool {
        let Some(pending_revision) = self.pending_mesh_uploads.remove(&position) else {
            return false;
        };
        if self.runtime.mesh_revision(position) != Some(pending_revision) {
            return false;
        }
        self.uploaded_mesh_revisions
            .insert(position, pending_revision);
        true
    }

    /// Peeks at the next GPU deletion notification without consuming it.
    /// The platform adapter must acknowledge only after copying the coordinates
    /// successfully to its output buffer.
    pub fn peek_gpu_removal(&self) -> Option<ChunkPosition> {
        self.pending_gpu_removals.front().copied()
    }

    /// Consumes the front deletion notification after the platform adapter
    /// has successfully delivered it to the GLES owner thread.
    pub fn acknowledge_gpu_removal(&mut self, position: ChunkPosition) -> bool {
        if self.pending_gpu_removals.front().copied() != Some(position) {
            return false;
        }
        self.pending_gpu_removals.pop_front();
        true
    }

    /// Convenience drain for Rust-only callers that can consume infallibly.
    pub fn next_gpu_removal(&mut self) -> Option<ChunkPosition> {
        self.pending_gpu_removals.pop_front()
    }

    /// Releases renderer residency when the GLES owner evicts a buffer to
    /// satisfy its independent GPU-memory budget. The CPU mesh remains ready
    /// and will be offered for upload again on the next tick.
    pub fn release_mesh_upload(&mut self, position: ChunkPosition) -> bool {
        self.pending_mesh_uploads.remove(&position);
        self.uploaded_mesh_revisions.remove(&position).is_some()
    }

    /// Records one rendered-frame interval supplied by the GLES owner thread.
    /// Values outside the supported diagnostic range are ignored.
    pub fn record_frame_interval_ns(&mut self, frame_interval_ns: u64) -> bool {
        if !(4_000_000..=250_000_000).contains(&frame_interval_ns) {
            return false;
        }
        self.frame_metrics
            .record(frame_interval_ns as f32 / 1_000_000.0)
    }

    /// Rolling display-frame interval metrics; these are pacing estimates, not GPU timings.
    pub fn frame_metrics(&self) -> FrameMetrics {
        self.frame_metrics.metrics()
    }

    pub fn memory_stats(&self) -> TerrainMemoryStats {
        self.runtime.memory_stats()
    }

    pub fn loaded_chunk_count(&self) -> usize {
        self.runtime.world().chunk_count()
    }

    pub fn mesh_count(&self) -> usize {
        self.runtime.mesh_count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_content_registry::stable_chunk::decode_stable_chunk;

    #[derive(Default)]
    struct MemoryGenerationStorage {
        manifest: Option<Vec<u8>>,
        metadata: HashMap<u64, Vec<u8>>,
        chunks: HashMap<(u64, ChunkPosition), Vec<u8>>,
        players: HashMap<u64, Vec<u8>>,
    }

    impl GenerationWorldStorage for MemoryGenerationStorage {
        type Error = &'static str;

        fn read_committed_manifest(&mut self) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(self.manifest.clone())
        }

        fn write_generation_metadata(
            &mut self,
            generation: u64,
            bytes: &[u8],
        ) -> Result<(), Self::Error> {
            self.metadata.insert(generation, bytes.to_vec());
            Ok(())
        }

        fn read_generation_metadata(
            &mut self,
            generation: u64,
        ) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(self.metadata.get(&generation).cloned())
        }

        fn write_generation_chunk(
            &mut self,
            generation: u64,
            position: ChunkPosition,
            bytes: &[u8],
        ) -> Result<(), Self::Error> {
            self.chunks.insert((generation, position), bytes.to_vec());
            Ok(())
        }

        fn read_generation_chunk(
            &mut self,
            generation: u64,
            position: ChunkPosition,
        ) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(self.chunks.get(&(generation, position)).cloned())
        }

        fn write_generation_player(
            &mut self,
            generation: u64,
            bytes: &[u8],
        ) -> Result<(), Self::Error> {
            self.players.insert(generation, bytes.to_vec());
            Ok(())
        }

        fn read_generation_player(
            &mut self,
            generation: u64,
        ) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(self.players.get(&generation).cloned())
        }

        fn commit_manifest(&mut self, bytes: &[u8]) -> Result<(), Self::Error> {
            self.manifest = Some(bytes.to_vec());
            Ok(())
        }
    }

    #[test]
    fn native_gameplay_uses_streamed_world_for_collision_mining_and_placement() {
        let mut session = NativeTerrainSession::new(41);
        for _ in 0..10_000 {
            if session
                .runtime
                .world()
                .get_chunk(ChunkPosition::default())
                .is_some()
            {
                break;
            }
            session.tick(ChunkPosition::default());
            std::thread::yield_now();
        }
        assert!(session
            .runtime
            .world()
            .get_chunk(ChunkPosition::default())
            .is_some());

        let falling = session.gameplay_frame(GameFrameInput::default(), 1.0 / 60.0);
        assert!(falling.player.position.y < 40.0);

        session.runtime.set_block(8, 41, 10, Block::STONE).unwrap();
        let mined = session.gameplay_frame(
            GameFrameInput {
                touch: rustoria_gameplay::controls::TouchFrame {
                    mine: true,
                    ..Default::default()
                },
                ..GameFrameInput::default()
            },
            0.0,
        );
        assert_eq!(
            mined.interaction,
            Some(rustoria_gameplay::InteractionResult::Success(
                rustoria_gameplay::InteractionOutcome::Mined(Block::STONE)
            ))
        );
        assert_eq!(
            session.runtime.world().get_block(8, 41, 10),
            Some(Block::AIR)
        );
        let mined_stack = session
            .gameplay
            .session()
            .content_inventory()
            .unwrap()
            .slot(0)
            .unwrap();
        assert_eq!(mined_stack.item.as_str(), "rustoria:stone");
        assert_eq!(mined_stack.count, 1);
        assert!(session
            .gameplay
            .session()
            .inventory()
            .slot(0)
            .unwrap()
            .is_empty());

        session.runtime.set_block(8, 41, 10, Block::STONE).unwrap();
        let placed = session.gameplay_frame(
            GameFrameInput {
                touch: rustoria_gameplay::controls::TouchFrame {
                    place: true,
                    ..Default::default()
                },
                ..GameFrameInput::default()
            },
            0.0,
        );
        assert_eq!(
            placed.interaction,
            Some(rustoria_gameplay::InteractionResult::Success(
                rustoria_gameplay::InteractionOutcome::Placed([8, 41, 9])
            ))
        );
        assert_eq!(
            session.runtime.world().get_block(8, 41, 9),
            Some(Block::STONE)
        );
        assert!(session
            .gameplay
            .session()
            .content_inventory()
            .unwrap()
            .selected_stack()
            .is_none());

        let metadata = WorldMetadata::default_for_seed(41);
        let registry = BlockRegistry::new();
        let snapshot = session
            .build_gameplay_save_snapshot(&metadata, &registry)
            .unwrap();
        assert!(snapshot.player.is_some());
        let saved_chunk = snapshot
            .chunks
            .iter()
            .find(|(position, _)| *position == ChunkPosition::default())
            .map(|(_, bytes)| decode_stable_chunk(bytes, &registry).unwrap())
            .unwrap();
        assert_eq!(saved_chunk.get(8, 41, 9), Some(Block::STONE));
    }

    #[test]
    fn gameplay_generation_commit_reopens_runtime_world_and_player_state() {
        let mut session = NativeTerrainSession::new(52);
        for _ in 0..10_000 {
            if session
                .runtime
                .world()
                .get_chunk(ChunkPosition::default())
                .is_some()
            {
                break;
            }
            session.tick(ChunkPosition::default());
            std::thread::yield_now();
        }
        assert!(session
            .runtime
            .world()
            .get_chunk(ChunkPosition::default())
            .is_some());
        session.runtime.set_block(8, 41, 9, Block::STONE).unwrap();
        // Keep a non-block item in the authoritative inventory to prove that
        // native generation commits and reloads use the content-key v4 payload.
        session.gameplay_frame(GameFrameInput::default(), 0.0);
        session
            .gameplay
            .session_mut()
            .content_inventory_mut()
            .unwrap()
            .insert_registered(
                rustoria_content_registry::ContentKey::new("rustoria:stick").unwrap(),
                5,
                &session.content.items,
            )
            .unwrap();

        let metadata = WorldMetadata::default_for_seed(52);
        let registry = BlockRegistry::new();
        let mut storage = MemoryGenerationStorage::default();
        session
            .commit_gameplay_save_snapshot(&mut storage, 1, &metadata, &registry)
            .unwrap();
        let player_bytes = storage.players.get(&1).unwrap();
        assert_eq!(u16::from_le_bytes([player_bytes[4], player_bytes[5]]), 4);

        assert_eq!(
            session
                .runtime
                .world()
                .chunk_is_dirty(ChunkPosition::default()),
            Some(false)
        );
        let (loaded_metadata, restored) =
            NativeTerrainSession::load_committed_stable(&mut storage, &registry).unwrap();
        let expected_fingerprint = session.content.fingerprint();
        assert_eq!(
            loaded_metadata,
            metadata
                .with_content_fingerprint(expected_fingerprint.version, expected_fingerprint.hash,)
        );
        assert!(!restored.gameplay.session().has_embedded_world());
        assert_eq!(
            restored.gameplay.session().player().position,
            session.gameplay.session().player().position
        );
        let restored_item = restored
            .gameplay
            .session()
            .content_inventory()
            .unwrap()
            .slot(0)
            .unwrap();
        assert_eq!(restored_item.item.as_str(), "rustoria:stick");
        assert_eq!(restored_item.count, 5);
        assert_eq!(
            restored.runtime.world().get_block(8, 41, 9),
            Some(Block::STONE)
        );
        assert_eq!(
            restored
                .runtime
                .streaming_lifecycle(ChunkPosition::default()),
            Some(rustoria_world::ChunkLifecycle::Resident)
        );
    }

    #[test]
    fn native_session_advances_rust_gameplay_through_its_terrain_runtime() {
        let mut session = NativeTerrainSession::new(9);
        assert!(!session.gameplay.session().has_embedded_world());
        let report = session.gameplay_frame(GameFrameInput::default(), 1.0 / 60.0);
        assert_eq!(report.tick_number, 1);
        assert!(report.simulation_advanced);
        assert_eq!(session.gameplay_report_state().0, 1);
    }

    #[test]
    fn native_session_exposes_transactional_crafting_and_inventory_actions() {
        let mut session = NativeTerrainSession::new(29);
        session.gameplay_frame(GameFrameInput::default(), 0.0);
        session
            .gameplay
            .session_mut()
            .content_inventory_mut()
            .unwrap()
            .insert_registered(
                rustoria_content_registry::ContentKey::new("rustoria:log").unwrap(),
                1,
                &session.content.items,
            )
            .unwrap();

        assert!(session.move_inventory_to_crafting(0, 4, 1));
        let preview = session.crafting_state();
        assert_eq!(&preview[8..10], &[7, 1]);
        assert_eq!(&preview[18..20], &[8, 4]);
        assert!(session.craft_one());
        assert_eq!(session.crafting_state(), [0; 20]);
        assert!(session.gameplay.session().crafting_grid().iter().all(Option::is_none));
        let output = session
            .gameplay
            .session()
            .content_inventory()
            .unwrap()
            .slot(0)
            .unwrap();
        assert_eq!(output.item.as_str(), "rustoria:planks");
        assert_eq!(output.count, 4);

        assert_eq!(session.move_inventory_stack(0, 1), 4);
        assert!(session.split_inventory_stack(1, 2, 1));
        assert!(session.swap_inventory_slots(1, 2));
        assert_eq!(
            session.gameplay.session().content_inventory().unwrap().slot(1).unwrap().count,
            1
        );
        assert!(session.return_all_crafting());
    }

    #[test]
    fn records_valid_rendered_frame_intervals_and_ignores_invalid_ones() {
        let mut session = NativeTerrainSession::new(9);
        assert!(session.record_frame_interval_ns(16_666_667));
        assert!(session.record_frame_interval_ns(20_000_000));
        assert!(!session.record_frame_interval_ns(0));
        let metrics = session.frame_metrics();
        assert_eq!(metrics.samples, 2);
        assert!((metrics.average_frame_ms - 18.333334).abs() < 0.01);
        assert_eq!(metrics.worst_frame_ms, 20.0);
    }

    #[test]
    fn gpu_resident_limit_preserves_one_full_replacement_slot() {
        assert_eq!(MAX_GPU_RESIDENT_CHUNKS, 15);
        assert_eq!(MAX_GPU_MESH_BYTES, 24 * 1024 * 1024);
    }

    #[test]
    fn mesh_position_scratch_reserves_the_full_cpu_resident_set() {
        let session = NativeTerrainSession::new(20);
        assert!(session.mesh_positions.capacity() >= 96);
    }

    #[test]
    fn mesh_upload_set_is_bounded_to_nearest_gpu_resident_chunks() {
        let mut session = NativeTerrainSession::new(20);
        for x in -24..=24 {
            let position = ChunkPosition { x, z: 0 };
            session.runtime.meshes.insert(
                position,
                crate::renderer::ChunkMesh {
                    vertices: Vec::new(),
                    indices: Vec::new(),
                },
            );
            session.runtime.mesh_revisions.insert(position, 1);
        }

        session.tick(ChunkPosition::default());

        assert_eq!(session.mesh_positions.len(), MAX_GPU_RESIDENT_CHUNKS);
        assert!(session
            .mesh_positions
            .iter()
            .all(|position| position.x.abs() <= 7));
        assert!(session.mesh_positions.contains(&ChunkPosition::default()));
    }

    #[test]
    fn leaving_nearest_gpu_set_queues_removal_before_forgetting_residency() {
        let mut session = NativeTerrainSession::new(18);
        for x in -7..=7 {
            let position = ChunkPosition { x, z: 0 };
            session.runtime.meshes.insert(
                position,
                crate::renderer::ChunkMesh {
                    vertices: Vec::new(),
                    indices: Vec::new(),
                },
            );
            session.runtime.mesh_revisions.insert(position, 1);
        }
        let far = ChunkPosition { x: 100, z: 0 };
        session.runtime.meshes.insert(
            far,
            crate::renderer::ChunkMesh {
                vertices: Vec::new(),
                indices: Vec::new(),
            },
        );
        session.runtime.mesh_revisions.insert(far, 1);
        session.uploaded_mesh_revisions.insert(far, 1);

        session.tick(ChunkPosition::default());

        assert_eq!(session.peek_gpu_removal(), Some(far));
        assert!(!session.uploaded_mesh_revisions.contains_key(&far));
    }

    #[test]
    fn full_gpu_removal_queue_retains_residency_until_a_slot_opens() {
        let mut session = NativeTerrainSession::new(19);
        for x in -7..=7 {
            let position = ChunkPosition { x, z: 0 };
            session.runtime.meshes.insert(
                position,
                crate::renderer::ChunkMesh {
                    vertices: Vec::new(),
                    indices: Vec::new(),
                },
            );
            session.runtime.mesh_revisions.insert(position, 1);
        }
        let far = ChunkPosition { x: 100, z: 0 };
        session.runtime.meshes.insert(
            far,
            crate::renderer::ChunkMesh {
                vertices: Vec::new(),
                indices: Vec::new(),
            },
        );
        session.runtime.mesh_revisions.insert(far, 1);
        session.uploaded_mesh_revisions.insert(far, 1);
        for index in 0..MAX_PENDING_GPU_REMOVALS {
            session.pending_gpu_removals.push_back(ChunkPosition {
                x: 1_000 + index as i32,
                z: 0,
            });
        }

        session.tick(ChunkPosition::default());

        assert_eq!(session.pending_gpu_removals.len(), MAX_PENDING_GPU_REMOVALS);
        assert!(session.uploaded_mesh_revisions.contains_key(&far));
    }

    #[test]
    fn unacknowledged_mesh_upload_is_offered_again_after_next_tick() {
        let mut session = NativeTerrainSession::new(21);
        let position = ChunkPosition { x: 3, z: -2 };
        let mesh = crate::renderer::ChunkMesh {
            vertices: vec![
                crate::renderer::PackedMeshVertex {
                    position: [0, 0, 0],
                    color: [1, 2, 3],
                },
                crate::renderer::PackedMeshVertex {
                    position: [1, 0, 0],
                    color: [1, 2, 3],
                },
                crate::renderer::PackedMeshVertex {
                    position: [0, 1, 0],
                    color: [1, 2, 3],
                },
            ],
            indices: vec![0, 1, 2],
        };
        session.runtime.meshes.insert(position, mesh);
        session.runtime.mesh_revisions.insert(position, 4);
        session.mesh_positions.push(position);

        let mut output = [0u8; 18];
        assert_eq!(
            session.next_mesh_upload_into(&mut output),
            Some((position, 18))
        );
        // Simulate GLES upload failure: deliberately do not acknowledge.
        session.tick(ChunkPosition::default());
        assert_eq!(
            session.next_mesh_upload_into(&mut output),
            Some((position, 18))
        );
    }

    #[test]
    fn acknowledged_mesh_upload_is_not_repeated_without_a_revision_change() {
        let mut session = NativeTerrainSession::new(22);
        let position = ChunkPosition { x: -3, z: 2 };
        let mesh = crate::renderer::ChunkMesh {
            vertices: vec![
                crate::renderer::PackedMeshVertex {
                    position: [0, 0, 0],
                    color: [4, 5, 6],
                },
                crate::renderer::PackedMeshVertex {
                    position: [1, 0, 0],
                    color: [4, 5, 6],
                },
                crate::renderer::PackedMeshVertex {
                    position: [0, 1, 0],
                    color: [4, 5, 6],
                },
            ],
            indices: vec![0, 1, 2],
        };
        session.runtime.meshes.insert(position, mesh);
        session.runtime.mesh_revisions.insert(position, 9);
        session.mesh_positions.push(position);

        let mut output = [0u8; 18];
        assert_eq!(
            session.next_mesh_upload_into(&mut output),
            Some((position, 18))
        );
        assert!(session.acknowledge_mesh_upload(position));
        session.tick(ChunkPosition::default());
        assert_eq!(session.next_mesh_upload_into(&mut output), None);
    }

    #[test]
    fn gpu_removal_is_retained_until_explicit_acknowledgement() {
        let mut session = NativeTerrainSession::new(11);
        let position = ChunkPosition { x: 4, z: -3 };
        session.pending_gpu_removals.push_back(position);

        assert_eq!(session.peek_gpu_removal(), Some(position));
        assert_eq!(session.peek_gpu_removal(), Some(position));
        assert!(!session.acknowledge_gpu_removal(ChunkPosition::default()));
        assert_eq!(session.peek_gpu_removal(), Some(position));
        assert!(session.acknowledge_gpu_removal(position));
        assert_eq!(session.peek_gpu_removal(), None);
        assert!(!session.acknowledge_gpu_removal(position));
    }

    #[test]
    fn renderer_release_is_idempotent_and_clears_pending_acknowledgement() {
        let mut session = NativeTerrainSession::new(13);
        let position = ChunkPosition { x: -2, z: 5 };
        session.pending_mesh_uploads.insert(position, 7);
        session.uploaded_mesh_revisions.insert(position, 6);

        assert!(session.release_mesh_upload(position));
        assert!(!session.release_mesh_upload(position));
        assert!(!session.pending_mesh_uploads.contains_key(&position));
        assert!(!session.uploaded_mesh_revisions.contains_key(&position));
    }

    #[test]
    fn stale_mesh_acknowledgement_does_not_mark_gpu_resident() {
        let mut session = NativeTerrainSession::new(17);
        let position = ChunkPosition { x: 8, z: -4 };
        session.pending_mesh_uploads.insert(position, 99);

        assert!(!session.acknowledge_mesh_upload(position));
        assert!(!session.uploaded_mesh_revisions.contains_key(&position));
        assert!(!session.pending_mesh_uploads.contains_key(&position));
    }

    #[test]
    fn saturated_gpu_removal_queue_applies_upload_backpressure() {
        let mut session = NativeTerrainSession::new(19);
        for index in 0..MAX_PENDING_GPU_REMOVALS {
            session.pending_gpu_removals.push_back(ChunkPosition {
                x: index as i32,
                z: -(index as i32),
            });
        }

        let upload_budget =
            session.tick_with_frame_interval(ChunkPosition::default(), 16_666_667, 16_666_667);

        assert_eq!(session.pending_gpu_removals.len(), MAX_PENDING_GPU_REMOVALS);
        assert_eq!(upload_budget, 0);
    }

    #[test]
    fn session_starts_with_bounded_mobile_defaults() {
        let mut session = NativeTerrainSession::new(7);
        let report = session.tick(ChunkPosition::default());
        assert!(report.generation_jobs_submitted <= 2);
        assert!(report.mesh_jobs_submitted <= 2);
        assert!(session.loaded_chunk_count() <= 96);
        let mut upload = Vec::with_capacity(256);
        upload.extend_from_slice(&[9, 8, 7]);
        assert_eq!(session.next_mesh_upload(&mut upload), None);
        assert!(upload.is_empty());
        assert!(upload.capacity() >= 256);
        assert!(!session.acknowledge_mesh_upload(ChunkPosition::default()));
    }
}
