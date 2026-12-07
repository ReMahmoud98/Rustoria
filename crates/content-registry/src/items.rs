//! Deterministic item definitions and bounded crafting recipes.

#![forbid(unsafe_code)]

use crate::{BlockRegistry, ContentKey, MAX_CONTENT_KEY_LENGTH};
use rustoria_world::Block;
use std::collections::BTreeMap;

pub const MAX_RECIPE_INGREDIENTS: usize = 9;
pub const MAX_RECIPE_OUTPUT: u16 = 64;
pub const CRAFTING_GRID_SLOTS: usize = 9;
pub const CRAFTING_INVENTORY_SLOTS: usize = 27;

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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ItemRegistryError {
    InvalidStackSize,
    DuplicateItem,
    DuplicateBlockItem,
    UnknownItem,
    InvalidRecipe,
    InvalidStack,
    DuplicateRecipe,
    TooManyIngredients,
    InventoryFull,
    EmptyGrid,
    EmptySlot,
    InvalidHotbar,
    NonBlockItem,
}

/// Stable-key inventory for recipes and future modded items.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContentInventory {
    slots: [Option<CraftingStack>; CRAFTING_INVENTORY_SLOTS],
    selected_hotbar: u8,
}

impl Default for ContentInventory {
    fn default() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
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
        let slot = &mut self.slots[self.selected_hotbar as usize];
        let stack = slot.as_mut().ok_or(ItemRegistryError::EmptySlot)?;
        if stack.count == 0 {
            return Err(ItemRegistryError::InvalidStack);
        }
        stack.count -= 1;
        if stack.count == 0 {
            *slot = None;
        }
        Ok(())
    }

    /// Removes one matching item from any inventory slot.
    /// Used to roll back a reserved drop when the corresponding world edit fails.
    pub fn remove_one_of(&mut self, item: &ContentKey) -> Result<(), ItemRegistryError> {
        let slot = self
            .slots
            .iter_mut()
            .find(|slot| slot.as_ref().is_some_and(|stack| &stack.item == item))
            .ok_or(ItemRegistryError::EmptySlot)?;
        let stack = slot.as_mut().ok_or(ItemRegistryError::EmptySlot)?;
        if stack.count == 0 {
            return Err(ItemRegistryError::InvalidStack);
        }
        stack.count -= 1;
        if stack.count == 0 {
            *slot = None;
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
        Ok(Self {
            slots,
            selected_hotbar: selected_hotbar as u8,
        })
    }

    pub fn insert_registered(
        &mut self,
        item: ContentKey,
        count: u16,
        registry: &ItemRegistry,
    ) -> Result<(), ItemRegistryError> {
        let definition = registry.item(&item).ok_or(ItemRegistryError::UnknownItem)?;
        self.insert(item, count, definition.max_stack)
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
        let output_def = self
            .items
            .get(&recipe.output_item)
            .ok_or(ItemRegistryError::UnknownItem)?;
        // Preflight output capacity by attempting insertion on a clone.
        let mut next_inventory = inventory.clone();
        next_inventory.insert(
            recipe.output_item.clone(),
            recipe.output_count,
            output_def.max_stack,
        )?;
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
        self.items
            .keys()
            .position(|candidate| candidate == key)
            .and_then(|index| u16::try_from(index + 1).ok())
    }

    /// Resolves a renderer index produced by presentation_index in this registry.
    pub fn item_at_presentation_index(&self, index: u16) -> Option<(&ContentKey, &ItemDefinition)> {
        let zero_based = usize::from(index.checked_sub(1)?);
        self.items.iter().nth(zero_based)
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
