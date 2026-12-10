//! Compact, allocation-bounded light storage primitives for voxel chunks.
//!
//! Each cell stores a 4-bit light level (0..=15). Two cells share one byte,
//! so a complete 16x256x16 light channel occupies 32 KiB. The arrays are
//! deliberately independent of Chunk for now: persistence integration must
//! version both legacy numeric and stable-key chunk codecs together.

#![forbid(unsafe_code)]

use crate::{CHUNK_DEPTH, CHUNK_HEIGHT, CHUNK_WIDTH};

pub const LIGHT_LEVEL_MAX: u8 = 15;
pub const LIGHT_CELL_COUNT: usize = CHUNK_WIDTH * CHUNK_HEIGHT * CHUNK_DEPTH;
pub const PACKED_LIGHT_BYTES: usize = LIGHT_CELL_COUNT / 2;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PackedLightError {
    InvalidLength { found: usize, expected: usize },
}

/// A packed 4-bit light channel for one complete chunk.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PackedLightArray {
    bytes: Vec<u8>,
}

impl Default for PackedLightArray {
    fn default() -> Self {
        Self::new(0)
    }
}

impl PackedLightArray {
    /// Creates a channel initialized to a uniform level, clamped to 0..=15.
    pub fn new(level: u8) -> Self {
        let nibble = level.min(LIGHT_LEVEL_MAX);
        let packed = nibble | (nibble << 4);
        Self {
            bytes: vec![packed; PACKED_LIGHT_BYTES],
        }
    }

    /// Reconstructs a channel from its exact packed representation.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, PackedLightError> {
        if bytes.len() != PACKED_LIGHT_BYTES {
            return Err(PackedLightError::InvalidLength {
                found: bytes.len(),
                expected: PACKED_LIGHT_BYTES,
            });
        }
        Ok(Self { bytes })
    }

    /// Returns a cell's light level, or None when the linear index is out of bounds.
    pub fn get(&self, index: usize) -> Option<u8> {
        if index >= LIGHT_CELL_COUNT {
            return None;
        }
        let packed = self.bytes[index / 2];
        Some(if index & 1 == 0 {
            packed & 0x0f
        } else {
            packed >> 4
        })
    }

    /// Sets a cell only when both its index and level are valid.
    pub fn set(&mut self, index: usize, level: u8) -> bool {
        if index >= LIGHT_CELL_COUNT || level > LIGHT_LEVEL_MAX {
            return false;
        }
        let byte = &mut self.bytes[index / 2];
        if index & 1 == 0 {
            *byte = (*byte & 0xf0) | level;
        } else {
            *byte = (*byte & 0x0f) | (level << 4);
        }
        true
    }

    /// Fills the complete channel with one validated level.
    pub fn fill(&mut self, level: u8) -> bool {
        if level > LIGHT_LEVEL_MAX {
            return false;
        }
        self.bytes.fill(level | (level << 4));
        true
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub const fn allocated_bytes(&self) -> usize {
        PACKED_LIGHT_BYTES
    }

    /// Maps local chunk coordinates to the same Y/Z/X ordering used by block storage.
    pub const fn index(x: usize, y: usize, z: usize) -> Option<usize> {
        if x >= CHUNK_WIDTH || y >= CHUNK_HEIGHT || z >= CHUNK_DEPTH {
            return None;
        }
        Some((y * CHUNK_DEPTH + z) * CHUNK_WIDTH + x)
    }

    pub fn get_at(&self, x: usize, y: usize, z: usize) -> Option<u8> {
        Self::index(x, y, z).and_then(|index| self.get(index))
    }

    pub fn set_at(&mut self, x: usize, y: usize, z: usize, level: u8) -> bool {
        Self::index(x, y, z).is_some_and(|index| self.set(index, level))
    }
}

/// Independent sky-light and block-light channels for one chunk.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ChunkLighting {
    sky: PackedLightArray,
    block: PackedLightArray,
}

impl ChunkLighting {
    pub fn new(sky_level: u8, block_level: u8) -> Self {
        Self {
            sky: PackedLightArray::new(sky_level),
            block: PackedLightArray::new(block_level),
        }
    }

    pub fn from_channels(sky: PackedLightArray, block: PackedLightArray) -> Self {
        Self { sky, block }
    }

    pub fn sky(&self) -> &PackedLightArray {
        &self.sky
    }

    pub fn sky_mut(&mut self) -> &mut PackedLightArray {
        &mut self.sky
    }

    pub fn block(&self) -> &PackedLightArray {
        &self.block
    }

    pub fn block_mut(&mut self) -> &mut PackedLightArray {
        &mut self.block
    }

    pub const fn allocated_bytes(&self) -> usize {
        PACKED_LIGHT_BYTES * 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_array_round_trips_even_and_odd_nibbles() {
        let mut light = PackedLightArray::default();
        assert!(light.set(0, 3));
        assert!(light.set(1, 14));
        assert!(light.set(2, 9));
        assert_eq!(light.get(0), Some(3));
        assert_eq!(light.get(1), Some(14));
        assert_eq!(light.get(2), Some(9));
        assert_eq!(light.as_bytes()[0], 0xe3);
        assert_eq!(light.as_bytes()[1] & 0x0f, 9);
    }

    #[test]
    fn packed_array_has_exact_chunk_memory_budget() {
        let light = PackedLightArray::default();
        assert_eq!(light.allocated_bytes(), 32 * 1024);
        assert_eq!(light.as_bytes().len(), PACKED_LIGHT_BYTES);
        assert_eq!(ChunkLighting::default().allocated_bytes(), 64 * 1024);
    }

    #[test]
    fn invalid_indices_and_levels_are_rejected_without_mutation() {
        let mut light = PackedLightArray::default();
        assert!(!light.set(LIGHT_CELL_COUNT, 1));
        assert!(!light.set(0, 16));
        assert_eq!(light.get(0), Some(0));
        assert_eq!(light.get(LIGHT_CELL_COUNT), None);
    }

    #[test]
    fn fill_and_byte_round_trip_preserve_all_levels() {
        let mut light = PackedLightArray::default();
        assert!(light.fill(11));
        assert!(light.as_bytes().iter().all(|byte| *byte == 0xbb));
        let restored = PackedLightArray::from_bytes(light.as_bytes().to_vec()).unwrap();
        assert_eq!(restored, light);
        assert!(matches!(
            PackedLightArray::from_bytes(vec![0; PACKED_LIGHT_BYTES - 1]),
            Err(PackedLightError::InvalidLength { .. })
        ));
    }

    #[test]
    fn coordinate_mapping_matches_chunk_block_order_and_bounds() {
        let mut light = PackedLightArray::default();
        assert!(light.set_at(15, 255, 15, 7));
        assert_eq!(light.get_at(15, 255, 15), Some(7));
        assert_eq!(light.get(LIGHT_CELL_COUNT - 1), Some(7));
        assert!(!light.set_at(16, 0, 0, 1));
        assert!(!light.set_at(0, CHUNK_HEIGHT, 0, 1));
    }

    #[test]
    fn channels_are_independent() {
        let mut lighting = ChunkLighting::new(15, 0);
        assert_eq!(lighting.sky().get(42), Some(15));
        assert_eq!(lighting.block().get(42), Some(0));
        assert!(lighting.block_mut().set(42, 12));
        assert_eq!(lighting.sky().get(42), Some(15));
        assert_eq!(lighting.block().get(42), Some(12));
    }
}
