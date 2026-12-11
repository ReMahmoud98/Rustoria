//! Compact, allocation-bounded light storage primitives for voxel chunks.
//!
//! Each cell stores a 4-bit light level (0..=15). Two cells share one byte,
//! so a complete 16x256x16 light channel occupies 32 KiB. The arrays are
//! deliberately independent of Chunk for now: persistence integration must
//! version both legacy numeric and stable-key chunk codecs together.

#![forbid(unsafe_code)]

use std::collections::VecDeque;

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

/// Per-block optical properties consumed by the chunk light solvers.
/// Opacity and emission are both clamped to the supported 0..=15 light range.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LightBlockProperties {
    pub opacity: u8,
    pub emission: u8,
}

impl LightBlockProperties {
    /// Conservative optical defaults for the built-in world block IDs.
    /// Unknown IDs are treated as opaque until their content definition supplies
    /// explicit optical properties through World::rebuild_lighting_with.
    pub const fn for_builtin_block(block: crate::Block) -> Self {
        match block {
            crate::Block::AIR => Self::new(0, 0),
            crate::Block::WATER => Self::new(2, 0),
            crate::Block::OAK_LEAVES
            | crate::Block::SPRUCE_LEAVES
            | crate::Block::ACACIA_LEAVES => Self::new(1, 0),
            _ => Self::new(LIGHT_LEVEL_MAX, 0),
        }
    }

    pub const AIR: Self = Self {
        opacity: 0,
        emission: 0,
    };

    pub const OPAQUE: Self = Self {
        opacity: LIGHT_LEVEL_MAX,
        emission: 0,
    };

    pub const fn new(opacity: u8, emission: u8) -> Self {
        Self {
            opacity: if opacity > LIGHT_LEVEL_MAX {
                LIGHT_LEVEL_MAX
            } else {
                opacity
            },
            emission: if emission > LIGHT_LEVEL_MAX {
                LIGHT_LEVEL_MAX
            } else {
                emission
            },
        }
    }
}

/// Rebuilds block light from block-emission sources and propagates within this
/// chunk. The caller supplies authoritative opacity/emission for each linear
/// block index. Cross-chunk boundary exchange is intentionally owned by the
/// world-level lighting scheduler, not this bounded chunk primitive.
///
/// Returns the number of cells that remain lit after the rebuild.
pub fn rebuild_block_light<F>(light: &mut PackedLightArray, mut properties: F) -> usize
where
    F: FnMut(usize) -> LightBlockProperties,
{
    let _ = light.fill(0);
    for index in 0..LIGHT_CELL_COUNT {
        let emission = properties(index).emission.min(LIGHT_LEVEL_MAX);
        if emission > 0 {
            let _ = light.set(index, emission);
        }
    }
    propagate_light(light, &mut properties);
    count_lit_cells(light)
}

/// Rebuilds direct sky exposure from the top of the chunk, then diffuses the
/// resulting light through non-opaque cells. Opacity zero preserves direct
/// sunlight; partial opacity attenuates it; opacity 15 blocks the direct ray.
///
/// Returns the number of cells that remain lit after the rebuild.
pub fn rebuild_sky_light<F>(light: &mut PackedLightArray, mut opacity: F) -> usize
where
    F: FnMut(usize) -> u8,
{
    let _ = light.fill(0);
    for z in 0..CHUNK_DEPTH {
        for x in 0..CHUNK_WIDTH {
            let mut level = LIGHT_LEVEL_MAX;
            for y in (0..CHUNK_HEIGHT).rev() {
                let index = PackedLightArray::index(x, y, z)
                    .expect("bounded chunk coordinates produce a valid light index");
                let block_opacity = opacity(index).min(LIGHT_LEVEL_MAX);
                if block_opacity >= LIGHT_LEVEL_MAX {
                    level = 0;
                } else if block_opacity > 0 {
                    level = level.saturating_sub(block_opacity);
                }
                let _ = light.set(index, level);
            }
        }
    }
    propagate_light(light, &mut |index| LightBlockProperties {
        opacity: opacity(index).min(LIGHT_LEVEL_MAX),
        emission: 0,
    });
    count_lit_cells(light)
}

fn propagate_light<F>(light: &mut PackedLightArray, properties: &mut F)
where
    F: FnMut(usize) -> LightBlockProperties,
{
    // At most one queue entry per cell is resident at a time. This bounds the
    // temporary frontier to one byte-index per voxel plus the membership map.
    let mut queue = VecDeque::with_capacity(LIGHT_CELL_COUNT.min(4096));
    let mut queued = vec![false; LIGHT_CELL_COUNT];
    for (index, is_queued) in queued.iter_mut().enumerate() {
        if light.get(index).unwrap_or(0) > 0 {
            queue.push_back(index);
            *is_queued = true;
        }
    }

    while let Some(index) = queue.pop_front() {
        queued[index] = false;
        let current = light.get(index).unwrap_or(0);
        if current <= 1 {
            continue;
        }
        let x = index % CHUNK_WIDTH;
        let z = (index / CHUNK_WIDTH) % CHUNK_DEPTH;
        let y = index / (CHUNK_WIDTH * CHUNK_DEPTH);
        let neighbors = [
            (x > 0).then(|| index - 1),
            (x + 1 < CHUNK_WIDTH).then(|| index + 1),
            (y > 0).then(|| index - CHUNK_WIDTH * CHUNK_DEPTH),
            (y + 1 < CHUNK_HEIGHT).then(|| index + CHUNK_WIDTH * CHUNK_DEPTH),
            (z > 0).then(|| index - CHUNK_WIDTH),
            (z + 1 < CHUNK_DEPTH).then(|| index + CHUNK_WIDTH),
        ];

        for neighbor in neighbors.into_iter().flatten() {
            let target = properties(neighbor);
            let opacity = target.opacity.min(LIGHT_LEVEL_MAX);
            if opacity >= LIGHT_LEVEL_MAX {
                continue;
            }
            let candidate = current.saturating_sub(opacity.max(1));
            if candidate > light.get(neighbor).unwrap_or(0) {
                let _ = light.set(neighbor, candidate);
                if !queued[neighbor] {
                    queue.push_back(neighbor);
                    queued[neighbor] = true;
                }
            }
        }
    }
}

fn count_lit_cells(light: &PackedLightArray) -> usize {
    (0..LIGHT_CELL_COUNT)
        .filter(|index| light.get(*index).is_some_and(|level| level > 0))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_water_attenuates_light_without_emitting() {
        assert_eq!(
            LightBlockProperties::for_builtin_block(crate::Block::WATER),
            LightBlockProperties::new(2, 0)
        );
    }

    #[test]
    fn block_light_rebuilds_from_emission_and_respects_opaque_blocks() {
        let mut light = PackedLightArray::default();
        let source = PackedLightArray::index(8, 100, 8).unwrap();
        let wall = PackedLightArray::index(9, 100, 8).unwrap();
        let beyond_wall = PackedLightArray::index(10, 100, 8).unwrap();
        let lit = rebuild_block_light(&mut light, |index| {
            if index == source {
                LightBlockProperties::new(0, 15)
            } else if index == wall {
                LightBlockProperties::OPAQUE
            } else {
                LightBlockProperties::AIR
            }
        });
        assert!(lit > 1);
        assert_eq!(light.get(source), Some(15));
        assert_eq!(
            light.get(PackedLightArray::index(8, 100, 9).unwrap()),
            Some(14)
        );
        assert_eq!(light.get(wall), Some(0));
        assert_eq!(light.get(beyond_wall), Some(11));
    }

    #[test]
    fn block_light_rebuild_clears_stale_light_when_source_is_removed() {
        let mut light = PackedLightArray::default();
        let source = PackedLightArray::index(4, 40, 4).unwrap();
        rebuild_block_light(&mut light, |index| {
            if index == source {
                LightBlockProperties::new(0, 12)
            } else {
                LightBlockProperties::AIR
            }
        });
        assert!(
            light
                .get(PackedLightArray::index(5, 40, 4).unwrap())
                .unwrap()
                > 0
        );
        assert_eq!(
            rebuild_block_light(&mut light, |_| LightBlockProperties::AIR),
            0
        );
        assert_eq!(light.get(source), Some(0));
    }

    #[test]
    fn sky_light_preserves_open_columns_and_attenuates_through_partial_opacity() {
        let mut light = PackedLightArray::default();
        let leaves = PackedLightArray::index(3, 200, 3).unwrap();
        let open_air = PackedLightArray::index(4, 100, 3).unwrap();
        let under_leaves = PackedLightArray::index(3, 199, 3).unwrap();
        let lit = rebuild_sky_light(&mut light, |index| if index == leaves { 2 } else { 0 });
        assert!(lit > 0);
        assert_eq!(light.get(open_air), Some(15));
        assert_eq!(light.get(leaves), Some(13));
        assert!(light.get(under_leaves).unwrap() < 15);
    }

    #[test]
    fn light_propagation_is_confined_to_chunk_bounds() {
        let mut light = PackedLightArray::default();
        let source = PackedLightArray::index(0, 0, 0).unwrap();
        rebuild_block_light(&mut light, |index| {
            if index == source {
                LightBlockProperties::new(0, 1)
            } else {
                LightBlockProperties::AIR
            }
        });
        assert_eq!(light.get(source), Some(1));
        assert_eq!(
            light.get(PackedLightArray::index(15, 255, 15).unwrap()),
            Some(0)
        );
    }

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
