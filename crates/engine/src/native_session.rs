//! Owner-thread terrain session facade for the future Android/JNI game loop.
//!
//! This type deliberately keeps the mutable world and TerrainRuntime inside
//! Rust. Android should pass camera/player chunk coordinates and consume
//! bounded packed-mesh uploads; it must not mirror world or meshing state.

use std::collections::{HashMap, VecDeque};

use crate::industry_runtime::{
    IndustrialError, IndustrialSimulation, MachineInstanceId, PowerEndpoint, PowerPoleId,
};
use rustoria_content_registry::entities::SpawnGroup;
use rustoria_content_registry::items::{
    ContentInventory, CraftingStack, CRAFTING_GRID_SLOTS, CRAFTING_INVENTORY_SLOTS,
};
use rustoria_content_registry::villages::{
    InteractionKind, VillagerAgeGroup, VillagerAppearance, VillagerGender, VillagerStyle,
};
use rustoria_content_registry::{BaseGameContent, BlockRegistry, ContentKey};
use rustoria_gameplay::controls::{
    HudActionState, TouchGestureAction, TouchGesturePolicy, TouchGestureTracker, TouchPointerSample,
};
use rustoria_gameplay::session::{
    AtomicSaveBuildError, CommittedSessionLoadError, GameSession, ProjectileFireRequest,
};
use rustoria_gameplay::structure_placement::{
    plan_structure_region_with_village_precedence, plan_village_region_from_terrain,
    StructurePlacement, StructureStampError, VillagePlacementPlan, VillageStampError,
};
use rustoria_gameplay::{
    EntityId, EntityKind, EntitySpawnError, GameFrameInput, GameFrameReport, GameplayController,
    NaturalSpawnBatchReport, NaturalSpawnCandidate, SurvivalSnapshot, SurvivalState, Vec3,
};
use rustoria_industry::{BlockLookup, BlockPos, HorizontalFacing, MachineKind, WireWorld};
use rustoria_world::{
    commit_next_snapshot, commit_snapshot, Block, BlockEditResult, ChunkPosition,
    GenerationWorldStorage, PlayerMovementInput, PlayerMovementOutcome, SaveFinishOutcome, SaveJob,
    SaveQueueError, SaveReason, SaveRequestOutcome, SnapshotCommitError, StreamingConfig,
    TerrainBiome, TerrainConfigError, TerrainGenerator, World, WorldManifest, WorldMetadata,
    WorldSaveKey, WorldSaveQueue, WorldSaveSnapshot, WorldSession, WorldSessionError,
    WorldSnapshot,
};

use crate::ui_presentation::{
    villager_activity_label, villager_profession_label, CraftingSelection, InventorySelection,
    InventoryTap, ItemBrowserState,
};
use crate::{
    FrameBudgetController, FrameMetrics, FrameTimeWindow, FrameWorkBudget, PerformanceSettings,
    TerrainEditError, TerrainMemoryStats, TerrainRuntime, TerrainTickReport,
};

/// Native mobile world-residency cap.
pub const MAX_MOBILE_LOADED_CHUNKS: usize = 96;
/// Hard upper bound for natural-spawn attempts accepted by one native batch.
pub const MAX_NATURAL_SPAWN_ATTEMPTS_PER_BATCH: usize = 32;
const NATURAL_SPAWN_INTERVAL_TICKS: u64 = 20;
const NATURAL_SPAWN_CHUNKS_PER_PASS: usize = 8;
const VILLAGER_RENDER_MAGIC: [u8; 4] = *b"RVSP";
const VILLAGER_RENDER_VERSION: u16 = 1;
const VILLAGER_RENDER_HEADER_BYTES: usize = 8;
const VILLAGER_RENDER_RECORD_BYTES: usize = 32;
const VILLAGER_RENDER_TRAILER_BYTES: usize = 8;
pub const MAX_VILLAGER_RENDER_SNAPSHOT_BYTES: usize = VILLAGER_RENDER_HEADER_BYTES
    + rustoria_gameplay::MAX_VILLAGER_AGENTS * VILLAGER_RENDER_RECORD_BYTES
    + VILLAGER_RENDER_TRAILER_BYTES;
pub use rustoria_renderer::{
    GpuMemoryBudget, GpuMemoryStats, MAX_GPU_MESH_BYTES, MAX_GPU_RESIDENT_CHUNKS,
    MAX_RETIRED_GPU_BUFFERS,
};
const MAX_PENDING_GPU_REMOVALS: usize = MAX_GPU_RESIDENT_CHUNKS;

/// One endpoint of a user-initiated inventory drag transaction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InventoryDragEndpoint {
    Inventory(usize),
    Crafting(usize),
}

/// Immutable payload and scheduler ticket for one background save.
#[derive(Debug)]
pub struct NativeSaveTicket {
    pub job: SaveJob,
    pub snapshot: WorldSaveSnapshot,
}

/// Failure while committing a built-in gameplay world/player snapshot.
#[derive(Debug, PartialEq)]
pub enum NativeGameplaySaveError<E> {
    Build(AtomicSaveBuildError),
    Commit(SnapshotCommitError<E>),
}

/// Failure while restoring a committed built-in gameplay session.
#[derive(Debug, PartialEq)]
pub enum NativeGameplayLoadError<E> {
    Load(CommittedSessionLoadError<E>),
    TerrainConfig(TerrainConfigError),
    Runtime(crate::TerrainRestoreError),
    MissingEmbeddedWorld,
}

/// One native world session. All methods require exclusive mutable access,
/// which makes the owning-thread rule explicit and avoids cross-thread world
/// mutation from Java or GLES callbacks.
pub struct NativeTerrainSession {
    runtime: TerrainRuntime,
    mesh_positions: Vec<ChunkPosition>,
    upload_cursor: usize,
    uploaded_mesh_revisions: HashMap<ChunkPosition, u64>,
    pending_mesh_uploads: HashMap<ChunkPosition, u64>,
    pending_gpu_removals: VecDeque<ChunkPosition>,
    frame_budget: FrameBudgetController,
    frame_metrics: FrameTimeWindow,
    last_streaming_tick_nanos: u64,
    save_queue: WorldSaveQueue,
    gameplay: GameplayController,
    gameplay_revision: u64,
    last_gameplay_tick: u64,
    last_gameplay_hotbar: usize,
    metadata: WorldMetadata,
    content: BaseGameContent,
    gpu_memory: GpuMemoryBudget,
    touch_gesture: TouchGestureTracker,
    hud_actions: HudActionState,
    inventory_selection: InventorySelection,
    crafting_selection: CraftingSelection,
    item_browser: ItemBrowserState,
    villager_panel_open: bool,
    active_village_region: Option<(i64, i64)>,
    active_village_plan: Option<VillagePlacementPlan>,
    active_structure_region: Option<(i64, i64)>,
    active_structure_plan: Option<StructurePlacement>,
    natural_spawn_chunk_cursor: usize,
    industrial: IndustrialSimulation,
}

struct NativeIndustrialBlockLookup<'a> {
    world: &'a World,
    blocks: &'a BlockRegistry,
}

impl BlockLookup for NativeIndustrialBlockLookup<'_> {
    fn block_key_at(&self, position: BlockPos) -> Option<&str> {
        let y = usize::try_from(position.y).ok()?;
        let block = self.world.get_block(position.x, y, position.z)?;
        self.blocks.key_for(block).map(ContentKey::as_str)
    }
}

impl WireWorld for NativeIndustrialBlockLookup<'_> {
    fn blocks_wire(&self, position: BlockPos) -> bool {
        let Ok(y) = usize::try_from(position.y) else {
            return true;
        };
        self.world
            .get_block(position.x, y, position.z)
            .map_or(true, |block| block.is_solid())
    }
}

/// Immutable gameplay snapshot captured on the native owner thread and committed by a worker.
#[derive(Debug)]
pub struct NativeGameplaySaveTicket {
    snapshot: WorldSnapshot,
    chunk_revisions: Vec<(ChunkPosition, u64)>,
    gameplay_revision: u64,
    committed_generation: Option<u64>,
}

impl NativeGameplaySaveTicket {
    pub fn snapshot(&self) -> &WorldSnapshot {
        &self.snapshot
    }

    pub fn mark_committed(&mut self, generation: u64) {
        self.committed_generation = Some(generation);
    }
}

impl NativeTerrainSession {
    /// Creates a bounded session using the engine's conservative mobile defaults.
    pub fn new(seed: u64) -> Self {
        let settings = PerformanceSettings::default();
        let config = StreamingConfig {
            view_distance_chunks: settings.render_distance_chunks,
            preload_margin_chunks: 1,
            max_loaded_chunks: MAX_MOBILE_LOADED_CHUNKS,
            max_generation_jobs: settings.generation_budget_per_tick,
        };
        let runtime = TerrainRuntime::new(seed, config, settings.mesh_budget_per_tick);
        Self::from_runtime(runtime, config)
    }

    /// Opens a native terrain view over an already loaded authoritative session.
    /// The runtime owns that single session; no second World is created.
    pub fn from_session(mut session: WorldSession) -> Result<Self, crate::TerrainRestoreError> {
        let settings = PerformanceSettings::default();
        let config = StreamingConfig {
            view_distance_chunks: settings.render_distance_chunks,
            preload_margin_chunks: 1,
            max_loaded_chunks: 96,
            max_generation_jobs: settings.generation_budget_per_tick,
        };
        let mut metadata = session.metadata();
        let content = BaseGameContent::new();
        if metadata.terrain_algorithm_version == rustoria_world::TERRAIN_ALGORITHM_VERSION
            && metadata.content_fingerprint.is_none()
        {
            let fingerprint = content.fingerprint();
            metadata.content_fingerprint = Some((fingerprint.version, fingerprint.hash));
        }
        session.set_metadata(metadata);
        let legacy_player = metadata.player_state();
        let legacy_inventory = metadata.inventory();

        let position = legacy_player.position();
        let velocity = legacy_player.velocity();
        let rotation = legacy_player.view_rotation_degrees();
        let mut gameplay =
            GameSession::new_without_world(Vec3::new(position[0], position[1], position[2]));
        {
            let player = gameplay.player_mut();
            player.position = Vec3::new(position[0], position[1], position[2]);
            player.velocity = Vec3::new(velocity[0], velocity[1], velocity[2]);
            player.yaw = rotation[0].to_radians();
            // Gameplay look direction uses negative pitch for upward view.
            player.pitch = -rotation[1].to_radians();
            player.on_ground = false;
        }

        // Migrate every legacy player slot into the active built-in content inventory.
        // Both runtime owners now expose 36 slots, so no legacy slot is left behind.
        let mut slots = std::array::from_fn(|_| None);
        for (slot, destination) in slots.iter_mut().enumerate() {
            let Some(stack) = legacy_inventory.get(slot) else {
                continue;
            };
            if stack.is_empty() {
                continue;
            }
            let Some(definition) = rustoria_world::item_definition(stack.item) else {
                continue;
            };
            let stable_name = match stack.item {
                rustoria_world::ItemId::OAK_LOG => "log",
                rustoria_world::ItemId::OAK_PLANKS => "planks",
                rustoria_world::ItemId::OAK_LEAVES => "leaves",
                rustoria_world::ItemId::APPLE => "apple",
                rustoria_world::ItemId::BREAD => "bread",
                _ => definition.key,
            };
            let Ok(key) = ContentKey::new(format!("rustoria:{stable_name}")) else {
                continue;
            };
            let Some(item) = content.items.item(&key) else {
                continue;
            };
            if stack.count > 0 && u16::from(stack.count) <= item.max_stack {
                *destination = Some(CraftingStack {
                    item: key,
                    count: u16::from(stack.count),
                });
            }
        }
        if let Ok(inventory) = ContentInventory::from_snapshot(
            slots,
            usize::from(legacy_player.selected_hotbar_slot()),
            &content.items,
        ) {
            gameplay.restore_content_inventory(inventory);
        }
        let survival = SurvivalSnapshot {
            health: (legacy_player.health_milli() / 1_000) as u8,
            food: legacy_player.hunger(),
            saturation: f32::from(legacy_player.saturation_milli()) / 1_000.0,
            exhaustion: f32::from(legacy_player.exhaustion_milli()) / 1_000.0,
            regen_elapsed: 0.0,
            starvation_elapsed: 0.0,
            enabled: true,
        };
        if let Ok(survival) = SurvivalState::from_snapshot(survival) {
            *gameplay.survival_mut() = survival;
        }

        let runtime = TerrainRuntime::from_session_with_restore(
            session,
            config,
            settings.mesh_budget_per_tick,
        )?;
        let mut native = Self::from_runtime(runtime, config);
        native.gameplay = GameplayController::new(gameplay);
        native.last_gameplay_tick = native.gameplay.session().tick_number();
        native.last_gameplay_hotbar = native.gameplay.session().selected_hotbar();
        native.content = content;
        native.metadata = metadata;
        Ok(native)
    }

    fn from_runtime(mut runtime: TerrainRuntime, config: StreamingConfig) -> Self {
        let settings = PerformanceSettings::default();
        runtime.apply_performance_settings(settings);
        let content = BaseGameContent::new();
        let mut metadata = runtime.session().metadata();
        if metadata.terrain_algorithm_version == rustoria_world::TERRAIN_ALGORITHM_VERSION
            && metadata.content_fingerprint.is_none()
        {
            let fingerprint = content.fingerprint();
            metadata.content_fingerprint = Some((fingerprint.version, fingerprint.hash));
        }
        runtime.session_mut().set_metadata(metadata);
        let mut gameplay = GameSession::new_without_world(Vec3::new(8.5, 40.0, 8.5));
        gameplay
            .activate_content_inventory(&content.blocks, &content.items)
            .expect("built-in content inventory must initialize for a new world");
        Self {
            runtime,
            // The CPU mesh set can cover every loaded chunk, not only GPU residents.
            // Reserve its full bounded size so tick() never grows this vector on the GL thread.
            mesh_positions: Vec::with_capacity(config.max_loaded_chunks),
            upload_cursor: 0,
            uploaded_mesh_revisions: HashMap::with_capacity(MAX_GPU_RESIDENT_CHUNKS),
            pending_mesh_uploads: HashMap::with_capacity(MAX_GPU_RESIDENT_CHUNKS),
            pending_gpu_removals: VecDeque::with_capacity(MAX_PENDING_GPU_REMOVALS),
            frame_budget: FrameBudgetController::default(),
            frame_metrics: FrameTimeWindow::default(),
            last_streaming_tick_nanos: 0,
            // Each native session currently owns one world. The app-level
            // storage executor serializes commits across sessions.
            save_queue: WorldSaveQueue::new(1),
            gameplay: GameplayController::new(gameplay),
            gameplay_revision: 0,
            last_gameplay_tick: 0,
            last_gameplay_hotbar: 0,
            metadata,
            content,
            gpu_memory: GpuMemoryBudget::new(),
            touch_gesture: TouchGestureTracker::default(),
            hud_actions: HudActionState::default(),
            inventory_selection: InventorySelection::default(),
            crafting_selection: CraftingSelection::default(),
            item_browser: ItemBrowserState::default(),
            villager_panel_open: false,
            active_village_region: None,
            active_village_plan: None,
            active_structure_region: None,
            active_structure_plan: None,
            natural_spawn_chunk_cursor: 0,
            industrial: IndustrialSimulation::new(),
        }
    }

    /// Opens the last committed stable-key world/player generation.
    pub fn load_committed_stable<S: GenerationWorldStorage>(
        storage: &mut S,
        registry: &BlockRegistry,
    ) -> Result<(WorldMetadata, Self), NativeGameplayLoadError<S::Error>> {
        Self::load_committed_stable_with_legacy_mapping(storage, registry, &[])
    }

    /// Restores a committed world and migrates legacy external block IDs only
    /// through caller-supplied mappings.
    pub fn load_committed_stable_with_legacy_mapping<S: GenerationWorldStorage>(
        storage: &mut S,
        registry: &BlockRegistry,
        legacy_mapping: &[(Block, rustoria_content_registry::ContentKey)],
    ) -> Result<(WorldMetadata, Self), NativeGameplayLoadError<S::Error>> {
        let settings = PerformanceSettings::default();
        let config = StreamingConfig {
            view_distance_chunks: settings.render_distance_chunks,
            preload_margin_chunks: 1,
            max_loaded_chunks: 96,
            max_generation_jobs: settings.generation_budget_per_tick,
        };
        // Reject oversized generations from the manifest before decoding chunk
        // payloads into a second in-memory World on the constrained ARM target.
        if let Ok(Some(manifest_bytes)) = storage.read_committed_manifest() {
            // A manifest read is raw bytes; decode it before inspecting its chunk count.
            // Invalid manifests are left to the authoritative loader below so it can
            // return the canonical persistence error rather than masking it here.
            if let Ok(manifest) = WorldManifest::from_bytes(&manifest_bytes) {
                let found = manifest.chunks().len();
                if found > config.max_loaded_chunks {
                    return Err(NativeGameplayLoadError::Runtime(
                        crate::TerrainRestoreError::TooManyChunks {
                            found,
                            maximum: config.max_loaded_chunks,
                        },
                    ));
                }
            }
        }
        let content = BaseGameContent::new();
        let (mut metadata, mut gameplay_session) =
            GameSession::load_committed_content_with_legacy_mapping(
                storage,
                registry,
                &content.items,
                legacy_mapping,
            )
            .map_err(NativeGameplayLoadError::Load)?;
        if metadata.terrain_algorithm_version == rustoria_world::TERRAIN_ALGORITHM_VERSION
            && metadata.content_fingerprint.is_none()
        {
            let fingerprint = content.fingerprint();
            metadata.content_fingerprint = Some((fingerprint.version, fingerprint.hash));
        }
        let world = gameplay_session
            .take_embedded_world()
            .ok_or(NativeGameplayLoadError::MissingEmbeddedWorld)?;
        let player = gameplay_session.player();
        let center = ChunkPosition::from_block(
            player.position.x.floor() as i32,
            player.position.z.floor() as i32,
        );
        let mut runtime = crate::TerrainRuntime::new_with_metadata(
            metadata,
            config,
            settings.mesh_budget_per_tick,
        )
        .map_err(NativeGameplayLoadError::TerrainConfig)?;
        runtime.apply_performance_settings(settings);
        runtime
            .restore_world(world, center)
            .map_err(NativeGameplayLoadError::Runtime)?;

        let mut native = Self::from_runtime(runtime, config);
        native.gameplay = GameplayController::new(gameplay_session);
        native.metadata = metadata;
        native.content = content;
        Ok((metadata, native))
    }

    /// Read-only access to gameplay state and persistence metadata.
    pub fn world_session(&self) -> &WorldSession {
        self.runtime.session()
    }

    /// Owner-thread mutable access to gameplay operations on the one session.
    pub fn world_session_mut(&mut self) -> &mut WorldSession {
        self.runtime.session_mut()
    }

    /// Requests a bounded save for this native session's single world.
    /// Repeated requests coalesce and higher-priority Pause/Close requests win.
    pub fn request_save(
        &mut self,
        reason: SaveReason,
    ) -> Result<SaveRequestOutcome, SaveQueueError> {
        self.save_queue.request(WorldSaveKey(1), reason)
    }

    /// Reserves the next save and captures its immutable payload on the owner thread.
    pub fn prepare_next_save(&mut self) -> Result<Option<NativeSaveTicket>, WorldSessionError<()>> {
        let Some(job) = self.save_queue.take_next() else {
            return Ok(None);
        };
        match self.runtime.session().prepare_save_snapshot() {
            Ok(Some(snapshot)) => Ok(Some(NativeSaveTicket { job, snapshot })),
            Ok(None) => {
                let _ = self.save_queue.finish(job, true);
                Ok(None)
            }
            Err(error) => {
                let _ = self.save_queue.finish(job, false);
                Err(error)
            }
        }
    }

    /// Completes a background commit on the owner thread. Successful snapshots
    /// are acknowledged only after the worker reports manifest publication.
    /// If gameplay changed during I/O, a coalesced follow-up autosave is queued.
    pub fn finish_save(
        &mut self,
        ticket: NativeSaveTicket,
        succeeded: bool,
    ) -> Result<SaveFinishOutcome, SaveQueueError> {
        if succeeded
            && !self
                .runtime
                .session_mut()
                .acknowledge_saved_snapshot(&ticket.snapshot)
        {
            let _ = self.save_queue.finish(ticket.job, false);
            return Err(SaveQueueError::StaleCompletion);
        }
        if succeeded && self.runtime.session().is_dirty() {
            self.save_queue
                .request(WorldSaveKey(1), SaveReason::Autosave)?;
        }
        self.save_queue.finish(ticket.job, succeeded)
    }

    /// Advances streaming, generation, meshing and eviction by one bounded tick.
    pub fn tick(&mut self, center: ChunkPosition) -> TerrainTickReport {
        let report = self.runtime.tick(center);
        self.runtime.mesh_positions_into(&mut self.mesh_positions);
        self.mesh_positions.sort_unstable_by_key(|position| {
            let dx = u64::from(position.x.abs_diff(center.x));
            let dz = u64::from(position.z.abs_diff(center.z));
            (
                dx.saturating_mul(dx).saturating_add(dz.saturating_mul(dz)),
                position.x,
                position.z,
            )
        });
        // Keep only the nearest GPU-resident set. Other CPU meshes remain in
        // the runtime and become eligible when the camera center moves.
        self.mesh_positions.truncate(MAX_GPU_RESIDENT_CHUNKS);

        // A previously uploaded chunk can leave the visible GPU set either
        // because streaming evicted it or because the nearest-resident window
        // moved. Queue deletion before forgetting its uploaded revision.
        for &position in self.uploaded_mesh_revisions.keys() {
            if !self.mesh_positions.contains(&position)
                && !self.pending_gpu_removals.contains(&position)
                && self.pending_gpu_removals.len() < MAX_PENDING_GPU_REMOVALS
            {
                self.pending_gpu_removals.push_back(position);
            }
        }
        // If the notification queue is full, retain the residency record so
        // the next tick can enqueue its deletion after GLES drains an earlier
        // notification. Never drop a required GPU deletion event.
        let visible_positions = &self.mesh_positions;
        let pending_removals = &self.pending_gpu_removals;
        self.uploaded_mesh_revisions.retain(|position, _| {
            visible_positions.contains(position) || !pending_removals.contains(position)
        });
        self.pending_mesh_uploads.clear();
        self.upload_cursor = 0;
        report
    }

    /// Feeds the latest GL-thread frame interval into Rust's scheduler,
    /// then advances bounded terrain work and returns the mesh-upload allowance.
    /// The interval is a frame-pacing signal, not a GPU timer measurement.
    pub fn tick_with_frame_interval(
        &mut self,
        center: ChunkPosition,
        frame_interval_ns: u64,
        target_frame_ns: u64,
    ) -> usize {
        let budget: FrameWorkBudget = self.frame_budget.update(
            frame_interval_ns,
            target_frame_ns,
            self.runtime.memory_pressure(),
        );
        self.runtime.set_generation_budget(budget.generation_jobs);
        self.runtime.set_mesh_budget(budget.mesh_jobs);
        let _ = self.tick(center);
        // Apply backpressure when the GLES deletion queue is saturated. This
        // prevents new GPU residency from growing stale bookkeeping while the
        // platform thread is unable to retire old buffers.
        if self.pending_gpu_removals.len() >= MAX_PENDING_GPU_REMOVALS {
            0
        } else {
            budget.mesh_uploads
        }
    }

    /// Applies the 30 Hz streaming cadence in Rust while Android calls from display vsync.
    /// Returns -1 when this frame is not a streaming tick.
    pub fn tick_with_frame_clock(
        &mut self,
        center: ChunkPosition,
        now_nanos: u64,
        frame_interval_ns: u64,
        target_frame_ns: u64,
    ) -> i32 {
        let budget: FrameWorkBudget = self.frame_budget.update(
            frame_interval_ns,
            target_frame_ns,
            self.runtime.memory_pressure(),
        );
        self.runtime.set_generation_budget(budget.generation_jobs);
        self.runtime.set_mesh_budget(budget.mesh_jobs);
        if self.last_streaming_tick_nanos != 0
            && now_nanos.saturating_sub(self.last_streaming_tick_nanos) < 33_000_000
        {
            return -1;
        }
        self.last_streaming_tick_nanos = now_nanos;
        let _ = self.tick(center);
        if self.pending_gpu_removals.len() >= MAX_PENDING_GPU_REMOVALS {
            0
        } else {
            budget.mesh_uploads.min(i32::MAX as usize) as i32
        }
    }

    /// Updates the persisted first-person view rotation on the world owner thread.
    pub fn set_player_view_rotation(
        &mut self,
        yaw_degrees: f32,
        pitch_degrees: f32,
    ) -> Result<(), WorldSessionError<()>> {
        let mut player = self.runtime.session().player_state();
        player
            .set_view_rotation(yaw_degrees, pitch_degrees)
            .map_err(WorldSessionError::PlayerState)?;
        self.runtime.session_mut().set_player_state(player)
    }

    /// Prepares an exclusive transient overlay, rejecting opens while paused.
    fn prepare_transient_overlay(&mut self) -> bool {
        if self.gameplay.hud().pause_open {
            self.item_browser.set_open(false);
            self.villager_panel_open = false;
            self.clear_inventory_selection();
            return false;
        }
        self.gameplay.reset_transient_ui_state();
        true
    }

    /// Opens or closes the built-in item browser without duplicating overlay state in Android.
    pub fn set_item_browser_open(&mut self, open: bool) {
        if open {
            if !self.prepare_transient_overlay() {
                return;
            }
            self.villager_panel_open = false;
            self.clear_inventory_selection();
        }
        self.item_browser.set_open(open);
    }

    pub const fn item_browser_is_open(&self) -> bool {
        self.item_browser.is_open()
    }

    /// Opens or closes the villager interaction overlay without Android-owned state.
    pub fn set_villager_panel_open(&mut self, open: bool) {
        if open {
            if !self.prepare_transient_overlay() {
                return;
            }
            self.item_browser.set_open(false);
            self.clear_inventory_selection();
        }
        self.villager_panel_open = open;
    }

    pub const fn villager_panel_is_open(&self) -> bool {
        self.villager_panel_open
    }

    /// Returns a bounded, stable-key item-browser page for the built-in catalogue.
    ///
    /// The first row is META|total_matches|offset|page_size. Remaining rows are
    /// ITEM|item_key|texture_key|category|stack_limit|recipe_output_keys|recipe_input_keys.
    /// Category values are 0=all, 1=blocks, 2=tools, 3=items. This is a read-only
    /// presentation feed; it never exposes mutable registry state to Android.
    pub fn item_browser_page_rows(
        &mut self,
        query: &str,
        category: i32,
        navigation: i32,
        page_size: usize,
    ) -> Vec<String> {
        let requested_category = match category {
            -1 => None,
            0..=3 => Some(category as u8),
            _ => return vec!["META|0|0|0".to_owned()],
        };
        let normalized_query: String = query
            .chars()
            .take(ItemBrowserState::MAX_QUERY_CHARS)
            .collect();
        let (query, category, _, page_size) = self.item_browser.update(
            &normalized_query,
            requested_category,
            navigation,
            page_size,
            usize::MAX,
        );
        let category_filter = match category {
            0 => None,
            1 => Some(rustoria_content_registry::ItemBrowserCategory::Blocks),
            2 => Some(rustoria_content_registry::ItemBrowserCategory::Tools),
            3 => Some(rustoria_content_registry::ItemBrowserCategory::Items),
            _ => return vec!["META|0|0|0".to_owned()],
        };
        let probe = self
            .content
            .item_browser
            .search_page(&query, category_filter, 0, page_size);
        let (_, _, offset, _) =
            self.item_browser
                .update(&query, Some(category), 0, page_size, probe.total_matches);
        let page =
            self.content
                .item_browser
                .search_page(&query, category_filter, offset, page_size);
        let mut rows = Vec::with_capacity(page.entries.len() + 1);
        rows.push(format!(
            "META|{}|{}|{}",
            page.total_matches, page.offset, page.page_size
        ));
        for entry in page.entries {
            let category_name = match entry.category {
                rustoria_content_registry::ItemBrowserCategory::Blocks => "blocks",
                rustoria_content_registry::ItemBrowserCategory::Tools => "tools",
                rustoria_content_registry::ItemBrowserCategory::Items => "items",
            };
            let outputs = entry
                .recipe_outputs
                .iter()
                .map(ContentKey::as_str)
                .collect::<Vec<_>>()
                .join(",");
            let ingredients = entry
                .recipe_ingredients
                .iter()
                .map(ContentKey::as_str)
                .collect::<Vec<_>>()
                .join(",");
            rows.push(format!(
                "ITEM|{}|{}|{}|{}|{}|{}",
                entry.key.as_str(),
                entry.texture_key.as_str(),
                category_name,
                entry.max_stack,
                outputs,
                ingredients
            ));
        }
        rows
    }

    /// Returns bounded full recipe records for one built-in item key.
    /// The first row is META|count; each remaining row is
    /// RECIPE|recipe_key|output_key|output_count|ingredient_key=count,...
    /// direction: 0=recipes producing the item, 1=recipes consuming it.
    pub fn item_browser_recipe_rows(&self, item_key: &str, direction: u8) -> Vec<String> {
        if direction > 1 {
            return vec!["META|0".to_owned()];
        }
        let Ok(item_key) = ContentKey::new(item_key.to_owned()) else {
            return vec!["META|0".to_owned()];
        };
        let recipes = if direction == 0 {
            self.content
                .item_browser
                .recipes_producing(&item_key, &self.content.items)
        } else {
            self.content
                .item_browser
                .recipes_using(&item_key, &self.content.items)
        };
        let mut rows = Vec::with_capacity(recipes.len().min(32) + 1);
        rows.push(format!("META|{}", recipes.len()));
        for recipe in recipes.into_iter().take(32) {
            let ingredients = recipe
                .ingredients
                .iter()
                .map(|ingredient| format!("{}={}", ingredient.item.as_str(), ingredient.count))
                .collect::<Vec<_>>()
                .join(",");
            rows.push(format!(
                "RECIPE|{}|{}|{}|{}",
                recipe.key.as_str(),
                recipe.output_item.as_str(),
                recipe.output_count,
                ingredients
            ));
        }
        rows
    }

    /// Returns [x, y, z, yaw_degrees, pitch_degrees] from the authoritative session.
    pub fn player_pose(&self) -> [f32; 5] {
        let player = self.runtime.session().player_state();
        let position = player.position();
        let rotation = player.view_rotation_degrees();
        [
            position[0],
            position[1],
            position[2],
            rotation[0],
            rotation[1],
        ]
    }

    /// Fires one registered throwable from the authoritative player's eye direction.
    /// Inventory consumption and projectile creation are committed atomically by GameSession.
    pub fn fire_selected_projectile(&mut self, speed: f32) -> bool {
        if !speed.is_finite() || speed <= 0.0 || speed > 100.0 {
            return false;
        }
        let request = {
            let session = self.gameplay.session();
            let Some(stack) = session
                .content_inventory()
                .and_then(ContentInventory::selected_stack)
            else {
                return false;
            };
            let ammunition = stack.item.clone();
            let Some(projectile) =
                rustoria_content_registry::base_game_projectile_for_item(&ammunition)
            else {
                return false;
            };
            let player = session.player();
            let direction = player.look_direction();
            let origin = player.eye_position();
            let position = Vec3::new(
                origin.x + direction.x * 0.7,
                origin.y + direction.y * 0.7,
                origin.z + direction.z * 0.7,
            );
            let velocity = Vec3::new(
                direction.x * speed,
                direction.y * speed,
                direction.z * speed,
            );
            ProjectileFireRequest {
                ammunition,
                projectile,
                position,
                velocity,
                owner: None,
            }
        };
        let fired = self
            .gameplay
            .session_mut()
            .fire_selected_projectile(&self.content.items, &self.content.entities, request)
            .is_ok();
        if fired {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        fired
    }

    /// Returns immutable projectile presentation snapshots from the authoritative session.
    /// Rendering consumes these values; projectile simulation remains session-owned.
    pub fn projectile_render_snapshots(
        &self,
    ) -> Vec<rustoria_gameplay::projectiles::ProjectileSnapshot> {
        self.gameplay.session().projectile_snapshots()
    }

    /// Captures a bounded, immutable render feed for world item stacks.
    ///
    /// Each 36-byte little-endian record is: stable stack ID (u64), registry
    /// presentation index (u16), count (u16), world position (3 x f32), age ticks (u32), yaw (f32), and pitch (f32).
    /// Unknown/unregistered item keys are omitted rather than assigned a
    /// renderer identity that could silently refer to a different item.
    pub fn dropped_item_render_snapshot(&self) -> Vec<u8> {
        const RECORD_BYTES: usize = rustoria_renderer::DROPPED_ITEM_RECORD_BYTES;
        const MAX_RECORDS: usize = rustoria_renderer::MAX_DROPPED_ITEM_RECORDS;
        let mut bytes = Vec::with_capacity(MAX_RECORDS * RECORD_BYTES);

        // Projectiles share the existing bounded atlas-backed item draw path.
        // Their simulation remains authoritative in gameplay; this is a render-only snapshot.
        for projectile in self.gameplay.session().projectile_snapshots() {
            if bytes.len() / RECORD_BYTES >= MAX_RECORDS {
                break;
            }
            let item_key = match projectile.kind {
                rustoria_content_registry::ProjectileKind::Arrow => "rustoria:arrow",
                rustoria_content_registry::ProjectileKind::Snowball => "rustoria:snowball",
                rustoria_content_registry::ProjectileKind::Egg => "rustoria:egg",
                _ => continue,
            };
            let Ok(item) = ContentKey::new(item_key) else {
                continue;
            };
            let Some(presentation) = self.content.items.presentation_index(&item) else {
                continue;
            };
            let render_id = (1_u64 << 63) | (projectile.id.0 & !(1_u64 << 63));
            if render_id == 0 {
                continue;
            }
            bytes.extend_from_slice(&render_id.to_le_bytes());
            bytes.extend_from_slice(&presentation.to_le_bytes());
            bytes.extend_from_slice(&1_u16.to_le_bytes());
            for coordinate in [
                projectile.position.x,
                projectile.position.y,
                projectile.position.z,
            ] {
                bytes.extend_from_slice(&coordinate.to_le_bytes());
            }
            bytes.extend_from_slice(&0_u32.to_le_bytes());
            let horizontal_speed = (projectile.velocity.x * projectile.velocity.x
                + projectile.velocity.z * projectile.velocity.z)
                .sqrt();
            let yaw = projectile.velocity.x.atan2(projectile.velocity.z);
            let pitch = projectile.velocity.y.atan2(horizontal_speed);
            bytes.extend_from_slice(&yaw.to_le_bytes());
            bytes.extend_from_slice(&pitch.to_le_bytes());
        }

        for stack in self.gameplay.session().dropped_items().snapshots() {
            if bytes.len() / RECORD_BYTES >= MAX_RECORDS {
                break;
            }
            let Some(presentation) = self.content.items.presentation_index(stack.item) else {
                continue;
            };
            bytes.extend_from_slice(&stack.id.to_le_bytes());
            bytes.extend_from_slice(&presentation.to_le_bytes());
            bytes.extend_from_slice(&stack.count.to_le_bytes());
            for coordinate in stack.position {
                bytes.extend_from_slice(&coordinate.to_le_bytes());
            }
            bytes.extend_from_slice(&stack.age_ticks.to_le_bytes());
            bytes.extend_from_slice(&0.0_f32.to_le_bytes());
            bytes.extend_from_slice(&0.0_f32.to_le_bytes());
        }
        bytes
    }

    /// Returns the normalized look direction used by block targeting.
    pub fn player_view_direction(&self) -> [f32; 3] {
        self.runtime.session().player_state().view_direction()
    }

    /// Advances player movement against the same authoritative world used by streaming and saves.
    pub fn step_player_movement(
        &mut self,
        input: PlayerMovementInput,
        delta_seconds: f32,
    ) -> Result<PlayerMovementOutcome, WorldSessionError<()>> {
        self.runtime
            .session_mut()
            .step_player_movement(input, delta_seconds)
    }

    /// Processes a tiny bounded batch of the current 128x128 village region.
    /// Only already-resident, editable chunks are stamped; missing chunks are
    /// picked up on later frames without forcing extra residency or allocations.
    fn tick_village_generation(&mut self) -> bool {
        let player = self.gameplay.session().player().position;
        if !player.x.is_finite()
            || !player.z.is_finite()
            || player.x.abs() > 30_000_000.0
            || player.z.abs() > 30_000_000.0
        {
            return false;
        }
        let region = (
            (player.x.floor() as i64).div_euclid(128),
            (player.z.floor() as i64).div_euclid(128),
        );
        if self.active_village_region != Some(region) {
            self.active_village_region = Some(region);
            self.active_village_plan = TerrainGenerator::with_config_and_version(
                self.metadata.seed,
                self.metadata.terrain_config,
                self.metadata.terrain_algorithm_version,
            )
            .ok()
            .and_then(|terrain| {
                plan_village_region_from_terrain(
                    &self.content.villages,
                    &terrain,
                    region.0,
                    region.1,
                )
            });
        }
        let Some(plan) = self.active_village_plan.clone() else {
            return false;
        };
        if self
            .gameplay
            .session()
            .village_region_population_spawned(region.0, region.1)
        {
            return false;
        }

        let pending = match self
            .gameplay
            .session()
            .pending_village_chunk_stamps(&plan, 64)
        {
            Ok(pending) => pending,
            Err(_) => {
                self.active_village_plan = None;
                return false;
            }
        };
        let mut progress_changed = false;
        let mut stamped_this_frame = 0_u8;
        for position in pending {
            if stamped_this_frame >= 2 {
                break;
            }
            if self.runtime.world().get_chunk(position).is_none() {
                continue;
            }
            match self.gameplay.session_mut().stamp_village_chunk_in_world(
                &mut self.runtime,
                &plan,
                position,
            ) {
                Ok(_) => {
                    progress_changed = true;
                    stamped_this_frame += 1;
                }
                Err(rustoria_gameplay::VillageChunkGenerationError::Stamp(
                    VillageStampError::SiteObstructed
                    | VillageStampError::InvalidPlan
                    | VillageStampError::TooManyEdits,
                ))
                | Err(rustoria_gameplay::VillageChunkGenerationError::Progress(_)) => {
                    self.active_village_plan = None;
                    return progress_changed;
                }
                Err(_) => {}
            }
        }

        if self
            .gameplay
            .session()
            .village_region_stamp_complete(region.0, region.1)
            && !self
                .gameplay
                .session()
                .village_region_population_spawned(region.0, region.1)
            && self
                .gameplay
                .session_mut()
                .spawn_village_population(&self.content.villages, &plan)
                .is_ok()
        {
            progress_changed = true;
        }
        progress_changed
    }

    /// Advances deterministic built-in structure stamping without loading
    /// neighboring chunks. Completion is persisted by the gameplay session ledger.
    fn tick_structure_generation(&mut self) -> bool {
        let player = self.gameplay.session().player().position;
        if !player.x.is_finite()
            || !player.z.is_finite()
            || player.x.abs() > 30_000_000.0
            || player.z.abs() > 30_000_000.0
        {
            return false;
        }
        let region = (
            (player.x.floor() as i64).div_euclid(128),
            (player.z.floor() as i64).div_euclid(128),
        );
        if self.active_structure_region != Some(region) {
            self.active_structure_region = Some(region);
            self.active_structure_plan = TerrainGenerator::with_config_and_version(
                self.metadata.seed,
                self.metadata.terrain_config,
                self.metadata.terrain_algorithm_version,
            )
            .ok()
            .and_then(|terrain| {
                plan_structure_region_with_village_precedence(
                    &self.content.adventure,
                    &self.content.villages,
                    &terrain,
                    region.0,
                    region.1,
                )
            });
        }
        let Some(plan) = self.active_structure_plan.clone() else {
            return false;
        };
        if self
            .gameplay
            .session()
            .structure_region_stamp_complete(&plan)
            .unwrap_or(false)
        {
            return false;
        }
        let pending = match self
            .gameplay
            .session()
            .pending_structure_chunk_stamps(&plan, 25)
        {
            Ok(pending) => pending,
            Err(_) => {
                self.active_structure_plan = None;
                return false;
            }
        };
        let mut progress_changed = false;
        let mut stamped_this_frame = 0_u8;
        for position in pending {
            if stamped_this_frame >= 2 {
                break;
            }
            if self.runtime.world().get_chunk(position).is_none() {
                continue;
            }
            match self.gameplay.session_mut().stamp_structure_chunk_in_world(
                &mut self.runtime,
                &plan,
                position,
            ) {
                Ok(_) => {
                    progress_changed = true;
                    stamped_this_frame += 1;
                }
                Err(rustoria_gameplay::StructureChunkGenerationError::Stamp(
                    StructureStampError::SiteObstructed,
                )) => {
                    let _ = self.gameplay.session_mut().reject_structure_region(&plan);
                    self.active_structure_plan = None;
                    return true;
                }
                Err(rustoria_gameplay::StructureChunkGenerationError::Stamp(
                    StructureStampError::CoordinateOutOfRange
                    | StructureStampError::VerticalOutOfRange
                    | StructureStampError::UnknownTemplate
                    | StructureStampError::TooManyEdits,
                ))
                | Err(rustoria_gameplay::StructureChunkGenerationError::Progress(_)) => {
                    self.active_structure_plan = None;
                    return progress_changed;
                }
                Err(_) => {}
            }
        }
        progress_changed
    }

    /// Advances deterministic surface, cave, and aquatic spawning from resident chunks.
    ///
    /// Candidate discovery is stable across HashMap iteration order, uses the saved
    /// world seed and persisted entity simulation tick, and never requests terrain.
    /// Spawn light comes from the authoritative sky/block channels; sky light is
    /// suppressed at night while block light remains active.
    fn tick_automatic_natural_spawning(&mut self) -> bool {
        let simulation_tick = self.gameplay.session().entities().simulation_tick();
        if simulation_tick == 0 || simulation_tick % NATURAL_SPAWN_INTERVAL_TICKS != 0 {
            return false;
        }

        let positions = self.runtime.world().chunk_positions();
        if positions.is_empty() {
            return false;
        }
        let start = self.natural_spawn_chunk_cursor % positions.len();
        let count = positions.len().min(NATURAL_SPAWN_CHUNKS_PER_PASS);
        self.natural_spawn_chunk_cursor = (start + count) % positions.len();

        let Ok(generator) = TerrainGenerator::with_config_and_version(
            self.metadata.seed,
            self.metadata.terrain_config,
            self.metadata.terrain_algorithm_version,
        ) else {
            return false;
        };
        let day_phase = simulation_tick % 24_000;
        let daytime = (0..=12_000).contains(&day_phase);
        let world = self.runtime.world();
        let mut candidates = Vec::with_capacity(count.saturating_mul(3));

        for offset in 0..count {
            let chunk = positions[(start + offset) % positions.len()];
            let hash = natural_spawn_hash(
                self.metadata.seed
                    ^ simulation_tick.rotate_left(17)
                    ^ (chunk.x as i64 as u64).rotate_left(31)
                    ^ (chunk.z as i64 as u64).rotate_left(47),
            );
            let Some(origin_x) = chunk.x.checked_mul(rustoria_world::CHUNK_WIDTH as i32) else {
                continue;
            };
            let Some(origin_z) = chunk.z.checked_mul(rustoria_world::CHUNK_DEPTH as i32) else {
                continue;
            };
            let Some(world_x) = origin_x.checked_add((hash & 15) as i32) else {
                continue;
            };
            let Some(world_z) = origin_z.checked_add(((hash >> 8) & 15) as i32) else {
                continue;
            };
            let surface_y = usize::from(generator.height_at(world_x, world_z));
            if surface_y + 3 >= rustoria_world::CHUNK_HEIGHT {
                continue;
            }
            let biome = generator.biome_at(world_x, world_z);

            // Surface animals and monsters use real light at a clear, sky-exposed
            // column instead of assuming every daytime/nighttime column is eligible.
            if world
                .get_block(world_x, surface_y, world_z)
                .is_some_and(|surface| {
                    surface.is_solid() && surface != Block::BEDROCK && surface != Block::WATER
                })
            {
                let spawn_y = surface_y + 1;
                let clear = (0..3).all(|height| {
                    world
                        .get_block(world_x, spawn_y + height, world_z)
                        .is_some_and(Block::is_air)
                });
                let sky_exposed = (spawn_y + 3..rustoria_world::CHUNK_HEIGHT).all(|y| {
                    world
                        .get_block(world_x, y, world_z)
                        .is_some_and(Block::is_air)
                });
                if clear && sky_exposed {
                    if let Some(light_level) =
                        sample_natural_spawn_light(world, world_x, spawn_y, world_z, daytime)
                    {
                        let group = if light_level >= 9 {
                            Some(SpawnGroup::Animal)
                        } else if light_level <= 7 {
                            Some(SpawnGroup::Monster)
                        } else {
                            None
                        };
                        if let Some(group) = group {
                            if let Some(key) = select_natural_spawn_key(
                                &self.content,
                                group,
                                biome,
                                light_level,
                                hash ^ 0x9E37_79B9,
                            ) {
                                candidates.push(NaturalSpawnCandidate {
                                    key,
                                    position: Vec3::new(
                                        world_x as f32 + 0.5,
                                        spawn_y as f32,
                                        world_z as f32 + 0.5,
                                    ),
                                    light_level,
                                    chunk_loaded: true,
                                });
                            }
                        }
                    }
                }
            }

            // Bats use naturally dark, enclosed air pockets. The bounded vertical
            // scan is limited to the generated terrain column and never loads chunks.
            if let Some((cave_y, light_level)) =
                find_cave_spawn_candidate(world, world_x, world_z, surface_y, daytime)
            {
                if let Some(key) = select_natural_spawn_key(
                    &self.content,
                    SpawnGroup::Ambient,
                    biome,
                    light_level,
                    hash ^ 0xB47,
                ) {
                    candidates.push(NaturalSpawnCandidate {
                        key,
                        position: Vec3::new(
                            world_x as f32 + 0.5,
                            cave_y as f32,
                            world_z as f32 + 0.5,
                        ),
                        light_level,
                        chunk_loaded: true,
                    });
                }
            }

            // Aquatic candidates require two consecutive resident water voxels.
            // This covers surface basins and generated underground aquifers.
            if let Some(water_y) = find_aquatic_spawn_y(world, world_x, world_z, hash) {
                if let Some(light_level) =
                    sample_natural_spawn_light(world, world_x, water_y, world_z, daytime)
                {
                    if let Some(key) = select_natural_spawn_key(
                        &self.content,
                        SpawnGroup::Water,
                        biome,
                        light_level,
                        hash ^ 0x51_01D,
                    ) {
                        candidates.push(NaturalSpawnCandidate {
                            key,
                            position: Vec3::new(
                                world_x as f32 + 0.5,
                                water_y as f32,
                                world_z as f32 + 0.5,
                            ),
                            light_level,
                            chunk_loaded: true,
                        });
                    }
                }
            }
        }

        if candidates.is_empty() {
            return false;
        }
        self.try_spawn_registered_natural_batch(
            &candidates,
            MAX_NATURAL_SPAWN_ATTEMPTS_PER_BATCH.min(candidates.len()),
        )
        .is_ok_and(|report| report.spawned > 0)
    }

    /// Attempts a built-in registry-driven natural spawn at a candidate position.
    ///
    /// The native owner verifies that the candidate chunk is currently resident;
    /// the caller supplies the requested position; light, residency, difficulty,
    /// distance, density, and weighted selection
    /// are evaluated by the Rust gameplay registry and entity manager.
    pub fn try_spawn_registered_natural_entity(
        &mut self,
        entity_key: &str,
        position: Vec3,
        _light_level_hint: u8,
    ) -> Result<Option<EntityId>, EntitySpawnError> {
        let key = ContentKey::new(entity_key.to_owned())
            .map_err(|_| EntitySpawnError::UnknownArchetype)?;
        let simulation_tick = self.gameplay.session().entities().simulation_tick();
        let daytime = (simulation_tick % 24_000) <= 12_000;
        let mut candidate = NaturalSpawnCandidate {
            key: key.clone(),
            position,
            light_level: 0,
            chunk_loaded: false,
        };
        candidate.refresh_light_from_world_at_time(self.runtime.world(), daytime);
        let spawned = self
            .gameplay
            .session_mut()
            .try_spawn_registered_natural_entity(
                &self.content.entities,
                &key,
                position,
                candidate.light_level,
                candidate.chunk_loaded,
            )?;
        if spawned.is_some() {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        Ok(spawned)
    }

    /// Processes a caller-sampled set of natural-spawn candidates against the
    /// authoritative resident world. Candidate chunk flags are never trusted:
    /// residency and day/night-adjusted sky/block light are re-sampled from
    /// the authoritative world; caller-provided hints are never trusted.
    ///
    /// The native owner clamps work to a small per-call budget so candidate
    /// discovery cannot monopolize the Android simulation thread.
    pub fn try_spawn_registered_natural_batch(
        &mut self,
        candidates: &[NaturalSpawnCandidate],
        attempt_budget: usize,
    ) -> Result<NaturalSpawnBatchReport, EntitySpawnError> {
        let budget = attempt_budget.min(MAX_NATURAL_SPAWN_ATTEMPTS_PER_BATCH);
        let world = self.runtime.world();
        let simulation_tick = self.gameplay.session().entities().simulation_tick();
        let daytime = (simulation_tick % 24_000) <= 12_000;
        let mut authoritative_candidates = Vec::with_capacity(candidates.len().min(budget));
        for candidate in candidates.iter().take(budget) {
            let mut candidate = candidate.clone();
            candidate.refresh_light_from_world_at_time(world, daytime);
            authoritative_candidates.push(candidate);
        }
        let report = self
            .gameplay
            .session_mut()
            .try_spawn_registered_natural_batch(
                &self.content.entities,
                &authoritative_candidates,
                budget,
            )?;
        if report.spawned > 0 {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        Ok(report)
    }

    /// Advances Rust-owned player simulation and interactions against the same
    /// streamed world used by terrain rendering.
    pub fn gameplay_frame(
        &mut self,
        mut input: GameFrameInput,
        delta_seconds: f32,
    ) -> GameFrameReport {
        let actions = self.hud_actions.take_frame();
        input.touch.jump |= actions.jump_held;
        input.touch.mine |= actions.mine_held;
        input.touch.place |= actions.place_held;
        input.pause_pressed |= actions.pause_pressed;
        input.inventory_pressed |= actions.inventory_pressed;
        input.resume_pressed |= actions.resume_pressed;
        let report = self.gameplay.frame_with_content_world(
            input,
            delta_seconds,
            &mut self.runtime,
            &self.content.blocks,
            &self.content.items,
        );
        if report.world_input_enabled && report.simulation_advanced {
            let simulated_ticks = report.tick_number.saturating_sub(self.last_gameplay_tick);
            for _ in 0..simulated_ticks {
                self.industrial.tick();
            }
            let simulated_seconds =
                simulated_ticks as f32 * rustoria_gameplay::SIMULATION_STEP_SECONDS;
            let _ = self
                .gameplay
                .session_mut()
                .advance_ranged_attacks(&self.content.entities, simulated_seconds);
            if self.tick_automatic_natural_spawning() {
                self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
            }
        }
        if actions.use_pressed && report.world_input_enabled {
            let _ = self.fire_selected_projectile(18.0);
        }
        if self.tick_village_generation() {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        if self.tick_structure_generation() {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        // Fixed-step ticks capture pose/survival changes; interaction and hotbar
        // comparisons capture persistent UI actions while simulation is paused.
        if report.tick_number != self.last_gameplay_tick
            || report.interaction.is_some()
            || report.selected_hotbar != self.last_gameplay_hotbar
        {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        self.last_gameplay_tick = report.tick_number;
        self.last_gameplay_hotbar = report.selected_hotbar;
        report
    }

    /// Registers an industrial machine against the currently loaded world.
    /// Multiblock processors are rejected unless every required block is present.
    pub fn register_industrial_machine(
        &mut self,
        kind: MachineKind,
        origin: BlockPos,
        facing: HorizontalFacing,
    ) -> Result<MachineInstanceId, IndustrialError> {
        let lookup = NativeIndustrialBlockLookup {
            world: self.runtime.world(),
            blocks: &self.content.blocks,
        };
        if rustoria_industry::multiblock_definition(kind).is_some() {
            self.industrial
                .register_machine_with_structure(kind, origin, facing, &lookup)
        } else {
            self.industrial.register_machine_at(kind, origin, &lookup)
        }
    }

    /// Connects two positioned power endpoints after checking range and block clearance.
    pub fn connect_industrial_wire(
        &mut self,
        a: PowerEndpoint,
        b: PowerEndpoint,
        capacity_per_tick: u32,
        loss_permille: u16,
    ) -> Result<(), IndustrialError> {
        let lookup = NativeIndustrialBlockLookup {
            world: self.runtime.world(),
            blocks: &self.content.blocks,
        };
        self.industrial.connect_power_endpoints_in_world(
            a,
            b,
            capacity_per_tick,
            loss_permille,
            &lookup,
        )
    }

    /// Registers a power pole only when the corresponding stable block is present.
    pub fn register_power_pole_at(
        &mut self,
        position: BlockPos,
    ) -> Result<PowerPoleId, IndustrialError> {
        let lookup = NativeIndustrialBlockLookup {
            world: self.runtime.world(),
            blocks: &self.content.blocks,
        };
        if lookup.block_key_at(position) != Some("rustoria:power_pole") {
            return Err(IndustrialError::InvalidPowerPolePlacement);
        }
        self.industrial.register_power_pole(position)
    }

    /// Read-only access to the Rust-owned industrial simulation.
    pub fn industrial(&self) -> &IndustrialSimulation {
        &self.industrial
    }

    /// Captures the aggregate industrial state for the world-save coordinator.
    pub fn industrial_snapshot(&self) -> crate::IndustrialSimulationSnapshot {
        self.industrial.snapshot()
    }

    /// Restores an already decoded and validated aggregate industrial snapshot.
    pub fn restore_industrial_snapshot(
        &mut self,
        snapshot: crate::IndustrialSimulationSnapshot,
    ) -> Result<(), IndustrialError> {
        self.industrial = IndustrialSimulation::from_snapshot(snapshot)?;
        self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        Ok(())
    }

    /// Controlled access to industrial machines, power, fluids, and conveyors.
    pub fn industrial_mut(&mut self) -> &mut IndustrialSimulation {
        &mut self.industrial
    }

    /// Maps raw Android pointer samples into normalized gameplay movement/look/jump intent.
    pub fn map_touch_event(
        &mut self,
        action: i32,
        action_pointer_id: i32,
        view_width_px: f32,
        density: f32,
        pointers: &[TouchPointerSample],
    ) -> [f32; 5] {
        let output = self.touch_gesture.handle_event(
            TouchGestureAction::from_android_action(action),
            action_pointer_id,
            view_width_px,
            density,
            pointers,
            TouchGesturePolicy::default(),
        );
        [
            output.move_x,
            output.move_y,
            output.look_dx,
            output.look_dy,
            if output.jump_pressed { 1.0 } else { 0.0 },
        ]
    }

    /// Clears pointer ownership when the Android surface is cancelled or paused.
    pub fn reset_touch_gesture(&mut self) {
        self.touch_gesture.reset();
        self.hud_actions.reset();
    }

    /// Clears transient overlays, slot selections, pointer ownership, and held HUD actions.
    /// Persistent gameplay state (inventory contents and pause state) is left unchanged.
    pub fn reset_transient_ui_state(&mut self) {
        self.item_browser.set_open(false);
        self.villager_panel_open = false;
        self.clear_inventory_selection();
        self.gameplay.reset_transient_ui_state();
        self.reset_touch_gesture();
    }

    /// Latches one platform HUD action for the next authoritative gameplay frame.
    pub fn set_hud_action_state(&mut self, action_id: i32, pressed: bool) -> bool {
        self.hud_actions.set_action(action_id, pressed)
    }

    /// Returns nine crafting-grid [item index, count] pairs plus recipe output.
    pub fn crafting_state(&self) -> [i32; 20] {
        let mut state = [0i32; 20];
        let session = self.gameplay.session();
        for (slot, stack) in session.crafting_grid().iter().enumerate() {
            if let Some(stack) = stack {
                if let Some(index) = self.content.items.presentation_index(&stack.item) {
                    state[slot * 2] = i32::from(index);
                    state[slot * 2 + 1] = i32::from(stack.count);
                }
            }
        }
        if let Some(recipe) = session.matching_crafting_recipe(&self.content.items) {
            if let Some(index) = self.content.items.presentation_index(&recipe.output_item) {
                state[18] = i32::from(index);
                state[19] = i32::from(recipe.output_count);
            }
        }
        state
    }

    /// Applies the Rust-owned two-tap inventory interaction.
    /// Returns the selected slot, or -1 after an activation/invalid tap.
    pub fn tap_inventory_slot(&mut self, slot: usize) -> i32 {
        if let Some(source) = self.crafting_selection.selected() {
            if self.move_crafting_to_inventory(source, slot) {
                self.crafting_selection.clear();
            }
            return -1;
        }
        match self.inventory_selection.tap(slot, CRAFTING_INVENTORY_SLOTS) {
            InventoryTap::Selected(selected) => selected as i32,
            InventoryTap::Activate {
                source,
                destination,
            } => {
                if source == destination {
                    self.split_inventory_stack_to_first_empty_slot(source);
                } else {
                    self.swap_inventory_slots(source, destination);
                }
                -1
            }
            InventoryTap::Invalid => -1,
        }
    }

    pub fn clear_inventory_selection(&mut self) {
        self.inventory_selection.clear();
        self.crafting_selection.clear();
    }

    /// Applies a two-sided inventory/crafting tap.
    /// An inventory source is moved wholly into the tapped crafting cell;
    /// otherwise a non-empty crafting cell becomes the source for an inventory tap.
    pub fn tap_crafting_slot(&mut self, slot: usize) -> bool {
        if slot >= CRAFTING_GRID_SLOTS {
            return false;
        }
        if let Some(source) = self.inventory_selection.selected() {
            if self.move_inventory_to_crafting_all(source, slot) {
                self.inventory_selection.clear();
                return true;
            }
            return false;
        }
        self.select_crafting_slot(slot)
    }

    /// Selects a non-empty crafting cell as the source for the next inventory tap.
    /// Android supplies only the tapped cell; stack validation and transfer stay in Rust.
    pub fn select_crafting_slot(&mut self, slot: usize) -> bool {
        if slot >= CRAFTING_GRID_SLOTS || self.gameplay.session().crafting_grid()[slot].is_none() {
            return false;
        }
        self.inventory_selection.clear();
        self.crafting_selection.select(slot, CRAFTING_GRID_SLOTS)
    }

    pub fn crafting_selection_slot(&self) -> i32 {
        self.crafting_selection
            .selected()
            .map_or(-1, |slot| slot as i32)
    }

    pub fn inventory_selection_slot(&self) -> i32 {
        self.inventory_selection
            .selected()
            .map_or(-1, |slot| slot as i32)
    }

    /// Moves the entire selected inventory stack into the first available crafting cell.
    /// Slot selection and stack-count policy stay with the Rust inventory/session.
    /// Splits half of a stack into the first empty visible inventory slot.
    pub fn split_inventory_stack_to_first_empty_slot(&mut self, source_slot: usize) -> bool {
        let Some((amount, target_slot)) =
            self.gameplay
                .session()
                .content_inventory()
                .and_then(|inventory| {
                    let source = inventory.slot(source_slot)?;
                    let amount = source.count / 2;
                    if amount == 0 {
                        return None;
                    }
                    let target = (0..CRAFTING_INVENTORY_SLOTS)
                        .find(|slot| *slot != source_slot && inventory.slot(*slot).is_none())?;
                    Some((amount, target))
                })
        else {
            return false;
        };
        self.split_inventory_stack(source_slot, target_slot, amount)
    }

    /// Moves the complete registered stack into a specific crafting cell.
    /// The stack count is read from Rust-owned inventory state; callers never
    /// choose or mirror the amount.
    pub fn move_inventory_to_crafting_all(
        &mut self,
        inventory_slot: usize,
        grid_slot: usize,
    ) -> bool {
        let Some(amount) = self
            .gameplay
            .session()
            .content_inventory()
            .and_then(|inventory| inventory.slot(inventory_slot))
            .map(|stack| stack.count)
            .filter(|count| *count > 0)
        else {
            return false;
        };
        self.move_inventory_to_crafting(inventory_slot, grid_slot, amount)
    }

    pub fn move_inventory_to_first_crafting_slot(&mut self, inventory_slot: usize) -> bool {
        let Some(amount) = self
            .gameplay
            .session()
            .content_inventory()
            .and_then(|inventory| inventory.slot(inventory_slot))
            .map(|stack| stack.count)
            .filter(|count| *count > 0)
        else {
            return false;
        };
        let Some(grid_slot) = self
            .gameplay
            .session()
            .crafting_grid()
            .iter()
            .position(Option::is_none)
        else {
            return false;
        };
        self.move_inventory_to_crafting(inventory_slot, grid_slot, amount)
    }

    pub fn move_inventory_to_crafting(
        &mut self,
        inventory_slot: usize,
        grid_slot: usize,
        amount: u16,
    ) -> bool {
        let changed = self
            .gameplay
            .session_mut()
            .move_inventory_to_crafting(inventory_slot, grid_slot, amount, &self.content.items)
            .is_ok();
        if changed {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        changed
    }

    pub fn return_crafting_slot(&mut self, grid_slot: usize) -> bool {
        let changed = self
            .gameplay
            .session_mut()
            .return_crafting_to_inventory(grid_slot, &self.content.items)
            .is_ok();
        if changed {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        changed
    }

    /// Commits a crafting-cell drag/drop into one exact inventory slot.
    /// All stack validation and mutation remain in the authoritative Rust session.
    pub fn move_crafting_to_inventory(&mut self, grid_slot: usize, inventory_slot: usize) -> bool {
        let changed = self
            .gameplay
            .session_mut()
            .move_crafting_to_inventory(grid_slot, inventory_slot, &self.content.items)
            .is_ok();
        if changed {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        changed
    }

    pub fn return_all_crafting(&mut self) -> bool {
        let changed = self
            .gameplay
            .session_mut()
            .return_all_crafting_to_inventory(&self.content.items)
            .is_ok();
        if changed {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        changed
    }

    pub fn craft_one(&mut self) -> bool {
        let changed = self
            .gameplay
            .session_mut()
            .craft_one(&self.content.items)
            .is_ok();
        if changed {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        changed
    }

    /// Applies one drag/drop between inventory and crafting cells.
    /// Stack validation, mutation, revision tracking, and selection cleanup stay in Rust.
    pub fn apply_inventory_drag(
        &mut self,
        source: InventoryDragEndpoint,
        destination: InventoryDragEndpoint,
    ) -> bool {
        let changed = match (source, destination) {
            (InventoryDragEndpoint::Inventory(from), InventoryDragEndpoint::Inventory(to)) => {
                self.move_inventory_stack(from, to) > 0
            }
            (InventoryDragEndpoint::Inventory(from), InventoryDragEndpoint::Crafting(to)) => {
                self.move_inventory_to_crafting_all(from, to)
            }
            (InventoryDragEndpoint::Crafting(from), InventoryDragEndpoint::Inventory(to)) => {
                self.move_crafting_to_inventory(from, to)
            }
            (InventoryDragEndpoint::Crafting(_), InventoryDragEndpoint::Crafting(_)) => false,
        };
        if changed {
            self.clear_inventory_selection();
        }
        changed
    }

    pub fn move_inventory_stack(&mut self, from: usize, to: usize) -> u16 {
        let moved = self
            .gameplay
            .session_mut()
            .move_inventory_stack(from, to, &self.content.items)
            .unwrap_or(0);
        if moved > 0 {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        moved
    }

    pub fn split_inventory_stack(&mut self, from: usize, to: usize, amount: u16) -> bool {
        let changed = self
            .gameplay
            .session_mut()
            .split_inventory_stack(from, to, amount, &self.content.items)
            .is_ok();
        if changed {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        changed
    }

    pub fn swap_inventory_slots(&mut self, first: usize, second: usize) -> bool {
        let changed = self
            .gameplay
            .session_mut()
            .swap_inventory_slots(first, second)
            .is_ok();
        if changed {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        changed
    }

    /// Builds a complete world/player snapshot using stable chunk and item keys.
    pub fn build_gameplay_save_snapshot(
        &self,
        metadata: &WorldMetadata,
        registry: &BlockRegistry,
    ) -> Result<WorldSnapshot, AtomicSaveBuildError> {
        self.gameplay
            .session()
            .build_atomic_save_snapshot_from_world_content(
                metadata,
                self.runtime.world(),
                registry,
                &self.content.items,
            )
    }

    /// Captures a stable-key world/player payload before background storage I/O.
    pub fn prepare_gameplay_save_ticket(
        &self,
    ) -> Result<NativeGameplaySaveTicket, AtomicSaveBuildError> {
        let snapshot = self.build_gameplay_save_snapshot(&self.metadata, &self.content.blocks)?;
        let chunk_revisions = snapshot
            .chunks
            .iter()
            .filter_map(|(position, _)| {
                self.runtime
                    .world()
                    .get_chunk(*position)
                    .map(|chunk| (*position, chunk.revision()))
            })
            .collect();
        Ok(NativeGameplaySaveTicket {
            snapshot,
            chunk_revisions,
            gameplay_revision: self.gameplay_revision,
            committed_generation: None,
        })
    }

    /// Acknowledges only the exact chunk revisions captured by a successful worker commit.
    /// Returns Some(true) when another save is needed because gameplay advanced during I/O.
    pub fn complete_gameplay_save_ticket(
        &mut self,
        ticket: NativeGameplaySaveTicket,
        succeeded: bool,
    ) -> Option<bool> {
        if !succeeded || ticket.committed_generation.is_none() {
            return None;
        }
        for (position, revision) in ticket.chunk_revisions {
            self.runtime.mark_chunk_saved(position, revision);
        }
        Some(self.gameplay_revision != ticket.gameplay_revision)
    }

    pub fn commit_gameplay_save_snapshot<S: GenerationWorldStorage>(
        &mut self,
        storage: &mut S,
        generation: u64,
        metadata: &WorldMetadata,
        registry: &BlockRegistry,
    ) -> Result<WorldManifest, NativeGameplaySaveError<S::Error>> {
        let snapshot = self
            .build_gameplay_save_snapshot(metadata, registry)
            .map_err(NativeGameplaySaveError::Build)?;
        let saved_revisions: Vec<_> = snapshot
            .chunks
            .iter()
            .filter_map(|(position, _)| {
                self.runtime
                    .world()
                    .get_chunk(*position)
                    .map(|chunk| (*position, chunk.revision()))
            })
            .collect();
        let manifest = commit_snapshot(storage, generation, &snapshot)
            .map_err(NativeGameplaySaveError::Commit)?;
        for (position, revision) in saved_revisions {
            if self.runtime.world().chunk_is_dirty(position) == Some(true) {
                self.runtime.mark_chunk_saved(position, revision);
            }
        }
        Ok(manifest)
    }

    pub fn commit_current_world<S: GenerationWorldStorage>(
        &mut self,
        storage: &mut S,
    ) -> Result<WorldManifest, NativeGameplaySaveError<S::Error>> {
        let snapshot = self
            .build_gameplay_save_snapshot(&self.metadata, &self.content.blocks)
            .map_err(NativeGameplaySaveError::Build)?;
        let saved_revisions: Vec<_> = snapshot
            .chunks
            .iter()
            .filter_map(|(position, _)| {
                self.runtime
                    .world()
                    .get_chunk(*position)
                    .map(|chunk| (*position, chunk.revision()))
            })
            .collect();
        let manifest =
            commit_next_snapshot(storage, &snapshot).map_err(NativeGameplaySaveError::Commit)?;
        for (position, revision) in saved_revisions {
            self.runtime.mark_chunk_saved(position, revision);
        }
        Ok(manifest)
    }

    pub fn content(&self) -> &BaseGameContent {
        &self.content
    }

    pub fn world_metadata(&self) -> &WorldMetadata {
        &self.metadata
    }

    pub fn gameplay_report_state(&self) -> (u64, rustoria_gameplay::PlayerState) {
        (
            self.gameplay.session().tick_number(),
            self.gameplay.session().player(),
        )
    }

    /// Executes a stable, Rust-owned villager interaction code for an entity ID.
    pub fn interact_villager(&mut self, entity_id: u64, action: u8, trade_available: bool) -> bool {
        let Some(action) = interaction_kind_from_native_id(action) else {
            return false;
        };
        self.gameplay
            .session_mut()
            .interact_villager(
                &self.content.villages,
                rustoria_gameplay::EntityId(entity_id),
                action,
                trade_available,
            )
            .is_ok()
    }

    /// Marks a registered villager's quest as available through the authoritative session.
    pub fn offer_villager_quest(&mut self, entity_id: u64) -> bool {
        let changed = self
            .gameplay
            .session_mut()
            .offer_villager_quest(rustoria_gameplay::EntityId(entity_id))
            .is_ok();
        if changed {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        changed
    }

    /// Completes the active villager quest through the authoritative session.
    pub fn complete_villager_quest(&mut self, entity_id: u64) -> bool {
        let changed = self
            .gameplay
            .session_mut()
            .complete_villager_quest(rustoria_gameplay::EntityId(entity_id), &self.content.items)
            .is_ok();
        if changed {
            self.gameplay_revision = self.gameplay_revision.wrapping_add(1);
        }
        changed
    }

    /// Selects the closest registered villager to the authoritative player position.
    /// The interaction radius is supplied as a policy bound and validated by the Rust query.
    pub fn nearest_villager_id(&self, max_distance: f32) -> Option<u64> {
        let origin = self.gameplay.session().player().position;
        self.gameplay
            .session()
            .nearest_villager(origin, max_distance)
            .map(|snapshot| snapshot.entity.0)
    }

    /// Returns a stable, bounded dialogue-panel record for one villager.
    /// Fields: entity id, profession, activity, relationship points, interaction count,
    /// quest accepted, marriage status, and packed appearance code.
    pub fn villager_interaction_row(&self, entity_id: u64) -> Option<String> {
        let id = rustoria_gameplay::EntityId(entity_id);
        let snapshot = self
            .gameplay
            .session()
            .villager_presentation_snapshots()
            .into_iter()
            .find(|snapshot| snapshot.entity == id)?;
        let (activity, relationship, interactions, quest_accepted) =
            self.gameplay.session().villager_interaction_state(id)?;
        let quest_label = if quest_accepted {
            "Accepted"
        } else if activity == rustoria_content_registry::villages::VillagerActivity::QuestAvailable
        {
            "Available"
        } else {
            "None"
        };
        let marriage_label = match snapshot.marriage_status {
            rustoria_gameplay::VillagerMarriageStatus::Single => "Single",
            rustoria_gameplay::VillagerMarriageStatus::ProposalPending => "Proposal pending",
            rustoria_gameplay::VillagerMarriageStatus::MarriedToPlayer => "Married",
        };
        Some(format!(
            "VILLAGER|{}|{}|{}|{}|{}|{}|{}|{}",
            entity_id,
            villager_profession_label(snapshot.profession),
            villager_activity_label(activity),
            relationship,
            interactions,
            quest_label,
            marriage_label,
            snapshot
                .appearance
                .map(pack_villager_appearance)
                .unwrap_or(-1)
        ))
    }

    pub fn villager_appearance_code(&self, entity_id: u64) -> i64 {
        let Some(appearance) = self
            .gameplay
            .session()
            .villager_appearance(rustoria_gameplay::EntityId(entity_id))
        else {
            return -1;
        };
        pack_villager_appearance(appearance)
    }

    /// Builds the bounded world-space vertex batch consumed by the GLES model pass.
    pub fn villager_model_render_batch(
        &self,
    ) -> Option<rustoria_renderer::VillagerModelRenderBatch> {
        let snapshots = self.gameplay.session().villager_presentation_snapshots();
        let instances: Vec<_> = snapshots
            .into_iter()
            .filter_map(|snapshot| {
                Some(rustoria_renderer::VillagerModelInstance {
                    position: [
                        snapshot.position.x,
                        snapshot.position.y,
                        snapshot.position.z,
                    ],
                    appearance: snapshot.appearance?,
                })
            })
            .collect();
        rustoria_renderer::build_villager_model_render_batch(&instances)
    }

    /// Stable, checksummed presentation records for registered villagers.
    pub fn villager_render_snapshot(&self) -> Vec<u8> {
        let snapshots = self.gameplay.session().villager_presentation_snapshots();
        let mut bytes = Vec::with_capacity(
            VILLAGER_RENDER_HEADER_BYTES
                + snapshots.len() * VILLAGER_RENDER_RECORD_BYTES
                + VILLAGER_RENDER_TRAILER_BYTES,
        );
        bytes.extend_from_slice(&VILLAGER_RENDER_MAGIC);
        bytes.extend_from_slice(&VILLAGER_RENDER_VERSION.to_le_bytes());
        bytes.extend_from_slice(&(snapshots.len() as u16).to_le_bytes());
        for snapshot in snapshots {
            bytes.extend_from_slice(&snapshot.entity.0.to_le_bytes());
            for coordinate in [
                snapshot.position.x,
                snapshot.position.y,
                snapshot.position.z,
            ] {
                bytes.extend_from_slice(&coordinate.to_le_bytes());
            }
            let appearance = snapshot
                .appearance
                .map(pack_villager_appearance)
                .unwrap_or(-1);
            bytes.extend_from_slice(&appearance.to_le_bytes());
            bytes.push(profession_to_native_id(snapshot.profession));
            bytes.push(match snapshot.marriage_status {
                rustoria_gameplay::VillagerMarriageStatus::Single => 0,
                rustoria_gameplay::VillagerMarriageStatus::ProposalPending => 1,
                rustoria_gameplay::VillagerMarriageStatus::MarriedToPlayer => 2,
            });
            bytes.push(activity_to_native_id(snapshot.activity));
            bytes.push(snapshot.relationship_points);
        }
        let checksum = native_villager_digest64(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        debug_assert!(bytes.len() <= MAX_VILLAGER_RENDER_SNAPSHOT_BYTES);
        bytes
    }

    pub fn villager_marriage_status(&self, entity_id: u64) -> i32 {
        use rustoria_gameplay::VillagerMarriageStatus::*;
        match self
            .gameplay
            .session()
            .villager_marriage_status(rustoria_gameplay::EntityId(entity_id))
        {
            Some(Single) => 0,
            Some(ProposalPending) => 1,
            Some(MarriedToPlayer) => 2,
            None => -1,
        }
    }

    pub fn propose_villager_marriage(&mut self, entity_id: u64) -> bool {
        self.gameplay
            .session_mut()
            .propose_villager_marriage(rustoria_gameplay::EntityId(entity_id))
            .is_ok()
    }

    pub fn accept_villager_marriage(&mut self, entity_id: u64) -> bool {
        self.gameplay
            .session_mut()
            .accept_villager_marriage(rustoria_gameplay::EntityId(entity_id))
            .is_ok()
    }

    pub fn cancel_villager_marriage(&mut self, entity_id: u64) -> bool {
        self.gameplay
            .session_mut()
            .cancel_villager_marriage(rustoria_gameplay::EntityId(entity_id))
            .is_ok()
    }

    pub fn divorce_villager_from_player(&mut self, entity_id: u64) -> bool {
        self.gameplay
            .session_mut()
            .divorce_villager_from_player(rustoria_gameplay::EntityId(entity_id))
            .is_ok()
    }

    /// Applies a block edit on the session's owner thread.
    pub fn set_block(
        &mut self,
        x: i32,
        y: usize,
        z: i32,
        block: Block,
    ) -> Result<BlockEditResult, TerrainEditError> {
        self.runtime.set_block(x, y, z, block)
    }

    /// Returns the block currently under the authoritative first-person crosshair.
    pub fn targeted_block_position(&self) -> Option<[i32; 3]> {
        let direction = self.runtime.session().player_state().view_direction();
        self.runtime
            .session()
            .target_block(direction)
            .ok()
            .flatten()
            .map(|hit| hit.block_position)
    }

    /// Breaks the block under the authoritative first-person view.
    pub fn break_targeted_block(&mut self) -> bool {
        let direction = self.runtime.session().player_state().view_direction();
        self.runtime
            .session_mut()
            .break_targeted_block(direction)
            .is_ok()
    }

    /// Places the selected hotbar block against the currently targeted face.
    pub fn place_selected_block(&mut self) -> bool {
        let direction = self.runtime.session().player_state().view_direction();
        self.runtime
            .session_mut()
            .place_selected_block(direction)
            .is_ok()
    }

    /// Selects one of the nine persistent hotbar slots.
    pub fn select_hotbar_slot(&mut self, slot: u8) -> bool {
        self.runtime.session_mut().select_hotbar_slot(slot).is_ok()
    }

    /// Consumes food from the selected hotbar slot when Rust hunger rules allow it.
    pub fn consume_selected_food(&mut self) -> bool {
        self.runtime.session_mut().consume_selected_food().is_ok()
    }

    /// Returns the next currently-ready chunk mesh as packed XYZ/RGB bytes.
    ///
    /// The caller supplies a reusable vector and uploads the bytes to GLES on
    /// its context thread. Only meshes whose content revision changed are
    /// returned, so unchanged GPU buffers are not recopied every frame. The
    /// returned position identifies the GPU chunk buffer to replace.
    pub fn next_mesh_upload(&mut self, output: &mut Vec<u8>) -> Option<ChunkPosition> {
        while self.upload_cursor < self.mesh_positions.len() {
            let position = self.mesh_positions[self.upload_cursor];
            self.upload_cursor += 1;
            let Some(revision) = self.runtime.mesh_revision(position) else {
                continue;
            };
            if self.uploaded_mesh_revisions.get(&position).copied() == Some(revision) {
                continue;
            }
            if self.runtime.copy_mesh_vertices_packed(position, output) {
                self.pending_mesh_uploads.insert(position, revision);
                return Some(position);
            }
        }
        output.clear();
        None
    }

    /// Writes the next ready mesh directly into caller-owned storage.
    /// The Android JNI adapter supplies its reusable direct ByteBuffer slice,
    /// avoiding a second full-size Rust staging allocation and memory copy.
    pub fn next_mesh_upload_into(&mut self, output: &mut [u8]) -> Option<(ChunkPosition, usize)> {
        while self.upload_cursor < self.mesh_positions.len() {
            let position = self.mesh_positions[self.upload_cursor];
            self.upload_cursor += 1;
            let Some(revision) = self.runtime.mesh_revision(position) else {
                continue;
            };
            if self.uploaded_mesh_revisions.get(&position).copied() == Some(revision) {
                continue;
            }
            if let Some(byte_count) = self
                .runtime
                .copy_mesh_vertices_packed_into(position, output)
            {
                self.pending_mesh_uploads.insert(position, revision);
                return Some((position, byte_count));
            }
        }
        None
    }

    /// Confirms that GLES successfully replaced the chunk's GPU buffer.
    /// Failed uploads must not be acknowledged; they are offered again on a
    /// later tick. A stale acknowledgement is rejected if the CPU mesh changed.
    pub fn acknowledge_mesh_upload(&mut self, position: ChunkPosition) -> bool {
        let Some(pending_revision) = self.pending_mesh_uploads.remove(&position) else {
            return false;
        };
        if self.runtime.mesh_revision(position) != Some(pending_revision) {
            return false;
        }
        if self.gpu_memory.commit_upload(position, 0).is_none() {
            return false;
        }
        self.uploaded_mesh_revisions
            .insert(position, pending_revision);
        true
    }

    /// Peeks at the next GPU deletion notification without consuming it.
    /// The platform adapter must acknowledge only after copying the coordinates
    /// successfully to its output buffer.
    pub fn peek_gpu_removal(&self) -> Option<ChunkPosition> {
        self.pending_gpu_removals.front().copied()
    }

    /// Consumes the front deletion notification after the platform adapter
    /// has successfully delivered it to the GLES owner thread.
    pub fn acknowledge_gpu_removal(&mut self, position: ChunkPosition) -> bool {
        if self.pending_gpu_removals.front().copied() != Some(position) {
            return false;
        }
        self.pending_gpu_removals.pop_front();
        let _ = self.gpu_memory.release_active(position, true);
        true
    }

    /// Convenience drain for Rust-only callers that can consume infallibly.
    pub fn next_gpu_removal(&mut self) -> Option<ChunkPosition> {
        self.pending_gpu_removals.pop_front()
    }

    /// Releases renderer residency when the GLES owner evicts a buffer to
    /// satisfy its independent GPU-memory budget. The CPU mesh remains ready
    /// and will be offered for upload again on the next tick.
    pub fn release_mesh_upload(&mut self, position: ChunkPosition) -> bool {
        self.pending_mesh_uploads.remove(&position);
        self.uploaded_mesh_revisions.remove(&position).is_some()
    }

    /// Checks the Rust-owned GPU byte/resident budget before GLES allocation.
    pub fn can_reserve_gpu_upload(&self, position: ChunkPosition, bytes: usize) -> bool {
        self.gpu_memory.can_reserve_upload(position, bytes)
    }

    /// Charges a fixed renderer-owned GPU allocation against the shared budget.
    pub fn reserve_gpu_auxiliary_bytes(&mut self, bytes: usize) -> bool {
        self.gpu_memory.reserve_auxiliary(bytes)
    }

    /// Releases a fixed renderer allocation after its GLES buffer is deleted.
    pub fn release_gpu_auxiliary_bytes(&mut self, bytes: usize) -> bool {
        self.gpu_memory.release_auxiliary(bytes)
    }

    /// Reserves the complete replacement while the current VBO remains valid.
    pub fn reserve_gpu_upload(&mut self, position: ChunkPosition, bytes: usize) -> bool {
        self.gpu_memory.reserve_upload(position, bytes)
    }

    /// Cancels a staged upload and retains its charge if GLES deletion failed.
    pub fn cancel_gpu_upload(
        &mut self,
        position: ChunkPosition,
        staged_buffer_deleted: bool,
    ) -> bool {
        self.gpu_memory
            .cancel_upload(position, staged_buffer_deleted)
    }

    /// Releases an active VBO after its GLES deletion attempt.
    pub fn release_gpu_buffer(&mut self, position: ChunkPosition, buffer_deleted: bool) -> bool {
        self.gpu_memory
            .release_active(position, buffer_deleted)
            .is_some()
    }

    /// Releases a previously retired allocation after GLES confirms deletion.
    pub fn release_retired_gpu_bytes(&mut self, bytes: usize) -> bool {
        self.gpu_memory.release_retired_bytes(bytes)
    }

    /// Selects the least-recently-used resident in Rust, excluding a protected replacement.
    pub fn oldest_gpu_chunk(&self, protected: ChunkPosition) -> Option<ChunkPosition> {
        self.gpu_memory.oldest_evictable(protected)
    }

    pub fn mark_gpu_chunk_used(&mut self, position: ChunkPosition, frame: u64) -> bool {
        self.gpu_memory.mark_used(position, frame)
    }

    pub fn gpu_memory_stats(&self) -> GpuMemoryStats {
        self.gpu_memory.stats()
    }

    /// EGL context loss invalidates all GL names. CPU meshes remain available for re-upload.
    pub fn reset_gpu_context(&mut self) {
        self.gpu_memory.reset_context();
        self.uploaded_mesh_revisions.clear();
        self.pending_mesh_uploads.clear();
        self.pending_gpu_removals.clear();
    }

    /// Records one rendered-frame interval supplied by the GLES owner thread.
    /// Values outside the supported diagnostic range are ignored.
    pub fn record_frame_interval_ns(&mut self, frame_interval_ns: u64) -> bool {
        if !(4_000_000..=250_000_000).contains(&frame_interval_ns) {
            return false;
        }
        self.frame_metrics
            .record(frame_interval_ns as f32 / 1_000_000.0)
    }

    /// Rolling display-frame interval metrics; these are pacing estimates, not GPU timings.
    pub fn frame_metrics(&self) -> FrameMetrics {
        self.frame_metrics.metrics()
    }

    pub fn memory_stats(&self) -> TerrainMemoryStats {
        self.runtime.memory_stats()
    }

    pub fn loaded_chunk_count(&self) -> usize {
        self.runtime.world().chunk_count()
    }

    pub fn mesh_count(&self) -> usize {
        self.runtime.mesh_count()
    }
}

fn profession_to_native_id(profession: rustoria_content_registry::villages::Profession) -> u8 {
    use rustoria_content_registry::villages::Profession::*;
    match profession {
        None => 0,
        Farmer => 1,
        Fisher => 2,
        Shepherd => 3,
        Fletcher => 4,
        Librarian => 5,
        Cartographer => 6,
        Cleric => 7,
        Armorer => 8,
        Weaponsmith => 9,
        Toolsmith => 10,
        Butcher => 11,
        Leatherworker => 12,
        Mason => 13,
    }
}

fn activity_to_native_id(activity: rustoria_content_registry::villages::VillagerActivity) -> u8 {
    use rustoria_content_registry::villages::VillagerActivity::*;
    match activity {
        Idle => 0,
        FollowingPlayer => 1,
        WaitingAtHome => 2,
        Working => 3,
        Trading => 4,
        QuestAvailable => 5,
        QuestAccepted => 6,
        Gathering => 7,
        DefendingVillage => 8,
    }
}

fn native_villager_digest64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn natural_spawn_hash(mut value: u64) -> u64 {
    value ^= value >> 30;
    value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn sample_natural_spawn_light(
    world: &World,
    x: i32,
    y: usize,
    z: i32,
    daytime: bool,
) -> Option<u8> {
    let sample = world.light_at_world(x, y, z)?;
    Some(sample.block.max(if daytime { sample.sky } else { 0 }))
}

fn select_natural_spawn_key(
    content: &BaseGameContent,
    group: SpawnGroup,
    biome: TerrainBiome,
    light_level: u8,
    hash: u64,
) -> Option<ContentKey> {
    let eligible: Vec<_> = content
        .entities
        .entities()
        .filter(|(key, definition)| {
            definition.spawn_group == group
                && EntityKind::from_content_key(key.as_str()).is_some()
                && content.entities.ai_definition(key).is_some_and(|ai| {
                    ai.natural_spawn_weight_permille > 0
                        && ai.natural_spawn_min_light <= light_level
                        && ai.natural_spawn_max_light >= light_level
                })
                && natural_spawn_allowed_in_biome(key.as_str(), biome)
        })
        .map(|(key, _)| key.clone())
        .collect();
    if eligible.is_empty() {
        return None;
    }
    let selected = natural_spawn_hash(hash) as usize % eligible.len();
    eligible.get(selected).cloned()
}

fn find_aquatic_spawn_y(world: &World, x: i32, z: i32, hash: u64) -> Option<usize> {
    let sea_level = usize::from(rustoria_world::SEA_LEVEL);
    let span = sea_level.saturating_sub(2);
    if span == 0 {
        return None;
    }
    let start = (hash as usize) % span;
    (0..span)
        .map(|offset| 2 + (start + offset) % span)
        .find(|y| {
            world.get_block(x, *y, z) == Some(Block::WATER)
                && world.get_block(x, *y + 1, z) == Some(Block::WATER)
        })
}

fn find_cave_spawn_candidate(
    world: &World,
    x: i32,
    z: i32,
    surface_y: usize,
    daytime: bool,
) -> Option<(usize, u8)> {
    let upper = surface_y
        .saturating_sub(2)
        .min(rustoria_world::CHUNK_HEIGHT - 3);
    if upper <= 4 {
        return None;
    }
    for y in (4..upper).rev() {
        let clear =
            (0..3).all(|height| world.get_block(x, y + height, z).is_some_and(Block::is_air));
        if !clear {
            continue;
        }
        let roof_end = (y + 8).min(surface_y);
        if roof_end < y + 3
            || !(y + 3..=roof_end)
                .any(|roof_y| world.get_block(x, roof_y, z).is_some_and(Block::is_solid))
        {
            continue;
        }
        let Some(light_level) = sample_natural_spawn_light(world, x, y, z, daytime) else {
            continue;
        };
        if light_level <= 7 {
            return Some((y, light_level));
        }
    }
    None
}

fn natural_spawn_allowed_in_biome(key: &str, biome: TerrainBiome) -> bool {
    let name = key.rsplit(':').next().unwrap_or(key);
    match name {
        "husk" => biome == TerrainBiome::Desert,
        "stray" => biome == TerrainBiome::Taiga,
        "ocelot" => biome == TerrainBiome::Forest,
        "horse" | "donkey" | "zombie_horse" => {
            matches!(biome, TerrainBiome::Plains | TerrainBiome::Savanna)
        }
        "wolf" => matches!(
            biome,
            TerrainBiome::Plains | TerrainBiome::Forest | TerrainBiome::Taiga
        ),
        "rabbit" => true,
        "cow" | "sheep" | "pig" | "chicken" => biome != TerrainBiome::Desert,
        "mooshroom" | "guardian" | "elder_guardian" | "ghast" | "ender_dragon" | "wither"
        | "shulker" | "villager" | "iron_golem" | "snow_golem" | "giant" | "magma_cube" => false,
        _ => true,
    }
}

fn interaction_kind_from_native_id(value: u8) -> Option<InteractionKind> {
    Some(match value {
        0 => InteractionKind::Talk,
        1 => InteractionKind::Gift,
        2 => InteractionKind::Compliment,
        3 => InteractionKind::Flirt,
        4 => InteractionKind::Follow,
        5 => InteractionKind::Stay,
        6 => InteractionKind::Trade,
        7 => InteractionKind::Socialize,
        8 => InteractionKind::AskForHelp,
        9 => InteractionKind::AcceptQuest,
        10 => InteractionKind::ShareRumor,
        11 => InteractionKind::Celebrate,
        12 => InteractionKind::Emote,
        13 => InteractionKind::AskDirections,
        14 => InteractionKind::ShareMeal,
        15 => InteractionKind::InviteToGathering,
        16 => InteractionKind::Apologize,
        17 => InteractionKind::Warn,
        18 => InteractionKind::RequestAid,
        19 => InteractionKind::GiveQuestReward,
        20 => InteractionKind::Hire,
        21 => InteractionKind::Dismiss,
        22 => InteractionKind::JoinDefense,
        23 => InteractionKind::Work,
        _ => return None,
    })
}

fn pack_villager_appearance(appearance: VillagerAppearance) -> i64 {
    let style = match appearance.style {
        VillagerStyle::Classic => 0,
        VillagerStyle::Traveler => 1,
        VillagerStyle::Artisan => 2,
        VillagerStyle::Scholar => 3,
        VillagerStyle::Merchant => 4,
        VillagerStyle::Elder => 5,
        VillagerStyle::Youthful => 6,
    };
    let gender = match appearance.gender {
        VillagerGender::Masculine => 0,
        VillagerGender::Feminine => 1,
        VillagerGender::Neutral => 2,
    };
    let age = match appearance.age_group {
        VillagerAgeGroup::Youth => 0,
        VillagerAgeGroup::Adult => 1,
        VillagerAgeGroup::Elder => 2,
    };
    i64::from(style)
        | (i64::from(gender) << 8)
        | (i64::from(age) << 16)
        | (i64::from(appearance.face_variant) << 24)
        | (i64::from(appearance.outfit_variant) << 32)
        | (i64::from(appearance.accent_palette) << 40)
        | (i64::from(appearance.accessory_variant) << 48)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_session_migrates_legacy_inventory_slots_27_through_35() {
        let mut legacy_inventory = rustoria_world::PlayerInventory::default();
        let apple = rustoria_world::ItemStack::new(rustoria_world::ItemId::APPLE, 4).unwrap();
        legacy_inventory.set(35, apple).unwrap();

        let mut world = WorldSession::create(WorldMetadata::default_for_seed(510));
        world.set_inventory(legacy_inventory).unwrap();
        let mut native = NativeTerrainSession::from_session(world).unwrap();

        let inventory = native.gameplay.session().content_inventory().unwrap();
        let restored = inventory.slot(35).expect("legacy slot 35 must be migrated");
        assert_eq!(restored.item.as_str(), "rustoria:apple");
        assert_eq!(restored.count, 4);
        assert_eq!(native.tap_inventory_slot(35), 35);
        assert_eq!(native.inventory_selection_slot(), 35);
    }

    #[test]
    fn villager_panel_visibility_is_owned_by_native_session_and_defaults_closed() {
        let mut native = NativeTerrainSession::new(90);
        assert!(!native.villager_panel_is_open());
        native.set_villager_panel_open(true);
        assert!(native.villager_panel_is_open());
        native.set_villager_panel_open(false);
        assert!(!native.villager_panel_is_open());
    }

    #[test]
    fn transient_overlay_opening_is_exclusive_and_lifecycle_reset_clears_selection() {
        let mut native = NativeTerrainSession::new(91);
        native.set_item_browser_open(true);
        assert!(native.item_browser_is_open());
        assert_eq!(native.tap_inventory_slot(2), 2);
        assert_eq!(native.inventory_selection_slot(), 2);
        native.set_villager_panel_open(true);
        assert!(!native.item_browser_is_open());
        assert!(native.villager_panel_is_open());
        assert_eq!(native.inventory_selection_slot(), -1);
        native.set_item_browser_open(true);
        assert!(!native.villager_panel_is_open());
        assert!(native.item_browser_is_open());

        assert_eq!(native.tap_inventory_slot(4), 4);
        assert_eq!(native.inventory_selection_slot(), 4);
        assert!(native.set_hud_action_state(0, true));
        native.reset_transient_ui_state();

        assert!(!native.item_browser_is_open());
        assert!(!native.villager_panel_is_open());
        assert_eq!(native.inventory_selection_slot(), -1);
        assert_eq!(native.crafting_selection_slot(), -1);
        assert_eq!(native.hud_actions.take_frame(), Default::default());
    }

    #[test]
    fn transient_overlays_close_inventory_and_cannot_open_over_pause() {
        let mut native = NativeTerrainSession::new(92);
        native.gameplay.frame(
            GameFrameInput {
                inventory_pressed: true,
                ..GameFrameInput::default()
            },
            0.0,
        );
        assert!(native.gameplay.hud().inventory_open);
        native.set_item_browser_open(true);
        assert!(!native.gameplay.hud().inventory_open);
        assert!(native.item_browser_is_open());

        native.gameplay.frame(
            GameFrameInput {
                inventory_pressed: true,
                ..GameFrameInput::default()
            },
            0.0,
        );
        assert!(native.gameplay.hud().inventory_open);
        native.set_villager_panel_open(true);
        assert!(!native.gameplay.hud().inventory_open);
        assert!(!native.item_browser_is_open());
        assert!(native.villager_panel_is_open());

        native.gameplay.frame(
            GameFrameInput {
                pause_pressed: true,
                ..GameFrameInput::default()
            },
            0.0,
        );
        native.set_item_browser_open(true);
        assert!(native.gameplay.hud().pause_open);
        assert!(!native.item_browser_is_open());
        assert!(!native.villager_panel_is_open());
    }

    #[test]
    fn lifecycle_touch_reset_clears_pointer_ownership_and_held_hud_actions() {
        let mut native = NativeTerrainSession::new(89);
        let movement_pointer = [TouchPointerSample {
            id: 7,
            x: 12.0,
            y: 40.0,
        }];
        native.map_touch_event(0, 7, 1_000.0, 1.0, &movement_pointer);
        let moved_pointer = [TouchPointerSample {
            id: 7,
            x: 100.0,
            y: 40.0,
        }];
        let moving = native.map_touch_event(2, -1, 1_000.0, 1.0, &moved_pointer);
        assert!(moving[0] > 0.0);

        assert!(native.set_hud_action_state(0, true));
        assert!(native.set_hud_action_state(3, true));
        native.reset_touch_gesture();

        assert_eq!(
            native.map_touch_event(2, -1, 1_000.0, 1.0, &moved_pointer),
            [0.0; 5],
            "a pointer held before lifecycle cancellation must not retain movement",
        );
        assert_eq!(
            native.hud_actions.take_frame(),
            Default::default(),
            "held and one-shot HUD actions must be cleared together",
        );
    }

    #[test]
    fn automatic_spawn_biome_policy_keeps_specialized_archetypes_in_valid_regions() {
        assert!(natural_spawn_allowed_in_biome(
            "rustoria:husk",
            TerrainBiome::Desert
        ));
        assert!(!natural_spawn_allowed_in_biome(
            "rustoria:husk",
            TerrainBiome::Plains
        ));
        assert!(natural_spawn_allowed_in_biome(
            "rustoria:stray",
            TerrainBiome::Taiga
        ));
        assert!(!natural_spawn_allowed_in_biome(
            "rustoria:stray",
            TerrainBiome::Forest
        ));
        assert!(natural_spawn_allowed_in_biome(
            "rustoria:ocelot",
            TerrainBiome::Forest
        ));
        assert!(!natural_spawn_allowed_in_biome(
            "rustoria:ocelot",
            TerrainBiome::Savanna
        ));
    }

    #[test]
    fn aquatic_spawn_height_requires_two_consecutive_water_voxels() {
        let mut world = World::new();
        let mut chunk = rustoria_world::Chunk::new(ChunkPosition::default());
        chunk.set(8, 10, 8, Block::WATER);
        chunk.set(8, 11, 8, Block::WATER);
        world.insert_chunk(chunk);

        assert_eq!(find_aquatic_spawn_y(&world, 8, 8, 17), Some(10));
        world
            .get_chunk_mut(ChunkPosition::default())
            .unwrap()
            .set(8, 11, 8, Block::AIR);
        assert_eq!(find_aquatic_spawn_y(&world, 8, 8, 17), None);
    }

    #[test]
    fn cave_spawn_requires_dark_clear_space_with_a_nearby_roof() {
        let mut world = World::new();
        world.insert_chunk(rustoria_world::Chunk::new(ChunkPosition::default()));
        let chunk = world.get_chunk_mut(ChunkPosition::default()).unwrap();
        chunk.set(8, 5, 8, Block::STONE);
        chunk.set(8, 9, 8, Block::STONE);
        let lighting = chunk.lighting_mut();
        assert!(lighting.sky_mut().fill(0));
        assert!(lighting.block_mut().fill(0));

        assert_eq!(
            find_cave_spawn_candidate(&world, 8, 8, 20, true),
            Some((6, 0))
        );
    }

    #[test]
    fn automatic_spawn_hash_is_stable_and_coordinate_sensitive() {
        assert_eq!(natural_spawn_hash(91), natural_spawn_hash(91));
        assert_ne!(natural_spawn_hash(91), natural_spawn_hash(92));
    }

    #[test]
    fn native_natural_spawn_bridge_requires_a_registered_archetype() {
        let mut native = NativeTerrainSession::new(91);
        assert_eq!(
            native.try_spawn_registered_natural_entity(
                "rustoria:not_a_creature",
                Vec3::new(8.0, 1.0, 8.0),
                0,
            ),
            Err(EntitySpawnError::UnknownArchetype),
        );
        assert_eq!(
            native.try_spawn_registered_natural_entity(
                "rustoria:zombie",
                Vec3::new(8.0, 1.0, 8.0),
                0,
            ),
            Ok(None),
            "an unloaded candidate chunk must never receive a natural spawn",
        );
    }

    #[test]
    fn native_spawn_batch_rechecks_residency_and_clamps_attempt_budget() {
        let mut native = NativeTerrainSession::new(92);
        let candidates = (0..40)
            .map(|index| NaturalSpawnCandidate {
                key: ContentKey::new("rustoria:zombie").unwrap(),
                position: Vec3::new(8.0 + index as f32, 1.0, 8.0),
                light_level: 0,
                chunk_loaded: true,
            })
            .collect::<Vec<_>>();

        let report = native
            .try_spawn_registered_natural_batch(&candidates, usize::MAX)
            .unwrap();

        assert_eq!(report.attempted, MAX_NATURAL_SPAWN_ATTEMPTS_PER_BATCH);
        assert_eq!(report.spawned, 0);
        assert_eq!(
            native.try_spawn_registered_natural_batch(&candidates, 0),
            Ok(NaturalSpawnBatchReport::default())
        );
    }

    #[test]
    fn native_villager_bridge_exposes_appearance_and_marriage_transitions() {
        let mut native = NativeTerrainSession::new(72);
        let id = native
            .gameplay
            .session_mut()
            .spawn_entity(
                rustoria_gameplay::EntityKind::Villager,
                Vec3::new(4.0, 1.0, 4.0),
            )
            .unwrap();
        let appearance = native
            .content
            .villages
            .appearances()
            .iter()
            .find(|appearance| {
                appearance.gender == VillagerGender::Feminine
                    && appearance.age_group == VillagerAgeGroup::Adult
            })
            .unwrap()
            .clone();
        native
            .gameplay
            .session_mut()
            .register_villager_with_appearance(
                &native.content.villages,
                id,
                rustoria_content_registry::villages::Profession::Farmer,
                rustoria_gameplay::VillagerHome {
                    home: Vec3::new(2.0, 1.0, 2.0),
                    workstation: Vec3::new(8.0, 1.0, 8.0),
                    gathering_point: Vec3::new(6.0, 1.0, 6.0),
                },
                appearance,
            )
            .unwrap();

        native.gameplay.session_mut().player_mut().position = Vec3::new(4.0, 1.0, 3.0);
        assert_eq!(native.nearest_villager_id(2.0), Some(id.0));
        assert_eq!(native.nearest_villager_id(0.5), None);

        assert!(native.villager_appearance_code(id.0) >= 0);
        assert_eq!(native.villager_marriage_status(id.0), 0);
        let model_batch = native.villager_model_render_batch().unwrap();
        assert!(model_batch.vertex_count > 0);
        assert_eq!(
            model_batch.vertices.len(),
            model_batch.vertex_count * rustoria_renderer::VILLAGER_MODEL_VERTEX_STRIDE
        );
        let render_snapshot = native.villager_render_snapshot();
        assert_eq!(
            render_snapshot.len(),
            VILLAGER_RENDER_HEADER_BYTES
                + VILLAGER_RENDER_RECORD_BYTES
                + VILLAGER_RENDER_TRAILER_BYTES
        );
        assert_eq!(&render_snapshot[..4], b"RVSP");
        assert_eq!(
            u16::from_le_bytes([render_snapshot[6], render_snapshot[7]]),
            1
        );
        assert_eq!(
            u64::from_le_bytes(render_snapshot[8..16].try_into().unwrap()),
            id.0
        );
        let dialogue = native.villager_interaction_row(id.0).unwrap();
        let dialogue_fields: Vec<_> = dialogue.split('|').collect();
        assert_eq!(dialogue_fields.len(), 9);
        assert_eq!(dialogue_fields[0], "VILLAGER");
        assert_eq!(dialogue_fields[1], id.0.to_string());
        assert_eq!(dialogue_fields[2], "Farmer");
        assert_eq!(dialogue_fields[3], "Idle");
        assert_eq!(dialogue_fields[4], "0");
        assert_eq!(dialogue_fields[5], "0");
        assert_eq!(dialogue_fields[6], "None");
        assert_eq!(dialogue_fields[7], "Single");
        assert!(dialogue_fields[8].parse::<i64>().unwrap() >= 0);
        assert!(native.villager_interaction_row(u64::MAX).is_none());

        native
            .gameplay
            .session_mut()
            .content_inventory_mut()
            .unwrap()
            .insert_registered(
                ContentKey::new("rustoria:log").unwrap(),
                3,
                &native.content.items,
            )
            .unwrap();
        assert!(native.offer_villager_quest(id.0));
        assert!(native.interact_villager(id.0, 9, false));
        let accepted_quest = native.villager_interaction_row(id.0).unwrap();
        let accepted_fields: Vec<_> = accepted_quest.split('|').collect();
        assert_eq!(accepted_fields[2], "Farmer");
        assert_eq!(accepted_fields[3], "Quest accepted");
        assert_eq!(accepted_fields[6], "Accepted");
        assert!(native.complete_villager_quest(id.0));
        let completed_quest = native.villager_interaction_row(id.0).unwrap();
        let completed_fields: Vec<_> = completed_quest.split('|').collect();
        assert_eq!(completed_fields[3], "Idle");
        assert_eq!(completed_fields[6], "None");
        native.gameplay.session_mut().tick_villagers();
        native.gameplay.session_mut().tick_villagers();

        assert!(!native.interact_villager(id.0, 255, false));
        for _ in 0..16 {
            assert!(native.interact_villager(id.0, 1, false));
            native.gameplay.session_mut().tick_villagers();
            native.gameplay.session_mut().tick_villagers();
        }
        assert!(native.propose_villager_marriage(id.0));
        assert_eq!(native.villager_marriage_status(id.0), 1);
        assert!(native.accept_villager_marriage(id.0));
        assert_eq!(native.villager_marriage_status(id.0), 2);
        assert!(native.divorce_villager_from_player(id.0));
        assert_eq!(native.villager_marriage_status(id.0), 0);
    }

    #[test]
    fn hud_use_action_fires_selected_throwable_and_renders_projectile() {
        let mut native = NativeTerrainSession::new(44);
        let ammunition = ContentKey::new("rustoria:arrow").unwrap();
        let NativeTerrainSession {
            gameplay, content, ..
        } = &mut native;
        gameplay
            .session_mut()
            .content_inventory_mut()
            .unwrap()
            .insert_registered(ammunition, 2, &content.items)
            .unwrap();

        assert!(native.set_hud_action_state(6, true));
        let report = native.gameplay_frame(GameFrameInput::default(), 0.0);
        assert!(report.world_input_enabled);
        let selected = native
            .gameplay
            .session()
            .content_inventory()
            .unwrap()
            .selected_stack()
            .unwrap();
        assert_eq!(selected.count, 1);
        assert_eq!(native.projectile_render_snapshots().len(), 1);

        let render = native.dropped_item_render_snapshot();
        assert_eq!(render.len(), rustoria_renderer::DROPPED_ITEM_RECORD_BYTES);
        assert_eq!(u16::from_le_bytes(render[10..12].try_into().unwrap()), 1);

        assert!(native.set_hud_action_state(6, true));
        let _ = native.gameplay_frame(GameFrameInput::default(), 0.0);
        assert!(native
            .gameplay
            .session()
            .content_inventory()
            .unwrap()
            .selected_stack()
            .is_none());
        assert!(!native.fire_selected_projectile(18.0));
    }

    #[test]
    fn native_session_exposes_authoritative_projectile_render_snapshots() {
        let mut native = NativeTerrainSession::new(43);
        let projectile = ContentKey::new("rustoria:arrow").unwrap();
        native
            .gameplay
            .session_mut()
            .spawn_projectile(
                &native.content.entities,
                &projectile,
                Vec3::new(1.0, 2.0, 3.0),
                Vec3::new(6.0, 3.0, 0.0),
                None,
            )
            .unwrap();

        let snapshots = native.projectile_render_snapshots();
        assert_eq!(snapshots.len(), 1);
        assert_eq!(snapshots[0].id.0, 1);
        assert_eq!(
            snapshots[0].kind,
            rustoria_content_registry::ProjectileKind::Arrow
        );
        assert_eq!(snapshots[0].position, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(snapshots[0].velocity, Vec3::new(6.0, 3.0, 0.0));
        let render = native.dropped_item_render_snapshot();
        let yaw = f32::from_le_bytes(render[28..32].try_into().unwrap());
        let pitch = f32::from_le_bytes(render[32..36].try_into().unwrap());
        assert!((yaw - std::f32::consts::FRAC_PI_2).abs() < 0.0001);
        assert!((pitch - 3.0_f32.atan2(6.0)).abs() < 0.0001);
        assert_eq!(snapshots[0].owner, None);
    }

    #[test]
    fn dropped_item_render_snapshot_is_bounded_stable_and_little_endian() {
        let mut native = NativeTerrainSession::new(41);
        let item = ContentKey::new("rustoria:stick").unwrap();
        let max_stack = native.content.items.item(&item).unwrap().max_stack;
        native
            .gameplay
            .session_mut()
            .dropped_items_mut()
            .spawn_stack(item, 7, max_stack, [1.25, 2.5, -3.75], [0.0; 3])
            .unwrap();

        let snapshot = native.dropped_item_render_snapshot();
        assert_eq!(snapshot.len(), 36);
        assert_eq!(u64::from_le_bytes(snapshot[0..8].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(snapshot[8..10].try_into().unwrap()), 10);
        assert_eq!(u16::from_le_bytes(snapshot[10..12].try_into().unwrap()), 7);
        let position: [f32; 3] = std::array::from_fn(|index| {
            let offset = 12 + index * 4;
            f32::from_le_bytes(snapshot[offset..offset + 4].try_into().unwrap())
        });
        assert_eq!(position, [1.25, 2.5, -3.75]);
        assert_eq!(u32::from_le_bytes(snapshot[24..28].try_into().unwrap()), 0);
        assert_eq!(
            f32::from_le_bytes(snapshot[28..32].try_into().unwrap()),
            0.0
        );
        assert_eq!(
            f32::from_le_bytes(snapshot[32..36].try_into().unwrap()),
            0.0
        );
    }

    #[test]
    fn native_targeting_and_break_actions_use_the_authoritative_player_view() {
        let position = ChunkPosition { x: 0, z: 0 };
        let mut world = WorldSession::create(rustoria_world::WorldMetadata::default_for_seed(91));
        world
            .insert_chunk(crate::world::Chunk::new(position))
            .unwrap();
        world.edit_block(0, 65, 3, Block::STONE).unwrap();

        let mut native = NativeTerrainSession::from_session(world)
            .expect("single-chunk world fits runtime budget");
        assert_eq!(native.targeted_block_position(), Some([0, 65, 3]));
        assert!(native.break_targeted_block());
        assert_eq!(
            native.world_session().world().get_block(0, 65, 3),
            Some(Block::AIR)
        );
        assert!(native.world_session().is_dirty());
    }

    #[test]
    fn storage_opened_world_session_remains_the_native_runtime_authority() {
        let position = ChunkPosition { x: -2, z: 4 };
        let mut world = WorldSession::create(rustoria_world::WorldMetadata::default_for_seed(808));
        world
            .insert_chunk(crate::world::Chunk::new(position))
            .unwrap();
        world.edit_block(-31, 12, 65, Block::STONE).unwrap();

        let native = NativeTerrainSession::from_session(world)
            .expect("single-chunk world fits runtime budget");
        assert_eq!(native.world_session().metadata().seed, 808);
        assert_eq!(
            native.world_session().world().get_block(-31, 12, 65),
            Some(Block::STONE)
        );
        assert!(native.world_session().is_dirty());
    }

    #[test]
    fn native_save_queue_upgrades_priority_and_preserves_edits_during_io() {
        let mut session = NativeTerrainSession::new(31);
        let position = ChunkPosition { x: 0, z: 0 };
        session
            .world_session_mut()
            .insert_chunk(crate::world::Chunk::new(position))
            .unwrap();
        session.request_save(SaveReason::Autosave).unwrap();
        session.request_save(SaveReason::Close).unwrap();

        let first = session.prepare_next_save().unwrap().unwrap();
        assert_eq!(first.job.reason, SaveReason::Close);
        assert_eq!(first.snapshot.generation, 1);

        // This edit happens after capture, while the worker would be committing.
        session
            .world_session_mut()
            .edit_block(1, 4, 1, Block::STONE)
            .unwrap();
        let finished = session.finish_save(first, true).unwrap();
        assert!(finished.follow_up_queued);

        let second = session.prepare_next_save().unwrap().unwrap();
        assert_eq!(second.job.reason, SaveReason::Autosave);
        assert_eq!(second.snapshot.generation, 2);
        assert!(session.world_session().is_dirty());
        assert!(!session.finish_save(second, false).unwrap().succeeded);
        assert!(session.world_session().is_dirty());
        assert!(session.save_queue.is_idle());
    }

    #[test]
    fn inventory_mutation_during_gameplay_save_queues_a_follow_up_without_a_simulation_tick() {
        let mut session = NativeTerrainSession::new(55);
        let key = ContentKey::new("rustoria:log").unwrap();
        let mut slots = std::array::from_fn(|_| None);
        slots[0] = Some(CraftingStack {
            item: key,
            count: 4,
        });
        let inventory = ContentInventory::from_snapshot(slots, 0, &session.content.items).unwrap();
        session
            .gameplay
            .session_mut()
            .restore_content_inventory(inventory);

        let mut ticket = session.prepare_gameplay_save_ticket().unwrap();
        ticket.mark_committed(1);
        assert_eq!(session.gameplay.session().tick_number(), 0);

        assert!(session.move_inventory_to_crafting(0, 0, 1));
        assert_eq!(session.gameplay.session().tick_number(), 0);
        assert_eq!(
            session.complete_gameplay_save_ticket(ticket, true),
            Some(true)
        );
    }

    #[test]
    fn crafting_grid_selection_moves_stack_back_to_inventory_on_next_tap() {
        let mut native = NativeTerrainSession::new(56);
        let key = ContentKey::new("rustoria:log").unwrap();
        let mut slots = std::array::from_fn(|_| None);
        slots[0] = Some(CraftingStack {
            item: key,
            count: 4,
        });
        let inventory = ContentInventory::from_snapshot(slots, 0, &native.content.items).unwrap();
        native
            .gameplay
            .session_mut()
            .restore_content_inventory(inventory);

        assert_eq!(native.tap_inventory_slot(0), 0);
        assert!(native.tap_crafting_slot(0));
        assert_eq!(native.crafting_state()[1], 4);
        assert_eq!(native.crafting_selection_slot(), -1);
        assert!(native.select_crafting_slot(0));
        assert_eq!(native.crafting_selection_slot(), 0);
        assert_eq!(native.tap_inventory_slot(1), -1);
        assert_eq!(native.crafting_selection_slot(), -1);
        assert_eq!(native.crafting_state()[1], 0);
        let inventory = native
            .gameplay
            .session()
            .content_inventory()
            .expect("content inventory remains authoritative");
        assert_eq!(inventory.slot(1).unwrap().count, 4);
    }

    #[test]
    fn inventory_drag_routes_all_supported_endpoints_through_rust_transactions() {
        let mut native = NativeTerrainSession::new(58);
        let key = ContentKey::new("rustoria:log").unwrap();
        let mut slots = std::array::from_fn(|_| None);
        slots[35] = Some(CraftingStack {
            item: key,
            count: 4,
        });
        let inventory = ContentInventory::from_snapshot(slots, 0, &native.content.items).unwrap();
        native
            .gameplay
            .session_mut()
            .restore_content_inventory(inventory);

        assert_eq!(native.tap_inventory_slot(4), 4);
        assert!(native.apply_inventory_drag(
            InventoryDragEndpoint::Inventory(35),
            InventoryDragEndpoint::Inventory(0),
        ));
        assert_eq!(
            native
                .gameplay
                .session()
                .content_inventory()
                .unwrap()
                .slot(0)
                .unwrap()
                .count,
            4
        );
        assert_eq!(native.inventory_selection_slot(), -1);

        assert!(native.apply_inventory_drag(
            InventoryDragEndpoint::Inventory(0),
            InventoryDragEndpoint::Crafting(0),
        ));
        assert_eq!(native.crafting_state()[1], 4);

        assert!(native.apply_inventory_drag(
            InventoryDragEndpoint::Crafting(0),
            InventoryDragEndpoint::Inventory(35),
        ));
        let inventory = native.gameplay.session().content_inventory().unwrap();
        assert_eq!(inventory.slot(35).unwrap().count, 4);
        assert!(inventory.slot(0).is_none());

        assert!(!native.apply_inventory_drag(
            InventoryDragEndpoint::Crafting(0),
            InventoryDragEndpoint::Crafting(1),
        ));
        assert_eq!(native.tap_inventory_slot(3), 3);
        assert!(!native.apply_inventory_drag(
            InventoryDragEndpoint::Inventory(CRAFTING_INVENTORY_SLOTS),
            InventoryDragEndpoint::Inventory(0),
        ));
        assert_eq!(native.inventory_selection_slot(), 3);
    }

    #[test]
    fn crafting_grid_selection_rejects_empty_and_out_of_range_cells() {
        let mut native = NativeTerrainSession::new(57);
        assert!(!native.select_crafting_slot(0));
        assert!(!native.select_crafting_slot(CRAFTING_GRID_SLOTS));
        assert_eq!(native.crafting_selection_slot(), -1);
    }

    #[test]
    fn records_valid_rendered_frame_intervals_and_ignores_invalid_ones() {
        let mut session = NativeTerrainSession::new(9);
        assert!(session.record_frame_interval_ns(16_666_667));
        assert!(session.record_frame_interval_ns(20_000_000));
        assert!(!session.record_frame_interval_ns(0));
        let metrics = session.frame_metrics();
        assert_eq!(metrics.samples, 2);
        assert!((metrics.average_frame_ms - 18.333334).abs() < 0.01);
        assert_eq!(metrics.worst_frame_ms, 20.0);
    }

    #[test]
    fn gpu_resident_limit_preserves_one_full_replacement_slot() {
        assert_eq!(MAX_GPU_RESIDENT_CHUNKS, 15);
        assert_eq!(MAX_GPU_MESH_BYTES, 24 * 1024 * 1024);
    }

    #[test]
    fn mesh_position_scratch_reserves_the_full_cpu_resident_set() {
        let session = NativeTerrainSession::new(20);
        assert!(session.mesh_positions.capacity() >= 96);
    }

    #[test]
    fn mesh_upload_set_is_bounded_to_nearest_gpu_resident_chunks() {
        let mut session = NativeTerrainSession::new(20);
        for x in -24..=24 {
            let position = ChunkPosition { x, z: 0 };
            session.runtime.meshes.insert(
                position,
                crate::renderer::ChunkMesh {
                    vertices: Vec::new(),
                    indices: Vec::new(),
                },
            );
            session.runtime.mesh_revisions.insert(position, 1);
        }

        session.tick(ChunkPosition::default());

        assert_eq!(session.mesh_positions.len(), MAX_GPU_RESIDENT_CHUNKS);
        assert!(session
            .mesh_positions
            .iter()
            .all(|position| position.x.abs() <= 7));
        assert!(session.mesh_positions.contains(&ChunkPosition::default()));
    }

    #[test]
    fn leaving_nearest_gpu_set_queues_removal_before_forgetting_residency() {
        let mut session = NativeTerrainSession::new(18);
        for x in -7..=7 {
            let position = ChunkPosition { x, z: 0 };
            session.runtime.meshes.insert(
                position,
                crate::renderer::ChunkMesh {
                    vertices: Vec::new(),
                    indices: Vec::new(),
                },
            );
            session.runtime.mesh_revisions.insert(position, 1);
        }
        let far = ChunkPosition { x: 100, z: 0 };
        session.runtime.meshes.insert(
            far,
            crate::renderer::ChunkMesh {
                vertices: Vec::new(),
                indices: Vec::new(),
            },
        );
        session.runtime.mesh_revisions.insert(far, 1);
        session.uploaded_mesh_revisions.insert(far, 1);

        session.tick(ChunkPosition::default());

        assert_eq!(session.peek_gpu_removal(), Some(far));
        assert!(!session.uploaded_mesh_revisions.contains_key(&far));
    }

    #[test]
    fn full_gpu_removal_queue_retains_residency_until_a_slot_opens() {
        let mut session = NativeTerrainSession::new(19);
        for x in -7..=7 {
            let position = ChunkPosition { x, z: 0 };
            session.runtime.meshes.insert(
                position,
                crate::renderer::ChunkMesh {
                    vertices: Vec::new(),
                    indices: Vec::new(),
                },
            );
            session.runtime.mesh_revisions.insert(position, 1);
        }
        let far = ChunkPosition { x: 100, z: 0 };
        session.runtime.meshes.insert(
            far,
            crate::renderer::ChunkMesh {
                vertices: Vec::new(),
                indices: Vec::new(),
            },
        );
        session.runtime.mesh_revisions.insert(far, 1);
        session.uploaded_mesh_revisions.insert(far, 1);
        for index in 0..MAX_PENDING_GPU_REMOVALS {
            session.pending_gpu_removals.push_back(ChunkPosition {
                x: 1_000 + index as i32,
                z: 0,
            });
        }

        session.tick(ChunkPosition::default());

        assert_eq!(session.pending_gpu_removals.len(), MAX_PENDING_GPU_REMOVALS);
        assert!(session.uploaded_mesh_revisions.contains_key(&far));
    }

    #[test]
    fn unacknowledged_mesh_upload_is_offered_again_after_next_tick() {
        let mut session = NativeTerrainSession::new(21);
        let position = ChunkPosition { x: 3, z: -2 };
        let mesh = crate::renderer::ChunkMesh {
            vertices: vec![
                crate::renderer::PackedMeshVertex {
                    position: [0, 0, 0],
                    color: [1, 2, 3],
                    atlas_tile_index: crate::renderer::NO_ATLAS_TILE,
                },
                crate::renderer::PackedMeshVertex {
                    position: [1, 0, 0],
                    color: [1, 2, 3],
                    atlas_tile_index: crate::renderer::NO_ATLAS_TILE,
                },
                crate::renderer::PackedMeshVertex {
                    position: [0, 1, 0],
                    color: [1, 2, 3],
                    atlas_tile_index: crate::renderer::NO_ATLAS_TILE,
                },
            ],
            indices: vec![0, 1, 2],
        };
        session.runtime.meshes.insert(position, mesh);
        session.runtime.mesh_revisions.insert(position, 4);
        session.mesh_positions.push(position);

        let mut output = [0u8; 30];
        assert_eq!(
            session.next_mesh_upload_into(&mut output),
            Some((position, 30))
        );
        // Simulate GLES upload failure: deliberately do not acknowledge.
        session.tick(ChunkPosition::default());
        assert_eq!(
            session.next_mesh_upload_into(&mut output),
            Some((position, 30))
        );
    }

    #[test]
    fn acknowledged_mesh_upload_is_not_repeated_without_a_revision_change() {
        let mut session = NativeTerrainSession::new(22);
        let position = ChunkPosition { x: -3, z: 2 };
        let mesh = crate::renderer::ChunkMesh {
            vertices: vec![
                crate::renderer::PackedMeshVertex {
                    position: [0, 0, 0],
                    color: [4, 5, 6],
                    atlas_tile_index: crate::renderer::NO_ATLAS_TILE,
                },
                crate::renderer::PackedMeshVertex {
                    position: [1, 0, 0],
                    color: [4, 5, 6],
                    atlas_tile_index: crate::renderer::NO_ATLAS_TILE,
                },
                crate::renderer::PackedMeshVertex {
                    position: [0, 1, 0],
                    color: [4, 5, 6],
                    atlas_tile_index: crate::renderer::NO_ATLAS_TILE,
                },
            ],
            indices: vec![0, 1, 2],
        };
        session.runtime.meshes.insert(position, mesh);
        session.runtime.mesh_revisions.insert(position, 9);
        session.mesh_positions.push(position);

        let mut output = [0u8; 30];
        assert_eq!(
            session.next_mesh_upload_into(&mut output),
            Some((position, 30))
        );
        assert!(session.reserve_gpu_upload(position, 30));
        assert!(session.acknowledge_mesh_upload(position));
        session.tick(ChunkPosition::default());
        assert_eq!(session.next_mesh_upload_into(&mut output), None);
    }

    #[test]
    fn native_session_gpu_ledger_tracks_replace_retire_and_context_reset() {
        let mut session = NativeTerrainSession::new(31);
        let position = ChunkPosition { x: -4, z: 9 };

        session.runtime.mesh_revisions.insert(position, 1);
        session.pending_mesh_uploads.insert(position, 1);
        assert!(session.reserve_gpu_upload(position, 128));
        assert!(session.acknowledge_mesh_upload(position));
        assert_eq!(session.gpu_memory_stats().active_bytes, 128);

        session.runtime.mesh_revisions.insert(position, 2);
        session.pending_mesh_uploads.insert(position, 2);
        assert!(session.reserve_gpu_upload(position, 256));
        assert!(session.acknowledge_mesh_upload(position));
        assert_eq!(session.gpu_memory_stats().active_bytes, 256);
        assert_eq!(session.gpu_memory_stats().retired_bytes, 128);
        assert!(session.release_retired_gpu_bytes(128));

        assert!(session.release_gpu_buffer(position, false));
        assert_eq!(session.gpu_memory_stats().active_bytes, 0);
        assert_eq!(session.gpu_memory_stats().retired_bytes, 256);
        session.reset_gpu_context();
        assert_eq!(session.gpu_memory_stats(), GpuMemoryStats::default());
    }

    #[test]
    fn gpu_removal_is_retained_until_explicit_acknowledgement() {
        let mut session = NativeTerrainSession::new(11);
        let position = ChunkPosition { x: 4, z: -3 };
        session.pending_gpu_removals.push_back(position);

        assert_eq!(session.peek_gpu_removal(), Some(position));
        assert_eq!(session.peek_gpu_removal(), Some(position));
        assert!(!session.acknowledge_gpu_removal(ChunkPosition::default()));
        assert_eq!(session.peek_gpu_removal(), Some(position));
        assert!(session.acknowledge_gpu_removal(position));
        assert_eq!(session.peek_gpu_removal(), None);
        assert!(!session.acknowledge_gpu_removal(position));
    }

    #[test]
    fn renderer_release_is_idempotent_and_clears_pending_acknowledgement() {
        let mut session = NativeTerrainSession::new(13);
        let position = ChunkPosition { x: -2, z: 5 };
        session.pending_mesh_uploads.insert(position, 7);
        session.uploaded_mesh_revisions.insert(position, 6);

        assert!(session.release_mesh_upload(position));
        assert!(!session.release_mesh_upload(position));
        assert!(!session.pending_mesh_uploads.contains_key(&position));
        assert!(!session.uploaded_mesh_revisions.contains_key(&position));
    }

    #[test]
    fn stale_mesh_acknowledgement_does_not_mark_gpu_resident() {
        let mut session = NativeTerrainSession::new(17);
        let position = ChunkPosition { x: 8, z: -4 };
        session.pending_mesh_uploads.insert(position, 99);

        assert!(!session.acknowledge_mesh_upload(position));
        assert!(!session.uploaded_mesh_revisions.contains_key(&position));
        assert!(!session.pending_mesh_uploads.contains_key(&position));
    }

    #[test]
    fn saturated_gpu_removal_queue_applies_upload_backpressure() {
        let mut session = NativeTerrainSession::new(19);
        for index in 0..MAX_PENDING_GPU_REMOVALS {
            session.pending_gpu_removals.push_back(ChunkPosition {
                x: index as i32,
                z: -(index as i32),
            });
        }

        let upload_budget =
            session.tick_with_frame_interval(ChunkPosition::default(), 16_666_667, 16_666_667);

        assert_eq!(session.pending_gpu_removals.len(), MAX_PENDING_GPU_REMOVALS);
        assert_eq!(upload_budget, 0);
    }

    #[test]
    fn session_starts_with_bounded_mobile_defaults() {
        let mut session = NativeTerrainSession::new(7);
        let report = session.tick(ChunkPosition::default());
        assert!(report.generation_jobs_submitted <= 2);
        assert!(report.mesh_jobs_submitted <= 2);
        assert!(session.loaded_chunk_count() <= 96);
        let mut upload = Vec::with_capacity(256);
        upload.extend_from_slice(&[9, 8, 7]);
        assert_eq!(session.next_mesh_upload(&mut upload), None);
        assert!(upload.is_empty());
        assert!(upload.capacity() >= 256);
        assert!(!session.acknowledge_mesh_upload(ChunkPosition::default()));
    }

    #[test]
    fn native_session_exposes_persisted_player_pose() {
        let mut session = NativeTerrainSession::new(23);
        session.set_player_view_rotation(45.0, -20.0).unwrap();
        let pose = session.player_pose();
        assert_eq!(&pose[3..], &[45.0, -20.0]);
    }
    #[test]
    fn native_session_exposes_player_view_direction() {
        let mut session = NativeTerrainSession::new(29);
        session.set_player_view_rotation(90.0, 0.0).unwrap();
        let direction = session.player_view_direction();
        assert!((direction[0] + 1.0).abs() < 0.001);
        assert!(direction[1].abs() < 0.001);
        assert!(direction[2].abs() < 0.001);
    }

    #[test]
    fn item_browser_recipe_rows_expose_real_inputs_and_outputs_from_registry() {
        let session = NativeTerrainSession::new(37);
        let producing = session.item_browser_recipe_rows("rustoria:planks", 0);
        assert_eq!(producing[0], "META|3");
        assert!(producing.iter().any(|row| {
            row.starts_with("RECIPE|rustoria:recipe_planks_from_log|rustoria:planks|4|")
                && row.contains("rustoria:log=1")
        }));
        assert!(producing
            .iter()
            .any(|row| row.contains("rustoria:recipe_spruce_planks_from_log")));
        assert!(producing
            .iter()
            .any(|row| row.contains("rustoria:recipe_acacia_planks_from_log")));

        let consuming = session.item_browser_recipe_rows("rustoria:log", 1);
        assert_eq!(consuming[0], "META|1");
        assert!(consuming[1].contains("|rustoria:planks|4|"));
        assert_eq!(
            session.item_browser_recipe_rows("invalid", 0),
            vec!["META|0"]
        );
        assert_eq!(
            session.item_browser_recipe_rows("rustoria:planks", 9),
            vec!["META|0"]
        );
    }

    #[test]
    fn item_browser_page_is_bounded_filtered_and_uses_stable_content_keys() {
        let mut session = NativeTerrainSession::new(31);
        let rows = session.item_browser_page_rows("IRON", 1, 0, 1);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], "META|1|0|1");
        assert!(rows[1].starts_with("ITEM|rustoria:iron_ore|rustoria:block_iron_ore|blocks|64|"));

        let invalid_category = session.item_browser_page_rows("", 9, 0, 16);
        assert_eq!(invalid_category, vec!["META|0|0|0"]);
        let capped = session.item_browser_page_rows("", 0, 0, usize::MAX);
        assert!(capped.len() <= rustoria_content_registry::ITEM_BROWSER_MAX_PAGE_SIZE + 1);
        assert_eq!(capped[0], "META|65|0|64");
    }
    #[test]
    fn native_session_generates_village_in_bounded_loaded_chunk_batches() {
        let config = StreamingConfig {
            view_distance_chunks: 4,
            preload_margin_chunks: 0,
            max_loaded_chunks: 64,
            max_generation_jobs: 2,
        };
        let terrain_config = rustoria_world::TerrainConfig {
            base_height: 64,
            amplitude: 0,
            cell_size: 24,
        };
        let mut runtime = TerrainRuntime::new_with_terrain_config(
            0xBEEF,
            terrain_config,
            config,
            8 * 1024 * 1024,
        )
        .unwrap();
        let mut world = rustoria_world::World::new();
        for x in 0..8 {
            for z in 0..8 {
                world.insert_chunk(rustoria_world::Chunk::new(ChunkPosition { x, z }));
            }
        }
        runtime
            .restore_world(world, ChunkPosition { x: 4, z: 4 })
            .unwrap();
        let mut native = NativeTerrainSession::from_runtime(runtime, config);
        native.gameplay.session_mut().player_mut().position = Vec3::new(64.0, 65.0, 64.0);

        assert!(native.tick_village_generation());
        assert!(
            native
                .gameplay
                .session()
                .village_region_stamped_chunk_count(0, 0)
                <= 2
        );
        for _ in 0..40 {
            native.tick_village_generation();
            if native
                .gameplay
                .session()
                .village_region_population_spawned(0, 0)
            {
                break;
            }
        }
        assert!(native
            .gameplay
            .session()
            .village_region_stamp_complete(0, 0));
        assert!(native
            .gameplay
            .session()
            .village_region_population_spawned(0, 0));
        assert!(!native
            .gameplay
            .session()
            .villager_presentation_snapshots()
            .is_empty());
    }
    #[test]
    fn terrain_streaming_cadence_is_owned_by_rust() {
        let mut native = NativeTerrainSession::new(93);
        let center = ChunkPosition { x: 0, z: 0 };
        assert!(native.tick_with_frame_clock(center, 1_000_000_000, 16_000_000, 16_000_000) >= 0);
        assert_eq!(
            native.tick_with_frame_clock(center, 1_010_000_000, 16_000_000, 16_000_000),
            -1,
        );
        assert!(native.tick_with_frame_clock(center, 1_033_000_000, 16_000_000, 16_000_000) >= 0);
    }

}
