//! Tiered built-in structure and boss-encounter catalogue.
//!
//! These stable definitions are the content contract for later world placement,
//! encounter simulation, rewards, and dimension-specific generation. Registering
//! a structure does not claim that a generator currently places it in worlds.

#![forbid(unsafe_code)]

use crate::ContentKey;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum AdventureTier {
    I,
    II,
    III,
    IV,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum StructureEnvironment {
    Surface,
    Forest,
    Desert,
    Mountain,
    Underground,
    Nether,
    End,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StructureDefinition {
    pub key: ContentKey,
    pub tier: AdventureTier,
    pub environment: StructureEnvironment,
    pub min_footprint: [u16; 2],
    pub max_footprint: [u16; 2],
    /// Relative placement weight in thousandths; zero disables natural placement.
    pub placement_weight_permille: u16,
    pub boss_encounter: Option<ContentKey>,
    pub has_loot: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BossEncounterDefinition {
    pub key: ContentKey,
    pub entity_key: ContentKey,
    pub arena_structure: ContentKey,
    pub tier: AdventureTier,
    pub phase_count: u8,
    pub health_multiplier_permille: u16,
    pub damage_multiplier_permille: u16,
    pub reward_tier: AdventureTier,
    pub ability_keys: Vec<ContentKey>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MonsterEncounterDefinition {
    pub key: ContentKey,
    pub entity_key: ContentKey,
    pub structure_key: ContentKey,
    pub tier: AdventureTier,
    pub min_group_size: u8,
    pub max_group_size: u8,
    pub health_multiplier_permille: u16,
    pub damage_multiplier_permille: u16,
    pub spawn_weight_permille: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdventureRegistryError {
    DuplicateStructure,
    DuplicateBoss,
    DuplicateMonsterEncounter,
    InvalidStructure,
    InvalidBoss,
    InvalidMonsterEncounter,
    UnknownArena,
    UnknownStructure,
}

#[derive(Default)]
pub struct AdventureRegistry {
    structures: BTreeMap<ContentKey, StructureDefinition>,
    bosses: BTreeMap<ContentKey, BossEncounterDefinition>,
    monster_encounters: BTreeMap<ContentKey, MonsterEncounterDefinition>,
}

impl AdventureRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_structure(
        &mut self,
        definition: StructureDefinition,
    ) -> Result<(), AdventureRegistryError> {
        if definition.min_footprint.contains(&0)
            || definition.max_footprint[0] < definition.min_footprint[0]
            || definition.max_footprint[1] < definition.min_footprint[1]
            || definition.max_footprint.iter().any(|side| *side > 512)
            || definition.placement_weight_permille > 1_000
        {
            return Err(AdventureRegistryError::InvalidStructure);
        }
        if self.structures.contains_key(&definition.key) {
            return Err(AdventureRegistryError::DuplicateStructure);
        }
        self.structures.insert(definition.key.clone(), definition);
        Ok(())
    }

    pub fn register_boss(
        &mut self,
        definition: BossEncounterDefinition,
    ) -> Result<(), AdventureRegistryError> {
        if !self.structures.contains_key(&definition.arena_structure) {
            return Err(AdventureRegistryError::UnknownArena);
        }
        if definition.phase_count == 0
            || definition.phase_count > 8
            || !(250..=20_000).contains(&definition.health_multiplier_permille)
            || !(250..=10_000).contains(&definition.damage_multiplier_permille)
            || definition.ability_keys.len() > 12
        {
            return Err(AdventureRegistryError::InvalidBoss);
        }
        let mut unique = definition.ability_keys.clone();
        unique.sort();
        unique.dedup();
        if unique.len() != definition.ability_keys.len() {
            return Err(AdventureRegistryError::InvalidBoss);
        }
        if self.bosses.contains_key(&definition.key) {
            return Err(AdventureRegistryError::DuplicateBoss);
        }
        self.bosses.insert(definition.key.clone(), definition);
        Ok(())
    }

    pub fn register_monster_encounter(
        &mut self,
        definition: MonsterEncounterDefinition,
    ) -> Result<(), AdventureRegistryError> {
        if !self.structures.contains_key(&definition.structure_key) {
            return Err(AdventureRegistryError::UnknownStructure);
        }
        if definition.min_group_size == 0
            || definition.max_group_size < definition.min_group_size
            || definition.max_group_size > 32
            || !(250..=10_000).contains(&definition.health_multiplier_permille)
            || !(250..=10_000).contains(&definition.damage_multiplier_permille)
            || definition.spawn_weight_permille > 1_000
        {
            return Err(AdventureRegistryError::InvalidMonsterEncounter);
        }
        if self.monster_encounters.contains_key(&definition.key) {
            return Err(AdventureRegistryError::DuplicateMonsterEncounter);
        }
        self.monster_encounters
            .insert(definition.key.clone(), definition);
        Ok(())
    }

    pub fn structure(&self, key: &ContentKey) -> Option<&StructureDefinition> {
        self.structures.get(key)
    }

    pub fn boss(&self, key: &ContentKey) -> Option<&BossEncounterDefinition> {
        self.bosses.get(key)
    }

    pub fn structures(&self) -> impl Iterator<Item = &StructureDefinition> {
        self.structures.values()
    }

    pub fn bosses(&self) -> impl Iterator<Item = &BossEncounterDefinition> {
        self.bosses.values()
    }

    pub fn monster_encounters(&self) -> impl Iterator<Item = &MonsterEncounterDefinition> {
        self.monster_encounters.values()
    }

    pub fn structures_at_tier(
        &self,
        tier: AdventureTier,
    ) -> impl Iterator<Item = &StructureDefinition> {
        self.structures
            .values()
            .filter(move |entry| entry.tier == tier)
    }

    pub fn bosses_at_tier(
        &self,
        tier: AdventureTier,
    ) -> impl Iterator<Item = &BossEncounterDefinition> {
        self.bosses.values().filter(move |entry| entry.tier == tier)
    }

    pub fn monster_encounters_at_tier(
        &self,
        tier: AdventureTier,
    ) -> impl Iterator<Item = &MonsterEncounterDefinition> {
        self.monster_encounters
            .values()
            .filter(move |entry| entry.tier == tier)
    }

    pub fn monster_encounter_count(&self) -> usize {
        self.monster_encounters.len()
    }

    pub fn structure_count(&self) -> usize {
        self.structures.len()
    }

    pub fn boss_count(&self) -> usize {
        self.bosses.len()
    }
}

/// Compiles the first tiered exploration catalogue. Entity keys refer to the
/// existing base entity catalogue; encounter keys remain distinct from mob IDs.
pub fn base_game_adventure_registry() -> AdventureRegistry {
    use AdventureTier::*;
    use StructureEnvironment::*;

    let mut registry = AdventureRegistry::new();
    let structures = [
        (
            "abandoned_camp",
            I,
            Surface,
            [9, 9],
            [17, 17],
            180,
            None,
            true,
        ),
        (
            "shallow_mine",
            I,
            Underground,
            [11, 11],
            [25, 25],
            150,
            None,
            true,
        ),
        (
            "ruined_tower",
            II,
            Forest,
            [13, 13],
            [29, 29],
            100,
            None,
            true,
        ),
        (
            "desert_temple",
            II,
            Desert,
            [17, 17],
            [35, 35],
            75,
            Some("elder_guardian"),
            true,
        ),
        (
            "ancient_crypt",
            II,
            Underground,
            [15, 15],
            [31, 31],
            90,
            None,
            true,
        ),
        (
            "mountain_fortress",
            III,
            Mountain,
            [25, 25],
            [51, 51],
            45,
            Some("wither_herald"),
            true,
        ),
        (
            "obsidian_keep",
            III,
            Nether,
            [21, 21],
            [43, 43],
            35,
            Some("wither_sovereign"),
            true,
        ),
        (
            "end_sanctum",
            IV,
            End,
            [31, 31],
            [63, 63],
            20,
            Some("ender_dragon"),
            true,
        ),
        (
            "forest_shrine",
            II,
            Forest,
            [11, 11],
            [21, 21],
            100,
            None,
            true,
        ),
        (
            "coastal_lighthouse",
            II,
            Surface,
            [9, 9],
            [17, 17],
            80,
            None,
            true,
        ),
        (
            "frozen_observatory",
            III,
            Mountain,
            [13, 13],
            [25, 25],
            65,
            None,
            true,
        ),
        (
            "jungle_ruins",
            II,
            Forest,
            [15, 15],
            [31, 31],
            90,
            None,
            true,
        ),
    ];
    for (name, tier, environment, min_footprint, max_footprint, weight, boss, has_loot) in
        structures
    {
        registry
            .register_structure(StructureDefinition {
                key: key(name),
                tier,
                environment,
                min_footprint,
                max_footprint,
                placement_weight_permille: weight,
                boss_encounter: boss.map(key),
                has_loot,
            })
            .expect("built-in structure definitions must be valid");
    }

    let bosses = [
        (
            "elder_guardian",
            "elder_guardian",
            "desert_temple",
            II,
            2,
            1_500,
            1_250,
            II,
            &["beam_burst", "guardian_summons"][..],
        ),
        (
            "wither_herald",
            "wither",
            "mountain_fortress",
            III,
            3,
            2_000,
            1_500,
            III,
            &["wither_skull_volley", "soul_blast", "summon_minions"][..],
        ),
        (
            "wither_sovereign",
            "wither",
            "obsidian_keep",
            III,
            4,
            3_500,
            2_000,
            IV,
            &[
                "wither_skull_volley",
                "soul_blast",
                "rift_pulse",
                "summon_minions",
            ][..],
        ),
        (
            "ender_dragon",
            "ender_dragon",
            "end_sanctum",
            IV,
            4,
            5_000,
            2_500,
            IV,
            &[
                "wing_sweep",
                "dragon_breath",
                "crystal_resonance",
                "aerial_dive",
            ][..],
        ),
    ];
    for (name, entity, arena, tier, phases, health, damage, reward, abilities) in bosses {
        registry
            .register_boss(BossEncounterDefinition {
                key: key(name),
                entity_key: key(entity),
                arena_structure: key(arena),
                tier,
                phase_count: phases,
                health_multiplier_permille: health,
                damage_multiplier_permille: damage,
                reward_tier: reward,
                ability_keys: abilities.iter().map(|value| key(value)).collect(),
            })
            .expect("built-in boss encounters must be valid");
    }
    let monster_encounters = [
        (
            "camp_zombies",
            "zombie",
            "abandoned_camp",
            I,
            1,
            3,
            1_000,
            1_000,
            220,
        ),
        (
            "mine_spiders",
            "cave_spider",
            "shallow_mine",
            I,
            2,
            4,
            900,
            900,
            180,
        ),
        (
            "tower_skeletons",
            "skeleton",
            "ruined_tower",
            II,
            2,
            4,
            1_100,
            1_000,
            140,
        ),
        (
            "temple_guardians",
            "guardian",
            "desert_temple",
            II,
            2,
            3,
            1_500,
            1_250,
            90,
        ),
        (
            "crypt_husks",
            "husk",
            "ancient_crypt",
            II,
            3,
            5,
            1_200,
            1_100,
            110,
        ),
        (
            "fortress_blazes",
            "blaze",
            "mountain_fortress",
            III,
            2,
            4,
            1_600,
            1_400,
            65,
        ),
        (
            "keep_wither_skeletons",
            "skeleton",
            "obsidian_keep",
            III,
            3,
            5,
            1_800,
            1_600,
            55,
        ),
        (
            "end_sentinels",
            "enderman",
            "end_sanctum",
            IV,
            2,
            3,
            2_200,
            1_800,
            35,
        ),
    ];
    for (name, entity, structure, tier, min_group, max_group, health, damage, weight) in
        monster_encounters
    {
        registry
            .register_monster_encounter(MonsterEncounterDefinition {
                key: key(name),
                entity_key: key(entity),
                structure_key: key(structure),
                tier,
                min_group_size: min_group,
                max_group_size: max_group,
                health_multiplier_permille: health,
                damage_multiplier_permille: damage,
                spawn_weight_permille: weight,
            })
            .expect("built-in monster encounter definitions must be valid");
    }

    registry
}

fn key(name: &str) -> ContentKey {
    ContentKey::new(format!("rustoria:{name}")).expect("static adventure keys are valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_structures_cover_four_tiers_and_multiple_environments() {
        let registry = base_game_adventure_registry();
        assert_eq!(registry.structure_count(), 12);
        for tier in [
            AdventureTier::I,
            AdventureTier::II,
            AdventureTier::III,
            AdventureTier::IV,
        ] {
            assert!(registry.structures_at_tier(tier).next().is_some());
        }
        assert!(registry
            .structures()
            .any(|entry| entry.environment == StructureEnvironment::Nether));
        assert!(registry
            .structures()
            .any(|entry| entry.environment == StructureEnvironment::End));
    }

    #[test]
    fn boss_encounters_have_progressive_phases_stats_and_rewards() {
        let registry = base_game_adventure_registry();
        assert_eq!(registry.boss_count(), 4);
        assert_eq!(registry.monster_encounter_count(), 8);
        assert!(registry.bosses_at_tier(AdventureTier::IV).count() >= 1);
        for tier in [
            AdventureTier::I,
            AdventureTier::II,
            AdventureTier::III,
            AdventureTier::IV,
        ] {
            assert!(registry.monster_encounters_at_tier(tier).next().is_some());
        }
        assert!(registry.monster_encounters().all(|encounter| {
            encounter.min_group_size > 0
                && encounter.max_group_size >= encounter.min_group_size
                && encounter.max_group_size <= 32
                && encounter.health_multiplier_permille >= 900
                && registry.structure(&encounter.structure_key).is_some()
        }));
        assert!(registry.bosses().all(|boss| {
            boss.phase_count >= 2
                && boss.health_multiplier_permille >= 1_000
                && !boss.ability_keys.is_empty()
                && registry.structure(&boss.arena_structure).is_some()
        }));
    }

    #[test]
    fn invalid_structures_and_unlinked_boss_arenas_are_rejected() {
        let mut registry = AdventureRegistry::new();
        assert_eq!(
            registry.register_structure(StructureDefinition {
                key: key("invalid"),
                tier: AdventureTier::I,
                environment: StructureEnvironment::Surface,
                min_footprint: [0, 1],
                max_footprint: [1, 1],
                placement_weight_permille: 10,
                boss_encounter: None,
                has_loot: false,
            }),
            Err(AdventureRegistryError::InvalidStructure)
        );
        assert_eq!(
            registry.register_boss(BossEncounterDefinition {
                key: key("orphan_boss"),
                entity_key: key("wither"),
                arena_structure: key("missing_arena"),
                tier: AdventureTier::III,
                phase_count: 2,
                health_multiplier_permille: 1_000,
                damage_multiplier_permille: 1_000,
                reward_tier: AdventureTier::III,
                ability_keys: vec![key("blast")],
            }),
            Err(AdventureRegistryError::UnknownArena)
        );
    }
}
