//! Built-in Rustoria items and crafting recipes.
//!
//! This catalogue is compiled into the game and is deterministic across
//! platforms and launch sessions. It is never loaded from external packages.

#![forbid(unsafe_code)]

use crate::items::{ItemDefinition, ItemRegistry, ItemRegistryError, Recipe, RecipeIngredient};
use crate::ContentKey;

/// Registers the original base-game item catalogue and its starter recipes.
pub fn register_base_game_items(registry: &mut ItemRegistry) -> Result<(), ItemRegistryError> {
    let items = [
        ("stone", "block_stone"), ("dirt", "block_dirt"),
        ("grass", "block_grass_top"), ("bedrock", "block_bedrock"),
        ("sand", "block_sand"), ("log", "block_wood_side"),
        ("leaves", "block_leaves"), ("coal_ore", "block_coal_ore"),
        ("iron_ore", "block_iron_ore"), ("planks", "block_wood_side"),
        ("stick", "block_wood_side"),
    ];
    for (name, texture) in items {
        registry.register_item(
            key(name),
            ItemDefinition { max_stack: 64, texture_key: key(texture) },
        )?;
    }
    registry.register_recipe(Recipe {
        key: key("recipe_planks_from_log"),
        ingredients: vec![RecipeIngredient { item: key("log"), count: 1 }],
        output_item: key("planks"), output_count: 4,
    })?;
    registry.register_recipe(Recipe {
        key: key("recipe_sticks_from_planks"),
        ingredients: vec![RecipeIngredient { item: key("planks"), count: 2 }],
        output_item: key("stick"), output_count: 4,
    })?;
    Ok(())
}

fn key(name: &str) -> ContentKey {
    ContentKey::new(format!("rustoria:{name}")).expect("static base-game content keys are valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_game_items_and_recipes_are_registered_deterministically() {
        let mut registry = ItemRegistry::new();
        register_base_game_items(&mut registry).unwrap();
        assert_eq!(registry.item_count(), 11);
        assert_eq!(registry.recipe_count(), 2);
        assert!(registry.recipe(&key("recipe_planks_from_log")).is_some());
        assert!(registry.recipe(&key("recipe_sticks_from_planks")).is_some());
    }
}
