//! Runtime boss encounter phase tracking and bounded defeat events.
#![forbid(unsafe_code)]

use crate::{EntityId, EntityManager};
use rustoria_content_registry::{
    AdventureRegistry, AdventureTier, BossEncounterDefinition, ContentKey,
};
use std::collections::BTreeMap;

pub const MAX_ACTIVE_BOSS_ENCOUNTERS: usize = 4;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BossEncounterEvent {
    PhaseChanged {
        encounter: ContentKey,
        boss: EntityId,
        previous_phase: u8,
        current_phase: u8,
        ability: Option<ContentKey>,
    },
    Defeated {
        encounter: ContentKey,
        boss: EntityId,
        reward_tier: AdventureTier,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BossEncounterError {
    UnknownEncounter,
    WrongBossEntity,
    BossNotAlive,
    CapacityReached,
    AlreadyActive,
}

#[derive(Clone, Debug)]
struct ActiveBoss {
    definition: BossEncounterDefinition,
    boss: EntityId,
    maximum_health: u8,
    phase: u8,
}

#[derive(Clone, Debug, Default)]
pub struct BossEncounterManager {
    active: BTreeMap<EntityId, ActiveBoss>,
}

impl BossEncounterManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn start(
        &mut self,
        registry: &AdventureRegistry,
        encounter_key: &ContentKey,
        boss: EntityId,
        entities: &EntityManager,
    ) -> Result<u8, BossEncounterError> {
        if self.active.contains_key(&boss) {
            return Err(BossEncounterError::AlreadyActive);
        }
        if self.active.len() >= MAX_ACTIVE_BOSS_ENCOUNTERS {
            return Err(BossEncounterError::CapacityReached);
        }
        let definition = registry
            .boss(encounter_key)
            .ok_or(BossEncounterError::UnknownEncounter)?;
        let snapshot = entities
            .snapshots()
            .find(|snapshot| snapshot.id == boss)
            .ok_or(BossEncounterError::BossNotAlive)?;
        if snapshot.kind.content_key() != definition.entity_key.as_str() {
            return Err(BossEncounterError::WrongBossEntity);
        }
        self.active.insert(
            boss,
            ActiveBoss {
                definition: definition.clone(),
                boss,
                maximum_health: snapshot.health.max(1),
                phase: 0,
            },
        );
        Ok(0)
    }

    pub fn tick(&mut self, entities: &EntityManager) -> Vec<BossEncounterEvent> {
        let mut events = Vec::new();
        let mut completed = Vec::new();
        for (id, active) in &mut self.active {
            let Some(snapshot) = entities.snapshots().find(|snapshot| snapshot.id == *id) else {
                events.push(BossEncounterEvent::Defeated {
                    encounter: active.definition.key.clone(),
                    boss: active.boss,
                    reward_tier: active.definition.reward_tier,
                });
                completed.push(*id);
                continue;
            };
            let phases = active.definition.phase_count.max(1);
            let damage_taken = u16::from(active.maximum_health.saturating_sub(snapshot.health));
            let phase = ((u32::from(damage_taken) * u32::from(phases))
                / u32::from(active.maximum_health.max(1)))
            .min(u32::from(phases - 1)) as u8;
            if phase > active.phase {
                let previous = active.phase;
                active.phase = phase;
                let ability = active
                    .definition
                    .ability_keys
                    .get(usize::from(phase.saturating_sub(1)))
                    .cloned();
                events.push(BossEncounterEvent::PhaseChanged {
                    encounter: active.definition.key.clone(),
                    boss: active.boss,
                    previous_phase: previous,
                    current_phase: phase,
                    ability,
                });
            }
        }
        for id in completed {
            self.active.remove(&id);
        }
        events
    }

    pub fn cancel(&mut self, boss: EntityId) -> bool {
        self.active.remove(&boss).is_some()
    }

    pub fn scaled_stats(
        definition: &BossEncounterDefinition,
        base_health: u16,
        base_damage: u16,
    ) -> (u16, u16) {
        let health = (u32::from(base_health) * u32::from(definition.health_multiplier_permille)
            + 500)
            / 1_000;
        let damage = (u32::from(base_damage) * u32::from(definition.damage_multiplier_permille)
            + 500)
            / 1_000;
        (
            health.clamp(1, u32::from(u16::MAX)) as u16,
            damage.clamp(0, u32::from(u16::MAX)) as u16,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EntityKind, Vec3};
    use rustoria_content_registry::base_game_adventure_registry;

    fn key(value: &str) -> ContentKey {
        ContentKey::new(format!("rustoria:{value}")).unwrap()
    }

    #[test]
    fn boss_phase_changes_and_defeat_events_follow_live_entity_health() {
        let mut entities = EntityManager::new(1);
        let boss = entities
            .spawn(EntityKind::Wither, Vec3::new(4.0, 2.0, 4.0))
            .unwrap();
        let mut manager = BossEncounterManager::new();
        manager
            .start(
                &base_game_adventure_registry(),
                &key("wither_sovereign"),
                boss,
                &entities,
            )
            .unwrap();
        assert!(manager.tick(&entities).is_empty());
        entities.damage_entity(boss, 30).unwrap();
        let events = manager.tick(&entities);
        assert!(matches!(
            events.as_slice(),
            [BossEncounterEvent::PhaseChanged {
                current_phase: 1,
                ..
            }]
        ));
        entities.damage_entity(boss, 70).unwrap();
        let events = manager.tick(&entities);
        assert!(matches!(
            events.as_slice(),
            [BossEncounterEvent::Defeated {
                reward_tier: AdventureTier::IV,
                ..
            }]
        ));
        assert_eq!(manager.active_count(), 0);
    }
}
