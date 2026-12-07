//! Stable namespaced content IDs for built-in and mod-provided game content.

#![forbid(unsafe_code)]

use rustoria_world::Block;
use std::collections::BTreeMap;

pub mod items;
pub mod materials;
pub mod stable_chunk;
pub mod stable_inventory;

pub const FIRST_MOD_BLOCK_ID: u16 = 1024;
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
    RuntimeIdExhausted,
    InvalidLuminance,
}

#[derive(Default)]
pub struct BlockRegistry {
    by_key: BTreeMap<ContentKey, BlockDefinition>,
    by_id: BTreeMap<u16, ContentKey>,
    next_mod_id: u16,
}

impl BlockRegistry {
    pub fn new() -> Self {
        let mut registry = Self {
            next_mod_id: FIRST_MOD_BLOCK_ID,
            ..Self::default()
        };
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

    /// Registers a mod block in the reserved mod-ID range. IDs are allocated
    /// monotonically for this registry session; persistence must store ContentKey,
    /// not this transient numeric value.
    pub fn register_mod_block(
        &mut self,
        key: ContentKey,
        solid: bool,
        opaque: bool,
        luminance: u8,
    ) -> Result<Block, RegistryError> {
        if !key.as_str().contains(':') || key.as_str().starts_with("rustoria:") {
            return Err(RegistryError::ReservedRuntimeId);
        }
        let id = self.next_mod_id;
        if id == u16::MAX {
            return Err(RegistryError::RuntimeIdExhausted);
        }
        let block = Block(id);
        self.insert(
            key,
            BlockDefinition {
                runtime_id: block,
                solid,
                opaque,
                luminance,
            },
        )?;
        self.next_mod_id = id + 1;
        Ok(block)
    }

    pub fn get(&self, key: &ContentKey) -> Option<BlockDefinition> {
        self.by_key.get(key).copied()
    }
    pub fn key_for(&self, block: Block) -> Option<&ContentKey> {
        self.by_id.get(&block.0)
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
    fn mod_blocks_receive_ids_outside_builtin_range() {
        let mut registry = BlockRegistry::new();
        let id = registry
            .register_mod_block(ContentKey::new("example:ruby_ore").unwrap(), true, true, 0)
            .unwrap();
        assert!(id.0 >= FIRST_MOD_BLOCK_ID);
        assert_eq!(registry.key_for(id).unwrap().as_str(), "example:ruby_ore");
    }

    #[test]
    fn rejects_duplicate_keys_and_invalid_luminance() {
        let mut registry = BlockRegistry::new();
        let key = ContentKey::new("example:lamp").unwrap();
        registry
            .register_mod_block(key.clone(), true, true, 15)
            .unwrap();
        assert_eq!(
            registry.register_mod_block(key, true, true, 0),
            Err(RegistryError::DuplicateKey)
        );
        assert_eq!(
            registry.register_mod_block(ContentKey::new("example:bad").unwrap(), true, true, 16),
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
