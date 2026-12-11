//! Owned world-session lifecycle over the generation snapshot persistence API.
//!
//! This is a synchronous core API. Android UI threading, autosave scheduling,
//! and worker queues remain responsibilities of a later application layer.

use crate::{
    commit_snapshot, item_definition, item_for_block, load_snapshot_for_manifest, Block,
    BlockEditError, BlockEditOutcome, Chunk, ChunkPosition, CraftingError, GenerationWorldStorage,
    InventoryError, ItemId, ItemStack, LightBlockProperties, PlayerInventory, SnapshotBuildError,
    SnapshotCommitError, SnapshotLoadError, World, WorldFile, WorldLightingReport, WorldManifest,
    WorldManifestError, WorldMetadata, WorldPersistenceError, WorldRules, WorldSnapshot,
    WorldStorage, CHUNK_HEIGHT, MAX_SNAPSHOT_CHUNKS, MAX_WORLD_GENERATION,
};

/// Errors returned by manifest-first open and legacy import.
#[derive(Debug, PartialEq)]
pub enum WorldSessionOpenError<E> {
    Transaction(E),
    Manifest(WorldManifestError),
    SnapshotLoad(SnapshotLoadError<E>),
    LegacyLoad(WorldPersistenceError<E>),
}

#[derive(Debug, PartialEq)]
pub enum WorldSessionError<E> {
    Closed,
    StaleSaveSnapshot,
    GenerationExhausted,
    MissingCommittedManifest,
    Manifest(WorldManifestError),
    SnapshotBuild(SnapshotBuildError),
    SnapshotCommit(SnapshotCommitError<E>),
    SnapshotLoad(SnapshotLoadError<E>),
    WorldEdit(BlockEditError),
    Inventory(InventoryError),
    Crafting(CraftingError),
    NotFood { item: ItemId },
    HungerFull,
    Movement(crate::PlayerMovementError),
    Raycast(crate::BlockRaycastError),
    PlayerState(crate::PlayerStateError),
    WorldEditNotAllowed,
    HardcoreModeImmutable,
    HardcoreProgressionLocked,
    BlockNotPlaceable { item: ItemId },
    BlockHasNoItem { block: Block },
    InventoryFull,
    NoBlockToBreak,
    NoTargetBlock,
    TargetCellNotEmpty,
    PlacementIntersectsPlayer,
    PlayerStillAlive,
    NotCreativeMode,
}

/// Owns metadata, loaded chunks, and the last committed generation for one world.
#[derive(Debug)]
pub struct WorldSession {
    metadata: WorldMetadata,
    world: World,
    committed_generation: u64,
    snapshot_dirty: bool,
    session_revision: u64,
    closed: bool,
}

/// Immutable save payload captured on the world-session owner thread.
/// It owns all bytes and can be committed by a background storage worker.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldSaveSnapshot {
    pub generation: u64,
    pub session_revision: u64,
    pub chunk_revisions: Vec<(ChunkPosition, u64)>,
    pub snapshot: WorldSnapshot,
}

impl WorldSession {
    fn mark_snapshot_dirty(&mut self) {
        self.snapshot_dirty = true;
        self.session_revision = self.session_revision.saturating_add(1);
    }

    /// Starts a new unsaved world. The first successful save commits generation 1.
    pub fn create(metadata: WorldMetadata) -> Self {
        Self {
            metadata,
            world: World::new(),
            committed_generation: 0,
            snapshot_dirty: true,
            session_revision: 0,
            closed: false,
        }
    }

    /// Opens the committed generation when a manifest exists; otherwise
    /// imports the legacy per-file world. A present but invalid manifest is
    /// always a hard error and never falls back to legacy files.
    ///
    /// The generation storage transaction lock encloses manifest inspection
    /// and either load path. Implementations used here must make that lock
    /// world-scoped and shared by both storage traits.
    pub fn open<S>(
        storage: &mut S,
    ) -> Result<Self, WorldSessionOpenError<<S as GenerationWorldStorage>::Error>>
    where
        S: GenerationWorldStorage + WorldStorage<Error = <S as GenerationWorldStorage>::Error>,
    {
        let opened = GenerationWorldStorage::with_transaction(storage, |storage| {
            let manifest_bytes = storage
                .read_committed_manifest()
                .map_err(WorldSessionOpenError::Transaction)?;
            if let Some(manifest_bytes) = manifest_bytes {
                let manifest = WorldManifest::from_bytes(&manifest_bytes)
                    .map_err(WorldSessionOpenError::Manifest)?;
                let (metadata, chunks) = load_snapshot_for_manifest(storage, &manifest)
                    .map_err(WorldSessionOpenError::SnapshotLoad)?;
                let mut world = World::with_capacity(chunks.len());
                for chunk in chunks {
                    world.insert_chunk(chunk);
                }
                Ok(Self {
                    metadata,
                    world,
                    committed_generation: manifest.generation(),
                    snapshot_dirty: false,
                    session_revision: 0,
                    closed: false,
                })
            } else {
                let (metadata, world) = crate::persistence::load_world_inner(storage)
                    .map_err(WorldSessionOpenError::LegacyLoad)?;
                Ok(Self {
                    metadata,
                    world,
                    committed_generation: 0,
                    snapshot_dirty: true,
                    session_revision: 0,
                    closed: false,
                })
            }
        });
        match opened {
            Ok(result) => result,
            Err(error) => Err(WorldSessionOpenError::Transaction(error)),
        }
    }

    /// Opens a committed/legacy world, or creates an unsaved session when
    /// the selected storage folder contains no world metadata at all.
    ///
    /// Existing malformed manifests and metadata are errors; they are never
    /// treated as an empty folder and never overwritten by this operation.
    pub fn open_or_create<S>(
        storage: &mut S,
        seed: u64,
    ) -> Result<Self, WorldSessionOpenError<<S as GenerationWorldStorage>::Error>>
    where
        S: GenerationWorldStorage + WorldStorage<Error = <S as GenerationWorldStorage>::Error>,
    {
        let opened = GenerationWorldStorage::with_transaction(storage, |storage| {
            let manifest_bytes = storage
                .read_committed_manifest()
                .map_err(WorldSessionOpenError::Transaction)?;
            if let Some(manifest_bytes) = manifest_bytes {
                let manifest = WorldManifest::from_bytes(&manifest_bytes)
                    .map_err(WorldSessionOpenError::Manifest)?;
                let (metadata, chunks) = load_snapshot_for_manifest(storage, &manifest)
                    .map_err(WorldSessionOpenError::SnapshotLoad)?;
                let mut world = World::with_capacity(chunks.len());
                for chunk in chunks {
                    world.insert_chunk(chunk);
                }
                return Ok(Self {
                    metadata,
                    world,
                    committed_generation: manifest.generation(),
                    snapshot_dirty: false,
                    session_revision: 0,
                    closed: false,
                });
            }

            let legacy_metadata = storage
                .read(WorldFile::Metadata)
                .map_err(WorldSessionOpenError::Transaction)?;
            let legacy_chunks = storage
                .list_chunks()
                .map_err(WorldSessionOpenError::Transaction)?;
            if legacy_metadata.is_some() || !legacy_chunks.is_empty() {
                let (metadata, world) = crate::persistence::load_world_inner(storage)
                    .map_err(WorldSessionOpenError::LegacyLoad)?;
                Ok(Self {
                    metadata,
                    world,
                    committed_generation: 0,
                    snapshot_dirty: true,
                    session_revision: 0,
                    closed: false,
                })
            } else {
                Ok(Self::create(WorldMetadata::default_for_seed(seed)))
            }
        });
        match opened {
            Ok(result) => result,
            Err(error) => Err(WorldSessionOpenError::Transaction(error)),
        }
    }

    /// Opens only the generation referenced by the committed manifest.
    pub fn load<S: GenerationWorldStorage>(
        storage: &mut S,
    ) -> Result<Self, WorldSessionError<S::Error>> {
        let manifest_bytes = storage
            .read_committed_manifest()
            .map_err(|error| WorldSessionError::SnapshotLoad(SnapshotLoadError::Storage(error)))?
            .ok_or(WorldSessionError::MissingCommittedManifest)?;
        let manifest =
            WorldManifest::from_bytes(&manifest_bytes).map_err(WorldSessionError::Manifest)?;
        let (metadata, chunks) = load_snapshot_for_manifest(storage, &manifest)
            .map_err(WorldSessionError::SnapshotLoad)?;

        let mut world = World::with_capacity(chunks.len());
        for chunk in chunks {
            world.insert_chunk(chunk);
        }
        Ok(Self {
            metadata,
            world,
            committed_generation: manifest.generation(),
            snapshot_dirty: false,
            session_revision: 0,
            closed: false,
        })
    }

    pub const fn metadata(&self) -> WorldMetadata {
        self.metadata
    }

    /// Replaces generation metadata while preserving the current in-memory world.
    pub fn set_metadata(&mut self, metadata: WorldMetadata) {
        self.metadata = metadata;
    }

    pub const fn player_state(&self) -> crate::PlayerState {
        self.metadata.player_state()
    }

    pub const fn inventory(&self) -> PlayerInventory {
        self.metadata.inventory()
    }

    pub const fn rules(&self) -> WorldRules {
        self.metadata.rules()
    }

    pub fn set_player_state(
        &mut self,
        player_state: crate::PlayerState,
    ) -> Result<(), WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        let previous = self.metadata.player_state();
        if previous == player_state {
            return Ok(());
        }
        let mut rules = self.metadata.rules();
        if rules.is_progression_locked() && player_state.is_alive() {
            return Err(WorldSessionError::HardcoreProgressionLocked);
        }
        if previous.is_alive() && !player_state.is_alive() {
            rules.record_player_death();
        }
        self.metadata.set_player_state(player_state);
        self.metadata.set_rules(rules);
        self.mark_snapshot_dirty();
        Ok(())
    }

    pub fn set_inventory(
        &mut self,
        inventory: PlayerInventory,
    ) -> Result<(), WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        if self.metadata.rules().is_progression_locked() && self.metadata.inventory() != inventory {
            return Err(WorldSessionError::HardcoreProgressionLocked);
        }
        if self.metadata.inventory() != inventory {
            self.metadata.set_inventory(inventory);
            self.mark_snapshot_dirty();
        }
        Ok(())
    }

    /// Replaces non-Hardcore rules while preserving the world's original
    /// Hardcore choice and any already-recorded Hardcore death lock.
    pub fn set_world_rules(&mut self, rules: WorldRules) -> Result<(), WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        let current = self.metadata.rules();
        if current.is_hardcore() != rules.is_hardcore() {
            return Err(WorldSessionError::HardcoreModeImmutable);
        }
        if current.is_progression_locked() && !rules.is_progression_locked() {
            return Err(WorldSessionError::HardcoreProgressionLocked);
        }
        if current != rules {
            self.metadata.set_rules(rules);
            self.mark_snapshot_dirty();
        }
        Ok(())
    }

    /// Applies a player damage event and commits its resulting health/Hardcore
    /// state with the next world snapshot.
    pub fn apply_player_damage(
        &mut self,
        requested_milli: u16,
        kind: crate::DamageKind,
    ) -> Result<crate::DamageOutcome, WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        let mut player_state = self.metadata.player_state();
        let mut rules = self.metadata.rules();
        let outcome = player_state.apply_damage(requested_milli, kind, &mut rules);
        if player_state != self.metadata.player_state() || rules != self.metadata.rules() {
            self.metadata.set_player_state(player_state);
            self.metadata.set_rules(rules);
            self.mark_snapshot_dirty();
        }
        Ok(outcome)
    }

    pub const fn committed_generation(&self) -> u64 {
        self.committed_generation
    }

    pub const fn is_closed(&self) -> bool {
        self.closed
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    /// Reads authoritative light without exposing mutable world ownership.
    pub fn light_at_world(&self, x: i32, y: usize, z: i32) -> Option<crate::WorldLightSample> {
        self.world.light_at_world(x, y, z)
    }

    /// Rebuilds the loaded world's built-in light model and marks the
    /// generation snapshot dirty only when persisted light data changed.
    pub fn rebuild_lighting(&mut self) -> Result<WorldLightingReport, WorldSessionError<()>> {
        self.rebuild_lighting_with(LightBlockProperties::for_builtin_block)
    }

    /// Registry-aware lighting entry point for engine/content integration.
    pub fn rebuild_lighting_with<F>(
        &mut self,
        properties: F,
    ) -> Result<WorldLightingReport, WorldSessionError<()>>
    where
        F: Fn(Block) -> LightBlockProperties + Copy,
    {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        let report = self.world.rebuild_lighting_with(properties);
        if report.changed_chunks > 0 {
            self.mark_snapshot_dirty();
        }
        Ok(report)
    }

    /// Advances revision-safe incremental lighting without exposing partial
    /// channels to readers or persistence.
    pub fn step_incremental_lighting<F>(
        &mut self,
        budget: usize,
        properties: F,
    ) -> Result<crate::WorldLightingStepReport, WorldSessionError<()>>
    where
        F: Fn(Block) -> LightBlockProperties + Copy,
    {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        let report = self.world.step_incremental_lighting(budget, properties);
        if report.complete && !report.changed_positions.is_empty() {
            self.mark_snapshot_dirty();
        }
        Ok(report)
    }

    pub fn dirty_chunk_count(&self) -> usize {
        self.world.dirty_chunk_count()
    }

    /// Acknowledges a chunk revision after a durable per-file legacy write.
    /// The generation snapshot remains dirty so a later manifest commit still
    /// captures the complete authoritative world and gameplay metadata.
    pub fn mark_chunk_saved(&mut self, position: ChunkPosition, revision: u64) -> bool {
        let Some(chunk) = self.world.get_chunk_mut(position) else {
            return false;
        };
        chunk.mark_saved(revision)
    }

    /// Compatibility path for existing per-file storage integrations.
    ///
    /// This does not replace the generation-manifest save API. Any successful
    /// legacy chunk write keeps the complete generation snapshot dirty, so the
    /// next normal save still publishes one consistent world generation.
    pub fn save_dirty_chunks_legacy<S: WorldStorage>(
        &mut self,
        storage: &mut S,
    ) -> Result<usize, WorldPersistenceError<S::Error>> {
        let dirty_before = self.world.dirty_chunk_count();
        let result = crate::save_dirty_chunks(storage, &mut self.world);
        if self.world.dirty_chunk_count() < dirty_before {
            self.mark_snapshot_dirty();
        }
        result
    }

    pub fn is_dirty(&self) -> bool {
        self.snapshot_dirty || self.world.dirty_chunk_count() > 0
    }

    /// Installs a fully decoded committed world into a newly created session.
    /// This is reserved for the native runtime restore path; existing session
    /// contents are never overwritten.
    pub fn restore_world(&mut self, world: World) -> bool {
        if self.closed || self.world.chunk_count() != 0 || world.chunk_count() > MAX_SNAPSHOT_CHUNKS
        {
            return false;
        }
        self.world = world;
        self.mark_snapshot_dirty();
        true
    }

    pub fn insert_chunk(&mut self, chunk: Chunk) -> Result<(), WorldSessionError<()>> {
        self.insert_chunk_with_impact(chunk).map(|_| ())
    }

    /// Inserts authoritative chunk data and reports the mesh invalidation work
    /// caused by the topology change.
    pub fn insert_chunk_with_impact(
        &mut self,
        chunk: Chunk,
    ) -> Result<crate::ChunkTopologyImpact, WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        let position = chunk.position();
        if self.world.get_chunk(position).is_none()
            && self.world.chunk_count() >= MAX_SNAPSHOT_CHUNKS
        {
            return Err(WorldSessionError::SnapshotBuild(
                SnapshotBuildError::TooManyChunks {
                    found: self.world.chunk_count().saturating_add(1),
                    maximum: MAX_SNAPSHOT_CHUNKS,
                },
            ));
        }
        let (_, impact) = self.world.insert_chunk_with_impact(chunk);
        self.mark_snapshot_dirty();
        Ok(impact)
    }

    pub fn remove_chunk(
        &mut self,
        position: ChunkPosition,
    ) -> Result<Option<Chunk>, WorldSessionError<()>> {
        self.remove_chunk_with_impact(position)
            .map(|(removed, _)| removed)
    }

    /// Removes authoritative chunk data and reports which remaining neighbors
    /// must rebuild their boundary meshes.
    pub fn remove_chunk_with_impact(
        &mut self,
        position: ChunkPosition,
    ) -> Result<(Option<Chunk>, crate::ChunkTopologyImpact), WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        let (removed, impact) = self.world.remove_chunk_with_impact(position);
        if removed.is_some() {
            self.mark_snapshot_dirty();
        }
        Ok((removed, impact))
    }

    pub fn edit_block(
        &mut self,
        x: i32,
        y: usize,
        z: i32,
        block: Block,
    ) -> Result<BlockEditOutcome, WorldSessionError<()>> {
        self.edit_block_with_impact(x, y, z, block)
            .map(|result| result.outcome)
    }

    /// Edits authoritative world data and returns the exact mesh invalidation
    /// impact for the changed chunk and any loaded boundary neighbors.
    pub fn edit_block_with_impact(
        &mut self,
        x: i32,
        y: usize,
        z: i32,
        block: Block,
    ) -> Result<crate::BlockEditResult, WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        let result = self
            .world
            .set_block_with_impact(x, y, z, block)
            .map_err(WorldSessionError::WorldEdit)?;
        if matches!(result.outcome, BlockEditOutcome::Changed { .. }) {
            self.mark_snapshot_dirty();
        }
        Ok(result)
    }

    /// Inserts a stack into the persistent inventory and returns any remainder.
    pub fn insert_items(&mut self, stack: ItemStack) -> Result<ItemStack, WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        if self.metadata.rules().is_progression_locked() {
            return Err(WorldSessionError::HardcoreProgressionLocked);
        }
        let mut inventory = self.metadata.inventory();
        let before = inventory;
        let remainder = inventory
            .insert(stack)
            .map_err(WorldSessionError::Inventory)?;
        if inventory != before {
            self.metadata.set_inventory(inventory);
            self.mark_snapshot_dirty();
        }
        Ok(remainder)
    }

    /// Removes up to count items from a persistent inventory slot.
    pub fn take_inventory_items(
        &mut self,
        slot: usize,
        count: u8,
    ) -> Result<ItemStack, WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        if self.metadata.rules().is_progression_locked() {
            return Err(WorldSessionError::HardcoreProgressionLocked);
        }
        let mut inventory = self.metadata.inventory();
        let removed = inventory
            .take(slot, count)
            .map_err(WorldSessionError::Inventory)?;
        if !removed.is_empty() {
            self.metadata.set_inventory(inventory);
            self.mark_snapshot_dirty();
        }
        Ok(removed)
    }

    /// Swaps two persistent inventory slots, including hotbar/main-inventory moves.
    pub fn swap_inventory_slots(
        &mut self,
        first: usize,
        second: usize,
    ) -> Result<(), WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        if self.metadata.rules().is_progression_locked() {
            return Err(WorldSessionError::HardcoreProgressionLocked);
        }
        let mut inventory = self.metadata.inventory();
        inventory
            .swap(first, second)
            .map_err(WorldSessionError::Inventory)?;
        if inventory != self.metadata.inventory() {
            self.metadata.set_inventory(inventory);
            self.mark_snapshot_dirty();
        }
        Ok(())
    }

    /// Selects one of the nine hotbar slots and persists the selection.
    pub fn select_hotbar_slot(&mut self, slot: u8) -> Result<(), WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        let mut player_state = self.metadata.player_state();
        player_state
            .select_hotbar_slot(slot)
            .map_err(WorldSessionError::PlayerState)?;
        self.set_player_state(player_state)
    }

    /// Adds a registered item stack through the Creative catalogue path.
    /// Inventory capacity remains fixed and any remainder is returned.
    pub fn creative_grant_stack(
        &mut self,
        stack: ItemStack,
    ) -> Result<ItemStack, WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        if self.metadata.rules().game_mode() != crate::GameMode::Creative {
            return Err(WorldSessionError::NotCreativeMode);
        }
        self.insert_items(stack)
    }

    /// Respawns a dead non-Hardcore player at the supplied world position.
    /// Inventory is preserved until death-drop entities are implemented.
    pub fn respawn_player(&mut self, position: [f32; 3]) -> Result<(), WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        if !self.metadata.rules().can_respawn() {
            return Err(WorldSessionError::HardcoreProgressionLocked);
        }
        let mut player_state = self.metadata.player_state();
        if player_state.is_alive() {
            return Err(WorldSessionError::PlayerStillAlive);
        }
        player_state
            .respawn(position)
            .map_err(WorldSessionError::PlayerState)?;
        self.metadata.set_player_state(player_state);
        self.mark_snapshot_dirty();
        Ok(())
    }

    /// Targets the first loaded solid block from the player's eye position.
    /// Camera direction is supplied by the input/render layer; reach is fixed at 5 blocks.
    pub fn target_block(
        &self,
        direction: [f32; 3],
    ) -> Result<Option<crate::BlockRaycastHit>, WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        let position = self.metadata.player_state().position();
        self.world
            .raycast(
                [position[0], position[1] + 1.62, position[2]],
                direction,
                5.0,
            )
            .map_err(WorldSessionError::Raycast)
    }

    /// Breaks the block currently targeted by the player's view direction.
    pub fn break_targeted_block(
        &mut self,
        direction: [f32; 3],
    ) -> Result<BlockEditOutcome, WorldSessionError<()>> {
        let hit = self
            .target_block(direction)?
            .ok_or(WorldSessionError::NoTargetBlock)?;
        self.break_block_to_inventory(
            hit.block_position[0],
            hit.block_position[1] as usize,
            hit.block_position[2],
        )
    }

    /// Places the selected inventory block in the air cell adjacent to the hit.
    pub fn place_targeted_block(
        &mut self,
        slot: usize,
        direction: [f32; 3],
    ) -> Result<BlockEditOutcome, WorldSessionError<()>> {
        let hit = self
            .target_block(direction)?
            .ok_or(WorldSessionError::NoTargetBlock)?;
        let adjacent = hit
            .adjacent_position
            .ok_or(WorldSessionError::NoTargetBlock)?;
        if adjacent[1] < 0
            || self
                .world
                .get_block(adjacent[0], adjacent[1] as usize, adjacent[2])
                != Some(Block::AIR)
        {
            return Err(WorldSessionError::TargetCellNotEmpty);
        }
        self.place_block_from_inventory(slot, adjacent[0], adjacent[1] as usize, adjacent[2])
    }

    /// Places the block selected in the player's hotbar into the targeted air cell.
    pub fn place_selected_block(
        &mut self,
        direction: [f32; 3],
    ) -> Result<BlockEditOutcome, WorldSessionError<()>> {
        let slot = usize::from(self.metadata.player_state().selected_hotbar_slot());
        self.place_targeted_block(slot, direction)
    }

    /// Eats one item from the currently selected hotbar slot.
    pub fn consume_selected_food(&mut self) -> Result<(), WorldSessionError<()>> {
        let slot = usize::from(self.metadata.player_state().selected_hotbar_slot());
        self.consume_food_from_slot(slot)
    }

    /// Eats one registered food item from an inventory slot.
    /// The item is consumed only when the player can gain hunger.
    pub fn consume_food_from_slot(&mut self, slot: usize) -> Result<(), WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        if self.metadata.rules().is_progression_locked() {
            return Err(WorldSessionError::HardcoreProgressionLocked);
        }
        let mut inventory = self.metadata.inventory();
        let stack = inventory.get(slot).ok_or(WorldSessionError::Inventory(
            InventoryError::SlotOutOfRange { slot },
        ))?;
        let food = crate::food_definition(stack.item)
            .ok_or(WorldSessionError::NotFood { item: stack.item })?;
        let mut player_state = self.metadata.player_state();
        if !player_state.restore_food(food.hunger_restore, food.saturation_restore_milli) {
            return Err(WorldSessionError::HungerFull);
        }
        inventory
            .take(slot, 1)
            .map_err(WorldSessionError::Inventory)?;
        self.metadata.set_inventory(inventory);
        self.metadata.set_player_state(player_state);
        self.mark_snapshot_dirty();
        Ok(())
    }

    /// Crafts one registered recipe and commits ingredient/output changes together.
    pub fn craft_recipe(
        &mut self,
        recipe: crate::RecipeId,
    ) -> Result<ItemStack, WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        if self.metadata.rules().is_progression_locked() {
            return Err(WorldSessionError::HardcoreProgressionLocked);
        }
        let mut inventory = self.metadata.inventory();
        let output =
            crate::craft_once(&mut inventory, recipe).map_err(WorldSessionError::Crafting)?;
        self.metadata.set_inventory(inventory);
        self.mark_snapshot_dirty();
        Ok(output)
    }

    /// Advances the session-owned player against loaded world blocks and marks
    /// the save generation dirty when position or velocity changes.
    pub fn step_player_movement(
        &mut self,
        input: crate::PlayerMovementInput,
        delta_seconds: f32,
    ) -> Result<crate::PlayerMovementOutcome, WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        let previous = self.metadata.player_state();
        let mut player_state = previous;
        let outcome = player_state
            .step_movement(
                input,
                delta_seconds,
                &self.world,
                crate::PlayerMovementConfig::default(),
            )
            .map_err(WorldSessionError::Movement)?;
        let rules = self.metadata.rules();
        if rules.difficulty_capabilities().hunger_enabled
            && !rules.game_mode().capabilities().invulnerable
        {
            let horizontal_distance = (outcome.displacement[0] * outcome.displacement[0]
                + outcome.displacement[2] * outcome.displacement[2])
                .sqrt();
            let movement_cost = (horizontal_distance * 10.0).round() as u16;
            let jump_cost = if input.jump && outcome.displacement[1] > 0.0 {
                200
            } else {
                0
            };
            player_state.apply_exhaustion(movement_cost.saturating_add(jump_cost));
        }
        if player_state != previous {
            self.metadata.set_player_state(player_state);
            self.mark_snapshot_dirty();
        }
        Ok(outcome)
    }

    /// Places a block from the session-owned inventory.
    /// Survival consumes one item only after a successful edit; Creative does
    /// not consume it. The session owns both inventory and world rules.
    pub fn place_block_from_inventory(
        &mut self,
        slot: usize,
        x: i32,
        y: usize,
        z: i32,
    ) -> Result<BlockEditOutcome, WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        let rules = self.metadata.rules();
        if !rules.can_edit_world() {
            return Err(WorldSessionError::WorldEditNotAllowed);
        }
        let mut inventory = self.metadata.inventory();
        let stack = inventory.get(slot).ok_or(WorldSessionError::Inventory(
            InventoryError::SlotOutOfRange { slot },
        ))?;
        let block = item_definition(stack.item)
            .and_then(|definition| definition.block)
            .filter(|block| !block.is_air())
            .ok_or(WorldSessionError::BlockNotPlaceable { item: stack.item })?;
        if block_intersects_player(
            x,
            y,
            z,
            self.metadata.player_state().position(),
            crate::PlayerMovementConfig::default(),
        ) {
            return Err(WorldSessionError::PlacementIntersectsPlayer);
        }
        let creative = rules.game_mode().capabilities().unlimited_inventory;
        if !creative {
            inventory
                .take(slot, 1)
                .map_err(WorldSessionError::Inventory)?;
        }

        let outcome = self.edit_block(x, y, z, block)?;
        if matches!(outcome, BlockEditOutcome::Changed { .. }) && !creative {
            self.metadata.set_inventory(inventory);
            self.mark_snapshot_dirty();
        }
        Ok(outcome)
    }

    /// Breaks a loaded non-air block and stores its registered drop in the
    /// session-owned inventory. A full inventory leaves the block untouched.
    /// Creative removes blocks without generating a drop.
    pub fn break_block_to_inventory(
        &mut self,
        x: i32,
        y: usize,
        z: i32,
    ) -> Result<BlockEditOutcome, WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        let rules = self.metadata.rules();
        if !rules.can_edit_world() {
            return Err(WorldSessionError::WorldEditNotAllowed);
        }
        let position = ChunkPosition::from_block(x, z);
        if self.world.get_chunk(position).is_none() {
            return Err(WorldSessionError::WorldEdit(BlockEditError::MissingChunk {
                position,
            }));
        }
        if y >= CHUNK_HEIGHT {
            return Err(WorldSessionError::WorldEdit(BlockEditError::YOutOfBounds {
                y,
            }));
        }
        let block = self
            .world
            .get_block(x, y, z)
            .ok_or(WorldSessionError::NoBlockToBreak)?;
        if block.is_air() {
            return Err(WorldSessionError::NoBlockToBreak);
        }

        let creative = rules.game_mode().capabilities().unlimited_inventory;
        let mut inventory = self.metadata.inventory();
        if !creative {
            let item = item_for_block(block).ok_or(WorldSessionError::BlockHasNoItem { block })?;
            let drop = ItemStack::new(item, 1).map_err(|source| {
                WorldSessionError::Inventory(InventoryError::InvalidStack {
                    slot: crate::PLAYER_INVENTORY_SLOTS,
                    source,
                })
            })?;
            let remainder = inventory
                .insert(drop)
                .map_err(WorldSessionError::Inventory)?;
            if !remainder.is_empty() {
                return Err(WorldSessionError::InventoryFull);
            }
            if block == Block::OAK_LEAVES && oak_leaf_drops_apple(self.metadata.seed, x, y, z) {
                let apple = ItemStack::new(ItemId::APPLE, 1).map_err(|source| {
                    WorldSessionError::Inventory(InventoryError::InvalidStack {
                        slot: crate::PLAYER_INVENTORY_SLOTS,
                        source,
                    })
                })?;
                let remainder = inventory
                    .insert(apple)
                    .map_err(WorldSessionError::Inventory)?;
                if !remainder.is_empty() {
                    return Err(WorldSessionError::InventoryFull);
                }
            }
        }

        let outcome = self.edit_block(x, y, z, Block::AIR)?;
        if matches!(outcome, BlockEditOutcome::Changed { .. }) && !creative {
            self.metadata.set_inventory(inventory);
            self.mark_snapshot_dirty();
        }
        Ok(outcome)
    }

    /// Captures a complete immutable save payload for background persistence.
    /// A clean, already-committed session returns None.
    pub fn prepare_save_snapshot(
        &self,
    ) -> Result<Option<WorldSaveSnapshot>, WorldSessionError<()>> {
        if self.closed {
            return Err(WorldSessionError::Closed);
        }
        if self.committed_generation > 0
            && !self.snapshot_dirty
            && self.world.dirty_chunk_count() == 0
        {
            return Ok(None);
        }
        if self.world.chunk_count() > MAX_SNAPSHOT_CHUNKS {
            return Err(WorldSessionError::SnapshotBuild(
                SnapshotBuildError::TooManyChunks {
                    found: self.world.chunk_count(),
                    maximum: MAX_SNAPSHOT_CHUNKS,
                },
            ));
        }
        let generation = self
            .committed_generation
            .checked_add(1)
            .filter(|value| *value <= MAX_WORLD_GENERATION)
            .ok_or(WorldSessionError::GenerationExhausted)?;
        let chunk_revisions = self
            .world
            .chunk_positions()
            .into_iter()
            .filter_map(|position| {
                self.world
                    .get_chunk(position)
                    .map(|chunk| (position, chunk.revision()))
            })
            .collect();
        let snapshot = WorldSnapshot::from_world(&self.metadata, &self.world)
            .map_err(WorldSessionError::SnapshotBuild)?;
        Ok(Some(WorldSaveSnapshot {
            generation,
            session_revision: self.session_revision,
            chunk_revisions,
            snapshot,
        }))
    }

    /// Acknowledges a committed snapshot. Stale completions are rejected, and
    /// mutations made after capture remain dirty for the next generation.
    pub fn acknowledge_saved_snapshot(&mut self, saved: &WorldSaveSnapshot) -> bool {
        if self.closed || saved.generation != self.committed_generation.saturating_add(1) {
            return false;
        }
        for (position, revision) in &saved.chunk_revisions {
            if *revision > 0 {
                if let Some(chunk) = self.world.get_chunk_mut(*position) {
                    let _ = chunk.mark_saved(*revision);
                }
            }
        }
        self.committed_generation = saved.generation;
        self.snapshot_dirty = self.session_revision != saved.session_revision;
        true
    }

    /// Commits a complete immutable generation and acknowledges chunks only after
    /// the manifest commit succeeds. A failed commit leaves all dirty revisions dirty.
    pub fn save<S: GenerationWorldStorage>(
        &mut self,
        storage: &mut S,
    ) -> Result<u64, WorldSessionError<S::Error>> {
        let Some(saved) = self.prepare_save_snapshot().map_err(|error| match error {
            WorldSessionError::Closed => WorldSessionError::Closed,
            WorldSessionError::GenerationExhausted => WorldSessionError::GenerationExhausted,
            WorldSessionError::SnapshotBuild(error) => WorldSessionError::SnapshotBuild(error),
            _ => WorldSessionError::StaleSaveSnapshot,
        })?
        else {
            return Ok(self.committed_generation);
        };
        commit_snapshot(storage, saved.generation, &saved.snapshot)
            .map_err(WorldSessionError::SnapshotCommit)?;
        if !self.acknowledge_saved_snapshot(&saved) {
            return Err(WorldSessionError::StaleSaveSnapshot);
        }
        Ok(saved.generation)
    }

    /// Saves pending edits first. On failure the session remains open and retryable.
    pub fn close<S: GenerationWorldStorage>(
        &mut self,
        storage: &mut S,
    ) -> Result<u64, WorldSessionError<S::Error>> {
        if self.closed {
            return Ok(self.committed_generation);
        }
        let generation = self.save(storage)?;
        self.closed = true;
        Ok(generation)
    }
}

fn block_intersects_player(
    block_x: i32,
    block_y: usize,
    block_z: i32,
    player_position: [f32; 3],
    config: crate::PlayerMovementConfig,
) -> bool {
    let block_min = [block_x as f32, block_y as f32, block_z as f32];
    let block_max = [block_min[0] + 1.0, block_min[1] + 1.0, block_min[2] + 1.0];
    let player_min = [
        player_position[0] - config.player_radius,
        player_position[1],
        player_position[2] - config.player_radius,
    ];
    let player_max = [
        player_position[0] + config.player_radius,
        player_position[1] + config.player_height,
        player_position[2] + config.player_radius,
    ];
    (0..3).all(|axis| block_min[axis] < player_max[axis] && block_max[axis] > player_min[axis])
}

fn oak_leaf_drops_apple(seed: u64, x: i32, y: usize, z: i32) -> bool {
    let mixed = seed
        ^ u64::from(x as u32).wrapping_mul(0xD6E8_FEB8_6659_FD93)
        ^ (y as u64).wrapping_mul(0xA5A3_56E4_27F8_862B)
        ^ u64::from(z as u32).wrapping_mul(0x9E37_79B1_85EB_CA87);
    let mut value = mixed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((value ^ (value >> 31)) & 0x0F) == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TerrainConfig, WorldFile, WorldManifest};
    use std::collections::HashMap;

    #[derive(Default)]
    struct MemoryStorage {
        manifest: Option<Vec<u8>>,
        metadata: HashMap<u64, Vec<u8>>,
        chunks: HashMap<(u64, ChunkPosition), Vec<u8>>,
        players: HashMap<u64, Vec<u8>>,
        legacy_metadata: Option<Vec<u8>>,
        legacy_chunks: HashMap<ChunkPosition, Vec<u8>>,
        fail_commit: bool,
    }

    impl WorldStorage for MemoryStorage {
        type Error = &'static str;

        fn read(&mut self, file: WorldFile) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(match file {
                WorldFile::Metadata => self.legacy_metadata.clone(),
                WorldFile::Chunk(position) => self.legacy_chunks.get(&position).cloned(),
            })
        }

        fn write_atomic(&mut self, file: WorldFile, bytes: &[u8]) -> Result<(), Self::Error> {
            match file {
                WorldFile::Metadata => self.legacy_metadata = Some(bytes.to_vec()),
                WorldFile::Chunk(position) => {
                    self.legacy_chunks.insert(position, bytes.to_vec());
                }
            }
            Ok(())
        }

        fn list_chunks(&mut self) -> Result<Vec<ChunkPosition>, Self::Error> {
            Ok(self.legacy_chunks.keys().copied().collect())
        }
    }

    impl GenerationWorldStorage for MemoryStorage {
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
            if self.fail_commit {
                return Err("injected manifest failure");
            }
            self.manifest = Some(bytes.to_vec());
            Ok(())
        }
    }

    fn metadata() -> WorldMetadata {
        WorldMetadata::new(123, TerrainConfig::default()).unwrap()
    }

    #[test]
    fn open_or_create_initializes_only_a_completely_empty_world_folder() {
        let mut storage = MemoryStorage::default();
        let session = WorldSession::open_or_create(&mut storage, 777).unwrap();

        assert_eq!(session.metadata().seed, 777);
        assert_eq!(session.committed_generation(), 0);
        assert!(session.is_dirty());
        assert!(storage.manifest.is_none());
        assert!(storage.legacy_metadata.is_none());
    }

    #[test]
    fn open_or_create_reopens_committed_world_instead_of_using_new_seed() {
        let mut storage = MemoryStorage::default();
        let mut original = session_with_edited_chunk();
        original.close(&mut storage).unwrap();

        let reopened = WorldSession::open_or_create(&mut storage, 999).unwrap();
        assert_eq!(reopened.metadata().seed, 123);
        assert_eq!(reopened.world().get_block(-1, 3, 33), Some(Block::STONE));
        assert_eq!(reopened.committed_generation(), 1);
        assert!(!reopened.is_dirty());
    }

    #[test]
    fn open_or_create_never_replaces_a_corrupt_existing_manifest() {
        let corrupt = b"not-a-valid-world-manifest".to_vec();
        let mut storage = MemoryStorage {
            manifest: Some(corrupt.clone()),
            ..MemoryStorage::default()
        };

        assert!(matches!(
            WorldSession::open_or_create(&mut storage, 999),
            Err(WorldSessionOpenError::Manifest(_))
        ));
        assert_eq!(storage.manifest, Some(corrupt));
        assert!(storage.legacy_metadata.is_none());
    }

    #[test]
    fn open_or_create_imports_legacy_world_data_instead_of_starting_empty() {
        let position = ChunkPosition { x: 3, z: -2 };
        let mut chunk = Chunk::new(position);
        assert!(chunk.set(2, 11, 7, Block::STONE));
        let mut storage = MemoryStorage {
            legacy_metadata: Some(metadata().to_bytes().to_vec()),
            ..MemoryStorage::default()
        };
        storage.legacy_chunks.insert(position, chunk.to_bytes());

        let imported = WorldSession::open_or_create(&mut storage, 999).unwrap();
        assert_eq!(imported.metadata().seed, 123);
        assert_eq!(imported.world().get_block(50, 11, -25), Some(Block::STONE));
        assert!(imported.is_dirty());
        assert_eq!(imported.committed_generation(), 0);
    }

    #[test]
    fn open_or_create_rejects_orphaned_legacy_chunks_without_metadata() {
        let position = ChunkPosition { x: 1, z: 1 };
        let mut storage = MemoryStorage::default();
        storage
            .legacy_chunks
            .insert(position, Chunk::new(position).to_bytes());

        assert!(matches!(
            WorldSession::open_or_create(&mut storage, 999),
            Err(WorldSessionOpenError::LegacyLoad(_))
        ));
        assert!(storage.manifest.is_none());
        assert!(storage.legacy_metadata.is_none());
        assert!(storage.legacy_chunks.contains_key(&position));
    }

    #[test]
    fn open_or_create_rejects_corrupt_legacy_metadata_without_replacing_it() {
        let corrupt = b"corrupt legacy metadata".to_vec();
        let mut storage = MemoryStorage {
            legacy_metadata: Some(corrupt.clone()),
            ..MemoryStorage::default()
        };

        assert!(matches!(
            WorldSession::open_or_create(&mut storage, 999),
            Err(WorldSessionOpenError::LegacyLoad(_))
        ));
        assert_eq!(storage.legacy_metadata, Some(corrupt));
        assert!(storage.manifest.is_none());
    }

    fn session_with_edited_chunk() -> WorldSession {
        let mut session = WorldSession::create(metadata());
        let position = ChunkPosition { x: -1, z: 2 };
        session.insert_chunk(Chunk::new(position)).unwrap();
        session.edit_block(-1, 3, 33, Block::STONE).unwrap();
        session
    }

    #[test]
    fn async_snapshot_ack_keeps_mutations_after_capture_dirty_for_follow_up() {
        let mut session = session_with_edited_chunk();
        let saved = session.prepare_save_snapshot().unwrap().unwrap();
        assert_eq!(saved.generation, 1);

        // Simulate gameplay continuing while the immutable bytes are on a
        // background storage worker.
        session.edit_block(-1, 3, 33, Block::DIRT).unwrap();
        let mut storage = MemoryStorage::default();
        crate::commit_snapshot(&mut storage, saved.generation, &saved.snapshot).unwrap();

        assert!(session.acknowledge_saved_snapshot(&saved));
        assert_eq!(session.committed_generation(), 1);
        assert!(
            session.is_dirty(),
            "post-capture gameplay must remain dirty"
        );

        assert_eq!(session.save(&mut storage), Ok(2));
        let reopened = WorldSession::open(&mut storage).unwrap();
        assert_eq!(reopened.world().get_block(-1, 3, 33), Some(Block::DIRT));
        assert!(!reopened.is_dirty());
    }

    #[test]
    fn async_snapshot_ack_rejects_duplicate_or_out_of_order_completion() {
        let mut session = session_with_edited_chunk();
        let saved = session.prepare_save_snapshot().unwrap().unwrap();
        let mut storage = MemoryStorage::default();
        crate::commit_snapshot(&mut storage, saved.generation, &saved.snapshot).unwrap();

        assert!(session.acknowledge_saved_snapshot(&saved));
        assert!(!session.acknowledge_saved_snapshot(&saved));
        assert_eq!(session.committed_generation(), 1);
    }

    #[test]
    fn chunk_insert_and_remove_report_topology_impacts() {
        let mut session = WorldSession::create(metadata());
        let first = ChunkPosition { x: 0, z: 0 };
        let neighbor = ChunkPosition { x: 1, z: 0 };

        let first_impact = session.insert_chunk_with_impact(Chunk::new(first)).unwrap();
        assert_eq!(first_impact.chunk_to_build, Some(first));
        assert_eq!(first_impact.neighbors_to_remesh, [None; 4]);

        let neighbor_impact = session
            .insert_chunk_with_impact(Chunk::new(neighbor))
            .unwrap();
        assert_eq!(neighbor_impact.chunk_to_build, Some(neighbor));
        assert!(neighbor_impact.neighbors_to_remesh.contains(&Some(first)));

        let (removed, removal_impact) = session.remove_chunk_with_impact(first).unwrap();
        assert!(removed.is_some());
        assert_eq!(removal_impact.chunk_to_build, None);
        assert!(removal_impact.neighbors_to_remesh.contains(&Some(neighbor)));
    }

    #[test]
    fn block_edit_reports_mesh_impact_from_the_authoritative_session() {
        let mut session = WorldSession::create(metadata());
        let edited = ChunkPosition { x: 0, z: 0 };
        let neighbor = ChunkPosition { x: 1, z: 0 };
        session.insert_chunk(Chunk::new(edited)).unwrap();
        session.insert_chunk(Chunk::new(neighbor)).unwrap();

        let result = session
            .edit_block_with_impact(15, 3, 0, Block::STONE)
            .unwrap();
        assert!(matches!(
            result.outcome,
            BlockEditOutcome::Changed {
                previous: Block::AIR,
                current: Block::STONE,
                ..
            }
        ));
        assert_eq!(result.impact.changed_chunk, Some(edited));
        assert!(result
            .impact
            .neighbor_chunks_to_remesh
            .contains(&Some(neighbor)));
        assert_eq!(session.world().get_block(15, 3, 0), Some(Block::STONE));
        assert!(session.is_dirty());

        let unchanged = session
            .edit_block_with_impact(15, 3, 0, Block::STONE)
            .unwrap();
        assert_eq!(
            unchanged.outcome,
            BlockEditOutcome::Unchanged {
                block: Block::STONE
            }
        );
        assert_eq!(unchanged.impact.changed_chunk, None);
    }

    #[test]
    fn session_rejects_new_chunks_after_full_snapshot_limit() {
        let mut session = WorldSession::create(metadata());
        for x in 0..MAX_SNAPSHOT_CHUNKS {
            session
                .insert_chunk(Chunk::new(ChunkPosition { x: x as i32, z: 0 }))
                .unwrap();
        }
        let extra = ChunkPosition {
            x: MAX_SNAPSHOT_CHUNKS as i32,
            z: 0,
        };
        assert!(matches!(
            session.insert_chunk(Chunk::new(extra)),
            Err(WorldSessionError::SnapshotBuild(
                SnapshotBuildError::TooManyChunks { found, maximum }
            )) if found == MAX_SNAPSHOT_CHUNKS + 1 && maximum == MAX_SNAPSHOT_CHUNKS
        ));
        assert_eq!(session.world().chunk_count(), MAX_SNAPSHOT_CHUNKS);
    }

    #[test]
    fn open_imports_legacy_only_when_manifest_is_absent_and_commits_generation_one() {
        let position = ChunkPosition { x: -2, z: 4 };
        let mut legacy_chunk = Chunk::new(position);
        assert!(legacy_chunk.set(1, 3, 2, Block::STONE));
        let legacy_chunk_bytes = legacy_chunk.to_bytes().to_vec();
        let legacy_metadata_bytes = metadata().to_bytes().to_vec();
        let mut storage = MemoryStorage {
            legacy_metadata: Some(legacy_metadata_bytes.clone()),
            legacy_chunks: HashMap::from([(position, legacy_chunk_bytes.clone())]),
            ..MemoryStorage::default()
        };

        let mut imported = WorldSession::open(&mut storage).unwrap();
        assert_eq!(imported.committed_generation(), 0);
        assert!(imported.is_dirty());
        assert_eq!(imported.world().get_block(-31, 3, 66), Some(Block::STONE));

        assert_eq!(imported.save(&mut storage), Ok(1));
        assert_eq!(imported.committed_generation(), 1);
        assert_eq!(storage.legacy_metadata, Some(legacy_metadata_bytes));
        assert_eq!(
            storage.legacy_chunks.get(&position),
            Some(&legacy_chunk_bytes)
        );

        let reopened = WorldSession::open(&mut storage).unwrap();
        assert_eq!(reopened.committed_generation(), 1);
        assert_eq!(reopened.world().get_block(-31, 3, 66), Some(Block::STONE));
    }

    #[test]
    fn open_prefers_manifest_and_never_falls_back_when_manifest_is_corrupt() {
        let mut storage = MemoryStorage::default();
        let mut session = session_with_edited_chunk();
        session.save(&mut storage).unwrap();

        // Add a valid but unrelated legacy world; a present manifest remains
        // authoritative and must never silently select this fallback.
        let legacy_position = ChunkPosition { x: 8, z: 8 };
        let legacy_chunk = Chunk::new(legacy_position);
        storage.legacy_metadata = Some(metadata().to_bytes().to_vec());
        storage
            .legacy_chunks
            .insert(legacy_position, legacy_chunk.to_bytes().to_vec());

        let reopened = WorldSession::open(&mut storage).unwrap();
        assert_eq!(reopened.committed_generation(), 1);
        assert_eq!(reopened.world().get_block(-1, 3, 33), Some(Block::STONE));
        assert!(reopened.world().get_chunk(legacy_position).is_none());

        storage.manifest = Some(vec![0xFF, 0x00, 0xA5]);
        assert!(matches!(
            WorldSession::open(&mut storage),
            Err(WorldSessionOpenError::Manifest(_))
        ));
    }

    #[test]
    fn create_save_close_and_reopen_restores_world_data() {
        let mut storage = MemoryStorage::default();
        let mut session = session_with_edited_chunk();
        assert_eq!(session.dirty_chunk_count(), 1);
        assert_eq!(session.save(&mut storage), Ok(1));
        assert_eq!(session.dirty_chunk_count(), 0);
        assert_eq!(session.close(&mut storage), Ok(1));
        assert!(session.is_closed());

        let reopened = WorldSession::load(&mut storage).unwrap();
        assert_eq!(reopened.committed_generation(), 1);
        assert_eq!(reopened.metadata(), metadata());
        assert_eq!(reopened.world().get_block(-1, 3, 33), Some(Block::STONE));
        assert_eq!(reopened.dirty_chunk_count(), 0);
    }

    #[test]
    fn failed_save_keeps_session_open_and_chunks_dirty() {
        let mut storage = MemoryStorage {
            fail_commit: true,
            ..MemoryStorage::default()
        };
        let mut session = session_with_edited_chunk();
        assert!(matches!(
            session.save(&mut storage),
            Err(WorldSessionError::SnapshotCommit(
                SnapshotCommitError::Storage("injected manifest failure")
            ))
        ));
        assert_eq!(session.committed_generation(), 0);
        assert_eq!(session.dirty_chunk_count(), 1);
        assert!(!session.is_closed());
    }

    #[test]
    fn failed_close_is_retryable_and_does_not_close_session() {
        let mut storage = MemoryStorage {
            fail_commit: true,
            ..MemoryStorage::default()
        };
        let mut session = session_with_edited_chunk();
        assert!(session.close(&mut storage).is_err());
        assert!(!session.is_closed());
        storage.fail_commit = false;
        assert_eq!(session.close(&mut storage), Ok(1));
        assert!(session.is_closed());
    }

    #[test]
    fn closed_session_rejects_edits_and_saves() {
        let mut storage = MemoryStorage::default();
        let mut session = session_with_edited_chunk();
        session.close(&mut storage).unwrap();
        assert_eq!(
            session.edit_block(-1, 3, 33, Block::DIRT),
            Err(WorldSessionError::Closed)
        );
        assert_eq!(session.save(&mut storage), Err(WorldSessionError::Closed));
    }

    #[test]
    fn clean_chunk_insertion_and_removal_are_persisted_as_new_generations() {
        let mut storage = MemoryStorage::default();
        let mut session = session_with_edited_chunk();
        assert_eq!(session.save(&mut storage), Ok(1));

        let added = ChunkPosition { x: 2, z: -3 };
        session.insert_chunk(Chunk::new(added)).unwrap();
        assert!(session.is_dirty());
        assert_eq!(session.save(&mut storage), Ok(2));

        let mut reopened = WorldSession::load(&mut storage).unwrap();
        assert!(reopened.world().get_chunk(added).is_some());
        assert!(reopened.remove_chunk(added).unwrap().is_some());
        assert_eq!(reopened.save(&mut storage), Ok(3));

        let final_session = WorldSession::load(&mut storage).unwrap();
        assert!(final_session.world().get_chunk(added).is_none());
        assert_eq!(final_session.world().chunk_count(), 1);
    }

    #[test]
    fn session_does_not_commit_an_empty_new_generation_when_already_clean() {
        let mut storage = MemoryStorage::default();
        let mut session = WorldSession::create(metadata());
        assert_eq!(session.save(&mut storage), Ok(1));
        assert_eq!(session.save(&mut storage), Ok(1));
        let manifest = WorldManifest::from_bytes(storage.manifest.as_ref().unwrap()).unwrap();
        assert_eq!(manifest.generation(), 1);
    }

    fn survival_metadata() -> WorldMetadata {
        WorldMetadata::new(123, TerrainConfig::default()).unwrap()
    }

    #[test]
    fn survival_block_placement_and_breaking_transfer_session_inventory() {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 0 }))
            .unwrap();
        let mut inventory = PlayerInventory::default();
        inventory
            .set(0, ItemStack::new(ItemId::STONE, 2).unwrap())
            .unwrap();
        session.set_inventory(inventory).unwrap();

        assert!(matches!(
            session.place_block_from_inventory(0, 1, 5, 1),
            Ok(BlockEditOutcome::Changed {
                current: Block::STONE,
                ..
            })
        ));
        assert_eq!(
            session.inventory().get(0),
            Some(ItemStack::new(ItemId::STONE, 1).unwrap())
        );

        assert!(matches!(
            session.break_block_to_inventory(1, 5, 1),
            Ok(BlockEditOutcome::Changed {
                current: Block::AIR,
                ..
            })
        ));
        assert_eq!(
            session.inventory().get(0),
            Some(ItemStack::new(ItemId::STONE, 2).unwrap())
        );
        assert_eq!(session.world().get_block(1, 5, 1), Some(Block::AIR));
    }

    #[test]
    fn full_inventory_prevents_block_break_without_mutating_either_side() {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 0 }))
            .unwrap();
        session.edit_block(1, 5, 1, Block::STONE).unwrap();
        let mut inventory = PlayerInventory::default();
        for slot in 0..crate::PLAYER_INVENTORY_SLOTS {
            inventory
                .set(slot, ItemStack::new(ItemId::STONE, 64).unwrap())
                .unwrap();
        }
        session.set_inventory(inventory).unwrap();

        assert_eq!(
            session.break_block_to_inventory(1, 5, 1),
            Err(WorldSessionError::InventoryFull)
        );
        assert_eq!(session.inventory(), inventory);
        assert_eq!(session.world().get_block(1, 5, 1), Some(Block::STONE));
    }

    #[test]
    fn creative_block_edits_do_not_consume_or_drop_inventory_items() {
        let rules =
            WorldRules::new(crate::GameMode::Creative, crate::Difficulty::Normal, false).unwrap();
        let metadata = WorldMetadata::new_with_rules(123, TerrainConfig::default(), rules).unwrap();
        let mut session = WorldSession::create(metadata);
        session
            .insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 0 }))
            .unwrap();
        let mut inventory = PlayerInventory::default();
        inventory
            .set(0, ItemStack::new(ItemId::STONE, 1).unwrap())
            .unwrap();
        session.set_inventory(inventory).unwrap();

        session.place_block_from_inventory(0, 1, 5, 1).unwrap();
        assert_eq!(session.inventory(), inventory);
        session.break_block_to_inventory(1, 5, 1).unwrap();
        assert_eq!(session.inventory(), inventory);
        assert_eq!(session.world().get_block(1, 5, 1), Some(Block::AIR));
    }

    #[test]
    fn adventure_mode_cannot_place_or_break_blocks() {
        let rules =
            WorldRules::new(crate::GameMode::Adventure, crate::Difficulty::Normal, false).unwrap();
        let metadata = WorldMetadata::new_with_rules(123, TerrainConfig::default(), rules).unwrap();
        let mut session = WorldSession::create(metadata);
        session
            .insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 0 }))
            .unwrap();
        session.edit_block(1, 5, 1, Block::STONE).unwrap();
        let mut inventory = PlayerInventory::default();
        inventory
            .set(0, ItemStack::new(ItemId::STONE, 1).unwrap())
            .unwrap();
        session.set_inventory(inventory).unwrap();

        assert_eq!(
            session.place_block_from_inventory(0, 2, 5, 1),
            Err(WorldSessionError::WorldEditNotAllowed)
        );
        assert_eq!(
            session.break_block_to_inventory(1, 5, 1),
            Err(WorldSessionError::WorldEditNotAllowed)
        );
        assert_eq!(session.inventory(), inventory);
        assert_eq!(session.world().get_block(1, 5, 1), Some(Block::STONE));
    }

    #[test]
    fn player_state_inventory_difficulty_and_hardcore_lock_survive_save_and_reopen() {
        let rules =
            WorldRules::new(crate::GameMode::Survival, crate::Difficulty::Hard, true).unwrap();
        let metadata = WorldMetadata::new_with_rules(123, TerrainConfig::default(), rules).unwrap();
        let mut session = WorldSession::create(metadata);
        session
            .insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 0 }))
            .unwrap();

        let mut player = session.player_state();
        player.set_position([12.0, 72.5, -9.0]).unwrap();
        player.set_vitals(1_000, 20, 5_000).unwrap();
        session.set_player_state(player).unwrap();

        let mut inventory = PlayerInventory::default();
        inventory
            .set(0, ItemStack::new(ItemId::STONE, 23).unwrap())
            .unwrap();
        session.set_inventory(inventory).unwrap();

        let outcome = session
            .apply_player_damage(2_000, crate::DamageKind::Environmental)
            .unwrap();
        assert!(outcome.died);
        assert!(session.rules().is_progression_locked());
        assert!(session.is_dirty());

        let mut storage = MemoryStorage::default();
        assert_eq!(session.save(&mut storage), Ok(1));
        let reopened = WorldSession::load(&mut storage).unwrap();
        assert_eq!(reopened.player_state().position(), [12.0, 72.5, -9.0]);
        assert_eq!(reopened.player_state().health_milli(), 0);
        assert_eq!(
            reopened.inventory().get(0),
            Some(ItemStack::new(ItemId::STONE, 23).unwrap())
        );
        assert!(reopened.rules().is_progression_locked());
        assert_eq!(reopened.rules().game_mode(), crate::GameMode::Spectator);
        assert!(!reopened.rules().can_respawn());
    }

    #[test]
    fn hardcore_cannot_be_disabled_or_revived_after_death() {
        let rules =
            WorldRules::new(crate::GameMode::Survival, crate::Difficulty::Hard, true).unwrap();
        let metadata = WorldMetadata::new_with_rules(123, TerrainConfig::default(), rules).unwrap();
        let mut session = WorldSession::create(metadata);
        let mut player = session.player_state();
        player.set_vitals(0, 20, 5_000).unwrap();
        session.set_player_state(player).unwrap();

        let non_hardcore =
            WorldRules::new(crate::GameMode::Survival, crate::Difficulty::Normal, false).unwrap();
        assert_eq!(
            session.set_world_rules(non_hardcore),
            Err(WorldSessionError::HardcoreModeImmutable)
        );
        let mut revived = session.player_state();
        revived.set_vitals(20_000, 20, 5_000).unwrap();
        assert_eq!(
            session.set_player_state(revived),
            Err(WorldSessionError::HardcoreProgressionLocked)
        );
    }

    #[test]
    fn legacy_world_snapshot_migrates_to_persisted_player_profile_on_next_save() {
        let mut storage = MemoryStorage::default();
        let mut legacy_metadata = [0; crate::LEGACY_WORLD_METADATA_SIZE];
        legacy_metadata[0..4].copy_from_slice(b"RSTW");
        legacy_metadata[4..6].copy_from_slice(&1_u16.to_le_bytes());
        legacy_metadata[6..8].copy_from_slice(&1_u16.to_le_bytes());
        legacy_metadata[8..16].copy_from_slice(&123_u64.to_le_bytes());
        let terrain = TerrainConfig::default();
        legacy_metadata[16] = terrain.base_height;
        legacy_metadata[17] = terrain.amplitude;
        legacy_metadata[18] = terrain.cell_size;
        let position = ChunkPosition { x: 0, z: 0 };
        let snapshot = WorldSnapshot {
            metadata: legacy_metadata.to_vec(),
            chunks: vec![(position, Chunk::new(position).to_bytes())],
            player: None,
        };
        crate::commit_snapshot(&mut storage, 1, &snapshot).unwrap();

        let mut reopened = WorldSession::load(&mut storage).unwrap();
        assert_eq!(reopened.player_state(), crate::PlayerState::default());
        let mut inventory = PlayerInventory::default();
        inventory
            .set(0, ItemStack::new(ItemId::STONE, 11).unwrap())
            .unwrap();
        reopened.set_inventory(inventory).unwrap();
        assert_eq!(reopened.save(&mut storage), Ok(2));

        let final_session = WorldSession::load(&mut storage).unwrap();
        assert_eq!(final_session.inventory(), inventory);
        assert_eq!(final_session.player_state(), crate::PlayerState::default());
        assert_eq!(final_session.committed_generation(), 2);
    }

    fn session_with_flat_floor() -> WorldSession {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 0 }))
            .unwrap();
        for x in 1..=6 {
            for z in 1..=6 {
                session.edit_block(x, 4, z, Block::STONE).unwrap();
            }
        }
        let mut player = session.player_state();
        player.set_position([2.5, 5.0, 2.5]).unwrap();
        session.set_player_state(player).unwrap();
        session
    }

    #[test]
    fn player_movement_advances_on_loaded_floor_and_marks_world_dirty() {
        let mut session = session_with_flat_floor();
        let outcome = session
            .step_player_movement(
                crate::PlayerMovementInput {
                    strafe: 1.0,
                    forward: 0.0,
                    jump: false,
                },
                0.1,
            )
            .unwrap();

        assert!(outcome.displacement[0] > 0.3);
        assert!(outcome.grounded);
        assert!(session.player_state().position()[0] > 2.8);
        assert!(session.player_state().exhaustion_milli() > 0);
        assert!(session.is_dirty());
    }

    #[test]
    fn player_movement_respects_solid_wall_collision() {
        let mut session = session_with_flat_floor();
        session.edit_block(4, 5, 2, Block::STONE).unwrap();
        session.edit_block(4, 6, 2, Block::STONE).unwrap();
        let mut last = None;
        for _ in 0..8 {
            last = Some(
                session
                    .step_player_movement(
                        crate::PlayerMovementInput {
                            strafe: 1.0,
                            forward: 0.0,
                            jump: false,
                        },
                        0.1,
                    )
                    .unwrap(),
            );
        }
        assert!(session.player_state().position()[0] <= 3.71);
        assert!(last.unwrap().collided_horizontal);
    }

    #[test]
    fn gravity_lands_player_and_jump_moves_upward() {
        let mut session = session_with_flat_floor();
        let mut player = session.player_state();
        player.set_position([2.5, 8.0, 2.5]).unwrap();
        session.set_player_state(player).unwrap();

        let mut outcome = None;
        for _ in 0..40 {
            outcome = Some(
                session
                    .step_player_movement(crate::PlayerMovementInput::default(), 0.1)
                    .unwrap(),
            );
            if outcome.unwrap().grounded {
                break;
            }
        }
        assert!(outcome.unwrap().grounded);
        assert!((session.player_state().position()[1] - 5.0).abs() < 0.001);

        let jump = session
            .step_player_movement(
                crate::PlayerMovementInput {
                    jump: true,
                    ..crate::PlayerMovementInput::default()
                },
                0.1,
            )
            .unwrap();
        assert!(jump.displacement[1] > 0.3);
        assert!(!jump.grounded);
    }

    #[test]
    fn player_movement_rejects_invalid_delta_time() {
        let mut session = session_with_flat_floor();
        assert_eq!(
            session.step_player_movement(crate::PlayerMovementInput::default(), f32::NAN),
            Err(WorldSessionError::Movement(
                crate::PlayerMovementError::InvalidDeltaTime
            ))
        );
    }

    #[test]
    fn session_inventory_api_handles_partial_insert_take_swap_and_hotbar_selection() {
        let mut session = WorldSession::create(survival_metadata());
        let mut inventory = PlayerInventory::default();
        inventory
            .set(0, ItemStack::new(ItemId::STONE, 60).unwrap())
            .unwrap();
        session.set_inventory(inventory).unwrap();

        assert_eq!(
            session.insert_items(ItemStack::new(ItemId::STONE, 10).unwrap()),
            Ok(ItemStack::EMPTY)
        );
        assert_eq!(
            session.inventory().get(0),
            Some(ItemStack::new(ItemId::STONE, 64).unwrap())
        );
        assert_eq!(
            session.inventory().get(1),
            Some(ItemStack::new(ItemId::STONE, 6).unwrap())
        );
        assert_eq!(
            session.take_inventory_items(1, 2),
            Ok(ItemStack::new(ItemId::STONE, 2).unwrap())
        );
        session.swap_inventory_slots(1, 10).unwrap();
        session.select_hotbar_slot(8).unwrap();

        assert_eq!(session.player_state().selected_hotbar_slot(), 8);
        assert_eq!(
            session.inventory().get(10),
            Some(ItemStack::new(ItemId::STONE, 4).unwrap())
        );
    }

    #[test]
    fn hardcore_death_lock_blocks_inventory_mutations() {
        let rules =
            WorldRules::new(crate::GameMode::Survival, crate::Difficulty::Hard, true).unwrap();
        let metadata = WorldMetadata::new_with_rules(123, TerrainConfig::default(), rules).unwrap();
        let mut session = WorldSession::create(metadata);
        let mut player = session.player_state();
        player.set_vitals(0, 20, 5_000).unwrap();
        session.set_player_state(player).unwrap();

        assert_eq!(
            session.insert_items(ItemStack::new(ItemId::STONE, 1).unwrap()),
            Err(WorldSessionError::HardcoreProgressionLocked)
        );
        assert_eq!(
            session.take_inventory_items(0, 1),
            Err(WorldSessionError::HardcoreProgressionLocked)
        );
        assert_eq!(
            session.swap_inventory_slots(0, 1),
            Err(WorldSessionError::HardcoreProgressionLocked)
        );
    }

    #[test]
    fn session_crafting_updates_persistent_inventory_and_marks_dirty() {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_items(ItemStack::new(ItemId::OAK_LOG, 2).unwrap())
            .unwrap();

        assert_eq!(
            session.craft_recipe(crate::RecipeId::OAK_LOG_TO_PLANKS),
            Ok(ItemStack::new(ItemId::OAK_PLANKS, 4).unwrap())
        );
        assert_eq!(session.inventory().count_item(ItemId::OAK_LOG), 1);
        assert_eq!(session.inventory().count_item(ItemId::OAK_PLANKS), 4);
        assert!(session.is_dirty());
    }

    #[test]
    fn failed_session_crafting_does_not_consume_inventory() {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_items(ItemStack::new(ItemId::OAK_LOG, 1).unwrap())
            .unwrap();
        let before = session.inventory();

        assert_eq!(
            session.craft_recipe(crate::RecipeId::PLANKS_TO_STICKS),
            Err(WorldSessionError::Crafting(
                CraftingError::MissingIngredient {
                    item: ItemId::OAK_PLANKS,
                    required: 2,
                    available: 0,
                }
            ))
        );
        assert_eq!(session.inventory(), before);
    }

    #[test]
    fn hardcore_death_lock_blocks_crafting() {
        let rules =
            WorldRules::new(crate::GameMode::Survival, crate::Difficulty::Hard, true).unwrap();
        let metadata = WorldMetadata::new_with_rules(123, TerrainConfig::default(), rules).unwrap();
        let mut session = WorldSession::create(metadata);
        let mut player = session.player_state();
        player.set_vitals(0, 20, 5_000).unwrap();
        session.set_player_state(player).unwrap();

        assert_eq!(
            session.craft_recipe(crate::RecipeId::OAK_LOG_TO_PLANKS),
            Err(WorldSessionError::HardcoreProgressionLocked)
        );
    }

    #[test]
    fn crafted_items_survive_world_save_and_reopen() {
        let mut storage = MemoryStorage::default();
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_items(ItemStack::new(ItemId::OAK_LOG, 2).unwrap())
            .unwrap();
        session
            .craft_recipe(crate::RecipeId::OAK_LOG_TO_PLANKS)
            .unwrap();
        assert_eq!(session.save(&mut storage), Ok(1));

        let reopened = WorldSession::load(&mut storage).unwrap();
        assert_eq!(reopened.inventory().count_item(ItemId::OAK_LOG), 1);
        assert_eq!(reopened.inventory().count_item(ItemId::OAK_PLANKS), 4);
        assert!(!reopened.is_dirty());
    }

    #[test]
    fn peaceful_movement_does_not_accumulate_hunger_exhaustion() {
        let rules = WorldRules::new(
            crate::GameMode::Survival,
            crate::Difficulty::Peaceful,
            false,
        )
        .unwrap();
        let metadata = WorldMetadata::new_with_rules(123, TerrainConfig::default(), rules).unwrap();
        let mut session = WorldSession::create(metadata);
        session
            .insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 0 }))
            .unwrap();
        for x in 1..=6 {
            for z in 1..=6 {
                session.edit_block(x, 4, z, Block::STONE).unwrap();
            }
        }
        let mut player = session.player_state();
        player.set_position([2.5, 5.0, 2.5]).unwrap();
        session.set_player_state(player).unwrap();

        session
            .step_player_movement(
                crate::PlayerMovementInput {
                    strafe: 1.0,
                    ..crate::PlayerMovementInput::default()
                },
                0.1,
            )
            .unwrap();
        assert_eq!(session.player_state().exhaustion_milli(), 0);
        assert_eq!(session.player_state().hunger(), crate::MAX_HUNGER);
    }

    #[test]
    fn food_consumption_restores_vitals_and_persists_both_changes() {
        let mut storage = MemoryStorage::default();
        let mut session = WorldSession::create(survival_metadata());
        let mut player = session.player_state();
        player.set_vitals(20_000, 10, 1_000).unwrap();
        session.set_player_state(player).unwrap();
        session
            .insert_items(ItemStack::new(ItemId::APPLE, 2).unwrap())
            .unwrap();

        session.consume_food_from_slot(0).unwrap();
        assert_eq!(session.player_state().hunger(), 14);
        assert_eq!(session.player_state().saturation_milli(), 3_400);
        assert_eq!(session.inventory().count_item(ItemId::APPLE), 1);
        assert_eq!(session.save(&mut storage), Ok(1));

        let reopened = WorldSession::load(&mut storage).unwrap();
        assert_eq!(reopened.player_state().hunger(), 14);
        assert_eq!(reopened.player_state().saturation_milli(), 3_400);
        assert_eq!(reopened.inventory().count_item(ItemId::APPLE), 1);
    }

    #[test]
    fn full_hunger_does_not_consume_food() {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_items(ItemStack::new(ItemId::BREAD, 1).unwrap())
            .unwrap();
        let before = session.inventory();

        assert_eq!(
            session.consume_food_from_slot(0),
            Err(WorldSessionError::HungerFull)
        );
        assert_eq!(session.inventory(), before);
    }

    #[test]
    fn non_food_items_cannot_be_eaten() {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_items(ItemStack::new(ItemId::STONE, 1).unwrap())
            .unwrap();
        assert_eq!(
            session.consume_food_from_slot(0),
            Err(WorldSessionError::NotFood {
                item: ItemId::STONE
            })
        );
        assert_eq!(session.inventory().count_item(ItemId::STONE), 1);
    }

    #[test]
    fn breaking_generated_wood_blocks_returns_registered_inventory_items() {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 0 }))
            .unwrap();
        session.edit_block(1, 5, 1, Block::OAK_LOG).unwrap();
        session.edit_block(2, 5, 1, Block::OAK_LEAVES).unwrap();

        session.break_block_to_inventory(1, 5, 1).unwrap();
        session.break_block_to_inventory(2, 5, 1).unwrap();
        assert_eq!(session.inventory().count_item(ItemId::OAK_LOG), 1);
        assert_eq!(session.inventory().count_item(ItemId::OAK_LEAVES), 1);
    }

    #[test]
    fn oak_leaf_breaking_can_produce_a_seeded_apple_drop() {
        let seed = 123;
        let (x, z) = (0..10_000_i32)
            .map(|x| (x, 2))
            .find(|(x, z)| oak_leaf_drops_apple(seed, *x, 5, *z))
            .unwrap();
        let rules =
            WorldRules::new(crate::GameMode::Survival, crate::Difficulty::Normal, false).unwrap();
        let metadata =
            WorldMetadata::new_with_rules(seed, TerrainConfig::default(), rules).unwrap();
        let mut session = WorldSession::create(metadata);
        session
            .insert_chunk(Chunk::new(ChunkPosition::from_block(x, z)))
            .unwrap();
        session.edit_block(x, 5, z, Block::OAK_LEAVES).unwrap();

        session.break_block_to_inventory(x, 5, z).unwrap();
        assert_eq!(session.inventory().count_item(ItemId::OAK_LEAVES), 1);
        assert_eq!(session.inventory().count_item(ItemId::APPLE), 1);
    }

    #[test]
    fn full_inventory_rolls_back_leaf_and_apple_drops() {
        let seed = 123;
        let (x, z) = (0..10_000_i32)
            .map(|x| (x, 2))
            .find(|(x, z)| oak_leaf_drops_apple(seed, *x, 5, *z))
            .unwrap();
        let mut session =
            WorldSession::create(WorldMetadata::new(seed, TerrainConfig::default()).unwrap());
        session
            .insert_chunk(Chunk::new(ChunkPosition::from_block(x, z)))
            .unwrap();
        session.edit_block(x, 5, z, Block::OAK_LEAVES).unwrap();
        let mut inventory = PlayerInventory::default();
        for slot in 0..crate::PLAYER_INVENTORY_SLOTS {
            inventory
                .set(slot, ItemStack::new(ItemId::OAK_LEAVES, 64).unwrap())
                .unwrap();
        }
        inventory
            .set(0, ItemStack::new(ItemId::OAK_LEAVES, 63).unwrap())
            .unwrap();
        session.set_inventory(inventory).unwrap();

        assert_eq!(
            session.break_block_to_inventory(x, 5, z),
            Err(WorldSessionError::InventoryFull)
        );
        assert_eq!(session.inventory(), inventory);
        assert_eq!(session.world().get_block(x, 5, z), Some(Block::OAK_LEAVES));
    }

    #[test]
    fn player_ray_targets_and_breaks_blocks_with_five_block_reach() {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 0 }))
            .unwrap();
        let mut player = session.player_state();
        player.set_position([1.5, 4.0, 1.5]).unwrap();
        session.set_player_state(player).unwrap();
        session.edit_block(4, 5, 1, Block::STONE).unwrap();

        let hit = session.target_block([1.0, 0.0, 0.0]).unwrap().unwrap();
        assert_eq!(hit.block_position, [4, 5, 1]);
        assert_eq!(hit.adjacent_position, Some([3, 5, 1]));
        assert!(matches!(
            session.break_targeted_block([1.0, 0.0, 0.0]),
            Ok(BlockEditOutcome::Changed {
                previous: Block::STONE,
                current: Block::AIR,
                ..
            })
        ));
        assert_eq!(session.inventory().count_item(ItemId::STONE), 1);
    }

    #[test]
    fn player_ray_places_blocks_in_the_adjacent_air_cell() {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 0 }))
            .unwrap();
        let mut player = session.player_state();
        player.set_position([1.5, 4.0, 1.5]).unwrap();
        session.set_player_state(player).unwrap();
        session.edit_block(4, 5, 1, Block::STONE).unwrap();
        session
            .insert_items(ItemStack::new(ItemId::DIRT, 1).unwrap())
            .unwrap();

        assert!(matches!(
            session.place_targeted_block(0, [1.0, 0.0, 0.0]),
            Ok(BlockEditOutcome::Changed {
                current: Block::DIRT,
                ..
            })
        ));
        assert_eq!(session.world().get_block(3, 5, 1), Some(Block::DIRT));
        assert_eq!(session.inventory().count_item(ItemId::DIRT), 0);
    }

    #[test]
    fn player_ray_rejects_invalid_direction_and_out_of_reach_blocks() {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 0 }))
            .unwrap();
        let mut player = session.player_state();
        player.set_position([1.5, 4.0, 1.5]).unwrap();
        session.set_player_state(player).unwrap();
        session.edit_block(12, 5, 1, Block::STONE).unwrap();

        assert_eq!(
            session.target_block([0.0; 3]),
            Err(WorldSessionError::Raycast(
                crate::BlockRaycastError::ZeroDirection
            ))
        );
        assert_eq!(session.target_block([1.0, 0.0, 0.0]), Ok(None));
        assert_eq!(
            session.break_targeted_block([1.0, 0.0, 0.0]),
            Err(WorldSessionError::NoTargetBlock)
        );
    }

    #[test]
    fn block_placement_cannot_intersect_player_and_does_not_consume_item() {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 0 }))
            .unwrap();
        let mut player = session.player_state();
        player.set_position([1.5, 4.0, 1.5]).unwrap();
        session.set_player_state(player).unwrap();
        session
            .insert_items(ItemStack::new(ItemId::STONE, 1).unwrap())
            .unwrap();
        let before = session.inventory();

        assert_eq!(
            session.place_block_from_inventory(0, 1, 4, 1),
            Err(WorldSessionError::PlacementIntersectsPlayer)
        );
        assert_eq!(session.inventory(), before);
        assert_eq!(session.world().get_block(1, 4, 1), Some(Block::AIR));
    }

    #[test]
    fn non_hardcore_player_can_respawn_and_keep_inventory() {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_items(ItemStack::new(ItemId::STONE, 7).unwrap())
            .unwrap();
        let outcome = session
            .apply_player_damage(20_000, crate::DamageKind::Environmental)
            .unwrap();
        assert!(outcome.died);
        assert_eq!(session.respawn_player([8.5, 24.0, -3.5]), Ok(()));
        assert!(session.player_state().is_alive());
        assert_eq!(session.player_state().position(), [8.5, 24.0, -3.5]);
        assert_eq!(
            session.player_state().health_milli(),
            crate::MAX_HEALTH_MILLI
        );
        assert_eq!(session.inventory().count_item(ItemId::STONE), 7);
        assert!(session.is_dirty());

        let mut storage = MemoryStorage::default();
        assert_eq!(session.save(&mut storage), Ok(1));
        let reopened = WorldSession::load(&mut storage).unwrap();
        assert!(reopened.player_state().is_alive());
        assert_eq!(reopened.player_state().position(), [8.5, 24.0, -3.5]);
        assert_eq!(reopened.inventory().count_item(ItemId::STONE), 7);
    }

    #[test]
    fn respawn_rejects_living_players_and_hardcore_death_lock() {
        let mut normal = WorldSession::create(survival_metadata());
        assert_eq!(
            normal.respawn_player([1.0, 2.0, 3.0]),
            Err(WorldSessionError::PlayerStillAlive)
        );

        let rules =
            WorldRules::new(crate::GameMode::Survival, crate::Difficulty::Hard, true).unwrap();
        let metadata = WorldMetadata::new_with_rules(123, TerrainConfig::default(), rules).unwrap();
        let mut hardcore = WorldSession::create(metadata);
        hardcore
            .apply_player_damage(20_000, crate::DamageKind::Environmental)
            .unwrap();
        assert_eq!(
            hardcore.respawn_player([1.0, 2.0, 3.0]),
            Err(WorldSessionError::HardcoreProgressionLocked)
        );
    }

    #[test]
    fn creative_catalogue_grants_items_without_unbounded_inventory_growth() {
        let rules =
            WorldRules::new(crate::GameMode::Creative, crate::Difficulty::Normal, false).unwrap();
        let metadata = WorldMetadata::new_with_rules(77, TerrainConfig::default(), rules).unwrap();
        let mut creative = WorldSession::create(metadata);
        assert_eq!(
            creative.creative_grant_stack(ItemStack::new(ItemId::STONE, 32).unwrap()),
            Ok(ItemStack::EMPTY)
        );
        assert_eq!(creative.inventory().count_item(ItemId::STONE), 32);

        let mut survival = WorldSession::create(survival_metadata());
        assert_eq!(
            survival.creative_grant_stack(ItemStack::new(ItemId::STONE, 1).unwrap()),
            Err(WorldSessionError::NotCreativeMode)
        );
        assert_eq!(survival.inventory().count_item(ItemId::STONE), 0);
    }

    #[test]
    fn creative_catalogue_returns_remainder_when_inventory_is_full() {
        let rules =
            WorldRules::new(crate::GameMode::Creative, crate::Difficulty::Normal, false).unwrap();
        let metadata = WorldMetadata::new_with_rules(77, TerrainConfig::default(), rules).unwrap();
        let mut creative = WorldSession::create(metadata);
        let mut inventory = PlayerInventory::default();
        for slot in 0..crate::PLAYER_INVENTORY_SLOTS {
            inventory
                .set(slot, ItemStack::new(ItemId::STONE, 64).unwrap())
                .unwrap();
        }
        creative.set_inventory(inventory).unwrap();

        assert_eq!(
            creative.creative_grant_stack(ItemStack::new(ItemId::DIRT, 5).unwrap()),
            Ok(ItemStack::new(ItemId::DIRT, 5).unwrap())
        );
        assert_eq!(creative.inventory(), inventory);
    }

    #[test]
    fn targeted_placement_uses_the_selected_hotbar_slot() {
        let mut session = WorldSession::create(survival_metadata());
        session
            .insert_chunk(Chunk::new(ChunkPosition { x: 0, z: 0 }))
            .unwrap();
        let mut player = session.player_state();
        player.set_position([1.5, 4.0, 1.5]).unwrap();
        player.select_hotbar_slot(4).unwrap();
        session.set_player_state(player).unwrap();
        let mut inventory = PlayerInventory::default();
        inventory
            .set(4, ItemStack::new(ItemId::DIRT, 2).unwrap())
            .unwrap();
        session.set_inventory(inventory).unwrap();
        session.edit_block(4, 5, 1, Block::STONE).unwrap();

        session.place_selected_block([1.0, 0.0, 0.0]).unwrap();
        assert_eq!(session.world().get_block(3, 5, 1), Some(Block::DIRT));
        assert_eq!(
            session.inventory().get(4),
            Some(ItemStack::new(ItemId::DIRT, 1).unwrap())
        );
        assert_eq!(session.inventory().get(0), Some(ItemStack::EMPTY));
    }

    #[test]
    fn selected_hotbar_food_consumption_uses_the_selected_slot() {
        let mut session = WorldSession::create(survival_metadata());
        let mut player = session.player_state();
        player.set_vitals(20_000, 10, 1_000).unwrap();
        player.select_hotbar_slot(2).unwrap();
        session.set_player_state(player).unwrap();
        let mut inventory = PlayerInventory::default();
        inventory
            .set(2, ItemStack::new(ItemId::APPLE, 1).unwrap())
            .unwrap();
        session.set_inventory(inventory).unwrap();

        session.consume_selected_food().unwrap();
        assert_eq!(session.player_state().hunger(), 14);
        assert_eq!(session.inventory().count_item(ItemId::APPLE), 0);
    }
}
