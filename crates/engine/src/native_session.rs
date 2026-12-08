//! Owner-thread terrain session facade for the future Android/JNI game loop.
//!
//! This type deliberately keeps the mutable world and TerrainRuntime inside
//! Rust. Android should pass camera/player chunk coordinates and consume
//! bounded packed-mesh uploads; it must not mirror world or meshing state.

use std::collections::{HashMap, VecDeque};

use rustoria_world::{
    Block, BlockEditResult, ChunkPosition, PlayerMovementInput, PlayerMovementOutcome,
    SaveFinishOutcome, SaveJob, SaveQueueError, SaveReason, SaveRequestOutcome, StreamingConfig,
    WorldSaveKey, WorldSaveQueue, WorldSaveSnapshot, WorldSession, WorldSessionError,
};

use crate::{
    FrameBudgetController, FrameMetrics, FrameTimeWindow, FrameWorkBudget, PerformanceSettings,
    TerrainEditError, TerrainMemoryStats, TerrainRuntime, TerrainTickReport,
    MAX_PACKED_MESH_BYTES_PER_CHUNK,
};

/// Native preview GPU budget, kept in sync with the Android GLES renderer.
pub const MAX_GPU_MESH_BYTES: usize = 24 * 1024 * 1024;
/// Keep one maximum-sized replacement slot free under the fixed GPU budget.
pub const MAX_GPU_RESIDENT_CHUNKS: usize = MAX_GPU_MESH_BYTES / MAX_PACKED_MESH_BYTES_PER_CHUNK - 1;
const MAX_PENDING_GPU_REMOVALS: usize = MAX_GPU_RESIDENT_CHUNKS;

const _: () =
    assert!((MAX_GPU_RESIDENT_CHUNKS + 1) * MAX_PACKED_MESH_BYTES_PER_CHUNK <= MAX_GPU_MESH_BYTES);

/// Immutable payload and scheduler ticket for one background save.
#[derive(Debug)]
pub struct NativeSaveTicket {
    pub job: SaveJob,
    pub snapshot: WorldSaveSnapshot,
}

/// One native world session. All methods require exclusive mutable access,
/// which makes the owning-thread rule explicit and avoids cross-thread world
/// mutation from Java or GLES callbacks.
pub struct NativeTerrainSession {
    runtime: TerrainRuntime,
    mesh_positions: Vec<ChunkPosition>,
    upload_cursor: usize,
    uploaded_mesh_revisions: HashMap<ChunkPosition, u64>,
    pending_mesh_uploads: HashMap<ChunkPosition, u64>,
    pending_gpu_removals: VecDeque<ChunkPosition>,
    frame_budget: FrameBudgetController,
    frame_metrics: FrameTimeWindow,
    save_queue: WorldSaveQueue,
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
        let runtime = TerrainRuntime::new(seed, config, settings.mesh_budget_per_tick);
        Self::from_runtime(runtime, config)
    }

    /// Opens a native terrain view over an already loaded authoritative session.
    /// The runtime owns that single session; no second World is created.
    pub fn from_session(session: WorldSession) -> Self {
        let settings = PerformanceSettings::default();
        let config = StreamingConfig {
            view_distance_chunks: settings.render_distance_chunks,
            preload_margin_chunks: 1,
            max_loaded_chunks: 96,
            max_generation_jobs: settings.generation_budget_per_tick,
        };
        let runtime = TerrainRuntime::from_session(session, config, settings.mesh_budget_per_tick);
        Self::from_runtime(runtime, config)
    }

    fn from_runtime(mut runtime: TerrainRuntime, config: StreamingConfig) -> Self {
        let settings = PerformanceSettings::default();
        runtime.apply_performance_settings(settings);
        Self {
            runtime,
            // The CPU mesh set can cover every loaded chunk, not only GPU residents.
            // Reserve its full bounded size so tick() never grows this vector on the GL thread.
            mesh_positions: Vec::with_capacity(config.max_loaded_chunks),
            upload_cursor: 0,
            uploaded_mesh_revisions: HashMap::with_capacity(MAX_GPU_RESIDENT_CHUNKS),
            pending_mesh_uploads: HashMap::with_capacity(MAX_GPU_RESIDENT_CHUNKS),
            pending_gpu_removals: VecDeque::with_capacity(MAX_PENDING_GPU_REMOVALS),
            frame_budget: FrameBudgetController::default(),
            frame_metrics: FrameTimeWindow::default(),
            // Each native session currently owns one world. The app-level
            // storage executor serializes commits across sessions.
            save_queue: WorldSaveQueue::new(1),
        }
    }

    /// Read-only access to gameplay state and persistence metadata.
    pub fn world_session(&self) -> &WorldSession {
        self.runtime.session()
    }

    /// Owner-thread mutable access to gameplay operations on the one session.
    pub fn world_session_mut(&mut self) -> &mut WorldSession {
        self.runtime.session_mut()
    }

    /// Requests a bounded save for this native session's single world.
    /// Repeated requests coalesce and higher-priority Pause/Close requests win.
    pub fn request_save(
        &mut self,
        reason: SaveReason,
    ) -> Result<SaveRequestOutcome, SaveQueueError> {
        self.save_queue.request(WorldSaveKey(1), reason)
    }

    /// Reserves the next save and captures its immutable payload on the owner thread.
    pub fn prepare_next_save(&mut self) -> Result<Option<NativeSaveTicket>, WorldSessionError<()>> {
        let Some(job) = self.save_queue.take_next() else {
            return Ok(None);
        };
        match self.runtime.session().prepare_save_snapshot() {
            Ok(Some(snapshot)) => Ok(Some(NativeSaveTicket { job, snapshot })),
            Ok(None) => {
                let _ = self.save_queue.finish(job, true);
                Ok(None)
            }
            Err(error) => {
                let _ = self.save_queue.finish(job, false);
                Err(error)
            }
        }
    }

    /// Completes a background commit on the owner thread. Successful snapshots
    /// are acknowledged only after the worker reports manifest publication.
    /// If gameplay changed during I/O, a coalesced follow-up autosave is queued.
    pub fn finish_save(
        &mut self,
        ticket: NativeSaveTicket,
        succeeded: bool,
    ) -> Result<SaveFinishOutcome, SaveQueueError> {
        if succeeded
            && !self
                .runtime
                .session_mut()
                .acknowledge_saved_snapshot(&ticket.snapshot)
        {
            let _ = self.save_queue.finish(ticket.job, false);
            return Err(SaveQueueError::StaleCompletion);
        }
        if succeeded && self.runtime.session().is_dirty() {
            self.save_queue
                .request(WorldSaveKey(1), SaveReason::Autosave)?;
        }
        self.save_queue.finish(ticket.job, succeeded)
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

    /// Updates the persisted first-person view rotation on the world owner thread.
    pub fn set_player_view_rotation(
        &mut self,
        yaw_degrees: f32,
        pitch_degrees: f32,
    ) -> Result<(), WorldSessionError<()>> {
        let mut player = self.runtime.session().player_state();
        player
            .set_view_rotation(yaw_degrees, pitch_degrees)
            .map_err(WorldSessionError::PlayerState)?;
        self.runtime.session_mut().set_player_state(player)
    }

    /// Returns [x, y, z, yaw_degrees, pitch_degrees] from the authoritative session.
    pub fn player_pose(&self) -> [f32; 5] {
        let player = self.runtime.session().player_state();
        let position = player.position();
        let rotation = player.view_rotation_degrees();
        [
            position[0],
            position[1],
            position[2],
            rotation[0],
            rotation[1],
        ]
    }

    /// Returns the normalized look direction used by block targeting.
    pub fn player_view_direction(&self) -> [f32; 3] {
        self.runtime.session().player_state().view_direction()
    }

    /// Advances player movement against the same authoritative world used by streaming and saves.
    pub fn step_player_movement(
        &mut self,
        input: PlayerMovementInput,
        delta_seconds: f32,
    ) -> Result<PlayerMovementOutcome, WorldSessionError<()>> {
        self.runtime
            .session_mut()
            .step_player_movement(input, delta_seconds)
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

    /// Returns the block currently under the authoritative first-person crosshair.
    pub fn targeted_block_position(&self) -> Option<[i32; 3]> {
        let direction = self.runtime.session().player_state().view_direction();
        self.runtime
            .session()
            .target_block(direction)
            .ok()
            .flatten()
            .map(|hit| hit.block_position)
    }

    /// Breaks the block under the authoritative first-person view.
    pub fn break_targeted_block(&mut self) -> bool {
        let direction = self.runtime.session().player_state().view_direction();
        self.runtime
            .session_mut()
            .break_targeted_block(direction)
            .is_ok()
    }

    /// Places the selected hotbar block against the currently targeted face.
    pub fn place_selected_block(&mut self) -> bool {
        let direction = self.runtime.session().player_state().view_direction();
        self.runtime
            .session_mut()
            .place_selected_block(direction)
            .is_ok()
    }

    /// Selects one of the nine persistent hotbar slots.
    pub fn select_hotbar_slot(&mut self, slot: u8) -> bool {
        self.runtime.session_mut().select_hotbar_slot(slot).is_ok()
    }

    /// Consumes food from the selected hotbar slot when Rust hunger rules allow it.
    pub fn consume_selected_food(&mut self) -> bool {
        self.runtime.session_mut().consume_selected_food().is_ok()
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

    #[test]
    fn native_targeting_and_break_actions_use_the_authoritative_player_view() {
        let position = ChunkPosition { x: 0, z: 0 };
        let mut world = WorldSession::create(rustoria_world::WorldMetadata::default_for_seed(91));
        world
            .insert_chunk(crate::world::Chunk::new(position))
            .unwrap();
        world.edit_block(0, 65, 3, Block::STONE).unwrap();

        let mut native = NativeTerrainSession::from_session(world);
        assert_eq!(native.targeted_block_position(), Some([0, 65, 3]));
        assert!(native.break_targeted_block());
        assert_eq!(
            native.world_session().world().get_block(0, 65, 3),
            Some(Block::AIR)
        );
        assert!(native.world_session().is_dirty());
    }

    #[test]
    fn storage_opened_world_session_remains_the_native_runtime_authority() {
        let position = ChunkPosition { x: -2, z: 4 };
        let mut world = WorldSession::create(rustoria_world::WorldMetadata::default_for_seed(808));
        world
            .insert_chunk(crate::world::Chunk::new(position))
            .unwrap();
        world.edit_block(-31, 12, 65, Block::STONE).unwrap();

        let native = NativeTerrainSession::from_session(world);
        assert_eq!(native.world_session().metadata().seed, 808);
        assert_eq!(
            native.world_session().world().get_block(-31, 12, 65),
            Some(Block::STONE)
        );
        assert!(native.world_session().is_dirty());
    }

    #[test]
    fn native_save_queue_upgrades_priority_and_preserves_edits_during_io() {
        let mut session = NativeTerrainSession::new(31);
        let position = ChunkPosition { x: 0, z: 0 };
        session
            .world_session_mut()
            .insert_chunk(crate::world::Chunk::new(position))
            .unwrap();
        session.request_save(SaveReason::Autosave).unwrap();
        session.request_save(SaveReason::Close).unwrap();

        let first = session.prepare_next_save().unwrap().unwrap();
        assert_eq!(first.job.reason, SaveReason::Close);
        assert_eq!(first.snapshot.generation, 1);

        // This edit happens after capture, while the worker would be committing.
        session
            .world_session_mut()
            .edit_block(1, 4, 1, Block::STONE)
            .unwrap();
        let finished = session.finish_save(first, true).unwrap();
        assert!(finished.follow_up_queued);

        let second = session.prepare_next_save().unwrap().unwrap();
        assert_eq!(second.job.reason, SaveReason::Autosave);
        assert_eq!(second.snapshot.generation, 2);
        assert!(session.world_session().is_dirty());
        assert!(!session.finish_save(second, false).unwrap().succeeded);
        assert!(session.world_session().is_dirty());
        assert!(session.save_queue.is_idle());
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

        let mut output = [0u8; 30];
        assert_eq!(
            session.next_mesh_upload_into(&mut output),
            Some((position, 30))
        );
        // Simulate GLES upload failure: deliberately do not acknowledge.
        session.tick(ChunkPosition::default());
        assert_eq!(
            session.next_mesh_upload_into(&mut output),
            Some((position, 30))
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

        let mut output = [0u8; 30];
        assert_eq!(
            session.next_mesh_upload_into(&mut output),
            Some((position, 30))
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

    #[test]
    fn native_session_exposes_persisted_player_pose() {
        let mut session = NativeTerrainSession::new(23);
        session.set_player_view_rotation(45.0, -20.0).unwrap();
        let pose = session.player_pose();
        assert_eq!(&pose[3..], &[45.0, -20.0]);
    }
    #[test]
    fn native_session_exposes_player_view_direction() {
        let mut session = NativeTerrainSession::new(29);
        session.set_player_view_rotation(90.0, 0.0).unwrap();
        let direction = session.player_view_direction();
        assert!((direction[0] + 1.0).abs() < 0.001);
        assert!(direction[1].abs() < 0.001);
        assert!(direction[2].abs() < 0.001);
    }
}
