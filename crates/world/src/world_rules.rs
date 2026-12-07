//! Persistable per-world difficulty and Hardcore rules.
//!
//! These rules are engine data, not UI preferences. Gameplay systems must read
//! the capabilities here before applying damage, spawning hostile creatures,
//! allowing respawn, or accepting player mode changes.

use crate::GameMode;

const MAGIC: [u8; 4] = *b"RSTR";
const RULES_VERSION: u8 = 1;
pub const WORLD_RULES_SIZE: usize = 9;

/// World difficulty. Numeric values are stable save-format identifiers.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum Difficulty {
    Peaceful = 0,
    Easy = 1,
    #[default]
    Normal = 2,
    Hard = 3,
}

impl Difficulty {
    pub const ALL: [Self; 4] = [Self::Peaceful, Self::Easy, Self::Normal, Self::Hard];

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Peaceful => "Peaceful",
            Self::Easy => "Easy",
            Self::Normal => "Normal",
            Self::Hard => "Hard",
        }
    }

    pub const fn capabilities(self) -> DifficultyCapabilities {
        match self {
            Self::Peaceful => DifficultyCapabilities {
                hostile_mobs_spawn: false,
                hunger_enabled: false,
                hostile_damage_permille: 0,
                natural_regeneration: true,
            },
            Self::Easy => DifficultyCapabilities {
                hostile_mobs_spawn: true,
                hunger_enabled: true,
                hostile_damage_permille: 750,
                natural_regeneration: true,
            },
            Self::Normal => DifficultyCapabilities {
                hostile_mobs_spawn: true,
                hunger_enabled: true,
                hostile_damage_permille: 1_000,
                natural_regeneration: true,
            },
            Self::Hard => DifficultyCapabilities {
                hostile_mobs_spawn: true,
                hunger_enabled: true,
                hostile_damage_permille: 1_500,
                natural_regeneration: true,
            },
        }
    }
}

impl TryFrom<u8> for Difficulty {
    type Error = InvalidDifficulty;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Peaceful),
            1 => Ok(Self::Easy),
            2 => Ok(Self::Normal),
            3 => Ok(Self::Hard),
            value => Err(InvalidDifficulty { value }),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DifficultyCapabilities {
    pub hostile_mobs_spawn: bool,
    pub hunger_enabled: bool,
    /// Hostile-creature damage multiplier in thousandths; 1_000 means 1.0x.
    /// Environmental damage is handled separately and is not disabled by Peaceful.
    pub hostile_damage_permille: u16,
    pub natural_regeneration: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum WorldLifeState {
    #[default]
    Active = 0,
    HardcoreDeathLocked = 1,
}

impl TryFrom<u8> for WorldLifeState {
    type Error = InvalidWorldLifeState;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Active),
            1 => Ok(Self::HardcoreDeathLocked),
            value => Err(InvalidWorldLifeState { value }),
        }
    }
}

/// Rules stored with a world. Hardcore is a world-creation choice and cannot
/// be disabled by changing the game mode or difficulty after creation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorldRules {
    game_mode: GameMode,
    difficulty: Difficulty,
    hardcore: bool,
    life_state: WorldLifeState,
}

impl WorldRules {
    pub fn new(
        game_mode: GameMode,
        difficulty: Difficulty,
        hardcore: bool,
    ) -> Result<Self, WorldRulesError> {
        if hardcore && game_mode != GameMode::Survival {
            return Err(WorldRulesError::HardcoreRequiresSurvival);
        }
        Ok(Self {
            game_mode,
            difficulty: if hardcore {
                Difficulty::Hard
            } else {
                difficulty
            },
            hardcore,
            life_state: WorldLifeState::Active,
        })
    }

    pub const fn game_mode(self) -> GameMode {
        if matches!(self.life_state, WorldLifeState::HardcoreDeathLocked) {
            GameMode::Spectator
        } else {
            self.game_mode
        }
    }

    pub const fn configured_game_mode(self) -> GameMode {
        self.game_mode
    }

    pub const fn difficulty(self) -> Difficulty {
        self.difficulty
    }

    pub const fn is_hardcore(self) -> bool {
        self.hardcore
    }

    pub const fn life_state(self) -> WorldLifeState {
        self.life_state
    }

    pub const fn is_progression_locked(self) -> bool {
        self.hardcore && matches!(self.life_state, WorldLifeState::HardcoreDeathLocked)
    }

    pub const fn can_respawn(self) -> bool {
        !self.is_progression_locked()
    }

    pub const fn can_edit_world(self) -> bool {
        !self.is_progression_locked() && self.game_mode.capabilities().can_edit_blocks
    }

    pub const fn difficulty_capabilities(self) -> DifficultyCapabilities {
        self.difficulty.capabilities()
    }

    /// Hostile-creature damage scaling only; environmental damage is independent.
    pub const fn hostile_damage_permille(self) -> u16 {
        self.difficulty.capabilities().hostile_damage_permille
    }

    /// Changes difficulty for a non-Hardcore world. Hardcore always remains Hard.
    pub fn set_difficulty(&mut self, difficulty: Difficulty) -> Result<(), WorldRulesError> {
        if self.hardcore && difficulty != Difficulty::Hard {
            return Err(WorldRulesError::HardcoreDifficultyLocked);
        }
        self.difficulty = difficulty;
        Ok(())
    }

    /// Changes the configured mode. Hardcore worlds remain Survival until death.
    pub fn set_game_mode(&mut self, game_mode: GameMode) -> Result<(), WorldRulesError> {
        if self.is_progression_locked() {
            return Err(WorldRulesError::HardcoreProgressionLocked);
        }
        if self.hardcore && game_mode != GameMode::Survival {
            return Err(WorldRulesError::HardcoreRequiresSurvival);
        }
        self.game_mode = game_mode;
        Ok(())
    }

    /// Records the player's death. In Hardcore this permanently locks normal
    /// progression for this world, but deliberately does not delete world data.
    pub fn record_player_death(&mut self) {
        if self.hardcore {
            self.life_state = WorldLifeState::HardcoreDeathLocked;
        }
    }

    /// Encodes the complete rule state into a compact versioned record.
    pub fn to_bytes(self) -> [u8; WORLD_RULES_SIZE] {
        let mut bytes = [0; WORLD_RULES_SIZE];
        bytes[0..4].copy_from_slice(&MAGIC);
        bytes[4] = RULES_VERSION;
        bytes[5] = self.game_mode as u8;
        bytes[6] = self.difficulty as u8;
        bytes[7] = u8::from(self.hardcore);
        bytes[8] = self.life_state as u8;
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, WorldRulesError> {
        if bytes.len() != WORLD_RULES_SIZE {
            return Err(WorldRulesError::InvalidLength {
                expected: WORLD_RULES_SIZE,
                actual: bytes.len(),
            });
        }
        if bytes[0..4] != MAGIC {
            return Err(WorldRulesError::InvalidMagic);
        }
        if bytes[4] != RULES_VERSION {
            return Err(WorldRulesError::UnsupportedVersion { found: bytes[4] });
        }
        let game_mode = GameMode::try_from(bytes[5])
            .map_err(|_| WorldRulesError::InvalidGameMode { value: bytes[5] })?;
        let difficulty = Difficulty::try_from(bytes[6])
            .map_err(|error| WorldRulesError::InvalidDifficulty { value: error.value })?;
        let hardcore = match bytes[7] {
            0 => false,
            1 => true,
            value => return Err(WorldRulesError::InvalidHardcoreFlag { value }),
        };
        let life_state = WorldLifeState::try_from(bytes[8])
            .map_err(|error| WorldRulesError::InvalidLifeState { value: error.value })?;
        if hardcore && game_mode != GameMode::Survival {
            return Err(WorldRulesError::HardcoreRequiresSurvival);
        }
        if hardcore && difficulty != Difficulty::Hard {
            return Err(WorldRulesError::HardcoreDifficultyLocked);
        }
        if hardcore && life_state == WorldLifeState::HardcoreDeathLocked
            || !hardcore && life_state != WorldLifeState::Active
        {
            return Err(WorldRulesError::InvalidLifeStateForRules);
        }
        Ok(Self {
            game_mode,
            difficulty,
            hardcore,
            life_state,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidDifficulty {
    pub value: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidWorldLifeState {
    pub value: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorldRulesError {
    InvalidLength { expected: usize, actual: usize },
    InvalidMagic,
    UnsupportedVersion { found: u8 },
    InvalidGameMode { value: u8 },
    InvalidDifficulty { value: u8 },
    InvalidHardcoreFlag { value: u8 },
    InvalidLifeState { value: u8 },
    InvalidLifeStateForRules,
    HardcoreRequiresSurvival,
    HardcoreDifficultyLocked,
    HardcoreProgressionLocked,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn difficulty_ids_and_capabilities_are_stable() {
        for (index, difficulty) in Difficulty::ALL.iter().copied().enumerate() {
            assert_eq!(difficulty as usize, index);
            assert_eq!(Difficulty::try_from(difficulty as u8), Ok(difficulty));
        }
        assert!(!Difficulty::Peaceful.capabilities().hostile_mobs_spawn);
        assert!(!Difficulty::Peaceful.capabilities().hunger_enabled);
        assert_eq!(Difficulty::Easy.capabilities().hostile_damage_permille, 750);
        assert_eq!(Difficulty::Easy.display_name(), "Easy");
        assert_eq!(
            Difficulty::Normal.capabilities().hostile_damage_permille,
            1_000
        );
        assert_eq!(
            Difficulty::Hard.capabilities().hostile_damage_permille,
            1_500
        );
        assert_eq!(Difficulty::Hard.display_name(), "Hard");
    }

    #[test]
    fn hardcore_forces_hard_survival_rules() {
        let rules = WorldRules::new(GameMode::Survival, Difficulty::Easy, true).unwrap();
        assert!(rules.is_hardcore());
        assert_eq!(rules.difficulty(), Difficulty::Hard);
        assert_eq!(rules.game_mode(), GameMode::Survival);
        assert_eq!(
            WorldRules::new(GameMode::Creative, Difficulty::Hard, true),
            Err(WorldRulesError::HardcoreRequiresSurvival)
        );
        assert_eq!(
            WorldRules::new(GameMode::Adventure, Difficulty::Normal, true),
            Err(WorldRulesError::HardcoreRequiresSurvival)
        );
    }

    #[test]
    fn hardcore_death_locks_progression_without_deleting_world_rules() {
        let mut rules = WorldRules::new(GameMode::Survival, Difficulty::Hard, true).unwrap();
        rules.record_player_death();
        assert!(rules.is_progression_locked());
        assert!(!rules.can_respawn());
        assert!(!rules.can_edit_world());
        assert_eq!(rules.game_mode(), GameMode::Spectator);
        assert_eq!(rules.configured_game_mode(), GameMode::Survival);
        assert_eq!(
            rules.set_game_mode(GameMode::Creative),
            Err(WorldRulesError::HardcoreProgressionLocked)
        );
        assert_eq!(
            rules.set_difficulty(Difficulty::Normal),
            Err(WorldRulesError::HardcoreDifficultyLocked)
        );
        assert_eq!(WorldRules::from_bytes(&rules.to_bytes()), Ok(rules));
    }

    #[test]
    fn non_hardcore_difficulty_and_modes_can_change() {
        let mut rules = WorldRules::new(GameMode::Survival, Difficulty::Normal, false).unwrap();
        rules.set_difficulty(Difficulty::Peaceful).unwrap();
        rules.set_game_mode(GameMode::Creative).unwrap();
        assert_eq!(rules.difficulty(), Difficulty::Peaceful);
        assert_eq!(rules.game_mode(), GameMode::Creative);
        rules.record_player_death();
        assert!(rules.can_respawn());
    }

    #[test]
    fn rules_round_trip_and_reject_corrupt_records() {
        let mut rules = WorldRules::new(GameMode::Survival, Difficulty::Hard, true).unwrap();
        rules.record_player_death();
        let bytes = rules.to_bytes();
        assert_eq!(bytes.len(), WORLD_RULES_SIZE);
        assert_eq!(WorldRules::from_bytes(&bytes), Ok(rules));

        let mut bad_magic = bytes;
        bad_magic[0] = b'X';
        assert_eq!(
            WorldRules::from_bytes(&bad_magic),
            Err(WorldRulesError::InvalidMagic)
        );

        let mut bad_hardcore = bytes;
        bad_hardcore[7] = 2;
        assert_eq!(
            WorldRules::from_bytes(&bad_hardcore),
            Err(WorldRulesError::InvalidHardcoreFlag { value: 2 })
        );

        let mut invalid_hardcore_difficulty = bytes;
        invalid_hardcore_difficulty[6] = Difficulty::Normal as u8;
        assert_eq!(
            WorldRules::from_bytes(&invalid_hardcore_difficulty),
            Err(WorldRulesError::HardcoreDifficultyLocked)
        );
    }

    #[test]
    fn rejects_unknown_difficulty_and_life_state_values() {
        assert_eq!(
            Difficulty::try_from(99),
            Err(InvalidDifficulty { value: 99 })
        );
        assert_eq!(
            WorldLifeState::try_from(99),
            Err(InvalidWorldLifeState { value: 99 })
        );
    }
}
