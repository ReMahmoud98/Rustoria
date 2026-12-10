//! Bounded runtime village agents: schedules, player interactions, and steering.
#![forbid(unsafe_code)]

use crate::structure_placement::VillageVillagerSpawn;
use crate::{EntityId, EntityKind, EntityManager, EntitySaveError, Vec3};
use rustoria_content_registry::villages::{
    InteractionKind, Profession, VillageRegistry, VillagerActionError, VillagerActivity,
    VillagerAgeGroup, VillagerAppearance, VillagerGender, VillagerInteractionResult,
    VillagerInteractionSnapshot, VillagerInteractionState,
};
use std::collections::BTreeMap;

pub const MAX_VILLAGER_AGENTS: usize = 64;
pub const VILLAGE_DAY_TICKS: u32 = 24_000;
pub const MARRIAGE_RELATIONSHIP_THRESHOLD: u8 = 80;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VillagerMarriageStatus {
    Single,
    ProposalPending,
    MarriedToPlayer,
}

const VILLAGER_SAVE_MAGIC: [u8; 4] = *b"RVIL";
const VILLAGER_SAVE_VERSION_V1: u16 = 1;
const VILLAGER_SAVE_VERSION_V2: u16 = 2;
const VILLAGER_SAVE_VERSION: u16 = 3;
const VILLAGER_SAVE_HEADER: usize = 8;
const VILLAGER_SAVE_ENTRY_V1: usize = 53;
const VILLAGER_SAVE_ENTRY_V2: usize = 62;
pub const MAX_PERSISTED_VILLAGE_REGIONS: usize = 32;
const VILLAGE_REGION_SAVE_ENTRY: usize = 17;
const MAX_VILLAGE_REGION_COORDINATE: i64 = 234_375;
const VILLAGER_SAVE_TRAILER: usize = 8;
pub const MAX_VILLAGER_SAVE_BYTES: usize = VILLAGER_SAVE_HEADER
    + MAX_VILLAGER_AGENTS * VILLAGER_SAVE_ENTRY_V2
    + 2
    + MAX_PERSISTED_VILLAGE_REGIONS * VILLAGE_REGION_SAVE_ENTRY
    + VILLAGER_SAVE_TRAILER;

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

#[derive(Clone, Debug, PartialEq)]
pub struct VillagerPresentationSnapshot {
    pub entity: EntityId,
    pub position: Vec3,
    pub profession: Profession,
    pub appearance: Option<VillagerAppearance>,
    pub marriage_status: VillagerMarriageStatus,
    pub activity: VillagerActivity,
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
    SpawnFailed,
    NotVillager,
    InvalidPosition,
    AlreadyRegistered,
    VillageRegionIncomplete,
    UnknownVillager,
    UnknownProfession,
    MarriageNotEligible,
    InsufficientRelationship,
    AlreadyMarried,
    NotMarried,
    ProposalNotPending,
    InvalidAppearance,
    Interaction(VillagerActionError),
}

impl From<VillagerActionError> for VillagerRuntimeError {
    fn from(value: VillagerActionError) -> Self {
        Self::Interaction(value)
    }
}

#[derive(Clone, Debug)]
struct VillagerAgent {
    profession: Profession,
    home: VillagerHome,
    appearance: Option<VillagerAppearance>,
    marriage_status: VillagerMarriageStatus,
    interaction: VillagerInteractionState,
}

#[derive(Clone, Copy, Debug, Default)]
struct VillageRegionProgress {
    stamped_chunks: u64,
    population_spawned: bool,
}

#[derive(Clone, Debug, Default)]
pub struct VillagerManager {
    agents: BTreeMap<EntityId, VillagerAgent>,
    generated_regions: BTreeMap<(i64, i64), VillageRegionProgress>,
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

    pub fn has_generated_region(&self, region_x: i64, region_z: i64) -> bool {
        self.generated_regions
            .get(&(region_x, region_z))
            .is_some_and(|progress| progress.population_spawned)
    }

    pub fn generated_region_count(&self) -> usize {
        self.generated_regions.len()
    }

    pub fn village_region_stamped_chunk_count(&self, region_x: i64, region_z: i64) -> u32 {
        self.generated_regions
            .get(&(region_x, region_z))
            .map_or(0, |progress| progress.stamped_chunks.count_ones())
    }

    pub fn village_region_stamp_complete(&self, region_x: i64, region_z: i64) -> bool {
        self.generated_regions
            .get(&(region_x, region_z))
            .is_some_and(|progress| progress.stamped_chunks == u64::MAX)
    }

    pub fn village_chunk_is_stamped(
        &self,
        region_x: i64,
        region_z: i64,
        chunk: rustoria_world::ChunkPosition,
    ) -> bool {
        let start_x = region_x.saturating_mul(8);
        let start_z = region_z.saturating_mul(8);
        let local_x = i64::from(chunk.x) - start_x;
        let local_z = i64::from(chunk.z) - start_z;
        if !(0..8).contains(&local_x) || !(0..8).contains(&local_z) {
            return false;
        }
        let bit = 1_u64 << (local_x as u32 * 8 + local_z as u32);
        self.generated_regions
            .get(&(region_x, region_z))
            .is_some_and(|progress| progress.stamped_chunks & bit != 0)
    }

    /// Reserves one bounded region ledger entry before beginning terrain edits.
    pub fn reserve_village_region(
        &mut self,
        region_x: i64,
        region_z: i64,
    ) -> Result<(), VillagerRuntimeError> {
        if !Self::valid_region(region_x, region_z) {
            return Err(VillagerRuntimeError::InvalidPosition);
        }
        if self
            .generated_regions
            .get(&(region_x, region_z))
            .is_some_and(|progress| progress.population_spawned)
        {
            return Err(VillagerRuntimeError::AlreadyRegistered);
        }
        if !self.generated_regions.contains_key(&(region_x, region_z))
            && self.generated_regions.len() >= MAX_PERSISTED_VILLAGE_REGIONS
        {
            return Err(VillagerRuntimeError::CapacityReached);
        }
        self.generated_regions
            .entry((region_x, region_z))
            .or_default();
        Ok(())
    }

    /// Records a successfully stamped chunk. The bit is set only after the
    /// caller's transactional world edit has completed.
    pub fn mark_village_chunk_stamped(
        &mut self,
        region_x: i64,
        region_z: i64,
        chunk: rustoria_world::ChunkPosition,
    ) -> Result<bool, VillagerRuntimeError> {
        if !Self::valid_region(region_x, region_z) {
            return Err(VillagerRuntimeError::InvalidPosition);
        }
        let start_x = region_x
            .checked_mul(8)
            .ok_or(VillagerRuntimeError::InvalidPosition)?;
        let start_z = region_z
            .checked_mul(8)
            .ok_or(VillagerRuntimeError::InvalidPosition)?;
        let local_x = i64::from(chunk.x) - start_x;
        let local_z = i64::from(chunk.z) - start_z;
        if !(0..8).contains(&local_x) || !(0..8).contains(&local_z) {
            return Err(VillagerRuntimeError::InvalidPosition);
        }
        self.reserve_village_region(region_x, region_z)?;
        let progress = self
            .generated_regions
            .get_mut(&(region_x, region_z))
            .unwrap();
        if progress.population_spawned {
            return Err(VillagerRuntimeError::AlreadyRegistered);
        }
        let bit = 1_u64 << (local_x as u32 * 8 + local_z as u32);
        let changed = progress.stamped_chunks & bit == 0;
        progress.stamped_chunks |= bit;
        Ok(changed)
    }

    fn valid_region(region_x: i64, region_z: i64) -> bool {
        region_x.unsigned_abs() <= MAX_VILLAGE_REGION_COORDINATE as u64
            && region_z.unsigned_abs() <= MAX_VILLAGE_REGION_COORDINATE as u64
    }

    /// Encodes bounded villager identity, profession, routine destinations, and interaction state.
    pub fn encode_save(&self) -> Result<Vec<u8>, EntitySaveError> {
        if self.agents.len() > MAX_VILLAGER_AGENTS {
            return Err(EntitySaveError::CapacityExceeded);
        }
        if self.generated_regions.len() > MAX_PERSISTED_VILLAGE_REGIONS
            || self.generated_regions.iter().any(|((x, z), progress)| {
                !Self::valid_region(*x, *z)
                    || (progress.population_spawned && progress.stamped_chunks != u64::MAX)
            })
        {
            return Err(EntitySaveError::CapacityExceeded);
        }
        let mut bytes = Vec::with_capacity(
            VILLAGER_SAVE_HEADER
                + self.agents.len() * VILLAGER_SAVE_ENTRY_V2
                + 2
                + self.generated_regions.len() * VILLAGE_REGION_SAVE_ENTRY
                + VILLAGER_SAVE_TRAILER,
        );
        bytes.extend_from_slice(&VILLAGER_SAVE_MAGIC);
        bytes.extend_from_slice(&VILLAGER_SAVE_VERSION.to_le_bytes());
        bytes.extend_from_slice(&(self.agents.len() as u16).to_le_bytes());
        for (id, agent) in &self.agents {
            if ![
                agent.home.home,
                agent.home.workstation,
                agent.home.gathering_point,
            ]
            .iter()
            .all(|position| valid_position(*position))
            {
                return Err(EntitySaveError::InvalidEntity);
            }
            let profession = profession_to_id(agent.profession);
            let state = agent.interaction.snapshot();
            bytes.extend_from_slice(&id.0.to_le_bytes());
            bytes.push(profession);
            for value in [
                agent.home.home.x,
                agent.home.home.y,
                agent.home.home.z,
                agent.home.workstation.x,
                agent.home.workstation.y,
                agent.home.workstation.z,
                agent.home.gathering_point.x,
                agent.home.gathering_point.y,
                agent.home.gathering_point.z,
            ] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            bytes.push(activity_to_id(state.activity));
            bytes.push(state.relationship_points);
            bytes.extend_from_slice(&state.interaction_count.to_le_bytes());
            bytes.push(state.cooldown_ticks);
            bytes.extend_from_slice(&state.activity_ticks_remaining.to_le_bytes());
            bytes.push(u8::from(state.quest_available) | (u8::from(state.quest_accepted) << 1));
            if let Some(appearance) = agent.appearance.as_ref() {
                bytes.push(1);
                bytes.push(style_to_id(appearance.style));
                bytes.push(gender_to_id(appearance.gender));
                bytes.push(age_group_to_id(appearance.age_group));
                bytes.push(appearance.face_variant);
                bytes.push(appearance.outfit_variant);
                bytes.push(appearance.accent_palette);
                bytes.push(appearance.accessory_variant);
            } else {
                bytes.extend_from_slice(&[0; 8]);
            }
            bytes.push(marriage_status_to_id(agent.marriage_status));
        }
        bytes.extend_from_slice(&(self.generated_regions.len() as u16).to_le_bytes());
        for ((region_x, region_z), progress) in &self.generated_regions {
            let region_x = i32::try_from(*region_x).map_err(|_| EntitySaveError::InvalidEntity)?;
            let region_z = i32::try_from(*region_z).map_err(|_| EntitySaveError::InvalidEntity)?;
            bytes.extend_from_slice(&region_x.to_le_bytes());
            bytes.extend_from_slice(&region_z.to_le_bytes());
            bytes.extend_from_slice(&progress.stamped_chunks.to_le_bytes());
            bytes.push(u8::from(progress.population_spawned));
        }
        let checksum = villager_digest64(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        if bytes.len() > MAX_VILLAGER_SAVE_BYTES {
            return Err(EntitySaveError::InvalidLength);
        }
        Ok(bytes)
    }

    /// Decodes and validates the complete villager payload against the restored entity set.
    pub fn decode_save(
        bytes: &[u8],
        entities: &EntityManager,
        registry: &VillageRegistry,
    ) -> Result<Self, EntitySaveError> {
        if bytes.len() < VILLAGER_SAVE_HEADER + VILLAGER_SAVE_TRAILER
            || bytes.get(..4) != Some(&VILLAGER_SAVE_MAGIC[..])
        {
            return Err(EntitySaveError::InvalidHeader);
        }
        let version = read_villager_u16(bytes, 4);
        let entry_size = match version {
            VILLAGER_SAVE_VERSION_V1 => VILLAGER_SAVE_ENTRY_V1,
            VILLAGER_SAVE_VERSION_V2 | VILLAGER_SAVE_VERSION => VILLAGER_SAVE_ENTRY_V2,
            _ => return Err(EntitySaveError::UnsupportedVersion),
        };
        let count = usize::from(read_villager_u16(bytes, 6));
        if count > MAX_VILLAGER_AGENTS {
            return Err(EntitySaveError::CapacityExceeded);
        }
        let entries_end = VILLAGER_SAVE_HEADER
            .checked_add(
                count
                    .checked_mul(entry_size)
                    .ok_or(EntitySaveError::InvalidLength)?,
            )
            .ok_or(EntitySaveError::InvalidLength)?;
        let region_count = if version == VILLAGER_SAVE_VERSION {
            if bytes.len() < entries_end + 2 + VILLAGER_SAVE_TRAILER {
                return Err(EntitySaveError::InvalidLength);
            }
            usize::from(read_villager_u16(bytes, entries_end))
        } else {
            0
        };
        if region_count > MAX_PERSISTED_VILLAGE_REGIONS {
            return Err(EntitySaveError::CapacityExceeded);
        }
        let expected = entries_end
            .checked_add(if version == VILLAGER_SAVE_VERSION {
                2 + region_count * VILLAGE_REGION_SAVE_ENTRY
            } else {
                0
            })
            .and_then(|length| length.checked_add(VILLAGER_SAVE_TRAILER))
            .ok_or(EntitySaveError::InvalidLength)?;
        if bytes.len() != expected || bytes.len() > MAX_VILLAGER_SAVE_BYTES {
            return Err(EntitySaveError::InvalidLength);
        }
        let checksum_offset = bytes.len() - VILLAGER_SAVE_TRAILER;
        if read_villager_u64(bytes, checksum_offset) != villager_digest64(&bytes[..checksum_offset])
        {
            return Err(EntitySaveError::ChecksumMismatch);
        }

        let mut agents = BTreeMap::new();
        let mut offset = VILLAGER_SAVE_HEADER;
        for _ in 0..count {
            let id = EntityId(read_villager_u64(bytes, offset));
            offset += 8;
            let profession =
                profession_from_id(bytes[offset]).ok_or(EntitySaveError::InvalidEntity)?;
            offset += 1;
            if registry.profession(profession).is_none() {
                return Err(EntitySaveError::InvalidEntity);
            }
            let mut values = [0.0_f32; 9];
            for value in &mut values {
                *value = f32::from_le_bytes(
                    bytes[offset..offset + 4]
                        .try_into()
                        .map_err(|_| EntitySaveError::InvalidLength)?,
                );
                offset += 4;
            }
            let home = VillagerHome {
                home: Vec3::new(values[0], values[1], values[2]),
                workstation: Vec3::new(values[3], values[4], values[5]),
                gathering_point: Vec3::new(values[6], values[7], values[8]),
            };
            if ![home.home, home.workstation, home.gathering_point]
                .iter()
                .all(|position| valid_position(*position))
            {
                return Err(EntitySaveError::InvalidEntity);
            }
            let activity = activity_from_id(bytes[offset]).ok_or(EntitySaveError::InvalidEntity)?;
            offset += 1;
            let relationship_points = bytes[offset];
            offset += 1;
            let interaction_count = read_villager_u16(bytes, offset);
            offset += 2;
            let cooldown_ticks = bytes[offset];
            offset += 1;
            let activity_ticks_remaining = read_villager_u16(bytes, offset);
            offset += 2;
            let flags = bytes[offset];
            offset += 1;
            if flags & !0b11 != 0 {
                return Err(EntitySaveError::InvalidEntity);
            }
            let interaction =
                VillagerInteractionState::from_snapshot(VillagerInteractionSnapshot {
                    activity,
                    relationship_points,
                    interaction_count,
                    cooldown_ticks,
                    activity_ticks_remaining,
                    quest_available: flags & 1 != 0,
                    quest_accepted: flags & 2 != 0,
                })
                .ok_or(EntitySaveError::InvalidEntity)?;
            let (appearance, marriage_status) = if version >= VILLAGER_SAVE_VERSION_V2 {
                let present = bytes[offset];
                offset += 1;
                let style = bytes[offset];
                let gender = bytes[offset + 1];
                let age_group = bytes[offset + 2];
                let face_variant = bytes[offset + 3];
                let outfit_variant = bytes[offset + 4];
                let accent_palette = bytes[offset + 5];
                let accessory_variant = bytes[offset + 6];
                offset += 7;
                let appearance = match present {
                    0 => {
                        if [
                            style,
                            gender,
                            age_group,
                            face_variant,
                            outfit_variant,
                            accent_palette,
                            accessory_variant,
                        ]
                        .iter()
                        .any(|value| *value != 0)
                        {
                            return Err(EntitySaveError::InvalidEntity);
                        }
                        None
                    }
                    1 => {
                        let appearance = VillagerAppearance {
                            style: style_from_id(style).ok_or(EntitySaveError::InvalidEntity)?,
                            gender: gender_from_id(gender).ok_or(EntitySaveError::InvalidEntity)?,
                            age_group: age_group_from_id(age_group)
                                .ok_or(EntitySaveError::InvalidEntity)?,
                            face_variant,
                            outfit_variant,
                            accent_palette,
                            accessory_variant,
                        };
                        if !registry.appearances().contains(&appearance) {
                            return Err(EntitySaveError::InvalidEntity);
                        }
                        Some(appearance)
                    }
                    _ => return Err(EntitySaveError::InvalidEntity),
                };
                let marriage_status =
                    marriage_status_from_id(bytes[offset]).ok_or(EntitySaveError::InvalidEntity)?;
                offset += 1;
                if marriage_status != VillagerMarriageStatus::Single
                    && !matches!(
                        appearance.as_ref(),
                        Some(VillagerAppearance {
                            gender: VillagerGender::Feminine,
                            age_group: VillagerAgeGroup::Adult,
                            ..
                        })
                    )
                {
                    return Err(EntitySaveError::InvalidEntity);
                }
                (appearance, marriage_status)
            } else {
                (None, VillagerMarriageStatus::Single)
            };
            let entity = entities
                .snapshots()
                .find(|snapshot| snapshot.id == id)
                .ok_or(EntitySaveError::InvalidEntity)?;
            if entity.kind != EntityKind::Villager {
                return Err(EntitySaveError::InvalidEntity);
            }
            if agents
                .insert(
                    id,
                    VillagerAgent {
                        profession,
                        home,
                        appearance,
                        marriage_status,
                        interaction,
                    },
                )
                .is_some()
            {
                return Err(EntitySaveError::DuplicateEntityId);
            }
        }
        let mut generated_regions = BTreeMap::new();
        if version == VILLAGER_SAVE_VERSION {
            let mut region_offset = entries_end + 2;
            for _ in 0..region_count {
                let region_x = i64::from(i32::from_le_bytes(
                    bytes[region_offset..region_offset + 4]
                        .try_into()
                        .map_err(|_| EntitySaveError::InvalidLength)?,
                ));
                let region_z = i64::from(i32::from_le_bytes(
                    bytes[region_offset + 4..region_offset + 8]
                        .try_into()
                        .map_err(|_| EntitySaveError::InvalidLength)?,
                ));
                let stamped_chunks = u64::from_le_bytes(
                    bytes[region_offset + 8..region_offset + 16]
                        .try_into()
                        .map_err(|_| EntitySaveError::InvalidLength)?,
                );
                let population_spawned = match bytes[region_offset + 16] {
                    0 => false,
                    1 => true,
                    _ => return Err(EntitySaveError::InvalidEntity),
                };
                region_offset += VILLAGE_REGION_SAVE_ENTRY;
                if !Self::valid_region(region_x, region_z)
                    || (population_spawned && stamped_chunks != u64::MAX)
                    || generated_regions
                        .insert(
                            (region_x, region_z),
                            VillageRegionProgress {
                                stamped_chunks,
                                population_spawned,
                            },
                        )
                        .is_some()
                {
                    return Err(EntitySaveError::InvalidEntity);
                }
            }
        }
        Ok(Self {
            agents,
            generated_regions,
        })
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
        let appearance = if registry.appearances().is_empty() {
            None
        } else {
            let index = (id.0 % registry.appearances().len() as u64) as usize;
            registry.appearances().get(index).cloned()
        };
        self.agents.insert(
            id,
            VillagerAgent {
                profession,
                home,
                appearance,
                marriage_status: VillagerMarriageStatus::Single,
                interaction: VillagerInteractionState::new(),
            },
        );
        Ok(())
    }

    /// Registers a villager with an explicit appearance selected by village generation.
    pub fn register_with_appearance(
        &mut self,
        entities: &EntityManager,
        registry: &VillageRegistry,
        id: EntityId,
        profession: Profession,
        home: VillagerHome,
        appearance: VillagerAppearance,
    ) -> Result<(), VillagerRuntimeError> {
        if !registry.appearances().contains(&appearance) {
            return Err(VillagerRuntimeError::InvalidAppearance);
        }
        self.register(entities, registry, id, profession, home)?;
        if let Some(agent) = self.agents.get_mut(&id) {
            agent.appearance = Some(appearance);
        }
        Ok(())
    }

    /// Spawns a region population once and records its stable region identity.
    /// The region is marked only after every villager has been created successfully.
    pub fn spawn_village_region_population(
        &mut self,
        entities: &mut EntityManager,
        registry: &VillageRegistry,
        region_x: i64,
        region_z: i64,
        population: &[VillageVillagerSpawn],
    ) -> Result<Vec<EntityId>, VillagerRuntimeError> {
        if !Self::valid_region(region_x, region_z) {
            return Err(VillagerRuntimeError::InvalidPosition);
        }
        if self.has_generated_region(region_x, region_z) {
            return Err(VillagerRuntimeError::AlreadyRegistered);
        }
        if !self.village_region_stamp_complete(region_x, region_z) {
            return Err(VillagerRuntimeError::VillageRegionIncomplete);
        }
        let spawned = self.spawn_village_population(entities, registry, population)?;
        if let Some(progress) = self.generated_regions.get_mut(&(region_x, region_z)) {
            progress.population_spawned = true;
        }
        Ok(spawned)
    }

    /// Spawns a whole planned village population atomically; partial populations are rolled back.
    pub fn spawn_village_population(
        &mut self,
        entities: &mut EntityManager,
        registry: &VillageRegistry,
        population: &[VillageVillagerSpawn],
    ) -> Result<Vec<EntityId>, VillagerRuntimeError> {
        if self.agents.len() + population.len() > MAX_VILLAGER_AGENTS {
            return Err(VillagerRuntimeError::CapacityReached);
        }
        let mut spawned = Vec::with_capacity(population.len());
        for plan in population {
            let id = match entities.spawn(
                EntityKind::Villager,
                Vec3::new(plan.home[0], plan.home[1], plan.home[2]),
            ) {
                Ok(id) => id,
                Err(_) => {
                    for spawned_id in spawned.drain(..) {
                        self.remove(entities, spawned_id);
                        entities.remove(spawned_id);
                    }
                    return Err(VillagerRuntimeError::SpawnFailed);
                }
            };
            let home = VillagerHome {
                home: Vec3::new(plan.home[0], plan.home[1], plan.home[2]),
                workstation: Vec3::new(
                    plan.workstation[0],
                    plan.workstation[1],
                    plan.workstation[2],
                ),
                gathering_point: Vec3::new(
                    plan.gathering_point[0],
                    plan.gathering_point[1],
                    plan.gathering_point[2],
                ),
            };
            let registered = if let Some(appearance) = &plan.appearance {
                self.register_with_appearance(
                    entities,
                    registry,
                    id,
                    plan.profession,
                    home,
                    appearance.clone(),
                )
            } else {
                self.register(entities, registry, id, plan.profession, home)
            };
            if let Err(error) = registered {
                entities.remove(id);
                for spawned_id in spawned.drain(..) {
                    self.remove(entities, spawned_id);
                    entities.remove(spawned_id);
                }
                return Err(error);
            }
            spawned.push(id);
        }
        Ok(spawned)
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
        if action == InteractionKind::Flirt
            && !matches!(
                agent.appearance.as_ref(),
                Some(VillagerAppearance {
                    age_group: VillagerAgeGroup::Adult,
                    ..
                })
            )
        {
            return Err(VillagerActionError::InteractionUnavailable.into());
        }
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

    /// Resolves the closest registered villager within a bounded interaction radius.
    /// BTreeMap iteration plus the explicit entity-ID tie-break keeps selection deterministic.
    pub fn nearest_villager(
        &self,
        entities: &EntityManager,
        origin: Vec3,
        max_distance: f32,
    ) -> Option<VillagerPresentationSnapshot> {
        if !origin.x.is_finite()
            || !origin.y.is_finite()
            || !origin.z.is_finite()
            || !max_distance.is_finite()
            || max_distance < 0.0
        {
            return None;
        }
        let max_distance_squared = max_distance * max_distance;
        self.presentation_snapshots(entities)
            .into_iter()
            .filter_map(|snapshot| {
                let dx = snapshot.position.x - origin.x;
                let dy = snapshot.position.y - origin.y;
                let dz = snapshot.position.z - origin.z;
                let distance_squared = dx * dx + dy * dy + dz * dz;
                (distance_squared.is_finite() && distance_squared <= max_distance_squared)
                    .then_some((distance_squared, snapshot))
            })
            .min_by(|(left_distance, left), (right_distance, right)| {
                left_distance
                    .total_cmp(right_distance)
                    .then_with(|| left.entity.cmp(&right.entity))
            })
            .map(|(_, snapshot)| snapshot)
    }

    pub fn presentation_snapshots(
        &self,
        entities: &EntityManager,
    ) -> Vec<VillagerPresentationSnapshot> {
        self.agents
            .iter()
            .filter_map(|(id, agent)| {
                let entity = entities
                    .snapshots()
                    .find(|snapshot| snapshot.id == *id && snapshot.kind == EntityKind::Villager)?;
                Some(VillagerPresentationSnapshot {
                    entity: *id,
                    position: entity.position,
                    profession: agent.profession,
                    appearance: agent.appearance.clone(),
                    marriage_status: agent.marriage_status,
                    activity: agent.interaction.activity(),
                    relationship_points: agent.interaction.relationship_points(),
                })
            })
            .collect()
    }

    pub fn appearance(&self, id: EntityId) -> Option<VillagerAppearance> {
        self.agents.get(&id)?.appearance.clone()
    }

    pub fn marriage_status(&self, id: EntityId) -> Option<VillagerMarriageStatus> {
        Some(self.agents.get(&id)?.marriage_status)
    }

    /// Starts a non-explicit relationship progression only for adult feminine villagers.
    pub fn propose_marriage(
        &mut self,
        id: EntityId,
    ) -> Result<VillagerMarriageStatus, VillagerRuntimeError> {
        let agent = self
            .agents
            .get_mut(&id)
            .ok_or(VillagerRuntimeError::UnknownVillager)?;
        if !matches!(
            agent.appearance.as_ref(),
            Some(VillagerAppearance {
                gender: VillagerGender::Feminine,
                age_group: VillagerAgeGroup::Adult,
                ..
            })
        ) {
            return Err(VillagerRuntimeError::MarriageNotEligible);
        }
        if agent.marriage_status != VillagerMarriageStatus::Single {
            return Err(VillagerRuntimeError::AlreadyMarried);
        }
        if agent.interaction.relationship_points() < MARRIAGE_RELATIONSHIP_THRESHOLD {
            return Err(VillagerRuntimeError::InsufficientRelationship);
        }
        agent.marriage_status = VillagerMarriageStatus::ProposalPending;
        Ok(agent.marriage_status)
    }

    pub fn accept_marriage_proposal(
        &mut self,
        id: EntityId,
    ) -> Result<VillagerMarriageStatus, VillagerRuntimeError> {
        let agent = self
            .agents
            .get_mut(&id)
            .ok_or(VillagerRuntimeError::UnknownVillager)?;
        if agent.marriage_status != VillagerMarriageStatus::ProposalPending {
            return Err(VillagerRuntimeError::ProposalNotPending);
        }
        agent.marriage_status = VillagerMarriageStatus::MarriedToPlayer;
        Ok(agent.marriage_status)
    }

    pub fn cancel_marriage_proposal(
        &mut self,
        id: EntityId,
    ) -> Result<VillagerMarriageStatus, VillagerRuntimeError> {
        let agent = self
            .agents
            .get_mut(&id)
            .ok_or(VillagerRuntimeError::UnknownVillager)?;
        if agent.marriage_status != VillagerMarriageStatus::ProposalPending {
            return Err(VillagerRuntimeError::ProposalNotPending);
        }
        agent.marriage_status = VillagerMarriageStatus::Single;
        Ok(agent.marriage_status)
    }

    pub fn divorce_from_player(
        &mut self,
        id: EntityId,
    ) -> Result<VillagerMarriageStatus, VillagerRuntimeError> {
        let agent = self
            .agents
            .get_mut(&id)
            .ok_or(VillagerRuntimeError::UnknownVillager)?;
        if agent.marriage_status != VillagerMarriageStatus::MarriedToPlayer {
            return Err(VillagerRuntimeError::NotMarried);
        }
        agent.marriage_status = VillagerMarriageStatus::Single;
        Ok(agent.marriage_status)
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

fn style_to_id(style: rustoria_content_registry::villages::VillagerStyle) -> u8 {
    use rustoria_content_registry::villages::VillagerStyle::*;
    match style {
        Classic => 0,
        Traveler => 1,
        Artisan => 2,
        Scholar => 3,
        Merchant => 4,
        Elder => 5,
        Youthful => 6,
    }
}

fn style_from_id(value: u8) -> Option<rustoria_content_registry::villages::VillagerStyle> {
    use rustoria_content_registry::villages::VillagerStyle::*;
    Some(match value {
        0 => Classic,
        1 => Traveler,
        2 => Artisan,
        3 => Scholar,
        4 => Merchant,
        5 => Elder,
        6 => Youthful,
        _ => return None,
    })
}

fn gender_to_id(gender: VillagerGender) -> u8 {
    match gender {
        VillagerGender::Masculine => 0,
        VillagerGender::Feminine => 1,
        VillagerGender::Neutral => 2,
    }
}

fn gender_from_id(value: u8) -> Option<VillagerGender> {
    Some(match value {
        0 => VillagerGender::Masculine,
        1 => VillagerGender::Feminine,
        2 => VillagerGender::Neutral,
        _ => return None,
    })
}

fn age_group_to_id(age_group: VillagerAgeGroup) -> u8 {
    match age_group {
        VillagerAgeGroup::Youth => 0,
        VillagerAgeGroup::Adult => 1,
        VillagerAgeGroup::Elder => 2,
    }
}

fn age_group_from_id(value: u8) -> Option<VillagerAgeGroup> {
    Some(match value {
        0 => VillagerAgeGroup::Youth,
        1 => VillagerAgeGroup::Adult,
        2 => VillagerAgeGroup::Elder,
        _ => return None,
    })
}

fn marriage_status_to_id(status: VillagerMarriageStatus) -> u8 {
    match status {
        VillagerMarriageStatus::Single => 0,
        VillagerMarriageStatus::ProposalPending => 1,
        VillagerMarriageStatus::MarriedToPlayer => 2,
    }
}

fn marriage_status_from_id(value: u8) -> Option<VillagerMarriageStatus> {
    Some(match value {
        0 => VillagerMarriageStatus::Single,
        1 => VillagerMarriageStatus::ProposalPending,
        2 => VillagerMarriageStatus::MarriedToPlayer,
        _ => return None,
    })
}

fn profession_to_id(profession: Profession) -> u8 {
    match profession {
        Profession::None => 0,
        Profession::Farmer => 1,
        Profession::Fisher => 2,
        Profession::Shepherd => 3,
        Profession::Fletcher => 4,
        Profession::Librarian => 5,
        Profession::Cartographer => 6,
        Profession::Cleric => 7,
        Profession::Armorer => 8,
        Profession::Weaponsmith => 9,
        Profession::Toolsmith => 10,
        Profession::Butcher => 11,
        Profession::Leatherworker => 12,
        Profession::Mason => 13,
    }
}

fn profession_from_id(value: u8) -> Option<Profession> {
    Some(match value {
        0 => Profession::None,
        1 => Profession::Farmer,
        2 => Profession::Fisher,
        3 => Profession::Shepherd,
        4 => Profession::Fletcher,
        5 => Profession::Librarian,
        6 => Profession::Cartographer,
        7 => Profession::Cleric,
        8 => Profession::Armorer,
        9 => Profession::Weaponsmith,
        10 => Profession::Toolsmith,
        11 => Profession::Butcher,
        12 => Profession::Leatherworker,
        13 => Profession::Mason,
        _ => return None,
    })
}

fn activity_to_id(activity: VillagerActivity) -> u8 {
    match activity {
        VillagerActivity::Idle => 0,
        VillagerActivity::FollowingPlayer => 1,
        VillagerActivity::WaitingAtHome => 2,
        VillagerActivity::Working => 3,
        VillagerActivity::Trading => 4,
        VillagerActivity::QuestAvailable => 5,
        VillagerActivity::QuestAccepted => 6,
        VillagerActivity::Gathering => 7,
        VillagerActivity::DefendingVillage => 8,
    }
}

fn activity_from_id(value: u8) -> Option<VillagerActivity> {
    Some(match value {
        0 => VillagerActivity::Idle,
        1 => VillagerActivity::FollowingPlayer,
        2 => VillagerActivity::WaitingAtHome,
        3 => VillagerActivity::Working,
        4 => VillagerActivity::Trading,
        5 => VillagerActivity::QuestAvailable,
        6 => VillagerActivity::QuestAccepted,
        7 => VillagerActivity::Gathering,
        8 => VillagerActivity::DefendingVillage,
        _ => return None,
    })
}

fn read_villager_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn read_villager_u64(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(
        bytes[offset..offset + 8]
            .try_into()
            .expect("bounded villager payload"),
    )
}

fn villager_digest64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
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
    fn villager_save_round_trip_restores_profession_home_and_social_state() {
        let mut entities = EntityManager::new(41);
        let id = entities
            .spawn(EntityKind::Villager, Vec3::new(4.0, 2.0, 4.0))
            .unwrap();
        let registry = base_game_village_registry();
        let mut manager = VillagerManager::new();
        let home = VillagerHome {
            home: Vec3::new(2.0, 2.0, 2.0),
            workstation: Vec3::new(8.0, 2.0, 8.0),
            gathering_point: Vec3::new(6.0, 2.0, 6.0),
        };
        manager
            .register(&entities, &registry, id, Profession::Farmer, home)
            .unwrap();
        manager
            .interact(&registry, id, InteractionKind::Gift, false)
            .unwrap();
        let bytes = manager.encode_save().unwrap();
        let restored = VillagerManager::decode_save(&bytes, &entities, &registry).unwrap();
        assert_eq!(
            restored.interaction_state(id),
            Some((VillagerActivity::Idle, 5, 1, false))
        );
        let mut restored = restored;
        assert_eq!(
            restored.tick(&mut entities, 2_000, Vec3::default()).working,
            1
        );
    }

    #[test]
    fn villager_save_v2_remains_readable_after_v3_region_ledger_upgrade() {
        let registry = base_game_village_registry();
        let mut entities = EntityManager::new(0x5151);
        let id = entities
            .spawn(EntityKind::Villager, Vec3::new(1.0, 1.0, 1.0))
            .unwrap();
        let mut manager = VillagerManager::new();
        manager
            .register(
                &entities,
                &registry,
                id,
                Profession::Farmer,
                VillagerHome {
                    home: Vec3::new(1.0, 1.0, 1.0),
                    workstation: Vec3::new(2.0, 1.0, 2.0),
                    gathering_point: Vec3::new(3.0, 1.0, 3.0),
                },
            )
            .unwrap();
        let current = manager.encode_save().unwrap();
        let mut previous = current[..current.len() - 10].to_vec();
        previous[4..6].copy_from_slice(&VILLAGER_SAVE_VERSION_V2.to_le_bytes());
        let checksum = villager_digest64(&previous);
        previous.extend_from_slice(&checksum.to_le_bytes());
        let restored = VillagerManager::decode_save(&previous, &entities, &registry).unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(restored.generated_region_count(), 0);
    }

    #[test]
    fn village_population_spawns_registered_villagers_with_planned_appearances() {
        let registry = base_game_village_registry();
        let plan = crate::structure_placement::plan_village_region(
            &registry,
            0xBADC_0FFE,
            1,
            2,
            rustoria_content_registry::villages::VillageBiome::Plains,
            crate::structure_placement::StructureTerrainSite {
                ground_y: 70,
                suitable: true,
            },
        )
        .unwrap();
        let mut entities = EntityManager::new(47);
        let mut manager = VillagerManager::new();
        let ids = manager
            .spawn_village_population(&mut entities, &registry, &plan.villagers)
            .unwrap();
        assert_eq!(ids.len(), plan.villagers.len());
        assert_eq!(manager.presentation_snapshots(&entities).len(), ids.len());
        for (id, spawn) in ids.iter().zip(&plan.villagers) {
            assert_eq!(manager.appearance(*id), spawn.appearance);
            let entity = entities
                .snapshots()
                .find(|snapshot| snapshot.id == *id)
                .unwrap();
            assert_eq!(entity.kind, EntityKind::Villager);
            assert_eq!(entity.position.x, spawn.home[0]);
            assert_eq!(entity.position.z, spawn.home[2]);
        }
    }

    #[test]
    fn generated_village_regions_round_trip_and_prevent_duplicate_population() {
        let registry = base_game_village_registry();
        let plan = crate::structure_placement::plan_village_region(
            &registry,
            0xD00D_F00D,
            -4,
            7,
            rustoria_content_registry::villages::VillageBiome::Plains,
            crate::structure_placement::StructureTerrainSite {
                ground_y: 64,
                suitable: true,
            },
        )
        .unwrap();
        let mut entities = EntityManager::new(0xD00D_F00D);
        let mut manager = VillagerManager::new();
        assert_eq!(
            manager.spawn_village_region_population(
                &mut entities,
                &registry,
                plan.region_x,
                plan.region_z,
                &plan.villagers,
            ),
            Err(VillagerRuntimeError::VillageRegionIncomplete)
        );
        let positions = crate::structure_placement::village_plan_chunk_positions(&plan).unwrap();
        assert!(manager
            .mark_village_chunk_stamped(plan.region_x, plan.region_z, positions[0])
            .unwrap());
        let partial = manager.encode_save().unwrap();
        manager = VillagerManager::decode_save(&partial, &entities, &registry).unwrap();
        assert_eq!(manager.village_region_stamped_chunk_count(-4, 7), 1);
        for position in positions.into_iter().skip(1) {
            assert!(manager
                .mark_village_chunk_stamped(plan.region_x, plan.region_z, position)
                .unwrap());
        }
        assert_eq!(manager.village_region_stamped_chunk_count(-4, 7), 64);
        assert!(manager.village_region_stamp_complete(-4, 7));
        let ids = manager
            .spawn_village_region_population(
                &mut entities,
                &registry,
                plan.region_x,
                plan.region_z,
                &plan.villagers,
            )
            .unwrap();
        assert_eq!(ids.len(), plan.villagers.len());
        assert!(manager.has_generated_region(-4, 7));
        assert_eq!(
            manager.spawn_village_region_population(
                &mut entities,
                &registry,
                plan.region_x,
                plan.region_z,
                &plan.villagers,
            ),
            Err(VillagerRuntimeError::AlreadyRegistered)
        );

        let bytes = manager.encode_save().unwrap();
        let mut restored = VillagerManager::decode_save(&bytes, &entities, &registry).unwrap();
        assert_eq!(restored.generated_region_count(), 1);
        assert!(restored.has_generated_region(-4, 7));
        assert_eq!(
            restored.spawn_village_region_population(
                &mut entities,
                &registry,
                plan.region_x,
                plan.region_z,
                &plan.villagers,
            ),
            Err(VillagerRuntimeError::AlreadyRegistered)
        );
    }

    #[test]
    fn adult_feminine_villager_can_progress_to_marriage_and_persist_it() {
        let registry = base_game_village_registry();
        let appearance = registry
            .appearances()
            .iter()
            .find(|appearance| {
                appearance.gender == VillagerGender::Feminine
                    && appearance.age_group == VillagerAgeGroup::Adult
            })
            .unwrap()
            .clone();
        let mut entities = EntityManager::new(45);
        let id = entities
            .spawn(EntityKind::Villager, Vec3::new(4.0, 1.0, 4.0))
            .unwrap();
        let mut manager = VillagerManager::new();
        manager
            .register_with_appearance(
                &entities,
                &registry,
                id,
                Profession::Farmer,
                VillagerHome {
                    home: Vec3::new(2.0, 1.0, 2.0),
                    workstation: Vec3::new(8.0, 1.0, 8.0),
                    gathering_point: Vec3::new(6.0, 1.0, 6.0),
                },
                appearance.clone(),
            )
            .unwrap();
        for _ in 0..16 {
            manager
                .interact(&registry, id, InteractionKind::Gift, false)
                .unwrap();
            manager.tick(&mut entities, 2_000, Vec3::default());
            manager.tick(&mut entities, 2_001, Vec3::default());
        }
        assert_eq!(
            manager.propose_marriage(id),
            Ok(VillagerMarriageStatus::ProposalPending)
        );
        assert_eq!(
            manager.accept_marriage_proposal(id),
            Ok(VillagerMarriageStatus::MarriedToPlayer)
        );

        let bytes = manager.encode_save().unwrap();
        let restored = VillagerManager::decode_save(&bytes, &entities, &registry).unwrap();
        assert_eq!(restored.appearance(id), Some(appearance));
        assert_eq!(
            restored.marriage_status(id),
            Some(VillagerMarriageStatus::MarriedToPlayer)
        );
    }

    #[test]
    fn youth_villagers_cannot_flirt_or_enter_marriage_progression() {
        let registry = base_game_village_registry();
        let appearance = registry
            .appearances()
            .iter()
            .find(|appearance| {
                appearance.gender == VillagerGender::Feminine
                    && appearance.age_group == VillagerAgeGroup::Youth
            })
            .unwrap()
            .clone();
        let mut entities = EntityManager::new(46);
        let id = entities
            .spawn(EntityKind::Villager, Vec3::new(4.0, 1.0, 4.0))
            .unwrap();
        let mut manager = VillagerManager::new();
        manager
            .register_with_appearance(
                &entities,
                &registry,
                id,
                Profession::Farmer,
                VillagerHome {
                    home: Vec3::new(2.0, 1.0, 2.0),
                    workstation: Vec3::new(8.0, 1.0, 8.0),
                    gathering_point: Vec3::new(6.0, 1.0, 6.0),
                },
                appearance,
            )
            .unwrap();
        assert_eq!(
            manager.interact(&registry, id, InteractionKind::Flirt, false),
            Err(VillagerRuntimeError::Interaction(
                VillagerActionError::InteractionUnavailable
            ))
        );
        assert_eq!(
            manager.propose_marriage(id),
            Err(VillagerRuntimeError::MarriageNotEligible)
        );
    }

    #[test]
    fn villager_save_rejects_corruption_and_non_villager_references() {
        let registry = base_game_village_registry();
        let mut entities = EntityManager::new(42);
        let id = entities
            .spawn(EntityKind::Villager, Vec3::new(1.0, 1.0, 1.0))
            .unwrap();
        let mut manager = VillagerManager::new();
        manager
            .register(
                &entities,
                &registry,
                id,
                Profession::Farmer,
                VillagerHome {
                    home: Vec3::new(1.0, 1.0, 1.0),
                    workstation: Vec3::new(2.0, 1.0, 2.0),
                    gathering_point: Vec3::new(3.0, 1.0, 3.0),
                },
            )
            .unwrap();
        let mut bytes = manager.encode_save().unwrap();
        bytes[20] ^= 0x40;
        assert!(matches!(
            VillagerManager::decode_save(&bytes, &entities, &registry),
            Err(EntitySaveError::ChecksumMismatch)
        ));

        let payload = manager.encode_save().unwrap();
        let mut wrong_entities = EntityManager::new(43);
        wrong_entities
            .spawn(EntityKind::Cow, Vec3::new(1.0, 1.0, 1.0))
            .unwrap();
        assert!(matches!(
            VillagerManager::decode_save(&payload, &wrong_entities, &registry),
            Err(EntitySaveError::InvalidEntity)
        ));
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
    #[test]
    fn nearest_villager_selection_is_bounded_and_deterministic() {
        let registry = base_game_village_registry();
        let mut entities = EntityManager::new(0xA11CE);
        let farther = entities
            .spawn(EntityKind::Villager, Vec3::new(2.0, 0.0, 0.0))
            .unwrap();
        let nearer = entities
            .spawn(EntityKind::Villager, Vec3::new(1.0, 0.0, 0.0))
            .unwrap();
        let tied = entities
            .spawn(EntityKind::Villager, Vec3::new(-1.0, 0.0, 0.0))
            .unwrap();
        let home = VillagerHome {
            home: Vec3::new(0.0, 0.0, 0.0),
            workstation: Vec3::new(1.0, 0.0, 0.0),
            gathering_point: Vec3::new(0.0, 0.0, 1.0),
        };
        let mut manager = VillagerManager::new();
        manager
            .register(&entities, &registry, farther, Profession::Farmer, home)
            .unwrap();
        manager
            .register(&entities, &registry, nearer, Profession::Librarian, home)
            .unwrap();
        manager
            .register(&entities, &registry, tied, Profession::Farmer, home)
            .unwrap();

        assert_eq!(
            manager
                .nearest_villager(&entities, Vec3::default(), 1.5)
                .map(|snapshot| snapshot.entity),
            Some(nearer)
        );
        // The radius is inclusive and equal-distance targets resolve to the
        // lower stable entity ID, independent of insertion into the query.
        assert_eq!(
            manager
                .nearest_villager(&entities, Vec3::default(), 1.0)
                .map(|snapshot| snapshot.entity),
            Some(nearer.min(tied))
        );
        assert!(manager
            .nearest_villager(&entities, Vec3::default(), 0.5)
            .is_none());
        assert!(manager
            .nearest_villager(
                &entities,
                Vec3::new(f32::NAN, 0.0, 0.0),
                2.0
            )
            .is_none());
        assert!(manager
            .nearest_villager(&entities, Vec3::default(), -1.0)
            .is_none());
        assert!(manager
            .nearest_villager(&entities, Vec3::default(), f32::NAN)
            .is_none());
    }
}
