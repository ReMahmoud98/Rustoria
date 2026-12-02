//! In-memory chunk storage and world-coordinate block access.

use std::collections::HashMap;

use crate::{Block, Chunk, ChunkPosition, CHUNK_HEIGHT};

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
    MissingChunk {
        position: ChunkPosition,
    },
    YOutOfBounds {
        y: usize,
    },
}

/// Owns loaded chunks. It does not perform generation, saving, or eviction.
#[derive(Debug, Default)]
pub struct World {
    chunks: HashMap<ChunkPosition, Chunk>,
}

impl World {
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert or replace a chunk, using the position stored in that chunk.
    pub fn insert_chunk(&mut self, chunk: Chunk) -> Option<Chunk> {
        self.chunks.insert(chunk.position(), chunk)
    }

    pub fn get_chunk(&self, position: ChunkPosition) -> Option<&Chunk> {
        self.chunks.get(&position)
    }

    pub fn get_chunk_mut(&mut self, position: ChunkPosition) -> Option<&mut Chunk> {
        self.chunks.get_mut(&position)
    }

    pub fn remove_chunk(&mut self, position: ChunkPosition) -> Option<Chunk> {
        self.chunks.remove(&position)
    }

    /// Read a block by world coordinates. Returns None if its chunk is not loaded
    /// or the vertical coordinate is outside the configured chunk height.
    pub fn get_block(&self, x: i32, y: usize, z: i32) -> Option<Block> {
        let position = ChunkPosition::from_block(x, z);
        self.chunks.get(&position)?.get_world(x, y, z)
    }

    /// Edit a block by world coordinates without implicitly generating chunks.
    pub fn set_block(
        &mut self,
        x: i32,
        y: usize,
        z: i32,
        block: Block,
    ) -> Result<BlockEditOutcome, BlockEditError> {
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
            return Ok(BlockEditOutcome::Unchanged { block });
        }

        let changed = chunk.set_world(x, y, z, block);
        debug_assert!(changed, "validated world coordinates must fit the chunk");
        Ok(BlockEditOutcome::Changed {
            previous,
            current: block,
            revision: chunk.revision(),
        })
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// Sum of reserved block-vector payloads; excludes HashMap, allocator,
    /// chunk structs, and future mesh/GPU memory.
    pub fn allocated_block_bytes(&self) -> usize {
        self.chunks
            .values()
            .map(Chunk::allocated_block_bytes)
            .sum()
    }

    pub fn dirty_chunk_count(&self) -> usize {
        self.chunks.values().filter(|chunk| chunk.is_dirty()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CHUNK_WIDTH;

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
        assert_eq!(world.allocated_block_bytes(), 2 * CHUNK_WIDTH * 16 * 64 * 2);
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
}
