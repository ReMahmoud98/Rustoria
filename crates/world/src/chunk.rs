use crate::Block;

pub const CHUNK_WIDTH: usize = 16;
pub const CHUNK_DEPTH: usize = 16;
pub const CHUNK_HEIGHT: usize = 64;
const BLOCK_COUNT: usize = CHUNK_WIDTH * CHUNK_DEPTH * CHUNK_HEIGHT;

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct ChunkPosition {
    pub x: i32,
    pub z: i32,
}

impl ChunkPosition {
    /// Converts block coordinates to a chunk position, including negatives.
    pub const fn from_block(x: i32, z: i32) -> Self {
        Self {
            x: x.div_euclid(CHUNK_WIDTH as i32),
            z: z.div_euclid(CHUNK_DEPTH as i32),
        }
    }

    /// Returns local horizontal coordinates in the range 0..16.
    pub const fn local_block(x: i32, z: i32) -> (usize, usize) {
        (
            x.rem_euclid(CHUNK_WIDTH as i32) as usize,
            z.rem_euclid(CHUNK_DEPTH as i32) as usize,
        )
    }
}

/// A fixed-size chunk. Storage is initially simple and uncompressed.
#[derive(Clone, Debug)]
pub struct Chunk {
    position: ChunkPosition,
    blocks: Vec<Block>,
}

impl Chunk {
    pub fn new(position: ChunkPosition) -> Self {
        Self {
            position,
            blocks: vec![Block::AIR; BLOCK_COUNT],
        }
    }

    pub const fn position(&self) -> ChunkPosition {
        self.position
    }

    /// Bytes reserved by the block vector, excluding allocator and struct overhead.
    pub fn allocated_block_bytes(&self) -> usize {
        self.blocks.capacity() * std::mem::size_of::<Block>()
    }

    pub fn get(&self, x: usize, y: usize, z: usize) -> Option<Block> {
        Self::index(x, y, z).map(|index| self.blocks[index])
    }

    pub fn set(&mut self, x: usize, y: usize, z: usize, block: Block) -> bool {
        if let Some(index) = Self::index(x, y, z) {
            self.blocks[index] = block;
            true
        } else {
            false
        }
    }

    fn index(x: usize, y: usize, z: usize) -> Option<usize> {
        if x >= CHUNK_WIDTH || y >= CHUNK_HEIGHT || z >= CHUNK_DEPTH {
            return None;
        }
        Some((y * CHUNK_DEPTH + z) * CHUNK_WIDTH + x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_block_storage_size() {
        let chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.allocated_block_bytes() >= BLOCK_COUNT * std::mem::size_of::<Block>());
        assert_eq!(
            chunk.allocated_block_bytes() % std::mem::size_of::<Block>(),
            0
        );
    }

    #[test]
    fn stores_and_reads_a_block() {
        let mut chunk = Chunk::new(ChunkPosition { x: 0, z: 0 });
        assert!(chunk.set(3, 12, 5, Block::STONE));
        assert_eq!(chunk.get(3, 12, 5), Some(Block::STONE));
    }

    #[test]
    fn rejects_out_of_bounds_coordinates() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(!chunk.set(CHUNK_WIDTH, 0, 0, Block::STONE));
        assert_eq!(chunk.get(0, CHUNK_HEIGHT, 0), None);
    }

    #[test]
    fn maps_negative_coordinates_correctly() {
        assert_eq!(
            ChunkPosition::from_block(-1, -17),
            ChunkPosition { x: -1, z: -2 }
        );
        assert_eq!(ChunkPosition::local_block(-1, -17), (15, 15));
    }
}
