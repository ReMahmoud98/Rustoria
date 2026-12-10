//! Deterministic item definitions and bounded crafting recipes.

#![forbid(unsafe_code)]

use crate::{BlockRegistry, ContentKey, MAX_CONTENT_KEY_LENGTH};
use rustoria_world::Block;
use std::collections::BTreeMap;

pub const MAX_RECIPE_INGREDIENTS: usize = 9;
pub const MAX_RECIPE_OUTPUT: u16 = 64;
pub const CRAFTING_GRID_SLOTS: usize = 9;
pub const CRAFTING_INVENTORY_SLOTS: usize = 27;

/// Frozen one-based base-game HUD identities. Never reorder or reuse these
/// indices: the Rust-owned HUD maps them to short labels, while saves keep
/// stable namespaced keys and never persist these presentation values.
pub const BASE_PRESENTATION_ITEM_KEYS: [&str; 18] = [
    "rustoria:bedrock",
    "rustoria:coal_ore",
    "rustoria:dirt",
    "rustoria:grass",
    "rustoria:iron_ore",
    "rustoria:leaves",
    "rustoria:log",
    "rustoria:planks",
    "rustoria:sand",
    "rustoria:stick",
    "rustoria:stone",
    // Preserve pre-tool extension IDs for raw ore drops.
    "rustoria:raw_coal",
    "rustoria:raw_iron",
    "rustoria:iron_pickaxe",
    "rustoria:stone_pickaxe",
    "rustoria:wooden_pickaxe",
    "rustoria:apple",
    "rustoria:bread",
];

/// Compact, Rust-owned HUD labels matching the frozen one-based presentation IDs.
pub const BASE_PRESENTATION_ITEM_LABELS: [&str; 18] = [
    "BED",
    "COAL",
    "DIRT",
    "GRASS",
    "IRON",
    "LEAF",
    "LOG",
    "PLANK",
    "SAND",
    "STICK",
    "STONE",
    "RAW COAL",
    "RAW IRON",
    "IRON PICK",
    "STONE PICK",
    "WOOD PICK",
    "APPLE",
    "BREAD",
];

/// Resolves a built-in HUD label. Zero is reserved for an empty slot.
pub fn base_presentation_label(index: u16) -> Option<&'static str> {
    let offset = usize::from(index.checked_sub(1)?);
    BASE_PRESENTATION_ITEM_LABELS.get(offset).copied()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItemDefinition {
    pub max_stack: u16,
    /// Stable namespaced key for an atlas region; renderer resolves UVs separately.
    pub texture_key: ContentKey,
    /// Block represented by this item, when it is placeable.
    pub block_key: Option<ContentKey>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecipeIngredient {
    pub item: ContentKey,
    pub count: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CraftingStack {
    pub item: ContentKey,
    pub count: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Recipe {
    pub key: ContentKey,
    pub ingredients: Vec<RecipeIngredient>,
    pub output_item: ContentKey,
    pub output_count: u16,
}

/// Bounded deterministic drop rule for a built-in or registered creature key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EntityDropDefinition {
    pub item: ContentKey,
    pub min_count: u16,
    pub max_count: u16,
    /// Chance in thousandths; 1_000 always drops and 0 never drops.
    pub chance_permille: u16,
}

/// Tool family used by the mining rules.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolKind {
    Pickaxe,
    Axe,
    Shovel,
}

/// Runtime tool characteristics. Durability is measured in successful uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolDefinition {
    pub kind: ToolKind,
    pub max_durability: u16,
    pub mining_speed: f32,
    pub harvest_level: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ItemRegistryError {
    InvalidStackSize,
    DuplicateItem,
    DuplicateBlockItem,
    UnknownItem,
    InvalidRecipe,
    InvalidStack,
    DuplicateRecipe,
    DuplicateBlockDrop,
    DuplicateEntityDrop,
    InvalidEntityDrop,
    TooManyIngredients,
    InventoryFull,
    EmptyGrid,
    EmptySlot,
    InvalidHotbar,
    InvalidSlot,
    NonBlockItem,
    InvalidTool,
    DuplicateTool,
}

/// Stable-key inventory for recipes and future modded items.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContentInventory {
    slots: [Option<CraftingStack>; CRAFTING_INVENTORY_SLOTS],
    tool_durability: [u16; CRAFTING_INVENTORY_SLOTS],
    selected_hotbar: u8,
}

impl Default for ContentInventory {
    fn default() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
            tool_durability: [0; CRAFTING_INVENTORY_SLOTS],
            selected_hotbar: 0,
        }
    }
}

impl ContentInventory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn slot(&self, index: usize) -> Option<&CraftingStack> {
        self.slots.get(index).and_then(Option::as_ref)
    }

    pub fn snapshot_slots(&self) -> [Option<CraftingStack>; CRAFTING_INVENTORY_SLOTS] {
        self.slots.clone()
    }

    /// Returns remaining durability for a registered tool in a slot.
    pub fn tool_durability(&self, slot: usize) -> Option<u16> {
        self.slots.get(slot)?.as_ref()?;
        (self.tool_durability[slot] > 0).then_some(self.tool_durability[slot])
    }

    pub fn snapshot_tool_durability(&self) -> [u16; CRAFTING_INVENTORY_SLOTS] {
        self.tool_durability
    }

    /// Damages the selected registered tool after a successful mining operation.
    /// Returns true when the tool broke and was removed.
    pub fn damage_selected_tool(
        &mut self,
        registry: &ItemRegistry,
    ) -> Result<bool, ItemRegistryError> {
        let slot_index = self.selected_hotbar as usize;
        let Some(stack) = self.slots[slot_index].as_ref() else {
            return Ok(false);
        };
        let Some(tool) = registry.tool(&stack.item) else {
            return Ok(false);
        };
        let durability = self.tool_durability[slot_index];
        if durability == 0 || durability > tool.max_durability {
            return Err(ItemRegistryError::InvalidStack);
        }
        let remaining = durability - 1;
        self.tool_durability[slot_index] = remaining;
        if remaining == 0 {
            self.slots[slot_index] = None;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn set_tool_durability(
        &mut self,
        slot: usize,
        durability: u16,
        registry: &ItemRegistry,
    ) -> Result<(), ItemRegistryError> {
        let stack = self
            .slots
            .get(slot)
            .and_then(Option::as_ref)
            .ok_or(ItemRegistryError::EmptySlot)?;
        let tool = registry
            .tool(&stack.item)
            .ok_or(ItemRegistryError::InvalidTool)?;
        if durability == 0 || durability > tool.max_durability {
            return Err(ItemRegistryError::InvalidStack);
        }
        self.tool_durability[slot] = durability;
        Ok(())
    }

    pub const fn selected_hotbar(&self) -> usize {
        self.selected_hotbar as usize
    }

    pub fn select_hotbar(&mut self, slot: usize) -> bool {
        if slot >= 9 {
            return false;
        }
        self.selected_hotbar = slot as u8;
        true
    }

    /// Returns the selected hotbar stack without converting it to a block ID.
    pub fn selected_stack(&self) -> Option<&CraftingStack> {
        self.slots[self.selected_hotbar as usize].as_ref()
    }

    /// Produces a compact renderer-facing item-index/count snapshot.
    /// Index zero is reserved for an empty slot; indices are deterministic
    /// within the active compiled-in registry and are never persisted.
    pub fn presentation_snapshot(
        &self,
        registry: &ItemRegistry,
    ) -> Result<[(u16, u16); CRAFTING_INVENTORY_SLOTS], ItemRegistryError> {
        let mut result = [(0, 0); CRAFTING_INVENTORY_SLOTS];
        for (index, stack) in self.slots.iter().enumerate() {
            if let Some(stack) = stack {
                let definition = registry
                    .item(&stack.item)
                    .ok_or(ItemRegistryError::UnknownItem)?;
                if stack.count == 0 || stack.count > definition.max_stack {
                    return Err(ItemRegistryError::InvalidStack);
                }
                let item_index = registry
                    .presentation_index(&stack.item)
                    .ok_or(ItemRegistryError::UnknownItem)?;
                result[index] = (item_index, stack.count);
            }
        }
        Ok(result)
    }

    /// Consumes one item from the selected hotbar stack.
    pub fn consume_selected(&mut self) -> Result<(), ItemRegistryError> {
        let index = self.selected_hotbar as usize;
        let stack = self.slots[index]
            .as_mut()
            .ok_or(ItemRegistryError::EmptySlot)?;
        if stack.count == 0 {
            return Err(ItemRegistryError::InvalidStack);
        }
        stack.count -= 1;
        if stack.count == 0 {
            self.slots[index] = None;
            self.tool_durability[index] = 0;
        }
        Ok(())
    }

    /// Removes one matching item from any inventory slot.
    /// Used to roll back a reserved drop when the corresponding world edit fails.
    pub fn remove_one_of(&mut self, item: &ContentKey) -> Result<(), ItemRegistryError> {
        let index = self
            .slots
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|stack| &stack.item == item))
            .ok_or(ItemRegistryError::EmptySlot)?;
        let stack = self.slots[index]
            .as_mut()
            .ok_or(ItemRegistryError::EmptySlot)?;
        if stack.count == 0 {
            return Err(ItemRegistryError::InvalidStack);
        }
        stack.count -= 1;
        if stack.count == 0 {
            self.slots[index] = None;
            self.tool_durability[index] = 0;
        }
        Ok(())
    }

    /// Resolves the selected item to a placeable runtime block.
    /// Non-block items are rejected rather than being coerced into a block ID.
    pub fn selected_block(
        &self,
        blocks: &BlockRegistry,
        items: &ItemRegistry,
    ) -> Result<Block, ItemRegistryError> {
        let stack = self.selected_stack().ok_or(ItemRegistryError::EmptySlot)?;
        let definition = items
            .item(&stack.item)
            .ok_or(ItemRegistryError::UnknownItem)?;
        let block_key = definition
            .block_key
            .as_ref()
            .ok_or(ItemRegistryError::NonBlockItem)?;
        blocks
            .get(block_key)
            .map(|definition| definition.runtime_id)
            .ok_or(ItemRegistryError::UnknownItem)
    }

    pub fn from_snapshot(
        slots: [Option<CraftingStack>; CRAFTING_INVENTORY_SLOTS],
        selected_hotbar: usize,
        registry: &ItemRegistry,
    ) -> Result<Self, ItemRegistryError> {
        if selected_hotbar >= 9 {
            return Err(ItemRegistryError::InvalidHotbar);
        }
        for stack in slots.iter().flatten() {
            let definition = registry
                .item(&stack.item)
                .ok_or(ItemRegistryError::UnknownItem)?;
            if stack.count == 0 || stack.count > definition.max_stack {
                return Err(ItemRegistryError::InvalidStack);
            }
        }
        let mut result = Self {
            slots,
            tool_durability: [0; CRAFTING_INVENTORY_SLOTS],
            selected_hotbar: selected_hotbar as u8,
        };
        for (index, stack) in result.slots.iter().enumerate() {
            if let Some(stack) = stack {
                if let Some(tool) = registry.tool(&stack.item) {
                    result.tool_durability[index] = tool.max_durability;
                }
            }
        }
        Ok(result)
    }

    pub fn from_snapshot_with_tool_durability(
        slots: [Option<CraftingStack>; CRAFTING_INVENTORY_SLOTS],
        selected_hotbar: usize,
        durability: [u16; CRAFTING_INVENTORY_SLOTS],
        registry: &ItemRegistry,
    ) -> Result<Self, ItemRegistryError> {
        let mut result = Self::from_snapshot(slots, selected_hotbar, registry)?;
        for (index, stack) in result.slots.iter().enumerate() {
            match stack {
                Some(stack) => match registry.tool(&stack.item) {
                    Some(tool)
                        if durability[index] > 0 && durability[index] <= tool.max_durability =>
                    {
                        result.tool_durability[index] = durability[index];
                    }
                    Some(_) => return Err(ItemRegistryError::InvalidStack),
                    None if durability[index] == 0 => {}
                    None => return Err(ItemRegistryError::InvalidStack),
                },
                None if durability[index] == 0 => {}
                None => return Err(ItemRegistryError::InvalidStack),
            }
        }
        Ok(result)
    }

    /// Returns the total quantity of a stable-key item across all inventory slots.
    pub fn item_count(&self, item: &ContentKey) -> u32 {
        self.slots
            .iter()
            .flatten()
            .filter(|stack| &stack.item == item)
            .map(|stack| u32::from(stack.count))
            .sum()
    }

    /// Consumes an exact quantity across slots after validating the full request.
    /// No slot changes when the requested quantity is unavailable.
    pub fn consume_item(&mut self, item: &ContentKey, count: u16) -> Result<(), ItemRegistryError> {
        if count == 0 {
            return Ok(());
        }
        if self.item_count(item) < u32::from(count) {
            return Err(ItemRegistryError::EmptySlot);
        }
        let mut remaining = count;
        for index in 0..self.slots.len() {
            if remaining == 0 {
                break;
            }
            let Some(stack) = self.slots[index].as_mut() else {
                continue;
            };
            if &stack.item != item {
                continue;
            }
            let consumed = remaining.min(stack.count);
            stack.count -= consumed;
            remaining -= consumed;
            if stack.count == 0 {
                self.slots[index] = None;
                self.tool_durability[index] = 0;
            }
        }
        debug_assert_eq!(remaining, 0);
        Ok(())
    }

    pub fn insert_registered(
        &mut self,
        item: ContentKey,
        count: u16,
        registry: &ItemRegistry,
    ) -> Result<(), ItemRegistryError> {
        let definition = registry.item(&item).ok_or(ItemRegistryError::UnknownItem)?;
        if count == 0 {
            return Ok(());
        }
        let tool = registry.tool(&item);
        self.insert(item.clone(), count, definition.max_stack)?;
        if let Some(tool) = tool {
            if let Some(index) = self
                .slots
                .iter()
                .position(|slot| slot.as_ref().is_some_and(|stack| stack.item == item))
            {
                if self.tool_durability[index] == 0 {
                    self.tool_durability[index] = tool.max_durability;
                }
            }
        }
        Ok(())
    }

    /// Inserts a registered stack into one exact inventory slot.
    /// The destination must be empty or contain the same item; all validation
    /// happens before the slot or its tool durability is changed.
    pub fn insert_registered_at(
        &mut self,
        slot: usize,
        item: ContentKey,
        count: u16,
        registry: &ItemRegistry,
    ) -> Result<(), ItemRegistryError> {
        if slot >= CRAFTING_INVENTORY_SLOTS {
            return Err(ItemRegistryError::InvalidSlot);
        }
        let definition = registry.item(&item).ok_or(ItemRegistryError::UnknownItem)?;
        if count == 0 {
            return Ok(());
        }
        if count > definition.max_stack {
            return Err(ItemRegistryError::InvalidStack);
        }
        let next_count = match self.slots[slot].as_ref() {
            Some(existing) if existing.item != item => {
                return Err(ItemRegistryError::InvalidStack);
            }
            Some(existing) => {
                if existing.count == 0 || existing.count > definition.max_stack {
                    return Err(ItemRegistryError::InvalidStack);
                }
                existing
                    .count
                    .checked_add(count)
                    .filter(|total| *total <= definition.max_stack)
                    .ok_or(ItemRegistryError::InvalidStack)?
            }
            None => count,
        };
        self.slots[slot] = Some(CraftingStack {
            item: item.clone(),
            count: next_count,
        });
        if let Some(tool) = registry.tool(&item) {
            if self.tool_durability[slot] == 0 {
                self.tool_durability[slot] = tool.max_durability;
            }
        } else {
            self.tool_durability[slot] = 0;
        }
        Ok(())
    }

    /// Swaps two inventory slots after validating both indices.
    pub fn swap_slots(&mut self, first: usize, second: usize) -> Result<(), ItemRegistryError> {
        if first >= CRAFTING_INVENTORY_SLOTS || second >= CRAFTING_INVENTORY_SLOTS {
            return Err(ItemRegistryError::InvalidSlot);
        }
        self.slots.swap(first, second);
        self.tool_durability.swap(first, second);
        Ok(())
    }

    /// Moves as much as possible from one slot into an empty or matching slot.
    /// Returns the number of items moved; no mutation occurs for invalid stacks.
    pub fn move_stack(
        &mut self,
        from: usize,
        to: usize,
        registry: &ItemRegistry,
    ) -> Result<u16, ItemRegistryError> {
        if from >= CRAFTING_INVENTORY_SLOTS || to >= CRAFTING_INVENTORY_SLOTS || from == to {
            return Err(ItemRegistryError::InvalidSlot);
        }
        let Some(source) = self.slots[from].as_ref() else {
            return Err(ItemRegistryError::EmptySlot);
        };
        let definition = registry
            .item(&source.item)
            .ok_or(ItemRegistryError::UnknownItem)?;
        if source.count == 0 || source.count > definition.max_stack {
            return Err(ItemRegistryError::InvalidStack);
        }
        let destination_count = match self.slots[to].as_ref() {
            Some(destination) if destination.item != source.item => {
                return Err(ItemRegistryError::InvalidStack);
            }
            Some(destination) => {
                if destination.count == 0 || destination.count > definition.max_stack {
                    return Err(ItemRegistryError::InvalidStack);
                }
                destination.count
            }
            None => 0,
        };
        let moved = source.count.min(definition.max_stack - destination_count);
        if moved == 0 {
            return Ok(0);
        }
        let mut next_source = source.clone();
        next_source.count -= moved;
        let next_destination = match self.slots[to].as_ref() {
            Some(destination) => Some(CraftingStack {
                item: destination.item.clone(),
                count: destination.count + moved,
            }),
            None => Some(CraftingStack {
                item: source.item.clone(),
                count: moved,
            }),
        };
        let source_durability = self.tool_durability[from];
        self.slots[from] = (next_source.count != 0).then_some(next_source);
        self.slots[to] = next_destination;
        if self.slots[from].is_none() {
            self.tool_durability[from] = 0;
            if self.slots[to]
                .as_ref()
                .is_some_and(|stack| registry.tool(&stack.item).is_some())
            {
                self.tool_durability[to] = source_durability;
            }
        }
        Ok(moved)
    }

    /// Splits an exact amount from a source slot into an empty or matching slot.
    /// The operation is all-or-nothing and never exceeds the registered stack cap.
    pub fn split_stack(
        &mut self,
        from: usize,
        to: usize,
        amount: u16,
        registry: &ItemRegistry,
    ) -> Result<(), ItemRegistryError> {
        if from >= CRAFTING_INVENTORY_SLOTS || to >= CRAFTING_INVENTORY_SLOTS || from == to {
            return Err(ItemRegistryError::InvalidSlot);
        }
        if amount == 0 {
            return Err(ItemRegistryError::InvalidStack);
        }
        let source = self.slots[from]
            .as_ref()
            .ok_or(ItemRegistryError::EmptySlot)?
            .clone();
        let definition = registry
            .item(&source.item)
            .ok_or(ItemRegistryError::UnknownItem)?;
        if source.count == 0 || source.count > definition.max_stack || amount > source.count {
            return Err(ItemRegistryError::InvalidStack);
        }
        let destination_count = match self.slots[to].as_ref() {
            Some(destination) if destination.item != source.item => {
                return Err(ItemRegistryError::InvalidStack);
            }
            Some(destination) => destination.count,
            None => 0,
        };
        if destination_count.saturating_add(amount) > definition.max_stack {
            return Err(ItemRegistryError::InvalidStack);
        }
        let mut next_source = source.clone();
        next_source.count -= amount;
        self.slots[from] = (next_source.count != 0).then_some(next_source);
        self.slots[to] = Some(CraftingStack {
            item: source.item,
            count: destination_count + amount,
        });
        Ok(())
    }

    /// Consumes an exact amount from any slot, clearing it when empty.
    pub fn consume_slot(&mut self, slot: usize, amount: u16) -> Result<(), ItemRegistryError> {
        if slot >= CRAFTING_INVENTORY_SLOTS {
            return Err(ItemRegistryError::InvalidSlot);
        }
        if amount == 0 {
            return Err(ItemRegistryError::InvalidStack);
        }
        let remaining = {
            let stack = self.slots[slot]
                .as_mut()
                .ok_or(ItemRegistryError::EmptySlot)?;
            if amount > stack.count {
                return Err(ItemRegistryError::InvalidStack);
            }
            stack.count -= amount;
            stack.count
        };
        if remaining == 0 {
            self.slots[slot] = None;
            self.tool_durability[slot] = 0;
        }
        Ok(())
    }

    pub fn from_block_slots(
        slots: [(Block, u16); CRAFTING_INVENTORY_SLOTS],
        selected_hotbar: usize,
        blocks: &BlockRegistry,
        items: &ItemRegistry,
    ) -> Result<Self, ItemRegistryError> {
        if selected_hotbar >= 9 {
            return Err(ItemRegistryError::InvalidHotbar);
        }
        let mut result = Self::new();
        result.selected_hotbar = selected_hotbar as u8;
        for (index, (block, count)) in slots.into_iter().enumerate() {
            if count == 0 && block.is_air() {
                continue;
            }
            if count == 0 {
                return Err(ItemRegistryError::InvalidStack);
            }
            let block_key = blocks
                .key_for(block)
                .ok_or(ItemRegistryError::UnknownItem)?;
            let item_key = items
                .item_key_for_block(block_key)
                .ok_or(ItemRegistryError::UnknownItem)?;
            let definition = items.item(item_key).ok_or(ItemRegistryError::UnknownItem)?;
            if count > definition.max_stack {
                return Err(ItemRegistryError::InvalidStack);
            }
            result.slots[index] = Some(CraftingStack {
                item: item_key.clone(),
                count,
            });
        }
        Ok(result)
    }

    pub fn to_block_slots(
        &self,
        blocks: &BlockRegistry,
        items: &ItemRegistry,
    ) -> Result<([(Block, u16); CRAFTING_INVENTORY_SLOTS], usize), ItemRegistryError> {
        let mut result = [(Block::AIR, 0); CRAFTING_INVENTORY_SLOTS];
        for (index, stack) in self.slots.iter().enumerate() {
            if let Some(stack) = stack {
                let definition = items
                    .item(&stack.item)
                    .ok_or(ItemRegistryError::UnknownItem)?;
                if stack.count == 0 || stack.count > definition.max_stack {
                    return Err(ItemRegistryError::InvalidStack);
                }
                let block_key = definition
                    .block_key
                    .as_ref()
                    .ok_or(ItemRegistryError::NonBlockItem)?;
                let block = blocks
                    .get(block_key)
                    .ok_or(ItemRegistryError::UnknownItem)?;
                result[index] = (block.runtime_id, stack.count);
            }
        }
        Ok((result, self.selected_hotbar as usize))
    }

    pub fn insert(
        &mut self,
        item: ContentKey,
        count: u16,
        max_stack: u16,
    ) -> Result<(), ItemRegistryError> {
        if count == 0 {
            return Ok(());
        }
        if max_stack == 0 || max_stack > MAX_RECIPE_OUTPUT {
            return Err(ItemRegistryError::InvalidStackSize);
        }
        let capacity: u32 = self
            .slots
            .iter()
            .map(|slot| match slot {
                Some(stack) if stack.item == item => max_stack.saturating_sub(stack.count) as u32,
                None => max_stack as u32,
                _ => 0,
            })
            .sum();
        if capacity < count as u32 {
            return Err(ItemRegistryError::InventoryFull);
        }

        let mut remaining = count;
        for slot in &mut self.slots {
            if let Some(stack) = slot.as_mut() {
                if stack.item == item && stack.count < max_stack {
                    let moved = remaining.min(max_stack - stack.count);
                    stack.count += moved;
                    remaining -= moved;
                    if remaining == 0 {
                        return Ok(());
                    }
                }
            }
        }
        for slot in &mut self.slots {
            if slot.is_none() {
                let moved = remaining.min(max_stack);
                *slot = Some(CraftingStack {
                    item: item.clone(),
                    count: moved,
                });
                remaining -= moved;
                if remaining == 0 {
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct ItemRegistry {
    items: BTreeMap<ContentKey, ItemDefinition>,
    recipes: BTreeMap<ContentKey, Recipe>,
    block_drops: BTreeMap<ContentKey, ContentKey>,
    entity_drops: BTreeMap<ContentKey, Vec<EntityDropDefinition>>,
    tools: BTreeMap<ContentKey, ToolDefinition>,
}

impl ItemRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_item(
        &mut self,
        key: ContentKey,
        definition: ItemDefinition,
    ) -> Result<(), ItemRegistryError> {
        if definition.max_stack == 0 || definition.max_stack > MAX_RECIPE_OUTPUT {
            return Err(ItemRegistryError::InvalidStackSize);
        }
        if self.items.contains_key(&key) {
            return Err(ItemRegistryError::DuplicateItem);
        }
        if let Some(block_key) = definition.block_key.as_ref() {
            if self
                .items
                .values()
                .any(|item| item.block_key.as_ref() == Some(block_key))
            {
                return Err(ItemRegistryError::DuplicateBlockItem);
            }
        }
        self.items.insert(key, definition);
        Ok(())
    }

    /// Registers tool stats only for a dedicated non-placeable, single-item stack.
    pub fn register_tool(
        &mut self,
        item: ContentKey,
        definition: ToolDefinition,
    ) -> Result<(), ItemRegistryError> {
        let Some(item_definition) = self.items.get(&item) else {
            return Err(ItemRegistryError::UnknownItem);
        };
        if item_definition.block_key.is_some()
            || item_definition.max_stack != 1
            || definition.max_durability == 0
            || !definition.mining_speed.is_finite()
            || definition.mining_speed <= 0.0
        {
            return Err(ItemRegistryError::InvalidTool);
        }
        if self.tools.contains_key(&item) {
            return Err(ItemRegistryError::DuplicateTool);
        }
        self.tools.insert(item, definition);
        Ok(())
    }

    pub fn tool(&self, item: &ContentKey) -> Option<ToolDefinition> {
        self.tools.get(item).copied()
    }

    pub fn tools(&self) -> impl Iterator<Item = (&ContentKey, ToolDefinition)> {
        self.tools
            .iter()
            .map(|(key, definition)| (key, *definition))
    }

    pub fn register_recipe(&mut self, recipe: Recipe) -> Result<(), ItemRegistryError> {
        if recipe.key.as_str().len() > MAX_CONTENT_KEY_LENGTH
            || recipe.ingredients.is_empty()
            || recipe.ingredients.len() > MAX_RECIPE_INGREDIENTS
            || recipe.output_count == 0
            || recipe.output_count > MAX_RECIPE_OUTPUT
        {
            return Err(if recipe.ingredients.len() > MAX_RECIPE_INGREDIENTS {
                ItemRegistryError::TooManyIngredients
            } else {
                ItemRegistryError::InvalidRecipe
            });
        }
        if self.recipes.contains_key(&recipe.key) {
            return Err(ItemRegistryError::DuplicateRecipe);
        }
        if !self.items.contains_key(&recipe.output_item)
            || recipe
                .ingredients
                .iter()
                .any(|part| part.count == 0 || !self.items.contains_key(&part.item))
        {
            return Err(ItemRegistryError::UnknownItem);
        }
        self.recipes.insert(recipe.key.clone(), recipe);
        Ok(())
    }

    /// Finds the first deterministic shapeless recipe matching all occupied cells.
    pub fn match_shapeless(
        &self,
        grid: &[Option<CraftingStack>; CRAFTING_GRID_SLOTS],
    ) -> Option<&Recipe> {
        let mut supplied = BTreeMap::<ContentKey, u32>::new();
        for stack in grid.iter().flatten() {
            let definition = self.items.get(&stack.item)?;
            if stack.count == 0 || stack.count > definition.max_stack {
                return None;
            }
            *supplied.entry(stack.item.clone()).or_default() += stack.count as u32;
        }
        self.recipes.values().find(|recipe| {
            let mut required = BTreeMap::<ContentKey, u32>::new();
            for ingredient in &recipe.ingredients {
                *required.entry(ingredient.item.clone()).or_default() += ingredient.count as u32;
            }
            required == supplied
        })
    }

    /// Atomically consumes a matched shapeless recipe and inserts its output.
    /// Neither crafting grid nor inventory changes if output capacity is insufficient.
    pub fn craft_shapeless(
        &self,
        grid: &mut [Option<CraftingStack>; CRAFTING_GRID_SLOTS],
        inventory: &mut ContentInventory,
    ) -> Result<Recipe, ItemRegistryError> {
        let recipe = self
            .match_shapeless(grid)
            .cloned()
            .ok_or(ItemRegistryError::EmptyGrid)?;
        self.items
            .get(&recipe.output_item)
            .ok_or(ItemRegistryError::UnknownItem)?;
        // Preflight output capacity and initialize tool durability on a clone.
        let mut next_inventory = inventory.clone();
        next_inventory.insert_registered(recipe.output_item.clone(), recipe.output_count, self)?;
        let mut next_grid = grid.clone();
        for ingredient in &recipe.ingredients {
            let mut remaining = ingredient.count;
            for slot in &mut next_grid {
                if let Some(stack) = slot.as_mut() {
                    if stack.item == ingredient.item {
                        let moved = remaining.min(stack.count);
                        stack.count -= moved;
                        remaining -= moved;
                        if stack.count == 0 {
                            *slot = None;
                        }
                        if remaining == 0 {
                            break;
                        }
                    }
                }
            }
            if remaining != 0 {
                return Err(ItemRegistryError::InvalidRecipe);
            }
        }
        *inventory = next_inventory;
        *grid = next_grid;
        Ok(recipe)
    }

    /// Registers an explicit mining drop for a stable block key. Unmapped blocks
    /// retain the default one-block-item drop when such an item exists.
    pub fn register_block_drop(
        &mut self,
        block_key: ContentKey,
        drop_item: ContentKey,
    ) -> Result<(), ItemRegistryError> {
        if !self.items.contains_key(&drop_item) {
            return Err(ItemRegistryError::UnknownItem);
        }
        if self.block_drops.contains_key(&block_key) {
            return Err(ItemRegistryError::DuplicateBlockDrop);
        }
        self.block_drops.insert(block_key, drop_item);
        Ok(())
    }

    /// Registers a bounded stable-key drop for a creature kind such as rustoria:cow.
    /// Multiple different items may be registered for the same creature.
    pub fn register_entity_drop(
        &mut self,
        entity_key: ContentKey,
        drop: EntityDropDefinition,
    ) -> Result<(), ItemRegistryError> {
        let Some(item) = self.items.get(&drop.item) else {
            return Err(ItemRegistryError::UnknownItem);
        };
        if drop.min_count == 0
            || drop.max_count < drop.min_count
            || drop.max_count > item.max_stack
            || drop.chance_permille > 1_000
        {
            return Err(ItemRegistryError::InvalidEntityDrop);
        }
        let drops = self.entity_drops.entry(entity_key).or_default();
        if drops.iter().any(|existing| existing.item == drop.item) {
            return Err(ItemRegistryError::DuplicateEntityDrop);
        }
        drops.push(drop);
        drops.sort_by(|left, right| left.item.cmp(&right.item));
        Ok(())
    }

    /// Returns deterministic registered drops for a stable creature key.
    pub fn drops_for_entity(&self, entity_key: &ContentKey) -> &[EntityDropDefinition] {
        self.entity_drops
            .get(entity_key)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Iterates creature drop tables in stable key order.
    pub fn entity_drops(&self) -> impl Iterator<Item = (&ContentKey, &[EntityDropDefinition])> {
        self.entity_drops
            .iter()
            .map(|(key, drops)| (key, drops.as_slice()))
    }

    /// Returns whether the selected hotbar item can harvest a block's registered drop.
    /// Bedrock is intentionally unbreakable; stone and ores require a pickaxe, and
    /// iron ore requires at least stone-pickaxe harvest level.
    pub fn can_harvest_block(
        &self,
        block_key: &ContentKey,
        selected_item: Option<&ContentKey>,
    ) -> bool {
        let (required_kind, required_level) = match block_key.as_str() {
            "rustoria:bedrock" => return false,
            "rustoria:stone" | "rustoria:coal_ore" => (ToolKind::Pickaxe, 0),
            "rustoria:iron_ore" | "rustoria:copper_ore" => (ToolKind::Pickaxe, 1),
            "rustoria:gold_ore" => (ToolKind::Pickaxe, 2),
            _ => return true,
        };
        selected_item
            .and_then(|item| self.tool(item))
            .is_some_and(|tool| tool.kind == required_kind && tool.harvest_level >= required_level)
    }

    /// Resolves an explicit block drop, falling back to the matching placeable
    /// block item for ordinary terrain blocks.
    pub fn drop_for_block(&self, block_key: &ContentKey) -> Option<&ContentKey> {
        self.block_drops
            .get(block_key)
            .or_else(|| self.item_key_for_block(block_key))
    }

    /// Iterates explicit stable block-to-drop overrides in key order.
    pub fn block_drops(&self) -> impl Iterator<Item = (&ContentKey, &ContentKey)> {
        self.block_drops.iter()
    }

    pub fn item_key_for_block(&self, block_key: &ContentKey) -> Option<&ContentKey> {
        self.items.iter().find_map(|(item_key, definition)| {
            (definition.block_key.as_ref() == Some(block_key)).then_some(item_key)
        })
    }

    pub fn item(&self, key: &ContentKey) -> Option<&ItemDefinition> {
        self.items.get(key)
    }

    /// Returns a deterministic, non-persistent renderer index for a stable item key.
    /// The index is one-based so zero can represent an empty slot.
    pub fn presentation_index(&self, key: &ContentKey) -> Option<u16> {
        self.items.get(key)?;
        if let Some(index) = BASE_PRESENTATION_ITEM_KEYS
            .iter()
            .position(|candidate| *candidate == key.as_str())
        {
            return u16::try_from(index + 1).ok();
        }
        let extra_index = self
            .items
            .keys()
            .filter(|candidate| {
                !BASE_PRESENTATION_ITEM_KEYS.contains(&candidate.as_str()) && *candidate < key
            })
            .count();
        u16::try_from(BASE_PRESENTATION_ITEM_KEYS.len() + extra_index + 1).ok()
    }

    /// Resolves a renderer index produced by presentation_index in this registry.
    pub fn item_at_presentation_index(&self, index: u16) -> Option<(&ContentKey, &ItemDefinition)> {
        let zero_based = usize::from(index.checked_sub(1)?);
        if zero_based < BASE_PRESENTATION_ITEM_KEYS.len() {
            let key = ContentKey::new(BASE_PRESENTATION_ITEM_KEYS[zero_based]).ok()?;
            return self.items.get_key_value(&key);
        }
        self.items
            .iter()
            .filter(|(key, _)| !BASE_PRESENTATION_ITEM_KEYS.contains(&key.as_str()))
            .nth(zero_based - BASE_PRESENTATION_ITEM_KEYS.len())
    }
    pub fn recipe(&self, key: &ContentKey) -> Option<&Recipe> {
        self.recipes.get(key)
    }
    pub fn recipes(&self) -> impl Iterator<Item = &Recipe> {
        self.recipes.values()
    }
    pub fn items(&self) -> impl Iterator<Item = (&ContentKey, &ItemDefinition)> {
        self.items.iter()
    }

    pub fn item_count(&self) -> usize {
        self.items.len()
    }
    pub fn recipe_count(&self) -> usize {
        self.recipes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(value: &str) -> ContentKey {
        ContentKey::new(value).unwrap()
    }
    fn item() -> ItemDefinition {
        ItemDefinition {
            max_stack: 64,
            texture_key: key("rustoria:missing_texture"),
            block_key: None,
        }
    }

    #[test]
    fn tool_registry_requires_single_item_stacks_and_valid_runtime_stats() {
        let mut registry = ItemRegistry::new();
        let tool = key("rustoria:pickaxe");
        registry
            .register_item(
                tool.clone(),
                ItemDefinition {
                    max_stack: 1,
                    texture_key: key("rustoria:tool_texture"),
                    block_key: None,
                },
            )
            .unwrap();
        let definition = ToolDefinition {
            kind: ToolKind::Pickaxe,
            max_durability: 80,
            mining_speed: 2.5,
            harvest_level: 1,
        };
        registry.register_tool(tool.clone(), definition).unwrap();
        assert_eq!(registry.tool(&tool), Some(definition));
        assert_eq!(
            registry.register_tool(tool.clone(), definition),
            Err(ItemRegistryError::DuplicateTool)
        );

        let mut invalid = ItemRegistry::new();
        let stackable = key("rustoria:stackable_pickaxe");
        invalid
            .register_item(
                stackable.clone(),
                ItemDefinition {
                    max_stack: 64,
                    texture_key: key("rustoria:tool_texture"),
                    block_key: None,
                },
            )
            .unwrap();
        assert_eq!(
            invalid.register_tool(stackable, definition),
            Err(ItemRegistryError::InvalidTool)
        );
        assert_eq!(
            invalid.register_tool(key("rustoria:missing"), definition),
            Err(ItemRegistryError::UnknownItem)
        );
    }

    #[test]
    fn entity_drop_registration_validates_items_ranges_and_duplicate_rules() {
        let mut registry = ItemRegistry::new();
        let beef = key("rustoria:beef");
        registry.register_item(beef.clone(), item()).unwrap();
        let drop = EntityDropDefinition {
            item: beef.clone(),
            min_count: 1,
            max_count: 2,
            chance_permille: 750,
        };
        registry
            .register_entity_drop(key("rustoria:cow"), drop.clone())
            .unwrap();
        assert_eq!(
            registry.drops_for_entity(&key("rustoria:cow")),
            std::slice::from_ref(&drop)
        );
        assert_eq!(
            registry.register_entity_drop(key("rustoria:cow"), drop),
            Err(ItemRegistryError::DuplicateEntityDrop)
        );
        assert_eq!(
            registry.register_entity_drop(
                key("rustoria:sheep"),
                EntityDropDefinition {
                    item: beef.clone(),
                    min_count: 0,
                    max_count: 1,
                    chance_permille: 1_000,
                },
            ),
            Err(ItemRegistryError::InvalidEntityDrop)
        );
        assert_eq!(
            registry.register_entity_drop(
                key("rustoria:sheep"),
                EntityDropDefinition {
                    item: beef,
                    min_count: 1,
                    max_count: 2,
                    chance_permille: 1_001,
                },
            ),
            Err(ItemRegistryError::InvalidEntityDrop)
        );
    }

    #[test]
    fn recipe_registration_is_validated_and_deterministic() {
        let mut registry = ItemRegistry::new();
        let wood = key("rustoria:wood");
        let plank = key("rustoria:plank");
        registry.register_item(wood.clone(), item()).unwrap();
        registry.register_item(plank.clone(), item()).unwrap();
        let recipe = Recipe {
            key: key("rustoria:planks_from_wood"),
            ingredients: vec![RecipeIngredient {
                item: wood,
                count: 1,
            }],
            output_item: plank,
            output_count: 4,
        };
        registry.register_recipe(recipe.clone()).unwrap();
        assert_eq!(registry.recipe(&recipe.key), Some(&recipe));
        assert_eq!(registry.recipe_count(), 1);
    }

    #[test]
    fn recipe_matching_rejects_stacks_above_registered_limit() {
        let mut registry = ItemRegistry::new();
        let wood = key("rustoria:wood");
        let plank = key("rustoria:plank");
        registry.register_item(wood.clone(), item()).unwrap();
        registry.register_item(plank.clone(), item()).unwrap();
        registry
            .register_recipe(Recipe {
                key: key("rustoria:planks"),
                ingredients: vec![RecipeIngredient {
                    item: wood.clone(),
                    count: 1,
                }],
                output_item: plank,
                output_count: 4,
            })
            .unwrap();

        let mut grid: [Option<CraftingStack>; CRAFTING_GRID_SLOTS] = std::array::from_fn(|_| None);
        grid[0] = Some(CraftingStack {
            item: wood,
            count: MAX_RECIPE_OUTPUT + 1,
        });
        assert!(registry.match_shapeless(&grid).is_none());
    }

    #[test]
    fn crafting_consumes_grid_and_adds_output_atomically() {
        let mut registry = ItemRegistry::new();
        let wood = key("rustoria:wood");
        let plank = key("rustoria:plank");
        registry.register_item(wood.clone(), item()).unwrap();
        registry.register_item(plank.clone(), item()).unwrap();
        registry
            .register_recipe(Recipe {
                key: key("rustoria:planks"),
                ingredients: vec![RecipeIngredient {
                    item: wood.clone(),
                    count: 2,
                }],
                output_item: plank.clone(),
                output_count: 4,
            })
            .unwrap();
        let mut grid: [Option<CraftingStack>; CRAFTING_GRID_SLOTS] = std::array::from_fn(|_| None);
        grid[0] = Some(CraftingStack {
            item: wood,
            count: 2,
        });
        let mut inventory = ContentInventory::new();
        registry.craft_shapeless(&mut grid, &mut inventory).unwrap();
        assert!(grid.iter().all(Option::is_none));
        assert_eq!(
            inventory.slot(0).unwrap(),
            &CraftingStack {
                item: plank,
                count: 4
            }
        );
    }

    #[test]
    fn failed_output_capacity_leaves_grid_and_inventory_unchanged() {
        let mut registry = ItemRegistry::new();
        let wood = key("rustoria:wood");
        let plank = key("rustoria:plank");
        registry.register_item(wood.clone(), item()).unwrap();
        registry.register_item(plank.clone(), item()).unwrap();
        registry
            .register_recipe(Recipe {
                key: key("rustoria:planks"),
                ingredients: vec![RecipeIngredient {
                    item: wood.clone(),
                    count: 1,
                }],
                output_item: plank,
                output_count: 4,
            })
            .unwrap();
        let mut grid: [Option<CraftingStack>; CRAFTING_GRID_SLOTS] = std::array::from_fn(|_| None);
        grid[0] = Some(CraftingStack {
            item: wood,
            count: 1,
        });
        let original_grid = grid.clone();
        let mut inventory = ContentInventory::new();
        for n in 0..CRAFTING_INVENTORY_SLOTS {
            inventory
                .insert(key(&format!("example:item{n}")), 64, 64)
                .unwrap();
        }
        let original_inventory = inventory.clone();
        assert_eq!(
            registry.craft_shapeless(&mut grid, &mut inventory),
            Err(ItemRegistryError::InventoryFull)
        );
        assert_eq!(grid, original_grid);
        assert_eq!(inventory, original_inventory);
    }

    #[test]
    fn block_inventory_bridge_uses_stable_item_keys_and_preserves_hotbar() {
        let content = crate::BaseGameContent::new();
        let mut slots = [(Block::AIR, 0); CRAFTING_INVENTORY_SLOTS];
        slots[0] = (Block::STONE, 12);
        slots[4] = (Block::DIRT, 3);
        let inventory =
            ContentInventory::from_block_slots(slots, 4, &content.blocks, &content.items).unwrap();
        assert_eq!(inventory.slot(0).unwrap().item.as_str(), "rustoria:stone");
        assert_eq!(inventory.slot(4).unwrap().item.as_str(), "rustoria:dirt");
        assert_eq!(inventory.selected_hotbar(), 4);
        let (restored, selected) = inventory
            .to_block_slots(&content.blocks, &content.items)
            .unwrap();
        assert_eq!(restored, slots);
        assert_eq!(selected, 4);
    }

    #[test]
    fn block_inventory_bridge_rejects_non_block_items_without_data_loss() {
        let content = crate::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        inventory
            .insert_registered(key("rustoria:stick"), 2, &content.items)
            .unwrap();
        assert_eq!(
            inventory.to_block_slots(&content.blocks, &content.items),
            Err(ItemRegistryError::NonBlockItem)
        );
    }

    #[test]
    fn content_inventory_snapshot_validates_registered_items_and_hotbar() {
        let content = crate::BaseGameContent::new();
        let mut slots: [Option<CraftingStack>; CRAFTING_INVENTORY_SLOTS] =
            std::array::from_fn(|_| None);
        slots[0] = Some(CraftingStack {
            item: key("rustoria:stick"),
            count: 4,
        });
        let restored = ContentInventory::from_snapshot(slots.clone(), 2, &content.items).unwrap();
        assert_eq!(restored.slot(0).unwrap().count, 4);
        assert_eq!(restored.selected_hotbar(), 2);
        slots[0] = Some(CraftingStack {
            item: key("rustoria:missing"),
            count: 1,
        });
        assert_eq!(
            ContentInventory::from_snapshot(slots, 2, &content.items),
            Err(ItemRegistryError::UnknownItem)
        );
    }

    #[test]
    fn base_game_presentation_indices_are_frozen_and_reverse_resolvable() {
        let content = crate::BaseGameContent::new();
        for (offset, stable_key) in BASE_PRESENTATION_ITEM_KEYS.iter().enumerate() {
            let key = ContentKey::new(*stable_key).unwrap();
            let index = u16::try_from(offset + 1).unwrap();
            assert_eq!(content.items.presentation_index(&key), Some(index));
            let (resolved, _) = content.items.item_at_presentation_index(index).unwrap();
            assert_eq!(resolved, &key);
        }

        let extra_key = key("rustoria:zinc_ingot");
        let mut registry = ItemRegistry::new();
        for (stable_key, definition) in content.items.items() {
            registry
                .register_item(stable_key.clone(), definition.clone())
                .unwrap();
        }
        registry
            .register_item(
                extra_key.clone(),
                ItemDefinition {
                    max_stack: 64,
                    texture_key: key("rustoria:block_stone"),
                    block_key: None,
                },
            )
            .unwrap();
        let extra_index = u16::try_from(content.items.item_count() + 1).unwrap();
        assert_eq!(registry.presentation_index(&extra_key), Some(extra_index));
        assert_eq!(
            registry.item_at_presentation_index(extra_index).unwrap().0,
            &extra_key
        );
    }

    #[test]
    fn mining_harvest_rules_require_the_correct_pickaxe_tier() {
        let content = crate::BaseGameContent::new();
        let stone = key("rustoria:stone");
        let coal = key("rustoria:coal_ore");
        let iron = key("rustoria:iron_ore");
        let bedrock = key("rustoria:bedrock");
        let wooden = key("rustoria:wooden_pickaxe");
        let stone_pick = key("rustoria:stone_pickaxe");
        let iron_pick = key("rustoria:iron_pickaxe");

        assert!(!content.items.can_harvest_block(&stone, None));
        assert!(content.items.can_harvest_block(&stone, Some(&wooden)));
        assert!(content.items.can_harvest_block(&coal, Some(&wooden)));
        assert!(!content.items.can_harvest_block(&iron, Some(&wooden)));
        assert!(content.items.can_harvest_block(&iron, Some(&stone_pick)));
        assert!(content.items.can_harvest_block(&iron, Some(&iron_pick)));
        assert!(!content.items.can_harvest_block(&bedrock, Some(&iron_pick)));
        assert!(content.items.can_harvest_block(&key("rustoria:dirt"), None));
    }

    #[test]
    fn crafted_pickaxes_receive_full_initial_durability() {
        let content = crate::BaseGameContent::new();
        let mut grid: [Option<CraftingStack>; CRAFTING_GRID_SLOTS] = std::array::from_fn(|_| None);
        for cell in grid.iter_mut().take(3) {
            *cell = Some(CraftingStack {
                item: key("rustoria:planks"),
                count: 1,
            });
        }
        for cell in grid.iter_mut().skip(3).take(2) {
            *cell = Some(CraftingStack {
                item: key("rustoria:stick"),
                count: 1,
            });
        }
        let mut inventory = ContentInventory::new();
        let recipe = content
            .items
            .craft_shapeless(&mut grid, &mut inventory)
            .unwrap();
        assert_eq!(recipe.key.as_str(), "rustoria:recipe_wooden_pickaxe");
        assert_eq!(
            inventory.slot(0).unwrap().item.as_str(),
            "rustoria:wooden_pickaxe"
        );
        assert_eq!(inventory.tool_durability(0), Some(59));
    }

    #[test]
    fn tool_durability_moves_with_slots_and_breaks_transactionally() {
        let content = crate::BaseGameContent::new();
        let wooden = key("rustoria:wooden_pickaxe");
        let mut inventory = ContentInventory::new();
        inventory
            .insert_registered(wooden.clone(), 1, &content.items)
            .unwrap();
        assert_eq!(inventory.tool_durability(0), Some(59));
        inventory.set_tool_durability(0, 2, &content.items).unwrap();
        inventory.swap_slots(0, 4).unwrap();
        assert_eq!(inventory.tool_durability(0), None);
        assert_eq!(inventory.tool_durability(4), Some(2));
        assert_eq!(inventory.damage_selected_tool(&content.items), Ok(false));
        inventory.select_hotbar(4);
        assert_eq!(inventory.damage_selected_tool(&content.items), Ok(false));
        assert_eq!(inventory.tool_durability(4), Some(1));
        assert_eq!(inventory.damage_selected_tool(&content.items), Ok(true));
        assert!(inventory.slot(4).is_none());
        assert_eq!(inventory.tool_durability(4), None);
    }

    #[test]
    fn pickaxe_ids_extend_the_frozen_catalogue_without_shifting_raw_resources() {
        let content = crate::BaseGameContent::new();
        assert_eq!(
            content.items.presentation_index(&key("rustoria:raw_coal")),
            Some(12)
        );
        assert_eq!(
            content.items.presentation_index(&key("rustoria:raw_iron")),
            Some(13)
        );
        assert_eq!(
            content
                .items
                .presentation_index(&key("rustoria:iron_pickaxe")),
            Some(14)
        );
        assert_eq!(
            content
                .items
                .presentation_index(&key("rustoria:stone_pickaxe")),
            Some(15)
        );
        assert_eq!(
            content
                .items
                .presentation_index(&key("rustoria:wooden_pickaxe")),
            Some(16)
        );
    }

    #[test]
    fn exact_item_consumption_spans_slots_and_is_atomic_when_insufficient() {
        let content = crate::BaseGameContent::new();
        let log = key("rustoria:log");
        let mut inventory = ContentInventory::new();
        inventory
            .insert_registered(log.clone(), 2, &content.items)
            .unwrap();
        inventory
            .insert_registered(log.clone(), 3, &content.items)
            .unwrap();

        assert_eq!(inventory.item_count(&log), 5);
        inventory.consume_item(&log, 4).unwrap();
        assert_eq!(inventory.item_count(&log), 1);
        let before = inventory.snapshot_slots();
        assert_eq!(
            inventory.consume_item(&log, 2),
            Err(ItemRegistryError::EmptySlot)
        );
        assert_eq!(inventory.snapshot_slots(), before);
    }

    #[test]
    fn inventory_stack_moves_and_splits_are_bounded_and_atomic() {
        let content = crate::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        let stick = key("rustoria:stick");
        inventory
            .insert_registered(stick.clone(), 20, &content.items)
            .unwrap();

        assert_eq!(inventory.move_stack(0, 1, &content.items), Ok(20));
        assert!(inventory.slot(0).is_none());
        assert_eq!(inventory.slot(1).unwrap().count, 20);
        inventory.split_stack(1, 2, 7, &content.items).unwrap();
        assert_eq!(inventory.slot(1).unwrap().count, 13);
        assert_eq!(inventory.slot(2).unwrap().count, 7);
        assert_eq!(inventory.consume_slot(2, 7), Ok(()));
        assert!(inventory.slot(2).is_none());
        assert_eq!(
            inventory.move_stack(1, CRAFTING_INVENTORY_SLOTS, &content.items),
            Err(ItemRegistryError::InvalidSlot)
        );
    }

    #[test]
    fn inventory_move_refuses_different_items_without_swapping_or_mutating() {
        let content = crate::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        inventory
            .insert_registered(key("rustoria:stick"), 3, &content.items)
            .unwrap();
        inventory
            .insert_registered(key("rustoria:dirt"), 4, &content.items)
            .unwrap();
        let before = inventory.snapshot_slots();

        assert_eq!(
            inventory.move_stack(0, 1, &content.items),
            Err(ItemRegistryError::InvalidStack)
        );
        assert_eq!(inventory.snapshot_slots(), before);
    }

    #[test]
    fn remove_one_of_rolls_back_the_matching_item_without_touching_other_stacks() {
        let content = crate::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        let stick = key("rustoria:stick");
        let dirt = key("rustoria:dirt");
        inventory
            .insert_registered(stick.clone(), 2, &content.items)
            .unwrap();
        inventory
            .insert_registered(dirt.clone(), 3, &content.items)
            .unwrap();

        inventory.remove_one_of(&stick).unwrap();

        assert_eq!(inventory.slot(0).unwrap().item, stick);
        assert_eq!(inventory.slot(0).unwrap().count, 1);
        assert_eq!(inventory.slot(1).unwrap().item, dirt);
        assert_eq!(inventory.slot(1).unwrap().count, 3);
        inventory.remove_one_of(&stick).unwrap();
        assert!(inventory.slot(0).is_none());
        assert_eq!(
            inventory.remove_one_of(&stick),
            Err(ItemRegistryError::EmptySlot)
        );
    }

    #[test]
    fn selected_block_rejects_non_block_items_and_resolves_placeable_items() {
        let content = crate::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        inventory
            .insert_registered(key("rustoria:stick"), 1, &content.items)
            .unwrap();
        assert_eq!(
            inventory.selected_block(&content.blocks, &content.items),
            Err(ItemRegistryError::NonBlockItem)
        );
        inventory.remove_one_of(&key("rustoria:stick")).unwrap();
        inventory
            .insert_registered(key("rustoria:stone"), 1, &content.items)
            .unwrap();
        assert_eq!(
            inventory.selected_block(&content.blocks, &content.items),
            Ok(Block::STONE)
        );
    }

    #[test]
    fn selected_content_stack_can_be_consumed_without_block_conversion() {
        let content = crate::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        inventory
            .insert_registered(key("rustoria:stick"), 2, &content.items)
            .unwrap();
        assert_eq!(
            inventory.selected_stack().unwrap().item.as_str(),
            "rustoria:stick"
        );
        inventory.consume_selected().unwrap();
        assert_eq!(inventory.selected_stack().unwrap().count, 1);
        inventory.consume_selected().unwrap();
        assert!(inventory.selected_stack().is_none());
        assert_eq!(
            inventory.consume_selected(),
            Err(ItemRegistryError::EmptySlot)
        );
    }

    #[test]
    fn presentation_snapshot_uses_deterministic_registry_indices() {
        let first = crate::BaseGameContent::new();
        let second = crate::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        inventory
            .insert_registered(key("rustoria:stick"), 5, &first.items)
            .unwrap();
        inventory
            .insert_registered(key("rustoria:stone"), 8, &first.items)
            .unwrap();
        let snapshot = inventory.presentation_snapshot(&first.items).unwrap();
        assert_eq!(snapshot[0].1, 5);
        assert_eq!(snapshot[1].1, 8);
        assert_eq!(
            first.items.presentation_index(&key("rustoria:stick")),
            second.items.presentation_index(&key("rustoria:stick"))
        );
        let (resolved, _) = first
            .items
            .item_at_presentation_index(snapshot[0].0)
            .unwrap();
        assert_eq!(resolved.as_str(), "rustoria:stick");
        assert_eq!(first.items.item_at_presentation_index(0), None);
    }

    #[test]
    fn presentation_snapshot_rejects_unregistered_item_keys() {
        let content = crate::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        inventory.insert(key("example:missing"), 1, 64).unwrap();
        assert_eq!(
            inventory.presentation_snapshot(&content.items),
            Err(ItemRegistryError::UnknownItem)
        );
    }

    #[test]
    fn recipes_reject_unknown_items_and_unbounded_ingredients() {
        let mut registry = ItemRegistry::new();
        let recipe = Recipe {
            key: key("example:bad"),
            ingredients: vec![RecipeIngredient {
                item: key("example:missing"),
                count: 1,
            }],
            output_item: key("example:missing_output"),
            output_count: 1,
        };
        assert_eq!(
            registry.register_recipe(recipe),
            Err(ItemRegistryError::UnknownItem)
        );
    }
}

#[cfg(test)]
mod presentation_label_tests {
    use super::*;

    #[test]
    fn built_in_labels_match_the_frozen_presentation_indices() {
        assert_eq!(
            BASE_PRESENTATION_ITEM_KEYS.len(),
            BASE_PRESENTATION_ITEM_LABELS.len()
        );
        for (offset, label) in BASE_PRESENTATION_ITEM_LABELS.iter().enumerate() {
            assert_eq!(base_presentation_label((offset + 1) as u16), Some(*label));
        }
        assert_eq!(base_presentation_label(0), None);
        assert_eq!(base_presentation_label(19), None);
    }
}
