//! Portable voxel-world primitives for Rustoria.

pub mod block;
pub mod chunk;
pub mod manager;
pub mod metadata;
pub mod streaming;
pub mod terrain;
pub mod world;

pub use block::Block;
pub use chunk::{Chunk, ChunkPosition, CHUNK_DEPTH, CHUNK_HEIGHT, CHUNK_WIDTH};
pub use metadata::{
    WorldMetadata, WorldMetadataError, TERRAIN_ALGORITHM_VERSION, WORLD_FORMAT_VERSION,
    WORLD_METADATA_SIZE,
};
pub use manager::{
    ChunkLifecycle, ChunkStreamingManager, GenerationCancellationToken, GenerationJob, TrackedChunk,
};
pub use streaming::{plan_chunk_requests, ChunkPriority, ChunkRequest, StreamingConfig};
pub use terrain::{TerrainConfig, TerrainConfigError, TerrainGenerationError, TerrainGenerator};
pub use world::{BlockEditError, BlockEditImpact, BlockEditOutcome, BlockEditResult, World};
