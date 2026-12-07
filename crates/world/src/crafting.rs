//! Small, deterministic crafting registry and transactional inventory crafting.
//!
//! Recipes are fixed-size data and crafting never allocates. Ingredient
//! consumption is committed only when the output fully fits in the inventory.

use crate::{ItemId, ItemStack, PlayerInventory};

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[repr(transparent)]
pub struct RecipeId(pub u16);

impl RecipeId {
    pub const OAK_LOG_TO_PLANKS: Self = Self(1);
    pub const PLANKS_TO_STICKS: Self = Self(2);
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RecipeIngredient {
    pub item: ItemId,
    pub count: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecipeDefinition {
    pub id: RecipeId,
    pub key: &'static str,
    pub display_name: &'static str,
    pub ingredients: [RecipeIngredient; 2],
    pub ingredient_count: u8,
    pub output: ItemStack,
}

pub const RECIPE_DEFINITIONS: [RecipeDefinition; 2] = [
    RecipeDefinition {
        id: RecipeId::OAK_LOG_TO_PLANKS,
        key: "oak_log_to_planks",
        display_name: "Oak Planks",
        ingredients: [
            RecipeIngredient {
                item: ItemId::OAK_LOG,
                count: 1,
            },
            RecipeIngredient {
                item: ItemId::AIR,
                count: 0,
            },
        ],
        ingredient_count: 1,
        output: ItemStack {
            item: ItemId::OAK_PLANKS,
            count: 4,
        },
    },
    RecipeDefinition {
        id: RecipeId::PLANKS_TO_STICKS,
        key: "planks_to_sticks",
        display_name: "Sticks",
        ingredients: [
            RecipeIngredient {
                item: ItemId::OAK_PLANKS,
                count: 2,
            },
            RecipeIngredient {
                item: ItemId::AIR,
                count: 0,
            },
        ],
        ingredient_count: 1,
        output: ItemStack {
            item: ItemId::STICK,
            count: 4,
        },
    },
];

pub fn recipe_definition(id: RecipeId) -> Option<&'static RecipeDefinition> {
    RECIPE_DEFINITIONS.iter().find(|recipe| recipe.id == id)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CraftingError {
    UnknownRecipe {
        recipe: RecipeId,
    },
    MissingIngredient {
        item: ItemId,
        required: u8,
        available: u16,
    },
    OutputDoesNotFit {
        output: ItemStack,
    },
}

/// Crafts one recipe atomically. The caller's inventory remains unchanged on
/// missing ingredients or when the complete output cannot be inserted.
pub fn craft_once(
    inventory: &mut PlayerInventory,
    recipe_id: RecipeId,
) -> Result<ItemStack, CraftingError> {
    let recipe =
        recipe_definition(recipe_id).ok_or(CraftingError::UnknownRecipe { recipe: recipe_id })?;
    let mut updated = *inventory;

    for ingredient in recipe
        .ingredients
        .iter()
        .take(usize::from(recipe.ingredient_count))
    {
        let available = updated.count_item(ingredient.item);
        if available < u16::from(ingredient.count) {
            return Err(CraftingError::MissingIngredient {
                item: ingredient.item,
                required: ingredient.count,
                available,
            });
        }
        let consumed = updated.consume_item(ingredient.item, u16::from(ingredient.count));
        debug_assert!(consumed);
    }

    let remainder = updated
        .insert(recipe.output)
        .expect("registered recipe outputs are valid item stacks");
    if !remainder.is_empty() {
        return Err(CraftingError::OutputDoesNotFit {
            output: recipe.output,
        });
    }

    *inventory = updated;
    Ok(recipe.output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PLAYER_INVENTORY_SLOTS;

    #[test]
    fn registry_has_unique_ids_and_valid_outputs() {
        for (index, recipe) in RECIPE_DEFINITIONS.iter().enumerate() {
            assert!(!recipe.key.is_empty());
            assert!(!recipe.display_name.is_empty());
            assert!(recipe.ingredient_count > 0);
            assert!(usize::from(recipe.ingredient_count) <= recipe.ingredients.len());
            assert!(RECIPE_DEFINITIONS[index + 1..]
                .iter()
                .all(|other| other.id != recipe.id));
            assert!(!recipe.output.is_empty());
        }
    }

    #[test]
    fn wood_recipes_consume_inputs_and_insert_expected_outputs() {
        let mut inventory = PlayerInventory::default();
        inventory
            .insert(ItemStack::new(ItemId::OAK_LOG, 2).unwrap())
            .unwrap();

        assert_eq!(
            craft_once(&mut inventory, RecipeId::OAK_LOG_TO_PLANKS),
            Ok(ItemStack::new(ItemId::OAK_PLANKS, 4).unwrap())
        );
        assert_eq!(inventory.count_item(ItemId::OAK_LOG), 1);
        assert_eq!(inventory.count_item(ItemId::OAK_PLANKS), 4);

        assert_eq!(
            craft_once(&mut inventory, RecipeId::PLANKS_TO_STICKS),
            Ok(ItemStack::new(ItemId::STICK, 4).unwrap())
        );
        assert_eq!(inventory.count_item(ItemId::OAK_PLANKS), 2);
        assert_eq!(inventory.count_item(ItemId::STICK), 4);
    }

    #[test]
    fn missing_ingredients_leave_inventory_unchanged() {
        let mut inventory = PlayerInventory::default();
        inventory
            .insert(ItemStack::new(ItemId::OAK_LOG, 1).unwrap())
            .unwrap();
        let before = inventory;

        assert_eq!(
            craft_once(&mut inventory, RecipeId::PLANKS_TO_STICKS),
            Err(CraftingError::MissingIngredient {
                item: ItemId::OAK_PLANKS,
                required: 2,
                available: 0,
            })
        );
        assert_eq!(inventory, before);
    }

    #[test]
    fn output_capacity_failure_rolls_back_all_ingredient_consumption() {
        let mut inventory = PlayerInventory::default();
        for slot in 0..PLAYER_INVENTORY_SLOTS {
            inventory
                .set(slot, ItemStack::new(ItemId::OAK_PLANKS, 64).unwrap())
                .unwrap();
        }
        let before = inventory;

        assert_eq!(
            craft_once(&mut inventory, RecipeId::PLANKS_TO_STICKS),
            Err(CraftingError::OutputDoesNotFit {
                output: ItemStack::new(ItemId::STICK, 4).unwrap(),
            })
        );
        assert_eq!(inventory, before);
    }

    #[test]
    fn unknown_recipe_is_rejected_without_mutation() {
        let mut inventory = PlayerInventory::default();
        let before = inventory;
        assert_eq!(
            craft_once(&mut inventory, RecipeId(999)),
            Err(CraftingError::UnknownRecipe {
                recipe: RecipeId(999)
            })
        );
        assert_eq!(inventory, before);
    }
}
