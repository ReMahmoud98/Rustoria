//! Scoped access to the one live world used by gameplay.
//!
//! The engine implements this trait for its streamed terrain runtime. Keeping
//! the edit operation on the access object ensures gameplay cannot bypass
//! runtime lifecycle checks, dirty tracking, or mesh invalidation.

use rustoria_world::{Block, BlockEditError, BlockEditOutcome, World};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GameplayWorldEditError {
    Block(BlockEditError),
    ChunkNotEditable,
}

impl From<BlockEditError> for GameplayWorldEditError {
    fn from(error: BlockEditError) -> Self {
        Self::Block(error)
    }
}

/// A short-lived, simulation-thread view of the authoritative world.
///
/// Implementations must return reads from the same world that receives edits.
/// Do not retain this access object or references obtained from it across frames.
pub trait GameplayWorldAccess {
    fn world(&self) -> &World;

    fn edit_block(
        &mut self,
        x: i32,
        y: usize,
        z: i32,
        block: Block,
    ) -> Result<BlockEditOutcome, GameplayWorldEditError>;
}

impl GameplayWorldAccess for World {
    fn world(&self) -> &World {
        self
    }

    fn edit_block(
        &mut self,
        x: i32,
        y: usize,
        z: i32,
        block: Block,
    ) -> Result<BlockEditOutcome, GameplayWorldEditError> {
        self.set_block_with_impact(x, y, z, block)
            .map(|result| result.outcome)
            .map_err(GameplayWorldEditError::Block)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_world::{Chunk, ChunkPosition};

    #[test]
    fn world_access_reads_and_edits_the_same_world() {
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));

        assert_eq!(
            world.edit_block(2, 3, 4, Block::STONE),
            Ok(BlockEditOutcome::Changed {
                previous: Block::AIR,
                current: Block::STONE,
                revision: 1,
            })
        );
        assert_eq!(world.world().get_block(2, 3, 4), Some(Block::STONE));
    }

    #[test]
    fn world_access_preserves_missing_chunk_errors() {
        let mut world = World::new();
        assert_eq!(
            world.edit_block(32, 3, 0, Block::STONE),
            Err(GameplayWorldEditError::Block(
                BlockEditError::MissingChunk {
                    position: ChunkPosition { x: 2, z: 0 },
                }
            ))
        );
    }
}
