//! Built-in item and recipe browser data for the in-game JEI-style catalogue.
//!
//! This is a read-only index over the existing base-game ItemRegistry. It does
//! not load external content, alter saves, or introduce a mod/plugin system.

#![forbid(unsafe_code)]

use crate::items::{ItemRegistry, Recipe};
use crate::ContentKey;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum ItemBrowserCategory {
    Blocks,
    Tools,
    Items,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItemBrowserEntry {
    pub key: ContentKey,
    pub texture_key: ContentKey,
    pub category: ItemBrowserCategory,
    pub max_stack: u16,
    /// Recipes that produce this item, in stable key order.
    pub recipe_outputs: Vec<ContentKey>,
    /// Recipes that consume this item, in stable key order.
    pub recipe_ingredients: Vec<ContentKey>,
}

/// Maximum number of catalogue entries returned to a single UI page.
pub const ITEM_BROWSER_MAX_PAGE_SIZE: usize = 128;

/// A bounded result window for touch-friendly catalogue screens.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItemBrowserPage<'a> {
    pub entries: Vec<&'a ItemBrowserEntry>,
    pub total_matches: usize,
    pub offset: usize,
    pub page_size: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ItemBrowser {
    entries: Vec<ItemBrowserEntry>,
    by_key: BTreeMap<ContentKey, usize>,
}

impl ItemBrowser {
    /// Builds a deterministic, immutable browser index from the compiled item
    /// catalogue. Every registered item is included, even when it has no recipe.
    pub fn build(registry: &ItemRegistry) -> Self {
        let mut outputs = BTreeMap::<ContentKey, Vec<ContentKey>>::new();
        let mut ingredients = BTreeMap::<ContentKey, Vec<ContentKey>>::new();

        for recipe in registry.recipes() {
            outputs
                .entry(recipe.output_item.clone())
                .or_default()
                .push(recipe.key.clone());
            for ingredient in &recipe.ingredients {
                ingredients
                    .entry(ingredient.item.clone())
                    .or_default()
                    .push(recipe.key.clone());
            }
        }

        let mut browser = Self::default();
        for (key, definition) in registry.items() {
            let category = if definition.block_key.is_some() {
                ItemBrowserCategory::Blocks
            } else if registry.tool(key).is_some() {
                ItemBrowserCategory::Tools
            } else {
                ItemBrowserCategory::Items
            };
            let index = browser.entries.len();
            browser.by_key.insert(key.clone(), index);
            browser.entries.push(ItemBrowserEntry {
                key: key.clone(),
                texture_key: definition.texture_key.clone(),
                category,
                max_stack: definition.max_stack,
                recipe_outputs: outputs.remove(key).unwrap_or_default(),
                recipe_ingredients: ingredients.remove(key).unwrap_or_default(),
            });
        }
        browser
    }

    pub fn entries(&self) -> &[ItemBrowserEntry] {
        &self.entries
    }

    pub fn entry(&self, key: &ContentKey) -> Option<&ItemBrowserEntry> {
        self.by_key
            .get(key)
            .and_then(|index| self.entries.get(*index))
    }

    /// Searches stable item IDs case-insensitively and optionally filters by tab.
    /// An empty query returns every entry in the requested category.
    pub fn search(
        &self,
        query: &str,
        category: Option<ItemBrowserCategory>,
    ) -> Vec<&ItemBrowserEntry> {
        let query = query.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .filter(|entry| category.map_or(true, |value| entry.category == value))
            .filter(|entry| {
                query.is_empty() || entry.key.as_str().to_ascii_lowercase().contains(&query)
            })
            .collect()
    }

    /// Returns a bounded page without requiring a frontend to clone the full
    /// search result. Offsets beyond the end produce an empty page while retaining
    /// the total match count; zero-sized requests are normalized to one entry.
    pub fn search_page(
        &self,
        query: &str,
        category: Option<ItemBrowserCategory>,
        offset: usize,
        page_size: usize,
    ) -> ItemBrowserPage<'_> {
        let query = query.trim().to_ascii_lowercase();
        let matches = self.entries.iter().filter(|entry| {
            category.map_or(true, |value| entry.category == value)
                && (query.is_empty() || entry.key.as_str().to_ascii_lowercase().contains(&query))
        });
        let total_matches = matches.clone().count();
        let page_size = page_size.clamp(1, ITEM_BROWSER_MAX_PAGE_SIZE);
        let entries = matches.skip(offset).take(page_size).collect();
        ItemBrowserPage {
            entries,
            total_matches,
            offset,
            page_size,
        }
    }

    pub fn recipes_producing<'a>(
        &self,
        item: &ContentKey,
        registry: &'a ItemRegistry,
    ) -> Vec<&'a Recipe> {
        self.entry(item)
            .into_iter()
            .flat_map(|entry| entry.recipe_outputs.iter())
            .filter_map(|key| registry.recipe(key))
            .collect()
    }

    pub fn recipes_using<'a>(
        &self,
        item: &ContentKey,
        registry: &'a ItemRegistry,
    ) -> Vec<&'a Recipe> {
        self.entry(item)
            .into_iter()
            .flat_map(|entry| entry.recipe_ingredients.iter())
            .filter_map(|key| registry.recipe(key))
            .collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::{ItemDefinition, ItemRegistry, Recipe, RecipeIngredient};

    fn key(value: &str) -> ContentKey {
        ContentKey::new(format!("rustoria:{value}")).unwrap()
    }

    fn register_item(registry: &mut ItemRegistry, name: &str, block: bool) {
        let item_key = key(name);
        registry
            .register_item(
                item_key.clone(),
                ItemDefinition {
                    max_stack: 64,
                    texture_key: key("test_texture"),
                    block_key: block.then(|| item_key.clone()),
                },
            )
            .unwrap();
    }

    #[test]
    fn browser_indexes_every_item_and_classifies_placeable_blocks() {
        let mut registry = ItemRegistry::new();
        register_item(&mut registry, "stone", true);
        register_item(&mut registry, "raw_iron", false);
        let browser = ItemBrowser::build(&registry);

        assert_eq!(browser.len(), 2);
        assert_eq!(
            browser.entry(&key("stone")).unwrap().category,
            ItemBrowserCategory::Blocks
        );
        assert_eq!(
            browser.entry(&key("raw_iron")).unwrap().category,
            ItemBrowserCategory::Items
        );
    }

    #[test]
    fn browser_search_is_case_insensitive_and_category_filtered() {
        let mut registry = ItemRegistry::new();
        register_item(&mut registry, "iron_ore", true);
        register_item(&mut registry, "raw_iron", false);
        let browser = ItemBrowser::build(&registry);

        let results = browser.search("IRON", Some(ItemBrowserCategory::Blocks));
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].key, key("iron_ore"));
        assert_eq!(browser.search("", None).len(), 2);
    }

    #[test]
    fn browser_links_recipe_outputs_and_ingredients_without_copying_recipes() {
        let mut registry = ItemRegistry::new();
        register_item(&mut registry, "log", true);
        register_item(&mut registry, "planks", false);
        registry
            .register_recipe(Recipe {
                key: key("recipe_planks"),
                ingredients: vec![RecipeIngredient {
                    item: key("log"),
                    count: 1,
                }],
                output_item: key("planks"),
                output_count: 4,
            })
            .unwrap();
        let browser = ItemBrowser::build(&registry);

        assert_eq!(
            browser.recipes_producing(&key("planks"), &registry).len(),
            1
        );
        assert_eq!(browser.recipes_using(&key("log"), &registry).len(), 1);
        assert!(browser.recipes_producing(&key("log"), &registry).is_empty());
    }
    #[test]
    fn paged_search_is_bounded_and_reports_total_matches() {
        let mut registry = ItemRegistry::new();
        for name in ["iron_ore", "iron_ingot", "iron_block", "gold_ore"] {
            register_item(
                &mut registry,
                name,
                name.ends_with("ore") || name.ends_with("block"),
            );
        }
        let browser = ItemBrowser::build(&registry);
        let first = browser.search_page("iron", None, 0, 2);
        assert_eq!(first.total_matches, 3);
        assert_eq!(first.entries.len(), 2);
        let second = browser.search_page("iron", None, 2, 2);
        assert_eq!(second.total_matches, 3);
        assert_eq!(second.entries.len(), 1);
        let beyond = browser.search_page("iron", None, 9, 2);
        assert!(beyond.entries.is_empty());
        assert_eq!(beyond.total_matches, 3);
    }

    #[test]
    fn paged_search_caps_page_size_and_keeps_category_filter() {
        let mut registry = ItemRegistry::new();
        register_item(&mut registry, "iron_ore", true);
        register_item(&mut registry, "raw_iron", false);
        let browser = ItemBrowser::build(&registry);
        let page = browser.search_page("iron", Some(ItemBrowserCategory::Blocks), 0, usize::MAX);
        assert_eq!(page.page_size, ITEM_BROWSER_MAX_PAGE_SIZE);
        assert_eq!(page.total_matches, 1);
        assert_eq!(page.entries[0].key, key("iron_ore"));
    }
}
