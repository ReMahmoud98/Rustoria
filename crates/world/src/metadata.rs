//! Versioned metadata for a saved Rustoria world.
//!
//! Version 5 stores the terrain algorithm, built-in content fingerprint, world
//! rules, and bounded player profile in one generation-scoped record.
//! Versions 1–4 remain readable and migrate missing fields safely.

use crate::{
    Difficulty, GameMode, InventoryError, PlayerInventory, PlayerState, PlayerStateError,
    TerrainConfig, TerrainConfigError, TerrainGenerator, WorldRules, WorldRulesError,
    EIGHTH_TERRAIN_ALGORITHM_VERSION, FIFTH_TERRAIN_ALGORITHM_VERSION,\n    FOURTH_TERRAIN_ALGORITHM_VERSION, LEGACY_PLAYER_STATE_SIZE,
    LEGACY_TERRAIN_ALGORITHM_VERSION, PLAYER_INVENTORY_SIZE, PLAYER_STATE_SIZE,
    PREVIOUS_PLAYER_STATE_SIZE, PREVIOUS_TERRAIN_ALGORITHM_VERSION,
    SEVENTH_TERRAIN_ALGORITHM_VERSION, SIXTH_TERRAIN_ALGORITHM_VERSION, TERRAIN_ALGORITHM_VERSION,
    THIRD_TERRAIN_ALGORITHM_VERSION, WORLD_RULES_SIZE,
};

pub const LEGACY_WORLD_METADATA_SIZE: usize = 19;
pub const PREVIOUS_WORLD_METADATA_SIZE: usize = LEGACY_WORLD_METADATA_SIZE
    + WORLD_RULES_SIZE
    + LEGACY_PLAYER_STATE_SIZE
    + PLAYER_INVENTORY_SIZE;
pub const WORLD_V3_METADATA_SIZE: usize = LEGACY_WORLD_METADATA_SIZE
    + WORLD_RULES_SIZE
    + PREVIOUS_PLAYER_STATE_SIZE
    + PLAYER_INVENTORY_SIZE;
pub const WORLD_V4_METADATA_SIZE: usize =
    LEGACY_WORLD_METADATA_SIZE + WORLD_RULES_SIZE + PLAYER_STATE_SIZE + PLAYER_INVENTORY_SIZE;
pub const WORLD_METADATA_SIZE: usize = WORLD_V4_METADATA_SIZE + 10;
pub const WORLD_FORMAT_VERSION: u16 = 5;
const LEGACY_WORLD_FORMAT_VERSION: u16 = 1;
const PREVIOUS_WORLD_FORMAT_VERSION: u16 = 2;
const THIRD_WORLD_FORMAT_VERSION: u16 = 3;
const FOURTH_WORLD_FORMAT_VERSION: u16 = 4;
const MAGIC: [u8; 4] = *b"RSTW";

/// Metadata and persistent gameplay state for one world generation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorldMetadata {
    pub seed: u64,
    pub terrain_config: TerrainConfig,
    pub terrain_algorithm_version: u16,
    pub content_fingerprint: Option<(u16, u64)>,
    pub(crate) rules: WorldRules,
    pub(crate) player_state: PlayerState,
    pub(crate) inventory: PlayerInventory,
}

impl WorldMetadata {
    pub fn new(seed: u64, terrain_config: TerrainConfig) -> Result<Self, WorldMetadataError> {
        Self::new_with_rules(
            seed,
            terrain_config,
            WorldRules::new(GameMode::Survival, Difficulty::Normal, false)
                .expect("default world rules are valid"),
        )
    }

    pub fn new_with_rules(
        seed: u64,
        terrain_config: TerrainConfig,
        rules: WorldRules,
    ) -> Result<Self, WorldMetadataError> {
        let mut metadata =
            Self::new_with_algorithm_version(seed, terrain_config, TERRAIN_ALGORITHM_VERSION)?;
        metadata.rules = rules;
        Ok(metadata)
    }

    pub fn new_with_algorithm_version(
        seed: u64,
        terrain_config: TerrainConfig,
        terrain_algorithm_version: u16,
    ) -> Result<Self, WorldMetadataError> {
        TerrainGenerator::with_config_and_version(seed, terrain_config, terrain_algorithm_version)
            .map_err(WorldMetadataError::InvalidTerrainConfig)?;
        let mut metadata = Self::with_default_gameplay(seed, terrain_config);
        metadata.terrain_algorithm_version = terrain_algorithm_version;
        Ok(metadata)
    }

    fn with_default_gameplay(seed: u64, terrain_config: TerrainConfig) -> Self {
        Self {
            seed,
            terrain_config,
            terrain_algorithm_version: TERRAIN_ALGORITHM_VERSION,
            content_fingerprint: None,
            rules: WorldRules::new(GameMode::Survival, Difficulty::Normal, false)
                .expect("default world rules are valid"),
            player_state: PlayerState::default(),
            inventory: PlayerInventory::default(),
        }
    }

    pub fn default_for_seed(seed: u64) -> Self {
        Self::with_default_gameplay(seed, TerrainConfig::default())
    }

    pub const fn terrain_algorithm_version(&self) -> u16 {
        self.terrain_algorithm_version
    }

    pub const fn content_fingerprint(&self) -> Option<(u16, u64)> {
        self.content_fingerprint
    }

    pub const fn rules(&self) -> WorldRules {
        self.rules
    }

    pub const fn player_state(&self) -> PlayerState {
        self.player_state
    }

    pub const fn inventory(&self) -> PlayerInventory {
        self.inventory
    }

    pub(crate) fn set_rules(&mut self, rules: WorldRules) {
        self.rules = rules;
    }

    pub(crate) fn set_player_state(&mut self, player_state: PlayerState) {
        self.player_state = player_state;
    }

    pub(crate) fn set_inventory(&mut self, inventory: PlayerInventory) {
        self.inventory = inventory;
    }

    /// Encodes the complete version-5 world metadata and gameplay record.
    pub fn to_bytes(self) -> [u8; WORLD_METADATA_SIZE] {
        let mut bytes = [0; WORLD_METADATA_SIZE];
        bytes[0..4].copy_from_slice(&MAGIC);
        bytes[4..6].copy_from_slice(&WORLD_FORMAT_VERSION.to_le_bytes());
        bytes[6..8].copy_from_slice(&self.terrain_algorithm_version.to_le_bytes());
        bytes[8..16].copy_from_slice(&self.seed.to_le_bytes());
        bytes[16] = self.terrain_config.base_height;
        bytes[17] = self.terrain_config.amplitude;
        bytes[18] = self.terrain_config.cell_size;

        let mut offset = LEGACY_WORLD_METADATA_SIZE;
        let rules = self.rules.to_bytes();
        bytes[offset..offset + WORLD_RULES_SIZE].copy_from_slice(&rules);
        offset += WORLD_RULES_SIZE;
        let player_state = self.player_state.to_bytes();
        bytes[offset..offset + PLAYER_STATE_SIZE].copy_from_slice(&player_state);
        offset += PLAYER_STATE_SIZE;
        let inventory = self.inventory.to_bytes();
        bytes[offset..offset + PLAYER_INVENTORY_SIZE].copy_from_slice(&inventory);
        offset += PLAYER_INVENTORY_SIZE;
        if let Some((version, fingerprint)) = self.content_fingerprint {
            bytes[offset..offset + 2].copy_from_slice(&version.to_le_bytes());
            bytes[offset + 2..offset + 10].copy_from_slice(&fingerprint.to_le_bytes());
        }
        bytes
    }

    /// Decodes world metadata versions 1 through 5, migrating missing gameplay
    /// fields to safe defaults without rewriting the source record.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, WorldMetadataError> {
        if bytes.len() != LEGACY_WORLD_METADATA_SIZE
            && bytes.len() != PREVIOUS_WORLD_METADATA_SIZE
            && bytes.len() != WORLD_V3_METADATA_SIZE
            && bytes.len() != WORLD_V4_METADATA_SIZE
            && bytes.len() != WORLD_METADATA_SIZE
        {
            return Err(WorldMetadataError::InvalidLength {
                expected: WORLD_METADATA_SIZE,
                actual: bytes.len(),
            });
        }
        if bytes[0..4] != MAGIC {
            return Err(WorldMetadataError::InvalidMagic);
        }

        let format_version = u16::from_le_bytes([bytes[4], bytes[5]]);
        let expected_length = match format_version {
            LEGACY_WORLD_FORMAT_VERSION => LEGACY_WORLD_METADATA_SIZE,
            PREVIOUS_WORLD_FORMAT_VERSION => PREVIOUS_WORLD_METADATA_SIZE,
            THIRD_WORLD_FORMAT_VERSION => WORLD_V3_METADATA_SIZE,
            FOURTH_WORLD_FORMAT_VERSION => WORLD_V4_METADATA_SIZE,
            WORLD_FORMAT_VERSION => WORLD_METADATA_SIZE,
            found => return Err(WorldMetadataError::UnsupportedFormatVersion { found }),
        };
        if bytes.len() != expected_length {
            return Err(WorldMetadataError::InvalidLength {
                expected: expected_length,
                actual: bytes.len(),
            });
        }

        let terrain_version = u16::from_le_bytes([bytes[6], bytes[7]]);
        if terrain_version != LEGACY_TERRAIN_ALGORITHM_VERSION
            && terrain_version != PREVIOUS_TERRAIN_ALGORITHM_VERSION
            && terrain_version != THIRD_TERRAIN_ALGORITHM_VERSION
            && terrain_version != FOURTH_TERRAIN_ALGORITHM_VERSION
            && terrain_version != FIFTH_TERRAIN_ALGORITHM_VERSION
            && terrain_version != SIXTH_TERRAIN_ALGORITHM_VERSION
            && terrain_version != SEVENTH_TERRAIN_ALGORITHM_VERSION
            && terrain_version != EIGHTH_TERRAIN_ALGORITHM_VERSION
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

        if format_version >= PREVIOUS_WORLD_FORMAT_VERSION {
            let mut offset = LEGACY_WORLD_METADATA_SIZE;
            metadata.rules = WorldRules::from_bytes(&bytes[offset..offset + WORLD_RULES_SIZE])
                .map_err(WorldMetadataError::InvalidWorldRules)?;
            offset += WORLD_RULES_SIZE;
            let player_state_size = match format_version {
                PREVIOUS_WORLD_FORMAT_VERSION => LEGACY_PLAYER_STATE_SIZE,
                THIRD_WORLD_FORMAT_VERSION => PREVIOUS_PLAYER_STATE_SIZE,
                FOURTH_WORLD_FORMAT_VERSION | WORLD_FORMAT_VERSION => PLAYER_STATE_SIZE,
                _ => unreachable!("validated world metadata version"),
            };
            metadata.player_state =
                PlayerState::from_bytes(&bytes[offset..offset + player_state_size])
                    .map_err(WorldMetadataError::InvalidPlayerState)?;
            offset += player_state_size;
            metadata.inventory =
                PlayerInventory::from_bytes(&bytes[offset..offset + PLAYER_INVENTORY_SIZE])
                    .map_err(WorldMetadataError::InvalidInventory)?;
            offset += PLAYER_INVENTORY_SIZE;
            if format_version == WORLD_FORMAT_VERSION {
                let fingerprint_version = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
                let fingerprint = u64::from_le_bytes([
                    bytes[offset + 2],
                    bytes[offset + 3],
                    bytes[offset + 4],
                    bytes[offset + 5],
                    bytes[offset + 6],
                    bytes[offset + 7],
                    bytes[offset + 8],
                    bytes[offset + 9],
                ]);
                metadata.content_fingerprint =
                    (fingerprint_version != 0).then_some((fingerprint_version, fingerprint));
            }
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
    InvalidWorldRules(WorldRulesError),
    InvalidPlayerState(PlayerStateError),
    InvalidInventory(InventoryError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ItemId, ItemStack};

    #[test]
    fn metadata_round_trips_seed_terrain_and_gameplay_state() {
        let mut metadata = WorldMetadata::new(
            0x5255_5354_4F52_4941,
            TerrainConfig {
                base_height: 28,
                amplitude: 6,
                cell_size: 32,
            },
        )
        .unwrap();
        metadata.player_state.set_vitals(15_000, 12, 3_000).unwrap();
        metadata
            .inventory
            .set(0, ItemStack::new(ItemId::STONE, 17).unwrap())
            .unwrap();
        let mut rules = metadata.rules;
        rules.set_difficulty(Difficulty::Hard).unwrap();
        metadata.rules = rules;

        assert_eq!(
            WorldMetadata::from_bytes(&metadata.to_bytes()),
            Ok(metadata)
        );
    }

    #[test]
    fn legacy_v1_world_metadata_loads_with_safe_gameplay_defaults() {
        let mut bytes = [0; LEGACY_WORLD_METADATA_SIZE];
        bytes[0..4].copy_from_slice(&MAGIC);
        bytes[4..6].copy_from_slice(&LEGACY_WORLD_FORMAT_VERSION.to_le_bytes());
        bytes[6..8].copy_from_slice(&LEGACY_TERRAIN_ALGORITHM_VERSION.to_le_bytes());
        bytes[8..16].copy_from_slice(&42_u64.to_le_bytes());
        let terrain = TerrainConfig::default();
        bytes[16] = terrain.base_height;
        bytes[17] = terrain.amplitude;
        bytes[18] = terrain.cell_size;

        let migrated = WorldMetadata::from_bytes(&bytes).unwrap();
        assert_eq!(migrated.seed, 42);
        assert_eq!(migrated.terrain_config, terrain);
        assert_eq!(
            migrated.rules(),
            WorldRules::new(GameMode::Survival, Difficulty::Normal, false).unwrap()
        );
        assert_eq!(migrated.player_state(), PlayerState::default());
        assert_eq!(migrated.inventory(), PlayerInventory::default());
        assert_eq!(
            u16::from_le_bytes([migrated.to_bytes()[4], migrated.to_bytes()[5]]),
            WORLD_FORMAT_VERSION
        );
    }

    #[test]
    fn previous_v2_metadata_migrates_player_exhaustion_to_zero() {
        let metadata = WorldMetadata::default_for_seed(77);
        let current = metadata.to_bytes();
        let mut previous = vec![0; PREVIOUS_WORLD_METADATA_SIZE];
        previous[..LEGACY_WORLD_METADATA_SIZE + WORLD_RULES_SIZE]
            .copy_from_slice(&current[..LEGACY_WORLD_METADATA_SIZE + WORLD_RULES_SIZE]);
        previous[4..6].copy_from_slice(&PREVIOUS_WORLD_FORMAT_VERSION.to_le_bytes());
        previous[6..8].copy_from_slice(&PREVIOUS_TERRAIN_ALGORITHM_VERSION.to_le_bytes());

        let player_start = LEGACY_WORLD_METADATA_SIZE + WORLD_RULES_SIZE;
        previous[player_start..player_start + LEGACY_PLAYER_STATE_SIZE]
            .copy_from_slice(&current[player_start..player_start + LEGACY_PLAYER_STATE_SIZE]);
        previous[player_start + 4] = 1;
        let inventory_start = player_start + LEGACY_PLAYER_STATE_SIZE;
        previous[inventory_start..inventory_start + PLAYER_INVENTORY_SIZE].copy_from_slice(
            &current[player_start + PLAYER_STATE_SIZE
                ..player_start + PLAYER_STATE_SIZE + PLAYER_INVENTORY_SIZE],
        );

        let migrated = WorldMetadata::from_bytes(&previous).unwrap();
        assert_eq!(migrated.player_state().exhaustion_milli(), 0);
        assert_eq!(migrated.seed, 77);
        assert_eq!(
            u16::from_le_bytes([migrated.to_bytes()[4], migrated.to_bytes()[5]]),
            WORLD_FORMAT_VERSION
        );
    }

    #[test]
    fn metadata_accepts_and_round_trips_terrain_v4_through_v9() {
        for terrain_version in [
            FOURTH_TERRAIN_ALGORITHM_VERSION,
            FIFTH_TERRAIN_ALGORITHM_VERSION,
            SIXTH_TERRAIN_ALGORITHM_VERSION,
            SEVENTH_TERRAIN_ALGORITHM_VERSION,
            EIGHTH_TERRAIN_ALGORITHM_VERSION,
            TERRAIN_ALGORITHM_VERSION,
        ] {
            let metadata = WorldMetadata::new_with_algorithm_version(
                0x5255_5354_4F52_4941,
                TerrainConfig::default(),
                terrain_version,
            )
            .unwrap();
            let decoded = WorldMetadata::from_bytes(&metadata.to_bytes()).unwrap();
            assert_eq!(decoded.terrain_algorithm_version(), terrain_version);
        }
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
    fn metadata_has_a_fixed_size_and_magic_header() {
        let bytes = WorldMetadata::default_for_seed(1).to_bytes();
        assert_eq!(bytes.len(), WORLD_METADATA_SIZE);
        assert_eq!(&bytes[0..4], b"RSTW");
        assert_eq!(
            u16::from_le_bytes([bytes[4], bytes[5]]),
            WORLD_FORMAT_VERSION
        );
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
        bytes[4..6].copy_from_slice(&6_u16.to_le_bytes());
        assert_eq!(
            WorldMetadata::from_bytes(&bytes),
            Err(WorldMetadataError::UnsupportedFormatVersion { found: 6 })
        );

        let mut bytes = WorldMetadata::default_for_seed(1).to_bytes();
        bytes[6..8].copy_from_slice(&99_u16.to_le_bytes());
        assert_eq!(
            WorldMetadata::from_bytes(&bytes),
            Err(WorldMetadataError::UnsupportedTerrainAlgorithm { found: 99 })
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
                    base_height: 250,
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
    #[test]
    fn metadata_v4_with_terrain_algorithm_three_remains_readable() {
        let metadata = WorldMetadata::default_for_seed(5150);
        let mut previous = metadata.to_bytes().to_vec();
        previous.truncate(WORLD_V4_METADATA_SIZE);
        previous[4..6].copy_from_slice(&FOURTH_WORLD_FORMAT_VERSION.to_le_bytes());
        previous[6..8].copy_from_slice(&THIRD_TERRAIN_ALGORITHM_VERSION.to_le_bytes());
        let decoded = WorldMetadata::from_bytes(&previous).unwrap();
        assert_eq!(decoded.seed, metadata.seed);
        assert_eq!(
            decoded.terrain_algorithm_version(),
            THIRD_TERRAIN_ALGORITHM_VERSION
        );
        assert_eq!(decoded.content_fingerprint(), None);
    }

    #[test]
    fn metadata_v5_persists_player_view_rotation() {
        let mut metadata = WorldMetadata::default_for_seed(314);
        metadata
            .player_state
            .set_view_rotation(123.0, -34.0)
            .unwrap();

        let decoded = WorldMetadata::from_bytes(&metadata.to_bytes()).unwrap();
        assert_eq!(decoded.player_state(), metadata.player_state());
        assert_eq!(
            decoded.player_state().view_rotation_degrees(),
            [123.0, -34.0]
        );
    }

    #[test]
    fn metadata_v5_round_trips_content_fingerprint_and_algorithm_version() {
        let mut metadata = WorldMetadata::new_with_algorithm_version(
            8128,
            TerrainConfig::default(),
            PREVIOUS_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        metadata.content_fingerprint = Some((7, 0xA1B2_C3D4_E5F6_0718));
        let decoded = WorldMetadata::from_bytes(&metadata.to_bytes()).unwrap();
        assert_eq!(
            decoded.terrain_algorithm_version(),
            PREVIOUS_TERRAIN_ALGORITHM_VERSION
        );
        assert_eq!(
            decoded.content_fingerprint(),
            Some((7, 0xA1B2_C3D4_E5F6_0718))
        );
    }

    #[test]
    fn previous_v3_metadata_migrates_view_rotation_to_default() {
        let mut metadata = WorldMetadata::default_for_seed(2718);
        metadata.player_state.set_view_rotation(75.0, 25.0).unwrap();
        let current = metadata.to_bytes();
        let mut previous = vec![0; WORLD_V3_METADATA_SIZE];
        previous[..LEGACY_WORLD_METADATA_SIZE + WORLD_RULES_SIZE]
            .copy_from_slice(&current[..LEGACY_WORLD_METADATA_SIZE + WORLD_RULES_SIZE]);
        previous[4..6].copy_from_slice(&THIRD_WORLD_FORMAT_VERSION.to_le_bytes());
        previous[6..8].copy_from_slice(&PREVIOUS_TERRAIN_ALGORITHM_VERSION.to_le_bytes());

        let player_start = LEGACY_WORLD_METADATA_SIZE + WORLD_RULES_SIZE;
        previous[player_start..player_start + PREVIOUS_PLAYER_STATE_SIZE]
            .copy_from_slice(&current[player_start..player_start + PREVIOUS_PLAYER_STATE_SIZE]);
        previous[player_start + 4] = 2;
        let inventory_start = player_start + PREVIOUS_PLAYER_STATE_SIZE;
        previous[inventory_start..inventory_start + PLAYER_INVENTORY_SIZE].copy_from_slice(
            &current[player_start + PLAYER_STATE_SIZE
                ..player_start + PLAYER_STATE_SIZE + PLAYER_INVENTORY_SIZE],
        );

        let migrated = WorldMetadata::from_bytes(&previous).unwrap();
        assert_eq!(migrated.player_state().view_rotation_degrees(), [0.0, 0.0]);
        assert_eq!(migrated.player_state().exhaustion_milli(), 0);
        assert_eq!(migrated.seed, 2718);
    }
}
