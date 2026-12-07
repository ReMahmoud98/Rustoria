//! Versioned metadata for a saved Rustoria world.
//!
//! This module defines a stable byte representation only. File I/O and atomic
//! persistence are deliberately owned by a later storage layer.

use crate::{
    TerrainConfig, TerrainConfigError, TerrainGenerator, LEGACY_TERRAIN_ALGORITHM_VERSION,
    TERRAIN_ALGORITHM_VERSION,
};

pub const WORLD_METADATA_SIZE: usize = 19;
pub const WORLD_METADATA_WITH_CONTENT_SIZE: usize = 29;
pub const WORLD_FORMAT_VERSION: u16 = 1;
pub const WORLD_FORMAT_VERSION_WITH_CONTENT: u16 = 2;
const MAGIC: [u8; 4] = *b"RSTW";

/// Metadata required to recreate the world's terrain generator.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorldMetadata {
    pub seed: u64,
    pub terrain_config: TerrainConfig,
    pub terrain_algorithm_version: u16,
    /// Optional built-in catalogue identity. `None` denotes a legacy or unbound world.
    pub content_fingerprint: Option<(u16, u64)>,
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
        TerrainGenerator::with_config_and_version(seed, terrain_config, terrain_algorithm_version)
            .map_err(WorldMetadataError::InvalidTerrainConfig)?;
        Ok(Self {
            seed,
            terrain_config,
            terrain_algorithm_version,
            content_fingerprint: None,
        })
    }

    pub fn default_for_seed(seed: u64) -> Self {
        Self {
            seed,
            terrain_config: TerrainConfig::default(),
            terrain_algorithm_version: TERRAIN_ALGORITHM_VERSION,
            content_fingerprint: None,
        }
    }

    /// Associates the save with a versioned built-in content catalogue.
    /// Legacy metadata remains unbound until an explicit caller supplies a fingerprint.
    pub fn with_content_fingerprint(mut self, version: u16, hash: u64) -> Self {
        self.content_fingerprint = Some((version, hash));
        self
    }

    /// Encodes metadata as a little-endian record. Unbound worlds retain the
    /// original 19-byte v1 representation; bound worlds use the 29-byte v2 form.
    pub fn to_bytes(self) -> Vec<u8> {
        let mut bytes = vec![
            0;
            if self.content_fingerprint.is_some() {
                WORLD_METADATA_WITH_CONTENT_SIZE
            } else {
                WORLD_METADATA_SIZE
            }
        ];
        bytes[0..4].copy_from_slice(&MAGIC);
        let format_version = if self.content_fingerprint.is_some() {
            WORLD_FORMAT_VERSION_WITH_CONTENT
        } else {
            WORLD_FORMAT_VERSION
        };
        bytes[4..6].copy_from_slice(&format_version.to_le_bytes());
        bytes[6..8].copy_from_slice(&self.terrain_algorithm_version.to_le_bytes());
        bytes[8..16].copy_from_slice(&self.seed.to_le_bytes());
        bytes[16] = self.terrain_config.base_height;
        bytes[17] = self.terrain_config.amplitude;
        bytes[18] = self.terrain_config.cell_size;
        if let Some((content_version, content_hash)) = self.content_fingerprint {
            bytes[19..21].copy_from_slice(&content_version.to_le_bytes());
            bytes[21..29].copy_from_slice(&content_hash.to_le_bytes());
        }
        bytes
    }

    /// Decodes both the original v1 record and the optional-fingerprint v2 record.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, WorldMetadataError> {
        if bytes.len() != WORLD_METADATA_SIZE && bytes.len() != WORLD_METADATA_WITH_CONTENT_SIZE {
            return Err(WorldMetadataError::InvalidLength {
                expected: WORLD_METADATA_SIZE,
                actual: bytes.len(),
            });
        }
        if bytes[0..4] != MAGIC {
            return Err(WorldMetadataError::InvalidMagic);
        }

        let format_version = u16::from_le_bytes([bytes[4], bytes[5]]);
        let expected_len = match format_version {
            WORLD_FORMAT_VERSION => WORLD_METADATA_SIZE,
            WORLD_FORMAT_VERSION_WITH_CONTENT => WORLD_METADATA_WITH_CONTENT_SIZE,
            found => return Err(WorldMetadataError::UnsupportedFormatVersion { found }),
        };
        if bytes.len() != expected_len {
            return Err(WorldMetadataError::InvalidLength {
                expected: expected_len,
                actual: bytes.len(),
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
        let mut metadata = Self::new_with_algorithm_version(seed, terrain_config, terrain_version)?;
        if format_version == WORLD_FORMAT_VERSION_WITH_CONTENT {
            let content_version = u16::from_le_bytes([bytes[19], bytes[20]]);
            let content_hash = u64::from_le_bytes([
                bytes[21], bytes[22], bytes[23], bytes[24], bytes[25], bytes[26], bytes[27],
                bytes[28],
            ]);
            metadata.content_fingerprint = Some((content_version, content_hash));
        }
        Ok(metadata)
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
        bytes[6..8].copy_from_slice(&LEGACY_TERRAIN_ALGORITHM_VERSION.to_le_bytes());
        let decoded = WorldMetadata::from_bytes(&bytes).unwrap();
        assert_eq!(
            decoded.terrain_algorithm_version,
            LEGACY_TERRAIN_ALGORITHM_VERSION
        );
        assert_eq!(WorldMetadata::from_bytes(&decoded.to_bytes()), Ok(decoded));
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
        bytes[4..6].copy_from_slice(&3_u16.to_le_bytes());
        assert_eq!(
            WorldMetadata::from_bytes(&bytes),
            Err(WorldMetadataError::UnsupportedFormatVersion { found: 3 })
        );

        let mut bytes = WorldMetadata::default_for_seed(1).to_bytes();
        bytes[6..8].copy_from_slice(&u16::MAX.to_le_bytes());
        assert_eq!(
            WorldMetadata::from_bytes(&bytes),
            Err(WorldMetadataError::UnsupportedTerrainAlgorithm { found: u16::MAX })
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
    fn content_fingerprint_uses_v2_and_round_trips_without_changing_legacy_v1() {
        let legacy = WorldMetadata::default_for_seed(7);
        assert_eq!(legacy.to_bytes().len(), WORLD_METADATA_SIZE);
        assert_eq!(WorldMetadata::from_bytes(&legacy.to_bytes()), Ok(legacy));

        let bound = legacy.with_content_fingerprint(3, 0x1234_5678_9abc_def0);
        let encoded = bound.to_bytes();
        assert_eq!(encoded.len(), WORLD_METADATA_WITH_CONTENT_SIZE);
        assert_eq!(
            WorldMetadata::from_bytes(&encoded)
                .unwrap()
                .content_fingerprint,
            Some((3, 0x1234_5678_9abc_def0))
        );
    }

    #[test]
    fn v2_requires_its_full_record_and_v1_rejects_trailing_fingerprint_bytes() {
        let bound = WorldMetadata::default_for_seed(8).with_content_fingerprint(1, 99);
        let encoded = bound.to_bytes();
        assert!(matches!(
            WorldMetadata::from_bytes(&encoded[..WORLD_METADATA_SIZE]),
            Err(WorldMetadataError::InvalidLength { .. })
        ));
        let mut legacy_with_trailing = WorldMetadata::default_for_seed(8).to_bytes();
        legacy_with_trailing.extend_from_slice(&[0; 10]);
        assert!(matches!(
            WorldMetadata::from_bytes(&legacy_with_trailing),
            Err(WorldMetadataError::InvalidLength { .. })
        ));
    }

    #[test]
    fn seed_is_encoded_little_endian() {
        let bytes = WorldMetadata::default_for_seed(0x0102_0304_0506_0708).to_bytes();
        assert_eq!(&bytes[8..16], &[8, 7, 6, 5, 4, 3, 2, 1]);
    }
}
