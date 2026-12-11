//! Versioned, platform-independent binary encoding for chunk contents.

use crate::chunk::{Chunk, ChunkPosition, CHUNK_DEPTH, CHUNK_HEIGHT, CHUNK_WIDTH};
use crate::Block;

pub const CHUNK_FORMAT_VERSION: u16 = 4;
pub const PREVIOUS_CHUNK_FORMAT_VERSION: u16 = 3;
pub const LEGACY_BLOCKS_CHUNK_FORMAT_VERSION: u16 = 2;
pub const LEGACY_CHUNK_FORMAT_VERSION: u16 = 1;
pub const LEGACY_CHUNK_HEIGHT: usize = 64;
pub const CHUNK_HEADER_SIZE: usize = 18;
pub const CHUNK_BLOCK_COUNT: usize = CHUNK_WIDTH * CHUNK_HEIGHT * CHUNK_DEPTH;
pub const CHUNK_ENCODED_SIZE: usize =
    CHUNK_HEADER_SIZE + CHUNK_BLOCK_COUNT * 2 + crate::PACKED_LIGHT_BYTES * 2 + 1;
pub const PREVIOUS_CHUNK_ENCODED_SIZE: usize = CHUNK_HEADER_SIZE + CHUNK_BLOCK_COUNT * 2;
pub const MAX_STABLE_CHUNK_ENCODED_SIZE: usize = 2 * 1024 * 1024;
pub const LEGACY_CHUNK_BLOCK_COUNT: usize = CHUNK_WIDTH * LEGACY_CHUNK_HEIGHT * CHUNK_DEPTH;
pub const LEGACY_CHUNK_ENCODED_SIZE: usize = CHUNK_HEADER_SIZE + LEGACY_CHUNK_BLOCK_COUNT * 2;
const CHUNK_MAGIC: &[u8; 4] = b"RSTC";
const STABLE_CHUNK_MAGIC: &[u8; 4] = b"RSCK";
const STABLE_CHUNK_VERSION: u16 = 3;
const PREVIOUS_STABLE_CHUNK_VERSION: u16 = 2;
const LEGACY_STABLE_CHUNK_VERSION: u16 = 1;
const STABLE_CHUNK_HEADER_SIZE: usize = 20;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChunkCodecError {
    InvalidLength,
    InvalidMagic,
    UnsupportedVersion,
    InvalidBlockCount,
    InvalidDictionary,
    InvalidDictionaryIndex,
    InvalidChecksum,
}

fn stable_chunk_checksum32(bytes: &[u8]) -> u32 {
    let mut hash = 0x811c9dc5u32;
    for byte in bytes {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(0x01000193);
    }
    hash
}

/// Validates stable-key chunk framing, sorted dictionary keys, and every packed index.
/// Full content-key resolution remains the responsibility of content-registry.
fn validate_stable_chunk_envelope(bytes: &[u8]) -> Result<(), ChunkCodecError> {
    if bytes.len() < STABLE_CHUNK_HEADER_SIZE + 1 + CHUNK_BLOCK_COUNT * 2 + 4
        || bytes.len() > MAX_STABLE_CHUNK_ENCODED_SIZE
    {
        return Err(ChunkCodecError::InvalidLength);
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    let dictionary_count = u16::from_le_bytes([bytes[18], bytes[19]]) as usize;
    if dictionary_count == 0 || dictionary_count > CHUNK_BLOCK_COUNT {
        return Err(ChunkCodecError::InvalidDictionary);
    }
    let payload_end = bytes.len() - 4;
    let stored_checksum = u32::from_le_bytes(
        bytes[payload_end..]
            .try_into()
            .map_err(|_| ChunkCodecError::InvalidLength)?,
    );
    if stable_chunk_checksum32(&bytes[..payload_end]) != stored_checksum {
        return Err(ChunkCodecError::InvalidChecksum);
    }

    let mut cursor = STABLE_CHUNK_HEADER_SIZE;
    let mut previous: Option<&[u8]> = None;
    for _ in 0..dictionary_count {
        let key_len = *bytes.get(cursor).ok_or(ChunkCodecError::InvalidLength)? as usize;
        cursor += 1;
        if key_len == 0
            || key_len > 96
            || cursor
                .checked_add(key_len)
                .map_or(true, |end| end > payload_end)
        {
            return Err(ChunkCodecError::InvalidDictionary);
        }
        let key = &bytes[cursor..cursor + key_len];
        let mut separators = key.iter().enumerate().filter(|(_, byte)| **byte == b':');
        let Some((separator, _)) = separators.next() else {
            return Err(ChunkCodecError::InvalidDictionary);
        };
        if separators.next().is_some()
            || separator == 0
            || separator + 1 >= key.len()
            || !key.iter().enumerate().all(|(index, byte)| {
                index == separator
                    || byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || *byte == b'_'
                    || *byte == b'-'
                    || *byte == b'.'
            })
            || previous.is_some_and(|prior| prior >= key)
        {
            return Err(ChunkCodecError::InvalidDictionary);
        }
        previous = Some(key);
        cursor += key_len;
    }

    let index_bytes = CHUNK_BLOCK_COUNT
        .checked_mul(2)
        .ok_or(ChunkCodecError::InvalidLength)?;
    let light_bytes = if version >= PREVIOUS_STABLE_CHUNK_VERSION {
        crate::PACKED_LIGHT_BYTES * 2
    } else if version == LEGACY_STABLE_CHUNK_VERSION {
        0
    } else {
        return Err(ChunkCodecError::UnsupportedVersion);
    };
    let validity_bytes = usize::from(version == STABLE_CHUNK_VERSION);
    if cursor
        .checked_add(index_bytes)
        .and_then(|end| end.checked_add(light_bytes))
        .and_then(|end| end.checked_add(validity_bytes))
        != Some(payload_end)
    {
        return Err(ChunkCodecError::InvalidLength);
    }
    let mut used = vec![false; dictionary_count];
    for pair in bytes[cursor..cursor + index_bytes].chunks_exact(2) {
        let index = u16::from_le_bytes([pair[0], pair[1]]) as usize;
        let slot = used
            .get_mut(index)
            .ok_or(ChunkCodecError::InvalidDictionaryIndex)?;
        *slot = true;
    }
    if used.iter().any(|used| !used) {
        return Err(ChunkCodecError::InvalidDictionary);
    }
    Ok(())
}

impl Chunk {
    /// Reads and validates the coordinate envelope of legacy or stable-key chunk bytes.
    /// Stable content-key resolution remains in content-registry.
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
        if stable {
            if count != CHUNK_BLOCK_COUNT {
                return Err(ChunkCodecError::InvalidBlockCount);
            }
            if version != STABLE_CHUNK_VERSION
                && version != PREVIOUS_STABLE_CHUNK_VERSION
                && version != LEGACY_STABLE_CHUNK_VERSION
            {
                return Err(ChunkCodecError::UnsupportedVersion);
            }
            validate_stable_chunk_envelope(bytes)?;
        } else {
            let expected = match version {
                LEGACY_CHUNK_FORMAT_VERSION => LEGACY_CHUNK_BLOCK_COUNT,
                LEGACY_BLOCKS_CHUNK_FORMAT_VERSION
                | PREVIOUS_CHUNK_FORMAT_VERSION
                | CHUNK_FORMAT_VERSION => CHUNK_BLOCK_COUNT,
                _ => return Err(ChunkCodecError::UnsupportedVersion),
            };
            let expected_length = CHUNK_HEADER_SIZE
                + expected * 2
                + if version >= PREVIOUS_CHUNK_FORMAT_VERSION {
                    crate::PACKED_LIGHT_BYTES * 2
                } else {
                    0
                }
                + usize::from(version == CHUNK_FORMAT_VERSION);
            if count != expected || bytes.len() != expected_length {
                return Err(if count != expected {
                    ChunkCodecError::InvalidBlockCount
                } else {
                    ChunkCodecError::InvalidLength
                });
            }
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
        bytes.extend_from_slice(self.lighting().sky().as_bytes());
        bytes.extend_from_slice(self.lighting().block().as_bytes());
        bytes.push(u8::from(self.lighting_is_valid()));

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
            LEGACY_BLOCKS_CHUNK_FORMAT_VERSION
            | PREVIOUS_CHUNK_FORMAT_VERSION
            | CHUNK_FORMAT_VERSION => CHUNK_BLOCK_COUNT,
            _ => return Err(ChunkCodecError::UnsupportedVersion),
        };

        let x = i32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]);
        let z = i32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]);
        let count = u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]) as usize;

        if count != expected_count {
            return Err(ChunkCodecError::InvalidBlockCount);
        }
        let expected_length = CHUNK_HEADER_SIZE
            + expected_count * 2
            + if version >= PREVIOUS_CHUNK_FORMAT_VERSION {
                crate::PACKED_LIGHT_BYTES * 2
            } else {
                0
            }
            + usize::from(version == CHUNK_FORMAT_VERSION);
        if bytes.len() != expected_length {
            return Err(ChunkCodecError::InvalidLength);
        }

        // Version 1 stored only the lower 64 blocks. Preserve every legacy
        // voxel and initialize the newly available vertical range to air.
        let mut blocks = vec![Block::AIR; CHUNK_BLOCK_COUNT];
        for (index, pair) in bytes[CHUNK_HEADER_SIZE..CHUNK_HEADER_SIZE + expected_count * 2]
            .chunks_exact(2)
            .enumerate()
        {
            blocks[index] = Block(u16::from_le_bytes([pair[0], pair[1]]));
        }

        let lighting = if version >= PREVIOUS_CHUNK_FORMAT_VERSION {
            let light_start = CHUNK_HEADER_SIZE + expected_count * 2;
            let sky_end = light_start + crate::PACKED_LIGHT_BYTES;
            let block_end = sky_end + crate::PACKED_LIGHT_BYTES;
            let sky = crate::PackedLightArray::from_bytes(bytes[light_start..sky_end].to_vec())
                .map_err(|_| ChunkCodecError::InvalidLength)?;
            let block = crate::PackedLightArray::from_bytes(bytes[sky_end..block_end].to_vec())
                .map_err(|_| ChunkCodecError::InvalidLength)?;
            crate::ChunkLighting::from_channels(sky, block)
        } else {
            crate::ChunkLighting::default()
        };
        let lighting_valid = version == CHUNK_FORMAT_VERSION
            && bytes[expected_length - 1] == 1;
        if version == CHUNK_FORMAT_VERSION && bytes[expected_length - 1] > 1 {
            return Err(ChunkCodecError::InvalidLength);
        }
        Chunk::from_blocks_with_lighting_validity(
            ChunkPosition { x, z },
            blocks,
            lighting,
            lighting_valid,
        )
        .ok_or(ChunkCodecError::InvalidBlockCount)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lighting_round_trips_in_current_numeric_chunk_format() {
        let mut chunk = Chunk::new(ChunkPosition { x: -3, z: 8 });
        chunk.lighting_mut().sky_mut().set(17, 13);
        chunk.lighting_mut().block_mut().set(17, 6);
        let bytes = chunk.to_bytes();
        assert_eq!(bytes.len(), CHUNK_ENCODED_SIZE);
        let decoded = Chunk::from_bytes(&bytes).expect("valid light-bearing chunk");
        assert_eq!(decoded.lighting().sky().get(17), Some(13));
        assert_eq!(decoded.lighting().block().get(17), Some(6));
        assert!(decoded.lighting_is_valid());
        assert!(!decoded.is_dirty());
    }

    #[test]
    fn previous_numeric_v2_chunk_migrates_with_empty_light_channels_and_invalid_lighting() {
        let mut bytes = vec![0_u8; PREVIOUS_CHUNK_ENCODED_SIZE];
        bytes[0..4].copy_from_slice(CHUNK_MAGIC);
        bytes[4..6].copy_from_slice(&LEGACY_BLOCKS_CHUNK_FORMAT_VERSION.to_le_bytes());
        bytes[14..18].copy_from_slice(&(CHUNK_BLOCK_COUNT as u32).to_le_bytes());
        let decoded = Chunk::from_bytes(&bytes).expect("valid previous chunk");
        assert_eq!(decoded.lighting().sky().get(0), Some(0));
        assert_eq!(decoded.lighting().block().get(0), Some(0));
        assert!(!decoded.lighting_is_valid());
        assert!(!decoded.is_dirty());
    }

    #[test]
    fn numeric_v3_light_channels_migrate_as_uninitialized() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        chunk.lighting_mut().sky_mut().set(31, 12);
        let mut bytes = chunk.to_bytes();
        bytes.pop();
        bytes[4..6].copy_from_slice(&PREVIOUS_CHUNK_FORMAT_VERSION.to_le_bytes());
        let decoded = Chunk::from_bytes(&bytes).expect("valid v3 light-bearing chunk");
        assert_eq!(decoded.lighting().sky().get(31), Some(12));
        assert!(!decoded.lighting_is_valid());
    }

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
