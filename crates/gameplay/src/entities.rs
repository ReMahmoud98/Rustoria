//! Bounded, deterministic built-in creature simulation.
//!
//! This module is platform-independent. It owns creature state, simple
//! steering/attack decisions, and voxel collision; renderers and Android only
//! consume snapshots and forward player/world state. The manager is deliberately
//! capped so low-memory devices never inherit an unbounded entity workload.

use crate::{PlayerState, Vec3};
use rustoria_content_registry::{ContentKey, EntityAiDefinition, EntityRegistry};
use rustoria_world::{Difficulty, World, CHUNK_HEIGHT};

pub const MAX_LIVE_ENTITIES: usize = 64;
/// At most two ambient creatures may be inserted by one bounded spawn pass.
pub const MAX_NATURAL_SPAWNS_PER_BATCH: usize = 2;
const MAX_NATURAL_ANIMAL_POPULATION: usize = 20;
const MAX_NATURAL_MONSTER_POPULATION: usize = 24;
const MAX_NATURAL_AMBIENT_POPULATION: usize = 8;
const MAX_NATURAL_WATER_POPULATION: usize = 8;
pub const ENTITY_STEP_SECONDS: f32 = 0.05;
pub const ENTITY_MAX_CATCH_UP_SECONDS: f32 = 0.25;
const ENTITY_GRAVITY: f32 = 20.0;
const MIN_NATURAL_SPAWN_DISTANCE: f32 = 8.0;
const MAX_NATURAL_SPAWN_DISTANCE: f32 = 24.0;
const ENTITY_TARGET_RADIUS: f32 = 0.75;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct EntityId(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntityKind {
    Cow,
    Sheep,
    Zombie,
    Bat,
    Blaze,
    CaveSpider,
    Chicken,
    Creeper,
    Donkey,
    ElderGuardian,
    Enderman,
    Endermite,
    EnderDragon,
    Ghast,
    Giant,
    Guardian,
    Horse,
    Husk,
    IronGolem,
    MagmaCube,
    Mooshroom,
    Mule,
    Ocelot,
    Pig,
    Rabbit,
    Shulker,
    Silverfish,
    Skeleton,
    SkeletonHorse,
    Slime,
    SnowGolem,
    Spider,
    Squid,
    Stray,
    Villager,
    Witch,
    Wither,
    Wolf,
    ZombieHorse,
    ZombiePigman,
    ZombieVillager,
}

impl EntityKind {
    pub const fn max_health(self) -> u8 {
        match self {
            Self::Bat | Self::Chicken | Self::SnowGolem => 4,
            Self::CaveSpider | Self::Endermite | Self::Silverfish | Self::Rabbit => 8,
            Self::Cow | Self::Mooshroom | Self::Pig | Self::Ocelot | Self::Squid => 10,
            Self::Donkey | Self::Mule | Self::SkeletonHorse | Self::ZombieHorse => 15,
            Self::MagmaCube | Self::Slime => 16,
            Self::Blaze
            | Self::Creeper
            | Self::Enderman
            | Self::Ghast
            | Self::Giant
            | Self::Guardian
            | Self::Husk
            | Self::Skeleton
            | Self::Spider
            | Self::Stray
            | Self::Villager
            | Self::Zombie
            | Self::ZombiePigman
            | Self::ZombieVillager => 20,
            Self::Horse | Self::Shulker | Self::Witch => 26,
            Self::IronGolem | Self::Wither => 100,
            Self::ElderGuardian => 80,
            Self::EnderDragon => 200,
            Self::Sheep | Self::Wolf => 8,
        }
    }

    const fn move_speed(self) -> f32 {
        match self {
            Self::Bat => 0.7,
            Self::Blaze => 0.23,
            Self::CaveSpider => 0.3,
            Self::Chicken => 0.25,
            Self::Cow => 1.05,
            Self::Creeper => 0.25,
            Self::Donkey | Self::Horse | Self::Mule | Self::ZombieHorse => 0.225,
            Self::ElderGuardian | Self::EnderDragon | Self::Wither => 0.4,
            Self::Enderman => 0.3,
            Self::Endermite | Self::Silverfish => 0.25,
            Self::Ghast => 0.1,
            Self::Giant => 0.5,
            Self::Guardian => 0.5,
            Self::Husk | Self::Zombie | Self::ZombieVillager | Self::ZombiePigman => 1.35,
            Self::IronGolem => 0.25,
            Self::MagmaCube | Self::Slime => 0.25,
            Self::Mooshroom => 0.2,
            Self::Ocelot | Self::Spider | Self::Wolf => 0.3,
            Self::Pig => 0.25,
            Self::Rabbit => 0.3,
            Self::Sheep => 1.15,
            Self::Shulker => 0.0,
            Self::Skeleton | Self::SkeletonHorse | Self::Stray => 0.25,
            Self::SnowGolem => 0.2,
            Self::Squid => 0.2,
            Self::Villager => 0.5,
            Self::Witch => 0.25,
        }
    }

    pub const fn dimensions(self) -> (f32, f32) {
        match self {
            Self::Bat => (0.5, 0.9),
            Self::Blaze => (0.6, 1.8),
            Self::CaveSpider => (0.7, 0.5),
            Self::Chicken => (0.4, 0.7),
            Self::Cow | Self::Mooshroom | Self::Sheep => (0.9, 1.4),
            Self::Creeper => (0.6, 1.7),
            Self::Donkey | Self::Horse | Self::Mule | Self::SkeletonHorse | Self::ZombieHorse => {
                (1.4, 1.6)
            }
            Self::ElderGuardian => (2.0, 2.0),
            Self::Enderman => (0.6, 2.9),
            Self::Endermite | Self::Silverfish => (0.4, 0.3),
            Self::EnderDragon => (16.0, 8.0),
            Self::Ghast => (4.0, 4.0),
            Self::Giant => (3.6, 12.0),
            Self::Guardian => (0.85, 0.85),
            Self::Husk | Self::Zombie | Self::ZombiePigman | Self::ZombieVillager => (0.6, 1.95),
            Self::IronGolem => (1.4, 2.7),
            Self::MagmaCube | Self::Slime => (1.0, 1.0),
            Self::Ocelot | Self::Pig => (0.9, 0.9),
            Self::Rabbit => (0.4, 0.5),
            Self::Shulker => (1.0, 1.0),
            Self::SnowGolem => (0.7, 1.9),
            Self::Skeleton | Self::Stray => (0.6, 1.99),
            Self::Spider => (1.4, 0.9),
            Self::Squid => (0.8, 0.8),
            Self::Villager => (0.6, 1.8),
            Self::Witch => (0.6, 1.95),
            Self::Wolf => (0.6, 0.85),
            Self::Wither => (0.9, 3.5),
        }
    }

    pub const fn content_key(self) -> &'static str {
        match self {
            Self::Cow => "rustoria:cow",
            Self::Sheep => "rustoria:sheep",
            Self::Zombie => "rustoria:zombie",
            Self::Bat => "rustoria:bat",
            Self::Blaze => "rustoria:blaze",
            Self::CaveSpider => "rustoria:cave_spider",
            Self::Chicken => "rustoria:chicken",
            Self::Creeper => "rustoria:creeper",
            Self::Donkey => "rustoria:donkey",
            Self::ElderGuardian => "rustoria:elder_guardian",
            Self::Enderman => "rustoria:enderman",
            Self::Endermite => "rustoria:endermite",
            Self::EnderDragon => "rustoria:ender_dragon",
            Self::Ghast => "rustoria:ghast",
            Self::Giant => "rustoria:giant",
            Self::Guardian => "rustoria:guardian",
            Self::Horse => "rustoria:horse",
            Self::Husk => "rustoria:husk",
            Self::IronGolem => "rustoria:iron_golem",
            Self::MagmaCube => "rustoria:magma_cube",
            Self::Mooshroom => "rustoria:mooshroom",
            Self::Mule => "rustoria:mule",
            Self::Ocelot => "rustoria:ocelot",
            Self::Pig => "rustoria:pig",
            Self::Rabbit => "rustoria:rabbit",
            Self::Shulker => "rustoria:shulker",
            Self::Silverfish => "rustoria:silverfish",
            Self::Skeleton => "rustoria:skeleton",
            Self::SkeletonHorse => "rustoria:skeleton_horse",
            Self::Slime => "rustoria:slime",
            Self::SnowGolem => "rustoria:snow_golem",
            Self::Spider => "rustoria:spider",
            Self::Squid => "rustoria:squid",
            Self::Stray => "rustoria:stray",
            Self::Villager => "rustoria:villager",
            Self::Witch => "rustoria:witch",
            Self::Wither => "rustoria:wither",
            Self::Wolf => "rustoria:wolf",
            Self::ZombieHorse => "rustoria:zombie_horse",
            Self::ZombiePigman => "rustoria:zombie_pigman",
            Self::ZombieVillager => "rustoria:zombie_villager",
        }
    }

    /// Resolves a stable built-in content key to the legacy runtime/save kind.
    /// Save tags remain unchanged; this mapping is the bridge for registry-owned
    /// spawn requests until all runtime archetype properties move to registry data.
    pub fn from_content_key(key: &str) -> Option<Self> {
        Some(match key {
            "rustoria:cow" => Self::Cow,
            "rustoria:sheep" => Self::Sheep,
            "rustoria:zombie" => Self::Zombie,
            "rustoria:bat" => Self::Bat,
            "rustoria:blaze" => Self::Blaze,
            "rustoria:cave_spider" => Self::CaveSpider,
            "rustoria:chicken" => Self::Chicken,
            "rustoria:creeper" => Self::Creeper,
            "rustoria:donkey" => Self::Donkey,
            "rustoria:elder_guardian" => Self::ElderGuardian,
            "rustoria:enderman" => Self::Enderman,
            "rustoria:endermite" => Self::Endermite,
            "rustoria:ender_dragon" => Self::EnderDragon,
            "rustoria:ghast" => Self::Ghast,
            "rustoria:giant" => Self::Giant,
            "rustoria:guardian" => Self::Guardian,
            "rustoria:horse" => Self::Horse,
            "rustoria:husk" => Self::Husk,
            "rustoria:iron_golem" => Self::IronGolem,
            "rustoria:magma_cube" => Self::MagmaCube,
            "rustoria:mooshroom" => Self::Mooshroom,
            "rustoria:mule" => Self::Mule,
            "rustoria:ocelot" => Self::Ocelot,
            "rustoria:pig" => Self::Pig,
            "rustoria:rabbit" => Self::Rabbit,
            "rustoria:shulker" => Self::Shulker,
            "rustoria:silverfish" => Self::Silverfish,
            "rustoria:skeleton" => Self::Skeleton,
            "rustoria:skeleton_horse" => Self::SkeletonHorse,
            "rustoria:slime" => Self::Slime,
            "rustoria:snow_golem" => Self::SnowGolem,
            "rustoria:spider" => Self::Spider,
            "rustoria:squid" => Self::Squid,
            "rustoria:stray" => Self::Stray,
            "rustoria:villager" => Self::Villager,
            "rustoria:witch" => Self::Witch,
            "rustoria:wither" => Self::Wither,
            "rustoria:wolf" => Self::Wolf,
            "rustoria:zombie_horse" => Self::ZombieHorse,
            "rustoria:zombie_pigman" => Self::ZombiePigman,
            "rustoria:zombie_villager" => Self::ZombieVillager,
            _ => return None,
        })
    }

    pub const fn is_neutral(self) -> bool {
        matches!(
            self,
            Self::Enderman | Self::IronGolem | Self::Wolf | Self::ZombiePigman
        )
    }

    pub const fn is_hostile(self) -> bool {
        matches!(
            self,
            Self::Blaze
                | Self::CaveSpider
                | Self::Creeper
                | Self::Endermite
                | Self::Ghast
                | Self::Giant
                | Self::Guardian
                | Self::Husk
                | Self::MagmaCube
                | Self::Shulker
                | Self::Silverfish
                | Self::Skeleton
                | Self::Slime
                | Self::Spider
                | Self::Stray
                | Self::Witch
                | Self::Zombie
                | Self::ZombieVillager
                | Self::ElderGuardian
                | Self::EnderDragon
                | Self::Wither
        )
    }

    const fn save_tag(self) -> u8 {
        match self {
            Self::Cow => 1,
            Self::Sheep => 2,
            Self::Zombie => 3,
            Self::Bat => 4,
            Self::Blaze => 5,
            Self::CaveSpider => 6,
            Self::Chicken => 7,
            Self::Creeper => 8,
            Self::Donkey => 9,
            Self::ElderGuardian => 10,
            Self::Enderman => 11,
            Self::Endermite => 12,
            Self::EnderDragon => 13,
            Self::Ghast => 14,
            Self::Giant => 15,
            Self::Guardian => 16,
            Self::Horse => 17,
            Self::Husk => 18,
            Self::IronGolem => 19,
            Self::MagmaCube => 20,
            Self::Mooshroom => 21,
            Self::Mule => 22,
            Self::Ocelot => 23,
            Self::Pig => 24,
            Self::Rabbit => 25,
            Self::Shulker => 26,
            Self::Silverfish => 27,
            Self::Skeleton => 28,
            Self::SkeletonHorse => 29,
            Self::Slime => 30,
            Self::SnowGolem => 31,
            Self::Spider => 32,
            Self::Squid => 33,
            Self::Stray => 34,
            Self::Villager => 35,
            Self::Witch => 36,
            Self::Wither => 37,
            Self::Wolf => 38,
            Self::ZombieHorse => 39,
            Self::ZombiePigman => 40,
            Self::ZombieVillager => 41,
        }
    }

    const fn from_save_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Cow),
            2 => Some(Self::Sheep),
            3 => Some(Self::Zombie),
            4 => Some(Self::Bat),
            5 => Some(Self::Blaze),
            6 => Some(Self::CaveSpider),
            7 => Some(Self::Chicken),
            8 => Some(Self::Creeper),
            9 => Some(Self::Donkey),
            10 => Some(Self::ElderGuardian),
            11 => Some(Self::Enderman),
            12 => Some(Self::Endermite),
            13 => Some(Self::EnderDragon),
            14 => Some(Self::Ghast),
            15 => Some(Self::Giant),
            16 => Some(Self::Guardian),
            17 => Some(Self::Horse),
            18 => Some(Self::Husk),
            19 => Some(Self::IronGolem),
            20 => Some(Self::MagmaCube),
            21 => Some(Self::Mooshroom),
            22 => Some(Self::Mule),
            23 => Some(Self::Ocelot),
            24 => Some(Self::Pig),
            25 => Some(Self::Rabbit),
            26 => Some(Self::Shulker),
            27 => Some(Self::Silverfish),
            28 => Some(Self::Skeleton),
            29 => Some(Self::SkeletonHorse),
            30 => Some(Self::Slime),
            31 => Some(Self::SnowGolem),
            32 => Some(Self::Spider),
            33 => Some(Self::Squid),
            34 => Some(Self::Stray),
            35 => Some(Self::Villager),
            36 => Some(Self::Witch),
            37 => Some(Self::Wither),
            38 => Some(Self::Wolf),
            39 => Some(Self::ZombieHorse),
            40 => Some(Self::ZombiePigman),
            41 => Some(Self::ZombieVillager),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RangedAttackRequest {
    pub owner: EntityId,
    pub projectile: ContentKey,
    pub position: Vec3,
    pub velocity: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntitySnapshot {
    pub id: EntityId,
    pub kind: EntityKind,
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub health: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntitySpawnError {
    CapacityReached,
    InvalidPosition,
    InvalidIdSpace,
    UnknownArchetype,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NaturalSpawnContext {
    pub player: PlayerState,
    pub difficulty: Difficulty,
    pub light_level: u8,
    pub chunk_loaded: bool,
}

/// One caller-sampled location considered by the bounded natural-spawn pass.
/// The caller must source light and chunk residency from authoritative systems.
#[derive(Clone, Debug, PartialEq)]
pub struct NaturalSpawnCandidate {
    pub key: ContentKey,
    pub position: Vec3,
    pub light_level: u8,
    pub chunk_loaded: bool,
}

impl NaturalSpawnCandidate {
    /// Replaces caller-provided light/residency hints with an authoritative
    /// sample from the currently loaded world. Unloaded or not-yet-lit chunks
    /// are ineligible instead of being treated as bright or dark by guesswork.
    pub fn refresh_light_from_world(&mut self, world: &World) {
        self.refresh_light_from_world_at_time(world, true);
    }

    /// Samples block light always and sky light only during daytime. This keeps
    /// natural-spawn policy tied to authoritative world channels without
    /// treating the persisted daytime sky channel as permanent moonlight.
    pub fn refresh_light_from_world_at_time(&mut self, world: &World, daytime: bool) {
        if !valid_position(self.position) {
            self.light_level = 0;
            self.chunk_loaded = false;
            return;
        }

        let x = self.position.x.floor() as i32;
        let y = self.position.y.floor() as usize;
        let z = self.position.z.floor() as i32;
        if let Some(sample) = world.light_at_world(x, y, z) {
            self.light_level = sample.block.max(if daytime { sample.sky } else { 0 });
            self.chunk_loaded = true;
        } else {
            self.light_level = 0;
            self.chunk_loaded = false;
        }
    }
}

/// Work performed by one bounded natural-spawn candidate batch.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NaturalSpawnBatchReport {
    /// Candidate entries passed to the registry eligibility policy.
    pub attempted: usize,
    /// Creatures successfully inserted into the live entity manager.
    pub spawned: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntitySaveError {
    InvalidHeader,
    UnsupportedVersion,
    InvalidLength,
    CapacityExceeded,
    InvalidEntity,
    DuplicateEntityId,
    InvalidIdSpace,
    ChecksumMismatch,
}

const ENTITY_SAVE_MAGIC: [u8; 4] = *b"RENT";
const ENTITY_SAVE_VERSION: u16 = 1;
const ENTITY_SAVE_HEADER_SIZE: usize = 32;
const ENTITY_SAVE_ENTRY_SIZE: usize = 40;
const ENTITY_SAVE_TRAILER_SIZE: usize = 8;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct EntityTickReport {
    pub updated: u8,
    pub removed: u8,
    pub player_damage: u16,
}

/// A compact mutable simulation record. AI timers are not part of the public
/// snapshot and are never owned by the presentation layer.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Entity {
    id: EntityId,
    kind: EntityKind,
    position: Vec3,
    velocity: Vec3,
    yaw: f32,
    health: u8,
    width: f32,
    height: f32,
    move_speed: f32,
    hostile: bool,
    attack_damage: u16,
    attack_cooldown: f32,
    ranged_attack_cooldown: f32,
    anger_timer: f32,
    creeper_fuse_timer: f32,
    ai: EntityAiDefinition,
    navigation_target: Option<Vec3>,
    wander_timer: f32,
    wander_angle: f32,
}

impl Entity {
    fn snapshot(self) -> EntitySnapshot {
        EntitySnapshot {
            id: self.id,
            kind: self.kind,
            position: self.position,
            velocity: self.velocity,
            yaw: self.yaw,
            health: self.health,
        }
    }
}

/// Bounded owner for built-in creature state. IDs are monotonic and stable for
/// the lifetime of this manager; no platform object identity is required.
#[derive(Clone, Debug)]
pub struct EntityManager {
    entities: Vec<Entity>,
    next_id: u64,
    simulation_tick: u64,
    world_seed: u64,
}

impl Default for EntityManager {
    fn default() -> Self {
        Self::new(0)
    }
}

impl EntityManager {
    pub fn new(world_seed: u64) -> Self {
        Self {
            entities: Vec::with_capacity(MAX_LIVE_ENTITIES),
            next_id: 1,
            simulation_tick: 0,
            world_seed,
        }
    }

    pub fn len(&self) -> usize {
        self.entities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    /// Monotonic fixed-step counter persisted with the entity population.
    pub const fn simulation_tick(&self) -> u64 {
        self.simulation_tick
    }

    pub fn snapshots(&self) -> impl ExactSizeIterator<Item = EntitySnapshot> + '_ {
        self.entities.iter().copied().map(Entity::snapshot)
    }

    /// Serializes the complete bounded creature population into a versioned,
    /// endian-stable payload. Presentation-only interpolation is intentionally
    /// excluded; AI timers restart deterministically after loading.
    pub fn encode_save(&self) -> Result<Vec<u8>, EntitySaveError> {
        if self.entities.len() > MAX_LIVE_ENTITIES || self.next_id == 0 {
            return Err(EntitySaveError::InvalidIdSpace);
        }
        let mut output = Vec::with_capacity(
            ENTITY_SAVE_HEADER_SIZE + self.entities.len() * ENTITY_SAVE_ENTRY_SIZE,
        );
        output.extend_from_slice(&ENTITY_SAVE_MAGIC);
        output.extend_from_slice(&ENTITY_SAVE_VERSION.to_le_bytes());
        output.extend_from_slice(&(self.entities.len() as u16).to_le_bytes());
        output.extend_from_slice(&self.world_seed.to_le_bytes());
        output.extend_from_slice(&self.next_id.to_le_bytes());
        output.extend_from_slice(&self.simulation_tick.to_le_bytes());

        for entity in &self.entities {
            if entity.id.0 == 0
                || !valid_position(entity.position)
                || ![
                    entity.velocity.x,
                    entity.velocity.y,
                    entity.velocity.z,
                    entity.yaw,
                ]
                .iter()
                .all(|value| value.is_finite())
                || entity.health == 0
                || entity.health > entity.kind.max_health()
            {
                return Err(EntitySaveError::InvalidEntity);
            }
            output.extend_from_slice(&entity.id.0.to_le_bytes());
            output.push(entity.kind.save_tag());
            output.push(entity.health);
            output.extend_from_slice(&[0, 0]);
            for value in [
                entity.position.x,
                entity.position.y,
                entity.position.z,
                entity.velocity.x,
                entity.velocity.y,
                entity.velocity.z,
                entity.yaw,
            ] {
                output.extend_from_slice(&value.to_le_bytes());
            }
        }
        let checksum = entity_save_digest64(&output);
        output.extend_from_slice(&checksum.to_le_bytes());
        Ok(output)
    }

    /// Restores only a fully validated payload. No partially decoded state is
    /// exposed if a length, ID, entity field, or version check fails.
    pub fn decode_save(bytes: &[u8]) -> Result<Self, EntitySaveError> {
        if bytes.len() < ENTITY_SAVE_HEADER_SIZE || bytes.get(..4) != Some(&ENTITY_SAVE_MAGIC[..]) {
            return Err(EntitySaveError::InvalidHeader);
        }
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if version != ENTITY_SAVE_VERSION {
            return Err(EntitySaveError::UnsupportedVersion);
        }
        let count = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;
        if count > MAX_LIVE_ENTITIES {
            return Err(EntitySaveError::CapacityExceeded);
        }
        let body_length = ENTITY_SAVE_HEADER_SIZE
            .checked_add(
                count
                    .checked_mul(ENTITY_SAVE_ENTRY_SIZE)
                    .ok_or(EntitySaveError::InvalidLength)?,
            )
            .ok_or(EntitySaveError::InvalidLength)?;
        let expected = body_length
            .checked_add(ENTITY_SAVE_TRAILER_SIZE)
            .ok_or(EntitySaveError::InvalidLength)?;
        if bytes.len() != expected {
            return Err(EntitySaveError::InvalidLength);
        }
        if read_u64(bytes, body_length) != entity_save_digest64(&bytes[..body_length]) {
            return Err(EntitySaveError::ChecksumMismatch);
        }
        let world_seed = read_u64(bytes, 8);
        let next_id = read_u64(bytes, 16);
        let simulation_tick = read_u64(bytes, 24);
        if next_id == 0 {
            return Err(EntitySaveError::InvalidIdSpace);
        }

        let mut entities = Vec::with_capacity(MAX_LIVE_ENTITIES);
        let mut maximum_id = 0u64;
        for index in 0..count {
            let offset = ENTITY_SAVE_HEADER_SIZE + index * ENTITY_SAVE_ENTRY_SIZE;
            let id = read_u64(bytes, offset);
            let kind = EntityKind::from_save_tag(bytes[offset + 8])
                .ok_or(EntitySaveError::InvalidEntity)?;
            let health = bytes[offset + 9];
            if bytes[offset + 10] != 0 || bytes[offset + 11] != 0 {
                return Err(EntitySaveError::InvalidEntity);
            }
            let mut values = [0.0f32; 7];
            for (value_index, value) in values.iter_mut().enumerate() {
                let start = offset + 12 + value_index * 4;
                *value = f32::from_le_bytes([
                    bytes[start],
                    bytes[start + 1],
                    bytes[start + 2],
                    bytes[start + 3],
                ]);
            }
            let entity = Entity {
                id: EntityId(id),
                kind,
                position: Vec3::new(values[0], values[1], values[2]),
                velocity: Vec3::new(values[3], values[4], values[5]),
                yaw: values[6],
                health,
                width: kind.dimensions().0,
                height: kind.dimensions().1,
                move_speed: kind.move_speed(),
                hostile: kind.is_hostile(),
                attack_damage: 2,
                attack_cooldown: 0.0,
                ranged_attack_cooldown: 0.0,
                anger_timer: 0.0,
                creeper_fuse_timer: 0.0,
                ai: EntityAiDefinition::default(),
                navigation_target: None,
                wander_timer: 0.0,
                wander_angle: 0.0,
            };
            if id == 0
                || !valid_position(entity.position)
                || !values.iter().all(|value| value.is_finite())
                || health == 0
                || health > kind.max_health()
                || entities
                    .iter()
                    .any(|existing: &Entity| existing.id == entity.id)
            {
                return Err(
                    if id == 0
                        || health == 0
                        || health > kind.max_health()
                        || !valid_position(entity.position)
                        || !values.iter().all(|value| value.is_finite())
                    {
                        EntitySaveError::InvalidEntity
                    } else {
                        EntitySaveError::DuplicateEntityId
                    },
                );
            }
            maximum_id = maximum_id.max(id);
            entities.push(entity);
        }
        if next_id <= maximum_id {
            return Err(EntitySaveError::InvalidIdSpace);
        }
        Ok(Self {
            entities,
            next_id,
            simulation_tick,
            world_seed,
        })
    }

    /// Restores a saved population and rehydrates its runtime archetype
    /// properties from the current built-in registry. The v1 byte layout and
    /// legacy kind tags remain unchanged; registry properties are derived data.
    pub fn decode_save_with_registry(
        bytes: &[u8],
        registry: &EntityRegistry,
    ) -> Result<Self, EntitySaveError> {
        let mut manager = Self::decode_save(bytes)?;
        for entity in &mut manager.entities {
            let key = ContentKey::new(entity.kind.content_key())
                .map_err(|_| EntitySaveError::InvalidEntity)?;
            let definition = registry
                .entity(&key)
                .ok_or(EntitySaveError::InvalidEntity)?;
            entity.width = definition.width;
            entity.height = definition.height;
            entity.health = entity.health.min(
                definition
                    .max_health
                    .min(u16::from(entity.kind.max_health())) as u8,
            );
            entity.move_speed = definition.movement_speed * 5.0;
            entity.hostile = matches!(
                definition.class,
                rustoria_content_registry::EntityClass::Hostile
                    | rustoria_content_registry::EntityClass::Boss
            );
            entity.attack_damage = definition.attack_damage;
        }
        Ok(manager)
    }

    /// Spawns a creature by its stable built-in registry key. Unknown or
    /// non-runtime keys fail before consuming an entity ID. The existing
    /// save-tag mapping remains the authoritative persisted identity.
    /// Attempts a deterministic natural spawn using the registered spawn
    /// group and class. Structure-only, utility, and explicitly disabled
    /// archetypes cannot leak into ambient world spawning.
    #[allow(clippy::too_many_arguments)]
    pub fn try_spawn_registered_natural(
        &mut self,
        registry: &EntityRegistry,
        key: &ContentKey,
        position: Vec3,
        player: PlayerState,
        difficulty: Difficulty,
        light_level: u8,
        chunk_loaded: bool,
    ) -> Result<Option<EntityId>, EntitySpawnError> {
        // Compatibility entry point: keep one authoritative eligibility,
        // distance, light, density, and weighted-roll policy in the registry API.
        self.try_spawn_natural_registered(
            registry,
            key,
            position,
            NaturalSpawnContext {
                player,
                difficulty,
                light_level,
                chunk_loaded,
            },
        )
    }

    pub fn spawn_registered(
        &mut self,
        registry: &EntityRegistry,
        key: &ContentKey,
        position: Vec3,
    ) -> Result<EntityId, EntitySpawnError> {
        if registry.entity(key).is_none() {
            return Err(EntitySpawnError::UnknownArchetype);
        }
        let kind =
            EntityKind::from_content_key(key.as_str()).ok_or(EntitySpawnError::UnknownArchetype)?;
        let id = self.spawn(kind, position)?;
        let definition = registry
            .entity(key)
            .ok_or(EntitySpawnError::UnknownArchetype)?;
        let entity = self
            .entities
            .last_mut()
            .ok_or(EntitySpawnError::UnknownArchetype)?;
        if entity.id != id {
            return Err(EntitySpawnError::UnknownArchetype);
        }
        entity.width = definition.width;
        entity.height = definition.height;
        entity.health = entity
            .health
            .min(definition.max_health.min(u16::from(kind.max_health())) as u8);
        entity.move_speed = definition.movement_speed * 5.0;
        entity.hostile = matches!(
            definition.class,
            rustoria_content_registry::EntityClass::Hostile
                | rustoria_content_registry::EntityClass::Boss
        );
        entity.attack_damage = definition.attack_damage;
        entity.ai = registry.ai_definition(key).copied().unwrap_or_default();
        Ok(id)
    }

    pub fn spawn(
        &mut self,
        kind: EntityKind,
        position: Vec3,
    ) -> Result<EntityId, EntitySpawnError> {
        if self.entities.len() >= MAX_LIVE_ENTITIES {
            return Err(EntitySpawnError::CapacityReached);
        }
        if !valid_position(position) {
            return Err(EntitySpawnError::InvalidPosition);
        }
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or(EntitySpawnError::InvalidIdSpace)?;
        let angle = unit_hash(self.world_seed ^ id.rotate_left(17)) * std::f32::consts::TAU;
        let entity = Entity {
            id: EntityId(id),
            kind,
            position,
            velocity: Vec3::default(),
            yaw: angle,
            health: kind.max_health(),
            width: kind.dimensions().0,
            height: kind.dimensions().1,
            move_speed: kind.move_speed(),
            hostile: kind.is_hostile(),
            attack_damage: 2,
            attack_cooldown: 0.0,
            ranged_attack_cooldown: 0.0,
            anger_timer: 0.0,
            creeper_fuse_timer: 0.0,
            ai: EntityAiDefinition::default(),
            navigation_target: None,
            wander_timer: 0.0,
            wander_angle: angle,
        };
        self.entities.push(entity);
        Ok(EntityId(id))
    }

    pub fn remove(&mut self, id: EntityId) -> bool {
        let Some(index) = self.entities.iter().position(|entity| entity.id == id) else {
            return false;
        };
        self.entities.swap_remove(index);
        true
    }

    /// Applies compiled-in dimensions, health and AI policy after a save restore.
    pub fn apply_registry_definitions(&mut self, registry: &EntityRegistry) {
        for entity in &mut self.entities {
            let Ok(key) = ContentKey::new(entity.kind.content_key()) else {
                continue;
            };
            if let Some(definition) = registry.entity(&key) {
                entity.width = definition.width;
                entity.height = definition.height;
                entity.health = entity.health.min(
                    definition
                        .max_health
                        .min(u16::from(entity.kind.max_health())) as u8,
                );
                entity.move_speed = definition.movement_speed * 5.0;
                entity.hostile = matches!(
                    definition.class,
                    rustoria_content_registry::EntityClass::Hostile
                        | rustoria_content_registry::EntityClass::Boss
                );
                entity.attack_damage = definition.attack_damage;
            }
            if let Some(ai) = registry.ai_definition(&key) {
                entity.ai = *ai;
            }
        }
    }

    /// Processes a stable caller-ordered slice of spawn candidates without
    /// allowing a large loaded area to monopolize one simulation step.
    /// Candidate discovery remains with the world/biome/light owner; this
    /// method enforces a hard attempt budget and delegates all eligibility,
    /// density, difficulty and weighted-roll policy to the registry path.
    pub fn try_spawn_natural_batch(
        &mut self,
        registry: &EntityRegistry,
        candidates: &[NaturalSpawnCandidate],
        player: PlayerState,
        difficulty: Difficulty,
        attempt_budget: usize,
    ) -> Result<NaturalSpawnBatchReport, EntitySpawnError> {
        let mut report = NaturalSpawnBatchReport::default();
        let candidate_count = candidates.len().min(attempt_budget);
        if candidates.is_empty() || candidate_count == 0 {
            return Ok(report);
        }

        // Rotate the starting point on every fixed simulation tick. A stable
        // prefix must not monopolize the bounded attempt budget when the
        // caller supplies candidates in chunk order.
        let start = (self.simulation_tick % candidates.len() as u64) as usize;
        for offset in 0..candidate_count {
            if report.spawned >= MAX_NATURAL_SPAWNS_PER_BATCH {
                break;
            }
            let candidate = &candidates[(start + offset) % candidates.len()];
            report.attempted += 1;
            if self
                .try_spawn_natural_registered(
                    registry,
                    &candidate.key,
                    candidate.position,
                    NaturalSpawnContext {
                        player,
                        difficulty,
                        light_level: candidate.light_level,
                        chunk_loaded: candidate.chunk_loaded,
                    },
                )?
                .is_some()
            {
                report.spawned += 1;
            }
        }
        Ok(report)
    }

    /// Attempts one deterministic natural spawn. The caller supplies the
    /// loaded-chunk and local-light facts from the world streaming/lighting
    /// systems; all eligibility, distance, density and random-roll policy
    /// remains in Rust.
    pub fn try_spawn_natural(
        &mut self,
        kind: EntityKind,
        position: Vec3,
        player: PlayerState,
        difficulty: Difficulty,
        light_level: u8,
        chunk_loaded: bool,
    ) -> Result<Option<EntityId>, EntitySpawnError> {
        if !valid_position(position) || !valid_position(player.position) {
            return Err(EntitySpawnError::InvalidPosition);
        }
        if !chunk_loaded || self.entities.len() >= MAX_LIVE_ENTITIES {
            return Ok(None);
        }
        let dx = position.x - player.position.x;
        let dz = position.z - player.position.z;
        let distance_squared = dx * dx + dz * dz;
        if !(MIN_NATURAL_SPAWN_DISTANCE.powi(2)..=MAX_NATURAL_SPAWN_DISTANCE.powi(2))
            .contains(&distance_squared)
        {
            return Ok(None);
        }
        if kind.is_hostile() {
            if !difficulty.capabilities().hostile_mobs_spawn || light_level > 7 {
                return Ok(None);
            }
        } else if light_level < 9 {
            return Ok(None);
        }
        if self.entities.iter().any(|entity| {
            entity.kind == kind
                && (entity.position.x - position.x).powi(2)
                    + (entity.position.z - position.z).powi(2)
                    < 64.0
        }) {
            return Ok(None);
        }
        let position_hash = (position.x.floor() as i64 as u64)
            ^ (position.z.floor() as i64 as u64).rotate_left(19)
            ^ (position.y.floor() as i64 as u64).rotate_left(37);
        let kind_hash = u64::from(kind.save_tag()).wrapping_mul(0x9E37_79B9);
        let roll = mix64(self.world_seed ^ self.simulation_tick ^ position_hash ^ kind_hash);
        if roll & 3 != 0 {
            return Ok(None);
        }
        self.spawn(kind, position).map(Some)
    }

    /// Attempts a registry-weighted natural spawn using the archetype's light, distance,
    /// hostility, density and probability policy.
    pub fn try_spawn_natural_registered(
        &mut self,
        registry: &EntityRegistry,
        key: &ContentKey,
        position: Vec3,
        context: NaturalSpawnContext,
    ) -> Result<Option<EntityId>, EntitySpawnError> {
        if !valid_position(position) || !valid_position(context.player.position) {
            return Err(EntitySpawnError::InvalidPosition);
        }
        let definition = registry
            .entity(key)
            .ok_or(EntitySpawnError::UnknownArchetype)?;
        let kind =
            EntityKind::from_content_key(key.as_str()).ok_or(EntitySpawnError::UnknownArchetype)?;
        let ai = registry.ai_definition(key).copied().unwrap_or_default();
        if !context.chunk_loaded
            || self.entities.len() >= MAX_LIVE_ENTITIES
            || ai.natural_spawn_weight_permille == 0
            || (matches!(
                definition.class,
                rustoria_content_registry::EntityClass::Hostile
                    | rustoria_content_registry::EntityClass::Boss
            ) && !context.difficulty.capabilities().hostile_mobs_spawn)
        {
            return Ok(None);
        }
        let dx = position.x - context.player.position.x;
        let dz = position.z - context.player.position.z;
        let distance_squared = dx * dx + dz * dz;
        if !(ai.natural_spawn_min_distance.powi(2)..=ai.natural_spawn_max_distance.powi(2))
            .contains(&distance_squared)
            || context.light_level < ai.natural_spawn_min_light
            || context.light_level > ai.natural_spawn_max_light
        {
            return Ok(None);
        }
        let group_cap = match definition.spawn_group {
            rustoria_content_registry::entities::SpawnGroup::Animal => {
                MAX_NATURAL_ANIMAL_POPULATION
            }
            rustoria_content_registry::entities::SpawnGroup::Monster => {
                MAX_NATURAL_MONSTER_POPULATION
            }
            rustoria_content_registry::entities::SpawnGroup::Ambient => {
                MAX_NATURAL_AMBIENT_POPULATION
            }
            rustoria_content_registry::entities::SpawnGroup::Water => MAX_NATURAL_WATER_POPULATION,
            rustoria_content_registry::entities::SpawnGroup::Structure
            | rustoria_content_registry::entities::SpawnGroup::None => 0,
        };
        if group_cap > 0 {
            let group_population = self
                .entities
                .iter()
                .filter(|entity| {
                    ContentKey::new(entity.kind.content_key())
                        .ok()
                        .and_then(|existing_key| registry.entity(&existing_key))
                        .is_some_and(|existing| existing.spawn_group == definition.spawn_group)
                })
                .count();
            if group_population >= group_cap {
                return Ok(None);
            }
        }
        if self.entities.iter().any(|entity| {
            entity.kind == kind
                && (entity.position.x - position.x).powi(2)
                    + (entity.position.z - position.z).powi(2)
                    < 64.0
        }) {
            return Ok(None);
        }
        let position_hash = (position.x.floor() as i64 as u64)
            ^ (position.z.floor() as i64 as u64).rotate_left(19)
            ^ (position.y.floor() as i64 as u64).rotate_left(37);
        let mut key_hash = 0xcbf2_9ce4_8422_2325_u64;
        for byte in key.as_str().bytes() {
            key_hash = (key_hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3);
        }
        let roll = mix64(self.world_seed ^ self.simulation_tick ^ position_hash ^ key_hash) % 1_000;
        if roll >= u64::from(ai.natural_spawn_weight_permille) {
            return Ok(None);
        }
        self.spawn_registered(registry, key, position).map(Some)
    }

    /// Produces bounded ranged-attack requests for registered hostile archetypes.
    /// Cooldowns are transient simulation state and reset safely on restore.
    pub(crate) fn ranged_attack_requests(
        &mut self,
        registry: &EntityRegistry,
        player: PlayerState,
        delta_seconds: f32,
    ) -> Vec<RangedAttackRequest> {
        if !delta_seconds.is_finite() || delta_seconds <= 0.0 || !valid_position(player.position) {
            return Vec::new();
        }
        let mut remaining = delta_seconds.min(ENTITY_MAX_CATCH_UP_SECONDS);
        let mut requests = Vec::with_capacity(self.entities.len().min(MAX_LIVE_ENTITIES));
        while remaining > 0.0 {
            let dt = remaining.min(ENTITY_STEP_SECONDS);
            remaining -= dt;
            for entity in &mut self.entities {
                let Some(kind) = entity.ai.ranged_projectile else {
                    continue;
                };
                if !entity.hostile {
                    continue;
                }
                entity.ranged_attack_cooldown = (entity.ranged_attack_cooldown - dt).max(0.0);
                let origin = Vec3::new(
                    entity.position.x,
                    entity.position.y + entity.height * 0.78,
                    entity.position.z,
                );
                let target = player.eye_position();
                let direction = Vec3::new(
                    target.x - origin.x,
                    target.y - origin.y,
                    target.z - origin.z,
                );
                let distance_squared = direction.length_squared();
                if !distance_squared.is_finite()
                    || distance_squared < entity.ai.ranged_attack_min_distance.powi(2)
                    || distance_squared > entity.ai.ranged_attack_max_distance.powi(2)
                    || entity.ranged_attack_cooldown > 0.0
                {
                    continue;
                }
                let distance = distance_squared.sqrt().max(0.001);
                let Some(projectile) = registry.projectile_key_for_kind(kind).cloned() else {
                    continue;
                };
                let speed = entity.ai.ranged_projectile_speed;
                requests.push(RangedAttackRequest {
                    owner: entity.id,
                    projectile,
                    position: origin,
                    velocity: Vec3::new(
                        direction.x / distance * speed,
                        direction.y / distance * speed,
                        direction.z / distance * speed,
                    ),
                });
                entity.ranged_attack_cooldown = entity.ai.ranged_attack_cooldown_seconds;
            }
        }
        requests
    }

    /// Marks a neutral creature as provoked. Wolves and zombie pigmen share
    /// the response with nearby members of the same archetype; Endermen and
    /// iron golems react individually. Anger is a transient AI timer.
    pub fn anger_neutral_group_at(
        &mut self,
        target: EntityId,
        kind: EntityKind,
        position: Vec3,
    ) -> usize {
        if !kind.is_neutral() || !valid_position(position) {
            return 0;
        }
        let pack_behavior = matches!(kind, EntityKind::Wolf | EntityKind::ZombiePigman);
        let mut angered = 0;
        for entity in &mut self.entities {
            if entity.kind != kind {
                continue;
            }
            let dx = entity.position.x - position.x;
            let dz = entity.position.z - position.z;
            if entity.id == target || (pack_behavior && dx * dx + dz * dz <= 256.0) {
                entity.anger_timer = 20.0;
                entity.attack_cooldown = 0.0;
                angered += 1;
            }
        }
        angered
    }

    /// Reports whether a neutral creature currently has a retaliation target.
    pub fn is_entity_angry(&self, id: EntityId) -> bool {
        self.entities
            .iter()
            .any(|entity| entity.id == id && entity.anger_timer > 0.0)
    }

    /// Assigns or clears a transient steering destination for a villager.
    pub fn set_villager_navigation_target(&mut self, id: EntityId, target: Option<Vec3>) -> bool {
        if target.is_some_and(|position| !valid_position(position)) {
            return false;
        }
        let Some(entity) = self.entities.iter_mut().find(|entity| entity.id == id) else {
            return false;
        };
        if entity.kind != EntityKind::Villager {
            return false;
        }
        entity.navigation_target = target;
        true
    }

    /// Returns the nearest creature intersected by the player's look ray.
    pub fn target_entity(&self, player: PlayerState, max_distance: f32) -> Option<EntityId> {
        if !max_distance.is_finite() || max_distance <= 0.0 {
            return None;
        }
        let origin = player.eye_position();
        let direction = player.look_direction();
        let mut nearest: Option<(f32, EntityId)> = None;
        for entity in &self.entities {
            let height = entity.height;
            let center = Vec3::new(
                entity.position.x,
                entity.position.y + height * 0.5,
                entity.position.z,
            );
            let offset = Vec3::new(
                center.x - origin.x,
                center.y - origin.y,
                center.z - origin.z,
            );
            let projection =
                offset.x * direction.x + offset.y * direction.y + offset.z * direction.z;
            if projection < 0.0 || projection > max_distance {
                continue;
            }
            let perpendicular_squared =
                (offset.length_squared() - projection * projection).max(0.0);
            let radius_squared = ENTITY_TARGET_RADIUS * ENTITY_TARGET_RADIUS;
            if perpendicular_squared > radius_squared {
                continue;
            }
            let intersection = projection - (radius_squared - perpendicular_squared).sqrt();
            let distance = intersection.max(0.0);
            if distance > max_distance {
                continue;
            }
            if nearest.map_or(true, |(best, _)| distance < best) {
                nearest = Some((distance, entity.id));
            }
        }
        nearest.map(|(_, id)| id)
    }

    /// Adds a bounded horizontal impulse away from an attacker and a vertical
    /// lift. Non-finite or non-positive impulses are ignored.
    pub fn knockback_entity(
        &mut self,
        id: EntityId,
        attacker: Vec3,
        horizontal: f32,
        vertical: f32,
    ) -> bool {
        if !horizontal.is_finite() || !vertical.is_finite() || horizontal <= 0.0 || vertical < 0.0 {
            return false;
        }
        let Some(entity) = self.entities.iter_mut().find(|entity| entity.id == id) else {
            return false;
        };
        let dx = entity.position.x - attacker.x;
        let dz = entity.position.z - attacker.z;
        let length = (dx * dx + dz * dz).sqrt();
        if length <= f32::EPSILON {
            return false;
        }
        let impulse = horizontal.clamp(0.0, 12.0);
        entity.velocity.x = dx / length * impulse;
        entity.velocity.z = dz / length * impulse;
        entity.velocity.y = entity.velocity.y.max(vertical.clamp(0.0, 12.0));
        true
    }

    /// Applies combat damage and returns the defeated creature snapshot, if any.
    /// The snapshot is copied before removal so the caller can resolve its drops.
    pub fn damage_entity_with_snapshot(
        &mut self,
        id: EntityId,
        amount: u8,
    ) -> Option<(u8, Option<EntitySnapshot>)> {
        let index = self.entities.iter().position(|entity| entity.id == id)?;
        if amount == 0 {
            return Some((self.entities[index].health, None));
        }
        self.entities[index].health = self.entities[index].health.saturating_sub(amount);
        let remaining = self.entities[index].health;
        let defeated = if remaining == 0 {
            Some(self.entities.swap_remove(index).snapshot())
        } else {
            None
        };
        Some((remaining, defeated))
    }

    /// Compatibility wrapper for callers that only need remaining health.
    pub fn damage_entity(&mut self, id: EntityId, amount: u8) -> Option<u8> {
        self.damage_entity_with_snapshot(id, amount)
            .map(|(remaining, _)| remaining)
    }

    /// Advances all live entities by a bounded amount of simulation time.
    /// The caller supplies the authoritative world and player snapshot. The
    /// returned damage is advisory; the session applies it to survival state.
    pub fn tick(
        &mut self,
        world: &World,
        player: PlayerState,
        difficulty: Difficulty,
        delta_seconds: f32,
    ) -> EntityTickReport {
        if !delta_seconds.is_finite() || delta_seconds <= 0.0 || !valid_position(player.position) {
            return EntityTickReport::default();
        }
        let mut remaining = delta_seconds.min(ENTITY_MAX_CATCH_UP_SECONDS);
        let mut report = EntityTickReport::default();
        let hostile_damage = difficulty.capabilities().hostile_damage_permille;

        while remaining > 0.0 {
            let dt = remaining.min(ENTITY_STEP_SECONDS);
            remaining -= dt;
            self.simulation_tick = self.simulation_tick.wrapping_add(1);

            let mut index = 0;
            while index < self.entities.len() {
                let entity = &mut self.entities[index];
                let distance_x = entity.position.x - player.position.x;
                let distance_z = entity.position.z - player.position.z;
                if (entity.hostile && !difficulty.capabilities().hostile_mobs_spawn)
                    || distance_x * distance_x + distance_z * distance_z
                        > entity.ai.despawn_distance * entity.ai.despawn_distance
                {
                    self.entities.swap_remove(index);
                    report.removed = report.removed.saturating_add(1);
                    continue;
                }
                if entity.kind == EntityKind::Enderman
                    && player_looks_at_entity(world, player, entity)
                {
                    entity.anger_timer = 20.0;
                }
                let damage = tick_entity(
                    entity,
                    world,
                    player,
                    dt,
                    hostile_damage,
                    self.simulation_tick,
                );
                report.player_damage = report.player_damage.saturating_add(damage);
                report.updated = report.updated.saturating_add(1);
                if entity.health == 0 || !valid_position(entity.position) {
                    self.entities.swap_remove(index);
                    report.removed = report.removed.saturating_add(1);
                    continue;
                }
                index += 1;
            }
        }
        report
    }
}

fn player_looks_at_entity(world: &World, player: PlayerState, entity: &Entity) -> bool {
    let origin = player.eye_position();
    let direction = player.look_direction();
    let center = Vec3::new(
        entity.position.x,
        entity.position.y + entity.height * 0.5,
        entity.position.z,
    );
    let offset = Vec3::new(
        center.x - origin.x,
        center.y - origin.y,
        center.z - origin.z,
    );
    let projection = offset.x * direction.x + offset.y * direction.y + offset.z * direction.z;
    if !projection.is_finite() || projection <= 0.0 || projection > 32.0 {
        return false;
    }
    let perpendicular_squared = (offset.length_squared() - projection * projection).max(0.0);
    if perpendicular_squared > (entity.width * 0.5 + 0.25).powi(2) {
        return false;
    }
    let samples = (projection / 0.2).ceil() as usize;
    for sample in 1..samples {
        let distance = (sample as f32 * 0.2).min(projection - 0.05);
        let point = Vec3::new(
            origin.x + direction.x * distance,
            origin.y + direction.y * distance,
            origin.z + direction.z * distance,
        );
        let block_y = point.y.floor() as i32;
        if block_y < 0 || block_y >= CHUNK_HEIGHT as i32 {
            return false;
        }
        if world
            .get_block(
                point.x.floor() as i32,
                block_y as usize,
                point.z.floor() as i32,
            )
            .map_or(true, |block| block.is_solid())
        {
            return false;
        }
    }
    true
}

fn tick_entity(
    entity: &mut Entity,
    world: &World,
    player: PlayerState,
    dt: f32,
    hostile_damage_permille: u16,
    simulation_tick: u64,
) -> u16 {
    entity.anger_timer = (entity.anger_timer - dt).max(0.0);
    let dx = player.position.x - entity.position.x;
    let dz = player.position.z - entity.position.z;
    let distance_squared = dx * dx + dz * dz;
    let desired: [f32; 2];
    let mut desired_vertical = 0.0;
    let player_distance = distance_squared.sqrt();
    let mut creeper_damage = None;
    if entity.kind == EntityKind::Creeper {
        if distance_squared > 49.0 {
            entity.creeper_fuse_timer = 0.0;
        } else {
            if distance_squared <= 9.0 && entity.creeper_fuse_timer <= 0.0 {
                entity.creeper_fuse_timer = 1.5;
            }
            if entity.creeper_fuse_timer > 0.0 {
                entity.creeper_fuse_timer = (entity.creeper_fuse_timer - dt).max(0.0);
                if entity.creeper_fuse_timer <= f32::EPSILON * 8.0 {
                    entity.creeper_fuse_timer = 0.0;
                    entity.health = 0;
                    creeper_damage =
                        Some(((1.0 - player_distance / 3.0).clamp(0.0, 1.0) * 24.0).ceil() as u16);
                }
            }
        }
    }
    let flying = matches!(
        entity.kind,
        EntityKind::Bat
            | EntityKind::Blaze
            | EntityKind::Ghast
            | EntityKind::EnderDragon
            | EntityKind::Wither
    );
    let water_surface = if entity.kind == EntityKind::Squid {
        squid_water_surface(world, entity.position)
    } else {
        None
    };
    let swimming = water_surface.is_some();

    if entity.kind == EntityKind::Villager {
        if let Some(target) = entity.navigation_target {
            let tx = target.x - entity.position.x;
            let tz = target.z - entity.position.z;
            let distance = (tx * tx + tz * tz).sqrt();
            if distance > 0.65 {
                desired = [tx / distance, tz / distance];
                entity.yaw = tx.atan2(tz);
            } else {
                desired = [0.0, 0.0];
            }
        } else {
            desired = [0.0, 0.0];
        }
    } else if entity.kind == EntityKind::Creeper && entity.creeper_fuse_timer > 0.0 {
        desired = [0.0, 0.0];
    } else if entity.anger_timer > 0.0 && distance_squared <= entity.ai.despawn_distance.powi(2) {
        let distance = distance_squared.sqrt().max(0.001);
        desired = [dx / distance, dz / distance];
        entity.yaw = dx.atan2(dz);
    } else if entity.hostile
        && entity.ai.ranged_projectile.is_some()
        && distance_squared <= entity.ai.ranged_attack_max_distance.powi(2)
    {
        let distance = distance_squared.sqrt().max(0.001);
        if distance < entity.ai.ranged_attack_min_distance {
            desired = [-dx / distance, -dz / distance];
        } else {
            desired = [0.0, 0.0];
        }
        entity.yaw = dx.atan2(dz);
    } else if flying && entity.hostile && distance_squared <= entity.ai.notice_distance.powi(2) {
        let distance = distance_squared.sqrt().max(0.001);
        desired = [dx / distance, dz / distance];
        desired_vertical = ((player.position.y + 0.8 - entity.position.y) * 0.35).clamp(-1.0, 1.0);
        entity.yaw = dx.atan2(dz);
    } else if flying {
        entity.wander_timer -= dt;
        if entity.wander_timer <= 0.0 {
            let bits = mix64(
                entity.id.0
                    ^ simulation_tick.rotate_left(11)
                    ^ (entity.wander_timer.to_bits() as u64).rotate_left(23)
                    ^ entity.position.x.to_bits() as u64
                    ^ (entity.position.z.to_bits() as u64).rotate_left(29),
            );
            entity.wander_angle = unit_hash(bits) * std::f32::consts::TAU;
            entity.wander_timer = 2.0 + unit_hash(bits.rotate_left(7)) * 3.0;
        }
        desired = [entity.wander_angle.sin(), entity.wander_angle.cos()];
        desired_vertical = (simulation_tick as f32 * 0.075 + entity.id.0 as f32).sin() * 0.2;
        entity.yaw = entity.wander_angle;
    } else if entity.hostile && distance_squared <= entity.ai.notice_distance.powi(2) {
        let distance = distance_squared.sqrt().max(0.001);
        desired = [dx / distance, dz / distance];
        entity.yaw = dx.atan2(dz);
    } else if !entity.hostile && distance_squared <= entity.ai.flee_distance.powi(2) {
        let distance = distance_squared.sqrt().max(0.001);
        desired = [-dx / distance, -dz / distance];
        entity.yaw = desired[0].atan2(desired[1]);
    } else {
        entity.wander_timer -= dt;
        if entity.wander_timer <= 0.0 {
            let bits = mix64(
                entity.id.0
                    ^ simulation_tick.rotate_left(11)
                    ^ (entity.wander_timer.to_bits() as u64).rotate_left(23)
                    ^ entity.position.x.to_bits() as u64
                    ^ (entity.position.z.to_bits() as u64).rotate_left(29),
            );
            entity.wander_angle = unit_hash(bits) * std::f32::consts::TAU;
            entity.wander_timer = 2.0 + unit_hash(bits.rotate_left(7)) * 3.0;
        }
        desired = [entity.wander_angle.sin(), entity.wander_angle.cos()];
        entity.yaw = entity.wander_angle;
    }

    let speed = entity.move_speed;
    entity.velocity.x = desired[0] * speed;
    entity.velocity.z = desired[1] * speed;
    if let Some(surface_y) = water_surface {
        let target_y = surface_y - 0.8;
        desired_vertical = ((target_y - entity.position.y) * 0.75).clamp(-1.0, 1.0);
    }
    if flying || swimming {
        entity.velocity.y = desired_vertical * speed;
    } else {
        entity.velocity.y -= ENTITY_GRAVITY * dt;
    }

    let next_x = entity.position.x + entity.velocity.x * dt;
    if !entity_collides(
        world,
        entity.width,
        entity.height,
        next_x,
        entity.position.y,
        entity.position.z,
    ) {
        entity.position.x = next_x;
    } else if matches!(entity.kind, EntityKind::Spider | EntityKind::CaveSpider) {
        entity.velocity.y = entity.velocity.y.max(3.0);
        entity.wander_timer = 0.0;
    } else {
        entity.velocity.x = 0.0;
        entity.wander_timer = 0.0;
    }

    let next_z = entity.position.z + entity.velocity.z * dt;
    if !entity_collides(
        world,
        entity.width,
        entity.height,
        entity.position.x,
        entity.position.y,
        next_z,
    ) {
        entity.position.z = next_z;
    } else {
        entity.velocity.z = 0.0;
        entity.wander_timer = 0.0;
    }

    if !flying
        && matches!(
            entity.kind,
            EntityKind::Slime | EntityKind::MagmaCube | EntityKind::Rabbit
        )
        && entity.velocity.y <= 0.0
        && entity_collides(
            world,
            entity.width,
            entity.height,
            entity.position.x,
            entity.position.y - 0.05,
            entity.position.z,
        )
    {
        let interval = if matches!(entity.kind, EntityKind::Slime | EntityKind::MagmaCube) {
            15
        } else {
            23
        };
        if (simulation_tick + entity.id.0) % interval == 0 {
            entity.velocity.y = if interval == 15 { 4.0 } else { 3.2 };
        }
    }

    let next_y = entity.position.y + entity.velocity.y * dt;
    if !entity_collides(
        world,
        entity.width,
        entity.height,
        entity.position.x,
        next_y,
        entity.position.z,
    ) {
        entity.position.y = next_y;
    } else if entity.velocity.y < 0.0 {
        entity.position.y = next_y.ceil();
        entity.velocity.y = 0.0;
    } else {
        entity.velocity.y = 0.0;
    }

    if let Some(damage) = creeper_damage {
        return damage;
    }
    if (entity.hostile || entity.anger_timer > 0.0)
        && entity.attack_damage > 0
        && entity.ai.attack_distance > 0.0
    {
        entity.attack_cooldown = (entity.attack_cooldown - dt).max(0.0);
        if distance_squared <= entity.ai.attack_distance.powi(2) && entity.attack_cooldown <= 0.0 {
            entity.attack_cooldown = entity.ai.attack_cooldown_seconds;
            return ((u32::from(entity.attack_damage) * u32::from(hostile_damage_permille) + 500)
                / 1000) as u16;
        }
    }
    0
}

fn squid_water_surface(world: &World, position: Vec3) -> Option<f32> {
    if !valid_position(position) {
        return None;
    }
    let x = position.x.floor() as i32;
    let z = position.z.floor() as i32;
    let mut top = position.y.floor() as usize;
    if world.get_block(x, top, z) != Some(Block::WATER) {
        return None;
    }
    while top + 1 < CHUNK_HEIGHT
        && world.get_block(x, top + 1, z) == Some(Block::WATER)
    {
        top += 1;
    }
    Some(top as f32 + 1.0)
}

fn entity_collides(world: &World, width: f32, height: f32, x: f32, feet_y: f32, z: f32) -> bool {
    if !x.is_finite() || !feet_y.is_finite() || !z.is_finite() {
        return true;
    }
    let radius = (width * 0.5).clamp(0.2, 4.0);
    let min_x = (x - radius).floor() as i32;
    let max_x = (x + radius - 0.001).floor() as i32;
    let min_y = feet_y.floor() as i32;
    let max_y = (feet_y + height.min(12.0) - 0.001).floor() as i32;
    let min_z = (z - radius).floor() as i32;
    let max_z = (z + radius - 0.001).floor() as i32;
    for bx in min_x..=max_x {
        for by in min_y..=max_y {
            for bz in min_z..=max_z {
                if by < 0
                    || by >= CHUNK_HEIGHT as i32
                    || world
                        .get_block(bx, by as usize, bz)
                        .map_or(true, |block| block.is_solid())
                {
                    return true;
                }
            }
        }
    }
    false
}

fn entity_save_digest64(bytes: &[u8]) -> u64 {
    let mut digest = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        digest ^= u64::from(*byte);
        digest = digest.wrapping_mul(0x0000_0100_0000_01B3);
    }
    digest
}

fn read_u64(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
        bytes[offset + 4],
        bytes[offset + 5],
        bytes[offset + 6],
        bytes[offset + 7],
    ])
}

fn valid_position(position: Vec3) -> bool {
    position.x.is_finite()
        && position.y.is_finite()
        && position.z.is_finite()
        && position.x.abs() <= i32::MAX as f32 / 2.0
        && position.z.abs() <= i32::MAX as f32 / 2.0
        && position.y >= 0.0
        && position.y < CHUNK_HEIGHT as f32
}

fn mix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn unit_hash(value: u64) -> f32 {
    (mix64(value) >> 40) as f32 / ((1_u32 << 24) - 1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_world::{Block, Chunk, ChunkPosition};

    fn flat_world() -> World {
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, Block::STONE);
            }
        }
        world.insert_chunk(chunk);
        world
    }

    fn player() -> PlayerState {
        PlayerState::spawn(Vec3::new(8.0, 1.0, 8.0))
    }

    #[test]
    fn natural_spawn_candidate_uses_only_authoritative_world_light() {
        let key = ContentKey::new("rustoria:cow").unwrap();
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));
        let mut candidate = NaturalSpawnCandidate {
            key,
            position: Vec3::new(8.0, 100.0, 8.0),
            light_level: 15,
            chunk_loaded: true,
        };

        candidate.refresh_light_from_world(&world);
        assert_eq!(candidate.light_level, 0);
        assert!(!candidate.chunk_loaded);

        world.rebuild_lighting();
        candidate.refresh_light_from_world(&world);
        assert_eq!(candidate.light_level, 15);
        assert!(candidate.chunk_loaded);

        world.set_block(8, 100, 8, Block::STONE).unwrap();
        candidate.refresh_light_from_world(&world);
        assert_eq!(candidate.light_level, 0);
        assert!(!candidate.chunk_loaded);

        world.rebuild_lighting();
        candidate.refresh_light_from_world(&world);
        assert_eq!(candidate.light_level, 0);
        assert!(candidate.chunk_loaded);
    }

    #[test]
    fn natural_spawn_light_uses_day_sky_and_night_block_channels() {
        let position = ChunkPosition::default();
        let mut world = World::new();
        world.insert_chunk(Chunk::new(position));
        let chunk = world.get_chunk_mut(position).unwrap();
        let lighting = chunk.lighting_mut();
        assert!(lighting.sky_mut().fill(15));
        assert!(lighting.block_mut().set_at(8, 64, 8, 6));

        let mut candidate = NaturalSpawnCandidate {
            key: ContentKey::new("rustoria:cow").unwrap(),
            position: Vec3::new(8.5, 64.0, 8.5),
            light_level: 0,
            chunk_loaded: false,
        };
        candidate.refresh_light_from_world_at_time(&world, true);
        assert!(candidate.chunk_loaded);
        assert_eq!(candidate.light_level, 15);

        candidate.refresh_light_from_world_at_time(&world, false);
        assert!(candidate.chunk_loaded);
        assert_eq!(candidate.light_level, 6);
    }

    #[test]
    fn squid_swims_toward_the_water_surface_instead_of_sinking() {
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                for y in 10..=12 {
                    chunk.set(x, y, z, Block::WATER);
                }
            }
        }
        world.insert_chunk(chunk);

        let mut manager = EntityManager::new(912);
        manager
            .spawn(EntityKind::Squid, Vec3::new(8.5, 10.0, 8.5))
            .unwrap();
        let distant_player = PlayerState::spawn(Vec3::new(30.0, 1.0, 30.0));
        for _ in 0..20 {
            manager.tick(&world, distant_player, Difficulty::Normal, 0.25);
        }

        let squid = manager.snapshots().next().expect("squid remains alive");
        assert!(
            (10.0..13.0).contains(&squid.position.y),
            "squid should remain within the water column, got {}",
            squid.position.y
        );
    }

    #[test]
    fn natural_spawn_batch_never_exceeds_its_candidate_budget() {
        let mut registry = EntityRegistry::new();
        rustoria_content_registry::register_base_game_entities(&mut registry).unwrap();
        let key = ContentKey::new("rustoria:wolf").unwrap();
        let candidates = (0..5)
            .map(|index| NaturalSpawnCandidate {
                key: key.clone(),
                position: Vec3::new(16.0 + index as f32, 1.0, 8.0),
                light_level: 15,
                chunk_loaded: true,
            })
            .collect::<Vec<_>>();
        let mut manager = EntityManager::new(77);

        let report = manager
            .try_spawn_natural_batch(&registry, &candidates, player(), Difficulty::Normal, 2)
            .unwrap();

        assert_eq!(report.attempted, 2);
        assert!(report.spawned <= report.attempted);
        assert!(manager.len() <= report.spawned);
        let idle = manager
            .try_spawn_natural_batch(&registry, &candidates, player(), Difficulty::Normal, 0)
            .unwrap();
        assert_eq!(idle, NaturalSpawnBatchReport::default());
    }

    #[test]
    fn natural_spawn_batch_rotates_candidates_between_simulation_ticks() {
        let mut registry = EntityRegistry::new();
        for name in ["cow", "sheep", "pig", "chicken"] {
            let key = ContentKey::new(format!("rustoria:{name}")).unwrap();
            registry
                .register_entity(
                    key.clone(),
                    rustoria_content_registry::entities::EntityDefinition {
                        class: rustoria_content_registry::entities::EntityClass::Passive,
                        spawn_group: rustoria_content_registry::entities::SpawnGroup::Animal,
                        width: 0.6,
                        height: 1.0,
                        max_health: 10,
                        movement_speed: 0.25,
                        attack_damage: 0,
                    },
                )
                .unwrap();
            registry
                .register_ai_definition(
                    key,
                    EntityAiDefinition {
                        natural_spawn_min_light: 9,
                        natural_spawn_max_light: 15,
                        natural_spawn_weight_permille: 1_000,
                        ..EntityAiDefinition::default()
                    },
                )
                .unwrap();
        }
        let candidates = [
            ("cow", Vec3::new(20.0, 1.0, 8.0)),
            ("sheep", Vec3::new(8.0, 1.0, 20.0)),
            ("pig", Vec3::new(20.0, 1.0, 20.0)),
            ("chicken", Vec3::new(0.0, 1.0, 20.0)),
        ]
        .into_iter()
        .map(|(name, position)| NaturalSpawnCandidate {
            key: ContentKey::new(format!("rustoria:{name}")).unwrap(),
            position,
            light_level: 15,
            chunk_loaded: true,
        })
        .collect::<Vec<_>>();
        let mut manager = EntityManager::new(321);

        let first = manager
            .try_spawn_natural_batch(&registry, &candidates, player(), Difficulty::Normal, 1)
            .unwrap();
        assert_eq!(first.attempted, 1);
        assert_eq!(first.spawned, 1);
        assert_eq!(manager.snapshots().next().unwrap().kind, EntityKind::Cow);

        // Advancing one fixed step advances the deterministic candidate window.
        manager.tick(
            &flat_world(),
            player(),
            Difficulty::Normal,
            ENTITY_STEP_SECONDS,
        );
        let second = manager
            .try_spawn_natural_batch(&registry, &candidates, player(), Difficulty::Normal, 1)
            .unwrap();
        assert_eq!(second.attempted, 1);
        assert_eq!(second.spawned, 1);
        assert!(manager
            .snapshots()
            .any(|entity| entity.kind == EntityKind::Sheep));
    }

    #[test]
    fn natural_spawn_batch_stops_after_two_successful_insertions() {
        let mut registry = EntityRegistry::new();
        for name in ["cow", "sheep", "pig", "chicken"] {
            let key = ContentKey::new(format!("rustoria:{name}")).unwrap();
            registry
                .register_entity(
                    key.clone(),
                    rustoria_content_registry::entities::EntityDefinition {
                        class: rustoria_content_registry::entities::EntityClass::Passive,
                        spawn_group: rustoria_content_registry::entities::SpawnGroup::Animal,
                        width: 0.6,
                        height: 1.0,
                        max_health: 10,
                        movement_speed: 0.25,
                        attack_damage: 0,
                    },
                )
                .unwrap();
            registry
                .register_ai_definition(
                    key,
                    EntityAiDefinition {
                        natural_spawn_min_light: 9,
                        natural_spawn_max_light: 15,
                        natural_spawn_weight_permille: 1_000,
                        ..EntityAiDefinition::default()
                    },
                )
                .unwrap();
        }

        let candidates = [
            ("cow", Vec3::new(20.0, 1.0, 8.0)),
            ("sheep", Vec3::new(8.0, 1.0, 20.0)),
            ("pig", Vec3::new(20.0, 1.0, 20.0)),
            ("chicken", Vec3::new(0.0, 1.0, 20.0)),
        ]
        .into_iter()
        .map(|(name, position)| NaturalSpawnCandidate {
            key: ContentKey::new(format!("rustoria:{name}")).unwrap(),
            position,
            light_level: 15,
            chunk_loaded: true,
        })
        .collect::<Vec<_>>();
        let mut manager = EntityManager::new(123);

        let report = manager
            .try_spawn_natural_batch(
                &registry,
                &candidates,
                player(),
                Difficulty::Normal,
                candidates.len(),
            )
            .unwrap();

        assert_eq!(report.attempted, 2);
        assert_eq!(report.spawned, 2);
        assert_eq!(manager.len(), 2);
    }

    #[test]
    fn neutral_wolves_retaliate_as_a_pack_but_endermen_react_individually() {
        let mut registry = EntityRegistry::new();
        rustoria_content_registry::register_base_game_entities(&mut registry).unwrap();
        let mut manager = EntityManager::new(41);
        let wolf_key = ContentKey::new("rustoria:wolf").unwrap();
        let first_wolf = manager
            .spawn_registered(&registry, &wolf_key, Vec3::new(9.0, 1.0, 8.0))
            .unwrap();
        let second_wolf = manager
            .spawn_registered(&registry, &wolf_key, Vec3::new(12.0, 1.0, 8.0))
            .unwrap();
        assert_eq!(
            manager.anger_neutral_group_at(first_wolf, EntityKind::Wolf, Vec3::new(9.0, 1.0, 8.0)),
            2
        );
        assert!(manager.is_entity_angry(first_wolf));
        assert!(manager.is_entity_angry(second_wolf));
        let report = manager.tick(&flat_world(), player(), Difficulty::Normal, 0.25);
        assert!(report.player_damage > 0);

        let mut endermen = EntityManager::new(42);
        let first = endermen
            .spawn_registered(
                &registry,
                &ContentKey::new("rustoria:enderman").unwrap(),
                Vec3::new(10.0, 1.0, 8.0),
            )
            .unwrap();
        let second = endermen
            .spawn_registered(
                &registry,
                &ContentKey::new("rustoria:enderman").unwrap(),
                Vec3::new(12.0, 1.0, 8.0),
            )
            .unwrap();
        assert_eq!(
            endermen.anger_neutral_group_at(first, EntityKind::Enderman, Vec3::new(10.0, 1.0, 8.0)),
            1
        );
        assert!(endermen.is_entity_angry(first));
        assert!(!endermen.is_entity_angry(second));

        let saved = endermen.encode_save().unwrap();
        let restored = EntityManager::decode_save_with_registry(&saved, &registry).unwrap();
        assert!(!restored.is_entity_angry(first));
    }

    #[test]
    fn enderman_stare_triggers_anger_only_with_clear_line_of_sight() {
        let mut registry = EntityRegistry::new();
        rustoria_content_registry::register_base_game_entities(&mut registry).unwrap();
        let enderman_key = ContentKey::new("rustoria:enderman").unwrap();
        let position = Vec3::new(8.0, 1.0, 12.0);
        let mut looking_player = player();
        looking_player.yaw = 0.0;

        let mut visible = EntityManager::new(51);
        let visible_id = visible
            .spawn_registered(&registry, &enderman_key, position)
            .unwrap();
        visible.tick(
            &flat_world(),
            looking_player,
            Difficulty::Normal,
            ENTITY_STEP_SECONDS,
        );
        assert!(visible.is_entity_angry(visible_id));

        let mut obstructed_world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, Block::STONE);
            }
        }
        chunk.set(8, 2, 10, Block::STONE);
        obstructed_world.insert_chunk(chunk);
        let mut obstructed = EntityManager::new(52);
        let obstructed_id = obstructed
            .spawn_registered(&registry, &enderman_key, position)
            .unwrap();
        obstructed.tick(
            &obstructed_world,
            looking_player,
            Difficulty::Normal,
            ENTITY_STEP_SECONDS,
        );
        assert!(!obstructed.is_entity_angry(obstructed_id));
    }

    #[test]
    fn creeper_fuse_explodes_after_close_range_warning_and_spiders_climb_walls() {
        let mut registry = EntityRegistry::new();
        rustoria_content_registry::register_base_game_entities(&mut registry).unwrap();
        let mut creepers = EntityManager::new(61);
        let creeper = creepers
            .spawn_registered(
                &registry,
                &ContentKey::new("rustoria:creeper").unwrap(),
                Vec3::new(9.0, 1.0, 8.0),
            )
            .unwrap();
        for _ in 0..28 {
            let report = creepers.tick(&flat_world(), player(), Difficulty::Normal, 0.05);
            assert_eq!(report.player_damage, 0);
        }
        assert!(creepers.snapshots().any(|entity| entity.id == creeper));
        let explosion = creepers.tick(&flat_world(), player(), Difficulty::Normal, 0.1);
        assert!(explosion.player_damage > 0);
        assert!(!creepers.snapshots().any(|entity| entity.id == creeper));

        let mut wall_world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, Block::STONE);
            }
        }
        chunk.set(10, 1, 8, Block::STONE);
        chunk.set(10, 2, 8, Block::STONE);
        wall_world.insert_chunk(chunk);
        let mut spiders = EntityManager::new(62);
        let spider = spiders
            .spawn_registered(
                &registry,
                &ContentKey::new("rustoria:spider").unwrap(),
                Vec3::new(8.0, 1.0, 8.0),
            )
            .unwrap();
        let far_player = PlayerState::spawn(Vec3::new(14.0, 1.0, 8.0));
        for _ in 0..40 {
            spiders.tick(&wall_world, far_player, Difficulty::Normal, 0.05);
        }
        let spider_state = spiders
            .snapshots()
            .find(|entity| entity.id == spider)
            .unwrap();
        assert!(
            spider_state.position.y > 1.0,
            "spiders should climb vertical obstacles"
        );
    }

    #[test]
    fn registered_ranged_archetypes_emit_cooldown_limited_shots_in_range() {
        let mut registry = EntityRegistry::new();
        rustoria_content_registry::register_base_game_entities(&mut registry).unwrap();
        let mut manager = EntityManager::new(19);
        let skeleton = manager
            .spawn_registered(
                &registry,
                &ContentKey::new("rustoria:skeleton").unwrap(),
                Vec3::new(8.0, 1.0, 8.0),
            )
            .unwrap();
        let target = PlayerState::spawn(Vec3::new(20.0, 1.0, 8.0));
        let requests = manager.ranged_attack_requests(&registry, target, ENTITY_STEP_SECONDS);
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].owner, skeleton);
        assert_eq!(requests[0].projectile.as_str(), "rustoria:arrow");
        assert!(requests[0].velocity.x > 0.0);
        assert!(requests[0].velocity.length_squared() > 0.0);
        assert!(manager
            .ranged_attack_requests(&registry, target, ENTITY_STEP_SECONDS)
            .is_empty());

        let mut distant = EntityManager::new(20);
        distant
            .spawn_registered(
                &registry,
                &ContentKey::new("rustoria:ghast").unwrap(),
                Vec3::new(8.0, 1.0, 8.0),
            )
            .unwrap();
        let far_player = PlayerState::spawn(Vec3::new(100.0, 1.0, 8.0));
        assert!(distant
            .ranged_attack_requests(&registry, far_player, ENTITY_STEP_SECONDS)
            .is_empty());
    }

    #[test]
    fn flying_and_hopping_archetypes_use_distinct_vertical_movement() {
        let world = flat_world();
        let mut flying = EntityManager::new(7);
        let bat = flying
            .spawn(EntityKind::Bat, Vec3::new(6.0, 3.0, 6.0))
            .unwrap();
        flying.tick(&world, player(), Difficulty::Normal, 0.25);
        let bat_after = flying.snapshots().find(|entity| entity.id == bat).unwrap();
        assert!(bat_after.position.y > 3.0);

        let mut hopping = EntityManager::new(7);
        let rabbit = hopping
            .spawn(EntityKind::Rabbit, Vec3::new(6.0, 1.0, 6.0))
            .unwrap();
        let mut observed_airborne = false;
        for _ in 0..80 {
            hopping.tick(&world, player(), Difficulty::Normal, ENTITY_STEP_SECONDS);
            let state = hopping
                .snapshots()
                .find(|entity| entity.id == rabbit)
                .unwrap();
            observed_airborne |= state.position.y > 1.0;
        }
        assert!(
            observed_airborne,
            "rabbits should periodically hop from solid ground"
        );
    }

    #[test]
    fn registered_natural_spawn_uses_registry_ai_and_light_policy() {
        let mut registry = EntityRegistry::new();
        let zombie = ContentKey::new("rustoria:zombie").unwrap();
        registry
            .register_entity(
                zombie.clone(),
                rustoria_content_registry::EntityDefinition {
                    class: rustoria_content_registry::EntityClass::Hostile,
                    spawn_group: rustoria_content_registry::SpawnGroup::Monster,
                    width: 0.6,
                    height: 1.95,
                    max_health: 20,
                    movement_speed: 0.23,
                    attack_damage: 3,
                },
            )
            .unwrap();
        let ai = EntityAiDefinition {
            notice_distance: 20.0,
            flee_distance: 0.0,
            attack_distance: 2.0,
            attack_cooldown_seconds: 1.5,
            despawn_distance: 64.0,
            natural_spawn_min_distance: 8.0,
            natural_spawn_max_distance: 24.0,
            natural_spawn_min_light: 0,
            natural_spawn_max_light: 7,
            natural_spawn_weight_permille: 1_000,
            ranged_projectile: None,
            ranged_attack_min_distance: 0.0,
            ranged_attack_max_distance: 0.0,
            ranged_projectile_speed: 0.0,
            ranged_attack_cooldown_seconds: 0.0,
        };
        registry.register_ai_definition(zombie.clone(), ai).unwrap();

        let mut manager = EntityManager::new(99);
        let id = manager
            .try_spawn_natural_registered(
                &registry,
                &zombie,
                Vec3::new(16.0, 1.0, 8.0),
                NaturalSpawnContext {
                    player: player(),
                    difficulty: Difficulty::Normal,
                    light_level: 0,
                    chunk_loaded: true,
                },
            )
            .unwrap()
            .unwrap();
        let entity = manager
            .entities
            .iter()
            .find(|entity| entity.id == id)
            .unwrap();
        assert_eq!(entity.ai, ai);
        assert_eq!(entity.width, 0.6);
        assert_eq!(entity.health, 20);

        // The older call shape must use the same registry-weighted policy.
        let mut compatibility = EntityManager::new(99);
        assert!(compatibility
            .try_spawn_registered_natural(
                &registry,
                &zombie,
                Vec3::new(16.0, 1.0, 8.0),
                player(),
                Difficulty::Normal,
                0,
                true,
            )
            .unwrap()
            .is_some());

        let mut second = EntityManager::new(99);
        assert!(second
            .try_spawn_natural_registered(
                &registry,
                &zombie,
                Vec3::new(16.0, 1.0, 8.0),
                NaturalSpawnContext {
                    player: player(),
                    difficulty: Difficulty::Normal,
                    light_level: 15,
                    chunk_loaded: true,
                },
            )
            .unwrap()
            .is_none());
    }

    #[test]
    fn all_catalogued_archetypes_have_unique_stable_save_tags_and_content_keys() {
        let kinds = [
            EntityKind::Cow,
            EntityKind::Sheep,
            EntityKind::Zombie,
            EntityKind::Bat,
            EntityKind::Blaze,
            EntityKind::CaveSpider,
            EntityKind::Chicken,
            EntityKind::Creeper,
            EntityKind::Donkey,
            EntityKind::ElderGuardian,
            EntityKind::Enderman,
            EntityKind::Endermite,
            EntityKind::EnderDragon,
            EntityKind::Ghast,
            EntityKind::Giant,
            EntityKind::Guardian,
            EntityKind::Horse,
            EntityKind::Husk,
            EntityKind::IronGolem,
            EntityKind::MagmaCube,
            EntityKind::Mooshroom,
            EntityKind::Mule,
            EntityKind::Ocelot,
            EntityKind::Pig,
            EntityKind::Rabbit,
            EntityKind::Shulker,
            EntityKind::Silverfish,
            EntityKind::Skeleton,
            EntityKind::SkeletonHorse,
            EntityKind::Slime,
            EntityKind::SnowGolem,
            EntityKind::Spider,
            EntityKind::Squid,
            EntityKind::Stray,
            EntityKind::Villager,
            EntityKind::Witch,
            EntityKind::Wither,
            EntityKind::Wolf,
            EntityKind::ZombieHorse,
            EntityKind::ZombiePigman,
            EntityKind::ZombieVillager,
        ];
        let mut tags = std::collections::BTreeSet::new();
        let mut keys = std::collections::BTreeSet::new();
        for kind in kinds {
            assert!(tags.insert(kind.save_tag()));
            assert!(keys.insert(kind.content_key()));
            assert_eq!(EntityKind::from_save_tag(kind.save_tag()), Some(kind));
            assert!(kind.max_health() > 0);
            let (width, height) = kind.dimensions();
            assert!(width.is_finite() && width > 0.0);
            assert!(height.is_finite() && height > 0.0);
            assert!(kind.move_speed().is_finite() && kind.move_speed() >= 0.0);
        }
        assert_eq!(kinds.len(), 41);
        assert_eq!(tags.len(), kinds.len());
        assert_eq!(keys.len(), kinds.len());
    }

    #[test]
    fn legacy_entity_save_tags_one_to_three_still_decode_unchanged() {
        assert_eq!(EntityKind::from_save_tag(1), Some(EntityKind::Cow));
        assert_eq!(EntityKind::from_save_tag(2), Some(EntityKind::Sheep));
        assert_eq!(EntityKind::from_save_tag(3), Some(EntityKind::Zombie));
    }

    #[test]
    fn registry_keys_resolve_all_legacy_runtime_kinds_without_changing_save_tags() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let kinds = [
            EntityKind::Cow,
            EntityKind::Sheep,
            EntityKind::Zombie,
            EntityKind::Bat,
            EntityKind::Blaze,
            EntityKind::CaveSpider,
            EntityKind::Chicken,
            EntityKind::Creeper,
            EntityKind::Donkey,
            EntityKind::ElderGuardian,
            EntityKind::Enderman,
            EntityKind::Endermite,
            EntityKind::EnderDragon,
            EntityKind::Ghast,
            EntityKind::Giant,
            EntityKind::Guardian,
            EntityKind::Horse,
            EntityKind::Husk,
            EntityKind::IronGolem,
            EntityKind::MagmaCube,
            EntityKind::Mooshroom,
            EntityKind::Mule,
            EntityKind::Ocelot,
            EntityKind::Pig,
            EntityKind::Rabbit,
            EntityKind::Shulker,
            EntityKind::Silverfish,
            EntityKind::Skeleton,
            EntityKind::SkeletonHorse,
            EntityKind::Slime,
            EntityKind::SnowGolem,
            EntityKind::Spider,
            EntityKind::Squid,
            EntityKind::Stray,
            EntityKind::Villager,
            EntityKind::Witch,
            EntityKind::Wither,
            EntityKind::Wolf,
            EntityKind::ZombieHorse,
            EntityKind::ZombiePigman,
            EntityKind::ZombieVillager,
        ];
        for kind in kinds {
            let key = ContentKey::new(kind.content_key()).unwrap();
            assert!(content.entities.entity(&key).is_some());
            assert_eq!(EntityKind::from_content_key(kind.content_key()), Some(kind));
            assert_eq!(
                EntityKind::from_save_tag(kind.save_tag()),
                Some(kind),
                "registry mapping must not alter legacy save tags"
            );
        }
        assert_eq!(EntityKind::from_content_key("example:custom_mob"), None);
    }

    #[test]
    fn registry_spawn_rejects_unknown_keys_without_consuming_entity_ids() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut manager = EntityManager::new(13);
        let unknown = ContentKey::new("rustoria:unregistered_mob").unwrap();
        assert_eq!(
            manager.spawn_registered(&content.entities, &unknown, Vec3::new(4.0, 1.0, 4.0)),
            Err(EntitySpawnError::UnknownArchetype)
        );
        let zombie = ContentKey::new("rustoria:zombie").unwrap();
        assert_eq!(
            manager.spawn_registered(&content.entities, &zombie, Vec3::new(4.0, 1.0, 4.0)),
            Ok(EntityId(1))
        );
        assert_eq!(manager.snapshots().next().unwrap().kind, EntityKind::Zombie);
    }

    #[test]
    fn registry_spawn_uses_catalogue_physics_and_save_reload_rehydrates_them() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let key = ContentKey::new("rustoria:zombie").unwrap();
        let mut manager = EntityManager::new(31);
        manager
            .spawn_registered(&content.entities, &key, Vec3::new(5.0, 1.0, 5.0))
            .unwrap();

        let live = manager.entities[0];
        let definition = content.entities.entity(&key).unwrap();
        assert_eq!(live.width, definition.width);
        assert_eq!(live.height, definition.height);
        assert!((live.move_speed - definition.movement_speed * 5.0).abs() < 0.0001);
        assert_eq!(live.attack_damage, definition.attack_damage);
        assert!(live.hostile);

        let bytes = manager.encode_save().unwrap();
        let restored = EntityManager::decode_save_with_registry(&bytes, &content.entities).unwrap();
        let loaded = restored.entities[0];
        assert_eq!(loaded.width, live.width);
        assert_eq!(loaded.height, live.height);
        assert_eq!(loaded.move_speed, live.move_speed);
        assert_eq!(loaded.attack_damage, live.attack_damage);
        assert_eq!(loaded.hostile, live.hostile);
    }

    #[test]
    fn entity_population_is_hard_bounded() {
        let mut entities = EntityManager::new(7);
        for _ in 0..MAX_LIVE_ENTITIES {
            entities
                .spawn(EntityKind::Cow, Vec3::new(8.0, 1.0, 8.0))
                .unwrap();
        }
        assert_eq!(
            entities.spawn(EntityKind::Sheep, Vec3::new(8.0, 1.0, 8.0)),
            Err(EntitySpawnError::CapacityReached)
        );
    }

    #[test]
    fn invalid_spawn_positions_are_rejected_without_consuming_ids() {
        let mut entities = EntityManager::new(9);
        assert_eq!(
            entities.spawn(EntityKind::Zombie, Vec3::new(f32::NAN, 1.0, 1.0)),
            Err(EntitySpawnError::InvalidPosition)
        );
        assert_eq!(
            entities.spawn(EntityKind::Cow, Vec3::new(1.0, 1.0, 1.0)),
            Ok(EntityId(1))
        );
    }

    #[test]
    fn hostile_creatures_are_removed_in_peaceful_difficulty() {
        let world = flat_world();
        let mut entities = EntityManager::new(3);
        entities
            .spawn(EntityKind::Zombie, Vec3::new(5.0, 1.0, 8.0))
            .unwrap();
        let report = entities.tick(&world, player(), Difficulty::Peaceful, 1.0 / 20.0);
        assert_eq!(report.removed, 1);
        assert!(entities.is_empty());
    }

    #[test]
    fn hostile_creature_chases_and_attacks_with_difficulty_scaling() {
        let world = flat_world();
        let mut entities = EntityManager::new(4);
        entities
            .spawn(EntityKind::Zombie, Vec3::new(9.0, 1.0, 8.0))
            .unwrap();
        let _report = entities.tick(&world, player(), Difficulty::Normal, 0.05);
        assert!(entities.snapshots().next().unwrap().position.x < 9.0);
        let mut close = EntityManager::new(4);
        close
            .spawn(EntityKind::Zombie, Vec3::new(8.8, 1.0, 8.0))
            .unwrap();
        let report = close.tick(&world, player(), Difficulty::Hard, 0.05);
        assert_eq!(report.player_damage, 3);
    }

    #[test]
    fn passive_creature_moves_away_from_nearby_player() {
        let world = flat_world();
        let mut entities = EntityManager::new(5);
        entities
            .spawn(EntityKind::Cow, Vec3::new(9.0, 1.0, 8.0))
            .unwrap();
        entities.tick(&world, player(), Difficulty::Normal, 0.05);
        assert!(entities.snapshots().next().unwrap().position.x > 9.0);
    }

    #[test]
    fn catch_up_and_invalid_deltas_are_bounded() {
        let world = flat_world();
        let mut entities = EntityManager::new(6);
        entities
            .spawn(EntityKind::Cow, Vec3::new(9.0, 1.0, 8.0))
            .unwrap();
        let before = entities.snapshots().next().unwrap().position;
        entities.tick(&world, player(), Difficulty::Normal, f32::NAN);
        assert_eq!(entities.snapshots().next().unwrap().position, before);
        let report = entities.tick(&world, player(), Difficulty::Normal, 10.0);
        assert!(report.updated <= 10);
    }
    #[test]
    fn natural_spawns_require_loaded_chunks_valid_distance_and_matching_light() {
        let mut entities = EntityManager::new(42);
        let player = player();
        assert_eq!(
            entities.try_spawn_natural(
                EntityKind::Zombie,
                Vec3::new(20.0, 1.0, 8.0),
                player,
                Difficulty::Peaceful,
                0,
                true,
            ),
            Ok(None)
        );
        assert_eq!(
            entities.try_spawn_natural(
                EntityKind::Cow,
                Vec3::new(20.0, 1.0, 8.0),
                player,
                Difficulty::Normal,
                8,
                true,
            ),
            Ok(None)
        );
        assert_eq!(
            entities.try_spawn_natural(
                EntityKind::Cow,
                Vec3::new(20.0, 1.0, 8.0),
                player,
                Difficulty::Normal,
                15,
                false,
            ),
            Ok(None)
        );
    }

    #[test]
    fn natural_spawn_roll_is_deterministic_and_eventually_admits_eligible_creature() {
        let world = flat_world();
        let mut first = EntityManager::new(0x5255_5354);
        let mut second = EntityManager::new(0x5255_5354);
        let position = Vec3::new(20.0, 1.0, 8.0);
        let mut first_spawn = None;
        let mut second_spawn = None;
        for _ in 0..32 {
            if first_spawn.is_none() {
                first_spawn = first
                    .try_spawn_natural(
                        EntityKind::Cow,
                        position,
                        player(),
                        Difficulty::Normal,
                        15,
                        true,
                    )
                    .unwrap();
            }
            if second_spawn.is_none() {
                second_spawn = second
                    .try_spawn_natural(
                        EntityKind::Cow,
                        position,
                        player(),
                        Difficulty::Normal,
                        15,
                        true,
                    )
                    .unwrap();
            }
            if first_spawn.is_some() {
                break;
            }
            first.tick(&world, player(), Difficulty::Normal, ENTITY_STEP_SECONDS);
            second.tick(&world, player(), Difficulty::Normal, ENTITY_STEP_SECONDS);
        }
        assert_eq!(first_spawn, second_spawn);
        assert!(first_spawn.is_some());
    }

    #[test]
    fn look_ray_selects_nearest_creature_and_knockback_moves_it_away() {
        let mut entities = EntityManager::new(11);
        let near = entities
            .spawn(EntityKind::Cow, Vec3::new(8.0, 2.0, 10.0))
            .unwrap();
        entities
            .spawn(EntityKind::Sheep, Vec3::new(8.0, 2.0, 12.0))
            .unwrap();
        let player = player();
        assert_eq!(entities.target_entity(player, 6.0), Some(near));
        assert!(entities.knockback_entity(near, player.position, 4.0, 2.0));
        let moved = entities
            .snapshots()
            .find(|entity| entity.id == near)
            .unwrap();
        assert!(moved.velocity.z > 0.0);
        assert_eq!(entities.damage_entity(near, 10), Some(0));
        assert!(entities.target_entity(player, 6.0).is_some());
    }

    #[test]
    fn entity_state_round_trip_preserves_population_seed_ids_and_motion() {
        let mut entities = EntityManager::new(0x5255_5354);
        let cow = entities
            .spawn(EntityKind::Cow, Vec3::new(3.5, 1.0, 4.5))
            .unwrap();
        let zombie = entities
            .spawn(EntityKind::Zombie, Vec3::new(9.5, 1.0, 8.5))
            .unwrap();
        entities.damage_entity(cow, 2);
        entities.knockback_entity(zombie, Vec3::new(8.0, 1.0, 8.0), 3.0, 1.0);
        let expected: Vec<_> = entities.snapshots().collect();

        let encoded = entities.encode_save().unwrap();
        let mut restored = EntityManager::decode_save(&encoded).unwrap();

        assert_eq!(restored.world_seed, entities.world_seed);
        assert_eq!(restored.next_id, entities.next_id);
        assert_eq!(restored.simulation_tick, entities.simulation_tick);
        assert_eq!(restored.snapshots().collect::<Vec<_>>(), expected);
        assert_eq!(
            restored.spawn(EntityKind::Sheep, Vec3::new(5.0, 1.0, 5.0)),
            Ok(EntityId(3))
        );
    }

    #[test]
    fn entity_state_decoder_rejects_bad_header_length_ids_and_entity_fields() {
        let mut entities = EntityManager::new(4);
        entities
            .spawn(EntityKind::Cow, Vec3::new(3.0, 1.0, 3.0))
            .unwrap();
        let encoded = entities.encode_save().unwrap();

        let mut bad_header = encoded.clone();
        bad_header[0] = b'X';
        assert_eq!(
            EntityManager::decode_save(&bad_header).err(),
            Some(EntitySaveError::InvalidHeader)
        );

        assert_eq!(
            EntityManager::decode_save(&encoded[..encoded.len() - 1]).err(),
            Some(EntitySaveError::InvalidLength)
        );

        let mut bad_checksum = encoded.clone();
        bad_checksum[ENTITY_SAVE_HEADER_SIZE + 12] ^= 0x40;
        assert_eq!(
            EntityManager::decode_save(&bad_checksum).err(),
            Some(EntitySaveError::ChecksumMismatch)
        );

        let mut invalid_kind = encoded.clone();
        invalid_kind[ENTITY_SAVE_HEADER_SIZE + 8] = 99;
        refresh_entity_save_checksum(&mut invalid_kind);
        assert_eq!(
            EntityManager::decode_save(&invalid_kind).err(),
            Some(EntitySaveError::InvalidEntity)
        );

        let mut invalid_position = encoded.clone();
        let position_x = ENTITY_SAVE_HEADER_SIZE + 12;
        invalid_position[position_x..position_x + 4].copy_from_slice(&f32::NAN.to_le_bytes());
        refresh_entity_save_checksum(&mut invalid_position);
        assert_eq!(
            EntityManager::decode_save(&invalid_position).err(),
            Some(EntitySaveError::InvalidEntity)
        );
    }

    fn refresh_entity_save_checksum(bytes: &mut [u8]) {
        let checksum_offset = bytes.len() - ENTITY_SAVE_TRAILER_SIZE;
        let checksum = entity_save_digest64(&bytes[..checksum_offset]);
        bytes[checksum_offset..].copy_from_slice(&checksum.to_le_bytes());
    }

    #[test]
    fn entity_state_decoder_rejects_duplicate_ids_and_non_monotonic_next_id() {
        let mut entities = EntityManager::new(5);
        entities
            .spawn(EntityKind::Cow, Vec3::new(2.0, 1.0, 2.0))
            .unwrap();
        entities
            .spawn(EntityKind::Sheep, Vec3::new(3.0, 1.0, 3.0))
            .unwrap();
        let encoded = entities.encode_save().unwrap();

        let mut duplicate = encoded.clone();
        let first_id = duplicate[ENTITY_SAVE_HEADER_SIZE..ENTITY_SAVE_HEADER_SIZE + 8].to_vec();
        let second_id = ENTITY_SAVE_HEADER_SIZE + ENTITY_SAVE_ENTRY_SIZE;
        duplicate[second_id..second_id + 8].copy_from_slice(&first_id);
        refresh_entity_save_checksum(&mut duplicate);
        assert_eq!(
            EntityManager::decode_save(&duplicate).err(),
            Some(EntitySaveError::DuplicateEntityId)
        );

        let mut stale_next_id = encoded;
        stale_next_id[16..24].copy_from_slice(&1u64.to_le_bytes());
        refresh_entity_save_checksum(&mut stale_next_id);
        assert_eq!(
            EntityManager::decode_save(&stale_next_id).err(),
            Some(EntitySaveError::InvalidIdSpace)
        );
    }
}
