//! Fixed-capacity player inventory with deterministic stack operations.
//!
//! The first nine slots are the hotbar. The remaining slots are the main
//! inventory. No operation allocates or grows storage.

use crate::{item_definition, ItemId, ItemStack, ItemStackError};

pub const PLAYER_INVENTORY_SLOTS: usize = 36;
pub const PLAYER_HOTBAR_SLOTS: usize = 9;
const MAGIC: [u8; 4] = *b"RSTI";
const INVENTORY_VERSION: u8 = 1;
pub const PLAYER_INVENTORY_SIZE: usize = 6 + PLAYER_INVENTORY_SLOTS * 3;

/// Fixed-size inventory. Slot indices 0..9 are the hotbar.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlayerInventory {
    slots: [ItemStack; PLAYER_INVENTORY_SLOTS],
}

impl Default for PlayerInventory {
    fn default() -> Self {
        Self {
            slots: [ItemStack::EMPTY; PLAYER_INVENTORY_SLOTS],
        }
    }
}

impl PlayerInventory {
    pub const fn slot_count(&self) -> usize {
        PLAYER_INVENTORY_SLOTS
    }

    pub const fn hotbar_slot_count(&self) -> usize {
        PLAYER_HOTBAR_SLOTS
    }

    pub fn get(&self, slot: usize) -> Option<ItemStack> {
        self.slots.get(slot).copied()
    }

    pub fn hotbar_get(&self, slot: usize) -> Option<ItemStack> {
        if slot >= PLAYER_HOTBAR_SLOTS {
            return None;
        }
        self.get(slot)
    }

    pub fn set(&mut self, slot: usize, stack: ItemStack) -> Result<(), InventoryError> {
        let target = self
            .slots
            .get_mut(slot)
            .ok_or(InventoryError::SlotOutOfRange { slot })?;
        *target = validate_stack(stack, slot)?;
        Ok(())
    }

    /// Inserts as much as possible, filling matching stacks before empty slots.
    /// Returns the remainder; the caller decides whether to keep or drop it.
    pub fn insert(&mut self, stack: ItemStack) -> Result<ItemStack, InventoryError> {
        let mut remaining = validate_stack(stack, PLAYER_INVENTORY_SLOTS)?;
        if remaining.is_empty() {
            return Ok(ItemStack::EMPTY);
        }

        let maximum = item_definition(remaining.item)
            .ok_or(InventoryError::InvalidStack {
                slot: PLAYER_INVENTORY_SLOTS,
                source: ItemStackError::UnknownItem {
                    item: remaining.item,
                },
            })?
            .max_stack;

        for current in &mut self.slots {
            if current.is_empty() || current.item != remaining.item {
                continue;
            }
            let moved = current.remaining_capacity().min(remaining.count);
            if moved > 0 {
                current.count += moved;
                remaining.count -= moved;
                if remaining.count == 0 {
                    return Ok(ItemStack::EMPTY);
                }
            }
        }

        for current in &mut self.slots {
            if !current.is_empty() {
                continue;
            }
            let moved = maximum.min(remaining.count);
            *current = ItemStack::new(remaining.item, moved).map_err(|source| {
                InventoryError::InvalidStack {
                    slot: PLAYER_INVENTORY_SLOTS,
                    source,
                }
            })?;
            remaining.count -= moved;
            if remaining.count == 0 {
                return Ok(ItemStack::EMPTY);
            }
        }
        Ok(remaining)
    }

    /// Removes up to count items from a slot and returns the removed stack.
    pub fn take(&mut self, slot: usize, count: u8) -> Result<ItemStack, InventoryError> {
        let current = self
            .slots
            .get_mut(slot)
            .ok_or(InventoryError::SlotOutOfRange { slot })?;
        if current.is_empty() || count == 0 {
            return Ok(ItemStack::EMPTY);
        }
        let removed = current.count.min(count);
        let result = ItemStack::new(current.item, removed)
            .map_err(|source| InventoryError::InvalidStack { slot, source })?;
        current.count -= removed;
        if current.count == 0 {
            *current = ItemStack::EMPTY;
        }
        Ok(result)
    }

    /// Swaps two slots without allocation. Identical indices are a no-op.
    pub fn swap(&mut self, first: usize, second: usize) -> Result<(), InventoryError> {
        if first >= PLAYER_INVENTORY_SLOTS {
            return Err(InventoryError::SlotOutOfRange { slot: first });
        }
        if second >= PLAYER_INVENTORY_SLOTS {
            return Err(InventoryError::SlotOutOfRange { slot: second });
        }
        self.slots.swap(first, second);
        Ok(())
    }

    /// Counts all stacks of an item without allocating.
    pub fn count_item(&self, item: ItemId) -> u16 {
        self.slots
            .iter()
            .filter(|stack| !stack.is_empty() && stack.item == item)
            .map(|stack| u16::from(stack.count))
            .sum()
    }

    /// Removes an exact item quantity across slots. Returns false and leaves
    /// the inventory unchanged when the requested quantity is unavailable.
    pub fn consume_item(&mut self, item: ItemId, count: u16) -> bool {
        if count == 0 {
            return true;
        }
        if self.count_item(item) < count {
            return false;
        }
        let mut remaining = count;
        for stack in &mut self.slots {
            if stack.is_empty() || stack.item != item {
                continue;
            }
            let removed = remaining.min(u16::from(stack.count)) as u8;
            stack.count -= removed;
            remaining -= u16::from(removed);
            if stack.count == 0 {
                *stack = ItemStack::EMPTY;
            }
            if remaining == 0 {
                break;
            }
        }
        true
    }

    /// Encodes all slots into a fixed-size versioned record.
    pub fn to_bytes(self) -> [u8; PLAYER_INVENTORY_SIZE] {
        let mut bytes = [0; PLAYER_INVENTORY_SIZE];
        bytes[0..4].copy_from_slice(&MAGIC);
        bytes[4] = INVENTORY_VERSION;
        bytes[5] = PLAYER_INVENTORY_SLOTS as u8;
        let mut offset = 6;
        for stack in self.slots {
            bytes[offset..offset + 2].copy_from_slice(&stack.item.0.to_le_bytes());
            bytes[offset + 2] = stack.count;
            offset += 3;
        }
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InventoryError> {
        if bytes.len() != PLAYER_INVENTORY_SIZE {
            return Err(InventoryError::InvalidLength {
                expected: PLAYER_INVENTORY_SIZE,
                actual: bytes.len(),
            });
        }
        if bytes[0..4] != MAGIC {
            return Err(InventoryError::InvalidMagic);
        }
        if bytes[4] != INVENTORY_VERSION {
            return Err(InventoryError::UnsupportedVersion { found: bytes[4] });
        }
        if usize::from(bytes[5]) != PLAYER_INVENTORY_SLOTS {
            return Err(InventoryError::SlotCountMismatch { found: bytes[5] });
        }

        let mut inventory = Self::default();
        let mut offset = 6;
        for (slot, destination) in inventory.slots.iter_mut().enumerate() {
            let item = ItemId(u16::from_le_bytes([bytes[offset], bytes[offset + 1]]));
            let count = bytes[offset + 2];
            offset += 3;
            *destination = if count == 0 && item == ItemId::AIR {
                ItemStack::EMPTY
            } else {
                ItemStack::new(item, count)
                    .map_err(|source| InventoryError::InvalidStack { slot, source })?
            };
        }
        Ok(inventory)
    }
}

fn validate_stack(stack: ItemStack, slot: usize) -> Result<ItemStack, InventoryError> {
    if stack == ItemStack::EMPTY {
        return Ok(ItemStack::EMPTY);
    }
    ItemStack::new(stack.item, stack.count)
        .map_err(|source| InventoryError::InvalidStack { slot, source })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InventoryError {
    InvalidLength { expected: usize, actual: usize },
    InvalidMagic,
    UnsupportedVersion { found: u8 },
    SlotCountMismatch { found: u8 },
    SlotOutOfRange { slot: usize },
    InvalidStack { slot: usize, source: ItemStackError },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_has_fixed_capacity_and_nine_hotbar_slots() {
        let inventory = PlayerInventory::default();
        assert_eq!(inventory.slot_count(), 36);
        assert_eq!(inventory.hotbar_slot_count(), 9);
        assert_eq!(inventory.hotbar_get(8), Some(ItemStack::EMPTY));
        assert_eq!(inventory.hotbar_get(9), None);
    }

    #[test]
    fn insertion_fills_existing_stacks_then_empty_slots() {
        let mut inventory = PlayerInventory::default();
        inventory
            .set(0, ItemStack::new(ItemId::STONE, 60).unwrap())
            .unwrap();
        assert_eq!(
            inventory.insert(ItemStack::new(ItemId::STONE, 10).unwrap()),
            Ok(ItemStack::EMPTY)
        );
        assert_eq!(inventory.get(0).unwrap().count, 64);
        assert_eq!(
            inventory.get(1),
            Some(ItemStack::new(ItemId::STONE, 6).unwrap())
        );
    }

    #[test]
    fn full_inventory_returns_uninserted_remainder_without_losing_items() {
        let mut inventory = PlayerInventory::default();
        for slot in 0..PLAYER_INVENTORY_SLOTS {
            inventory
                .set(slot, ItemStack::new(ItemId::STONE, 64).unwrap())
                .unwrap();
        }
        let remainder = inventory
            .insert(ItemStack::new(ItemId::DIRT, 12).unwrap())
            .unwrap();
        assert_eq!(remainder, ItemStack::new(ItemId::DIRT, 12).unwrap());
        assert_eq!(
            inventory.get(0),
            Some(ItemStack::new(ItemId::STONE, 64).unwrap())
        );
    }

    #[test]
    fn take_and_swap_preserve_stack_counts() {
        let mut inventory = PlayerInventory::default();
        inventory
            .insert(ItemStack::new(ItemId::DIRT, 20).unwrap())
            .unwrap();
        assert_eq!(
            inventory.take(0, 7),
            Ok(ItemStack::new(ItemId::DIRT, 7).unwrap())
        );
        assert_eq!(
            inventory.get(0),
            Some(ItemStack::new(ItemId::DIRT, 13).unwrap())
        );
        inventory.swap(0, 10).unwrap();
        assert_eq!(inventory.get(0), Some(ItemStack::EMPTY));
        assert_eq!(
            inventory.get(10),
            Some(ItemStack::new(ItemId::DIRT, 13).unwrap())
        );
    }

    #[test]
    fn inventory_round_trips_and_rejects_unknown_items() {
        let mut inventory = PlayerInventory::default();
        inventory
            .set(0, ItemStack::new(ItemId::GRASS, 32).unwrap())
            .unwrap();
        let bytes = inventory.to_bytes();
        assert_eq!(bytes.len(), PLAYER_INVENTORY_SIZE);
        assert_eq!(PlayerInventory::from_bytes(&bytes), Ok(inventory));

        let mut corrupt = bytes;
        corrupt[6..8].copy_from_slice(&999_u16.to_le_bytes());
        corrupt[8] = 1;
        assert!(matches!(
            PlayerInventory::from_bytes(&corrupt),
            Err(InventoryError::InvalidStack {
                slot: 0,
                source: ItemStackError::UnknownItem { item: ItemId(999) }
            })
        ));
    }

    #[test]
    fn rejects_invalid_slots_and_noncanonical_empty_stacks() {
        let mut inventory = PlayerInventory::default();
        assert_eq!(
            inventory.set(36, ItemStack::EMPTY),
            Err(InventoryError::SlotOutOfRange { slot: 36 })
        );
        let mut bytes = inventory.to_bytes();
        bytes[6..8].copy_from_slice(&ItemId::STONE.0.to_le_bytes());
        bytes[8] = 0;
        assert!(matches!(
            PlayerInventory::from_bytes(&bytes),
            Err(InventoryError::InvalidStack {
                slot: 0,
                source: ItemStackError::EmptyStack
            })
        ));
    }

    #[test]
    fn count_and_consume_item_span_multiple_slots_without_partial_loss() {
        let mut inventory = PlayerInventory::default();
        inventory
            .set(0, ItemStack::new(ItemId::OAK_LOG, 64).unwrap())
            .unwrap();
        inventory
            .set(1, ItemStack::new(ItemId::OAK_LOG, 12).unwrap())
            .unwrap();

        assert_eq!(inventory.count_item(ItemId::OAK_LOG), 76);
        assert!(!inventory.consume_item(ItemId::OAK_LOG, 77));
        assert_eq!(inventory.count_item(ItemId::OAK_LOG), 76);
        assert!(inventory.consume_item(ItemId::OAK_LOG, 70));
        assert_eq!(inventory.count_item(ItemId::OAK_LOG), 6);
        assert_eq!(
            inventory.get(1),
            Some(ItemStack::new(ItemId::OAK_LOG, 6).unwrap())
        );
    }


}
