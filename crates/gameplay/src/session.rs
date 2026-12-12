//! Minimal authoritative single-player session for the first playable voxel loop.

#![forbid(unsafe_code)]

use crate::dropped_items::DroppedItemManager;
use crate::projectiles::{
    ProjectileId, ProjectileImpact, ProjectileManager, ProjectileSnapshot, ProjectileSpawnError,
    ProjectileTickReport,
};
use std::collections::VecDeque;

const MAX_PENDING_BOSS_EVENTS: usize = 32;
use crate::encounters::{BossEncounterError, BossEncounterEvent, BossEncounterManager};
use crate::entities::{
    EntityId, EntityKind, EntityManager, EntitySaveError, EntitySpawnError,
    NaturalSpawnBatchReport, NaturalSpawnCandidate, NaturalSpawnContext,
};
use crate::structure_placement::{
    stamp_structure_plan_chunk, stamp_village_plan_chunk, StructureChunkStampReport,
    StructureStampError, VillageChunkStampReport, VillagePlacementPlan, VillageStampError,
};
use crate::villagers::{VillagerHome, VillagerManager, VillagerRuntimeError, VillagerTickReport};
use crate::world_access::{GameplayWorldAccess, GameplayWorldEditError};
use crate::{
    inventory::{Inventory, InventoryError},
    raycast_blocks,
    save::{ContentPlayerSave, PlayerSave, PlayerSaveError},
    session_bundle::{
        decode_session_bundle_with_structures, encode_session_bundle_with_structures,
    },
    survival::SurvivalState,
    tick_player, BlockHit, PlayerInput, PlayerState, SimulationClock, Vec3,
    SIMULATION_STEP_SECONDS,
};
use rustoria_content_registry::stable_chunk::{
    build_stable_world_snapshot, decode_stable_chunk, encode_legacy_chunk_with_mapping,
    StableChunkError, StableWorldSnapshotBuildError,
};
use rustoria_content_registry::{
    items::{
        ContentInventory, CraftingStack, ItemRegistry, ItemRegistryError, Recipe,
        CRAFTING_GRID_SLOTS, CRAFTING_INVENTORY_SLOTS,
    },
    AdventureRegistry, BlockRegistry, ContentKey, EntityRegistry, InteractionKind, Profession,
    VillageRegistry, VillagerInteractionResult,
};
use rustoria_world::{
    load_committed_snapshot_bytes_with_player, Block, BlockEditError, BlockEditOutcome, Chunk,
    ChunkCodecError, ChunkPosition, Difficulty, GenerationWorldStorage, SnapshotBuildError,
    SnapshotLoadError, World, WorldMetadata, WorldSnapshot,
};

fn entity_drop_roll(entity_id: u64, item_key: &str, salt: u64) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ entity_id ^ salt.rotate_left(17);
    for byte in item_key.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash ^= hash >> 30;
    hash = hash.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash ^= hash >> 27;
    hash = hash.wrapping_mul(0x94d0_49bb_1331_11eb);
    hash ^ (hash >> 31)
}

fn spawn_entity_drops(
    entity_id: EntityId,
    defeated: crate::entities::EntitySnapshot,
    items: &ItemRegistry,
    dropped_items: &mut DroppedItemManager,
) -> Result<(), ItemRegistryError> {
    let entity_key = ContentKey::new(defeated.kind.content_key())
        .map_err(|_| ItemRegistryError::InvalidEntityDrop)?;
    for drop in items.drops_for_entity(&entity_key) {
        let roll = entity_drop_roll(entity_id.0, drop.item.as_str(), 0) % 1_000;
        if roll >= u64::from(drop.chance_permille) {
            continue;
        }
        let range = u64::from(drop.max_count - drop.min_count + 1);
        let count =
            drop.min_count + (entity_drop_roll(entity_id.0, drop.item.as_str(), 1) % range) as u16;
        let max_stack = items
            .item(&drop.item)
            .ok_or(ItemRegistryError::InvalidEntityDrop)?
            .max_stack;
        dropped_items
            .spawn_stack(
                drop.item.clone(),
                count,
                max_stack,
                [
                    defeated.position.x,
                    defeated.position.y + 0.35,
                    defeated.position.z,
                ],
                [0.0, 1.8, 0.0],
            )
            .map_err(|_| ItemRegistryError::InvalidEntityDrop)?;
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
pub enum CommittedSessionLoadError<E> {
    Snapshot(SnapshotLoadError<E>),
    MissingPlayerSnapshot,
    ChunkCodec(ChunkCodecError),
    StableChunk {
        position: rustoria_world::ChunkPosition,
        error: StableChunkError,
    },
    Player(PlayerSaveError),
    Entities(EntitySaveError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AtomicSaveBuildError {
    WorldUnavailable,
    World(SnapshotBuildError),
    StableChunk {
        position: rustoria_world::ChunkPosition,
        error: StableChunkError,
    },
    Player(PlayerSaveError),
    Entities(EntitySaveError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VillageChunkGenerationError {
    Stamp(VillageStampError),
    Progress(VillagerRuntimeError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StructureChunkGenerationError {
    Stamp(StructureStampError),
    Progress(crate::StructureLedgerError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InteractionError {
    NoTarget,
    NotEmpty,
    World(BlockEditError),
    Inventory(InventoryError),
    ContentInventory(ItemRegistryError),
    PlayerOverlap,
    PlayerDead,
    CannotHarvest,
    WorldNotEditable,
    Save(PlayerSaveError),
}

/// Failure reasons for the built-in villager delivery quest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VillagerQuestError {
    InventoryUnavailable,
    InvalidItemKey,
    InsufficientItems,
    RewardCapacity,
    QuestState(VillagerRuntimeError),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectileFireRequest {
    pub ammunition: ContentKey,
    pub projectile: ContentKey,
    pub position: Vec3,
    pub velocity: Vec3,
    pub owner: Option<EntityId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectileFireError {
    InventoryUnavailable,
    SelectedItemMismatch,
    ProjectileMismatch,
    Inventory(ItemRegistryError),
    Spawn(ProjectileSpawnError),
}

pub struct GameSession {
    // Legacy isolated-session world. Native gameplay sessions use None and
    // receive the TerrainRuntime world explicitly on every frame.
    world: Option<World>,
    player: PlayerState,
    inventory: Inventory,
    content_inventory: Option<ContentInventory>,
    /// Temporary 3x3 crafting grid. It is intentionally session-local and
    /// cleared on reload; only completed outputs enter the persisted inventory.
    crafting_grid: [Option<CraftingStack>; CRAFTING_GRID_SLOTS],
    tick: u64,
    survival: SurvivalState,
    difficulty: Difficulty,
    entities: EntityManager,
    villagers: VillagerManager,
    structures: crate::StructureGenerationLedger,
    boss_encounters: BossEncounterManager,
    pending_boss_events: VecDeque<BossEncounterEvent>,
    dropped_items: DroppedItemManager,
    projectiles: ProjectileManager,
    simulation_clock: SimulationClock,
}

impl GameSession {
    /// Loads world chunks and the player payload from one pinned committed
    /// manifest. Legacy v1 generations without player data are rejected here
    /// and must pass through an explicit migration path.
    pub fn load_committed_stable<S: GenerationWorldStorage>(
        storage: &mut S,
        registry: &BlockRegistry,
    ) -> Result<(WorldMetadata, Self), CommittedSessionLoadError<S::Error>> {
        Self::load_committed_stable_with_legacy_mapping(storage, registry, &[])
    }

    /// Loads a committed snapshot and migrates legacy numeric external-content IDs only
    /// through caller-supplied mappings. Built-in IDs resolve through the stable
    /// built-in registry; unknown legacy IDs never inherit meaning from load order.
    pub fn load_committed_stable_with_legacy_mapping<S: GenerationWorldStorage>(
        storage: &mut S,
        registry: &BlockRegistry,
        legacy_mapping: &[(Block, rustoria_content_registry::ContentKey)],
    ) -> Result<(WorldMetadata, Self), CommittedSessionLoadError<S::Error>> {
        let (metadata, raw_chunks, player_bytes) =
            load_committed_snapshot_bytes_with_player(storage)
                .map_err(CommittedSessionLoadError::Snapshot)?;
        let player_bytes = player_bytes.ok_or(CommittedSessionLoadError::MissingPlayerSnapshot)?;
        let (
            player_bytes,
            entity_bytes,
            dropped_item_bytes,
            villager_bytes,
            projectile_bytes,
            structure_bytes,
        ) = decode_session_bundle_with_structures(&player_bytes)
            .map_err(CommittedSessionLoadError::Entities)?;
        let restored_dropped_items = dropped_item_bytes
            .as_deref()
            .map(DroppedItemManager::decode_save)
            .transpose()
            .map_err(|_| CommittedSessionLoadError::Entities(EntitySaveError::InvalidEntity))?;
        let mut projectile_registry = EntityRegistry::new();
        rustoria_content_registry::entities::register_base_game_entities(&mut projectile_registry)
            .map_err(|_| CommittedSessionLoadError::Entities(EntitySaveError::InvalidEntity))?;
        let restored_entities = entity_bytes
            .as_deref()
            .map(EntityManager::decode_save)
            .transpose()
            .map_err(CommittedSessionLoadError::Entities)?;
        let mut entities = restored_entities.unwrap_or_else(|| EntityManager::new(metadata.seed));
        entities.apply_registry_definitions(&projectile_registry);
        let projectiles = projectile_bytes
            .as_deref()
            .map(|bytes| ProjectileManager::decode_save(bytes, &projectile_registry))
            .transpose()
            .map_err(|_| CommittedSessionLoadError::Entities(EntitySaveError::InvalidEntity))?
            .unwrap_or_default();
        let structures = structure_bytes
            .as_deref()
            .map(crate::StructureGenerationLedger::decode_save)
            .transpose()
            .map_err(|error| {
                let save_error = match error {
                    crate::StructureLedgerError::ChecksumMismatch => {
                        EntitySaveError::ChecksumMismatch
                    }
                    crate::StructureLedgerError::UnsupportedVersion => {
                        EntitySaveError::UnsupportedVersion
                    }
                    _ => EntitySaveError::InvalidEntity,
                };
                CommittedSessionLoadError::Entities(save_error)
            })?
            .unwrap_or_default();
        let restored_villagers = villager_bytes
            .as_deref()
            .map(|bytes| {
                VillagerManager::decode_save(
                    bytes,
                    &entities,
                    &rustoria_content_registry::villages::base_game_village_registry(),
                )
            })
            .transpose()
            .map_err(CommittedSessionLoadError::Entities)?;
        let player_version = player_bytes
            .get(4..6)
            .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]));
        let stable_player = if player_version == Some(3) {
            player_bytes
        } else {
            PlayerSave::migrate_v2_to_stable(&player_bytes, legacy_mapping, registry)
                .map_err(CommittedSessionLoadError::Player)?
        };
        let saved = PlayerSave::decode_stable(&stable_player, registry)
            .map_err(CommittedSessionLoadError::Player)?;

        let mut world = World::new();
        for (position, bytes) in raw_chunks {
            let chunk = if bytes.starts_with(b"RSCK") {
                decode_stable_chunk(&bytes, registry)
                    .map_err(|error| CommittedSessionLoadError::StableChunk { position, error })?
            } else {
                let legacy =
                    Chunk::from_bytes(&bytes).map_err(CommittedSessionLoadError::ChunkCodec)?;
                let stable_bytes =
                    encode_legacy_chunk_with_mapping(&legacy, registry, legacy_mapping).map_err(
                        |error| CommittedSessionLoadError::StableChunk { position, error },
                    )?;
                decode_stable_chunk(&stable_bytes, registry)
                    .map_err(|error| CommittedSessionLoadError::StableChunk { position, error })?
            };
            world.insert_chunk(chunk);
        }

        let session = Self {
            world: Some(world),
            player: saved.player,
            inventory: saved.inventory,
            content_inventory: None,
            crafting_grid: std::array::from_fn(|_| None),
            tick: saved.tick,
            survival: saved.survival,
            difficulty: metadata.rules().difficulty(),
            entities,
            villagers: restored_villagers.unwrap_or_default(),
            structures,
            boss_encounters: BossEncounterManager::new(),
            pending_boss_events: VecDeque::new(),
            dropped_items: restored_dropped_items.unwrap_or_default(),
            projectiles,
            simulation_clock: SimulationClock::new(),
        };
        Ok((metadata, session))
    }

    /// Loads a committed world generation and decodes player inventory as
    /// content-key RPLY v4, migrating v2/v3 only through explicit registry mappings.
    pub fn load_committed_content_with_legacy_mapping<S: GenerationWorldStorage>(
        storage: &mut S,
        blocks: &BlockRegistry,
        items: &ItemRegistry,
        legacy_mapping: &[(Block, ContentKey)],
    ) -> Result<(WorldMetadata, Self), CommittedSessionLoadError<S::Error>> {
        let (metadata, raw_chunks, player_bytes) =
            load_committed_snapshot_bytes_with_player(storage)
                .map_err(CommittedSessionLoadError::Snapshot)?;
        let player_bytes = player_bytes.ok_or(CommittedSessionLoadError::MissingPlayerSnapshot)?;
        let (
            player_bytes,
            entity_bytes,
            dropped_item_bytes,
            villager_bytes,
            projectile_bytes,
            structure_bytes,
        ) = decode_session_bundle_with_structures(&player_bytes)
            .map_err(CommittedSessionLoadError::Entities)?;
        let restored_dropped_items = dropped_item_bytes
            .as_deref()
            .map(DroppedItemManager::decode_save)
            .transpose()
            .map_err(|_| CommittedSessionLoadError::Entities(EntitySaveError::InvalidEntity))?;
        let restored_entities = entity_bytes
            .as_deref()
            .map(EntityManager::decode_save)
            .transpose()
            .map_err(CommittedSessionLoadError::Entities)?;
        let entities = restored_entities.unwrap_or_else(|| EntityManager::new(metadata.seed));
        let mut projectile_registry = rustoria_content_registry::EntityRegistry::new();
        rustoria_content_registry::entities::register_base_game_entities(&mut projectile_registry)
            .map_err(|_| CommittedSessionLoadError::Entities(EntitySaveError::InvalidEntity))?;
        let projectiles = projectile_bytes
            .as_deref()
            .map(|bytes| ProjectileManager::decode_save(bytes, &projectile_registry))
            .transpose()
            .map_err(|_| CommittedSessionLoadError::Entities(EntitySaveError::InvalidEntity))?
            .unwrap_or_default();
        let structures = structure_bytes
            .as_deref()
            .map(crate::StructureGenerationLedger::decode_save)
            .transpose()
            .map_err(|error| {
                let save_error = match error {
                    crate::StructureLedgerError::ChecksumMismatch => {
                        EntitySaveError::ChecksumMismatch
                    }
                    crate::StructureLedgerError::UnsupportedVersion => {
                        EntitySaveError::UnsupportedVersion
                    }
                    _ => EntitySaveError::InvalidEntity,
                };
                CommittedSessionLoadError::Entities(save_error)
            })?
            .unwrap_or_default();
        let restored_villagers = villager_bytes
            .as_deref()
            .map(|bytes| {
                VillagerManager::decode_save(
                    bytes,
                    &entities,
                    &rustoria_content_registry::villages::base_game_village_registry(),
                )
            })
            .transpose()
            .map_err(CommittedSessionLoadError::Entities)?;
        let saved = crate::content_save_migration::decode_content_player_save(
            &player_bytes,
            blocks,
            items,
            legacy_mapping,
        )
        .map_err(CommittedSessionLoadError::Player)?;

        let mut world = World::new();
        for (position, bytes) in raw_chunks {
            let chunk = if bytes.starts_with(b"RSCK") {
                decode_stable_chunk(&bytes, blocks)
                    .map_err(|error| CommittedSessionLoadError::StableChunk { position, error })?
            } else {
                let legacy =
                    Chunk::from_bytes(&bytes).map_err(CommittedSessionLoadError::ChunkCodec)?;
                let stable_bytes =
                    encode_legacy_chunk_with_mapping(&legacy, blocks, legacy_mapping).map_err(
                        |error| CommittedSessionLoadError::StableChunk { position, error },
                    )?;
                decode_stable_chunk(&stable_bytes, blocks)
                    .map_err(|error| CommittedSessionLoadError::StableChunk { position, error })?
            };
            world.insert_chunk(chunk);
        }

        let session = Self {
            world: Some(world),
            player: saved.player,
            inventory: Inventory::new(),
            content_inventory: Some(saved.inventory),
            crafting_grid: std::array::from_fn(|_| None),
            tick: saved.tick,
            survival: saved.survival,
            difficulty: metadata.rules().difficulty(),
            entities,
            villagers: restored_villagers.unwrap_or_default(),
            structures,
            boss_encounters: BossEncounterManager::new(),
            pending_boss_events: VecDeque::new(),
            dropped_items: restored_dropped_items.unwrap_or_default(),
            projectiles,
            simulation_clock: SimulationClock::new(),
        };
        Ok((metadata, session))
    }

    /// Creates a compatibility session with its own isolated test/legacy world.
    pub fn new(world: World, spawn: Vec3) -> Self {
        Self::new_with_optional_world(Some(world), spawn)
    }

    /// Creates a production gameplay session with no embedded world copy.
    /// Every world-dependent operation must receive the engine-owned world.
    pub fn new_without_world(spawn: Vec3) -> Self {
        Self::new_with_optional_world(None, spawn)
    }

    fn new_with_optional_world(world: Option<World>, spawn: Vec3) -> Self {
        Self {
            world,
            player: PlayerState::spawn(spawn),
            inventory: Inventory::new(),
            content_inventory: None,
            crafting_grid: std::array::from_fn(|_| None),
            tick: 0,
            survival: SurvivalState::new(),
            difficulty: Difficulty::Normal,
            entities: EntityManager::new(0),
            villagers: VillagerManager::new(),
            structures: crate::StructureGenerationLedger::new(),
            boss_encounters: BossEncounterManager::new(),
            pending_boss_events: VecDeque::new(),
            dropped_items: DroppedItemManager::new(),
            projectiles: ProjectileManager::new(),
            simulation_clock: SimulationClock::new(),
        }
    }

    /// Legacy accessor for isolated sessions. Production sessions should use
    /// the explicit world argument accepted by the *_in_world methods.
    pub fn world(&self) -> &World {
        self.world
            .as_ref()
            .expect("this gameplay session has no embedded world")
    }

    pub fn world_mut(&mut self) -> &mut World {
        self.world
            .as_mut()
            .expect("this gameplay session has no embedded world")
    }

    pub const fn has_embedded_world(&self) -> bool {
        self.world.is_some()
    }

    /// Transfers the compatibility world's ownership to the engine runtime.
    /// The session becomes worldless and must use explicit world access methods.
    pub fn take_embedded_world(&mut self) -> Option<World> {
        self.world.take()
    }
    pub fn player(&self) -> PlayerState {
        self.player
    }

    /// Read-only built-in creature simulation state for renderer/UI snapshots.
    pub fn entities(&self) -> &EntityManager {
        &self.entities
    }

    /// Mutable entity access is intended for authoritative spawn/despawn systems.
    pub fn entities_mut(&mut self) -> &mut EntityManager {
        &mut self.entities
    }

    /// Registers a spawned villager with its profession and daily routine destinations.
    pub fn register_villager(
        &mut self,
        registry: &VillageRegistry,
        id: EntityId,
        profession: Profession,
        home: VillagerHome,
    ) -> Result<(), VillagerRuntimeError> {
        self.villagers
            .register(&self.entities, registry, id, profession, home)
    }

    /// Returns the next deterministic, bounded batch of chunk stamps still pending.
    pub fn pending_village_chunk_stamps(
        &self,
        plan: &VillagePlacementPlan,
        budget: usize,
    ) -> Result<Vec<ChunkPosition>, VillagerRuntimeError> {
        if budget == 0 {
            return Ok(Vec::new());
        }
        let positions = crate::structure_placement::village_plan_chunk_positions(plan)
            .ok_or(VillagerRuntimeError::InvalidPosition)?;
        Ok(positions
            .into_iter()
            .filter(|position| {
                !self
                    .villagers
                    .village_chunk_is_stamped(plan.region_x, plan.region_z, *position)
            })
            .take(budget.min(crate::structure_placement::MAX_VILLAGE_PLAN_CHUNKS))
            .collect())
    }

    pub fn pending_structure_chunk_stamps(
        &self,
        plan: &crate::structure_placement::StructurePlacement,
        budget: usize,
    ) -> Result<Vec<rustoria_world::ChunkPosition>, crate::StructureLedgerError> {
        self.structures.pending_chunks(plan, budget)
    }

    pub fn structure_region_stamp_complete(
        &self,
        plan: &crate::structure_placement::StructurePlacement,
    ) -> Result<bool, crate::StructureLedgerError> {
        self.structures.region_complete(plan)
    }

    pub fn stamp_structure_chunk_in_world<W: GameplayWorldAccess>(
        &mut self,
        world: &mut W,
        plan: &crate::structure_placement::StructurePlacement,
        position: rustoria_world::ChunkPosition,
    ) -> Result<StructureChunkStampReport, StructureChunkGenerationError> {
        let mut next_ledger = self.structures.clone();
        next_ledger
            .reserve_region(plan)
            .map_err(StructureChunkGenerationError::Progress)?;
        let report = stamp_structure_plan_chunk(world, plan, position)
            .map_err(StructureChunkGenerationError::Stamp)?;
        next_ledger
            .mark_chunk_stamped(plan, position)
            .map_err(StructureChunkGenerationError::Progress)?;
        self.structures = next_ledger;
        Ok(report)
    }

    pub fn reject_structure_region(
        &mut self,
        plan: &crate::structure_placement::StructurePlacement,
    ) -> Result<(), crate::StructureLedgerError> {
        self.structures.reject_region(plan)
    }

    pub fn village_region_stamp_complete(&self, region_x: i64, region_z: i64) -> bool {
        self.villagers
            .village_region_stamp_complete(region_x, region_z)
    }

    pub fn village_region_stamped_chunk_count(&self, region_x: i64, region_z: i64) -> u32 {
        self.villagers
            .village_region_stamped_chunk_count(region_x, region_z)
    }

    pub fn village_region_population_spawned(&self, region_x: i64, region_z: i64) -> bool {
        self.villagers.has_generated_region(region_x, region_z)
    }

    /// Stamps one resident chunk and records its completion only after the
    /// transactional world edit succeeds. Repeated calls are safe.
    pub fn stamp_village_chunk_in_world<W: GameplayWorldAccess>(
        &mut self,
        world: &mut W,
        plan: &VillagePlacementPlan,
        position: ChunkPosition,
    ) -> Result<VillageChunkStampReport, VillageChunkGenerationError> {
        self.villagers
            .reserve_village_region(plan.region_x, plan.region_z)
            .map_err(VillageChunkGenerationError::Progress)?;
        let report = stamp_village_plan_chunk(world, plan, position)
            .map_err(VillageChunkGenerationError::Stamp)?;
        self.villagers
            .mark_village_chunk_stamped(plan.region_x, plan.region_z, position)
            .map_err(VillageChunkGenerationError::Progress)?;
        Ok(report)
    }

    pub fn spawn_village_population(
        &mut self,
        registry: &VillageRegistry,
        plan: &crate::structure_placement::VillagePlacementPlan,
    ) -> Result<Vec<EntityId>, VillagerRuntimeError> {
        self.villagers.spawn_village_region_population(
            &mut self.entities,
            registry,
            plan.region_x,
            plan.region_z,
            &plan.villagers,
        )
    }

    pub fn register_villager_with_appearance(
        &mut self,
        registry: &VillageRegistry,
        id: EntityId,
        profession: Profession,
        home: VillagerHome,
        appearance: rustoria_content_registry::villages::VillagerAppearance,
    ) -> Result<(), VillagerRuntimeError> {
        self.villagers.register_with_appearance(
            &self.entities,
            registry,
            id,
            profession,
            home,
            appearance,
        )
    }

    pub fn interact_villager(
        &mut self,
        registry: &VillageRegistry,
        id: EntityId,
        action: InteractionKind,
        trade_available: bool,
    ) -> Result<VillagerInteractionResult, VillagerRuntimeError> {
        self.villagers
            .interact(registry, id, action, trade_available)
    }

    pub fn offer_villager_quest(&mut self, id: EntityId) -> Result<(), VillagerRuntimeError> {
        self.villagers.offer_quest(id)
    }

    /// Completes the built-in delivery quest as one inventory + villager-state transaction.
    /// The player must deliver three logs; the villager grants two bread.
    pub fn complete_villager_quest(
        &mut self,
        id: EntityId,
        items: &ItemRegistry,
    ) -> Result<(), VillagerQuestError> {
        let log =
            ContentKey::new("rustoria:log").map_err(|_| VillagerQuestError::InvalidItemKey)?;
        let bread =
            ContentKey::new("rustoria:bread").map_err(|_| VillagerQuestError::InvalidItemKey)?;
        let mut next_inventory = self
            .content_inventory
            .clone()
            .ok_or(VillagerQuestError::InventoryUnavailable)?;
        if next_inventory.item_count(&log) < 3 {
            return Err(VillagerQuestError::InsufficientItems);
        }
        next_inventory
            .consume_item(&log, 3)
            .map_err(|_| VillagerQuestError::InsufficientItems)?;
        next_inventory
            .insert_registered(bread, 2, items)
            .map_err(|_| VillagerQuestError::RewardCapacity)?;

        self.villagers
            .complete_quest(id)
            .map_err(VillagerQuestError::QuestState)?;
        self.content_inventory = Some(next_inventory);
        Ok(())
    }

    /// Returns the bounded interaction progression state for one registered villager.
    pub fn villager_interaction_state(
        &self,
        id: EntityId,
    ) -> Option<(
        rustoria_content_registry::villages::VillagerActivity,
        u8,
        u16,
        bool,
    )> {
        self.villagers.interaction_state(id)
    }

    pub fn villager_presentation_snapshots(
        &self,
    ) -> Vec<crate::villagers::VillagerPresentationSnapshot> {
        self.villagers.presentation_snapshots(&self.entities)
    }

    /// Resolves the closest registered villager from an authoritative world-space origin.
    pub fn nearest_villager(
        &self,
        origin: Vec3,
        max_distance: f32,
    ) -> Option<crate::villagers::VillagerPresentationSnapshot> {
        self.villagers
            .nearest_villager(&self.entities, origin, max_distance)
    }

    pub fn villager_appearance(
        &self,
        id: EntityId,
    ) -> Option<rustoria_content_registry::villages::VillagerAppearance> {
        self.villagers.appearance(id)
    }

    pub fn villager_marriage_status(
        &self,
        id: EntityId,
    ) -> Option<crate::villagers::VillagerMarriageStatus> {
        self.villagers.marriage_status(id)
    }

    pub fn propose_villager_marriage(
        &mut self,
        id: EntityId,
    ) -> Result<crate::villagers::VillagerMarriageStatus, VillagerRuntimeError> {
        self.villagers.propose_marriage(id)
    }

    pub fn accept_villager_marriage(
        &mut self,
        id: EntityId,
    ) -> Result<crate::villagers::VillagerMarriageStatus, VillagerRuntimeError> {
        self.villagers.accept_marriage_proposal(id)
    }

    pub fn cancel_villager_marriage(
        &mut self,
        id: EntityId,
    ) -> Result<crate::villagers::VillagerMarriageStatus, VillagerRuntimeError> {
        self.villagers.cancel_marriage_proposal(id)
    }

    pub fn divorce_villager_from_player(
        &mut self,
        id: EntityId,
    ) -> Result<crate::villagers::VillagerMarriageStatus, VillagerRuntimeError> {
        self.villagers.divorce_from_player(id)
    }

    pub fn tick_villagers(&mut self) -> VillagerTickReport {
        self.villagers
            .tick(&mut self.entities, self.tick as u32, self.player.position)
    }

    /// Starts a registry-validated boss encounter owned by this world session.
    /// The boss must already exist as the encounter's registered entity kind.
    pub fn start_boss_encounter(
        &mut self,
        registry: &AdventureRegistry,
        encounter: &ContentKey,
        boss: EntityId,
    ) -> Result<u8, BossEncounterError> {
        self.boss_encounters
            .start(registry, encounter, boss, &self.entities)
    }

    /// Advances active encounter phase tracking against authoritative entity health.
    /// Call once per simulation tick; returned events are for abilities/rewards to consume.
    pub fn tick_boss_encounters(&mut self) -> Vec<BossEncounterEvent> {
        self.boss_encounters.tick(&self.entities)
    }

    pub fn cancel_boss_encounter(&mut self, boss: EntityId) -> bool {
        self.boss_encounters.cancel(boss)
    }

    pub fn active_boss_encounters(&self) -> usize {
        self.boss_encounters.active_count()
    }

    /// Returns queued encounter phase/defeat events and clears the queue.
    /// The queue is bounded; oldest events are discarded if the consumer falls behind.
    pub fn drain_boss_encounter_events(&mut self) -> Vec<BossEncounterEvent> {
        self.pending_boss_events.drain(..).collect()
    }

    fn collect_boss_encounter_events(&mut self) {
        for event in self.boss_encounters.tick(&self.entities) {
            if self.pending_boss_events.len() == MAX_PENDING_BOSS_EVENTS {
                self.pending_boss_events.pop_front();
            }
            self.pending_boss_events.push_back(event);
        }
    }

    pub fn dropped_items(&self) -> &DroppedItemManager {
        &self.dropped_items
    }

    pub fn dropped_items_mut(&mut self) -> &mut DroppedItemManager {
        &mut self.dropped_items
    }

    /// Collects nearby registered world stacks into the stable-key inventory.
    /// Each stack is all-or-nothing; inventory-full stacks remain in the world.
    pub fn collect_nearby_dropped_items(
        &mut self,
        items: &ItemRegistry,
        pickup_radius: f32,
    ) -> Result<u16, ItemRegistryError> {
        let Some(mut next_inventory) = self.content_inventory.clone() else {
            return Err(ItemRegistryError::EmptySlot);
        };
        if !pickup_radius.is_finite() || pickup_radius <= 0.0 {
            return Ok(0);
        }
        let radius_squared = pickup_radius.min(3.0).powi(2);
        let player = self.player.position;
        let candidates: Vec<_> = self
            .dropped_items
            .snapshots()
            .map(|stack| (stack.id, stack.item.clone(), stack.count, stack.position))
            .collect();
        let mut next_dropped_items = self.dropped_items.clone();
        let mut collected = 0_u16;
        for (id, item, count, position) in candidates {
            let distance_squared = (position[0] - player.x).powi(2)
                + (position[1] - player.y).powi(2)
                + (position[2] - player.z).powi(2);
            if distance_squared > radius_squared {
                continue;
            }
            match next_inventory.insert_registered(item, count, items) {
                Ok(()) => {
                    next_dropped_items.remove(id);
                    collected = collected.saturating_add(count);
                }
                Err(ItemRegistryError::InventoryFull) => {}
                Err(error) => return Err(error),
            }
        }
        if collected > 0 {
            self.content_inventory = Some(next_inventory);
            self.dropped_items = next_dropped_items;
        }
        Ok(collected)
    }

    /// Encodes the creature population as a versioned world-owned save payload.
    pub fn encode_entity_state(&self) -> Result<Vec<u8>, EntitySaveError> {
        self.entities.encode_save()
    }

    /// Replaces the live population only after the complete payload validates.
    /// Villager registrations are cleared until their matching payload is restored.
    pub fn restore_entity_state(&mut self, bytes: &[u8]) -> Result<(), EntitySaveError> {
        let mut registry = EntityRegistry::new();
        rustoria_content_registry::entities::register_base_game_entities(&mut registry)
            .map_err(|_| EntitySaveError::InvalidEntity)?;
        let mut entities = EntityManager::decode_save(bytes)?;
        entities.apply_registry_definitions(&registry);
        self.entities = entities;
        self.villagers = VillagerManager::new();
        Ok(())
    }

    /// Encodes the villager profession, home/work destinations, and social state.
    pub fn encode_villager_state(&self) -> Result<Vec<u8>, EntitySaveError> {
        self.villagers.encode_save()
    }

    /// Restores villager registrations only when every referenced entity is a live villager.
    pub fn restore_villager_state(
        &mut self,
        bytes: &[u8],
        registry: &VillageRegistry,
    ) -> Result<(), EntitySaveError> {
        let villagers = VillagerManager::decode_save(bytes, &self.entities, registry)?;
        self.villagers = villagers;
        Ok(())
    }

    pub fn spawn_entity(
        &mut self,
        kind: EntityKind,
        position: Vec3,
    ) -> Result<EntityId, EntitySpawnError> {
        self.entities.spawn(kind, position)
    }

    pub fn try_spawn_registered_natural_entity(
        &mut self,
        registry: &EntityRegistry,
        key: &ContentKey,
        position: Vec3,
        light_level: u8,
        chunk_loaded: bool,
    ) -> Result<Option<EntityId>, EntitySpawnError> {
        self.entities.try_spawn_natural_registered(
            registry,
            key,
            position,
            NaturalSpawnContext {
                player: self.player,
                difficulty: self.difficulty,
                light_level,
                chunk_loaded,
            },
        )
    }

    /// Runs one bounded registry-driven natural-spawn batch against this
    /// session's authoritative player and difficulty state.
    pub fn try_spawn_registered_natural_batch(
        &mut self,
        registry: &EntityRegistry,
        candidates: &[NaturalSpawnCandidate],
        attempt_budget: usize,
    ) -> Result<NaturalSpawnBatchReport, EntitySpawnError> {
        self.entities.try_spawn_natural_batch(
            registry,
            candidates,
            self.player,
            self.difficulty,
            attempt_budget,
        )
    }

    /// Engine integration path: refreshes light and loaded-chunk state from
    /// the authoritative streamed world before evaluating each bounded spawn
    /// candidate. Caller-supplied light hints are never trusted on this path.
    pub fn try_spawn_registered_natural_batch_in_world(
        &mut self,
        registry: &EntityRegistry,
        candidates: &mut [NaturalSpawnCandidate],
        world: &World,
        attempt_budget: usize,
    ) -> Result<NaturalSpawnBatchReport, EntitySpawnError> {
        for candidate in candidates.iter_mut().take(attempt_budget) {
            candidate.refresh_light_from_world(world);
        }
        self.try_spawn_registered_natural_batch(registry, candidates, attempt_budget)
    }

    pub fn try_spawn_natural_entity(
        &mut self,
        kind: EntityKind,
        position: Vec3,
        light_level: u8,
        chunk_loaded: bool,
    ) -> Result<Option<EntityId>, EntitySpawnError> {
        self.entities.try_spawn_natural(
            kind,
            position,
            self.player,
            self.difficulty,
            light_level,
            chunk_loaded,
        )
    }

    /// Attacks the nearest creature intersected by the player's look ray.
    /// Knockback and health mutation are both applied by the Rust entity owner.
    pub fn attack_target_entity(
        &mut self,
        max_distance: f32,
        damage: u8,
        horizontal_knockback: f32,
        vertical_knockback: f32,
    ) -> Option<(EntityId, u8)> {
        let id = self.entities.target_entity(self.player, max_distance)?;
        let target_snapshot = self.entities.snapshots().find(|entity| entity.id == id);
        if let Some(target) = target_snapshot {
            self.entities
                .anger_neutral_group_at(id, target.kind, target.position);
        }
        if horizontal_knockback > 0.0 {
            let _ = self.entities.knockback_entity(
                id,
                self.player.position,
                horizontal_knockback,
                vertical_knockback,
            );
        }
        self.entities
            .damage_entity(id, damage)
            .map(|remaining| (id, remaining))
    }

    /// Places deterministic creature drops into the bounded world-item manager.
    /// Creature removal and all generated stacks commit atomically.
    pub fn attack_target_entity_with_drops(
        &mut self,
        max_distance: f32,
        damage: u8,
        horizontal_knockback: f32,
        vertical_knockback: f32,
        items: &ItemRegistry,
    ) -> Result<Option<(EntityId, u8)>, ItemRegistryError> {
        let Some(id) = self.entities.target_entity(self.player, max_distance) else {
            return Ok(None);
        };
        let mut next_entities = self.entities.clone();
        let mut next_dropped_items = self.dropped_items.clone();
        let target_snapshot = next_entities.snapshots().find(|entity| entity.id == id);
        if let Some(target) = target_snapshot {
            next_entities.anger_neutral_group_at(id, target.kind, target.position);
        }
        if horizontal_knockback > 0.0 {
            let _ = next_entities.knockback_entity(
                id,
                self.player.position,
                horizontal_knockback,
                vertical_knockback,
            );
        }
        let Some((remaining, defeated)) = next_entities.damage_entity_with_snapshot(id, damage)
        else {
            return Ok(None);
        };
        if let Some(defeated) = defeated {
            spawn_entity_drops(id, defeated, items, &mut next_dropped_items)?;
        }
        self.entities = next_entities;
        self.dropped_items = next_dropped_items;
        Ok(Some((id, remaining)))
    }

    pub const fn difficulty(&self) -> Difficulty {
        self.difficulty
    }

    pub fn set_difficulty(&mut self, difficulty: Difficulty) {
        self.difficulty = difficulty;
    }
    pub fn player_mut(&mut self) -> &mut PlayerState {
        &mut self.player
    }
    pub fn inventory(&self) -> &Inventory {
        &self.inventory
    }
    pub fn inventory_mut(&mut self) -> &mut Inventory {
        &mut self.inventory
    }
    pub fn content_inventory(&self) -> Option<&ContentInventory> {
        self.content_inventory.as_ref()
    }
    pub fn content_inventory_mut(&mut self) -> Option<&mut ContentInventory> {
        self.content_inventory.as_mut()
    }
    /// Installs a prevalidated stable-key inventory during legacy migration.
    pub fn restore_content_inventory(&mut self, inventory: ContentInventory) {
        self.content_inventory = Some(inventory);
    }

    pub fn crafting_grid(&self) -> &[Option<CraftingStack>; CRAFTING_GRID_SLOTS] {
        &self.crafting_grid
    }

    /// Read-only recipe preview for the current 3x3 grid.
    pub fn matching_crafting_recipe<'a>(&self, items: &'a ItemRegistry) -> Option<&'a Recipe> {
        items.match_shapeless(&self.crafting_grid)
    }

    /// Returns every occupied crafting cell to the inventory as one transaction.
    /// If any stack cannot fit, neither the grid nor inventory is changed.
    pub fn return_all_crafting_to_inventory(
        &mut self,
        items: &ItemRegistry,
    ) -> Result<(), ItemRegistryError> {
        let mut inventory = self
            .content_inventory
            .clone()
            .ok_or(ItemRegistryError::EmptySlot)?;
        for stack in self.crafting_grid.iter().flatten() {
            inventory.insert_registered(stack.item.clone(), stack.count, items)?;
        }
        self.content_inventory = Some(inventory);
        self.crafting_grid = std::array::from_fn(|_| None);
        Ok(())
    }

    /// Swaps two live content-inventory cells without exposing mutable slot storage.
    pub fn swap_inventory_slots(
        &mut self,
        first: usize,
        second: usize,
    ) -> Result<(), ItemRegistryError> {
        self.content_inventory
            .as_mut()
            .ok_or(ItemRegistryError::EmptySlot)?
            .swap_slots(first, second)
    }

    /// Moves as much as possible between two registered inventory stacks.
    pub fn move_inventory_stack(
        &mut self,
        from: usize,
        to: usize,
        items: &ItemRegistry,
    ) -> Result<u16, ItemRegistryError> {
        self.content_inventory
            .as_mut()
            .ok_or(ItemRegistryError::EmptySlot)?
            .move_stack(from, to, items)
    }

    /// Splits an exact count into another inventory cell.
    pub fn split_inventory_stack(
        &mut self,
        from: usize,
        to: usize,
        amount: u16,
        items: &ItemRegistry,
    ) -> Result<(), ItemRegistryError> {
        self.content_inventory
            .as_mut()
            .ok_or(ItemRegistryError::EmptySlot)?
            .split_stack(from, to, amount, items)
    }

    /// Moves an exact amount from the player inventory into one crafting cell.
    /// Both sides are preflighted on clones, so a failed move changes nothing.
    pub fn move_inventory_to_crafting(
        &mut self,
        inventory_slot: usize,
        grid_slot: usize,
        amount: u16,
        items: &ItemRegistry,
    ) -> Result<(), ItemRegistryError> {
        if inventory_slot >= CRAFTING_INVENTORY_SLOTS || grid_slot >= CRAFTING_GRID_SLOTS {
            return Err(ItemRegistryError::InvalidSlot);
        }
        if amount == 0 {
            return Err(ItemRegistryError::InvalidStack);
        }
        let mut inventory = self
            .content_inventory
            .clone()
            .ok_or(ItemRegistryError::EmptySlot)?;
        let source = inventory
            .slot(inventory_slot)
            .ok_or(ItemRegistryError::EmptySlot)?
            .clone();
        // Crafting cells do not carry per-instance tool state; keep durable tools
        // in the inventory rather than silently resetting their wear on return.
        if items.tool(&source.item).is_some() {
            return Err(ItemRegistryError::InvalidTool);
        }
        let definition = items
            .item(&source.item)
            .ok_or(ItemRegistryError::UnknownItem)?;
        if amount > source.count {
            return Err(ItemRegistryError::InvalidStack);
        }
        let destination_count = match self.crafting_grid[grid_slot].as_ref() {
            Some(destination) if destination.item != source.item => {
                return Err(ItemRegistryError::InvalidStack);
            }
            Some(destination) => destination.count,
            None => 0,
        };
        if destination_count.saturating_add(amount) > definition.max_stack {
            return Err(ItemRegistryError::InvalidStack);
        }
        inventory.consume_slot(inventory_slot, amount)?;
        let mut grid = self.crafting_grid.clone();
        grid[grid_slot] = Some(CraftingStack {
            item: source.item,
            count: destination_count + amount,
        });
        self.content_inventory = Some(inventory);
        self.crafting_grid = grid;
        Ok(())
    }

    /// Returns one crafting cell to the inventory. Capacity is checked before
    /// either the grid or inventory is changed.
    pub fn return_crafting_to_inventory(
        &mut self,
        grid_slot: usize,
        items: &ItemRegistry,
    ) -> Result<(), ItemRegistryError> {
        if grid_slot >= CRAFTING_GRID_SLOTS {
            return Err(ItemRegistryError::InvalidSlot);
        }
        let stack = self.crafting_grid[grid_slot]
            .as_ref()
            .ok_or(ItemRegistryError::EmptySlot)?
            .clone();
        let mut inventory = self
            .content_inventory
            .clone()
            .ok_or(ItemRegistryError::EmptySlot)?;
        inventory.insert_registered(stack.item, stack.count, items)?;
        let mut grid = self.crafting_grid.clone();
        grid[grid_slot] = None;
        self.content_inventory = Some(inventory);
        self.crafting_grid = grid;
        Ok(())
    }

    /// Moves one crafting cell into a specific inventory cell as one transaction.
    /// The target must be empty or hold the same item with sufficient capacity.
    pub fn move_crafting_to_inventory(
        &mut self,
        grid_slot: usize,
        inventory_slot: usize,
        items: &ItemRegistry,
    ) -> Result<(), ItemRegistryError> {
        if grid_slot >= CRAFTING_GRID_SLOTS || inventory_slot >= CRAFTING_INVENTORY_SLOTS {
            return Err(ItemRegistryError::InvalidSlot);
        }
        let stack = self.crafting_grid[grid_slot]
            .as_ref()
            .ok_or(ItemRegistryError::EmptySlot)?
            .clone();
        let mut inventory = self
            .content_inventory
            .clone()
            .ok_or(ItemRegistryError::EmptySlot)?;
        inventory.insert_registered_at(inventory_slot, stack.item, stack.count, items)?;
        let mut grid = self.crafting_grid.clone();
        grid[grid_slot] = None;
        self.content_inventory = Some(inventory);
        self.crafting_grid = grid;
        Ok(())
    }

    /// Crafts one exact shapeless recipe. Recipe consumption and output insertion
    /// are committed together; failed output capacity leaves all state unchanged.
    pub fn craft_one(&mut self, items: &ItemRegistry) -> Result<Recipe, ItemRegistryError> {
        let mut inventory = self
            .content_inventory
            .clone()
            .ok_or(ItemRegistryError::EmptySlot)?;
        let mut grid = self.crafting_grid.clone();
        let recipe = items.craft_shapeless(&mut grid, &mut inventory)?;
        self.content_inventory = Some(inventory);
        self.crafting_grid = grid;
        Ok(recipe)
    }

    /// Converts the compatibility block inventory once and then keeps the
    /// content-key inventory authoritative for native gameplay.
    pub fn activate_content_inventory(
        &mut self,
        blocks: &BlockRegistry,
        items: &ItemRegistry,
    ) -> Result<(), PlayerSaveError> {
        if self.content_inventory.is_none() {
            let legacy = PlayerSave::new(self.player, self.inventory.clone(), self.tick)
                .with_survival(self.survival);
            let migrated = ContentPlayerSave::from_legacy(legacy, blocks, items)?;
            self.content_inventory = Some(migrated.inventory);
        }
        Ok(())
    }

    pub fn selected_hotbar(&self) -> usize {
        self.content_inventory.as_ref().map_or_else(
            || self.inventory.selected_hotbar(),
            ContentInventory::selected_hotbar,
        )
    }

    pub fn select_content_hotbar(&mut self, slot: usize) -> bool {
        self.content_inventory
            .as_mut()
            .is_some_and(|inventory| inventory.select_hotbar(slot))
    }

    /// Encodes the authoritative content inventory as RPLY v5, including per-tool durability.
    pub fn save_content_player_state(
        &self,
        blocks: &BlockRegistry,
        items: &ItemRegistry,
    ) -> Result<Vec<u8>, PlayerSaveError> {
        let inventory = match self.content_inventory.as_ref() {
            Some(inventory) => inventory.clone(),
            None => {
                let legacy = PlayerSave::new(self.player, self.inventory.clone(), self.tick)
                    .with_survival(self.survival);
                ContentPlayerSave::from_legacy(legacy, blocks, items)?.inventory
            }
        };
        ContentPlayerSave::new(self.player, inventory, self.tick, self.survival).encode()
    }

    /// Restores RPLY v5 (or compatible v4) atomically after validating stable item keys and tool durability.
    pub fn load_content_player_state(
        &mut self,
        bytes: &[u8],
        items: &ItemRegistry,
    ) -> Result<(), InteractionError> {
        let saved = ContentPlayerSave::decode(bytes, items).map_err(InteractionError::Save)?;
        self.player = saved.player;
        self.content_inventory = Some(saved.inventory);
        self.tick = saved.tick;
        self.survival = saved.survival;
        self.simulation_clock = SimulationClock::new();
        Ok(())
    }
    pub fn advance_projectiles(
        &mut self,
        world: &World,
        delta_seconds: f32,
    ) -> (ProjectileTickReport, Vec<ProjectileImpact>) {
        let player = self.player;
        let result =
            self.projectiles
                .tick_with_player(world, &mut self.entities, player, delta_seconds);
        if result.0.player_damage > 0 {
            self.survival
                .apply_damage(result.0.player_damage.min(u16::from(u8::MAX)) as u8);
        }
        result
    }

    fn tick_projectiles_with_drops_inner(
        &mut self,
        world: &World,
        delta_seconds: f32,
        items: &ItemRegistry,
    ) -> (ProjectileTickReport, Vec<ProjectileImpact>) {
        // Stage all three owners together. A lethal hit is not consumed unless
        // every registered drop fits; on capacity exhaustion the original
        // projectile/entity state remains intact and the hit is retried next tick.
        let mut next_projectiles = self.projectiles.clone();
        let mut next_entities = self.entities.clone();
        let mut next_dropped_items = self.dropped_items.clone();
        let result = next_projectiles.tick_with_player(
            world,
            &mut next_entities,
            self.player,
            delta_seconds,
        );
        for impact in &result.1 {
            if let ProjectileImpact::Entity {
                target,
                defeated: Some(defeated),
                ..
            } = impact
            {
                if spawn_entity_drops(
                    *target,
                    *defeated,
                    items,
                    &mut next_dropped_items,
                )
                .is_err()
                {
                    // Do not publish a partial drop batch or commit the lethal hit.
                    return (ProjectileTickReport::default(), Vec::new());
                }
            }
        }
        self.projectiles = next_projectiles;
        self.entities = next_entities;
        self.dropped_items = next_dropped_items;
        result
    }

    /// Advances projectiles and publishes deterministic creature drops for lethal hits.
    pub fn advance_projectiles_with_drops(
        &mut self,
        world: &World,
        delta_seconds: f32,
        items: &ItemRegistry,
    ) -> (ProjectileTickReport, Vec<ProjectileImpact>) {
        let result = self.tick_projectiles_with_drops_inner(world, delta_seconds, items);
        if result.0.player_damage > 0 {
            self.survival
                .apply_damage(result.0.player_damage.min(u16::from(u8::MAX)) as u8);
        }
        result
    }

    /// Advances registry-driven hostile ranged attacks and spawns their shots
    /// into the authoritative projectile manager used by player weapons.
    pub fn advance_ranged_attacks(
        &mut self,
        registry: &rustoria_content_registry::EntityRegistry,
        delta_seconds: f32,
    ) -> usize {
        let requests = self
            .entities
            .ranged_attack_requests(registry, self.player, delta_seconds);
        let mut spawned = 0;
        for request in requests {
            if self
                .projectiles
                .spawn(
                    registry,
                    &request.projectile,
                    request.position,
                    request.velocity,
                    Some(request.owner),
                )
                .is_ok()
            {
                spawned += 1;
            }
        }
        spawned
    }

    /// Spawns a registered built-in projectile from the authoritative session.
    pub fn spawn_projectile(
        &mut self,
        registry: &rustoria_content_registry::EntityRegistry,
        key: &ContentKey,
        position: Vec3,
        velocity: Vec3,
        owner: Option<EntityId>,
    ) -> Result<ProjectileId, ProjectileSpawnError> {
        self.projectiles
            .spawn(registry, key, position, velocity, owner)
    }

    /// Fires only when the selected stack matches the required ammunition.
    /// Inventory and projectile state are staged on clones and committed together,
    /// so a failed spawn or consumption cannot spend ammunition or leave a projectile.
    pub fn fire_selected_projectile(
        &mut self,
        items: &ItemRegistry,
        entities: &rustoria_content_registry::EntityRegistry,
        request: ProjectileFireRequest,
    ) -> Result<ProjectileId, ProjectileFireError> {
        let mut next_inventory = self
            .content_inventory
            .as_ref()
            .ok_or(ProjectileFireError::InventoryUnavailable)?
            .clone();
        if next_inventory
            .selected_stack()
            .map_or(true, |stack| stack.item != request.ammunition)
        {
            return Err(ProjectileFireError::SelectedItemMismatch);
        }
        if rustoria_content_registry::base_game_projectile_for_item(&request.ammunition).as_ref()
            != Some(&request.projectile)
        {
            return Err(ProjectileFireError::ProjectileMismatch);
        }
        if items.item(&request.ammunition).is_none() {
            return Err(ProjectileFireError::Inventory(
                ItemRegistryError::UnknownItem,
            ));
        }
        let mut next_projectiles = self.projectiles.clone();
        let id = next_projectiles
            .spawn(
                entities,
                &request.projectile,
                request.position,
                request.velocity,
                request.owner,
            )
            .map_err(ProjectileFireError::Spawn)?;
        next_inventory
            .consume_selected()
            .map_err(ProjectileFireError::Inventory)?;
        self.content_inventory = Some(next_inventory);
        self.projectiles = next_projectiles;
        Ok(id)
    }

    pub fn projectile_snapshots(&self) -> Vec<ProjectileSnapshot> {
        self.projectiles.snapshots().collect()
    }

    pub fn clear_projectiles(&mut self) {
        self.projectiles = ProjectileManager::new();
    }

    pub const fn tick_number(&self) -> u64 {
        self.tick
    }
    pub fn survival(&self) -> &SurvivalState {
        &self.survival
    }
    pub fn survival_mut(&mut self) -> &mut SurvivalState {
        &mut self.survival
    }

    /// Builds one immutable world+player payload for the generation transaction.
    /// The caller must pass the result to rustoria-world::commit_snapshot; do not
    /// persist the returned player bytes independently.
    pub fn build_atomic_save_snapshot(
        &self,
        metadata: &WorldMetadata,
    ) -> Result<WorldSnapshot, AtomicSaveBuildError> {
        let world = self
            .world
            .as_ref()
            .ok_or(AtomicSaveBuildError::WorldUnavailable)?;
        let mut snapshot =
            WorldSnapshot::from_world(metadata, world).map_err(AtomicSaveBuildError::World)?;
        let player = self
            .save_player_state()
            .map_err(AtomicSaveBuildError::Player)?;
        snapshot.player = Some(
            encode_session_bundle_with_structures(
                &player,
                &self.entities,
                &self.dropped_items,
                &self.villagers,
                &self.projectiles,
                &self.structures,
            )
            .map_err(AtomicSaveBuildError::Entities)?,
        );
        Ok(snapshot)
    }

    /// Builds the atomic snapshot from an externally owned authoritative world.
    pub fn build_atomic_save_snapshot_from_world(
        &self,
        metadata: &WorldMetadata,
        world: &World,
        registry: &BlockRegistry,
    ) -> Result<WorldSnapshot, AtomicSaveBuildError> {
        let mut snapshot = build_stable_world_snapshot(metadata, world, registry).map_err(
            |error| match error {
                StableWorldSnapshotBuildError::Snapshot(error) => {
                    AtomicSaveBuildError::World(error)
                }
                StableWorldSnapshotBuildError::Chunk { position, error } => {
                    AtomicSaveBuildError::StableChunk { position, error }
                }
                StableWorldSnapshotBuildError::TotalChunkBytesExceeded { found, maximum } => {
                    AtomicSaveBuildError::World(
                        rustoria_world::SnapshotBuildError::TotalChunkBytesExceeded {
                            found,
                            maximum,
                        },
                    )
                }
            },
        )?;
        let player = if let Some(inventory) = self.content_inventory.as_ref() {
            ContentPlayerSave::new(self.player, inventory.clone(), self.tick, self.survival)
                .encode()
                .map_err(AtomicSaveBuildError::Player)?
        } else {
            PlayerSave::new(self.player, self.inventory.clone(), self.tick)
                .with_survival(self.survival)
                .encode_stable(registry)
                .map_err(AtomicSaveBuildError::Player)?
        };
        snapshot.player = Some(
            encode_session_bundle_with_structures(
                &player,
                &self.entities,
                &self.dropped_items,
                &self.villagers,
                &self.projectiles,
                &self.structures,
            )
            .map_err(AtomicSaveBuildError::Entities)?,
        );
        Ok(snapshot)
    }

    /// Builds an atomic world snapshot using stable content keys for chunks and inventory.
    /// Use this path for all new saves; the legacy method remains for explicit migration.
    pub fn build_atomic_save_snapshot_stable(
        &self,
        metadata: &WorldMetadata,
        registry: &BlockRegistry,
    ) -> Result<WorldSnapshot, AtomicSaveBuildError> {
        let world = self
            .world
            .as_ref()
            .ok_or(AtomicSaveBuildError::WorldUnavailable)?;
        let mut snapshot = build_stable_world_snapshot(metadata, world, registry).map_err(
            |error| match error {
                StableWorldSnapshotBuildError::Snapshot(error) => {
                    AtomicSaveBuildError::World(error)
                }
                StableWorldSnapshotBuildError::Chunk { position, error } => {
                    AtomicSaveBuildError::StableChunk { position, error }
                }
                StableWorldSnapshotBuildError::TotalChunkBytesExceeded { found, maximum } => {
                    AtomicSaveBuildError::World(
                        rustoria_world::SnapshotBuildError::TotalChunkBytesExceeded {
                            found,
                            maximum,
                        },
                    )
                }
            },
        )?;
        let player = PlayerSave::new(self.player, self.inventory.clone(), self.tick)
            .with_survival(self.survival)
            .encode_stable(registry)
            .map_err(AtomicSaveBuildError::Player)?;
        snapshot.player = Some(
            encode_session_bundle_with_structures(
                &player,
                &self.entities,
                &self.dropped_items,
                &self.villagers,
                &self.projectiles,
                &self.structures,
            )
            .map_err(AtomicSaveBuildError::Entities)?,
        );
        Ok(snapshot)
    }

    /// Validates and resolves a v3 stable-key player snapshot before changing
    /// any live session state. Legacy v2 migration remains an explicit caller path.
    pub fn load_player_state_stable(
        &mut self,
        bytes: &[u8],
        registry: &BlockRegistry,
    ) -> Result<(), InteractionError> {
        let saved = PlayerSave::decode_stable(bytes, registry).map_err(InteractionError::Save)?;
        self.player = saved.player;
        self.inventory = saved.inventory;
        self.tick = saved.tick;
        self.survival = saved.survival;
        self.simulation_clock = SimulationClock::new();
        Ok(())
    }

    /// Builds a world snapshot whose player payload is always content-key RPLY v4.
    pub fn build_atomic_save_snapshot_from_world_content(
        &self,
        metadata: &WorldMetadata,
        world: &World,
        blocks: &BlockRegistry,
        items: &ItemRegistry,
    ) -> Result<WorldSnapshot, AtomicSaveBuildError> {
        let mut snapshot =
            build_stable_world_snapshot(metadata, world, blocks).map_err(|error| match error {
                StableWorldSnapshotBuildError::Snapshot(error) => {
                    AtomicSaveBuildError::World(error)
                }
                StableWorldSnapshotBuildError::Chunk { position, error } => {
                    AtomicSaveBuildError::StableChunk { position, error }
                }
                StableWorldSnapshotBuildError::TotalChunkBytesExceeded { found, maximum } => {
                    AtomicSaveBuildError::World(
                        rustoria_world::SnapshotBuildError::TotalChunkBytesExceeded {
                            found,
                            maximum,
                        },
                    )
                }
            })?;
        let player = self
            .save_content_player_state(blocks, items)
            .map_err(AtomicSaveBuildError::Player)?;
        snapshot.player = Some(
            encode_session_bundle_with_structures(
                &player,
                &self.entities,
                &self.dropped_items,
                &self.villagers,
                &self.projectiles,
                &self.structures,
            )
            .map_err(AtomicSaveBuildError::Entities)?,
        );
        Ok(snapshot)
    }

    /// Encodes player and inventory state for a world generation transaction.
    pub fn save_player_state(&self) -> Result<Vec<u8>, PlayerSaveError> {
        PlayerSave::new(self.player, self.inventory.clone(), self.tick)
            .with_survival(self.survival)
            .encode()
    }

    /// Converts the current block-only session inventory into the content-aware v4 save model.
    /// This is an explicit migration boundary: it does not change the live inventory or
    /// make v4 the automatic session save/load format. Every occupied block must have a
    /// registered placeable-item binding; unknown or non-placeable content fails closed.
    pub fn migrate_block_inventory_to_content_save(
        &self,
        blocks: &BlockRegistry,
        items: &rustoria_content_registry::items::ItemRegistry,
    ) -> Result<ContentPlayerSave, PlayerSaveError> {
        let legacy = PlayerSave::new(self.player, self.inventory.clone(), self.tick)
            .with_survival(self.survival);
        ContentPlayerSave::from_legacy(legacy, blocks, items)
    }

    /// Restores a validated player snapshot without changing the world.
    pub fn load_player_state(&mut self, bytes: &[u8]) -> Result<(), InteractionError> {
        let saved = PlayerSave::decode(bytes).map_err(InteractionError::Save)?;
        self.player = saved.player;
        self.inventory = saved.inventory;
        self.tick = saved.tick;
        self.survival = saved.survival;
        self.simulation_clock = SimulationClock::new();
        Ok(())
    }

    /// Advances authoritative gameplay using a fixed 60 Hz simulation clock.
    /// The render frame delta only feeds the bounded accumulator; simulation
    /// systems never receive a variable render delta.
    pub fn tick(&mut self, input: PlayerInput, frame_delta_seconds: f32) {
        // A dead player cannot move, mine, place, or advance survival timers.
        if !self.survival.is_alive() {
            return;
        }
        let steps = self.simulation_clock.advance(frame_delta_seconds);
        for step in 0..steps {
            let mut step_input = input;
            if step > 0 {
                // Look deltas are frame events, not persistent per-step axes.
                step_input.yaw_delta = 0.0;
                step_input.pitch_delta = 0.0;
            }
            let Some(world) = self.world.as_ref() else {
                return;
            };
            tick_player(&mut self.player, step_input, world, SIMULATION_STEP_SECONDS);
            let _ = self
                .villagers
                .tick(&mut self.entities, self.tick as u32, self.player.position);
            let entity_report =
                self.entities
                    .tick(world, self.player, self.difficulty, SIMULATION_STEP_SECONDS);
            self.dropped_items.tick(world, SIMULATION_STEP_SECONDS);
            let player = self.player;
            let (projectile_report, _) = self.projectiles.tick_with_player(
                world,
                &mut self.entities,
                player,
                SIMULATION_STEP_SECONDS,
            );
            self.collect_boss_encounter_events();
            let total_player_damage = entity_report
                .player_damage
                .saturating_add(projectile_report.player_damage);
            if total_player_damage > 0 {
                self.survival
                    .apply_damage(total_player_damage.min(u16::from(u8::MAX)) as u8);
            }
            self.survival.tick(SIMULATION_STEP_SECONDS);
            self.tick = self.tick.wrapping_add(1);
        }
    }

    /// Respawns the player at the supplied spawn position while preserving world items.
    /// Returns false when the player is already alive.
    pub fn respawn(&mut self, spawn: Vec3) -> bool {
        if self.survival.is_alive() {
            return false;
        }
        self.player = PlayerState::spawn(spawn);
        self.survival = SurvivalState::new();
        self.simulation_clock = SimulationClock::new();
        true
    }

    pub fn target_block(&self, max_distance: f32) -> Option<BlockHit> {
        self.target_block_in(self.world.as_ref()?, max_distance)
    }

    /// Finds the target against an explicitly supplied authoritative world.
    pub fn target_block_in(&self, world: &World, max_distance: f32) -> Option<BlockHit> {
        raycast_blocks(
            world,
            self.player.eye_position(),
            self.player.look_direction(),
            max_distance,
        )
    }

    /// Advances the session against an externally owned authoritative world.
    /// This compatibility path retains impacts but does not publish content drops.
    pub fn tick_in_world(&mut self, input: PlayerInput, frame_delta_seconds: f32, world: &World) {
        self.tick_in_world_inner(input, frame_delta_seconds, world, None);
    }

    /// Content-aware engine path that publishes projectile creature drops.
    pub fn tick_in_world_with_content(
        &mut self,
        input: PlayerInput,
        frame_delta_seconds: f32,
        world: &World,
        items: &ItemRegistry,
    ) {
        self.tick_in_world_inner(input, frame_delta_seconds, world, Some(items));
    }

    fn tick_in_world_inner(
        &mut self,
        input: PlayerInput,
        frame_delta_seconds: f32,
        world: &World,
        items: Option<&ItemRegistry>,
    ) {
        if !self.survival.is_alive() {
            return;
        }
        let steps = self.simulation_clock.advance(frame_delta_seconds);
        for step in 0..steps {
            let mut step_input = input;
            if step > 0 {
                step_input.yaw_delta = 0.0;
                step_input.pitch_delta = 0.0;
            }
            tick_player(&mut self.player, step_input, world, SIMULATION_STEP_SECONDS);
            let entity_report =
                self.entities
                    .tick(world, self.player, self.difficulty, SIMULATION_STEP_SECONDS);
            self.dropped_items.tick(world, SIMULATION_STEP_SECONDS);
            let projectile_report = if let Some(items) = items {
                self.tick_projectiles_with_drops_inner(world, SIMULATION_STEP_SECONDS, items)
                    .0
            } else {
                self.projectiles
                    .tick_with_player(
                        world,
                        &mut self.entities,
                        self.player,
                        SIMULATION_STEP_SECONDS,
                    )
                    .0
            };
            self.collect_boss_encounter_events();
            let total_player_damage = entity_report
                .player_damage
                .saturating_add(projectile_report.player_damage);
            if total_player_damage > 0 {
                self.survival
                    .apply_damage(total_player_damage.min(u16::from(u8::MAX)) as u8);
            }
            self.survival.tick(SIMULATION_STEP_SECONDS);
            self.tick = self.tick.wrapping_add(1);
        }
    }

    /// Mines a target in the supplied world. Runtime-backed implementations
    /// retain their own dirty tracking and mesh invalidation behavior.
    pub fn mine_target_in<W: GameplayWorldAccess>(
        &mut self,
        world: &mut W,
        max_distance: f32,
    ) -> Result<Block, InteractionError> {
        if !self.survival.is_alive() {
            return Err(InteractionError::PlayerDead);
        }
        let hit = self
            .target_block_in(world.world(), max_distance)
            .ok_or(InteractionError::NoTarget)?;
        if hit.block == Block::BEDROCK {
            return Err(InteractionError::CannotHarvest);
        }
        self.inventory
            .insert(hit.block, 1)
            .map_err(InteractionError::Inventory)?;
        match world.edit_block(
            hit.position[0],
            hit.position[1] as usize,
            hit.position[2],
            Block::AIR,
        ) {
            Ok(BlockEditOutcome::Changed { previous, .. }) => Ok(previous),
            Ok(BlockEditOutcome::Unchanged { .. }) => {
                let _ = self.inventory.remove_one_of(hit.block);
                Err(InteractionError::NoTarget)
            }
            Err(GameplayWorldEditError::Block(error)) => {
                let _ = self.inventory.remove_one_of(hit.block);
                Err(InteractionError::World(error))
            }
            Err(GameplayWorldEditError::ChunkNotEditable) => {
                let _ = self.inventory.remove_one_of(hit.block);
                Err(InteractionError::WorldNotEditable)
            }
        }
    }

    /// Mines a block into the stable-key inventory. Inventory capacity is
    /// reserved on a clone before the world is edited, so failures leave both
    /// world and inventory unchanged.
    pub fn mine_target_content_in<W: GameplayWorldAccess>(
        &mut self,
        world: &mut W,
        max_distance: f32,
        blocks: &BlockRegistry,
        items: &ItemRegistry,
    ) -> Result<Block, InteractionError> {
        if !self.survival.is_alive() {
            return Err(InteractionError::PlayerDead);
        }
        self.activate_content_inventory(blocks, items)
            .map_err(InteractionError::Save)?;
        let hit = self
            .target_block_in(world.world(), max_distance)
            .ok_or(InteractionError::NoTarget)?;
        // Generated water is environmental, not a placeable inventory item.
        if hit.block == Block::WATER {
            return match world.edit_block(
                hit.position[0],
                hit.position[1] as usize,
                hit.position[2],
                Block::AIR,
            ) {
                Ok(BlockEditOutcome::Changed { previous, .. }) => Ok(previous),
                Ok(BlockEditOutcome::Unchanged { .. }) => Err(InteractionError::NoTarget),
                Err(GameplayWorldEditError::Block(error)) => Err(InteractionError::World(error)),
                Err(GameplayWorldEditError::ChunkNotEditable) => {
                    Err(InteractionError::WorldNotEditable)
                }
            };
        }
        let block_key = blocks
            .key_for(hit.block)
            .ok_or(InteractionError::ContentInventory(
                ItemRegistryError::UnknownItem,
            ))?;
        let selected_item = self
            .content_inventory
            .as_ref()
            .and_then(ContentInventory::selected_stack)
            .map(|stack| &stack.item);
        if !items.can_harvest_block(block_key, selected_item) {
            return Err(InteractionError::CannotHarvest);
        }
        let item_key =
            items
                .drop_for_block(block_key)
                .cloned()
                .ok_or(InteractionError::ContentInventory(
                    ItemRegistryError::UnknownItem,
                ))?;
        let mut next_inventory = self.content_inventory.as_ref().unwrap().clone();
        // Apply tool wear on the preflight clone first so a tool breaking on this
        // block can free its slot for the resulting drop.
        next_inventory
            .damage_selected_tool(items)
            .map_err(InteractionError::ContentInventory)?;
        next_inventory
            .insert_registered(item_key, 1, items)
            .map_err(InteractionError::ContentInventory)?;
        match world.edit_block(
            hit.position[0],
            hit.position[1] as usize,
            hit.position[2],
            Block::AIR,
        ) {
            Ok(BlockEditOutcome::Changed { previous, .. }) => {
                self.content_inventory = Some(next_inventory);
                Ok(previous)
            }
            Ok(BlockEditOutcome::Unchanged { .. }) => Err(InteractionError::NoTarget),
            Err(GameplayWorldEditError::Block(error)) => Err(InteractionError::World(error)),
            Err(GameplayWorldEditError::ChunkNotEditable) => {
                Err(InteractionError::WorldNotEditable)
            }
        }
    }

    /// Places the selected content item only when it has a registered block
    /// binding. Consumption is preflighted on a clone before the world edit.
    pub fn place_selected_content_in<W: GameplayWorldAccess>(
        &mut self,
        world: &mut W,
        max_distance: f32,
        blocks: &BlockRegistry,
        items: &ItemRegistry,
    ) -> Result<[i32; 3], InteractionError> {
        if !self.survival.is_alive() {
            return Err(InteractionError::PlayerDead);
        }
        self.activate_content_inventory(blocks, items)
            .map_err(InteractionError::Save)?;
        let hit = self
            .target_block_in(world.world(), max_distance)
            .ok_or(InteractionError::NoTarget)?;
        let position = hit.placement_position;
        if position[1] < 0 || position[1] as usize >= rustoria_world::CHUNK_HEIGHT {
            return Err(InteractionError::NotEmpty);
        }
        if world
            .world()
            .get_block(position[0], position[1] as usize, position[2])
            .is_some_and(|block| !block.is_air())
        {
            return Err(InteractionError::NotEmpty);
        }
        if player_overlaps_block(self.player, position) {
            return Err(InteractionError::PlayerOverlap);
        }
        let mut next_inventory = self.content_inventory.as_ref().unwrap().clone();
        let block = next_inventory
            .selected_block(blocks, items)
            .map_err(InteractionError::ContentInventory)?;
        next_inventory
            .consume_selected()
            .map_err(InteractionError::ContentInventory)?;
        world
            .edit_block(position[0], position[1] as usize, position[2], block)
            .map_err(|error| match error {
                GameplayWorldEditError::Block(error) => InteractionError::World(error),
                GameplayWorldEditError::ChunkNotEditable => InteractionError::WorldNotEditable,
            })?;
        self.content_inventory = Some(next_inventory);
        Ok(position)
    }

    /// Places the selected inventory block through the supplied world owner.
    pub fn place_selected_in<W: GameplayWorldAccess>(
        &mut self,
        world: &mut W,
        max_distance: f32,
    ) -> Result<[i32; 3], InteractionError> {
        if !self.survival.is_alive() {
            return Err(InteractionError::PlayerDead);
        }
        let hit = self
            .target_block_in(world.world(), max_distance)
            .ok_or(InteractionError::NoTarget)?;
        let position = hit.placement_position;
        if position[1] < 0 || position[1] as usize >= rustoria_world::CHUNK_HEIGHT {
            return Err(InteractionError::NotEmpty);
        }
        if world
            .world()
            .get_block(position[0], position[1] as usize, position[2])
            .is_some_and(|block| !block.is_air())
        {
            return Err(InteractionError::NotEmpty);
        }
        let stack = self.inventory.selected_stack();
        if stack.is_empty() {
            return Err(InteractionError::Inventory(InventoryError::EmptySlot));
        }
        if player_overlaps_block(self.player, position) {
            return Err(InteractionError::PlayerOverlap);
        }
        world
            .edit_block(position[0], position[1] as usize, position[2], stack.block)
            .map_err(|error| match error {
                GameplayWorldEditError::Block(error) => InteractionError::World(error),
                GameplayWorldEditError::ChunkNotEditable => InteractionError::WorldNotEditable,
            })?;
        self.inventory
            .consume_selected()
            .map_err(InteractionError::Inventory)?;
        Ok(position)
    }

    /// Removes the targeted block and transfers one matching block into inventory.
    /// If inventory is full, the world is left unchanged.
    pub fn mine_target(&mut self, max_distance: f32) -> Result<Block, InteractionError> {
        if !self.survival.is_alive() {
            return Err(InteractionError::PlayerDead);
        }
        let Some(world) = self.world.as_mut() else {
            return Err(InteractionError::WorldNotEditable);
        };
        let hit = raycast_blocks(
            world,
            self.player.eye_position(),
            self.player.look_direction(),
            max_distance,
        )
        .ok_or(InteractionError::NoTarget)?;
        if hit.block == Block::BEDROCK {
            return Err(InteractionError::CannotHarvest);
        }
        // Reserve inventory capacity before mutating the world. Insert then roll
        // back if the world edit unexpectedly fails.
        self.inventory
            .insert(hit.block, 1)
            .map_err(InteractionError::Inventory)?;
        match world.set_block(
            hit.position[0],
            hit.position[1] as usize,
            hit.position[2],
            Block::AIR,
        ) {
            Ok(BlockEditOutcome::Changed { previous, .. }) => Ok(previous),
            Ok(BlockEditOutcome::Unchanged { .. }) => {
                let _ = self.inventory.remove_one_of(hit.block);
                Err(InteractionError::NoTarget)
            }
            Err(error) => {
                // Roll back the newly added item from the first matching slot.
                let _ = self.inventory.remove_one_of(hit.block);
                Err(InteractionError::World(error))
            }
        }
    }

    /// Places the selected block against the targeted face if the destination
    /// is air and does not intersect the player's current body.
    pub fn place_selected(&mut self, max_distance: f32) -> Result<[i32; 3], InteractionError> {
        if !self.survival.is_alive() {
            return Err(InteractionError::PlayerDead);
        }
        let Some(world) = self.world.as_mut() else {
            return Err(InteractionError::WorldNotEditable);
        };
        let hit = raycast_blocks(
            world,
            self.player.eye_position(),
            self.player.look_direction(),
            max_distance,
        )
        .ok_or(InteractionError::NoTarget)?;
        let p = hit.placement_position;
        if p[1] < 0 || p[1] as usize >= rustoria_world::CHUNK_HEIGHT {
            return Err(InteractionError::NotEmpty);
        }
        if world
            .get_block(p[0], p[1] as usize, p[2])
            .is_some_and(|b| !b.is_air())
        {
            return Err(InteractionError::NotEmpty);
        }
        let block = self.inventory.selected_stack();
        if block.is_empty() {
            return Err(InteractionError::Inventory(InventoryError::EmptySlot));
        }
        if player_overlaps_block(self.player, p) {
            return Err(InteractionError::PlayerOverlap);
        }
        world
            .set_block(p[0], p[1] as usize, p[2], block.block)
            .map_err(InteractionError::World)?;
        self.inventory
            .consume_selected()
            .map_err(InteractionError::Inventory)?;
        Ok(p)
    }
}

fn player_overlaps_block(player: PlayerState, block: [i32; 3]) -> bool {
    let min_x = player.position.x - crate::PLAYER_WIDTH * 0.5;
    let max_x = player.position.x + crate::PLAYER_WIDTH * 0.5;
    let min_y = player.position.y;
    let max_y = player.position.y + crate::PLAYER_HEIGHT;
    let min_z = player.position.z - crate::PLAYER_WIDTH * 0.5;
    let max_z = player.position.z + crate::PLAYER_WIDTH * 0.5;
    let bx = block[0] as f32;
    let by = block[1] as f32;
    let bz = block[2] as f32;
    min_x < bx + 1.0
        && max_x > bx
        && min_y < by + 1.0
        && max_y > by
        && min_z < bz + 1.0
        && max_z > bz
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_bundle::{decode_session_bundle, decode_session_bundle_with_projectiles};
    use rustoria_world::{Chunk, ChunkPosition};

    #[derive(Default)]
    struct SessionStorage {
        manifest: Option<Vec<u8>>,
        metadata: std::collections::HashMap<u64, Vec<u8>>,
        chunks: std::collections::HashMap<(u64, ChunkPosition), Vec<u8>>,
        players: std::collections::HashMap<u64, Vec<u8>>,
    }

    impl GenerationWorldStorage for SessionStorage {
        type Error = &'static str;

        fn read_committed_manifest(&mut self) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(self.manifest.clone())
        }
        fn write_generation_metadata(
            &mut self,
            generation: u64,
            bytes: &[u8],
        ) -> Result<(), Self::Error> {
            self.metadata.insert(generation, bytes.to_vec());
            Ok(())
        }
        fn read_generation_metadata(
            &mut self,
            generation: u64,
        ) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(self.metadata.get(&generation).cloned())
        }
        fn write_generation_chunk(
            &mut self,
            generation: u64,
            position: ChunkPosition,
            bytes: &[u8],
        ) -> Result<(), Self::Error> {
            self.chunks.insert((generation, position), bytes.to_vec());
            Ok(())
        }
        fn read_generation_chunk(
            &mut self,
            generation: u64,
            position: ChunkPosition,
        ) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(self.chunks.get(&(generation, position)).cloned())
        }
        fn write_generation_player(
            &mut self,
            generation: u64,
            bytes: &[u8],
        ) -> Result<(), Self::Error> {
            self.players.insert(generation, bytes.to_vec());
            Ok(())
        }
        fn read_generation_player(
            &mut self,
            generation: u64,
        ) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(self.players.get(&generation).cloned())
        }
        fn commit_manifest(&mut self, bytes: &[u8]) -> Result<(), Self::Error> {
            self.manifest = Some(bytes.to_vec());
            Ok(())
        }
    }

    fn session() -> GameSession {
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, Block::STONE);
            }
        }
        // Target block is directly in front of the player, eye height at 2.62.
        chunk.set(1, 2, 4, Block::DIRT);
        world.insert_chunk(chunk);
        let mut game = GameSession::new(world, Vec3::new(1.5, 1.0, 2.5));
        game.player.yaw = 0.0;
        game.player.pitch = 0.0;
        game
    }

    #[test]
    fn world_backed_natural_spawn_batch_rejects_unlit_candidate_hints() {
        let mut registry = EntityRegistry::new();
        rustoria_content_registry::register_base_game_entities(&mut registry).unwrap();
        let mut game = GameSession::new_without_world(Vec3::new(-4.0, 1.0, 8.0));
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));
        let mut candidates = [NaturalSpawnCandidate {
            key: ContentKey::new("rustoria:cow").unwrap(),
            position: Vec3::new(8.0, 100.0, 8.0),
            light_level: 15,
            chunk_loaded: true,
        }];

        let report = game
            .try_spawn_registered_natural_batch_in_world(&registry, &mut candidates, &world, 1)
            .unwrap();

        assert_eq!(report.attempted, 1);
        assert_eq!(report.spawned, 0);
        assert_eq!(candidates[0].light_level, 0);
        assert!(!candidates[0].chunk_loaded);
        assert!(game.entities().is_empty());
    }

    #[test]
    fn session_inventory_stack_operations_are_available_to_gameplay() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = GameSession::new_without_world(Vec3::new(1.0, 2.0, 3.0));
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(
                ContentKey::new("rustoria:stick").unwrap(),
                20,
                &content.items,
            )
            .unwrap();

        assert_eq!(game.move_inventory_stack(0, 1, &content.items), Ok(20));
        game.split_inventory_stack(1, 2, 5, &content.items).unwrap();
        assert_eq!(game.content_inventory().unwrap().slot(1).unwrap().count, 15);
        assert_eq!(game.content_inventory().unwrap().slot(2).unwrap().count, 5);
        game.swap_inventory_slots(1, 2).unwrap();
        assert_eq!(game.content_inventory().unwrap().slot(1).unwrap().count, 5);
        assert_eq!(game.content_inventory().unwrap().slot(2).unwrap().count, 15);
    }

    #[test]
    fn session_crafting_moves_items_and_commits_recipe_atomically() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = GameSession::new_without_world(Vec3::new(1.0, 2.0, 3.0));
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(ContentKey::new("rustoria:log").unwrap(), 1, &content.items)
            .unwrap();

        game.move_inventory_to_crafting(0, 4, 1, &content.items)
            .unwrap();
        assert!(game.content_inventory().unwrap().slot(0).is_none());
        assert_eq!(
            game.crafting_grid()[4].as_ref().unwrap().item.as_str(),
            "rustoria:log"
        );
        let recipe = game.craft_one(&content.items).unwrap();
        assert_eq!(recipe.key.as_str(), "rustoria:recipe_planks_from_log");
        assert!(game.crafting_grid().iter().all(Option::is_none));
        let output = game.content_inventory().unwrap().slot(0).unwrap();
        assert_eq!(output.item.as_str(), "rustoria:planks");
        assert_eq!(output.count, 4);
    }

    #[test]
    fn crafting_stack_can_be_dropped_into_a_specific_inventory_slot() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = GameSession::new_without_world(Vec3::new(1.0, 2.0, 3.0));
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(ContentKey::new("rustoria:log").unwrap(), 3, &content.items)
            .unwrap();
        game.move_inventory_to_crafting(0, 4, 2, &content.items)
            .unwrap();

        game.move_crafting_to_inventory(4, 7, &content.items)
            .unwrap();

        assert_eq!(game.content_inventory().unwrap().slot(0).unwrap().count, 1);
        let dropped = game.content_inventory().unwrap().slot(7).unwrap();
        assert_eq!(dropped.item.as_str(), "rustoria:log");
        assert_eq!(dropped.count, 2);
        assert!(game.crafting_grid()[4].is_none());
    }

    #[test]
    fn failed_crafting_drop_preserves_both_inventory_and_grid() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = GameSession::new_without_world(Vec3::new(1.0, 2.0, 3.0));
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(ContentKey::new("rustoria:log").unwrap(), 1, &content.items)
            .unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(
                ContentKey::new("rustoria:stick").unwrap(),
                1,
                &content.items,
            )
            .unwrap();
        game.move_inventory_to_crafting(0, 2, 1, &content.items)
            .unwrap();
        let inventory_before = game.content_inventory().unwrap().snapshot_slots();
        let grid_before = game.crafting_grid().clone();

        assert_eq!(
            game.move_crafting_to_inventory(2, 1, &content.items),
            Err(ItemRegistryError::InvalidStack)
        );
        assert_eq!(
            game.content_inventory().unwrap().snapshot_slots(),
            inventory_before
        );
        assert_eq!(game.crafting_grid(), &grid_before);
    }

    #[test]
    fn crafting_transfer_rejects_tools_without_losing_durability() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = GameSession::new_without_world(Vec3::new(1.0, 2.0, 3.0));
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(
                ContentKey::new("rustoria:iron_pickaxe").unwrap(),
                1,
                &content.items,
            )
            .unwrap();
        game.content_inventory_mut()
            .unwrap()
            .set_tool_durability(0, 73, &content.items)
            .unwrap();

        assert_eq!(
            game.move_inventory_to_crafting(0, 0, 1, &content.items),
            Err(ItemRegistryError::InvalidTool)
        );
        assert_eq!(
            game.content_inventory().unwrap().tool_durability(0),
            Some(73)
        );
        assert!(game.crafting_grid().iter().all(Option::is_none));
    }

    #[test]
    fn crafting_recipe_preview_and_return_all_are_transactional() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = GameSession::new_without_world(Vec3::new(1.0, 2.0, 3.0));
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(ContentKey::new("rustoria:log").unwrap(), 2, &content.items)
            .unwrap();
        game.move_inventory_to_crafting(0, 0, 1, &content.items)
            .unwrap();
        assert_eq!(
            game.matching_crafting_recipe(&content.items)
                .unwrap()
                .key
                .as_str(),
            "rustoria:recipe_planks_from_log"
        );
        game.return_all_crafting_to_inventory(&content.items)
            .unwrap();
        assert!(game.crafting_grid().iter().all(Option::is_none));
        assert_eq!(game.content_inventory().unwrap().slot(0).unwrap().count, 2);
    }

    #[test]
    fn failed_session_craft_preserves_grid_and_inventory() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = GameSession::new_without_world(Vec3::new(1.0, 2.0, 3.0));
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(ContentKey::new("rustoria:log").unwrap(), 1, &content.items)
            .unwrap();
        game.move_inventory_to_crafting(0, 0, 1, &content.items)
            .unwrap();
        for slot in 0..CRAFTING_INVENTORY_SLOTS {
            game.content_inventory_mut()
                .unwrap()
                .insert(
                    ContentKey::new(format!("rustoria:test_item_{slot}")).unwrap(),
                    64,
                    64,
                )
                .unwrap();
        }
        let grid_before = game.crafting_grid().clone();
        let inventory_before = game.content_inventory().unwrap().snapshot_slots();
        assert_eq!(
            game.craft_one(&content.items),
            Err(ItemRegistryError::InventoryFull)
        );
        assert_eq!(game.crafting_grid(), &grid_before);
        assert_eq!(
            game.content_inventory().unwrap().snapshot_slots(),
            inventory_before
        );
    }

    #[test]
    fn native_content_inventory_mining_is_authoritative_and_transactional() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = GameSession::new_without_world(Vec3::new(1.5, 1.0, 2.5));
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, Block::STONE);
            }
        }
        chunk.set(1, 2, 4, Block::DIRT);
        world.insert_chunk(chunk);

        assert_eq!(
            game.mine_target_content_in(&mut world, 6.0, &content.blocks, &content.items,),
            Ok(Block::DIRT)
        );
        assert_eq!(world.get_block(1, 2, 4), Some(Block::AIR));
        assert!(game.inventory().slot(0).unwrap().is_empty());
        let stack = game.content_inventory().unwrap().slot(0).unwrap();
        assert_eq!(stack.item.as_str(), "rustoria:dirt");
        assert_eq!(stack.count, 1);
    }

    #[test]
    fn mining_ores_yields_registered_raw_resources() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = GameSession::new_without_world(Vec3::new(1.5, 1.0, 2.5));
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, Block::STONE);
            }
        }
        chunk.set(1, 2, 4, Block::COAL_ORE);
        world.insert_chunk(chunk);
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(
                ContentKey::new("rustoria:wooden_pickaxe").unwrap(),
                1,
                &content.items,
            )
            .unwrap();

        assert_eq!(
            game.mine_target_content_in(&mut world, 6.0, &content.blocks, &content.items),
            Ok(Block::COAL_ORE)
        );
        let drop = game
            .content_inventory()
            .unwrap()
            .snapshot_slots()
            .into_iter()
            .flatten()
            .find(|stack| stack.item.as_str() == "rustoria:raw_coal")
            .unwrap();
        assert_eq!(drop.count, 1);
        assert_eq!(world.get_block(1, 2, 4), Some(Block::AIR));
    }

    #[test]
    fn content_mining_enforces_pickaxe_tiers_without_mutating_world_or_inventory() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = GameSession::new_without_world(Vec3::new(1.5, 1.0, 2.5));
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        chunk.set(1, 2, 4, Block::IRON_ORE);
        world.insert_chunk(chunk);

        assert_eq!(
            game.mine_target_content_in(&mut world, 6.0, &content.blocks, &content.items),
            Err(InteractionError::CannotHarvest)
        );
        assert_eq!(world.get_block(1, 2, 4), Some(Block::IRON_ORE));
        assert!(game.content_inventory().unwrap().slot(0).is_none());

        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(
                ContentKey::new("rustoria:wooden_pickaxe").unwrap(),
                1,
                &content.items,
            )
            .unwrap();
        assert_eq!(
            game.mine_target_content_in(&mut world, 6.0, &content.blocks, &content.items),
            Err(InteractionError::CannotHarvest)
        );
        assert_eq!(world.get_block(1, 2, 4), Some(Block::IRON_ORE));
        assert!(game.content_inventory().unwrap().slot(1).is_none());

        game.content_inventory_mut()
            .unwrap()
            .insert_registered(
                ContentKey::new("rustoria:stone_pickaxe").unwrap(),
                1,
                &content.items,
            )
            .unwrap();
        game.content_inventory_mut().unwrap().select_hotbar(1);
        assert_eq!(
            game.mine_target_content_in(&mut world, 6.0, &content.blocks, &content.items),
            Ok(Block::IRON_ORE)
        );
        assert_eq!(world.get_block(1, 2, 4), Some(Block::AIR));
        assert_eq!(
            game.content_inventory()
                .unwrap()
                .slot(2)
                .unwrap()
                .item
                .as_str(),
            "rustoria:raw_iron"
        );
        assert_eq!(
            game.content_inventory().unwrap().tool_durability(1),
            Some(130)
        );
    }

    #[test]
    fn breaking_last_durability_tool_frees_slot_for_mined_drop() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = GameSession::new_without_world(Vec3::new(1.5, 1.0, 2.5));
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        chunk.set(1, 2, 4, Block::COAL_ORE);
        world.insert_chunk(chunk);
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        let inventory = game.content_inventory_mut().unwrap();
        inventory
            .insert_registered(
                ContentKey::new("rustoria:wooden_pickaxe").unwrap(),
                1,
                &content.items,
            )
            .unwrap();
        inventory.set_tool_durability(0, 1, &content.items).unwrap();
        for slot in 1..CRAFTING_INVENTORY_SLOTS {
            inventory
                .insert(
                    ContentKey::new(format!("example:occupied_{slot}")).unwrap(),
                    1,
                    1,
                )
                .unwrap();
        }

        assert_eq!(
            game.mine_target_content_in(&mut world, 6.0, &content.blocks, &content.items),
            Ok(Block::COAL_ORE)
        );
        assert_eq!(world.get_block(1, 2, 4), Some(Block::AIR));
        let first_slot = game.content_inventory().unwrap().slot(0).unwrap();
        assert_eq!(first_slot.item.as_str(), "rustoria:raw_coal");
        assert_eq!(first_slot.count, 1);
    }

    #[test]
    fn content_mining_cannot_remove_bedrock_even_with_iron_pickaxe() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = GameSession::new_without_world(Vec3::new(1.5, 1.0, 2.5));
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        chunk.set(1, 2, 4, Block::BEDROCK);
        world.insert_chunk(chunk);
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(
                ContentKey::new("rustoria:iron_pickaxe").unwrap(),
                1,
                &content.items,
            )
            .unwrap();

        assert_eq!(
            game.mine_target_content_in(&mut world, 6.0, &content.blocks, &content.items),
            Err(InteractionError::CannotHarvest)
        );
        assert_eq!(world.get_block(1, 2, 4), Some(Block::BEDROCK));
        assert!(game.content_inventory().unwrap().slot(1).is_none());
    }

    #[test]
    fn content_player_save_round_trip_preserves_non_block_items() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = GameSession::new_without_world(Vec3::new(2.0, 4.0, 3.0));
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(
                ContentKey::new("rustoria:stick").unwrap(),
                7,
                &content.items,
            )
            .unwrap();
        game.content_inventory_mut().unwrap().select_hotbar(2);

        let bytes = game
            .save_content_player_state(&content.blocks, &content.items)
            .unwrap();
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), 5);

        let mut restored = GameSession::new_without_world(Vec3::new(0.0, 1.0, 0.0));
        restored
            .load_content_player_state(&bytes, &content.items)
            .unwrap();
        assert_eq!(restored.selected_hotbar(), 2);
        let stack = restored.content_inventory().unwrap().slot(0).unwrap();
        assert_eq!(stack.item.as_str(), "rustoria:stick");
        assert_eq!(stack.count, 7);
    }

    #[test]
    fn session_uses_fixed_steps_and_accumulates_short_frames() {
        let mut game = session();
        game.tick(PlayerInput::default(), 1.0 / 120.0);
        assert_eq!(game.tick_number(), 0);
        game.tick(PlayerInput::default(), 1.0 / 120.0);
        assert_eq!(game.tick_number(), 1);
        game.tick(PlayerInput::default(), 1.0 / 30.0);
        assert_eq!(game.tick_number(), 3);
    }

    #[test]
    fn session_caps_simulation_catch_up_per_frame() {
        let mut game = session();
        game.tick(PlayerInput::default(), 10.0);
        assert_eq!(
            game.tick_number(),
            crate::MAX_SIMULATION_STEPS_PER_FRAME as u64
        );
    }

    #[test]
    fn dead_player_cannot_advance_gameplay_until_respawn() {
        let mut game = session();
        game.survival_mut().apply_damage(20);
        let before_player = game.player();
        let before_tick = game.tick_number();
        game.tick(PlayerInput::default(), 1.0);
        assert_eq!(game.player(), before_player);
        assert_eq!(game.tick_number(), before_tick);
        assert_eq!(game.mine_target(5.0), Err(InteractionError::PlayerDead));
        assert_eq!(game.place_selected(5.0), Err(InteractionError::PlayerDead));
        assert!(game.respawn(Vec3::new(8.5, 3.0, 8.5)));
        assert!(game.survival().is_alive());
        assert_eq!(game.player().position, Vec3::new(8.5, 3.0, 8.5));
        assert!(game.inventory().slot(0).unwrap().is_empty());
        assert!(!game.respawn(Vec3::new(0.5, 2.0, 0.5)));
    }

    #[test]
    fn session_ticks_and_mines_targeted_block() {
        let mut game = session();
        assert_eq!(game.target_block(5.0).unwrap().position, [1, 2, 4]);
        assert_eq!(game.mine_target(5.0), Ok(Block::DIRT));
        assert_eq!(game.world().get_block(1, 2, 4), Some(Block::AIR));
        assert_eq!(game.inventory.slot(0).unwrap().block, Block::DIRT);
    }

    #[test]
    fn legacy_mining_paths_also_preserve_bedrock() {
        let mut game = session();
        game.world_mut().set_block(1, 2, 4, Block::BEDROCK).unwrap();
        assert_eq!(game.mine_target(5.0), Err(InteractionError::CannotHarvest));
        assert_eq!(game.world().get_block(1, 2, 4), Some(Block::BEDROCK));
        assert!(game.inventory().slot(0).unwrap().is_empty());

        let mut external = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        chunk.set(1, 2, 4, Block::BEDROCK);
        external.insert_chunk(chunk);
        let mut external_game = GameSession::new_without_world(Vec3::new(1.5, 1.0, 2.5));
        assert_eq!(
            external_game.mine_target_in(&mut external, 5.0),
            Err(InteractionError::CannotHarvest)
        );
        assert_eq!(external.get_block(1, 2, 4), Some(Block::BEDROCK));
        assert!(external_game.inventory().slot(0).unwrap().is_empty());
    }

    #[test]
    fn atomic_snapshot_contains_world_and_decodable_player_state() {
        let game = session();
        let metadata =
            rustoria_world::WorldMetadata::new(42, rustoria_world::TerrainConfig::default())
                .unwrap();
        let snapshot = game.build_atomic_save_snapshot(&metadata).unwrap();
        assert_eq!(snapshot.chunks.len(), 1);
        let (player_bytes, entity_bytes, dropped_item_bytes, villager_bytes) =
            decode_session_bundle(snapshot.player.as_deref().unwrap()).unwrap();
        assert!(dropped_item_bytes.is_some());
        assert!(entity_bytes.is_some());
        assert!(villager_bytes.is_some());
        let saved = PlayerSave::decode(&player_bytes).unwrap();
        assert_eq!(saved.player, game.player());
        assert_eq!(
            saved.inventory.snapshot_slots(),
            game.inventory().snapshot_slots()
        );
        assert_eq!(saved.tick, game.tick_number());
    }

    #[test]
    fn session_migration_bridge_encodes_block_inventory_as_v4_content_items() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = session();
        game.inventory_mut().insert(Block::STONE, 12).unwrap();
        game.inventory_mut().select_hotbar(2);
        game.survival_mut().apply_damage(3);

        let migrated = game
            .migrate_block_inventory_to_content_save(&content.blocks, &content.items)
            .unwrap();
        let bytes = migrated.encode().unwrap();
        assert_eq!(
            u16::from_le_bytes([bytes[4], bytes[5]]),
            ContentPlayerSave::VERSION
        );
        let restored = ContentPlayerSave::decode(&bytes, &content.items).unwrap();
        assert_eq!(restored.player, game.player());
        assert_eq!(restored.tick, game.tick_number());
        assert_eq!(restored.survival, *game.survival());
        assert_eq!(restored.inventory.selected_hotbar(), 2);
        let stack = restored.inventory.slot(0).unwrap();
        assert_eq!(stack.item.as_str(), "rustoria:stone");
        assert_eq!(stack.count, 12);
        // The conversion is deliberately non-mutating until the v4 runtime path exists.
        assert_eq!(game.inventory().slot(0).unwrap().block, Block::STONE);
        assert_eq!(game.inventory().slot(0).unwrap().count, 12);
    }

    #[test]
    fn session_migration_bridge_rejects_unbound_legacy_blocks() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = session();
        game.inventory_mut().insert(Block(777), 1).unwrap();
        assert!(matches!(
            game.migrate_block_inventory_to_content_save(&content.blocks, &content.items),
            Err(PlayerSaveError::InvalidInventory)
        ));
        assert_eq!(game.inventory().slot(0).unwrap().block, Block(777));
    }

    #[test]
    fn committed_stable_restore_rehydrates_world_and_player_from_one_generation() {
        let registry = BlockRegistry::new();
        let mut original = session();
        original.inventory_mut().insert(Block::DIRT, 6).unwrap();
        original.survival_mut().apply_damage(4);
        original
            .dropped_items_mut()
            .spawn_stack(
                ContentKey::new("rustoria:raw_beef").unwrap(),
                3,
                64,
                [6.0, 3.0, 6.0],
                [0.0, 0.0, 0.0],
            )
            .unwrap();
        let metadata = WorldMetadata::new(42, rustoria_world::TerrainConfig::default()).unwrap();
        let snapshot = original
            .build_atomic_save_snapshot_stable(&metadata, &registry)
            .unwrap();
        let mut storage = SessionStorage::default();
        rustoria_world::commit_snapshot(&mut storage, 1, &snapshot).unwrap();

        let (loaded_metadata, restored) =
            GameSession::load_committed_stable(&mut storage, &registry).unwrap();
        assert_eq!(loaded_metadata, metadata);
        assert_eq!(restored.world().get_block(1, 2, 4), Some(Block::DIRT));
        assert_eq!(restored.player(), original.player());
        assert_eq!(
            restored.inventory().snapshot_slots(),
            original.inventory().snapshot_slots()
        );
        assert_eq!(restored.survival(), original.survival());
        assert_eq!(restored.dropped_items().len(), 1);
        assert_eq!(
            restored.dropped_items().snapshots().next().unwrap().count,
            3
        );
    }

    #[test]
    fn stable_world_restore_uses_builtin_keys_independent_of_registration_order() {
        let mut source_registry = BlockRegistry::new();
        let ruby_key = rustoria_content_registry::ContentKey::new("rustoria:ruby").unwrap();
        let sapphire_key = rustoria_content_registry::ContentKey::new("rustoria:sapphire").unwrap();
        source_registry
            .register_builtin_block(ruby_key.clone(), Block(12), true, true, 0)
            .unwrap();
        source_registry
            .register_builtin_block(sapphire_key.clone(), Block(13), true, true, 0)
            .unwrap();

        let mut original = session();
        original.world_mut().set_block(6, 12, 6, Block(12)).unwrap();
        original.inventory_mut().insert(Block(12), 3).unwrap();
        let metadata = WorldMetadata::default_for_seed(44);
        let snapshot = original
            .build_atomic_save_snapshot_stable(&metadata, &source_registry)
            .unwrap();
        let mut storage = SessionStorage::default();
        rustoria_world::commit_snapshot(&mut storage, 1, &snapshot).unwrap();

        let mut target_registry = BlockRegistry::new();
        target_registry
            .register_builtin_block(sapphire_key, Block(13), true, true, 0)
            .unwrap();
        target_registry
            .register_builtin_block(ruby_key, Block(12), true, true, 0)
            .unwrap();

        let (_, restored) =
            GameSession::load_committed_stable(&mut storage, &target_registry).unwrap();
        assert_eq!(restored.world().get_block(6, 12, 6), Some(Block(12)));
        assert_eq!(restored.inventory().slot(0).unwrap().block, Block(12));
        assert_eq!(restored.inventory().slot(0).unwrap().count, 3);
    }

    #[test]
    fn legacy_world_with_external_numeric_ids_requires_explicit_mapping() {
        let registry = BlockRegistry::new();
        let legacy_block = Block(rustoria_content_registry::LEGACY_EXTERNAL_BLOCK_ID_START);
        let mut original = session();
        original
            .world_mut()
            .set_block(6, 12, 6, legacy_block)
            .unwrap();
        let metadata = WorldMetadata::default_for_seed(45);
        let mut snapshot = WorldSnapshot::from_world(&metadata, original.world()).unwrap();
        snapshot.player = Some(original.save_player_state().unwrap());
        let mut storage = SessionStorage::default();
        rustoria_world::commit_snapshot(&mut storage, 1, &snapshot).unwrap();

        assert!(matches!(
            GameSession::load_committed_stable(&mut storage, &registry),
            Err(CommittedSessionLoadError::StableChunk {
                error: StableChunkError::MissingLegacyMapping(block_id),
                ..
            }) if block_id == legacy_block.0
        ));
    }

    #[test]
    fn explicit_legacy_mapping_migrates_external_ids_to_builtin_content() {
        let legacy_ore = Block(rustoria_content_registry::LEGACY_EXTERNAL_BLOCK_ID_START);
        let mut original = session();
        original
            .world_mut()
            .set_block(6, 12, 6, legacy_ore)
            .unwrap();
        original.inventory_mut().insert(Block::DIRT, 5).unwrap();
        original.inventory_mut().insert(legacy_ore, 2).unwrap();

        let metadata = WorldMetadata::default_for_seed(46);
        let mut snapshot = WorldSnapshot::from_world(&metadata, original.world()).unwrap();
        snapshot.player = Some(original.save_player_state().unwrap());
        let mut storage = SessionStorage::default();
        rustoria_world::commit_snapshot(&mut storage, 1, &snapshot).unwrap();

        let mut target_registry = BlockRegistry::new();
        let legacy_key = rustoria_content_registry::ContentKey::new("rustoria:old_ore").unwrap();
        target_registry
            .register_builtin_block(legacy_key.clone(), Block(12), true, true, 0)
            .unwrap();
        let mapping = [(legacy_ore, legacy_key)];

        let (_, restored) = GameSession::load_committed_stable_with_legacy_mapping(
            &mut storage,
            &target_registry,
            &mapping,
        )
        .unwrap();
        assert_eq!(restored.world().get_block(6, 12, 6), Some(Block(12)));
        assert_eq!(restored.inventory().slot(0).unwrap().block, Block::DIRT);
        assert_eq!(restored.inventory().slot(0).unwrap().count, 5);
        assert_eq!(restored.inventory().slot(1).unwrap().block, Block(12));
        assert_eq!(restored.inventory().slot(1).unwrap().count, 2);
    }

    #[test]
    fn committed_stable_restore_rejects_legacy_generation_without_player() {
        let metadata = WorldMetadata::new(42, rustoria_world::TerrainConfig::default()).unwrap();
        let mut storage = SessionStorage::default();
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));
        let legacy = WorldSnapshot::from_world(&metadata, &world).unwrap();
        rustoria_world::commit_snapshot(&mut storage, 1, &legacy).unwrap();

        assert!(matches!(
            GameSession::load_committed_stable(&mut storage, &BlockRegistry::new()),
            Err(CommittedSessionLoadError::MissingPlayerSnapshot)
        ));
    }

    #[test]
    fn stable_atomic_snapshot_and_restore_use_same_content_registry() {
        let registry = BlockRegistry::new();
        let mut entity_registry = rustoria_content_registry::EntityRegistry::new();
        rustoria_content_registry::entities::register_base_game_entities(&mut entity_registry)
            .unwrap();
        let mut game = session();
        game.inventory_mut().insert(Block::STONE, 9).unwrap();
        game.spawn_projectile(
            &entity_registry,
            &ContentKey::new("rustoria:arrow").unwrap(),
            Vec3::new(3.0, 4.0, 5.0),
            Vec3::new(0.0, 1.0, 8.0),
            None,
        )
        .unwrap();
        let metadata = WorldMetadata::new(42, rustoria_world::TerrainConfig::default()).unwrap();
        let snapshot = game
            .build_atomic_save_snapshot_stable(&metadata, &registry)
            .unwrap();
        let (saved_bytes, entity_bytes, dropped_item_bytes, villager_bytes, projectile_bytes) =
            decode_session_bundle_with_projectiles(snapshot.player.as_deref().unwrap()).unwrap();
        assert!(dropped_item_bytes.is_some());
        assert!(entity_bytes.is_some());
        assert!(villager_bytes.is_some());
        assert!(projectile_bytes.is_some());
        assert_eq!(u16::from_le_bytes([saved_bytes[4], saved_bytes[5]]), 3);

        let mut storage = SessionStorage::default();
        rustoria_world::commit_snapshot(&mut storage, 1, &snapshot).unwrap();
        let (_, restored) = GameSession::load_committed_stable(&mut storage, &registry).unwrap();
        assert_eq!(restored.player(), game.player());
        assert_eq!(restored.inventory().slot(0), game.inventory().slot(0));
        assert_eq!(restored.tick_number(), game.tick_number());
        assert_eq!(restored.projectile_snapshots(), game.projectile_snapshots());
    }

    #[test]
    fn lethal_projectile_hit_publishes_registered_creature_drops() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut entity_registry = EntityRegistry::new();
        rustoria_content_registry::entities::register_base_game_entities(&mut entity_registry)
            .unwrap();
        let mut game = session();
        let cow = game
            .spawn_entity(EntityKind::Cow, Vec3::new(6.0, 1.0, 2.5))
            .unwrap();
        game.entities_mut().damage_entity(cow, 9);
        game.spawn_projectile(
            &entity_registry,
            &ContentKey::new("rustoria:arrow").unwrap(),
            Vec3::new(2.5, 1.5, 2.5),
            Vec3::new(18.0, 0.0, 0.0),
            None,
        )
        .unwrap();
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));

        game.advance_projectiles_with_drops(&world, 0.25, &content.items);

        assert!(!game.entities().snapshots().any(|entity| entity.id == cow));
        assert!(game
            .dropped_items()
            .snapshots()
            .any(|stack| stack.item.as_str() == "rustoria:raw_beef"));
    }

    #[test]
    fn lethal_projectile_hit_is_deferred_until_all_creature_drops_fit() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut entity_registry = EntityRegistry::new();
        rustoria_content_registry::entities::register_base_game_entities(&mut entity_registry)
            .unwrap();
        let mut game = session();
        let cow = game
            .spawn_entity(EntityKind::Cow, Vec3::new(6.0, 1.0, 2.5))
            .unwrap();
        game.entities_mut().damage_entity(cow, 9);
        for index in 0..crate::dropped_items::MAX_DROPPED_ITEM_STACKS {
            let item = ContentKey::new(format!("rustoria:capacity_test_{index}")).unwrap();
            game.dropped_items
                .spawn_stack(
                    item,
                    1,
                    1,
                    [100.0 + index as f32 * 3.0, 2.0, 0.0],
                    [0.0; 3],
                )
                .unwrap();
        }
        game.spawn_projectile(
            &entity_registry,
            &ContentKey::new("rustoria:arrow").unwrap(),
            Vec3::new(2.5, 1.5, 2.5),
            Vec3::new(18.0, 0.0, 0.0),
            None,
        )
        .unwrap();
        let before_projectiles = game.projectile_snapshots();
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));

        let deferred = game.advance_projectiles_with_drops(&world, 0.25, &content.items);

        assert_eq!(deferred.0, ProjectileTickReport::default());
        assert!(deferred.1.is_empty());
        assert!(game.entities().snapshots().any(|entity| entity.id == cow));
        assert_eq!(game.projectile_snapshots(), before_projectiles);
        assert_eq!(
            game.dropped_items.len(),
            crate::dropped_items::MAX_DROPPED_ITEM_STACKS
        );

        let first_stack = game.dropped_items.snapshots().next().unwrap().id;
        assert!(game.dropped_items.remove(first_stack));
        let completed = game.advance_projectiles_with_drops(&world, 0.25, &content.items);

        assert!(completed.0.entity_hits > 0);
        assert!(!game.entities().snapshots().any(|entity| entity.id == cow));
        assert!(game
            .dropped_items()
            .snapshots()
            .any(|stack| stack.item.as_str() == "rustoria:raw_beef"));
    }

    #[test]
    fn selected_ammunition_and_projectile_spawn_commit_atomically() {
        let mut game = session();
        let content = rustoria_content_registry::BaseGameContent::new();
        let ammunition = ContentKey::new("rustoria:arrow").unwrap();
        let mut slots = std::array::from_fn(|_| None);
        slots[0] = Some(CraftingStack {
            item: ammunition.clone(),
            count: 2,
        });
        let inventory = ContentInventory::from_snapshot(slots, 0, &content.items).unwrap();
        game.restore_content_inventory(inventory.clone());

        let wrong_item = ContentKey::new("rustoria:stick").unwrap();
        assert_eq!(
            game.fire_selected_projectile(
                &content.items,
                &content.entities,
                ProjectileFireRequest {
                    ammunition: wrong_item.clone(),
                    projectile: ContentKey::new("rustoria:arrow").unwrap(),
                    position: Vec3::new(1.5, 2.0, 2.5),
                    velocity: Vec3::new(0.0, 0.0, 8.0),
                    owner: None,
                },
            ),
            Err(ProjectileFireError::SelectedItemMismatch)
        );
        assert_eq!(game.content_inventory().unwrap(), &inventory);
        assert!(game.projectile_snapshots().is_empty());

        assert_eq!(
            game.fire_selected_projectile(
                &content.items,
                &content.entities,
                ProjectileFireRequest {
                    ammunition: ammunition.clone(),
                    projectile: ContentKey::new("rustoria:snowball").unwrap(),
                    position: Vec3::new(1.5, 2.0, 2.5),
                    velocity: Vec3::new(0.0, 0.0, 8.0),
                    owner: None,
                },
            ),
            Err(ProjectileFireError::ProjectileMismatch)
        );
        assert_eq!(game.content_inventory().unwrap(), &inventory);
        assert!(game.projectile_snapshots().is_empty());

        assert!(game
            .fire_selected_projectile(
                &content.items,
                &content.entities,
                ProjectileFireRequest {
                    ammunition: ammunition.clone(),
                    projectile: ContentKey::new("rustoria:arrow").unwrap(),
                    position: Vec3::new(1.5, 2.0, 2.5),
                    velocity: Vec3::new(0.0, 0.0, 8.0),
                    owner: None,
                },
            )
            .is_ok());
        assert_eq!(game.content_inventory().unwrap().item_count(&ammunition), 1);
        assert_eq!(game.projectile_snapshots().len(), 1);

        let before_inventory = game.content_inventory().unwrap().clone();
        let before_projectiles = game.projectile_snapshots();
        assert!(matches!(
            game.fire_selected_projectile(
                &content.items,
                &content.entities,
                ProjectileFireRequest {
                    ammunition: ammunition.clone(),
                    projectile: ContentKey::new("rustoria:arrow").unwrap(),
                    position: Vec3::new(1.5, -1.0, 2.5),
                    velocity: Vec3::new(0.0, 0.0, 8.0),
                    owner: None,
                },
            ),
            Err(ProjectileFireError::Spawn(
                ProjectileSpawnError::InvalidPosition
            ))
        ));
        assert_eq!(game.content_inventory().unwrap(), &before_inventory);
        assert_eq!(game.projectile_snapshots(), before_projectiles);
    }

    #[test]
    fn stable_restore_failure_does_not_mutate_live_session() {
        let mut source_registry = BlockRegistry::new();
        let mut source = session();
        let block = Block(12);
        source_registry
            .register_builtin_block(
                rustoria_content_registry::ContentKey::new("rustoria:missing").unwrap(),
                block,
                true,
                true,
                0,
            )
            .unwrap();
        source.inventory_mut().insert(block, 1).unwrap();
        let bytes = PlayerSave::new(
            source.player(),
            source.inventory().clone(),
            source.tick_number(),
        )
        .encode_stable(&source_registry)
        .unwrap();

        let target_registry = BlockRegistry::new();
        let mut target = session();
        let before_player = target.player();
        let before_inventory = target.inventory().snapshot_slots();
        assert!(matches!(
            target.load_player_state_stable(&bytes, &target_registry),
            Err(InteractionError::Save(PlayerSaveError::StableInventory(
                rustoria_content_registry::stable_inventory::StableInventoryError::UnknownContentKey
            )))
        ));
        assert_eq!(target.player(), before_player);
        assert_eq!(target.inventory().snapshot_slots(), before_inventory);
    }

    #[test]
    fn player_and_survival_state_round_trip_through_session() {
        let mut game = session();
        game.survival_mut().apply_damage(5);
        game.survival_mut().consume_food(3, 2.0).unwrap();
        let bytes = game.save_player_state().unwrap();
        let mut restored = session();
        restored.load_player_state(&bytes).unwrap();
        assert_eq!(restored.survival(), game.survival());
        assert_eq!(restored.player(), game.player());
    }

    #[test]
    fn invalid_player_save_does_not_mutate_session() {
        let mut game = session();
        let before_player = game.player();
        let before_tick = game.tick_number();
        let before_survival = *game.survival();
        assert!(matches!(
            game.load_player_state(b"bad"),
            Err(InteractionError::Save(_))
        ));
        assert_eq!(game.player(), before_player);
        assert_eq!(game.tick_number(), before_tick);
        assert_eq!(*game.survival(), before_survival);
    }

    #[test]
    fn mining_with_external_world_updates_runtime_world_and_inventory() {
        let mut game = session();
        let mut authoritative = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, Block::STONE);
            }
        }
        chunk.set(1, 2, 4, Block::DIRT);
        authoritative.insert_chunk(chunk);

        assert_eq!(
            game.mine_target_in(&mut authoritative, 5.0),
            Ok(Block::DIRT)
        );
        assert_eq!(authoritative.get_block(1, 2, 4), Some(Block::AIR));
        assert_eq!(game.inventory().slot(0).unwrap().count, 1);
    }

    #[test]
    fn placing_with_external_world_consumes_inventory_after_runtime_edit() {
        let mut game = session();
        game.inventory_mut().insert(Block::DIRT, 1).unwrap();
        game.player.position.x = 1.0;
        let mut authoritative = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, Block::STONE);
            }
        }
        chunk.set(1, 2, 4, Block::STONE);
        authoritative.insert_chunk(chunk);

        assert_eq!(
            game.place_selected_in(&mut authoritative, 5.0),
            Ok([1, 2, 3])
        );
        assert_eq!(authoritative.get_block(1, 2, 3), Some(Block::DIRT));
        assert!(game.inventory().selected_stack().is_empty());
    }

    #[test]
    fn placing_selected_block_consumes_one_item() {
        let mut game = session();
        assert_eq!(game.mine_target(5.0), Ok(Block::DIRT));
        // Restore a solid backing face so the mined cell is the placement target.
        game.world_mut().set_block(1, 2, 4, Block::STONE).unwrap();
        // Move the player clear of the placement cell.
        game.player.position.x = 1.0;
        let placed = game.place_selected(5.0).unwrap();
        assert_eq!(placed, [1, 2, 3]);
        assert_eq!(game.world().get_block(1, 2, 3), Some(Block::DIRT));
        assert!(game.inventory.selected_stack().is_empty());
    }
    #[test]
    fn authoritative_session_ticks_hostile_creatures_and_applies_damage() {
        let mut game = session();
        let initial_health = game.survival().health();
        game.spawn_entity(EntityKind::Zombie, Vec3::new(2.0, 1.0, 2.5))
            .unwrap();

        game.tick(PlayerInput::default(), 0.05);

        assert!(game.survival().health() < initial_health);
        assert_eq!(game.entities().len(), 1);
    }

    #[test]
    fn peaceful_session_removes_hostile_creatures_without_attacking() {
        let mut game = session();
        game.set_difficulty(Difficulty::Peaceful);
        game.spawn_entity(EntityKind::Zombie, Vec3::new(2.0, 1.0, 2.5))
            .unwrap();
        let initial_health = game.survival().health();

        game.tick(PlayerInput::default(), 0.05);

        assert_eq!(game.survival().health(), initial_health);
        assert!(game.entities().is_empty());
    }

    #[test]
    fn entity_damage_removes_defeated_creatures() {
        let mut game = session();
        let id = game
            .spawn_entity(EntityKind::Sheep, Vec3::new(4.0, 1.0, 4.0))
            .unwrap();

        assert_eq!(game.entities_mut().damage_entity(id, 3), Some(5));
        assert_eq!(game.entities_mut().damage_entity(id, 5), Some(0));
        assert!(game.entities().is_empty());
    }

    #[test]
    fn player_look_attack_targets_and_damages_creature_in_session() {
        let mut game = session();
        let id = game
            .spawn_entity(EntityKind::Cow, Vec3::new(1.5, 2.0, 4.5))
            .unwrap();

        assert_eq!(game.attack_target_entity(6.0, 4, 3.0, 1.5), Some((id, 6)));
        let target = game
            .entities()
            .snapshots()
            .find(|entity| entity.id == id)
            .unwrap();
        assert!(target.velocity.z > 0.0);
        assert_eq!(target.health, 6);
    }

    #[test]
    fn lethal_creature_attack_places_registered_drops_in_the_world() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = session();
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        let id = game
            .spawn_entity(EntityKind::Cow, Vec3::new(1.5, 2.0, 4.5))
            .unwrap();

        assert_eq!(
            game.attack_target_entity_with_drops(6.0, 20, 0.0, 0.0, &content.items),
            Ok(Some((id, 0)))
        );
        assert!(game.entities().is_empty());
        assert_eq!(
            game.content_inventory()
                .unwrap()
                .snapshot_slots()
                .iter()
                .flatten()
                .count(),
            0
        );
        let beef = game
            .dropped_items()
            .snapshots()
            .find(|stack| stack.item.as_str() == "rustoria:raw_beef")
            .unwrap();
        assert!((1..=2).contains(&beef.count));
        assert_eq!(beef.position, [1.5, 2.35, 4.5]);
    }

    #[test]
    fn creature_death_and_world_drop_are_atomic_when_item_capacity_is_full() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = session();
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        let full_slots = std::array::from_fn(|_| {
            Some(CraftingStack {
                item: ContentKey::new("rustoria:raw_beef").unwrap(),
                count: 64,
            })
        });
        let full_inventory =
            ContentInventory::from_snapshot(full_slots, 0, &content.items).unwrap();
        game.restore_content_inventory(full_inventory.clone());
        let beef = ContentKey::new("rustoria:raw_beef").unwrap();
        for index in 0..crate::MAX_DROPPED_ITEM_STACKS {
            game.dropped_items_mut()
                .spawn_stack(
                    beef.clone(),
                    64,
                    64,
                    [index as f32 * 3.0, 2.0, 12.0],
                    [0.0, 0.0, 0.0],
                )
                .unwrap();
        }
        let before_drops = game.dropped_items().encode_save().unwrap();
        let id = game
            .spawn_entity(EntityKind::Cow, Vec3::new(1.5, 2.0, 4.5))
            .unwrap();

        assert_eq!(
            game.attack_target_entity_with_drops(6.0, 20, 0.0, 0.0, &content.items),
            Err(ItemRegistryError::InvalidEntityDrop)
        );
        assert_eq!(game.entities().snapshots().next().unwrap().id, id);
        assert_eq!(game.entities().snapshots().next().unwrap().health, 10);
        assert_eq!(game.content_inventory().unwrap(), &full_inventory);
        assert_eq!(game.dropped_items().encode_save().unwrap(), before_drops);
    }

    #[test]
    fn nearby_world_items_are_collected_transactionally() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = session();
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        let beef = ContentKey::new("rustoria:raw_beef").unwrap();
        game.dropped_items_mut()
            .spawn_stack(beef.clone(), 3, 64, [1.5, 1.0, 2.5], [0.0; 3])
            .unwrap();
        game.dropped_items_mut()
            .spawn_stack(beef, 5, 64, [10.0, 1.0, 10.0], [0.0; 3])
            .unwrap();

        assert_eq!(
            game.collect_nearby_dropped_items(&content.items, 1.5),
            Ok(3)
        );
        assert_eq!(game.dropped_items().len(), 1);
        let inventory = game.content_inventory().unwrap();
        let beef_stack = inventory
            .snapshot_slots()
            .into_iter()
            .flatten()
            .find(|stack| stack.item.as_str() == "rustoria:raw_beef")
            .unwrap();
        assert_eq!(beef_stack.count, 3);
    }

    #[test]
    fn full_inventory_leaves_nearby_world_stacks_untouched() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut game = session();
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        let full_slots = std::array::from_fn(|_| {
            Some(CraftingStack {
                item: ContentKey::new("rustoria:raw_beef").unwrap(),
                count: 64,
            })
        });
        let full_inventory =
            ContentInventory::from_snapshot(full_slots, 0, &content.items).unwrap();
        game.restore_content_inventory(full_inventory.clone());
        game.dropped_items_mut()
            .spawn_stack(
                ContentKey::new("rustoria:raw_beef").unwrap(),
                2,
                64,
                [1.5, 1.0, 2.5],
                [0.0, 0.0, 0.0],
            )
            .unwrap();

        assert_eq!(
            game.collect_nearby_dropped_items(&content.items, 1.5),
            Ok(0)
        );
        assert_eq!(game.dropped_items().len(), 1);
        assert_eq!(game.content_inventory().unwrap(), &full_inventory);
    }

    #[test]
    fn villager_delivery_quest_consumes_logs_and_grants_bread_atomically() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let registry = rustoria_content_registry::villages::base_game_village_registry();
        let mut game = GameSession::new_without_world(Vec3::new(1.0, 2.0, 3.0));
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        let id = game
            .spawn_entity(EntityKind::Villager, Vec3::new(2.0, 1.0, 2.0))
            .unwrap();
        game.register_villager(
            &registry,
            id,
            Profession::Farmer,
            VillagerHome {
                home: Vec3::new(2.0, 1.0, 2.0),
                workstation: Vec3::new(3.0, 1.0, 3.0),
                gathering_point: Vec3::new(4.0, 1.0, 4.0),
            },
        )
        .unwrap();
        let log = ContentKey::new("rustoria:log").unwrap();
        let bread = ContentKey::new("rustoria:bread").unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(log.clone(), 3, &content.items)
            .unwrap();
        game.offer_villager_quest(id).unwrap();
        game.interact_villager(&registry, id, InteractionKind::AcceptQuest, false)
            .unwrap();

        game.complete_villager_quest(id, &content.items).unwrap();

        let inventory = game.content_inventory().unwrap();
        assert_eq!(inventory.item_count(&log), 0);
        assert_eq!(inventory.item_count(&bread), 2);
        assert!(!game.villager_interaction_state(id).unwrap().3);
    }

    #[test]
    fn completed_villager_delivery_quest_survives_entity_and_villager_restore() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let registry = rustoria_content_registry::villages::base_game_village_registry();
        let mut game = GameSession::new_without_world(Vec3::new(1.0, 2.0, 3.0));
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        let id = game
            .spawn_entity(EntityKind::Villager, Vec3::new(2.0, 1.0, 2.0))
            .unwrap();
        game.register_villager(
            &registry,
            id,
            Profession::Farmer,
            VillagerHome {
                home: Vec3::new(2.0, 1.0, 2.0),
                workstation: Vec3::new(3.0, 1.0, 3.0),
                gathering_point: Vec3::new(4.0, 1.0, 4.0),
            },
        )
        .unwrap();

        let log = ContentKey::new("rustoria:log").unwrap();
        let bread = ContentKey::new("rustoria:bread").unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(log.clone(), 3, &content.items)
            .unwrap();
        game.offer_villager_quest(id).unwrap();
        game.interact_villager(&registry, id, InteractionKind::AcceptQuest, false)
            .unwrap();
        game.complete_villager_quest(id, &content.items).unwrap();

        let entity_state = game.encode_entity_state().unwrap();
        let villager_state = game.encode_villager_state().unwrap();
        let saved_inventory = game.content_inventory().unwrap().clone();

        let mut restored = GameSession::new_without_world(Vec3::new(1.0, 2.0, 3.0));
        restored
            .activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        restored.restore_entity_state(&entity_state).unwrap();
        restored
            .restore_villager_state(&villager_state, &registry)
            .unwrap();
        restored.restore_content_inventory(saved_inventory);
        assert!(!restored.villager_interaction_state(id).unwrap().3);
        assert_eq!(restored.content_inventory().unwrap().item_count(&log), 0);
        assert_eq!(restored.content_inventory().unwrap().item_count(&bread), 2);

        // Even if the player later acquires more logs, a restored completed quest
        // cannot consume them or issue the reward a second time.
        restored
            .content_inventory_mut()
            .unwrap()
            .insert_registered(log.clone(), 3, &content.items)
            .unwrap();
        let before_duplicate_attempt = restored.content_inventory().unwrap().clone();
        assert!(restored
            .complete_villager_quest(id, &content.items)
            .is_err());
        assert_eq!(
            restored.content_inventory().unwrap(),
            &before_duplicate_attempt
        );
        assert_eq!(restored.content_inventory().unwrap().item_count(&bread), 2);
    }

    #[test]
    fn villager_delivery_quest_keeps_inventory_and_state_when_items_are_missing() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let registry = rustoria_content_registry::villages::base_game_village_registry();
        let mut game = GameSession::new_without_world(Vec3::new(1.0, 2.0, 3.0));
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        let id = game
            .spawn_entity(EntityKind::Villager, Vec3::new(2.0, 1.0, 2.0))
            .unwrap();
        game.register_villager(
            &registry,
            id,
            Profession::Farmer,
            VillagerHome {
                home: Vec3::new(2.0, 1.0, 2.0),
                workstation: Vec3::new(3.0, 1.0, 3.0),
                gathering_point: Vec3::new(4.0, 1.0, 4.0),
            },
        )
        .unwrap();
        let log = ContentKey::new("rustoria:log").unwrap();
        game.content_inventory_mut()
            .unwrap()
            .insert_registered(log.clone(), 2, &content.items)
            .unwrap();
        game.offer_villager_quest(id).unwrap();
        game.interact_villager(&registry, id, InteractionKind::AcceptQuest, false)
            .unwrap();
        let before = game.content_inventory().unwrap().clone();

        assert_eq!(
            game.complete_villager_quest(id, &content.items),
            Err(VillagerQuestError::InsufficientItems)
        );
        assert_eq!(game.content_inventory().unwrap(), &before);
        assert!(game.villager_interaction_state(id).unwrap().3);
    }

    #[test]
    fn villager_delivery_quest_does_not_consume_items_if_reward_cannot_fit() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let registry = rustoria_content_registry::villages::base_game_village_registry();
        let mut game = GameSession::new_without_world(Vec3::new(1.0, 2.0, 3.0));
        game.activate_content_inventory(&content.blocks, &content.items)
            .unwrap();
        let id = game
            .spawn_entity(EntityKind::Villager, Vec3::new(2.0, 1.0, 2.0))
            .unwrap();
        game.register_villager(
            &registry,
            id,
            Profession::Farmer,
            VillagerHome {
                home: Vec3::new(2.0, 1.0, 2.0),
                workstation: Vec3::new(3.0, 1.0, 3.0),
                gathering_point: Vec3::new(4.0, 1.0, 4.0),
            },
        )
        .unwrap();
        let log = ContentKey::new("rustoria:log").unwrap();
        let full = std::array::from_fn(|_| {
            Some(CraftingStack {
                item: log.clone(),
                count: 64,
            })
        });
        let inventory = ContentInventory::from_snapshot(full, 0, &content.items).unwrap();
        game.restore_content_inventory(inventory.clone());
        game.offer_villager_quest(id).unwrap();
        game.interact_villager(&registry, id, InteractionKind::AcceptQuest, false)
            .unwrap();

        assert_eq!(
            game.complete_villager_quest(id, &content.items),
            Err(VillagerQuestError::RewardCapacity)
        );
        assert_eq!(game.content_inventory().unwrap(), &inventory);
        assert!(game.villager_interaction_state(id).unwrap().3);
    }

    #[test]
    fn session_villager_state_round_trip_restores_agent_and_relationship() {
        let registry = rustoria_content_registry::villages::base_game_village_registry();
        let mut source = session();
        let id = source
            .spawn_entity(EntityKind::Villager, Vec3::new(4.0, 1.0, 4.0))
            .unwrap();
        source
            .register_villager(
                &registry,
                id,
                Profession::Farmer,
                VillagerHome {
                    home: Vec3::new(2.0, 1.0, 2.0),
                    workstation: Vec3::new(8.0, 1.0, 8.0),
                    gathering_point: Vec3::new(6.0, 1.0, 6.0),
                },
            )
            .unwrap();
        source
            .interact_villager(&registry, id, InteractionKind::Gift, false)
            .unwrap();
        let entities = source.encode_entity_state().unwrap();
        let villagers = source.encode_villager_state().unwrap();

        let mut restored = session();
        restored.restore_entity_state(&entities).unwrap();
        restored
            .restore_villager_state(&villagers, &registry)
            .unwrap();
        assert_eq!(
            restored.villagers.interaction_state(id),
            Some((
                rustoria_content_registry::villages::VillagerActivity::Idle,
                5,
                1,
                false
            ))
        );
        assert_eq!(restored.villagers.len(), 1);
    }

    #[test]
    fn invalid_villager_restore_keeps_existing_manager_unchanged() {
        let registry = rustoria_content_registry::villages::base_game_village_registry();
        let mut game = session();
        let id = game
            .spawn_entity(EntityKind::Villager, Vec3::new(1.0, 1.0, 1.0))
            .unwrap();
        game.register_villager(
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
        let before = game.villagers.len();
        assert!(matches!(
            game.restore_villager_state(b"bad", &registry),
            Err(EntitySaveError::InvalidHeader)
        ));
        assert_eq!(game.villagers.len(), before);
    }

    #[test]
    fn session_entity_state_round_trip_restores_population_and_rejects_partial_state() {
        let mut source = session();
        let id = source
            .spawn_entity(EntityKind::Sheep, Vec3::new(6.0, 1.0, 6.0))
            .unwrap();
        source.entities_mut().damage_entity(id, 2);
        let payload = source.encode_entity_state().unwrap();

        let mut destination = session();
        destination
            .spawn_entity(EntityKind::Zombie, Vec3::new(7.0, 1.0, 7.0))
            .unwrap();
        destination.restore_entity_state(&payload).unwrap();
        let restored: Vec<_> = destination.entities().snapshots().collect();
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].id, id);
        assert_eq!(restored[0].kind, EntityKind::Sheep);
        assert_eq!(restored[0].health, EntityKind::Sheep.max_health() - 2);

        let before = restored;
        assert_eq!(
            destination.restore_entity_state(&payload[..payload.len() - 1]),
            Err(EntitySaveError::InvalidLength)
        );
        assert_eq!(
            destination.entities().snapshots().collect::<Vec<_>>(),
            before
        );
    }
    #[test]
    fn game_session_stamps_village_chunks_and_activates_population_only_after_completion() {
        let registry = rustoria_content_registry::villages::base_game_village_registry();
        let terrain = rustoria_world::TerrainGenerator::with_config(
            0xBEEF,
            rustoria_world::TerrainConfig {
                base_height: 64,
                amplitude: 0,
                cell_size: 24,
            },
        )
        .unwrap();
        let plan =
            crate::structure_placement::plan_village_region_from_terrain(&registry, &terrain, 0, 0)
                .unwrap();
        let positions = crate::structure_placement::village_plan_chunk_positions(&plan).unwrap();
        let mut world = World::new();
        for position in &positions {
            world.insert_chunk(Chunk::new(*position));
        }
        let mut session = GameSession::new(World::new(), Vec3::default());
        assert_eq!(
            session.spawn_village_population(&registry, &plan),
            Err(VillagerRuntimeError::VillageRegionIncomplete)
        );
        for position in positions {
            session
                .stamp_village_chunk_in_world(&mut world, &plan, position)
                .unwrap();
        }
        let ids = session.spawn_village_population(&registry, &plan).unwrap();
        assert_eq!(ids.len(), plan.villagers.len());
        assert_eq!(
            session.spawn_village_population(&registry, &plan),
            Err(VillagerRuntimeError::AlreadyRegistered)
        );
    }
}
