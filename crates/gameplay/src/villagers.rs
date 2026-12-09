//! Bounded runtime village agents: schedules, player interactions, and steering.
#![forbid(unsafe_code)]

use crate::{EntityId, EntityKind, EntityManager, Vec3};
use rustoria_content_registry::villages::{
    InteractionKind, Profession, VillageRegistry, VillagerActionError, VillagerActivity,
    VillagerInteractionResult, VillagerInteractionState,
};
use std::collections::BTreeMap;

pub const MAX_VILLAGER_AGENTS: usize = 64;
pub const VILLAGE_DAY_TICKS: u32 = 24_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VillagerHome {
    pub home: Vec3,
    pub workstation: Vec3,
    pub gathering_point: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VillagerDirective {
    pub entity: EntityId,
    pub profession: Profession,
    pub activity: VillagerActivity,
    pub target: Vec3,
    pub relationship_points: u8,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VillagerTickReport {
    pub updated: u8,
    pub following: u8,
    pub working: u8,
    pub gathering: u8,
    pub at_home: u8,
    pub defending: u8,
    pub invalid_entities: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VillagerRuntimeError {
    CapacityReached,
    NotVillager,
    InvalidPosition,
    AlreadyRegistered,
    UnknownVillager,
    UnknownProfession,
    Interaction(VillagerActionError),
}

impl From<VillagerActionError> for VillagerRuntimeError {
    fn from(value: VillagerActionError) -> Self {
        Self::Interaction(value)
    }
}

#[derive(Clone, Copy, Debug)]
struct VillagerAgent {
    profession: Profession,
    home: VillagerHome,
    interaction: VillagerInteractionState,
}

#[derive(Clone, Debug, Default)]
pub struct VillagerManager {
    agents: BTreeMap<EntityId, VillagerAgent>,
}

impl VillagerManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.agents.len()
    }

    pub fn is_empty(&self) -> bool {
        self.agents.is_empty()
    }

    pub fn register(
        &mut self,
        entities: &EntityManager,
        registry: &VillageRegistry,
        id: EntityId,
        profession: Profession,
        home: VillagerHome,
    ) -> Result<(), VillagerRuntimeError> {
        if self.agents.len() >= MAX_VILLAGER_AGENTS {
            return Err(VillagerRuntimeError::CapacityReached);
        }
        if self.agents.contains_key(&id) {
            return Err(VillagerRuntimeError::AlreadyRegistered);
        }
        if registry.profession(profession).is_none() {
            return Err(VillagerRuntimeError::UnknownProfession);
        }
        if ![home.home, home.workstation, home.gathering_point]
            .iter()
            .all(|position| valid_position(*position))
        {
            return Err(VillagerRuntimeError::InvalidPosition);
        }
        let entity = entities
            .snapshots()
            .find(|snapshot| snapshot.id == id)
            .ok_or(VillagerRuntimeError::UnknownVillager)?;
        if entity.kind != EntityKind::Villager {
            return Err(VillagerRuntimeError::NotVillager);
        }
        self.agents.insert(
            id,
            VillagerAgent {
                profession,
                home,
                interaction: VillagerInteractionState::new(),
            },
        );
        Ok(())
    }

    pub fn remove(&mut self, entities: &mut EntityManager, id: EntityId) -> bool {
        let removed = self.agents.remove(&id).is_some();
        let _ = entities.set_villager_navigation_target(id, None);
        removed
    }

    pub fn interact(
        &mut self,
        registry: &VillageRegistry,
        id: EntityId,
        action: InteractionKind,
        trade_available: bool,
    ) -> Result<VillagerInteractionResult, VillagerRuntimeError> {
        let agent = self
            .agents
            .get_mut(&id)
            .ok_or(VillagerRuntimeError::UnknownVillager)?;
        let profession = registry
            .profession(agent.profession)
            .ok_or(VillagerRuntimeError::UnknownProfession)?;
        Ok(agent
            .interaction
            .interact(profession, action, trade_available)?)
    }

    pub fn offer_quest(&mut self, id: EntityId) -> Result<(), VillagerRuntimeError> {
        self.agents
            .get_mut(&id)
            .ok_or(VillagerRuntimeError::UnknownVillager)?
            .interaction
            .offer_quest();
        Ok(())
    }

    pub fn complete_quest(&mut self, id: EntityId) -> Result<(), VillagerRuntimeError> {
        self.agents
            .get_mut(&id)
            .ok_or(VillagerRuntimeError::UnknownVillager)?
            .interaction
            .complete_quest()?;
        Ok(())
    }

    pub fn tick(
        &mut self,
        entities: &mut EntityManager,
        day_tick: u32,
        player_position: Vec3,
    ) -> VillagerTickReport {
        let mut report = VillagerTickReport::default();
        let time = day_tick % VILLAGE_DAY_TICKS;
        self.agents.retain(|id, agent| {
            if entities
                .snapshots()
                .all(|snapshot| snapshot.id != *id || snapshot.kind != EntityKind::Villager)
            {
                let _ = entities.set_villager_navigation_target(*id, None);
                report.invalid_entities = report.invalid_entities.saturating_add(1);
                return false;
            }

            agent.interaction.tick();
            let scheduled = scheduled_activity(time);
            let activity = match agent.interaction.activity() {
                VillagerActivity::FollowingPlayer
                | VillagerActivity::WaitingAtHome
                | VillagerActivity::Working
                | VillagerActivity::Trading
                | VillagerActivity::Gathering
                | VillagerActivity::DefendingVillage => agent.interaction.activity(),
                VillagerActivity::Idle
                | VillagerActivity::QuestAvailable
                | VillagerActivity::QuestAccepted => scheduled,
            };
            let target = match activity {
                VillagerActivity::FollowingPlayer | VillagerActivity::DefendingVillage => {
                    player_position
                }
                VillagerActivity::WaitingAtHome
                | VillagerActivity::Idle
                | VillagerActivity::QuestAvailable
                | VillagerActivity::QuestAccepted => agent.home.home,
                VillagerActivity::Working | VillagerActivity::Trading => agent.home.workstation,
                VillagerActivity::Gathering => agent.home.gathering_point,
            };
            if !valid_position(target) {
                report.invalid_entities = report.invalid_entities.saturating_add(1);
                let _ = entities.set_villager_navigation_target(*id, None);
                return true;
            }

            let _ = entities.set_villager_navigation_target(*id, Some(target));
            report.updated = report.updated.saturating_add(1);
            match activity {
                VillagerActivity::FollowingPlayer => {
                    report.following = report.following.saturating_add(1)
                }
                VillagerActivity::Working | VillagerActivity::Trading => {
                    report.working = report.working.saturating_add(1)
                }
                VillagerActivity::Gathering => {
                    report.gathering = report.gathering.saturating_add(1)
                }
                VillagerActivity::WaitingAtHome | VillagerActivity::Idle => {
                    report.at_home = report.at_home.saturating_add(1)
                }
                VillagerActivity::DefendingVillage => {
                    report.defending = report.defending.saturating_add(1)
                }
                VillagerActivity::QuestAvailable | VillagerActivity::QuestAccepted => {}
            }
            true
        });
        report
    }

    pub fn interaction_state(&self, id: EntityId) -> Option<(VillagerActivity, u8, u16, bool)> {
        let state = &self.agents.get(&id)?.interaction;
        Some((
            state.activity(),
            state.relationship_points(),
            state.interaction_count(),
            state.quest_accepted(),
        ))
    }
}

fn scheduled_activity(time: u32) -> VillagerActivity {
    match time {
        1_000..=8_999 => VillagerActivity::Working,
        9_000..=11_999 => VillagerActivity::Gathering,
        12_000..=12_999 => VillagerActivity::Idle,
        _ => VillagerActivity::WaitingAtHome,
    }
}

fn valid_position(position: Vec3) -> bool {
    [position.x, position.y, position.z]
        .iter()
        .all(|value| value.is_finite() && value.abs() <= 30_000_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_content_registry::villages::base_game_village_registry;

    #[test]
    fn villagers_follow_daily_schedule_and_player_commands() {
        let mut entities = EntityManager::new(7);
        let id = entities
            .spawn(EntityKind::Villager, Vec3::new(4.0, 2.0, 4.0))
            .unwrap();
        let registry = base_game_village_registry();
        let mut manager = VillagerManager::new();
        manager
            .register(
                &entities,
                &registry,
                id,
                Profession::Farmer,
                VillagerHome {
                    home: Vec3::new(2.0, 2.0, 2.0),
                    workstation: Vec3::new(8.0, 2.0, 8.0),
                    gathering_point: Vec3::new(6.0, 2.0, 6.0),
                },
            )
            .unwrap();
        assert_eq!(
            manager.tick(&mut entities, 2_000, Vec3::default()).working,
            1
        );
        manager
            .interact(&registry, id, InteractionKind::Follow, false)
            .unwrap();
        assert_eq!(
            manager
                .tick(&mut entities, 2_100, Vec3::new(12.0, 2.0, 12.0))
                .following,
            1
        );
        assert!(entities.snapshots().next().unwrap().position.x.is_finite());
    }

    #[test]
    fn manager_rejects_non_villager() {
        let mut entities = EntityManager::new(9);
        let id = entities
            .spawn(EntityKind::Cow, Vec3::new(1.0, 2.0, 1.0))
            .unwrap();
        let mut manager = VillagerManager::new();
        assert_eq!(
            manager.register(
                &entities,
                &base_game_village_registry(),
                id,
                Profession::Farmer,
                VillagerHome {
                    home: Vec3::default(),
                    workstation: Vec3::new(1.0, 0.0, 1.0),
                    gathering_point: Vec3::new(2.0, 0.0, 2.0),
                },
            ),
            Err(VillagerRuntimeError::NotVillager)
        );
    }
}
