//! Built-in Rustoria items and crafting recipes.
//!
//! This catalogue is compiled into the game and is deterministic across
//! platforms and launch sessions. It is never loaded from external packages.

#![forbid(unsafe_code)]

use crate::adventure::{
    base_game_adventure_registry, AdventureRegistry, AdventureTier, StructureEnvironment,
};
use crate::dimensions::{register_base_game_dimensions, DimensionRegistry};
use crate::entities::{register_base_game_entities, EntityRegistry};
use crate::item_browser::ItemBrowser;
use crate::items::{
    EntityDropDefinition, ItemDefinition, ItemRegistry, ItemRegistryError, Recipe,
    RecipeIngredient, ToolDefinition, ToolKind,
};
use crate::materials::{register_base_materials, AtlasRegion, BlockFace, MaterialRegistry};
use crate::villages::{base_game_village_registry, VillageRegistry};
use crate::BlockRegistry;
use crate::ContentKey;
use rustoria_world::{Block, LightBlockProperties};

/// Resolves built-in throwable/ammunition items to their authoritative projectile archetype.
pub fn base_game_projectile_for_item(item: &ContentKey) -> Option<ContentKey> {
    match item.as_str() {
        "rustoria:arrow" => Some(key("arrow")),
        "rustoria:snowball" => Some(key("snowball")),
        "rustoria:egg" => Some(key("egg")),
        _ => None,
    }
}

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
        ("copper_ore", "block_copper_ore"),
        ("raw_copper", "block_copper_ore"),
        ("gold_ore", "block_gold_ore"),
        ("raw_gold", "block_gold_ore"),
        ("spruce_log", "block_spruce_log_side"),
        ("spruce_leaves", "block_spruce_leaves"),
        ("acacia_log", "block_acacia_log_side"),
        ("acacia_leaves", "block_acacia_leaves"),
        ("planks", "block_wood_side"),
        ("stick", "block_wood_side"),
        ("raw_coal", "block_coal_ore"),
        ("raw_iron", "block_iron_ore"),
        ("copper_ingot", "item_copper_ingot"),
        ("iron_ingot", "item_iron_ingot"),
        ("gold_ingot", "item_gold_ingot"),
        ("steel_ingot", "item_steel_ingot"),
        ("industrial_alloy_ingot", "item_industrial_alloy_ingot"),
        ("steel_plate", "item_steel_plate"),
        ("copper_wire", "item_copper_wire"),
        ("copper_coil", "item_copper_coil"),
        ("capacitor", "item_capacitor"),
        ("electric_motor", "item_electric_motor"),
        ("engineer_hammer", "item_engineer_hammer"),
        ("coke", "item_coke"),
        ("crushed_iron_ore", "item_crushed_iron_ore"),
        ("crushed_copper_ore", "item_crushed_copper_ore"),
        ("crushed_gold_ore", "item_crushed_gold_ore"),
        ("treated_wood", "block_treated_wood"),
        ("steel_block", "block_steel_block"),
        ("machine_casing", "block_machine_casing"),
        ("ore_crusher", "block_ore_crusher"),
        ("metal_press", "block_metal_press"),
        ("alloy_smelter", "block_alloy_smelter"),
        ("coke_kiln", "block_coke_kiln"),
        ("steel_furnace", "block_steel_furnace"),
        ("water_pump", "block_water_pump"),
        ("wind_rotor", "block_wind_rotor"),
        ("water_wheel", "block_water_wheel"),
        ("capacitor_bank", "block_capacitor_bank"),
        ("conveyor_belt", "block_conveyor_belt"),
        ("power_pole", "block_power_pole"),
        ("fluid_pipe", "block_fluid_pipe"),
        ("steel_scaffold", "block_steel_scaffold"),
        ("wooden_pickaxe", "item_wooden_pickaxe"),
        ("stone_pickaxe", "item_stone_pickaxe"),
        ("iron_pickaxe", "item_iron_pickaxe"),
        ("apple", "item_apple"),
        ("bread", "item_bread"),
        ("arrow", "item_arrow"),
        ("snowball", "item_snowball"),
        ("egg", "item_egg"),
        ("raw_beef", "item_raw_beef"),
        ("leather", "item_leather"),
        ("wool", "item_wool"),
        ("mutton", "item_mutton"),
        ("rotten_flesh", "item_rotten_flesh"),
    ];
    for (name, texture) in items {
        registry.register_item(
            key(name),
            ItemDefinition {
                max_stack: if name.ends_with("_pickaxe") || name == "engineer_hammer" {
                    1
                } else {
                    64
                },
                texture_key: key(texture),
                block_key: if matches!(
                    name,
                    "planks"
                        | "stick"
                        | "raw_coal"
                        | "raw_iron"
                        | "raw_copper"
                        | "raw_gold"
                        | "copper_ingot"
                        | "iron_ingot"
                        | "gold_ingot"
                        | "steel_ingot"
                        | "industrial_alloy_ingot"
                        | "steel_plate"
                        | "copper_wire"
                        | "copper_coil"
                        | "capacitor"
                        | "electric_motor"
                        | "engineer_hammer"
                        | "coke"
                        | "crushed_iron_ore"
                        | "crushed_copper_ore"
                        | "crushed_gold_ore"
                        | "apple"
                        | "bread"
                        | "arrow"
                        | "snowball"
                        | "egg"
                        | "raw_beef"
                        | "leather"
                        | "wool"
                        | "mutton"
                        | "rotten_flesh"
                ) || name.ends_with("_pickaxe")
                {
                    None
                } else {
                    Some(key(name))
                },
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
        key: key("recipe_spruce_planks_from_log"),
        ingredients: vec![RecipeIngredient {
            item: key("spruce_log"),
            count: 1,
        }],
        output_item: key("planks"),
        output_count: 4,
    })?;
    registry.register_recipe(Recipe {
        key: key("recipe_acacia_planks_from_log"),
        ingredients: vec![RecipeIngredient {
            item: key("acacia_log"),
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
    registry.register_tool(
        key("wooden_pickaxe"),
        ToolDefinition {
            kind: ToolKind::Pickaxe,
            max_durability: 59,
            mining_speed: 2.0,
            harvest_level: 0,
        },
    )?;
    registry.register_tool(
        key("stone_pickaxe"),
        ToolDefinition {
            kind: ToolKind::Pickaxe,
            max_durability: 131,
            mining_speed: 4.0,
            harvest_level: 1,
        },
    )?;
    registry.register_tool(
        key("iron_pickaxe"),
        ToolDefinition {
            kind: ToolKind::Pickaxe,
            max_durability: 250,
            mining_speed: 6.0,
            harvest_level: 2,
        },
    )?;
    registry.register_recipe(Recipe {
        key: key("recipe_wooden_pickaxe"),
        ingredients: vec![
            RecipeIngredient {
                item: key("planks"),
                count: 3,
            },
            RecipeIngredient {
                item: key("stick"),
                count: 2,
            },
        ],
        output_item: key("wooden_pickaxe"),
        output_count: 1,
    })?;
    registry.register_recipe(Recipe {
        key: key("recipe_stone_pickaxe"),
        ingredients: vec![
            RecipeIngredient {
                item: key("stone"),
                count: 3,
            },
            RecipeIngredient {
                item: key("stick"),
                count: 2,
            },
        ],
        output_item: key("stone_pickaxe"),
        output_count: 1,
    })?;
    registry.register_recipe(Recipe {
        key: key("recipe_iron_pickaxe"),
        ingredients: vec![
            RecipeIngredient {
                item: key("raw_iron"),
                count: 3,
            },
            RecipeIngredient {
                item: key("stick"),
                count: 2,
            },
        ],
        output_item: key("iron_pickaxe"),
        output_count: 1,
    })?;
    register_industrial_crafting_recipes(registry)?;

    registry.register_block_drop(key("coal_ore"), key("raw_coal"))?;
    registry.register_block_drop(key("iron_ore"), key("raw_iron"))?;
    registry.register_block_drop(key("copper_ore"), key("raw_copper"))?;
    registry.register_block_drop(key("gold_ore"), key("raw_gold"))?;
    registry.register_block_drop(key("spruce_log"), key("spruce_log"))?;
    registry.register_block_drop(key("acacia_log"), key("acacia_log"))?;
    registry.register_block_drop(key("spruce_leaves"), key("spruce_leaves"))?;
    registry.register_block_drop(key("acacia_leaves"), key("acacia_leaves"))?;

    registry.register_entity_drop(
        key("cow"),
        EntityDropDefinition {
            item: key("raw_beef"),
            min_count: 1,
            max_count: 2,
            chance_permille: 1_000,
        },
    )?;
    registry.register_entity_drop(
        key("cow"),
        EntityDropDefinition {
            item: key("leather"),
            min_count: 1,
            max_count: 1,
            chance_permille: 500,
        },
    )?;
    registry.register_entity_drop(
        key("sheep"),
        EntityDropDefinition {
            item: key("wool"),
            min_count: 1,
            max_count: 1,
            chance_permille: 1_000,
        },
    )?;
    registry.register_entity_drop(
        key("sheep"),
        EntityDropDefinition {
            item: key("mutton"),
            min_count: 1,
            max_count: 2,
            chance_permille: 1_000,
        },
    )?;
    registry.register_entity_drop(
        key("zombie"),
        EntityDropDefinition {
            item: key("rotten_flesh"),
            min_count: 1,
            max_count: 2,
            chance_permille: 750,
        },
    )?;
    Ok(())
}

fn register_industrial_blocks(registry: &mut BlockRegistry) -> Result<(), crate::RegistryError> {
    let definitions = [
        ("treated_wood", Block::TREATED_WOOD),
        ("steel_block", Block::STEEL_BLOCK),
        ("machine_casing", Block::MACHINE_CASING),
        ("ore_crusher", Block::ORE_CRUSHER),
        ("metal_press", Block::METAL_PRESS),
        ("alloy_smelter", Block::ALLOY_SMELTER),
        ("coke_kiln", Block::COKE_KILN),
        ("steel_furnace", Block::STEEL_FURNACE),
        ("water_pump", Block::WATER_PUMP),
        ("wind_rotor", Block::WIND_ROTOR),
        ("water_wheel", Block::WATER_WHEEL),
        ("capacitor_bank", Block::CAPACITOR_BANK),
        ("conveyor_belt", Block::CONVEYOR_BELT),
        ("power_pole", Block::POWER_POLE),
        ("fluid_pipe", Block::FLUID_PIPE),
        ("steel_scaffold", Block::STEEL_SCAFFOLD),
    ];
    for (name, runtime_id) in definitions {
        registry.register_builtin_block(key(name), runtime_id, true, true, 0)?;
    }
    Ok(())
}

fn register_industrial_crafting_recipes(
    registry: &mut ItemRegistry,
) -> Result<(), ItemRegistryError> {
    let recipes: [(&str, &[(&str, u16)], &str, u16); 18] = [
        (
            "recipe_copper_wire",
            &[
                ("raw_copper", 1),
            ],
            "copper_wire",
            4,
        ),
        (
            "recipe_copper_coil",
            &[
                ("copper_wire", 4),
                ("raw_iron", 1),
            ],
            "copper_coil",
            1,
        ),
        (
            "recipe_treated_wood",
            &[
                ("planks", 4),
                ("coke", 1),
            ],
            "treated_wood",
            4,
        ),
        (
            "recipe_machine_casing",
            &[
                ("raw_iron", 4),
                ("treated_wood", 2),
            ],
            "machine_casing",
            1,
        ),
        (
            "recipe_capacitor",
            &[
                ("copper_coil", 1),
                ("raw_iron", 1),
            ],
            "capacitor",
            1,
        ),
        (
            "recipe_electric_motor",
            &[
                ("copper_coil", 2),
                ("raw_iron", 1),
            ],
            "electric_motor",
            1,
        ),
        (
            "recipe_engineer_hammer",
            &[
                ("iron_ingot", 2),
                ("treated_wood", 2),
            ],
            "engineer_hammer",
            1,
        ),
        (
            "recipe_ore_crusher",
            &[
                ("machine_casing", 4),
                ("copper_coil", 1),
            ],
            "ore_crusher",
            1,
        ),
        (
            "recipe_metal_press",
            &[
                ("machine_casing", 4),
                ("electric_motor", 1),
                ("copper_coil", 1),
            ],
            "metal_press",
            1,
        ),
        (
            "recipe_alloy_smelter",
            &[
                ("machine_casing", 4),
                ("copper_coil", 2),
                ("stone", 2),
            ],
            "alloy_smelter",
            1,
        ),
        (
            "recipe_coke_kiln",
            &[
                ("stone", 8),
                ("raw_iron", 1),
            ],
            "coke_kiln",
            1,
        ),
        (
            "recipe_steel_furnace",
            &[
                ("machine_casing", 4),
                ("copper_coil", 1),
                ("coke", 2),
            ],
            "steel_furnace",
            1,
        ),
        (
            "recipe_water_pump",
            &[
                ("machine_casing", 2),
                ("copper_coil", 1),
                ("raw_iron", 1),
            ],
            "water_pump",
            1,
        ),
        (
            "recipe_wind_rotor",
            &[
                ("treated_wood", 4),
                ("raw_iron", 2),
                ("copper_coil", 1),
            ],
            "wind_rotor",
            1,
        ),
        (
            "recipe_water_wheel",
            &[
                ("treated_wood", 4),
                ("raw_iron", 2),
            ],
            "water_wheel",
            1,
        ),
        (
            "recipe_capacitor_bank",
            &[
                ("capacitor", 4),
                ("machine_casing", 1),
            ],
            "capacitor_bank",
            1,
        ),
        (
            "recipe_conveyor_belt",
            &[
                ("treated_wood", 3),
                ("raw_iron", 2),
                ("copper_wire", 1),
            ],
            "conveyor_belt",
            1,
        ),
        (
            "recipe_steel_block",
            &[
                ("steel_ingot", 9),
            ],
            "steel_block",
            1,
        ),
    ];
    for (recipe_name, ingredients, output, output_count) in recipes {
        registry.register_recipe(Recipe {
            key: key(recipe_name),
            ingredients: ingredients
                .iter()
                .map(|(item, count)| RecipeIngredient {
                    item: key(item),
                    count: *count,
                })
                .collect(),
            output_item: key(output),
            output_count,
        })?;
    }
    registry.register_recipe(Recipe {
        key: key("recipe_power_pole"),
        ingredients: vec![
            RecipeIngredient {
                item: key("raw_iron"),
                count: 2,
            },
            RecipeIngredient {
                item: key("treated_wood"),
                count: 2,
            },
        ],
        output_item: key("power_pole"),
        output_count: 2,
    })?;
    registry.register_recipe(Recipe {
        key: key("recipe_fluid_pipe"),
        ingredients: vec![RecipeIngredient {
            item: key("raw_iron"),
            count: 1,
        }],
        output_item: key("fluid_pipe"),
        output_count: 4,
    })?;
    registry.register_recipe(Recipe {
        key: key("recipe_steel_scaffold"),
        ingredients: vec![RecipeIngredient {
            item: key("steel_plate"),
            count: 4,
        }],
        output_item: key("steel_scaffold"),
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
    use crate::items::CraftingStack;

    #[test]
    fn ore_blocks_resolve_to_raw_resources_instead_of_placeable_ore_blocks() {
        let mut registry = ItemRegistry::new();
        register_base_game_items(&mut registry).unwrap();
        assert_eq!(
            registry
                .drop_for_block(&key("coal_ore"))
                .map(ContentKey::as_str),
            Some("rustoria:raw_coal")
        );
        assert_eq!(
            registry
                .drop_for_block(&key("iron_ore"))
                .map(ContentKey::as_str),
            Some("rustoria:raw_iron")
        );
        assert_eq!(
            registry
                .drop_for_block(&key("copper_ore"))
                .map(ContentKey::as_str),
            Some("rustoria:raw_copper")
        );
        assert_eq!(
            registry
                .drop_for_block(&key("gold_ore"))
                .map(ContentKey::as_str),
            Some("rustoria:raw_gold")
        );
        assert!(registry.can_harvest_block(&key("copper_ore"), Some(&key("stone_pickaxe"))));
        assert!(!registry.can_harvest_block(&key("gold_ore"), Some(&key("stone_pickaxe"))));
        assert!(registry.can_harvest_block(&key("gold_ore"), Some(&key("iron_pickaxe"))));
        assert!(registry.item(&key("raw_coal")).unwrap().block_key.is_none());
        assert!(registry.item(&key("raw_iron")).unwrap().block_key.is_none());
        assert_eq!(
            registry
                .drop_for_block(&key("stone"))
                .map(ContentKey::as_str),
            Some("rustoria:stone")
        );
    }

    #[test]
    fn throwable_items_resolve_to_matching_registered_projectile_archetypes() {
        let content = BaseGameContent::new();
        for (item, projectile) in [
            ("rustoria:arrow", "rustoria:arrow"),
            ("rustoria:snowball", "rustoria:snowball"),
            ("rustoria:egg", "rustoria:egg"),
        ] {
            let item_key = ContentKey::new(item).unwrap();
            let projectile_key = base_game_projectile_for_item(&item_key).unwrap();
            assert_eq!(projectile_key.as_str(), projectile);
            assert!(content.items.item(&item_key).is_some());
            assert!(content.entities.projectile(&projectile_key).is_some());
        }
        assert!(
            base_game_projectile_for_item(&ContentKey::new("rustoria:stick").unwrap()).is_none()
        );
    }

    #[test]
    fn base_game_creature_drop_tables_are_registered_and_bounded() {
        let mut registry = ItemRegistry::new();
        register_base_game_items(&mut registry).unwrap();
        assert_eq!(registry.drops_for_entity(&key("cow")).len(), 2);
        assert_eq!(registry.drops_for_entity(&key("sheep")).len(), 2);
        assert_eq!(registry.drops_for_entity(&key("zombie")).len(), 1);
        assert_eq!(
            registry.drops_for_entity(&key("cow"))[0].item.as_str(),
            "rustoria:leather"
        );
        assert!(registry
            .drops_for_entity(&key("cow"))
            .iter()
            .all(|drop| drop.min_count > 0
                && drop.max_count >= drop.min_count
                && drop.chance_permille <= 1_000));
    }

    #[test]
    fn pickaxe_recipes_resolve_to_non_stackable_tools_with_tiered_stats() {
        let mut registry = ItemRegistry::new();
        register_base_game_items(&mut registry).unwrap();
        for (material, expected) in [
            ("planks", "wooden_pickaxe"),
            ("stone", "stone_pickaxe"),
            ("raw_iron", "iron_pickaxe"),
        ] {
            let mut grid: [Option<CraftingStack>; 9] = std::array::from_fn(|_| None);
            grid[0] = Some(CraftingStack {
                item: key(material),
                count: 3,
            });
            grid[1] = Some(CraftingStack {
                item: key("stick"),
                count: 2,
            });
            let recipe = registry.match_shapeless(&grid).unwrap();
            assert_eq!(recipe.output_item.as_str(), format!("rustoria:{expected}"));
            assert_eq!(recipe.output_count, 1);
            assert_eq!(registry.item(&recipe.output_item).unwrap().max_stack, 1);
            assert_eq!(
                registry.tool(&recipe.output_item).unwrap().kind,
                ToolKind::Pickaxe
            );
        }
    }

    #[test]
    fn base_game_items_and_recipes_are_registered_deterministically() {
        let mut registry = ItemRegistry::new();
        register_base_game_items(&mut registry).unwrap();
        assert_eq!(registry.item_count(), 34);
        assert_eq!(registry.recipe_count(), 7);
        assert!(registry.recipe(&key("recipe_planks_from_log")).is_some());
        assert!(registry.recipe(&key("recipe_sticks_from_planks")).is_some());
        assert!(registry.recipe(&key("recipe_wooden_pickaxe")).is_some());
        assert!(registry.recipe(&key("recipe_stone_pickaxe")).is_some());
        assert!(registry.recipe(&key("recipe_iron_pickaxe")).is_some());
        assert_eq!(
            registry
                .tool(&key("wooden_pickaxe"))
                .unwrap()
                .max_durability,
            59
        );
        assert_eq!(
            registry.tool(&key("stone_pickaxe")).unwrap().max_durability,
            131
        );
        assert_eq!(
            registry.tool(&key("iron_pickaxe")).unwrap().max_durability,
            250
        );
    }
}

/// Renderer-facing block material resolved from the stable built-in registry.
/// The atlas tile index is row-major in the canonical 16x16 tile grid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BlockFaceAtlasMaterial {
    pub texture_tile_index: u8,
    pub cutout: bool,
    pub emissive: bool,
}

/// Complete catalogue compiled into the base game.
pub struct BaseGameContent {
    pub blocks: BlockRegistry,
    pub materials: MaterialRegistry,
    pub items: ItemRegistry,
    pub entities: EntityRegistry,
    pub dimensions: DimensionRegistry,
    pub villages: VillageRegistry,
    pub adventure: AdventureRegistry,
    pub item_browser: ItemBrowser,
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

        let mut entities = EntityRegistry::new();
        register_base_game_entities(&mut entities)
            .expect("compiled-in base-game entity definitions must be valid");
        let mut dimensions = DimensionRegistry::new();
        register_base_game_dimensions(&mut dimensions)
            .expect("compiled-in base-game dimensions must be valid");
        let villages = base_game_village_registry();
        let adventure = base_game_adventure_registry();
        for boss in adventure.bosses() {
            assert!(
                entities.entity(&boss.entity_key).is_some(),
                "every built-in boss encounter must reference a registered entity"
            );
            let arena = adventure
                .structure(&boss.arena_structure)
                .expect("every built-in boss arena must be registered");
            assert_eq!(
                arena.boss_encounter.as_ref(),
                Some(&boss.key),
                "boss encounter and arena structure references must agree"
            );
        }
        for encounter in adventure.monster_encounters() {
            assert!(
                entities.entity(&encounter.entity_key).is_some(),
                "every built-in monster encounter must reference a registered entity"
            );
        }
        for structure in adventure.structures() {
            if let Some(boss_key) = structure.boss_encounter.as_ref() {
                assert!(
                    adventure.boss(boss_key).is_some(),
                    "every structure boss reference must resolve to a registered encounter"
                );
            }
        }
        let item_browser = ItemBrowser::build(&items);

        let mut blocks = BlockRegistry::new();
        register_industrial_blocks(&mut blocks)
            .expect("compiled-in industrial blocks must use unique stable IDs");
        for (_, item) in items.items() {
            if let Some(block_key) = item.block_key.as_ref() {
                assert!(
                    blocks.get(block_key).is_some(),
                    "every placeable base-game item must reference a registered block"
                );
            }
        }
        Self {
            blocks,
            materials,
            items,
            entities,
            dimensions,
            villages,
            adventure,
            item_browser,
        }
    }

    /// Resolves a frozen HUD presentation index to its registered item atlas tile.
    ///
    /// Presentation indices are a renderer-facing compatibility seam only;
    /// persistent inventory continues to store stable content keys.
    pub fn item_atlas_region(&self, presentation_index: u16) -> Option<AtlasRegion> {
        let (_, item) = self.items.item_at_presentation_index(presentation_index)?;
        self.materials.atlas_region(&item.texture_key)
    }

    /// Resolves one built-in block face to its canonical atlas tile and render class.
    /// This is metadata only: chunk meshing and GLES submission consume it in a
    /// later renderer integration step. Unknown blocks fail closed.
    /// Resolves the authoritative opacity and emission of a built-in block.
    /// Air is fully transparent, water and leaves attenuate, and opaque blocks
    /// stop incoming light. Unknown runtime IDs fail closed.
    pub fn block_light_properties(&self, block: Block) -> Option<LightBlockProperties> {
        let key = self.blocks.key_for(block)?;
        let definition = self.blocks.get(key)?;
        let opacity = if block == Block::AIR {
            0
        } else if block == Block::WATER {
            2
        } else if definition.opaque {
            15
        } else {
            1
        };
        Some(LightBlockProperties::new(opacity, definition.luminance))
    }

    pub fn block_face_atlas_material(
        &self,
        block: Block,
        face: BlockFace,
    ) -> Option<BlockFaceAtlasMaterial> {
        let block_key = self.blocks.key_for(block)?;
        let material = self.materials.material(block_key)?;
        let region = self.materials.atlas_region(material.texture_for(face))?;
        if region.width != crate::materials::TEXTURE_TILE_SIZE
            || region.height != crate::materials::TEXTURE_TILE_SIZE
            || region.x % crate::materials::TEXTURE_TILE_SIZE != 0
            || region.y % crate::materials::TEXTURE_TILE_SIZE != 0
            || region.x + region.width > crate::materials::ATLAS_PIXEL_WIDTH
            || region.y + region.height > crate::materials::ATLAS_PIXEL_HEIGHT
        {
            return None;
        }
        let column = region.x / crate::materials::TEXTURE_TILE_SIZE;
        let row = region.y / crate::materials::TEXTURE_TILE_SIZE;
        let tile = row
            .checked_mul(crate::materials::ATLAS_COLUMNS)?
            .checked_add(column)?;
        Some(BlockFaceAtlasMaterial {
            texture_tile_index: u8::try_from(tile).ok()?,
            cutout: material.transparent,
            emissive: material.emissive,
        })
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
    fn base_game_block_optics_match_registered_transparency_and_emission() {
        let content = BaseGameContent::new();
        assert_eq!(
            content.block_light_properties(Block::AIR),
            Some(LightBlockProperties::new(0, 0))
        );
        assert_eq!(
            content.block_light_properties(Block::WATER),
            Some(LightBlockProperties::new(2, 0))
        );
        assert_eq!(
            content.block_light_properties(Block::OAK_LEAVES),
            Some(LightBlockProperties::new(1, 0))
        );
        assert_eq!(
            content.block_light_properties(Block::STONE),
            Some(LightBlockProperties::OPAQUE)
        );
        assert_eq!(content.block_light_properties(Block(60_000)), None);
    }

    #[test]
    fn presentation_indices_resolve_to_their_registered_atlas_tiles() {
        let content = BaseGameContent::new();
        for (offset, stable_key) in crate::items::BASE_PRESENTATION_ITEM_KEYS.iter().enumerate() {
            let index = u16::try_from(offset + 1).unwrap();
            let (_, item) = content.items.item_at_presentation_index(index).unwrap();
            assert_eq!(
                item.texture_key.as_str(),
                stable_key_texture_key(stable_key)
            );
            let region = content.item_atlas_region(index).unwrap();
            assert_eq!(region.width, 16);
            assert_eq!(region.height, 16);
            assert!(region.x + region.width <= crate::materials::ATLAS_PIXEL_WIDTH);
            assert!(region.y + region.height <= crate::materials::ATLAS_PIXEL_HEIGHT);
        }
        assert_eq!(content.item_atlas_region(0), None);
        assert!(content.item_atlas_region(27).is_some());
        assert_eq!(content.item_atlas_region(35), None);
    }

    fn stable_key_texture_key(item_key: &str) -> &'static str {
        match item_key {
            "rustoria:bedrock" => "rustoria:block_bedrock",
            "rustoria:coal_ore" | "rustoria:raw_coal" => "rustoria:block_coal_ore",
            "rustoria:dirt" => "rustoria:block_dirt",
            "rustoria:grass" => "rustoria:block_grass_top",
            "rustoria:iron_ore" | "rustoria:raw_iron" => "rustoria:block_iron_ore",
            "rustoria:leaves" => "rustoria:block_leaves",
            "rustoria:log" => "rustoria:block_wood_side",
            "rustoria:planks" | "rustoria:stick" => "rustoria:block_wood_side",
            "rustoria:sand" => "rustoria:block_sand",
            "rustoria:stone" => "rustoria:block_stone",
            "rustoria:iron_pickaxe" => "rustoria:item_iron_pickaxe",
            "rustoria:stone_pickaxe" => "rustoria:item_stone_pickaxe",
            "rustoria:wooden_pickaxe" => "rustoria:item_wooden_pickaxe",
            "rustoria:apple" => "rustoria:item_apple",
            "rustoria:bread" => "rustoria:item_bread",
            _ => panic!("unexpected frozen presentation key: {item_key}"),
        }
    }

    #[test]
    fn block_face_atlas_resolution_uses_registered_directional_materials() {
        let content = BaseGameContent::new();
        let tile = |texture: &str| {
            let key = ContentKey::new(texture).unwrap();
            let region = content.materials.atlas_region(&key).unwrap();
            (region.y / crate::materials::TEXTURE_TILE_SIZE) * crate::materials::ATLAS_COLUMNS
                + (region.x / crate::materials::TEXTURE_TILE_SIZE)
        };

        assert_eq!(
            content
                .block_face_atlas_material(Block::GRASS, BlockFace::Top)
                .unwrap()
                .texture_tile_index,
            tile("rustoria:block_grass_top") as u8
        );
        assert_eq!(
            content
                .block_face_atlas_material(Block::GRASS, BlockFace::Bottom)
                .unwrap()
                .texture_tile_index,
            tile("rustoria:block_dirt") as u8
        );
        assert_eq!(
            content
                .block_face_atlas_material(Block::GRASS, BlockFace::North)
                .unwrap()
                .texture_tile_index,
            tile("rustoria:block_grass_side") as u8
        );
        assert_eq!(
            content
                .block_face_atlas_material(Block::OAK_LOG, BlockFace::Top)
                .unwrap()
                .texture_tile_index,
            tile("rustoria:block_wood_top") as u8
        );
        assert_eq!(
            content
                .block_face_atlas_material(Block::OAK_LOG, BlockFace::East)
                .unwrap()
                .texture_tile_index,
            tile("rustoria:block_wood_side") as u8
        );
        assert_eq!(
            content
                .block_face_atlas_material(Block::SPRUCE_LOG, BlockFace::Top)
                .unwrap()
                .texture_tile_index,
            tile("rustoria:block_spruce_log_top") as u8
        );
        assert_eq!(
            content
                .block_face_atlas_material(Block::SPRUCE_LOG, BlockFace::North)
                .unwrap()
                .texture_tile_index,
            tile("rustoria:block_spruce_log_side") as u8
        );
        assert_eq!(
            content
                .block_face_atlas_material(Block::ACACIA_LOG, BlockFace::Top)
                .unwrap()
                .texture_tile_index,
            tile("rustoria:block_acacia_log_top") as u8
        );
        assert_eq!(
            content
                .block_face_atlas_material(Block::ACACIA_LOG, BlockFace::West)
                .unwrap()
                .texture_tile_index,
            tile("rustoria:block_acacia_log_side") as u8
        );
    }

    #[test]
    fn block_face_atlas_resolution_preserves_cutout_and_rejects_unknown_blocks() {
        let content = BaseGameContent::new();
        let leaves = content
            .block_face_atlas_material(Block::OAK_LEAVES, BlockFace::Top)
            .unwrap();
        assert!(leaves.cutout);
        assert!(!leaves.emissive);
        for block in [Block::SPRUCE_LEAVES, Block::ACACIA_LEAVES] {
            let material = content
                .block_face_atlas_material(block, BlockFace::Top)
                .unwrap();
            assert!(material.cutout);
            assert!(!material.emissive);
        }
        assert_eq!(
            content.block_face_atlas_material(Block::AIR, BlockFace::Top),
            None
        );
        assert_eq!(
            content.block_face_atlas_material(Block(777), BlockFace::Top),
            None
        );
    }

    #[test]
    fn complete_base_catalogue_has_resolved_textures_and_stable_content() {
        let content = BaseGameContent::new();
        assert_eq!(content.villages.village_count(), 5);
        assert_eq!(content.villages.profession_count(), 13);
        assert_eq!(content.villages.appearances().len(), 21);
        assert_eq!(content.adventure.structure_count(), 12);
        assert_eq!(content.adventure.boss_count(), 4);
        assert_eq!(content.adventure.monster_encounter_count(), 8);
        assert_eq!(content.item_browser.len(), content.items.item_count());
        assert_eq!(content.blocks.len(), 17);
        assert_eq!(content.materials.texture_count(), 33);
        assert_eq!(content.materials.material_count(), 16);
        assert!(content
            .block_face_atlas_material(Block::WATER, BlockFace::Top)
            .is_some());
        assert_eq!(content.items.item_count(), 34);
        assert_eq!(content.items.recipe_count(), 7);
        for (_, item) in content.items.items() {
            assert!(content.materials.atlas_region(&item.texture_key).is_some());
        }
    }
}

/// Version of the canonical built-in content schema included in fingerprints.
pub const BASE_GAME_CONTENT_VERSION: u16 = 17;

/// Deterministic fingerprint of the complete built-in content catalogue.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ContentFingerprint {
    pub version: u16,
    pub hash: u64,
}

impl BaseGameContent {
    /// Hashes every stable key and gameplay/rendering property in sorted key
    /// order. This can be embedded in future save metadata to detect content
    /// catalogue mismatches without persisting transient runtime IDs.
    pub fn fingerprint(&self) -> ContentFingerprint {
        let mut hash = FingerprintBuilder::default();
        hash.write_bytes(b"rustoria:base-game-content");
        hash.write_u16(BASE_GAME_CONTENT_VERSION);

        for (key, definition) in self.blocks.entries() {
            hash.write_u8(1);
            hash.write_key(key);
            hash.write_u16(definition.runtime_id.0);
            hash.write_u8(u8::from(definition.solid));
            hash.write_u8(u8::from(definition.opaque));
            hash.write_u8(definition.luminance);
        }

        for (key, definition) in self.entities.entities() {
            hash.write_u8(9);
            hash.write_key(key);
            hash.write_u8(match definition.class {
                crate::entities::EntityClass::Passive => 1,
                crate::entities::EntityClass::Neutral => 2,
                crate::entities::EntityClass::Hostile => 3,
                crate::entities::EntityClass::Boss => 4,
                crate::entities::EntityClass::Villager => 5,
                crate::entities::EntityClass::Utility => 6,
            });
            hash.write_u8(match definition.spawn_group {
                crate::entities::SpawnGroup::Animal => 1,
                crate::entities::SpawnGroup::Monster => 2,
                crate::entities::SpawnGroup::Ambient => 3,
                crate::entities::SpawnGroup::Water => 4,
                crate::entities::SpawnGroup::Structure => 5,
                crate::entities::SpawnGroup::None => 6,
            });
            hash.write_u32(definition.width.to_bits());
            hash.write_u32(definition.height.to_bits());
            hash.write_u16(definition.max_health);
            hash.write_u32(definition.movement_speed.to_bits());
            hash.write_u16(definition.attack_damage);
            if let Some(ai) = self.entities.ai_definition(key) {
                hash.write_u8(11);
                hash.write_u32(ai.notice_distance.to_bits());
                hash.write_u32(ai.flee_distance.to_bits());
                hash.write_u32(ai.attack_distance.to_bits());
                hash.write_u32(ai.attack_cooldown_seconds.to_bits());
                hash.write_u32(ai.despawn_distance.to_bits());
                hash.write_u32(ai.natural_spawn_min_distance.to_bits());
                hash.write_u32(ai.natural_spawn_max_distance.to_bits());
                hash.write_u8(ai.natural_spawn_min_light);
                hash.write_u8(ai.natural_spawn_max_light);
                hash.write_u16(ai.natural_spawn_weight_permille);
                hash.write_u8(match ai.ranged_projectile {
                    None => 0,
                    Some(crate::entities::ProjectileKind::Arrow) => 1,
                    Some(crate::entities::ProjectileKind::Snowball) => 2,
                    Some(crate::entities::ProjectileKind::Egg) => 3,
                    Some(crate::entities::ProjectileKind::Fireball) => 4,
                    Some(crate::entities::ProjectileKind::SmallFireball) => 5,
                    Some(crate::entities::ProjectileKind::SplashPotion) => 6,
                    Some(crate::entities::ProjectileKind::ExperienceBottle) => 7,
                    Some(crate::entities::ProjectileKind::EnderPearl) => 8,
                    Some(crate::entities::ProjectileKind::FishingBobber) => 9,
                    Some(crate::entities::ProjectileKind::WitherSkull) => 10,
                });
                hash.write_u32(ai.ranged_attack_min_distance.to_bits());
                hash.write_u32(ai.ranged_attack_max_distance.to_bits());
                hash.write_u32(ai.ranged_projectile_speed.to_bits());
                hash.write_u32(ai.ranged_attack_cooldown_seconds.to_bits());
            }
        }
        for (key, definition) in self.entities.projectiles() {
            hash.write_u8(10);
            hash.write_key(key);
            hash.write_u8(match definition.kind {
                crate::entities::ProjectileKind::Arrow => 1,
                crate::entities::ProjectileKind::Snowball => 2,
                crate::entities::ProjectileKind::Egg => 3,
                crate::entities::ProjectileKind::Fireball => 4,
                crate::entities::ProjectileKind::SmallFireball => 5,
                crate::entities::ProjectileKind::SplashPotion => 6,
                crate::entities::ProjectileKind::ExperienceBottle => 7,
                crate::entities::ProjectileKind::EnderPearl => 8,
                crate::entities::ProjectileKind::FishingBobber => 9,
                crate::entities::ProjectileKind::WitherSkull => 10,
            });
            hash.write_u32(definition.width.to_bits());
            hash.write_u32(definition.height.to_bits());
            hash.write_u16(definition.base_damage);
            hash.write_u16(definition.gravity_milli);
            hash.write_u16(definition.lifetime_ticks);
        }
        for profession in self.villages.professions() {
            hash.write_u8(12);
            hash.write_u8(profession.profession as u8);
            hash.write_key(&profession.job_site);
            hash.write_bytes(profession.workstation_label.as_bytes());
            hash.write_u8(profession.trade_tier_count);
            hash.write_u64(profession.available_interactions.len() as u64);
            for interaction in &profession.available_interactions {
                hash.write_u8(*interaction as u8);
            }
        }
        for village in self.villages.villages() {
            hash.write_u8(13);
            hash.write_u8(village.biome as u8);
            hash.write_key(&village.building_set);
            hash.write_key(&village.road_set);
            hash.write_key(&village.landmark);
            hash.write_u8(village.min_buildings);
            hash.write_u8(village.max_buildings);
            hash.write_u8(village.min_villagers);
            hash.write_u8(village.max_villagers);
            hash.write_u8(u8::from(village.has_farms));
            hash.write_u8(u8::from(village.has_well_or_gathering_point));
        }
        for appearance in self.villages.appearances() {
            hash.write_u8(14);
            hash.write_u8(appearance.style as u8);
            hash.write_u8(appearance.gender as u8);
            hash.write_u8(appearance.age_group as u8);
            hash.write_u8(appearance.face_variant);
            hash.write_u8(appearance.outfit_variant);
            hash.write_u8(appearance.accent_palette);
            hash.write_u8(appearance.accessory_variant);
        }

        for structure in self.adventure.structures() {
            hash.write_u8(15);
            hash.write_key(&structure.key);
            hash.write_u8(match structure.tier {
                AdventureTier::I => 1,
                AdventureTier::II => 2,
                AdventureTier::III => 3,
                AdventureTier::IV => 4,
            });
            hash.write_u8(match structure.environment {
                StructureEnvironment::Surface => 1,
                StructureEnvironment::Forest => 2,
                StructureEnvironment::Desert => 3,
                StructureEnvironment::Mountain => 4,
                StructureEnvironment::Underground => 5,
                StructureEnvironment::Nether => 6,
                StructureEnvironment::End => 7,
            });
            hash.write_u16(structure.min_footprint[0]);
            hash.write_u16(structure.min_footprint[1]);
            hash.write_u16(structure.max_footprint[0]);
            hash.write_u16(structure.max_footprint[1]);
            hash.write_u16(structure.placement_weight_permille);
            hash.write_u8(u8::from(structure.has_loot));
            if let Some(boss_key) = structure.boss_encounter.as_ref() {
                hash.write_u8(1);
                hash.write_key(boss_key);
            } else {
                hash.write_u8(0);
            }
        }
        for boss in self.adventure.bosses() {
            hash.write_u8(16);
            hash.write_key(&boss.key);
            hash.write_key(&boss.entity_key);
            hash.write_key(&boss.arena_structure);
            hash.write_u8(match boss.tier {
                AdventureTier::I => 1,
                AdventureTier::II => 2,
                AdventureTier::III => 3,
                AdventureTier::IV => 4,
            });
            hash.write_u8(boss.phase_count);
            hash.write_u16(boss.health_multiplier_permille);
            hash.write_u16(boss.damage_multiplier_permille);
            hash.write_u8(match boss.reward_tier {
                AdventureTier::I => 1,
                AdventureTier::II => 2,
                AdventureTier::III => 3,
                AdventureTier::IV => 4,
            });
            hash.write_u64(boss.ability_keys.len() as u64);
            for ability in &boss.ability_keys {
                hash.write_key(ability);
            }
        }

        for encounter in self.adventure.monster_encounters() {
            hash.write_u8(17);
            hash.write_key(&encounter.key);
            hash.write_key(&encounter.entity_key);
            hash.write_key(&encounter.structure_key);
            hash.write_u8(match encounter.tier {
                AdventureTier::I => 1,
                AdventureTier::II => 2,
                AdventureTier::III => 3,
                AdventureTier::IV => 4,
            });
            hash.write_u8(encounter.min_group_size);
            hash.write_u8(encounter.max_group_size);
            hash.write_u16(encounter.health_multiplier_permille);
            hash.write_u16(encounter.damage_multiplier_permille);
            hash.write_u16(encounter.spawn_weight_permille);
        }

        for (key, definition) in self.dimensions.entries() {
            hash.write_u8(11);
            hash.write_key(key);
            hash.write_u8(match definition.id {
                crate::dimensions::DimensionId::Overworld => 0,
                crate::dimensions::DimensionId::Nether => 1,
                crate::dimensions::DimensionId::End => 2,
            });
            hash.write_u32(definition.coordinate_scale_milli);
            hash.write_u16(definition.ambient_light_milli);
            hash.write_u8(u8::from(definition.has_skylight));
            hash.write_u8(u8::from(definition.beds_work));
            hash.write_u8(u8::from(definition.natural_respawn));
            hash.write_u8(u8::from(definition.ceiling));
        }

        for (key, region) in self.materials.textures() {
            hash.write_u8(2);
            hash.write_key(key);
            hash.write_u16(region.x);
            hash.write_u16(region.y);
            hash.write_u16(region.width);
            hash.write_u16(region.height);
        }
        for (key, material) in self.materials.materials() {
            hash.write_u8(3);
            hash.write_key(key);
            for face in &material.faces {
                hash.write_key(face);
            }
            hash.write_u8(u8::from(material.transparent));
            hash.write_u8(u8::from(material.emissive));
        }

        for (key, item) in self.items.items() {
            hash.write_u8(4);
            hash.write_key(key);
            hash.write_u16(item.max_stack);
            hash.write_key(&item.texture_key);
            match &item.block_key {
                Some(block_key) => {
                    hash.write_u8(1);
                    hash.write_key(block_key);
                }
                None => hash.write_u8(0),
            }
        }
        for (block_key, drop_item) in self.items.block_drops() {
            hash.write_u8(6);
            hash.write_key(block_key);
            hash.write_key(drop_item);
        }
        for (entity_key, drops) in self.items.entity_drops() {
            hash.write_u8(8);
            hash.write_key(entity_key);
            hash.write_u64(drops.len() as u64);
            for drop in drops {
                hash.write_key(&drop.item);
                hash.write_u16(drop.min_count);
                hash.write_u16(drop.max_count);
                hash.write_u16(drop.chance_permille);
            }
        }

        for recipe in self.items.recipes() {
            hash.write_u8(5);
            hash.write_key(&recipe.key);
            let mut ingredients: Vec<_> = recipe
                .ingredients
                .iter()
                .map(|ingredient| (ingredient.item.as_str(), ingredient.count))
                .collect();
            ingredients.sort_unstable();
            hash.write_u64(ingredients.len() as u64);
            for (key, count) in ingredients {
                hash.write_bytes(key.as_bytes());
                hash.write_u16(count);
            }
            hash.write_key(&recipe.output_item);
            hash.write_u16(recipe.output_count);
        }

        for (key, tool) in self.items.tools() {
            hash.write_u8(7);
            hash.write_key(key);
            hash.write_u8(match tool.kind {
                ToolKind::Pickaxe => 1,
                ToolKind::Axe => 2,
                ToolKind::Shovel => 3,
            });
            hash.write_u16(tool.max_durability);
            hash.write_u32(tool.mining_speed.to_bits());
            hash.write_u8(tool.harvest_level);
        }

        ContentFingerprint {
            version: BASE_GAME_CONTENT_VERSION,
            hash: hash.finish(),
        }
    }
}

#[derive(Clone, Copy)]
struct FingerprintBuilder(u64);

impl Default for FingerprintBuilder {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl FingerprintBuilder {
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    fn write_u8(&mut self, value: u8) {
        self.0 ^= value as u64;
        self.0 = self.0.wrapping_mul(Self::PRIME);
    }

    fn write_u32(&mut self, value: u32) {
        for byte in value.to_le_bytes() {
            self.write_u8(byte);
        }
    }

    fn write_u16(&mut self, value: u16) {
        for byte in value.to_le_bytes() {
            self.write_u8(byte);
        }
    }

    fn write_u64(&mut self, value: u64) {
        for byte in value.to_le_bytes() {
            self.write_u8(byte);
        }
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        self.write_u64(bytes.len() as u64);
        for byte in bytes {
            self.write_u8(*byte);
        }
    }

    fn write_key(&mut self, key: &ContentKey) {
        self.write_bytes(key.as_str().as_bytes());
    }

    fn finish(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod fingerprint_tests {
    use super::*;

    #[test]
    fn base_content_fingerprint_is_deterministic_and_versioned() {
        let first = BaseGameContent::new().fingerprint();
        let second = BaseGameContent::new().fingerprint();
        assert_eq!(first, second);
        assert_eq!(first.version, BASE_GAME_CONTENT_VERSION);
        assert_ne!(first.hash, 0);
    }

    #[test]
    fn fingerprint_ignores_registration_order_but_tracks_content_changes() {
        let mut first = BaseGameContent::new();
        first
            .blocks
            .register_builtin_block(key("ruby_ore"), rustoria_world::Block(12), true, true, 0)
            .unwrap();
        first
            .blocks
            .register_builtin_block(
                key("sapphire_ore"),
                rustoria_world::Block(13),
                true,
                true,
                0,
            )
            .unwrap();

        let mut second = BaseGameContent::new();
        second
            .blocks
            .register_builtin_block(
                key("sapphire_ore"),
                rustoria_world::Block(13),
                true,
                true,
                0,
            )
            .unwrap();
        second
            .blocks
            .register_builtin_block(key("ruby_ore"), rustoria_world::Block(12), true, true, 0)
            .unwrap();
        assert_eq!(first.fingerprint(), second.fingerprint());

        second
            .items
            .register_item(
                key("extra_item"),
                ItemDefinition {
                    max_stack: 1,
                    texture_key: key("block_stone"),
                    block_key: None,
                },
            )
            .unwrap();
        assert_ne!(first.fingerprint(), second.fingerprint());
    }

    fn key(name: &str) -> ContentKey {
        ContentKey::new(format!("rustoria:{name}")).unwrap()
    }
}
