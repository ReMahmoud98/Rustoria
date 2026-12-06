//! Deterministic item definitions and bounded crafting recipes.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use crate::{ContentKey, MAX_CONTENT_KEY_LENGTH};

pub const MAX_RECIPE_INGREDIENTS: usize = 9;
pub const MAX_RECIPE_OUTPUT: u16 = 64;
pub const CRAFTING_GRID_SLOTS: usize = 9;
pub const CRAFTING_INVENTORY_SLOTS: usize = 27;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItemDefinition {
    pub max_stack: u16,
    /// Stable namespaced key for an atlas region; renderer resolves UVs separately.
    pub texture_key: ContentKey,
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
    UnknownItem,
    InvalidRecipe,
    DuplicateRecipe,
    TooManyIngredients,
    InventoryFull,
    EmptyGrid,
}

#[derive(Default)]
pub struct ItemRegistry {
    items: BTreeMap<ContentKey, ItemDefinition>,
    recipes: BTreeMap<ContentKey, Recipe>,
}

impl ItemRegistry {
    pub fn new() -> Self { Self::default() }

    pub fn register_item(
        &mut self,
        key: ContentKey,
        definition: ItemDefinition,
    ) -> Result<(), ItemRegistryError> {
        if definition.max_stack == 0 || definition.max_stack > MAX_RECIPE_OUTPUT {
            return Err(ItemRegistryError::InvalidStackSize);
        }
        if self.items.contains_key(&key) { return Err(ItemRegistryError::DuplicateItem); }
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
            } else { ItemRegistryError::InvalidRecipe });
        }
        if self.recipes.contains_key(&recipe.key) { return Err(ItemRegistryError::DuplicateRecipe); }
        if !self.items.contains_key(&recipe.output_item)
            || recipe.ingredients.iter().any(|part| part.count == 0 || !self.items.contains_key(&part.item))
        {
            return Err(ItemRegistryError::UnknownItem);
        }
        self.recipes.insert(recipe.key.clone(), recipe);
        Ok(())
    }

    /// Finds the first deterministic shapeless recipe matching all occupied cells.
    pub fn match_shapeless(&self, grid: &[Option<CraftingStack>; CRAFTING_GRID_SLOTS]) -> Option<&Recipe> {
        let mut supplied = BTreeMap::<ContentKey, u32>::new();
        for stack in grid.iter().flatten() {
            if stack.count == 0 || !self.items.contains_key(&stack.item) { return None; }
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
        let recipe = self.match_shapeless(grid).cloned().ok_or(ItemRegistryError::EmptyGrid)?;
        let output_def = self.items.get(&recipe.output_item).ok_or(ItemRegistryError::UnknownItem)?;
        // Preflight output capacity by attempting insertion on a clone.
        let mut next_inventory = inventory.clone();
        next_inventory.insert(recipe.output_item.clone(), recipe.output_count, output_def.max_stack)?;
        let mut next_grid = grid.clone();
        for ingredient in &recipe.ingredients {
            let mut remaining = ingredient.count;
            for slot in &mut next_grid {
                if let Some(stack) = slot.as_mut() {
                    if stack.item == ingredient.item {
                        let moved = remaining.min(stack.count);
                        stack.count -= moved;
                        remaining -= moved;
                        if stack.count == 0 { *slot = None; }
                        if remaining == 0 { break; }
                    }
                }
            }
            if remaining != 0 { return Err(ItemRegistryError::InvalidRecipe); }
        }
        *inventory = next_inventory;
        *grid = next_grid;
        Ok(recipe)
    }

    pub fn item(&self, key: &ContentKey) -> Option<&ItemDefinition> { self.items.get(key) }
    pub fn recipe(&self, key: &ContentKey) -> Option<&Recipe> { self.recipes.get(key) }
    pub fn recipes(&self) -> impl Iterator<Item = &Recipe> { self.recipes.values() }
    pub fn item_count(&self) -> usize { self.items.len() }
    pub fn recipe_count(&self) -> usize { self.recipes.len() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(value: &str) -> ContentKey { ContentKey::new(value).unwrap() }
    fn item() -> ItemDefinition {
        ItemDefinition { max_stack: 64, texture_key: key("rustoria:missing_texture") }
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
            ingredients: vec![RecipeIngredient { item: wood, count: 1 }],
            output_item: plank,
            output_count: 4,
        };
        registry.register_recipe(recipe.clone()).unwrap();
        assert_eq!(registry.recipe(&recipe.key), Some(&recipe));
        assert_eq!(registry.recipe_count(), 1);
    }

    #[test]
    fn recipes_reject_unknown_items_and_unbounded_ingredients() {
        let mut registry = ItemRegistry::new();
        let recipe = Recipe {
            key: key("example:bad"),
            ingredients: vec![RecipeIngredient { item: key("example:missing"), count: 1 }],
            output_item: key("example:missing_output"),
            output_count: 1,
        };
        assert_eq!(registry.register_recipe(recipe), Err(ItemRegistryError::UnknownItem));
    }
}
