//! Versioned, platform-independent binary encoding for chunk contents.

use crate::chunk::{Chunk, ChunkPosition, CHUNK_DEPTH, CHUNK_HEIGHT, CHUNK_WIDTH};
use crate::Block;

pub const CHUNK_FORMAT_VERSION: u16 = 2;
pub const LEGACY_CHUNK_FORMAT_VERSION: u16 = 1;
pub const LEGACY_CHUNK_HEIGHT: usize = 64;
pub const CHUNK_HEADER_SIZE: usize = 18;
pub const CHUNK_BLOCK_COUNT: usize = CHUNK_WIDTH * CHUNK_HEIGHT * CHUNK_DEPTH;
pub const CHUNK_ENCODED_SIZE: usize = CHUNK_HEADER_SIZE + CHUNK_BLOCK_COUNT * 2;
pub const LEGACY_CHUNK_BLOCK_COUNT: usize = CHUNK_WIDTH * LEGACY_CHUNK_HEIGHT * CHUNK_DEPTH;
pub const LEGACY_CHUNK_ENCODED_SIZE: usize = CHUNK_HEADER_SIZE + LEGACY_CHUNK_BLOCK_COUNT * 2;
const CHUNK_MAGIC: &[u8; 4] = b"RSTC";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChunkCodecError {
    InvalidLength,
    InvalidMagic,
    UnsupportedVersion,
    InvalidBlockCount,
}

impl Chunk {
    /// Encodes this chunk without performing file I/O or changing its revision.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(CHUNK_ENCODED_SIZE);
        bytes.extend_from_slice(CHUNK_MAGIC);
        bytes.extend_from_slice(&CHUNK_FORMAT_VERSION.to_le_bytes());
        bytes.extend_from_slice(&self.position().x.to_le_bytes());
        bytes.extend_from_slice(&self.position().z.to_le_bytes());
        bytes.extend_from_slice(&(CHUNK_BLOCK_COUNT as u32).to_le_bytes());

        for block in self.blocks() {
            bytes.extend_from_slice(&block.0.to_le_bytes());
        }

        bytes
    }

    /// Decodes a complete chunk record. Unknown block IDs are preserved verbatim.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ChunkCodecError> {
        if bytes.len() < CHUNK_HEADER_SIZE {
            return Err(ChunkCodecError::InvalidLength);
        }
        if &bytes[0..4] != CHUNK_MAGIC {
            return Err(ChunkCodecError::InvalidMagic);
        }

        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        let expected_count = match version {
            LEGACY_CHUNK_FORMAT_VERSION => LEGACY_CHUNK_BLOCK_COUNT,
            CHUNK_FORMAT_VERSION => CHUNK_BLOCK_COUNT,
            _ => return Err(ChunkCodecError::UnsupportedVersion),
        };

        let x = i32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]);
        let z = i32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]);
        let count = u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]) as usize;

        if count != expected_count {
            return Err(ChunkCodecError::InvalidBlockCount);
        }
        if bytes.len() != CHUNK_HEADER_SIZE + expected_count * 2 {
            return Err(ChunkCodecError::InvalidLength);
        }

        // Version 1 stored only the lower 64 blocks. Preserve every legacy
        // voxel and initialize the newly available vertical range to air.
        let mut blocks = vec![Block::AIR; CHUNK_BLOCK_COUNT];
        for (index, pair) in bytes[CHUNK_HEADER_SIZE..].chunks_exact(2).enumerate() {
            blocks[index] = Block(u16::from_le_bytes([pair[0], pair[1]]));
        }

        Chunk::from_serialized_blocks(ChunkPosition { x, z }, blocks)
            .ok_or(ChunkCodecError::InvalidBlockCount)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_preserves_position_and_all_block_values() {
        let mut chunk = Chunk::new(ChunkPosition { x: -12, z: 34 });
        for y in 0..CHUNK_HEIGHT {
            for z in 0..CHUNK_DEPTH {
                for x in 0..CHUNK_WIDTH {
                    let value = ((x + z * 17 + y * 257) % (u16::MAX as usize + 1)) as u16;
                    assert!(chunk.set(x, y, z, Block(value)));
                }
            }
        }

        let decoded = Chunk::from_bytes(&chunk.to_bytes()).expect("valid chunk record");
        assert_eq!(decoded.position(), chunk.position());
        for y in 0..CHUNK_HEIGHT {
            for z in 0..CHUNK_DEPTH {
                for x in 0..CHUNK_WIDTH {
                    assert_eq!(decoded.get(x, y, z), chunk.get(x, y, z));
                }
            }
        }
        assert!(!decoded.is_dirty());
    }

    #[test]
    fn encoded_record_has_fixed_expected_size_and_header() {
        let chunk = Chunk::new(ChunkPosition { x: 2, z: -3 });
        let bytes = chunk.to_bytes();
        assert_eq!(bytes.len(), CHUNK_ENCODED_SIZE);
        assert_eq!(&bytes[0..4], b"RSTC");
        assert_eq!(
            u16::from_le_bytes([bytes[4], bytes[5]]),
            CHUNK_FORMAT_VERSION
        );
        assert_eq!(
            i32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]),
            2
        );
        assert_eq!(
            i32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]),
            -3
        );
        assert_eq!(
            u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]) as usize,
            CHUNK_BLOCK_COUNT
        );
    }

    #[test]
    fn rejects_truncated_and_extended_records() {
        let bytes = Chunk::new(ChunkPosition::default()).to_bytes();
        assert!(matches!(
            Chunk::from_bytes(&bytes[..bytes.len() - 1]),
            Err(ChunkCodecError::InvalidLength)
        ));
        let mut extended = bytes;
        extended.push(0);
        assert!(matches!(
            Chunk::from_bytes(&extended),
            Err(ChunkCodecError::InvalidLength)
        ));
    }

    #[test]
    fn rejects_invalid_magic_and_unknown_version() {
        let mut bytes = Chunk::new(ChunkPosition::default()).to_bytes();
        bytes[0] = b'X';
        assert!(matches!(
            Chunk::from_bytes(&bytes),
            Err(ChunkCodecError::InvalidMagic)
        ));

        let mut bytes = Chunk::new(ChunkPosition::default()).to_bytes();
        bytes[4] = 99;
        assert!(matches!(
            Chunk::from_bytes(&bytes),
            Err(ChunkCodecError::UnsupportedVersion)
        ));
    }

    #[test]
    fn rejects_incorrect_block_count() {
        let mut bytes = Chunk::new(ChunkPosition::default()).to_bytes();
        bytes[14..18].copy_from_slice(&1_u32.to_le_bytes());
        assert!(matches!(
            Chunk::from_bytes(&bytes),
            Err(ChunkCodecError::InvalidBlockCount)
        ));
    }

    #[test]
    fn preserves_unregistered_block_ids() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(0, 0, 0, Block(0xBEEF)));
        assert!(chunk.set(15, 255, 15, Block(u16::MAX)));

        let decoded = Chunk::from_bytes(&chunk.to_bytes()).expect("valid chunk record");
        assert_eq!(decoded.get(0, 0, 0), Some(Block(0xBEEF)));
        assert_eq!(decoded.get(15, 255, 15), Some(Block(u16::MAX)));
    }

    #[test]
    fn encoding_does_not_change_source_revision() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(1, 1, 1, Block::STONE));
        let revision = chunk.revision();
        let _ = chunk.to_bytes();
        assert_eq!(chunk.revision(), revision);
        assert!(chunk.is_dirty());
    }
    #[test]
    fn legacy_v1_chunk_migrates_64_layers_and_fills_new_height_with_air() {
        let position = ChunkPosition { x: -4, z: 9 };
        let mut bytes = vec![0_u8; LEGACY_CHUNK_ENCODED_SIZE];
        bytes[0..4].copy_from_slice(b"RSTC");
        bytes[4..6].copy_from_slice(&LEGACY_CHUNK_FORMAT_VERSION.to_le_bytes());
        bytes[6..10].copy_from_slice(&position.x.to_le_bytes());
        bytes[10..14].copy_from_slice(&position.z.to_le_bytes());
        bytes[14..18].copy_from_slice(&(LEGACY_CHUNK_BLOCK_COUNT as u32).to_le_bytes());

        let legacy_index = (63 * CHUNK_DEPTH + 15) * CHUNK_WIDTH + 14;
        let offset = CHUNK_HEADER_SIZE + legacy_index * 2;
        bytes[offset..offset + 2].copy_from_slice(&Block::OAK_LOG.0.to_le_bytes());

        let migrated = Chunk::from_bytes(&bytes).expect("valid legacy v1 chunk");
        assert_eq!(migrated.position(), position);
        assert_eq!(migrated.get(14, 63, 15), Some(Block::OAK_LOG));
        assert_eq!(migrated.get(14, 64, 15), Some(Block::AIR));
        assert_eq!(migrated.get(14, 255, 15), Some(Block::AIR));
        assert!(!migrated.is_dirty());

        let upgraded = migrated.to_bytes();
        assert_eq!(upgraded.len(), CHUNK_ENCODED_SIZE);
        assert_eq!(
            u16::from_le_bytes([upgraded[4], upgraded[5]]),
            CHUNK_FORMAT_VERSION
        );
    }

}
