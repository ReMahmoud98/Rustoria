//! Bounded, stable-key serialization for block inventory snapshots.
//!
//! Runtime numeric block IDs are deliberately never written to this format.
//! Unknown content keys fail closed during restore; callers must preserve the
//! original bytes and resolve missing content before mutating a live session.

#![forbid(unsafe_code)]

use crate::items::{ContentInventory, CraftingStack, ItemRegistry};
use crate::{BlockRegistry, ContentKey, MAX_CONTENT_KEY_LENGTH};
use rustoria_world::Block;

pub const STABLE_INVENTORY_VERSION: u16 = 1;
pub const LEGACY_STABLE_ITEM_INVENTORY_VERSION: u16 = 2;
pub const STABLE_ITEM_INVENTORY_VERSION: u16 = 3;
/// Legacy block-only and pre-v3 item payload capacity. Kept fixed for save compatibility.
pub const STABLE_INVENTORY_SLOTS: usize = 27;
pub const STABLE_ITEM_INVENTORY_SLOTS: usize = 36;
pub const STABLE_INVENTORY_STACK_LIMIT: u16 = 64;
const MAGIC: &[u8; 4] = b"RINV";
const HEADER_SIZE: usize = 4 + 2 + 1 + 1;
const CHECKSUM_SIZE: usize = 4;
pub const MAX_STABLE_INVENTORY_SIZE: usize = HEADER_SIZE
    + STABLE_ITEM_INVENTORY_SLOTS * (1 + 2 + 1 + MAX_CONTENT_KEY_LENGTH)
    + STABLE_ITEM_INVENTORY_SLOTS * 2
    + CHECKSUM_SIZE;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StableBlockStack {
    pub key: ContentKey,
    pub count: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StableBlockInventory {
    slots: [Option<StableBlockStack>; STABLE_INVENTORY_SLOTS],
    selected_hotbar: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StableInventoryError {
    InvalidLength,
    InvalidMagic,
    UnsupportedVersion,
    InvalidSlotCount,
    InvalidHotbar,
    InvalidPresence,
    InvalidStack,
    InvalidKey,
    UnknownContentKey,
    InvalidChecksum,
}

impl Default for StableBlockInventory {
    fn default() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
            selected_hotbar: 0,
        }
    }
}

impl StableBlockInventory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_runtime(
        slots: [(Block, u16); STABLE_INVENTORY_SLOTS],
        selected_hotbar: usize,
        registry: &BlockRegistry,
    ) -> Result<Self, StableInventoryError> {
        if selected_hotbar >= 9 {
            return Err(StableInventoryError::InvalidHotbar);
        }
        let mut result = Self::new();
        result.selected_hotbar = selected_hotbar as u8;
        for (index, (block, count)) in slots.into_iter().enumerate() {
            if count == 0 && block.is_air() {
                continue;
            }
            if count == 0 || block.is_air() || count > STABLE_INVENTORY_STACK_LIMIT {
                return Err(StableInventoryError::InvalidStack);
            }
            let key = registry
                .key_for(block)
                .cloned()
                .ok_or(StableInventoryError::UnknownContentKey)?;
            result.slots[index] = Some(StableBlockStack { key, count });
        }
        Ok(result)
    }

    pub fn slot(&self, index: usize) -> Option<&StableBlockStack> {
        self.slots.get(index).and_then(Option::as_ref)
    }

    pub const fn selected_hotbar(&self) -> usize {
        self.selected_hotbar as usize
    }

    pub fn to_runtime(
        &self,
        registry: &BlockRegistry,
    ) -> Result<([(Block, u16); STABLE_INVENTORY_SLOTS], usize), StableInventoryError> {
        let mut slots = [(Block::AIR, 0); STABLE_INVENTORY_SLOTS];
        for (index, stack) in self.slots.iter().enumerate() {
            if let Some(stack) = stack {
                let definition = registry
                    .get(&stack.key)
                    .ok_or(StableInventoryError::UnknownContentKey)?;
                slots[index] = (definition.runtime_id, stack.count);
            }
        }
        Ok((slots, self.selected_hotbar as usize))
    }

    pub fn encode(&self) -> Result<Vec<u8>, StableInventoryError> {
        if self.selected_hotbar >= 9 {
            return Err(StableInventoryError::InvalidHotbar);
        }
        let mut bytes = Vec::with_capacity(MAX_STABLE_INVENTORY_SIZE);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&STABLE_INVENTORY_VERSION.to_le_bytes());
        bytes.push(STABLE_INVENTORY_SLOTS as u8);
        bytes.push(self.selected_hotbar);
        for stack in &self.slots {
            match stack {
                None => bytes.push(0),
                Some(stack) => {
                    let key = stack.key.as_str().as_bytes();
                    if stack.count == 0
                        || stack.count > STABLE_INVENTORY_STACK_LIMIT
                        || key.is_empty()
                        || key.len() > MAX_CONTENT_KEY_LENGTH
                    {
                        return Err(StableInventoryError::InvalidStack);
                    }
                    bytes.push(1);
                    bytes.extend_from_slice(&stack.count.to_le_bytes());
                    bytes.push(key.len() as u8);
                    bytes.extend_from_slice(key);
                }
            }
        }
        let checksum = checksum32(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        if bytes.len() > MAX_STABLE_INVENTORY_SIZE {
            return Err(StableInventoryError::InvalidLength);
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8], registry: &BlockRegistry) -> Result<Self, StableInventoryError> {
        if bytes.len() < HEADER_SIZE + CHECKSUM_SIZE || bytes.len() > MAX_STABLE_INVENTORY_SIZE {
            return Err(StableInventoryError::InvalidLength);
        }
        if &bytes[..4] != MAGIC {
            return Err(StableInventoryError::InvalidMagic);
        }
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if version != STABLE_INVENTORY_VERSION {
            return Err(StableInventoryError::UnsupportedVersion);
        }
        if bytes[6] as usize != STABLE_INVENTORY_SLOTS {
            return Err(StableInventoryError::InvalidSlotCount);
        }
        if bytes[7] >= 9 {
            return Err(StableInventoryError::InvalidHotbar);
        }
        let payload_end = bytes.len() - CHECKSUM_SIZE;
        let stored = u32::from_le_bytes(
            bytes[payload_end..]
                .try_into()
                .map_err(|_| StableInventoryError::InvalidLength)?,
        );
        if checksum32(&bytes[..payload_end]) != stored {
            return Err(StableInventoryError::InvalidChecksum);
        }

        let mut cursor = HEADER_SIZE;
        let mut result = Self::new();
        result.selected_hotbar = bytes[7];
        for slot in &mut result.slots {
            let present = *bytes
                .get(cursor)
                .ok_or(StableInventoryError::InvalidLength)?;
            cursor += 1;
            match present {
                0 => {}
                1 => {
                    let count = u16::from_le_bytes([
                        *bytes
                            .get(cursor)
                            .ok_or(StableInventoryError::InvalidLength)?,
                        *bytes
                            .get(cursor + 1)
                            .ok_or(StableInventoryError::InvalidLength)?,
                    ]);
                    cursor += 2;
                    let key_len = *bytes
                        .get(cursor)
                        .ok_or(StableInventoryError::InvalidLength)?
                        as usize;
                    cursor += 1;
                    if count == 0
                        || count > STABLE_INVENTORY_STACK_LIMIT
                        || key_len == 0
                        || key_len > MAX_CONTENT_KEY_LENGTH
                        || cursor
                            .checked_add(key_len)
                            .map_or(true, |end| end > payload_end)
                    {
                        return Err(StableInventoryError::InvalidStack);
                    }
                    let raw = std::str::from_utf8(&bytes[cursor..cursor + key_len])
                        .map_err(|_| StableInventoryError::InvalidKey)?;
                    cursor += key_len;
                    let key = ContentKey::new(raw.to_owned())
                        .map_err(|_| StableInventoryError::InvalidKey)?;
                    if registry.get(&key).is_none() {
                        return Err(StableInventoryError::UnknownContentKey);
                    }
                    *slot = Some(StableBlockStack { key, count });
                }
                _ => return Err(StableInventoryError::InvalidPresence),
            }
        }
        if cursor != payload_end {
            return Err(StableInventoryError::InvalidLength);
        }
        Ok(result)
    }
}

/// Stable-key serializer for the complete item inventory, including non-block items.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StableItemInventory {
    slots: [Option<CraftingStack>; STABLE_ITEM_INVENTORY_SLOTS],
    tool_durability: [u16; STABLE_ITEM_INVENTORY_SLOTS],
    selected_hotbar: u8,
}

impl StableItemInventory {
    pub const fn selected_hotbar(&self) -> usize {
        self.selected_hotbar as usize
    }

    pub fn from_inventory(inventory: &ContentInventory) -> Self {
        Self {
            slots: inventory.snapshot_slots(),
            tool_durability: inventory.snapshot_tool_durability(),
            selected_hotbar: inventory.selected_hotbar() as u8,
        }
    }

    pub fn to_inventory(
        &self,
        registry: &ItemRegistry,
    ) -> Result<ContentInventory, StableInventoryError> {
        ContentInventory::from_snapshot_with_tool_durability(
            self.slots.clone(),
            self.selected_hotbar as usize,
            self.tool_durability,
            registry,
        )
        .map_err(|error| match error {
            crate::items::ItemRegistryError::UnknownItem => StableInventoryError::UnknownContentKey,
            crate::items::ItemRegistryError::InvalidHotbar => StableInventoryError::InvalidHotbar,
            _ => StableInventoryError::InvalidStack,
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, StableInventoryError> {
        if self.selected_hotbar >= 9 {
            return Err(StableInventoryError::InvalidHotbar);
        }
        let mut bytes = Vec::with_capacity(MAX_STABLE_INVENTORY_SIZE);
        bytes.extend_from_slice(b"RITM");
        bytes.extend_from_slice(&STABLE_ITEM_INVENTORY_VERSION.to_le_bytes());
        bytes.push(STABLE_ITEM_INVENTORY_SLOTS as u8);
        bytes.push(self.selected_hotbar);
        for stack in &self.slots {
            match stack {
                None => bytes.push(0),
                Some(stack) => {
                    let key = stack.item.as_str().as_bytes();
                    if stack.count == 0
                        || stack.count > STABLE_INVENTORY_STACK_LIMIT
                        || key.is_empty()
                        || key.len() > MAX_CONTENT_KEY_LENGTH
                    {
                        return Err(StableInventoryError::InvalidStack);
                    }
                    bytes.push(1);
                    bytes.extend_from_slice(&stack.count.to_le_bytes());
                    bytes.push(key.len() as u8);
                    bytes.extend_from_slice(key);
                }
            }
        }
        for durability in self.tool_durability {
            bytes.extend_from_slice(&durability.to_le_bytes());
        }
        let checksum = checksum32(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        if bytes.len() > MAX_STABLE_INVENTORY_SIZE {
            return Err(StableInventoryError::InvalidLength);
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8], registry: &ItemRegistry) -> Result<Self, StableInventoryError> {
        if bytes.len() < HEADER_SIZE + CHECKSUM_SIZE || bytes.len() > MAX_STABLE_INVENTORY_SIZE {
            return Err(StableInventoryError::InvalidLength);
        }
        if &bytes[..4] != b"RITM" {
            return Err(StableInventoryError::InvalidMagic);
        }
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if version != STABLE_INVENTORY_VERSION
            && version != LEGACY_STABLE_ITEM_INVENTORY_VERSION
            && version != STABLE_ITEM_INVENTORY_VERSION
        {
            return Err(StableInventoryError::UnsupportedVersion);
        }
        let slot_count = match version {
            STABLE_INVENTORY_VERSION | LEGACY_STABLE_ITEM_INVENTORY_VERSION => {
                STABLE_INVENTORY_SLOTS
            }
            STABLE_ITEM_INVENTORY_VERSION => STABLE_ITEM_INVENTORY_SLOTS,
            _ => return Err(StableInventoryError::UnsupportedVersion),
        };
        if bytes[6] as usize != slot_count {
            return Err(StableInventoryError::InvalidSlotCount);
        }
        if bytes[7] >= 9 {
            return Err(StableInventoryError::InvalidHotbar);
        }
        let payload_end = bytes.len() - CHECKSUM_SIZE;
        let stored = u32::from_le_bytes(
            bytes[payload_end..]
                .try_into()
                .map_err(|_| StableInventoryError::InvalidLength)?,
        );
        if checksum32(&bytes[..payload_end]) != stored {
            return Err(StableInventoryError::InvalidChecksum);
        }

        let mut result = Self {
            slots: std::array::from_fn(|_| None),
            tool_durability: [0; STABLE_ITEM_INVENTORY_SLOTS],
            selected_hotbar: bytes[7],
        };
        let mut cursor = HEADER_SIZE;
        for slot in result.slots.iter_mut().take(slot_count) {
            let present = *bytes
                .get(cursor)
                .ok_or(StableInventoryError::InvalidLength)?;
            cursor += 1;
            match present {
                0 => {}
                1 => {
                    let count = u16::from_le_bytes([
                        *bytes
                            .get(cursor)
                            .ok_or(StableInventoryError::InvalidLength)?,
                        *bytes
                            .get(cursor + 1)
                            .ok_or(StableInventoryError::InvalidLength)?,
                    ]);
                    cursor += 2;
                    let key_len = *bytes
                        .get(cursor)
                        .ok_or(StableInventoryError::InvalidLength)?
                        as usize;
                    cursor += 1;
                    if count == 0
                        || count > STABLE_INVENTORY_STACK_LIMIT
                        || key_len == 0
                        || key_len > MAX_CONTENT_KEY_LENGTH
                        || cursor
                            .checked_add(key_len)
                            .map_or(true, |end| end > payload_end)
                    {
                        return Err(StableInventoryError::InvalidStack);
                    }
                    let raw = std::str::from_utf8(&bytes[cursor..cursor + key_len])
                        .map_err(|_| StableInventoryError::InvalidKey)?;
                    cursor += key_len;
                    let key = ContentKey::new(raw.to_owned())
                        .map_err(|_| StableInventoryError::InvalidKey)?;
                    let definition = registry
                        .item(&key)
                        .ok_or(StableInventoryError::UnknownContentKey)?;
                    if count > definition.max_stack {
                        return Err(StableInventoryError::InvalidStack);
                    }
                    *slot = Some(CraftingStack { item: key, count });
                }
                _ => return Err(StableInventoryError::InvalidPresence),
            }
        }
        if version >= LEGACY_STABLE_ITEM_INVENTORY_VERSION {
            for durability in result.tool_durability.iter_mut().take(slot_count) {
                *durability = u16::from_le_bytes([
                    *bytes
                        .get(cursor)
                        .ok_or(StableInventoryError::InvalidLength)?,
                    *bytes
                        .get(cursor + 1)
                        .ok_or(StableInventoryError::InvalidLength)?,
                ]);
                cursor += 2;
            }
        } else {
            for (index, stack) in result.slots.iter().take(slot_count).enumerate() {
                if let Some(stack) = stack {
                    if let Some(tool) = registry.tool(&stack.item) {
                        result.tool_durability[index] = tool.max_durability;
                    }
                }
            }
        }
        if cursor != payload_end {
            return Err(StableInventoryError::InvalidLength);
        }
        for (index, stack) in result.slots.iter().enumerate() {
            match stack {
                Some(stack) => match registry.tool(&stack.item) {
                    Some(tool)
                        if result.tool_durability[index] > 0
                            && result.tool_durability[index] <= tool.max_durability => {}
                    Some(_) => return Err(StableInventoryError::InvalidStack),
                    None if result.tool_durability[index] == 0 => {}
                    None => return Err(StableInventoryError::InvalidStack),
                },
                None if result.tool_durability[index] == 0 => {}
                None => return Err(StableInventoryError::InvalidStack),
            }
        }
        Ok(result)
    }
}

fn checksum32(bytes: &[u8]) -> u32 {
    let mut hash = 0x811c9dc5u32;
    for byte in bytes {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(0x01000193);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_keys_round_trip_without_persisting_runtime_ids() {
        let registry = BlockRegistry::new();
        let mut inventory = StableBlockInventory::new();
        inventory.slots[0] = Some(StableBlockStack {
            key: ContentKey::new("rustoria:stone").unwrap(),
            count: 12,
        });
        inventory.selected_hotbar = 4;
        let bytes = inventory.encode().unwrap();
        let decoded = StableBlockInventory::decode(&bytes, &registry).unwrap();
        assert_eq!(decoded, inventory);
        let (runtime, selected) = decoded.to_runtime(&registry).unwrap();
        assert_eq!(runtime[0], (Block::STONE, 12));
        assert_eq!(selected, 4);
    }

    #[test]
    fn unknown_external_content_is_rejected_without_substitution() {
        let registry = BlockRegistry::new();
        let mut inventory = StableBlockInventory::new();
        inventory.slots[0] = Some(StableBlockStack {
            key: ContentKey::new("example:missing_ore").unwrap(),
            count: 1,
        });
        let bytes = inventory.encode().unwrap();
        assert_eq!(
            StableBlockInventory::decode(&bytes, &registry),
            Err(StableInventoryError::UnknownContentKey)
        );
    }

    #[test]
    fn registered_builtin_content_resolves_by_stable_key() {
        let mut registry = BlockRegistry::new();
        let key = ContentKey::new("rustoria:ruby_ore").unwrap();
        let block = Block(12);
        registry
            .register_builtin_block(key.clone(), block, true, true, 0)
            .unwrap();
        let mut inventory = StableBlockInventory::new();
        inventory.slots[3] = Some(StableBlockStack { key, count: 2 });
        let bytes = inventory.encode().unwrap();
        let restored = StableBlockInventory::decode(&bytes, &registry).unwrap();
        assert_eq!(restored.to_runtime(&registry).unwrap().0[3], (block, 2));
    }

    #[test]
    fn rejects_corruption_and_invalid_runtime_slots() {
        let registry = BlockRegistry::new();
        let mut inventory = StableBlockInventory::new();
        inventory.slots[0] = Some(StableBlockStack {
            key: ContentKey::new("rustoria:dirt").unwrap(),
            count: 1,
        });
        let mut bytes = inventory.encode().unwrap();
        bytes[8] ^= 1;
        assert_eq!(
            StableBlockInventory::decode(&bytes, &registry),
            Err(StableInventoryError::InvalidChecksum)
        );
        let invalid = [(Block::STONE, 0); STABLE_INVENTORY_SLOTS];
        assert_eq!(
            StableBlockInventory::from_runtime(invalid, 0, &registry),
            Err(StableInventoryError::InvalidStack)
        );
    }

    #[test]
    fn stable_item_inventory_round_trips_block_and_non_block_items() {
        let content = crate::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        inventory
            .insert_registered(
                ContentKey::new("rustoria:stone").unwrap(),
                12,
                &content.items,
            )
            .unwrap();
        inventory
            .insert_registered(
                ContentKey::new("rustoria:stick").unwrap(),
                5,
                &content.items,
            )
            .unwrap();
        inventory
            .insert_registered_at(
                STABLE_ITEM_INVENTORY_SLOTS - 1,
                ContentKey::new("rustoria:apple").unwrap(),
                2,
                &content.items,
            )
            .unwrap();
        inventory.select_hotbar(3);

        let stable = StableItemInventory::from_inventory(&inventory);
        let bytes = stable.encode().unwrap();
        assert_eq!(&bytes[..4], b"RITM");
        assert_eq!(
            u16::from_le_bytes([bytes[4], bytes[5]]),
            STABLE_ITEM_INVENTORY_VERSION
        );
        assert_eq!(bytes[6] as usize, STABLE_ITEM_INVENTORY_SLOTS);
        let decoded = StableItemInventory::decode(&bytes, &content.items).unwrap();
        let restored = decoded.to_inventory(&content.items).unwrap();
        assert_eq!(restored, inventory);
        assert_eq!(restored.slot(0).unwrap().item.as_str(), "rustoria:stone");
        assert_eq!(restored.slot(1).unwrap().item.as_str(), "rustoria:stick");
        assert_eq!(
            restored
                .slot(STABLE_ITEM_INVENTORY_SLOTS - 1)
                .unwrap()
                .item
                .as_str(),
            "rustoria:apple"
        );
        assert_eq!(restored.selected_hotbar(), 3);
        assert!(restored.slot(STABLE_ITEM_INVENTORY_SLOTS - 1).is_some());
    }

    #[test]
    fn legacy_27_slot_item_payload_restores_without_losing_its_original_slots() {
        let content = crate::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        inventory
            .insert_registered_at(
                STABLE_INVENTORY_SLOTS - 1,
                ContentKey::new("rustoria:iron_pickaxe").unwrap(),
                1,
                &content.items,
            )
            .unwrap();
        inventory
            .set_tool_durability(STABLE_INVENTORY_SLOTS - 1, 73, &content.items)
            .unwrap();
        inventory
            .insert_registered_at(
                STABLE_ITEM_INVENTORY_SLOTS - 1,
                ContentKey::new("rustoria:stick").unwrap(),
                5,
                &content.items,
            )
            .unwrap();

        let stable = StableItemInventory::from_inventory(&inventory);
        let mut legacy = Vec::new();
        legacy.extend_from_slice(b"RITM");
        legacy.extend_from_slice(&LEGACY_STABLE_ITEM_INVENTORY_VERSION.to_le_bytes());
        legacy.push(STABLE_INVENTORY_SLOTS as u8);
        legacy.push(stable.selected_hotbar);
        for stack in stable.slots.iter().take(STABLE_INVENTORY_SLOTS) {
            match stack {
                None => legacy.push(0),
                Some(stack) => {
                    legacy.push(1);
                    legacy.extend_from_slice(&stack.count.to_le_bytes());
                    let key = stack.item.as_str().as_bytes();
                    legacy.push(key.len() as u8);
                    legacy.extend_from_slice(key);
                }
            }
        }
        for durability in stable.tool_durability.iter().take(STABLE_INVENTORY_SLOTS) {
            legacy.extend_from_slice(&durability.to_le_bytes());
        }
        let checksum = checksum32(&legacy);
        legacy.extend_from_slice(&checksum.to_le_bytes());

        let decoded = StableItemInventory::decode(&legacy, &content.items).unwrap();
        let restored = decoded.to_inventory(&content.items).unwrap();
        assert_eq!(
            restored
                .slot(STABLE_INVENTORY_SLOTS - 1)
                .unwrap()
                .item
                .as_str(),
            "rustoria:iron_pickaxe"
        );
        assert_eq!(
            restored.tool_durability(STABLE_INVENTORY_SLOTS - 1),
            Some(73)
        );
        assert!(restored.slot(STABLE_INVENTORY_SLOTS).is_none());
        assert!(restored.slot(STABLE_ITEM_INVENTORY_SLOTS - 1).is_none());
    }

    #[test]
    fn stable_item_inventory_rejects_unknown_items_and_corruption() {
        let content = crate::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        inventory
            .insert(ContentKey::new("example:missing").unwrap(), 1, 64)
            .unwrap();
        let bytes = StableItemInventory::from_inventory(&inventory)
            .encode()
            .unwrap();
        assert_eq!(
            StableItemInventory::decode(&bytes, &content.items),
            Err(StableInventoryError::UnknownContentKey)
        );

        let mut valid = ContentInventory::new();
        valid
            .insert_registered(
                ContentKey::new("rustoria:stick").unwrap(),
                1,
                &content.items,
            )
            .unwrap();
        let mut encoded = StableItemInventory::from_inventory(&valid)
            .encode()
            .unwrap();
        encoded[8] ^= 1;
        assert_eq!(
            StableItemInventory::decode(&encoded, &content.items),
            Err(StableInventoryError::InvalidChecksum)
        );
    }
}
