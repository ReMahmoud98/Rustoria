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
pub enum VillagerGender {
    Masculine,
    Feminine,
    Neutral,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum VillagerAgeGroup {
    Youth,
    Adult,
    Elder,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum InteractionKind {
    Talk,
    Trade,
    Gift,
    Compliment,
    Flirt,
    Follow,
    Stay,
    Work,
    Socialize,
    AskForHelp,
    AcceptQuest,
    ShareRumor,
    Celebrate,
    Emote,
    AskDirections,
    ShareMeal,
    InviteToGathering,
    Apologize,
    Warn,
    RequestAid,
    GiveQuestReward,
    Hire,
    Dismiss,
    JoinDefense,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VillagerAppearance {
    pub style: VillagerStyle,
    pub gender: VillagerGender,
    pub age_group: VillagerAgeGroup,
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
    use VillageBiome::*;
    use VillagerAgeGroup::{Adult as AdultAge, Elder as ElderAge, Youth as YouthAge};
    use VillagerGender::{
        Feminine as FeminineGender, Masculine as MasculineGender, Neutral as NeutralGender,
    };
    use VillagerStyle::*;

    let social = vec![
        Talk,
        Gift,
        Compliment,
        Flirt,
        Follow,
        Stay,
        Socialize,
        AskForHelp,
        ShareRumor,
        Emote,
        AskDirections,
        ShareMeal,
        InviteToGathering,
        Apologize,
        Warn,
        RequestAid,
        JoinDefense,
    ];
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
        interactions.extend([
            Trade,
            Work,
            AcceptQuest,
            Celebrate,
            Hire,
            Dismiss,
        ]);
        registry
            .register_profession(ProfessionDefinition {
                profession,
                job_site: key(site),
                workstation_label: label,
                trade_tier_count: tiers,
                available_interactions: interactions,
            })
            .expect("built-in profession definitions are valid");
    }

    for (biome, buildings, roads, landmark, min_b, max_b, min_v, max_v, farms, gathering) in [
        (
            Plains,
            "village_plains",
            "village_road_dirt",
            "village_well",
            5,
            18,
            2,
            16,
            true,
            true,
        ),
        (
            Desert,
            "village_desert",
            "village_road_sandstone",
            "village_desert_well",
            4,
            15,
            2,
            14,
            true,
            true,
        ),
        (
            Savanna,
            "village_savanna",
            "village_road_acacia",
            "village_gathering_hut",
            4,
            14,
            2,
            12,
            true,
            true,
        ),
        (
            Taiga,
            "village_taiga",
            "village_road_spruce",
            "village_taiga_square",
            4,
            13,
            2,
            12,
            true,
            true,
        ),
        (
            Snowy,
            "village_snowy",
            "village_road_snow",
            "village_snowy_square",
            3,
            11,
            2,
            10,
            false,
            true,
        ),
    ] {
        registry
            .register_village(VillageDefinition {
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
            })
            .expect("built-in village definitions are valid");
    }

    for (style, gender, age_group, face, outfit, palette, accessory) in [
        (Classic, MasculineGender, AdultAge, 0, 0, 0, 0),
        (Traveler, FeminineGender, AdultAge, 1, 2, 1, 1),
        (Artisan, NeutralGender, AdultAge, 2, 4, 2, 2),
        (Scholar, MasculineGender, ElderAge, 3, 6, 3, 3),
        (Merchant, FeminineGender, AdultAge, 4, 8, 4, 4),
        (Elder, NeutralGender, ElderAge, 5, 10, 5, 5),
        (Youthful, MasculineGender, YouthAge, 6, 12, 6, 6),
        (Classic, FeminineGender, AdultAge, 7, 14, 7, 7),
        (Traveler, NeutralGender, YouthAge, 8, 16, 8, 8),
        (Artisan, MasculineGender, AdultAge, 9, 18, 9, 9),
        (Scholar, FeminineGender, ElderAge, 10, 20, 10, 10),
        (Merchant, NeutralGender, AdultAge, 11, 22, 11, 11),
        (Elder, MasculineGender, ElderAge, 12, 24, 12, 12),
        (Youthful, FeminineGender, YouthAge, 13, 26, 13, 13),
        (Classic, NeutralGender, YouthAge, 14, 28, 14, 14),
        (Traveler, MasculineGender, ElderAge, 15, 30, 15, 15),
        (Artisan, FeminineGender, YouthAge, 0, 1, 2, 3),
        (Scholar, NeutralGender, AdultAge, 1, 3, 4, 5),
        (Merchant, MasculineGender, YouthAge, 2, 5, 6, 7),
        (Elder, FeminineGender, ElderAge, 3, 7, 8, 9),
        (Youthful, NeutralGender, YouthAge, 4, 9, 10, 11),
    ] {
        registry
            .register_appearance(VillagerAppearance {
                style,
                gender,
                age_group,
                face_variant: face,
                outfit_variant: outfit,
                accent_palette: palette,
                accessory_variant: accessory,
            })
            .expect("built-in appearance definitions are valid");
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
        assert!(registry.appearances().len() >= 21);
        assert!(registry
            .appearances()
            .iter()
            .any(|a| a.gender == VillagerGender::Masculine));
        assert!(registry
            .appearances()
            .iter()
            .any(|a| a.gender == VillagerGender::Feminine));
        assert!(registry
            .appearances()
            .iter()
            .any(|a| a.gender == VillagerGender::Neutral));
        assert!(registry
            .appearances()
            .iter()
            .any(|a| a.age_group == VillagerAgeGroup::Youth));
        assert!(registry
            .appearances()
            .iter()
            .any(|a| a.age_group == VillagerAgeGroup::Adult));
        assert!(registry
            .appearances()
            .iter()
            .any(|a| a.age_group == VillagerAgeGroup::Elder));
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
        for action in [
            InteractionKind::Talk,
            InteractionKind::Trade,
            InteractionKind::Gift,
            InteractionKind::Compliment,
            InteractionKind::Flirt,
            InteractionKind::Follow,
            InteractionKind::Stay,
            InteractionKind::Work,
            InteractionKind::AskForHelp,
            InteractionKind::AcceptQuest,
            InteractionKind::ShareRumor,
            InteractionKind::Celebrate,
            InteractionKind::AskDirections,
            InteractionKind::ShareMeal,
            InteractionKind::InviteToGathering,
            InteractionKind::RequestAid,
            InteractionKind::JoinDefense,
        ] {
            assert!(farmer.available_interactions.contains(&action));
        }
    }

    #[test]
    fn invalid_village_population_and_appearance_are_rejected() {
        let mut registry = VillageRegistry::new();
        assert_eq!(
            registry.register_village(VillageDefinition {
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
            }),
            Err(VillageRegistryError::InvalidPopulation)
        );
        assert_eq!(
            registry.register_appearance(VillagerAppearance {
                style: VillagerStyle::Classic,
                gender: VillagerGender::Neutral,
                age_group: VillagerAgeGroup::Adult,
                face_variant: 255,
                outfit_variant: 0,
                accent_palette: 0,
                accessory_variant: 0,
            }),
            Err(VillageRegistryError::InvalidAppearance)
        );
    }
}

/// Runtime-facing state for one villager's player relationship and current task.
/// The owning gameplay/session system can persist this compact record later.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VillagerActivity {
    Idle,
    FollowingPlayer,
    WaitingAtHome,
    Working,
    Trading,
    QuestAvailable,
    QuestAccepted,
    Gathering,
    DefendingVillage,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VillagerActionError {
    InteractionUnavailable,
    TradeUnavailable,
    QuestNotAvailable,
    QuestNotAccepted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VillagerInteractionResult {
    pub activity: VillagerActivity,
    pub relationship_points: u8,
    pub interaction_count: u16,
    pub quest_accepted: bool,
}

/// Version-independent data needed to persist and validate a villager's social/task state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VillagerInteractionSnapshot {
    pub activity: VillagerActivity,
    pub relationship_points: u8,
    pub interaction_count: u16,
    pub cooldown_ticks: u8,
    pub activity_ticks_remaining: u16,
    pub quest_available: bool,
    pub quest_accepted: bool,
}

/// Bounded, deterministic interaction state. It intentionally contains no
/// renderer/UI references, so Android and other frontends use the same rules.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VillagerInteractionState {
    activity: VillagerActivity,
    relationship_points: u8,
    interaction_count: u16,
    cooldown_ticks: u8,
    activity_ticks_remaining: u16,
    quest_available: bool,
    quest_accepted: bool,
}

impl Default for VillagerInteractionState {
    fn default() -> Self {
        Self::new()
    }
}

impl VillagerInteractionState {
    pub const fn new() -> Self {
        Self {
            activity: VillagerActivity::Idle,
            relationship_points: 0,
            interaction_count: 0,
            cooldown_ticks: 0,
            activity_ticks_remaining: 0,
            quest_available: false,
            quest_accepted: false,
        }
    }

    pub const fn activity(&self) -> VillagerActivity {
        self.activity
    }

    pub const fn relationship_points(&self) -> u8 {
        self.relationship_points
    }

    pub const fn interaction_count(&self) -> u16 {
        self.interaction_count
    }

    pub const fn quest_accepted(&self) -> bool {
        self.quest_accepted
    }

    pub const fn snapshot(&self) -> VillagerInteractionSnapshot {
        VillagerInteractionSnapshot {
            activity: self.activity,
            relationship_points: self.relationship_points,
            interaction_count: self.interaction_count,
            cooldown_ticks: self.cooldown_ticks,
            activity_ticks_remaining: self.activity_ticks_remaining,
            quest_available: self.quest_available,
            quest_accepted: self.quest_accepted,
        }
    }

    pub fn from_snapshot(snapshot: VillagerInteractionSnapshot) -> Option<Self> {
        if snapshot.relationship_points > 100
            || snapshot.cooldown_ticks > 2
            || snapshot.activity_ticks_remaining > 1_200
            || (snapshot.quest_available && snapshot.quest_accepted)
            || (snapshot.activity == VillagerActivity::QuestAvailable && !snapshot.quest_available)
            || (snapshot.activity == VillagerActivity::QuestAccepted && !snapshot.quest_accepted)
            || (snapshot.quest_available && snapshot.activity != VillagerActivity::QuestAvailable)
            || (snapshot.quest_accepted && snapshot.activity != VillagerActivity::QuestAccepted)
        {
            return None;
        }
        Some(Self {
            activity: snapshot.activity,
            relationship_points: snapshot.relationship_points,
            interaction_count: snapshot.interaction_count,
            cooldown_ticks: snapshot.cooldown_ticks,
            activity_ticks_remaining: snapshot.activity_ticks_remaining,
            quest_available: snapshot.quest_available,
            quest_accepted: snapshot.quest_accepted,
        })
    }

    pub fn offer_quest(&mut self) {
        if !self.quest_accepted {
            self.quest_available = true;
            self.activity = VillagerActivity::QuestAvailable;
            self.activity_ticks_remaining = 0;
        }
    }

    pub fn interact(
        &mut self,
        profession: &ProfessionDefinition,
        action: InteractionKind,
        trade_available: bool,
    ) -> Result<VillagerInteractionResult, VillagerActionError> {
        if !profession.available_interactions.contains(&action) {
            return Err(VillagerActionError::InteractionUnavailable);
        }
        if action == InteractionKind::Trade && !trade_available {
            return Err(VillagerActionError::TradeUnavailable);
        }
        if action == InteractionKind::AcceptQuest && !self.quest_available {
            return Err(VillagerActionError::QuestNotAvailable);
        }
        if self.cooldown_ticks > 0
            && matches!(
                action,
                InteractionKind::Gift | InteractionKind::ShareRumor | InteractionKind::Flirt
            )
        {
            return Err(VillagerActionError::InteractionUnavailable);
        }

        self.interaction_count = self.interaction_count.saturating_add(1);
        self.cooldown_ticks = 2;
        match action {
            InteractionKind::Talk => self.adjust_relationship(1),
            InteractionKind::Gift => self.adjust_relationship(5),
            InteractionKind::Compliment => self.adjust_relationship(3),
            InteractionKind::Flirt => self.adjust_relationship(4),
            InteractionKind::ShareRumor => self.adjust_relationship(2),
            InteractionKind::Celebrate => self.adjust_relationship(2),
            InteractionKind::Trade => {
                self.set_timed_activity(VillagerActivity::Trading, 40);
                self.adjust_relationship(1);
            }
            InteractionKind::Follow => {
                self.set_timed_activity(VillagerActivity::FollowingPlayer, 600)
            }
            InteractionKind::Stay => {
                self.set_timed_activity(VillagerActivity::WaitingAtHome, 1_200)
            }
            InteractionKind::Work => self.set_timed_activity(VillagerActivity::Working, 600),
            InteractionKind::AskForHelp
            | InteractionKind::Emote
            | InteractionKind::Socialize
            | InteractionKind::AskDirections
            | InteractionKind::ShareMeal
            | InteractionKind::Apologize
            | InteractionKind::Warn => self.adjust_relationship(1),
            InteractionKind::InviteToGathering => {
                self.set_timed_activity(VillagerActivity::Gathering, 600);
                self.adjust_relationship(1);
            }
            InteractionKind::RequestAid => {
                self.set_timed_activity(VillagerActivity::FollowingPlayer, 600);
                self.adjust_relationship(1);
            }
            InteractionKind::JoinDefense => {
                self.set_timed_activity(VillagerActivity::DefendingVillage, 400);
                self.adjust_relationship(2);
            }
            InteractionKind::GiveQuestReward => self.adjust_relationship(5),
            InteractionKind::Hire => {
                self.set_timed_activity(VillagerActivity::FollowingPlayer, 600);
                self.adjust_relationship(2);
            }
            InteractionKind::Dismiss => {
                self.set_timed_activity(VillagerActivity::WaitingAtHome, 1_200)
            }
            InteractionKind::AcceptQuest => {
                self.quest_available = false;
                self.quest_accepted = true;
                self.activity = VillagerActivity::QuestAccepted;
                self.activity_ticks_remaining = 0;
                self.adjust_relationship(2);
            }
        }
        Ok(VillagerInteractionResult {
            activity: self.activity,
            relationship_points: self.relationship_points,
            interaction_count: self.interaction_count,
            quest_accepted: self.quest_accepted,
        })
    }

    pub fn complete_quest(&mut self) -> Result<(), VillagerActionError> {
        if !self.quest_accepted {
            return Err(VillagerActionError::QuestNotAccepted);
        }
        self.quest_accepted = false;
        self.activity = VillagerActivity::Idle;
        self.activity_ticks_remaining = 0;
        self.adjust_relationship(10);
        Ok(())
    }

    /// Advances interaction cooldowns and expires temporary player directives.
    /// Expiry returns the villager to its registry-driven daily schedule.
    pub fn tick(&mut self) {
        self.cooldown_ticks = self.cooldown_ticks.saturating_sub(1);
        if self.activity_ticks_remaining > 0 {
            self.activity_ticks_remaining -= 1;
            if self.activity_ticks_remaining == 0
                && !matches!(
                    self.activity,
                    VillagerActivity::QuestAvailable | VillagerActivity::QuestAccepted
                )
            {
                self.activity = VillagerActivity::Idle;
            }
        }
    }

    fn set_timed_activity(&mut self, activity: VillagerActivity, duration_ticks: u16) {
        self.activity = activity;
        self.activity_ticks_remaining = duration_ticks;
    }

    fn adjust_relationship(&mut self, amount: u8) {
        self.relationship_points = self.relationship_points.saturating_add(amount).min(100);
    }
}

#[cfg(test)]
mod interaction_tests {
    use super::*;

    #[test]
    fn villager_interactions_change_activity_and_relationship_state() {
        let registry = base_game_village_registry();
        let farmer = registry.profession(Profession::Farmer).unwrap();
        let mut state = VillagerInteractionState::new();
        let talk = state
            .interact(farmer, InteractionKind::Talk, false)
            .unwrap();
        assert_eq!(talk.relationship_points, 1);
        let follow = state
            .interact(farmer, InteractionKind::Follow, false)
            .unwrap();
        assert_eq!(follow.activity, VillagerActivity::FollowingPlayer);
        state.tick();
        state.tick();
        let gift = state
            .interact(farmer, InteractionKind::Gift, false)
            .unwrap();
        assert_eq!(gift.relationship_points, 6);
        assert_eq!(gift.interaction_count, 3);
    }

    #[test]
    fn expanded_social_actions_drive_gathering_defense_and_dismissal_states() {
        let registry = base_game_village_registry();
        let farmer = registry.profession(Profession::Farmer).unwrap();
        let mut state = VillagerInteractionState::new();

        let gathering = state
            .interact(farmer, InteractionKind::InviteToGathering, false)
            .unwrap();
        assert_eq!(gathering.activity, VillagerActivity::Gathering);

        let defense = state
            .interact(farmer, InteractionKind::JoinDefense, false)
            .unwrap();
        assert_eq!(defense.activity, VillagerActivity::DefendingVillage);

        let dismissed = state
            .interact(farmer, InteractionKind::Dismiss, false)
            .unwrap();
        assert_eq!(dismissed.activity, VillagerActivity::WaitingAtHome);
        assert_eq!(dismissed.relationship_points, 3);
    }

    #[test]
    fn trading_and_quests_require_valid_state() {
        let registry = base_game_village_registry();
        let farmer = registry.profession(Profession::Farmer).unwrap();
        let mut state = VillagerInteractionState::new();
        assert_eq!(
            state.interact(farmer, InteractionKind::Trade, false),
            Err(VillagerActionError::TradeUnavailable)
        );
        assert_eq!(
            state.interact(farmer, InteractionKind::AcceptQuest, false),
            Err(VillagerActionError::QuestNotAvailable)
        );
        // Quest rewards are granted only by successful quest completion, never
        // by invoking the presentation/action enum directly.
        assert_eq!(
            state.interact(farmer, InteractionKind::GiveQuestReward, false),
            Err(VillagerActionError::InteractionUnavailable)
        );
        assert_eq!(state.relationship_points(), 0);
        state.offer_quest();
        assert!(
            state
                .interact(farmer, InteractionKind::AcceptQuest, false)
                .unwrap()
                .quest_accepted
        );
        state.complete_quest().unwrap();
        assert_eq!(state.relationship_points(), 12);
    }

    #[test]
    fn player_directives_expire_and_daily_schedule_can_resume() {
        let registry = base_game_village_registry();
        let farmer = registry.profession(Profession::Farmer).unwrap();
        let mut state = VillagerInteractionState::new();
        state
            .interact(farmer, InteractionKind::Follow, false)
            .unwrap();
        for _ in 0..599 {
            state.tick();
        }
        assert_eq!(state.activity(), VillagerActivity::FollowingPlayer);
        state.tick();
        assert_eq!(state.activity(), VillagerActivity::Idle);
        state
            .interact(farmer, InteractionKind::JoinDefense, false)
            .unwrap();
        for _ in 0..400 {
            state.tick();
        }
        assert_eq!(state.activity(), VillagerActivity::Idle);
    }

    #[test]
    fn relationship_and_interaction_counters_are_bounded() {
        let registry = base_game_village_registry();
        let farmer = registry.profession(Profession::Farmer).unwrap();
        let mut state = VillagerInteractionState::new();
        for _ in 0..120 {
            state.tick();
            let _ = state.interact(farmer, InteractionKind::Talk, false);
        }
        assert_eq!(state.relationship_points(), 100);
        assert_eq!(state.interaction_count(), 120);
    }
}
