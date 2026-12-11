use crate::{Block, ChunkLighting, PACKED_LIGHT_BYTES};

pub const CHUNK_WIDTH: usize = 16;
pub const CHUNK_DEPTH: usize = 16;
pub const CHUNK_HEIGHT: usize = 256;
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
    lighting: ChunkLighting,
    lighting_valid: bool,
    revision: u64,
    saved_revision: u64,
}

impl Chunk {
    pub fn new(position: ChunkPosition) -> Self {
        Self {
            position,
            blocks: vec![Block::AIR; BLOCK_COUNT],
            lighting: ChunkLighting::default(),
            lighting_valid: false,
            revision: 0,
            saved_revision: 0,
        }
    }

    pub const fn position(&self) -> ChunkPosition {
        self.position
    }

    pub(crate) fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// Reconstructs a chunk from a complete decoded block array.
    /// Loaded chunks start clean because the supplied bytes are the persisted baseline.
    pub fn from_blocks(position: ChunkPosition, blocks: Vec<Block>) -> Option<Self> {
        if blocks.len() != BLOCK_COUNT {
            return None;
        }

        Some(Self {
            position,
            blocks,
            lighting: ChunkLighting::default(),
            lighting_valid: false,
            revision: 0,
            saved_revision: 0,
        })
    }

    /// Reconstructs a chunk with decoded light channels. Loaded data starts clean.
    pub fn from_blocks_with_lighting(
        position: ChunkPosition,
        blocks: Vec<Block>,
        lighting: ChunkLighting,
    ) -> Option<Self> {
        Self::from_blocks_with_lighting_validity(position, blocks, lighting, true)
    }

    /// Reconstructs a chunk while preserving whether decoded light data is
    /// authoritative. Legacy records without a validity marker remain unlit
    /// until the world lighting solver rebuilds them.
    pub fn from_blocks_with_lighting_validity(
        position: ChunkPosition,
        blocks: Vec<Block>,
        lighting: ChunkLighting,
        lighting_valid: bool,
    ) -> Option<Self> {
        if blocks.len() != BLOCK_COUNT {
            return None;
        }
        Some(Self {
            position,
            blocks,
            lighting,
            lighting_valid,
            revision: 0,
            saved_revision: 0,
        })
    }

    pub fn lighting(&self) -> &ChunkLighting {
        &self.lighting
    }

    pub const fn lighting_is_valid(&self) -> bool {
        self.lighting_valid
    }

    /// Mutating light data marks the chunk dirty and explicitly validates the
    /// supplied channels.
    pub fn lighting_mut(&mut self) -> &mut ChunkLighting {
        self.revision = self.revision.wrapping_add(1);
        self.lighting_valid = true;
        &mut self.lighting
    }

    /// Replaces derived lighting during a world-wide rebuild without publishing
    /// intermediate revisions. The world commits one revision after propagation
    /// has reached its final state.
    pub(crate) fn replace_lighting_untracked(&mut self, lighting: ChunkLighting) {
        self.lighting = lighting;
    }

    /// Updates a derived light cell without exposing a transient rebuild state
    /// as a persistable chunk revision.
    pub(crate) fn set_light_level_untracked(&mut self, sky: bool, index: usize, level: u8) -> bool {
        let channel = if sky {
            self.lighting.sky_mut()
        } else {
            self.lighting.block_mut()
        };
        if channel.get(index) == Some(level) {
            return false;
        }
        channel.set(index, level)
    }

    /// Invalidates derived light when a neighboring chunk or block topology
    /// changes. The validity bit is persisted, so advance the revision as well.
    pub(crate) fn invalidate_lighting(&mut self) -> bool {
        if !self.lighting_valid {
            return false;
        }
        self.lighting_valid = false;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Publishes one revision after a completed lighting rebuild changed data.
    pub(crate) fn mark_lighting_rebuilt(&mut self) {
        self.lighting_valid = true;
        self.revision = self.revision.wrapping_add(1);
    }

    pub const fn allocated_lighting_bytes(&self) -> usize {
        PACKED_LIGHT_BYTES * 2
    }

    /// Bytes reserved by the block vector, excluding allocator and struct overhead.
    pub fn allocated_block_bytes(&self) -> usize {
        self.blocks
            .capacity()
            .saturating_mul(std::mem::size_of::<Block>())
    }

    /// Current content revision, incremented only when a block value changes.
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether the current contents differ from the last acknowledged save.
    pub const fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    /// Acknowledge a saved snapshot without hiding edits made after that snapshot.
    pub fn mark_saved(&mut self, saved_revision: u64) -> bool {
        if saved_revision > self.revision || saved_revision <= self.saved_revision {
            return false;
        }
        self.saved_revision = saved_revision;
        true
    }

    /// Read using world X/Z coordinates; returns None outside this chunk or Y bounds.
    pub fn get_world(&self, x: i32, y: usize, z: i32) -> Option<Block> {
        if ChunkPosition::from_block(x, z) != self.position {
            return None;
        }
        let (local_x, local_z) = ChunkPosition::local_block(x, z);
        self.get(local_x, y, local_z)
    }

    /// Edit using world X/Z coordinates; returns false outside this chunk or Y bounds.
    pub fn set_world(&mut self, x: i32, y: usize, z: i32, block: Block) -> bool {
        if ChunkPosition::from_block(x, z) != self.position {
            return false;
        }
        let (local_x, local_z) = ChunkPosition::local_block(x, z);
        self.set(local_x, y, local_z, block)
    }

    pub fn get(&self, x: usize, y: usize, z: usize) -> Option<Block> {
        Self::index(x, y, z).map(|index| self.blocks[index])
    }

    pub fn set(&mut self, x: usize, y: usize, z: usize, block: Block) -> bool {
        if let Some(index) = Self::index(x, y, z) {
            if self.blocks[index] != block {
                self.blocks[index] = block;
                self.lighting_valid = false;
                self.revision = self.revision.wrapping_add(1);
            }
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
    fn lighting_edits_mark_chunk_dirty_for_persistence() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(!chunk.is_dirty());
        assert!(chunk.lighting_mut().sky_mut().set(9, 12));
        assert!(chunk.is_dirty());
        let revision = chunk.revision();
        assert!(chunk.mark_saved(revision));
        assert!(!chunk.is_dirty());
    }

    #[test]
    fn block_edits_invalidate_previously_valid_lighting() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        chunk.lighting_mut().sky_mut().set(0, 15);
        assert!(chunk.lighting_is_valid());
        assert!(chunk.set(0, 1, 0, Block::STONE));
        assert!(!chunk.lighting_is_valid());
    }

    #[test]
    fn edits_increment_revision_only_when_block_changes() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert_eq!(chunk.revision(), 0);
        assert!(!chunk.is_dirty());
        assert!(chunk.set(1, 2, 3, Block::STONE));
        assert_eq!(chunk.revision(), 1);
        assert!(chunk.is_dirty());
        assert!(chunk.set(1, 2, 3, Block::STONE));
        assert_eq!(chunk.revision(), 1);
        assert!(chunk.set(1, 2, 3, Block::DIRT));
        assert_eq!(chunk.revision(), 2);
    }

    #[test]
    fn stale_save_acknowledgement_keeps_newer_edits_dirty() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(0, 1, 0, Block::STONE));
        let snapshot = chunk.revision();
        assert!(chunk.set(0, 1, 0, Block::DIRT));
        assert!(chunk.mark_saved(snapshot));
        assert!(chunk.is_dirty());
        assert!(!chunk.mark_saved(chunk.revision() + 1));
        assert!(chunk.mark_saved(chunk.revision()));
        assert!(!chunk.is_dirty());
        assert!(!chunk.mark_saved(chunk.revision()));
    }

    #[test]
    fn world_coordinate_access_handles_negative_chunk_edges() {
        let mut chunk = Chunk::new(ChunkPosition { x: -1, z: -2 });
        assert!(chunk.set_world(-1, 4, -17, Block::GRASS));
        assert_eq!(chunk.get_world(-1, 4, -17), Some(Block::GRASS));
        assert_eq!(chunk.get_world(0, 4, -17), None);
        assert!(!chunk.set_world(-1, CHUNK_HEIGHT, -17, Block::STONE));
        assert_eq!(chunk.revision(), 1);
    }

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
