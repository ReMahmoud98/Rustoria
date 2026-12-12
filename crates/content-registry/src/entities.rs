//! Stable, data-driven built-in creature and projectile catalogue.
//!
//! These definitions describe gameplay identity and bounded physical/combat
//! properties. They do not imply that every archetype has a complete AI,
//! animation, model, spawn rule, or renderer yet.

#![forbid(unsafe_code)]

use crate::ContentKey;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum EntityClass {
    Passive,
    Neutral,
    Hostile,
    Boss,
    Villager,
    Utility,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum SpawnGroup {
    Animal,
    Monster,
    Ambient,
    Water,
    Structure,
    None,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EntityDefinition {
    pub class: EntityClass,
    pub spawn_group: SpawnGroup,
    pub width: f32,
    pub height: f32,
    pub max_health: u16,
    pub movement_speed: f32,
    pub attack_damage: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityAiDefinition {
    pub notice_distance: f32,
    pub flee_distance: f32,
    pub attack_distance: f32,
    pub attack_cooldown_seconds: f32,
    pub despawn_distance: f32,
    pub natural_spawn_min_distance: f32,
    pub natural_spawn_max_distance: f32,
    pub natural_spawn_min_light: u8,
    pub natural_spawn_max_light: u8,
    pub natural_spawn_weight_permille: u16,
    /// Optional built-in projectile used by ranged hostile archetypes.
    pub ranged_projectile: Option<ProjectileKind>,
    pub ranged_attack_min_distance: f32,
    pub ranged_attack_max_distance: f32,
    pub ranged_projectile_speed: f32,
    pub ranged_attack_cooldown_seconds: f32,
}

impl Default for EntityAiDefinition {
    fn default() -> Self {
        Self {
            notice_distance: 14.0,
            flee_distance: 5.0,
            attack_distance: 1.25,
            attack_cooldown_seconds: 1.0,
            despawn_distance: 48.0,
            natural_spawn_min_distance: 8.0,
            natural_spawn_max_distance: 24.0,
            natural_spawn_min_light: 0,
            natural_spawn_max_light: 15,
            natural_spawn_weight_permille: 0,
            ranged_projectile: None,
            ranged_attack_min_distance: 0.0,
            ranged_attack_max_distance: 0.0,
            ranged_projectile_speed: 0.0,
            ranged_attack_cooldown_seconds: 0.0,
        }
    }
}

impl EntityAiDefinition {
    pub const fn for_archetype(class: EntityClass, group: SpawnGroup) -> Self {
        let (min_light, max_light) = match class {
            EntityClass::Hostile | EntityClass::Boss => (0, 7),
            EntityClass::Passive => (9, 15),
            EntityClass::Neutral | EntityClass::Villager | EntityClass::Utility => (0, 15),
        };
        let weight = match (class, group) {
            (EntityClass::Hostile, SpawnGroup::Monster) => 350,
            (EntityClass::Passive, SpawnGroup::Animal) => 250,
            (EntityClass::Passive, SpawnGroup::Ambient) => 100,
            (EntityClass::Passive, SpawnGroup::Water) => 150,
            (EntityClass::Neutral, SpawnGroup::Animal) => 150,
            (EntityClass::Neutral, SpawnGroup::Monster) => 200,
            _ => 0,
        };
        let (notice_distance, flee_distance, attack_distance, attack_cooldown_seconds) = match class
        {
            EntityClass::Hostile => (14.0, 0.0, 1.25, 1.0),
            EntityClass::Boss => (18.0, 0.0, 2.5, 1.5),
            EntityClass::Neutral => (10.0, 0.0, 1.25, 1.25),
            EntityClass::Passive => (0.0, 5.0, 0.0, 1.0),
            EntityClass::Villager | EntityClass::Utility => (0.0, 0.0, 0.0, 1.0),
        };
        Self {
            notice_distance,
            flee_distance,
            attack_distance,
            attack_cooldown_seconds,
            despawn_distance: 48.0,
            natural_spawn_min_distance: 8.0,
            natural_spawn_max_distance: 24.0,
            natural_spawn_min_light: min_light,
            natural_spawn_max_light: max_light,
            natural_spawn_weight_permille: weight,
            ranged_projectile: None,
            ranged_attack_min_distance: 0.0,
            ranged_attack_max_distance: 0.0,
            ranged_projectile_speed: 0.0,
            ranged_attack_cooldown_seconds: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum ProjectileKind {
    Arrow,
    Snowball,
    Egg,
    Fireball,
    SmallFireball,
    SplashPotion,
    ExperienceBottle,
    EnderPearl,
    FishingBobber,
    WitherSkull,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectileDefinition {
    pub kind: ProjectileKind,
    pub width: f32,
    pub height: f32,
    pub base_damage: u16,
    pub gravity_milli: u16,
    pub lifetime_ticks: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntityRegistryError {
    DuplicateEntity,
    DuplicateProjectile,
    InvalidDimensions,
    InvalidHealth,
    InvalidMovement,
    InvalidAttack,
    InvalidProjectile,
    DuplicateAiDefinition,
    UnknownEntityForAi,
    InvalidAiDefinition,
}

#[derive(Default)]
pub struct EntityRegistry {
    entities: BTreeMap<ContentKey, EntityDefinition>,
    ai_definitions: BTreeMap<ContentKey, EntityAiDefinition>,
    projectiles: BTreeMap<ContentKey, ProjectileDefinition>,
}

impl EntityRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_entity(
        &mut self,
        key: ContentKey,
        definition: EntityDefinition,
    ) -> Result<(), EntityRegistryError> {
        if !definition.width.is_finite()
            || !definition.height.is_finite()
            || definition.width <= 0.0
            || definition.height <= 0.0
            || definition.width > 16.0
            || definition.height > 32.0
        {
            return Err(EntityRegistryError::InvalidDimensions);
        }
        if definition.max_health == 0 {
            return Err(EntityRegistryError::InvalidHealth);
        }
        if !definition.movement_speed.is_finite()
            || definition.movement_speed < 0.0
            || definition.movement_speed > 32.0
        {
            return Err(EntityRegistryError::InvalidMovement);
        }
        if definition.attack_damage > 10_000 {
            return Err(EntityRegistryError::InvalidAttack);
        }
        if self.entities.contains_key(&key) {
            return Err(EntityRegistryError::DuplicateEntity);
        }
        self.entities.insert(key, definition);
        Ok(())
    }

    pub fn register_ai_definition(
        &mut self,
        key: ContentKey,
        definition: EntityAiDefinition,
    ) -> Result<(), EntityRegistryError> {
        if !self.entities.contains_key(&key) {
            return Err(EntityRegistryError::UnknownEntityForAi);
        }
        if !definition.notice_distance.is_finite()
            || !definition.flee_distance.is_finite()
            || !definition.attack_distance.is_finite()
            || !definition.attack_cooldown_seconds.is_finite()
            || !definition.despawn_distance.is_finite()
            || !definition.natural_spawn_min_distance.is_finite()
            || !definition.natural_spawn_max_distance.is_finite()
            || !(0.0..=128.0).contains(&definition.notice_distance)
            || !(0.0..=128.0).contains(&definition.flee_distance)
            || !(0.0..=16.0).contains(&definition.attack_distance)
            || !(0.0..=60.0).contains(&definition.attack_cooldown_seconds)
            || !(8.0..=256.0).contains(&definition.despawn_distance)
            || definition.natural_spawn_min_distance < 0.0
            || definition.natural_spawn_max_distance <= definition.natural_spawn_min_distance
            || definition.natural_spawn_max_distance > 128.0
            || definition.natural_spawn_min_light > definition.natural_spawn_max_light
            || definition.natural_spawn_max_light > 15
            || definition.natural_spawn_weight_permille > 1_000
            || !definition.ranged_attack_min_distance.is_finite()
            || !definition.ranged_attack_max_distance.is_finite()
            || !definition.ranged_projectile_speed.is_finite()
            || !definition.ranged_attack_cooldown_seconds.is_finite()
            || match definition.ranged_projectile {
                Some(_) => {
                    definition.ranged_attack_min_distance < 1.0
                        || definition.ranged_attack_max_distance
                            <= definition.ranged_attack_min_distance
                        || definition.ranged_attack_max_distance > 128.0
                        || !(0.1..=100.0).contains(&definition.ranged_projectile_speed)
                        || !(0.1..=60.0).contains(&definition.ranged_attack_cooldown_seconds)
                }
                None => {
                    definition.ranged_attack_min_distance != 0.0
                        || definition.ranged_attack_max_distance != 0.0
                        || definition.ranged_projectile_speed != 0.0
                        || definition.ranged_attack_cooldown_seconds != 0.0
                }
            }
        {
            return Err(EntityRegistryError::InvalidAiDefinition);
        }
        if self.ai_definitions.contains_key(&key) {
            return Err(EntityRegistryError::DuplicateAiDefinition);
        }
        self.ai_definitions.insert(key, definition);
        Ok(())
    }

    pub fn ai_definition(&self, key: &ContentKey) -> Option<&EntityAiDefinition> {
        self.ai_definitions.get(key)
    }

    pub fn register_projectile(
        &mut self,
        key: ContentKey,
        definition: ProjectileDefinition,
    ) -> Result<(), EntityRegistryError> {
        if !definition.width.is_finite()
            || !definition.height.is_finite()
            || definition.width <= 0.0
            || definition.height <= 0.0
            || definition.width > 4.0
            || definition.height > 4.0
            || definition.lifetime_ticks == 0
            || definition.gravity_milli > 20_000
        {
            return Err(EntityRegistryError::InvalidProjectile);
        }
        if self.projectiles.contains_key(&key) {
            return Err(EntityRegistryError::DuplicateProjectile);
        }
        self.projectiles.insert(key, definition);
        Ok(())
    }

    pub fn entity(&self, key: &ContentKey) -> Option<&EntityDefinition> {
        self.entities.get(key)
    }

    pub fn projectile(&self, key: &ContentKey) -> Option<&ProjectileDefinition> {
        self.projectiles.get(key)
    }

    /// Resolves a projectile kind to its stable registered content key.
    pub fn projectile_key_for_kind(&self, kind: ProjectileKind) -> Option<&ContentKey> {
        self.projectiles
            .iter()
            .find_map(|(key, definition)| (definition.kind == kind).then_some(key))
    }

    pub fn entities(&self) -> impl Iterator<Item = (&ContentKey, &EntityDefinition)> {
        self.entities.iter()
    }

    pub fn projectiles(&self) -> impl Iterator<Item = (&ContentKey, &ProjectileDefinition)> {
        self.projectiles.iter()
    }

    pub fn entity_count(&self) -> usize {
        self.entities.len()
    }

    pub fn projectile_count(&self) -> usize {
        self.projectiles.len()
    }
}

/// Builds the initial Java-1.10.2-era creature catalogue using Rustoria's
/// stable keys and original implementation data. Values are gameplay starting
/// points, not a claim of complete AI or visual parity.
type CreatureRow = (
    &'static str,
    EntityClass,
    SpawnGroup,
    f32,
    f32,
    u16,
    f32,
    u16,
);

pub fn register_base_game_entities(
    registry: &mut EntityRegistry,
) -> Result<(), EntityRegistryError> {
    use EntityClass::*;
    use SpawnGroup::*;

    let creatures: &[CreatureRow] = &[
        ("bat", Passive, Ambient, 0.5, 0.9, 6, 0.7, 0),
        ("blaze", Hostile, Monster, 0.6, 1.8, 20, 0.23, 6),
        ("cave_spider", Hostile, Monster, 0.7, 0.5, 12, 0.3, 2),
        ("chicken", Passive, Animal, 0.4, 0.7, 4, 0.25, 0),
        ("cow", Passive, Animal, 0.9, 1.4, 10, 0.2, 0),
        ("creeper", Hostile, Monster, 0.6, 1.7, 20, 0.25, 49),
        ("donkey", Passive, Animal, 1.4, 1.5, 15, 0.225, 0),
        ("elder_guardian", Boss, Water, 1.9975, 1.9975, 80, 0.5, 8),
        ("enderman", Neutral, Monster, 0.6, 2.9, 40, 0.3, 7),
        ("endermite", Hostile, Monster, 0.4, 0.3, 8, 0.25, 2),
        ("ender_dragon", Boss, Structure, 16.0, 8.0, 200, 0.7, 10),
        ("ghast", Hostile, Monster, 4.0, 4.0, 10, 0.1, 17),
        ("giant", Hostile, None, 3.6, 12.0, 100, 0.5, 26),
        ("guardian", Hostile, Water, 0.85, 0.85, 30, 0.5, 6),
        ("horse", Passive, Animal, 1.4, 1.6, 30, 0.225, 0),
        ("husk", Hostile, Monster, 0.6, 1.95, 20, 0.23, 3),
        ("iron_golem", Neutral, Structure, 1.4, 2.7, 100, 0.25, 15),
        ("magma_cube", Hostile, Monster, 1.0, 1.0, 16, 0.25, 6),
        ("mooshroom", Passive, Animal, 0.9, 1.4, 10, 0.2, 0),
        ("mule", Passive, Animal, 1.4, 1.6, 15, 0.225, 0),
        ("ocelot", Passive, Animal, 0.6, 0.7, 10, 0.3, 0),
        ("pig", Passive, Animal, 0.9, 0.9, 10, 0.25, 0),
        ("rabbit", Passive, Animal, 0.4, 0.5, 3, 0.3, 0),
        ("sheep", Passive, Animal, 0.9, 1.3, 8, 0.23, 0),
        ("shulker", Hostile, Structure, 1.0, 1.0, 30, 0.0, 4),
        ("silverfish", Hostile, Monster, 0.4, 0.3, 8, 0.25, 1),
        ("skeleton", Hostile, Monster, 0.6, 1.99, 20, 0.25, 4),
        ("skeleton_horse", Passive, Animal, 1.4, 1.6, 15, 0.2, 0),
        ("slime", Hostile, Monster, 1.0, 1.0, 16, 0.25, 4),
        ("snow_golem", Utility, Structure, 0.7, 1.9, 4, 0.2, 0),
        ("spider", Hostile, Monster, 1.4, 0.9, 16, 0.3, 2),
        ("squid", Passive, Water, 0.8, 0.8, 10, 0.2, 0),
        ("stray", Hostile, Monster, 0.6, 1.99, 20, 0.25, 4),
        ("villager", Villager, Structure, 0.6, 1.8, 20, 0.5, 0),
        ("witch", Hostile, Monster, 0.6, 1.95, 26, 0.25, 0),
        ("wither", Boss, Structure, 0.9, 3.5, 300, 0.6, 12),
        ("wolf", Neutral, Animal, 0.6, 0.85, 8, 0.3, 4),
        ("zombie", Hostile, Monster, 0.6, 1.95, 20, 0.23, 3),
        ("zombie_horse", Passive, Animal, 1.4, 1.6, 15, 0.2, 0),
        ("zombie_pigman", Neutral, Monster, 0.6, 1.95, 20, 0.23, 5),
        ("zombie_villager", Hostile, Monster, 0.6, 1.95, 20, 0.23, 3),
    ];

    for &(name, class, spawn_group, width, height, max_health, movement_speed, attack_damage) in
        creatures
    {
        registry.register_entity(
            key(name),
            EntityDefinition {
                class,
                spawn_group,
                width,
                height,
                max_health,
                movement_speed,
                attack_damage,
            },
        )?;
        let mut ai = EntityAiDefinition::for_archetype(class, spawn_group);
        let ranged = match name {
            "skeleton" | "stray" => Some((ProjectileKind::Arrow, 4.0, 20.0, 18.0, 2.0)),
            "blaze" => Some((ProjectileKind::SmallFireball, 3.0, 16.0, 9.0, 3.0)),
            "ghast" => Some((ProjectileKind::Fireball, 8.0, 32.0, 7.0, 4.0)),
            "wither" => Some((ProjectileKind::WitherSkull, 4.0, 24.0, 10.0, 2.5)),
            _ => std::option::Option::None,
        };
        if name == "creeper" {
            ai.attack_distance = 0.0;
        }
        if name == "bat" {
            ai.natural_spawn_min_light = 0;
            ai.natural_spawn_max_light = 7;
        }
        if name == "squid" {
            ai.natural_spawn_min_light = 0;
            ai.natural_spawn_max_light = 15;
        }
        if let Some((projectile, min_distance, max_distance, speed, cooldown)) = ranged {
            ai.attack_distance = 0.0;
            ai.ranged_projectile = Some(projectile);
            ai.ranged_attack_min_distance = min_distance;
            ai.ranged_attack_max_distance = max_distance;
            ai.ranged_projectile_speed = speed;
            ai.ranged_attack_cooldown_seconds = cooldown;
        }
        registry.register_ai_definition(key(name), ai)?;
    }

    let projectile_defs = [
        ("arrow", ProjectileKind::Arrow, 0.25, 0.25, 4, 50, 1_200),
        (
            "snowball",
            ProjectileKind::Snowball,
            0.25,
            0.25,
            0,
            0,
            1_200,
        ),
        ("egg", ProjectileKind::Egg, 0.25, 0.25, 0, 0, 1_200),
        ("fireball", ProjectileKind::Fireball, 1.0, 1.0, 17, 0, 1_200),
        (
            "small_fireball",
            ProjectileKind::SmallFireball,
            0.3125,
            0.3125,
            5,
            0,
            1_200,
        ),
        (
            "splash_potion",
            ProjectileKind::SplashPotion,
            0.25,
            0.25,
            0,
            0,
            1_200,
        ),
        (
            "experience_bottle",
            ProjectileKind::ExperienceBottle,
            0.25,
            0.25,
            0,
            0,
            1_200,
        ),
        (
            "ender_pearl",
            ProjectileKind::EnderPearl,
            0.25,
            0.25,
            0,
            0,
            1_200,
        ),
        (
            "fishing_bobber",
            ProjectileKind::FishingBobber,
            0.25,
            0.25,
            0,
            0,
            1_200,
        ),
        (
            "wither_skull",
            ProjectileKind::WitherSkull,
            0.3125,
            0.3125,
            8,
            0,
            1_200,
        ),
    ];
    for &(name, kind, width, height, base_damage, gravity_milli, lifetime_ticks) in &projectile_defs
    {
        registry.register_projectile(
            key(name),
            ProjectileDefinition {
                kind,
                width,
                height,
                base_damage,
                gravity_milli,
                lifetime_ticks,
            },
        )?;
    }
    Ok(())
}

fn key(name: &str) -> ContentKey {
    ContentKey::new(format!("rustoria:{name}")).expect("static entity keys are valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_creature_catalogue_covers_all_major_legacy_categories() {
        let mut registry = EntityRegistry::new();
        register_base_game_entities(&mut registry).unwrap();
        assert!(registry.entity_count() >= 40);
        assert!(registry
            .entities()
            .any(|(_, value)| value.class == EntityClass::Villager));
        assert!(registry
            .entities()
            .any(|(_, value)| value.class == EntityClass::Boss));
        assert!(registry
            .entities()
            .any(|(_, value)| value.class == EntityClass::Hostile));
        assert!(registry
            .entities()
            .any(|(_, value)| value.class == EntityClass::Passive));
        assert!(registry.entities().all(|(key, value)| {
            value.width.is_finite()
                && value.height.is_finite()
                && value.max_health > 0
                && value.movement_speed.is_finite()
                && registry.ai_definition(key).is_some()
        }));
    }

    #[test]
    fn aquatic_and_cave_archetypes_have_environmental_spawn_light_ranges() {
        let mut registry = EntityRegistry::new();
        register_base_game_entities(&mut registry).unwrap();

        let bat = registry.ai_definition(&key("bat")).unwrap();
        assert_eq!(bat.natural_spawn_weight_permille, 100);
        assert_eq!(bat.natural_spawn_min_light, 0);
        assert_eq!(bat.natural_spawn_max_light, 7);

        let squid = registry.ai_definition(&key("squid")).unwrap();
        assert_eq!(squid.natural_spawn_weight_permille, 150);
        assert_eq!(squid.natural_spawn_min_light, 0);
        assert_eq!(squid.natural_spawn_max_light, 15);
    }

    #[test]
    fn projectile_catalogue_is_bounded_and_complete_for_initial_pass() {
        let mut registry = EntityRegistry::new();
        register_base_game_entities(&mut registry).unwrap();
        assert_eq!(registry.projectile_count(), 10);
        assert!(registry.projectiles().all(|(_, value)| {
            value.width > 0.0 && value.height > 0.0 && value.lifetime_ticks > 0
        }));
        assert!(registry.projectile(&key("arrow")).is_some());
        assert!(registry.projectile(&key("ender_pearl")).is_some());
        for (name, kind) in [
            ("skeleton", ProjectileKind::Arrow),
            ("stray", ProjectileKind::Arrow),
            ("blaze", ProjectileKind::SmallFireball),
            ("ghast", ProjectileKind::Fireball),
            ("wither", ProjectileKind::WitherSkull),
        ] {
            let ai = registry.ai_definition(&key(name)).unwrap();
            assert_eq!(ai.ranged_projectile, Some(kind));
            assert!(ai.ranged_attack_min_distance < ai.ranged_attack_max_distance);
            assert!(ai.ranged_projectile_speed > 0.0);
            assert!(ai.ranged_attack_cooldown_seconds > 0.0);
        }
    }

    #[test]
    fn registry_rejects_invalid_or_duplicate_creatures() {
        let mut registry = EntityRegistry::new();
        let definition = EntityDefinition {
            class: EntityClass::Passive,
            spawn_group: SpawnGroup::Animal,
            width: 0.6,
            height: 1.0,
            max_health: 10,
            movement_speed: 0.2,
            attack_damage: 0,
        };
        registry
            .register_entity(key("cow"), definition.clone())
            .unwrap();
        assert_eq!(
            registry.register_entity(key("cow"), definition),
            Err(EntityRegistryError::DuplicateEntity)
        );
        assert_eq!(
            registry.register_entity(
                key("bad"),
                EntityDefinition {
                    width: f32::NAN,
                    ..EntityDefinition {
                        class: EntityClass::Passive,
                        spawn_group: SpawnGroup::Animal,
                        width: 0.6,
                        height: 1.0,
                        max_health: 10,
                        movement_speed: 0.2,
                        attack_damage: 0,
                    }
                }
            ),
            Err(EntityRegistryError::InvalidDimensions)
        );
    }
}
