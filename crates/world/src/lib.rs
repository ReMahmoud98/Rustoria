//! Portable voxel-world primitives for Rustoria.

pub mod atomic_replace;
pub mod block;
pub mod chunk;
pub mod chunk_codec;
pub mod crafting;
pub mod food;
pub mod game_mode;
pub mod inventory;
pub mod item;
pub mod lighting;
pub mod lighting_scheduler;
pub mod manager;
pub mod manifest;
pub mod metadata;
pub mod persistence;
pub mod player;
pub mod save_queue;
pub mod session;
pub mod storage_policy;
pub mod streaming;
pub mod terrain;
pub mod transaction;
pub mod world;
pub mod world_rules;

#[cfg(not(target_os = "android"))]
pub mod fs_storage;

pub use block::Block;
pub use chunk::{Chunk, ChunkPosition, CHUNK_DEPTH, CHUNK_HEIGHT, CHUNK_WIDTH};
pub use chunk_codec::{
    ChunkCodecError, CHUNK_BLOCK_COUNT, CHUNK_ENCODED_SIZE, CHUNK_FORMAT_VERSION,
    CHUNK_HEADER_SIZE, LEGACY_CHUNK_BLOCK_COUNT, LEGACY_CHUNK_ENCODED_SIZE,
    LEGACY_CHUNK_FORMAT_VERSION, LEGACY_CHUNK_HEIGHT, PREVIOUS_CHUNK_ENCODED_SIZE,
    PREVIOUS_CHUNK_FORMAT_VERSION,
};
pub use crafting::{
    craft_once, recipe_definition, CraftingError, RecipeDefinition, RecipeId, RecipeIngredient,
    RECIPE_DEFINITIONS,
};
pub use food::{food_definition, FoodDefinition, FOOD_DEFINITIONS};
pub use game_mode::{GameMode, GameModeCapabilities, InvalidGameMode};
pub use inventory::{
    InventoryError, PlayerInventory, PLAYER_HOTBAR_SLOTS, PLAYER_INVENTORY_SIZE,
    PLAYER_INVENTORY_SLOTS,
};
pub use item::{
    item_definition, item_for_block, ItemDefinition, ItemId, ItemStack, ItemStackError,
    ITEM_DEFINITIONS,
};
pub use lighting::{
    rebuild_block_light, rebuild_sky_light, ChunkLighting, LightBlockProperties, PackedLightArray,
    PackedLightError, LIGHT_CELL_COUNT, LIGHT_LEVEL_MAX, PACKED_LIGHT_BYTES,
};
pub use lighting_scheduler::{LightingEnqueueResult, LightingWorkQueue, MAX_PENDING_LIGHT_CHUNKS};
pub use manager::{
    ChunkLifecycle, ChunkStreamingManager, GenerationCancellationToken, GenerationJob, TrackedChunk,
};
pub use manifest::{
    ManifestChunkEntry, WorldManifest, WorldManifestError, MAX_MANIFEST_CHUNKS,
    MAX_PLAYER_SNAPSHOT_SIZE, MAX_WORLD_GENERATION, WORLD_MANIFEST_ENTRY_SIZE,
    WORLD_MANIFEST_HEADER_SIZE, WORLD_MANIFEST_TRAILER_SIZE, WORLD_MANIFEST_V1_HEADER_SIZE,
    WORLD_MANIFEST_V1_VERSION, WORLD_MANIFEST_VERSION,
};
pub use metadata::{
    WorldMetadata, WorldMetadataError, LEGACY_WORLD_METADATA_SIZE, PREVIOUS_WORLD_METADATA_SIZE,
    WORLD_FORMAT_VERSION, WORLD_METADATA_SIZE, WORLD_V3_METADATA_SIZE, WORLD_V4_METADATA_SIZE,
};
pub use persistence::{
    load_chunk, load_metadata, load_world, save_chunk, save_dirty_chunks, save_metadata,
    save_world, WorldFile, WorldPersistenceError, WorldStorage,
};
pub use player::{
    DamageKind, DamageOutcome, PlayerMovementConfig, PlayerMovementError, PlayerMovementInput,
    PlayerMovementOutcome, PlayerState, PlayerStateError, EXHAUSTION_PER_HUNGER, HOTBAR_SLOT_COUNT,
    LEGACY_PLAYER_STATE_SIZE, MAX_HEALTH_MILLI, MAX_HUNGER, MAX_VIEW_PITCH_MILLIDEGREES,
    MAX_VIEW_YAW_MILLIDEGREES, PLAYER_STATE_SIZE, PREVIOUS_PLAYER_STATE_SIZE,
};
pub use save_queue::{
    SaveFinishOutcome, SaveJob, SaveQueueError, SaveReason, SaveRequestOutcome, WorldSaveKey,
    WorldSaveQueue, MAX_SAVE_QUEUE_CAPACITY,
};
pub use session::{WorldSaveSnapshot, WorldSession, WorldSessionError, WorldSessionOpenError};
pub use storage_policy::{
    legacy_chunk_coordinates, obsolete_generation_files, world_file_size_bounds,
    GenerationCleanupError, LegacyChunkListingError, MAX_GENERATION_CLEANUP_FILES,
    MAX_LEGACY_CHUNK_LISTING_ENTRIES, MAX_WORLD_CHUNK_FILE_BYTES, MAX_WORLD_MANIFEST_FILE_BYTES,
    MAX_WORLD_METADATA_FILE_BYTES,
};
pub use streaming::{
    plan_chunk_requests, plan_chunk_requests_into, ChunkPriority, ChunkRequest, StreamingConfig,
    MAX_GENERATION_JOBS, MAX_LOADED_CHUNKS, MAX_STREAM_RADIUS, MAX_VIEW_DISTANCE,
    MIN_VIEW_DISTANCE,
};
pub use terrain::{
    TerrainBiome, TerrainConfig, TerrainConfigError, TerrainGenerationError, TerrainGenerator,
    FIFTH_TERRAIN_ALGORITHM_VERSION, FOURTH_TERRAIN_ALGORITHM_VERSION,
    LEGACY_TERRAIN_ALGORITHM_VERSION, PREVIOUS_TERRAIN_ALGORITHM_VERSION, SEA_LEVEL,
    EIGHTH_TERRAIN_ALGORITHM_VERSION, NINTH_TERRAIN_ALGORITHM_VERSION,\n    SEVENTH_TERRAIN_ALGORITHM_VERSION, SIXTH_TERRAIN_ALGORITHM_VERSION, TERRAIN_ALGORITHM_VERSION,
    THIRD_TERRAIN_ALGORITHM_VERSION,
};
pub use transaction::{
    commit_next_snapshot, commit_snapshot, load_committed_snapshot,
    load_committed_snapshot_bytes_with_player, load_committed_snapshot_with_player,
    load_snapshot_bytes_for_manifest_with_player, load_snapshot_for_manifest,
    load_snapshot_for_manifest_with_player, GenerationWorldStorage, LoadedSnapshotBytes,
    SnapshotBuildError, SnapshotCommitError, SnapshotLoadError, WorldSnapshot, MAX_SNAPSHOT_CHUNKS,
    MAX_SNAPSHOT_TOTAL_CHUNK_BYTES,
};
pub use world::{
    BlockEditError, BlockEditImpact, BlockEditOutcome, BlockEditResult, BlockRaycastError,
    BlockRaycastHit, ChunkTopologyImpact, World, WorldLightSample, WorldLightingReport,
    WorldLightingStepReport,
};
pub use world_rules::{
    Difficulty, DifficultyCapabilities, InvalidDifficulty, InvalidWorldLifeState, WorldLifeState,
    WorldRules, WorldRulesError, WORLD_RULES_SIZE,
};
