//! Stable namespaced content IDs for Rustoria base-game content.

#![forbid(unsafe_code)]

use rustoria_world::Block;
use std::collections::BTreeMap;

pub mod adventure;
pub mod base_game;
pub mod dimensions;
pub mod entities;
pub mod item_browser;
pub mod items;
pub mod materials;
pub mod stable_chunk;
pub mod stable_inventory;
pub mod villages;

pub use adventure::{
    base_game_adventure_registry, AdventureRegistry, AdventureRegistryError, AdventureTier,
    BossEncounterDefinition, MonsterEncounterDefinition, StructureDefinition, StructureEnvironment,
};
pub use base_game::{
    base_game_projectile_for_item, register_base_game_items, BaseGameContent,
    BlockFaceAtlasMaterial, ContentFingerprint, BASE_GAME_CONTENT_VERSION,
};
pub use dimensions::{
    register_base_game_dimensions, DimensionDefinition, DimensionId, DimensionRegistry,
    DimensionRegistryError,
};
pub use entities::{
    register_base_game_entities, EntityAiDefinition, EntityClass, EntityDefinition, EntityRegistry,
    EntityRegistryError, ProjectileDefinition, ProjectileKind, SpawnGroup,
};
pub use item_browser::{
    ItemBrowser, ItemBrowserCategory, ItemBrowserEntry, ItemBrowserPage, ITEM_BROWSER_MAX_PAGE_SIZE,
};
pub use villages::{
    base_game_village_registry, InteractionKind, Profession, VillageBiome, VillageDefinition,
    VillageRegistry, VillageRegistryError, VillagerActionError, VillagerActivity, VillagerAgeGroup,
    VillagerAppearance, VillagerGender, VillagerInteractionResult, VillagerInteractionState,
    VillagerStyle,
};

/// IDs at and above this boundary are reserved for decoding legacy external-content saves only.
pub const LEGACY_EXTERNAL_BLOCK_ID_START: u16 = 1024;
pub const MAX_CONTENT_KEY_LENGTH: usize = 96;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ContentKey(String);

impl ContentKey {
    pub fn new(value: impl Into<String>) -> Result<Self, RegistryError> {
        let value = value.into();
        if value.is_empty()
            || value.len() > MAX_CONTENT_KEY_LENGTH
            || value.matches(':').count() != 1
        {
            return Err(RegistryError::InvalidKey);
        }
        let (namespace, name) = value.split_once(':').ok_or(RegistryError::InvalidKey)?;
        let valid = |part: &str| {
            !part.is_empty()
                && part.bytes().all(|b| {
                    b.is_ascii_lowercase()
                        || b.is_ascii_digit()
                        || b == b'_'
                        || b == b'-'
                        || b == b'.'
                })
        };
        if !valid(namespace) || !valid(name) {
            return Err(RegistryError::InvalidKey);
        }
        Ok(Self(value))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BlockDefinition {
    pub runtime_id: Block,
    pub solid: bool,
    pub opaque: bool,
    pub luminance: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistryError {
    InvalidKey,
    DuplicateKey,
    DuplicateRuntimeId,
    ReservedRuntimeId,
    InvalidLuminance,
}

#[derive(Default)]
pub struct BlockRegistry {
    by_key: BTreeMap<ContentKey, BlockDefinition>,
    by_id: BTreeMap<u16, ContentKey>,
}

impl BlockRegistry {
    pub fn new() -> Self {
        let mut registry = Self::default();
        registry
            .insert_builtin("rustoria:air", Block::AIR, false, false, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin("rustoria:stone", Block::STONE, true, true, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin("rustoria:dirt", Block::DIRT, true, true, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin("rustoria:grass", Block::GRASS, true, true, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin("rustoria:bedrock", Block::BEDROCK, true, true, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin("rustoria:sand", Block::SAND, true, true, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin("rustoria:water", Block::WATER, false, false, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin("rustoria:log", Block::LOG, true, true, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin("rustoria:leaves", Block::LEAVES, true, false, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin("rustoria:coal_ore", Block::COAL_ORE, true, true, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin("rustoria:iron_ore", Block::IRON_ORE, true, true, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin("rustoria:copper_ore", Block::COPPER_ORE, true, true, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin("rustoria:gold_ore", Block::GOLD_ORE, true, true, 0)
            .expect("builtin IDs are unique");

        registry
            .insert_builtin("rustoria:spruce_log", Block::SPRUCE_LOG, true, true, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin(
                "rustoria:spruce_leaves",
                Block::SPRUCE_LEAVES,
                true,
                false,
                0,
            )
            .expect("builtin IDs are unique");
        registry
            .insert_builtin("rustoria:acacia_log", Block::ACACIA_LOG, true, true, 0)
            .expect("builtin IDs are unique");
        registry
            .insert_builtin(
                "rustoria:acacia_leaves",
                Block::ACACIA_LEAVES,
                true,
                false,
                0,
            )
            .expect("builtin IDs are unique");
        registry
    }

    fn insert_builtin(
        &mut self,
        key: &str,
        id: Block,
        solid: bool,
        opaque: bool,
        luminance: u8,
    ) -> Result<(), RegistryError> {
        self.insert(
            ContentKey::new(key)?,
            BlockDefinition {
                runtime_id: id,
                solid,
                opaque,
                luminance,
            },
        )
    }

    fn insert(
        &mut self,
        key: ContentKey,
        definition: BlockDefinition,
    ) -> Result<(), RegistryError> {
        if definition.luminance > 15 {
            return Err(RegistryError::InvalidLuminance);
        }
        if self.by_key.contains_key(&key) {
            return Err(RegistryError::DuplicateKey);
        }
        if self.by_id.contains_key(&definition.runtime_id.0) {
            return Err(RegistryError::DuplicateRuntimeId);
        }
        self.by_id.insert(definition.runtime_id.0, key.clone());
        self.by_key.insert(key, definition);
        Ok(())
    }

    /// Registers additional base-game content compiled into Rustoria.
    /// Only the Rustoria namespace and stable built-in ID range are accepted.
    pub fn register_builtin_block(
        &mut self,
        key: ContentKey,
        runtime_id: Block,
        solid: bool,
        opaque: bool,
        luminance: u8,
    ) -> Result<(), RegistryError> {
        if !key.as_str().starts_with("rustoria:") || runtime_id.0 >= LEGACY_EXTERNAL_BLOCK_ID_START
        {
            return Err(RegistryError::ReservedRuntimeId);
        }
        self.insert(
            key,
            BlockDefinition {
                runtime_id,
                solid,
                opaque,
                luminance,
            },
        )
    }

    pub fn get(&self, key: &ContentKey) -> Option<BlockDefinition> {
        self.by_key.get(key).copied()
    }
    pub fn key_for(&self, block: Block) -> Option<&ContentKey> {
        self.by_id.get(&block.0)
    }
    /// Iterates built-in block definitions in stable content-key order.
    pub fn entries(&self) -> impl Iterator<Item = (&ContentKey, BlockDefinition)> {
        self.by_key
            .iter()
            .map(|(key, definition)| (key, *definition))
    }

    pub fn len(&self) -> usize {
        self.by_key.len()
    }
    pub fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_have_stable_namespaced_keys() {
        let registry = BlockRegistry::new();
        let key = ContentKey::new("rustoria:stone").unwrap();
        assert_eq!(registry.get(&key).unwrap().runtime_id, Block::STONE);
    }

    #[test]
    fn built_in_ores_and_tree_blocks_keep_their_reserved_runtime_ids() {
        let registry = BlockRegistry::new();
        for (key, block) in [
            ("rustoria:copper_ore", Block::COPPER_ORE),
            ("rustoria:gold_ore", Block::GOLD_ORE),
            ("rustoria:water", Block::WATER),
            ("rustoria:spruce_log", Block::SPRUCE_LOG),
            ("rustoria:spruce_leaves", Block::SPRUCE_LEAVES),
            ("rustoria:acacia_log", Block::ACACIA_LOG),
            ("rustoria:acacia_leaves", Block::ACACIA_LEAVES),
        ] {
            let content_key = ContentKey::new(key).unwrap();
            assert_eq!(registry.get(&content_key).unwrap().runtime_id, block);
            assert_eq!(registry.key_for(block), Some(&content_key));
        }
        let water = registry
            .get(&ContentKey::new("rustoria:water").unwrap())
            .unwrap();
        assert!(!water.solid && !water.opaque);
    }

    #[test]
    fn built_in_content_uses_explicit_stable_ids() {
        let mut registry = BlockRegistry::new();
        let key = ContentKey::new("rustoria:ruby_ore").unwrap();
        registry
            .register_builtin_block(key.clone(), Block(12), true, true, 0)
            .unwrap();
        assert_eq!(registry.get(&key).unwrap().runtime_id, Block(12));
        assert_eq!(registry.key_for(Block(12)), Some(&key));
    }

    #[test]
    fn external_namespaces_and_legacy_id_range_cannot_register() {
        let mut registry = BlockRegistry::new();
        assert_eq!(
            registry.register_builtin_block(
                ContentKey::new("example:ruby_ore").unwrap(),
                Block(10),
                true,
                true,
                0
            ),
            Err(RegistryError::ReservedRuntimeId)
        );
        assert_eq!(
            registry.register_builtin_block(
                ContentKey::new("rustoria:external").unwrap(),
                Block(LEGACY_EXTERNAL_BLOCK_ID_START),
                true,
                true,
                0
            ),
            Err(RegistryError::ReservedRuntimeId)
        );
    }

    #[test]
    fn rejects_duplicate_keys_and_invalid_luminance() {
        let mut registry = BlockRegistry::new();
        let key = ContentKey::new("rustoria:ruby_ore").unwrap();
        registry
            .register_builtin_block(key.clone(), Block(12), true, true, 15)
            .unwrap();
        assert_eq!(
            registry.register_builtin_block(key, Block(11), true, true, 0),
            Err(RegistryError::DuplicateKey)
        );
        assert_eq!(
            registry.register_builtin_block(
                ContentKey::new("rustoria:bad").unwrap(),
                Block(13),
                true,
                true,
                16
            ),
            Err(RegistryError::InvalidLuminance)
        );
    }

    #[test]
    fn rejects_unqualified_or_unsafe_names() {
        assert_eq!(ContentKey::new("../escape"), Err(RegistryError::InvalidKey));
        assert_eq!(
            ContentKey::new("missing_namespace"),
            Err(RegistryError::InvalidKey)
        );
    }
}
