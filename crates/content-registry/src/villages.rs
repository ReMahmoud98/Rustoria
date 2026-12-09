//! Built-in village, villager identity, appearance, and interaction catalogue.
//!
//! This is a deterministic content layer. It does not claim that village
//! placement or villager behavior is wired into the live world simulation yet.

#![forbid(unsafe_code)]

use crate::ContentKey;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Profession {
    None,
    Farmer,
    Fisher,
    Shepherd,
    Fletcher,
    Librarian,
    Cartographer,
    Cleric,
    Armorer,
    Weaponsmith,
    Toolsmith,
    Butcher,
    Leatherworker,
    Mason,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum VillageBiome {
    Plains,
    Desert,
    Savanna,
    Taiga,
    Snowy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum VillagerStyle {
    Classic,
    Traveler,
    Artisan,
    Scholar,
    Merchant,
    Elder,
    Youthful,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum InteractionKind {
    Talk,
    Trade,
    Gift,
    Follow,
    Stay,
    Work,
    Socialize,
    AskForHelp,
    AcceptQuest,
    ShareRumor,
    Celebrate,
    Emote,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VillagerAppearance {
    pub style: VillagerStyle,
    pub face_variant: u8,
    pub outfit_variant: u8,
    pub accent_palette: u8,
    pub accessory_variant: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProfessionDefinition {
    pub profession: Profession,
    pub job_site: ContentKey,
    pub workstation_label: &'static str,
    pub trade_tier_count: u8,
    pub available_interactions: Vec<InteractionKind>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VillageDefinition {
    pub biome: VillageBiome,
    pub building_set: ContentKey,
    pub road_set: ContentKey,
    pub landmark: ContentKey,
    pub min_buildings: u8,
    pub max_buildings: u8,
    pub min_villagers: u8,
    pub max_villagers: u8,
    pub has_farms: bool,
    pub has_well_or_gathering_point: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VillageRegistryError {
    DuplicateProfession,
    DuplicateBiome,
    InvalidPopulation,
    InvalidAppearance,
    InvalidProfession,
}

#[derive(Default)]
pub struct VillageRegistry {
    professions: BTreeMap<Profession, ProfessionDefinition>,
    villages: BTreeMap<VillageBiome, VillageDefinition>,
    appearances: Vec<VillagerAppearance>,
}

impl VillageRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_profession(
        &mut self,
        definition: ProfessionDefinition,
    ) -> Result<(), VillageRegistryError> {
        if definition.profession == Profession::None
            || definition.trade_tier_count == 0
            || definition.trade_tier_count > 5
            || definition.available_interactions.is_empty()
        {
            return Err(VillageRegistryError::InvalidProfession);
        }
        if self.professions.contains_key(&definition.profession) {
            return Err(VillageRegistryError::DuplicateProfession);
        }
        self.professions.insert(definition.profession, definition);
        Ok(())
    }

    pub fn register_village(
        &mut self,
        definition: VillageDefinition,
    ) -> Result<(), VillageRegistryError> {
        if definition.min_buildings == 0
            || definition.max_buildings < definition.min_buildings
            || definition.min_villagers == 0
            || definition.max_villagers < definition.min_villagers
            || definition.max_villagers > 64
        {
            return Err(VillageRegistryError::InvalidPopulation);
        }
        if self.villages.contains_key(&definition.biome) {
            return Err(VillageRegistryError::DuplicateBiome);
        }
        self.villages.insert(definition.biome, definition);
        Ok(())
    }

    pub fn register_appearance(
        &mut self,
        appearance: VillagerAppearance,
    ) -> Result<(), VillageRegistryError> {
        if appearance.face_variant > 15
            || appearance.outfit_variant > 31
            || appearance.accent_palette > 15
            || appearance.accessory_variant > 15
        {
            return Err(VillageRegistryError::InvalidAppearance);
        }
        self.appearances.push(appearance);
        Ok(())
    }

    pub fn profession(&self, profession: Profession) -> Option<&ProfessionDefinition> {
        self.professions.get(&profession)
    }

    pub fn village(&self, biome: VillageBiome) -> Option<&VillageDefinition> {
        self.villages.get(&biome)
    }

    pub fn professions(&self) -> impl Iterator<Item = &ProfessionDefinition> {
        self.professions.values()
    }

    pub fn villages(&self) -> impl Iterator<Item = &VillageDefinition> {
        self.villages.values()
    }

    pub fn appearances(&self) -> &[VillagerAppearance] {
        &self.appearances
    }

    pub fn profession_count(&self) -> usize {
        self.professions.len()
    }

    pub fn village_count(&self) -> usize {
        self.villages.len()
    }
}

/// Compiles the initial village set and varied, original villager looks.
/// The palette/style identifiers are renderer-facing data, not finished models.
pub fn base_game_village_registry() -> VillageRegistry {
    use InteractionKind::*;
    use Profession::*;
    use VillagerStyle::*;
    use VillageBiome::*;

    let social = vec![Talk, Gift, Follow, Stay, Socialize, AskForHelp, ShareRumor, Emote];
    let mut registry = VillageRegistry::new();

    for (profession, site, label, tiers) in [
        (Farmer, "composter", "Farmer", 5),
        (Fisher, "barrel", "Fisher", 5),
        (Shepherd, "loom", "Shepherd", 5),
        (Fletcher, "fletching_table", "Fletcher", 5),
        (Librarian, "lectern", "Librarian", 5),
        (Cartographer, "cartography_table", "Cartographer", 5),
        (Cleric, "brewing_stand", "Cleric", 5),
        (Armorer, "blast_furnace", "Armorer", 5),
        (Weaponsmith, "grindstone", "Weaponsmith", 5),
        (Toolsmith, "smithing_table", "Toolsmith", 5),
        (Butcher, "smoker", "Butcher", 5),
        (Leatherworker, "cauldron", "Leatherworker", 5),
        (Mason, "stonecutter", "Mason", 5),
    ] {
        let mut interactions = social.clone();
        interactions.extend([Trade, Work, AcceptQuest, Celebrate]);
        registry.register_profession(ProfessionDefinition {
            profession,
            job_site: key(site),
            workstation_label: label,
            trade_tier_count: tiers,
            available_interactions: interactions,
        }).expect("built-in profession definitions are valid");
    }

    for (biome, buildings, roads, landmark, min_b, max_b, min_v, max_v, farms, gathering) in [
        (Plains, "village_plains", "village_road_dirt", "village_well", 5, 18, 2, 16, true, true),
        (Desert, "village_desert", "village_road_sandstone", "village_desert_well", 4, 15, 2, 14, true, true),
        (Savanna, "village_savanna", "village_road_acacia", "village_gathering_hut", 4, 14, 2, 12, true, true),
        (Taiga, "village_taiga", "village_road_spruce", "village_taiga_square", 4, 13, 2, 12, true, true),
        (Snowy, "village_snowy", "village_road_snow", "village_snowy_square", 3, 11, 2, 10, false, true),
    ] {
        registry.register_village(VillageDefinition {
            biome,
            building_set: key(buildings),
            road_set: key(roads),
            landmark: key(landmark),
            min_buildings: min_b,
            max_buildings: max_b,
            min_villagers: min_v,
            max_villagers: max_v,
            has_farms: farms,
            has_well_or_gathering_point: gathering,
        }).expect("built-in village definitions are valid");
    }

    for (style, face, outfit, palette, accessory) in [
        (Classic, 0, 0, 0, 0),
        (Traveler, 1, 2, 1, 1),
        (Artisan, 2, 4, 2, 2),
        (Scholar, 3, 6, 3, 3),
        (Merchant, 4, 8, 4, 4),
        (Elder, 5, 10, 5, 5),
        (Youthful, 6, 12, 6, 6),
        (Classic, 7, 14, 7, 7),
        (Traveler, 8, 16, 8, 8),
        (Artisan, 9, 18, 9, 9),
        (Scholar, 10, 20, 10, 10),
        (Merchant, 11, 22, 11, 11),
        (Elder, 12, 24, 12, 12),
        (Youthful, 13, 26, 13, 13),
    ] {
        registry.register_appearance(VillagerAppearance {
            style,
            face_variant: face,
            outfit_variant: outfit,
            accent_palette: palette,
            accessory_variant: accessory,
        }).expect("built-in appearance definitions are valid");
    }
    registry
}

fn key(name: &str) -> ContentKey {
    ContentKey::new(format!("rustoria:{name}")).expect("static village content keys are valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn village_catalogue_covers_biomes_and_job_roles() {
        let registry = base_game_village_registry();
        assert_eq!(registry.village_count(), 5);
        assert_eq!(registry.profession_count(), 13);
        assert!(registry.profession(Profession::Farmer).is_some());
        assert!(registry.profession(Profession::Librarian).is_some());
        assert!(registry.profession(Profession::Mason).is_some());
        assert!(registry.village(VillageBiome::Desert).unwrap().has_farms);
        assert!(registry.village(VillageBiome::Snowy).is_some());
        assert!(registry.professions().all(|p| p.trade_tier_count == 5));
    }

    #[test]
    fn villagers_have_many_original_appearance_combinations() {
        let registry = base_game_village_registry();
        assert!(registry.appearances().len() >= 14);
        assert!(registry.appearances().iter().all(|a| {
            a.face_variant <= 15
                && a.outfit_variant <= 31
                && a.accent_palette <= 15
                && a.accessory_variant <= 15
        }));
    }

    #[test]
    fn villager_interactions_include_trade_and_social_actions() {
        let registry = base_game_village_registry();
        let farmer = registry.profession(Profession::Farmer).unwrap();
        for action in [InteractionKind::Talk, InteractionKind::Trade, InteractionKind::Gift,
            InteractionKind::Follow, InteractionKind::Stay, InteractionKind::Work,
            InteractionKind::AskForHelp, InteractionKind::AcceptQuest,
            InteractionKind::ShareRumor, InteractionKind::Celebrate] {
            assert!(farmer.available_interactions.contains(&action));
        }
    }

    #[test]
    fn invalid_village_population_and_appearance_are_rejected() {
        let mut registry = VillageRegistry::new();
        assert_eq!(registry.register_village(VillageDefinition {
            biome: VillageBiome::Plains,
            building_set: key("village_plains"),
            road_set: key("village_road"),
            landmark: key("village_well"),
            min_buildings: 0,
            max_buildings: 1,
            min_villagers: 1,
            max_villagers: 2,
            has_farms: true,
            has_well_or_gathering_point: true,
        }), Err(VillageRegistryError::InvalidPopulation));
        assert_eq!(registry.register_appearance(VillagerAppearance {
            style: VillagerStyle::Classic,
            face_variant: 255,
            outfit_variant: 0,
            accent_palette: 0,
            accessory_variant: 0,
        }), Err(VillageRegistryError::InvalidAppearance));
    }
}
