//! Built-in Rustoria items and crafting recipes.
//!
//! This catalogue is compiled into the game and is deterministic across
//! platforms and launch sessions. It is never loaded from external packages.

#![forbid(unsafe_code)]

use crate::items::{ItemDefinition, ItemRegistry, ItemRegistryError, Recipe, RecipeIngredient};
use crate::materials::{register_base_materials, MaterialRegistry};
use crate::BlockRegistry;
use crate::ContentKey;

/// Registers the original base-game item catalogue and its starter recipes.
pub fn register_base_game_items(registry: &mut ItemRegistry) -> Result<(), ItemRegistryError> {
    let items = [
        ("stone", "block_stone"),
        ("dirt", "block_dirt"),
        ("grass", "block_grass_top"),
        ("bedrock", "block_bedrock"),
        ("sand", "block_sand"),
        ("log", "block_wood_side"),
        ("leaves", "block_leaves"),
        ("coal_ore", "block_coal_ore"),
        ("iron_ore", "block_iron_ore"),
        ("planks", "block_wood_side"),
        ("stick", "block_wood_side"),
    ];
    for (name, texture) in items {
        registry.register_item(
            key(name),
            ItemDefinition {
                max_stack: 64,
                texture_key: key(texture),
            },
        )?;
    }
    registry.register_recipe(Recipe {
        key: key("recipe_planks_from_log"),
        ingredients: vec![RecipeIngredient {
            item: key("log"),
            count: 1,
        }],
        output_item: key("planks"),
        output_count: 4,
    })?;
    registry.register_recipe(Recipe {
        key: key("recipe_sticks_from_planks"),
        ingredients: vec![RecipeIngredient {
            item: key("planks"),
            count: 2,
        }],
        output_item: key("stick"),
        output_count: 4,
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

/// Complete immutable-at-runtime catalogue compiled into the base game.
pub struct BaseGameContent {
    pub blocks: BlockRegistry,
    pub materials: MaterialRegistry,
    pub items: ItemRegistry,
}

impl BaseGameContent {
    /// Constructs the complete built-in catalogue. All definitions are static
    /// Rust source, so registration failures indicate a programmer error.
    pub fn new() -> Self {
        let mut materials = MaterialRegistry::new();
        register_base_materials(&mut materials)
            .expect("compiled-in base-game materials must be valid");

        let mut items = ItemRegistry::new();
        register_base_game_items(&mut items)
            .expect("compiled-in base-game items and recipes must be valid");
        for (_, item) in items.items() {
            assert!(
                materials.atlas_region(&item.texture_key).is_some(),
                "every compiled-in item texture must exist in the base atlas"
            );
        }

        Self {
            blocks: BlockRegistry::new(),
            materials,
            items,
        }
    }
}

impl Default for BaseGameContent {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod catalogue_tests {
    use super::*;

    #[test]
    fn complete_base_catalogue_has_resolved_textures_and_stable_content() {
        let content = BaseGameContent::new();
        assert_eq!(content.blocks.len(), 10);
        assert_eq!(content.materials.texture_count(), 11);
        assert_eq!(content.materials.material_count(), 9);
        assert_eq!(content.items.item_count(), 11);
        assert_eq!(content.items.recipe_count(), 2);
        for (_, item) in content.items.items() {
            assert!(content.materials.atlas_region(&item.texture_key).is_some());
        }
    }
}
