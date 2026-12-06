//! Fixed-size hotbar and inventory primitives for the first playable loop.

#![forbid(unsafe_code)]

use rustoria_world::Block;

pub const HOTBAR_SLOTS: usize = 9;
pub const INVENTORY_SLOTS: usize = 27;
pub const MAX_STACK_SIZE: u16 = 64;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ItemStack {
    pub block: Block,
    pub count: u16,
}

impl ItemStack {
    pub const EMPTY: Self = Self {
        block: Block::AIR,
        count: 0,
    };
    pub const fn is_empty(self) -> bool {
        self.count == 0 || self.block.is_air()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InventoryError {
    InvalidSlot,
    EmptySlot,
    Full,
    DifferentItem,
}

#[derive(Clone, Debug)]
pub struct Inventory {
    slots: [ItemStack; INVENTORY_SLOTS],
    selected_hotbar: u8,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            slots: [ItemStack::EMPTY; INVENTORY_SLOTS],
            selected_hotbar: 0,
        }
    }
}

impl Inventory {
    pub fn new() -> Self {
        Self::default()
    }
    pub const fn selected_hotbar(&self) -> usize {
        self.selected_hotbar as usize
    }
    pub fn select_hotbar(&mut self, slot: usize) -> bool {
        if slot >= HOTBAR_SLOTS {
            return false;
        }
        self.selected_hotbar = slot as u8;
        true
    }
    pub fn selected_stack(&self) -> ItemStack {
        self.slots[self.selected_hotbar()]
    }
    pub fn slot(&self, index: usize) -> Option<ItemStack> {
        self.slots.get(index).copied()
    }

    pub fn snapshot_slots(&self) -> [ItemStack; INVENTORY_SLOTS] {
        self.slots
    }

    pub fn from_snapshot(
        slots: [ItemStack; INVENTORY_SLOTS],
        selected_hotbar: usize,
    ) -> Result<Self, InventoryError> {
        if selected_hotbar >= HOTBAR_SLOTS {
            return Err(InventoryError::InvalidSlot);
        }
        if slots
            .iter()
            .any(|stack| (stack.count == 0) != stack.block.is_air() || stack.count > MAX_STACK_SIZE)
        {
            return Err(InventoryError::DifferentItem);
        }
        Ok(Self {
            slots,
            selected_hotbar: selected_hotbar as u8,
        })
    }

    pub fn insert(&mut self, block: Block, count: u16) -> Result<u16, InventoryError> {
        if block.is_air() || count == 0 {
            return Ok(count);
        }
        // Preflight capacity first: insertion is all-or-nothing so callers can
        // safely compose inventory and world edits without partial side effects.
        let mut capacity = 0u32;
        for stack in &self.slots {
            capacity += if stack.is_empty() {
                MAX_STACK_SIZE as u32
            } else if stack.block == block {
                (MAX_STACK_SIZE - stack.count) as u32
            } else {
                0
            };
        }
        if capacity < count as u32 {
            return Err(InventoryError::Full);
        }
        let mut remaining = count;
        for stack in &mut self.slots {
            if stack.block == block && stack.count < MAX_STACK_SIZE {
                let moved = remaining.min(MAX_STACK_SIZE - stack.count);
                stack.count += moved;
                remaining -= moved;
                if remaining == 0 {
                    return Ok(0);
                }
            }
        }
        for stack in &mut self.slots {
            if stack.is_empty() {
                let moved = remaining.min(MAX_STACK_SIZE);
                *stack = ItemStack {
                    block,
                    count: moved,
                };
                remaining -= moved;
                if remaining == 0 {
                    return Ok(0);
                }
            }
        }
        Ok(remaining)
    }

    pub fn consume_selected(&mut self) -> Result<Block, InventoryError> {
        let stack = &mut self.slots[self.selected_hotbar()];
        if stack.is_empty() {
            return Err(InventoryError::EmptySlot);
        }
        let block = stack.block;
        stack.count -= 1;
        if stack.count == 0 {
            *stack = ItemStack::EMPTY;
        }
        Ok(block)
    }

    pub fn remove_one_of(&mut self, block: Block) -> Result<Block, InventoryError> {
        let slot = self
            .slots
            .iter()
            .position(|stack| stack.block == block && !stack.is_empty())
            .ok_or(InventoryError::EmptySlot)?;
        self.remove_one(slot)
    }

    pub fn remove_one(&mut self, slot: usize) -> Result<Block, InventoryError> {
        let stack = self
            .slots
            .get_mut(slot)
            .ok_or(InventoryError::InvalidSlot)?;
        if stack.is_empty() {
            return Err(InventoryError::EmptySlot);
        }
        let block = stack.block;
        stack.count -= 1;
        if stack.count == 0 {
            *stack = ItemStack::EMPTY;
        }
        Ok(block)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stacks_items_and_consumes_selected_hotbar() {
        let mut inventory = Inventory::new();
        assert_eq!(inventory.insert(Block::STONE, 70), Ok(0));
        assert_eq!(inventory.slot(0).unwrap().count, 64);
        assert_eq!(inventory.slot(1).unwrap().count, 6);
        assert_eq!(inventory.consume_selected(), Ok(Block::STONE));
        assert_eq!(inventory.slot(0).unwrap().count, 63);
    }
    #[test]
    fn hotbar_selection_is_bounded() {
        let mut inventory = Inventory::new();
        assert!(inventory.select_hotbar(8));
        assert!(!inventory.select_hotbar(9));
        assert_eq!(inventory.selected_hotbar(), 8);
    }
}
