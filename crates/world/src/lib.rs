//! Portable voxel-world primitives for Rustoria.

pub mod block;
pub mod chunk;
pub mod manager;
pub mod streaming;

pub use block::Block;
pub use chunk::{Chunk, ChunkPosition, CHUNK_DEPTH, CHUNK_HEIGHT, CHUNK_WIDTH};
pub use manager::{
    ChunkLifecycle, ChunkStreamingManager, GenerationCancellationToken, GenerationJob,
    TrackedChunk,
};
pub use streaming::{plan_chunk_requests, ChunkPriority, ChunkRequest, StreamingConfig};
