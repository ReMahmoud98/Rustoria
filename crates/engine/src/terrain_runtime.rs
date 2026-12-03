//! Synchronous, budgeted terrain runtime that joins the world streamer,
//! deterministic generator, world store, and CPU mesh queue.
//!
//! This is the first engine-side integration seam. It deliberately does not
//! own Android threads, GPU resources, persistence, or player input yet.

use std::collections::HashMap;

use rustoria_renderer::{
    build_chunk_mesh_greedy_with_neighbors, ChunkMesh, ChunkNeighbors, MeshBuildQueue,
};
use rustoria_world::{
    ChunkLifecycle, ChunkPosition, ChunkStreamingManager, StreamingConfig, TerrainGenerationError,
    TerrainGenerator, World,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerrainTickReport {
    pub requested_chunks: usize,
    pub generated_chunks: usize,
    pub cancelled_chunks: usize,
    pub failed_chunks: usize,
    pub meshes_built: usize,
    pub loaded_chunks: usize,
    pub queued_meshes: usize,
}

/// Owns the first end-to-end CPU terrain pipeline.
///
/// Work is explicitly budgeted per call. Generation is synchronous for now;
/// a later Android worker pool can consume the same GenerationJob contract.
pub struct TerrainRuntime {
    generator: TerrainGenerator,
    streaming: ChunkStreamingManager,
    world: World,
    mesh_queue: MeshBuildQueue,
    meshes: HashMap<ChunkPosition, ChunkMesh>,
    generation_budget: usize,
    mesh_budget: usize,
    last_center: Option<ChunkPosition>,
}

impl TerrainRuntime {
    pub fn new(seed: u64, config: StreamingConfig, mesh_budget: usize) -> Self {
        let mesh_capacity = config.max_loaded_chunks.saturating_mul(5);
        Self {
            generator: TerrainGenerator::new(seed),
            streaming: ChunkStreamingManager::new(config),
            world: World::new(),
            mesh_queue: MeshBuildQueue::new(mesh_capacity),
            meshes: HashMap::new(),
            generation_budget: config.max_generation_jobs,
            mesh_budget,
            last_center: None,
        }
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
        &self.world
    }

    pub fn mesh(&self, position: ChunkPosition) -> Option<&ChunkMesh> {
        self.meshes.get(&position)
    }

    pub fn mesh_count(&self) -> usize {
        self.meshes.len()
    }

    pub fn streaming_lifecycle(&self, position: ChunkPosition) -> Option<ChunkLifecycle> {
        self.streaming.lifecycle(position)
    }

    /// Advances bounded generation and mesh work around the current player chunk.
    pub fn tick(&mut self, center: ChunkPosition) -> TerrainTickReport {
        self.last_center = Some(center);
        let requested_chunks = self.streaming.refresh(center);
        let jobs = self
            .streaming
            .take_generation_jobs(self.generation_budget);
        let mut generated_chunks = 0;
        let mut cancelled_chunks = 0;
        let mut failed_chunks = 0;

        for job in jobs {
            let position = job.request.position;
            match self
                .generator
                .generate_chunk_cancellable(position, &job.cancellation)
            {
                Ok(chunk) => {
                    if self.streaming.mark_generated(position) {
                        let (_, impact) = self.world.insert_chunk_with_impact(chunk);
                        self.mesh_queue.enqueue_topology_impact(impact);
                        generated_chunks += 1;
                    }
                }
                Err(TerrainGenerationError::Cancelled) => {
                    if self.streaming.lifecycle(position) == Some(ChunkLifecycle::CancelPending) {
                        self.streaming.finish_cancelled_generation(position);
                    } else {
                        failed_chunks += 1;
                    }
                    cancelled_chunks += 1;
                }
                Err(TerrainGenerationError::ChunkCoordinateOverflow { .. }) => {
                    self.streaming.mark_generation_failed(position);
                    failed_chunks += 1;
                }
            }
        }

        let mut pending = Vec::with_capacity(self.mesh_budget);
        self.mesh_queue
            .drain_budget_into(self.mesh_budget, &mut pending);
        let mut meshes_built = 0;
        for position in pending {
            let Some(chunk) = self.world.get_chunk(position) else {
                continue;
            };
            let west = position
                .x
                .checked_sub(1)
                .and_then(|x| self.world.get_chunk(ChunkPosition { x, z: position.z }));
            let east = position
                .x
                .checked_add(1)
                .and_then(|x| self.world.get_chunk(ChunkPosition { x, z: position.z }));
            let north = position
                .z
                .checked_sub(1)
                .and_then(|z| self.world.get_chunk(ChunkPosition { x: position.x, z }));
            let south = position
                .z
                .checked_add(1)
                .and_then(|z| self.world.get_chunk(ChunkPosition { x: position.x, z }));
            let mesh = build_chunk_mesh_greedy_with_neighbors(
                chunk,
                ChunkNeighbors {
                    west,
                    east,
                    north,
                    south,
                },
            );
            self.meshes.insert(position, mesh);
            self.streaming.mark_resident(position);
            meshes_built += 1;
        }

        TerrainTickReport {
            requested_chunks,
            generated_chunks,
            cancelled_chunks,
            failed_chunks,
            meshes_built,
            loaded_chunks: self.world.chunk_count(),
            queued_meshes: self.mesh_queue.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compact_config() -> StreamingConfig {
        StreamingConfig {
            view_distance_chunks: 2,
            preload_margin_chunks: 0,
            max_loaded_chunks: 64,
            max_generation_jobs: 2,
        }
    }

    #[test]
    fn tick_generates_chunks_and_builds_only_the_mesh_budget() {
        let mut runtime = TerrainRuntime::new(42, compact_config(), 1);
        let center = ChunkPosition::default();

        let first = runtime.tick(center);
        assert_eq!(first.generated_chunks, 2);
        assert_eq!(first.meshes_built, 1);
        assert_eq!(first.loaded_chunks, 2);
        assert_eq!(first.queued_meshes, 1);
        assert_eq!(runtime.mesh_count(), 1);

        let second = runtime.tick(center);
        assert_eq!(second.generated_chunks, 2);
        assert_eq!(second.meshes_built, 1);
        assert_eq!(runtime.mesh_count(), 2);
    }

    #[test]
    fn center_movement_reprioritizes_generation_toward_new_location() {
        let mut runtime = TerrainRuntime::new(42, compact_config(), 0);
        let first_center = ChunkPosition { x: 0, z: 0 };
        let next_center = ChunkPosition { x: 30, z: -12 };

        runtime.tick(first_center);
        let moved = runtime.tick(next_center);

        assert!(runtime.world().get_chunk(next_center).is_some());
        assert!(moved.generated_chunks > 0);
    }

    #[test]
    fn meshes_are_generated_from_the_same_seeded_world_chunks() {
        let mut first = TerrainRuntime::new(123, compact_config(), 8);
        let mut second = TerrainRuntime::new(123, compact_config(), 8);
        for _ in 0..8 {
            first.tick(ChunkPosition::default());
            second.tick(ChunkPosition::default());
        }

        let position = ChunkPosition::default();
        assert_eq!(first.mesh(position), second.mesh(position));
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
}
