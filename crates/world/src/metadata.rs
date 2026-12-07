//! Versioned metadata for a saved Rustoria world.
//!
//! This module defines a stable byte representation only. File I/O and atomic
//! persistence are deliberately owned by a later storage layer.

use crate::{
    TerrainConfig, TerrainConfigError, TerrainGenerator, LEGACY_TERRAIN_ALGORITHM_VERSION,
    TERRAIN_ALGORITHM_VERSION,
};

pub const WORLD_METADATA_SIZE: usize = 19;
pub const WORLD_FORMAT_VERSION: u16 = 1;
const MAGIC: [u8; 4] = *b"RSTW";

/// Metadata required to recreate the world's terrain generator.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorldMetadata {
    pub seed: u64,
    pub terrain_config: TerrainConfig,
    pub terrain_algorithm_version: u16,
}

impl WorldMetadata {
    pub fn new(seed: u64, terrain_config: TerrainConfig) -> Result<Self, WorldMetadataError> {
        Self::new_with_algorithm_version(seed, terrain_config, TERRAIN_ALGORITHM_VERSION)
    }

    pub fn new_with_algorithm_version(
        seed: u64,
        terrain_config: TerrainConfig,
        terrain_algorithm_version: u16,
    ) -> Result<Self, WorldMetadataError> {
        TerrainGenerator::with_config_and_version(
            seed,
            terrain_config,
            terrain_algorithm_version,
        )
        .map_err(WorldMetadataError::InvalidTerrainConfig)?;
        Ok(Self {
            seed,
            terrain_config,
            terrain_algorithm_version,
        })
    }

    pub fn default_for_seed(seed: u64) -> Self {
        Self {
            seed,
            terrain_config: TerrainConfig::default(),
            terrain_algorithm_version: TERRAIN_ALGORITHM_VERSION,
        }
    }

    /// Encodes metadata as a fixed-size, little-endian byte record.
    pub fn to_bytes(self) -> [u8; WORLD_METADATA_SIZE] {
        let mut bytes = [0; WORLD_METADATA_SIZE];
        bytes[0..4].copy_from_slice(&MAGIC);
        bytes[4..6].copy_from_slice(&WORLD_FORMAT_VERSION.to_le_bytes());
        bytes[6..8].copy_from_slice(&self.terrain_algorithm_version.to_le_bytes());
        bytes[8..16].copy_from_slice(&self.seed.to_le_bytes());
        bytes[16] = self.terrain_config.base_height;
        bytes[17] = self.terrain_config.amplitude;
        bytes[18] = self.terrain_config.cell_size;
        bytes
    }

    /// Decodes and validates a metadata record without allocating.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, WorldMetadataError> {
        if bytes.len() != WORLD_METADATA_SIZE {
            return Err(WorldMetadataError::InvalidLength {
                expected: WORLD_METADATA_SIZE,
                actual: bytes.len(),
            });
        }
        if bytes[0..4] != MAGIC {
            return Err(WorldMetadataError::InvalidMagic);
        }

        let format_version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if format_version != WORLD_FORMAT_VERSION {
            return Err(WorldMetadataError::UnsupportedFormatVersion {
                found: format_version,
            });
        }

        let terrain_version = u16::from_le_bytes([bytes[6], bytes[7]]);
        if terrain_version != LEGACY_TERRAIN_ALGORITHM_VERSION
            && terrain_version != TERRAIN_ALGORITHM_VERSION
        {
            return Err(WorldMetadataError::UnsupportedTerrainAlgorithm {
                found: terrain_version,
            });
        }

        let seed = u64::from_le_bytes([
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
        ]);
        let terrain_config = TerrainConfig {
            base_height: bytes[16],
            amplitude: bytes[17],
            cell_size: bytes[18],
        };
        Self::new_with_algorithm_version(seed, terrain_config, terrain_version)
    }
}

/// Reasons world metadata could not be decoded or validated.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorldMetadataError {
    InvalidLength { expected: usize, actual: usize },
    InvalidMagic,
    UnsupportedFormatVersion { found: u16 },
    UnsupportedTerrainAlgorithm { found: u16 },
    InvalidTerrainConfig(TerrainConfigError),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_round_trips_seed_and_terrain_settings() {
        let metadata = WorldMetadata::new(
            0x5255_5354_4F52_4941,
            TerrainConfig {
                base_height: 28,
                amplitude: 6,
                cell_size: 32,
            },
        )
        .unwrap();

        assert_eq!(
            WorldMetadata::from_bytes(&metadata.to_bytes()),
            Ok(metadata)
        );
    }

    #[test]
    fn default_metadata_round_trips() {
        let metadata = WorldMetadata::default_for_seed(42);
        assert_eq!(metadata.terrain_config, TerrainConfig::default());
        assert_eq!(
            WorldMetadata::from_bytes(&metadata.to_bytes()),
            Ok(metadata)
        );
    }

    #[test]
    fn legacy_terrain_algorithm_metadata_remains_decodable() {
        let mut bytes = WorldMetadata::default_for_seed(42).to_bytes();
        bytes[6..8]
            .copy_from_slice(&LEGACY_TERRAIN_ALGORITHM_VERSION.to_le_bytes());
        let decoded = WorldMetadata::from_bytes(&bytes).unwrap();
        assert_eq!(
            decoded.terrain_algorithm_version,
            LEGACY_TERRAIN_ALGORITHM_VERSION
        );
        assert_eq!(
            WorldMetadata::from_bytes(&decoded.to_bytes()),
            Ok(decoded)
        );
    }

    #[test]
    fn metadata_has_a_fixed_size_and_magic_header() {
        let bytes = WorldMetadata::default_for_seed(1).to_bytes();
        assert_eq!(bytes.len(), WORLD_METADATA_SIZE);
        assert_eq!(&bytes[0..4], b"RSTW");
    }

    #[test]
    fn rejects_truncated_and_extended_records() {
        let bytes = WorldMetadata::default_for_seed(1).to_bytes();
        assert_eq!(
            WorldMetadata::from_bytes(&bytes[..bytes.len() - 1]),
            Err(WorldMetadataError::InvalidLength {
                expected: WORLD_METADATA_SIZE,
                actual: WORLD_METADATA_SIZE - 1,
            })
        );
        let mut extended = bytes.to_vec();
        extended.push(0);
        assert!(matches!(
            WorldMetadata::from_bytes(&extended),
            Err(WorldMetadataError::InvalidLength { .. })
        ));
    }

    #[test]
    fn rejects_unknown_magic_and_versions() {
        let mut bytes = WorldMetadata::default_for_seed(1).to_bytes();
        bytes[0] = b'X';
        assert_eq!(
            WorldMetadata::from_bytes(&bytes),
            Err(WorldMetadataError::InvalidMagic)
        );

        let mut bytes = WorldMetadata::default_for_seed(1).to_bytes();
        bytes[4..6].copy_from_slice(&2_u16.to_le_bytes());
        assert_eq!(
            WorldMetadata::from_bytes(&bytes),
            Err(WorldMetadataError::UnsupportedFormatVersion { found: 2 })
        );

        let mut bytes = WorldMetadata::default_for_seed(1).to_bytes();
        bytes[6..8].copy_from_slice(&2_u16.to_le_bytes());
        assert_eq!(
            WorldMetadata::from_bytes(&bytes),
            Err(WorldMetadataError::UnsupportedTerrainAlgorithm { found: 2 })
        );
    }

    #[test]
    fn rejects_invalid_terrain_settings() {
        let mut bytes = WorldMetadata::default_for_seed(1).to_bytes();
        bytes[18] = 0;
        assert_eq!(
            WorldMetadata::from_bytes(&bytes),
            Err(WorldMetadataError::InvalidTerrainConfig(
                TerrainConfigError::CellSizeOutOfRange { cell_size: 0 }
            ))
        );
        assert!(matches!(
            WorldMetadata::new(
                1,
                TerrainConfig {
                    base_height: 63,
                    amplitude: 8,
                    cell_size: 24,
                }
            ),
            Err(WorldMetadataError::InvalidTerrainConfig(
                TerrainConfigError::HeightRangeOutOfBounds { .. }
            ))
        ));
    }

    #[test]
    fn seed_is_encoded_little_endian() {
        let bytes = WorldMetadata::default_for_seed(0x0102_0304_0506_0708).to_bytes();
        assert_eq!(&bytes[8..16], &[8, 7, 6, 5, 4, 3, 2, 1]);
    }
}
