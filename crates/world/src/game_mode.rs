//! Stable game-mode identifiers and baseline engine capabilities.

/// Persisted game-mode identifier. Numeric values are part of the save format.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum GameMode {
    #[default]
    Survival = 0,
    Creative = 1,
    Adventure = 2,
    Spectator = 3,
}

impl GameMode {
    pub const ALL: [Self; 4] = [
        Self::Survival,
        Self::Creative,
        Self::Adventure,
        Self::Spectator,
    ];

    /// Baseline permissions enforced by gameplay systems, not UI visibility.
    pub const fn capabilities(self) -> GameModeCapabilities {
        match self {
            Self::Survival => GameModeCapabilities {
                can_fly: false,
                invulnerable: false,
                unlimited_inventory: false,
                can_pickup_items: true,
                can_interact_with_world: true,
                can_edit_blocks: true,
            },
            Self::Creative => GameModeCapabilities {
                can_fly: true,
                invulnerable: true,
                unlimited_inventory: true,
                can_pickup_items: true,
                can_interact_with_world: true,
                can_edit_blocks: true,
            },
            Self::Adventure => GameModeCapabilities {
                can_fly: false,
                invulnerable: false,
                unlimited_inventory: false,
                can_pickup_items: true,
                can_interact_with_world: true,
                // Adventure interactions will later be narrowed by item and
                // block permission data; this baseline denies free block edits.
                can_edit_blocks: false,
            },
            Self::Spectator => GameModeCapabilities {
                can_fly: true,
                invulnerable: true,
                unlimited_inventory: false,
                can_pickup_items: false,
                can_interact_with_world: false,
                can_edit_blocks: false,
            },
        }
    }
}

impl TryFrom<u8> for GameMode {
    type Error = InvalidGameMode;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Survival),
            1 => Ok(Self::Creative),
            2 => Ok(Self::Adventure),
            3 => Ok(Self::Spectator),
            value => Err(InvalidGameMode { value }),
        }
    }
}

/// Engine-level baseline permissions for a game mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GameModeCapabilities {
    pub can_fly: bool,
    pub invulnerable: bool,
    pub unlimited_inventory: bool,
    pub can_pickup_items: bool,
    pub can_interact_with_world: bool,
    pub can_edit_blocks: bool,
}

/// Unknown persisted game-mode value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidGameMode {
    pub value: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_modes_have_stable_unique_ids() {
        for (index, mode) in GameMode::ALL.iter().copied().enumerate() {
            assert_eq!(mode as usize, index);
            assert_eq!(GameMode::try_from(mode as u8), Ok(mode));
        }
    }

    #[test]
    fn survival_and_creative_have_expected_baseline_capabilities() {
        let survival = GameMode::Survival.capabilities();
        assert!(!survival.can_fly);
        assert!(!survival.invulnerable);
        assert!(!survival.unlimited_inventory);
        assert!(survival.can_edit_blocks);

        let creative = GameMode::Creative.capabilities();
        assert!(creative.can_fly);
        assert!(creative.invulnerable);
        assert!(creative.unlimited_inventory);
        assert!(creative.can_edit_blocks);
    }

    #[test]
    fn adventure_and_spectator_restrict_world_edits() {
        let adventure = GameMode::Adventure.capabilities();
        assert!(!adventure.can_fly);
        assert!(!adventure.can_edit_blocks);
        assert!(adventure.can_interact_with_world);

        let spectator = GameMode::Spectator.capabilities();
        assert!(spectator.can_fly);
        assert!(spectator.invulnerable);
        assert!(!spectator.can_pickup_items);
        assert!(!spectator.can_interact_with_world);
        assert!(!spectator.can_edit_blocks);
    }

    #[test]
    fn rejects_unknown_persisted_values() {
        assert_eq!(
            GameMode::try_from(255),
            Err(InvalidGameMode { value: 255 })
        );
    }
}
