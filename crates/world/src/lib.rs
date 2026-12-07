//! Portable voxel-world primitives for Rustoria.

pub mod block;
pub mod chunk;
pub mod chunk_codec;
pub mod manager;
pub mod manifest;
pub mod metadata;
pub mod persistence;
pub mod save_queue;
pub mod session;
pub mod streaming;
pub mod terrain;
pub mod transaction;
pub mod world;

#[cfg(not(target_os = "android"))]
pub mod fs_storage;

pub use block::Block;
pub use chunk::{Chunk, ChunkPosition, CHUNK_DEPTH, CHUNK_HEIGHT, CHUNK_WIDTH};
pub use chunk_codec::{
    ChunkCodecError, CHUNK_BLOCK_COUNT, CHUNK_ENCODED_SIZE, CHUNK_FORMAT_VERSION,
    CHUNK_HEADER_SIZE, MAX_STABLE_CHUNK_ENCODED_SIZE,
};
pub use manager::{
    ChunkLifecycle, ChunkStreamingManager, GenerationCancellationToken, GenerationJob, TrackedChunk,
};
pub use manifest::{
    ManifestChunkEntry, WorldManifest, WorldManifestError, MAX_MANIFEST_CHUNKS,
    MAX_PLAYER_SNAPSHOT_SIZE, MAX_WORLD_GENERATION, WORLD_MANIFEST_ENTRY_SIZE,
    WORLD_MANIFEST_HEADER_SIZE, WORLD_MANIFEST_TRAILER_SIZE, WORLD_MANIFEST_V1_HEADER_SIZE,
    WORLD_MANIFEST_V1_VERSION, WORLD_MANIFEST_VERSION,
};
pub use metadata::{
    WorldMetadata, WorldMetadataError, WORLD_FORMAT_VERSION, WORLD_FORMAT_VERSION_WITH_CONTENT,
    WORLD_METADATA_SIZE, WORLD_METADATA_WITH_CONTENT_SIZE,
};
pub use persistence::{
    load_chunk, load_metadata, load_world, save_chunk, save_dirty_chunks, save_metadata,
    save_world, WorldFile, WorldPersistenceError, WorldStorage,
};
pub use save_queue::{
    SaveFinishOutcome, SaveJob, SaveQueueError, SaveReason, SaveRequestOutcome, WorldSaveKey,
    WorldSaveQueue, MAX_SAVE_QUEUE_CAPACITY,
};
pub use session::{WorldSession, WorldSessionError};
pub use streaming::{
    plan_chunk_requests, plan_chunk_requests_into, ChunkPriority, ChunkRequest, StreamingConfig,
    MAX_GENERATION_JOBS, MAX_LOADED_CHUNKS, MAX_STREAM_RADIUS, MAX_VIEW_DISTANCE,
    MIN_VIEW_DISTANCE,
};
pub use terrain::{
    TerrainBiome, TerrainConfig, TerrainConfigError, TerrainGenerationError, TerrainGenerator,
    LEGACY_TERRAIN_ALGORITHM_VERSION, TERRAIN_ALGORITHM_VERSION,
};
pub use transaction::{
    commit_next_snapshot, commit_snapshot, load_committed_snapshot,
    load_committed_snapshot_bytes_with_player, load_committed_snapshot_with_player,
    load_snapshot_bytes_for_manifest_with_player, load_snapshot_for_manifest,
    load_snapshot_for_manifest_with_player, GenerationWorldStorage, LoadedSnapshotBytes,
    SnapshotBuildError, SnapshotCommitError, SnapshotLoadError, WorldSnapshot, MAX_SNAPSHOT_CHUNKS,
    MAX_SNAPSHOT_TOTAL_CHUNK_BYTES,
};
pub use world::{
    BlockEditError, BlockEditImpact, BlockEditOutcome, BlockEditResult, ChunkTopologyImpact, World,
};
