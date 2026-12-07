//! Versioned, platform-independent binary encoding for chunk contents.

use crate::chunk::{Chunk, ChunkPosition, CHUNK_DEPTH, CHUNK_HEIGHT, CHUNK_WIDTH};
use crate::Block;

pub const CHUNK_FORMAT_VERSION: u16 = 1;
pub const CHUNK_HEADER_SIZE: usize = 18;
pub const CHUNK_BLOCK_COUNT: usize = CHUNK_WIDTH * CHUNK_HEIGHT * CHUNK_DEPTH;
pub const CHUNK_ENCODED_SIZE: usize = CHUNK_HEADER_SIZE + CHUNK_BLOCK_COUNT * 2;
pub const MAX_STABLE_CHUNK_ENCODED_SIZE: usize = 2 * 1024 * 1024;
const CHUNK_MAGIC: &[u8; 4] = b"RSTC";
const STABLE_CHUNK_MAGIC: &[u8; 4] = b"RSCK";
const STABLE_CHUNK_HEADER_SIZE: usize = 20;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChunkCodecError {
    InvalidLength,
    InvalidMagic,
    UnsupportedVersion,
    InvalidBlockCount,
}

impl Chunk {
    /// Reads the coordinate header from either legacy numeric or stable-key chunk bytes.
    ///
    /// This checks the outer framing only. Stable-key dictionary validation and
    /// content resolution remain the responsibility of the stable codec.
    pub fn position_from_encoded_bytes(bytes: &[u8]) -> Result<ChunkPosition, ChunkCodecError> {
        if bytes.len() < CHUNK_HEADER_SIZE {
            return Err(ChunkCodecError::InvalidLength);
        }
        let stable = if &bytes[..4] == CHUNK_MAGIC {
            false
        } else if &bytes[..4] == STABLE_CHUNK_MAGIC {
            true
        } else {
            return Err(ChunkCodecError::InvalidMagic);
        };
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if version != CHUNK_FORMAT_VERSION {
            return Err(ChunkCodecError::UnsupportedVersion);
        }
        let position = ChunkPosition {
            x: i32::from_le_bytes(
                bytes[6..10]
                    .try_into()
                    .map_err(|_| ChunkCodecError::InvalidLength)?,
            ),
            z: i32::from_le_bytes(
                bytes[10..14]
                    .try_into()
                    .map_err(|_| ChunkCodecError::InvalidLength)?,
            ),
        };
        let count = u32::from_le_bytes(
            bytes[14..18]
                .try_into()
                .map_err(|_| ChunkCodecError::InvalidLength)?,
        ) as usize;
        if count != CHUNK_BLOCK_COUNT {
            return Err(ChunkCodecError::InvalidBlockCount);
        }
        if stable {
            let minimum = STABLE_CHUNK_HEADER_SIZE
                .checked_add(1)
                .and_then(|size| size.checked_add(CHUNK_BLOCK_COUNT * 2))
                .and_then(|size| size.checked_add(4))
                .ok_or(ChunkCodecError::InvalidLength)?;
            if bytes.len() < minimum || bytes.len() > MAX_STABLE_CHUNK_ENCODED_SIZE {
                return Err(ChunkCodecError::InvalidLength);
            }
        } else if bytes.len() != CHUNK_ENCODED_SIZE {
            return Err(ChunkCodecError::InvalidLength);
        }
        Ok(position)
    }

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
        if version != CHUNK_FORMAT_VERSION {
            return Err(ChunkCodecError::UnsupportedVersion);
        }

        let x = i32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]);
        let z = i32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]);
        let count = u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]) as usize;

        if count != CHUNK_BLOCK_COUNT {
            return Err(ChunkCodecError::InvalidBlockCount);
        }
        if bytes.len() != CHUNK_HEADER_SIZE + count * 2 {
            return Err(ChunkCodecError::InvalidLength);
        }

        let mut blocks = Vec::with_capacity(CHUNK_BLOCK_COUNT);
        for pair in bytes[CHUNK_HEADER_SIZE..].chunks_exact(2) {
            blocks.push(Block(u16::from_le_bytes([pair[0], pair[1]])));
        }

        Chunk::from_blocks(ChunkPosition { x, z }, blocks).ok_or(ChunkCodecError::InvalidBlockCount)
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
        assert!(chunk.set(15, 63, 15, Block(u16::MAX)));

        let decoded = Chunk::from_bytes(&chunk.to_bytes()).expect("valid chunk record");
        assert_eq!(decoded.get(0, 0, 0), Some(Block(0xBEEF)));
        assert_eq!(decoded.get(15, 63, 15), Some(Block(u16::MAX)));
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
}
