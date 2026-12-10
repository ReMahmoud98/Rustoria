//! Stable gameplay item identifiers and the initial clean-room item registry.
//!
//! This is a data foundation for inventory, crafting, and creative mode. It is
//! intentionally independent from rendering and Android UI code.

use crate::Block;

/// Stable numeric item identifier stored in inventories and save data.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[repr(transparent)]
pub struct ItemId(pub u16);

impl ItemId {
    pub const AIR: Self = Self(0);
    pub const STONE: Self = Self(1);
    pub const DIRT: Self = Self(2);
    pub const GRASS: Self = Self(3);
    pub const OAK_LOG: Self = Self(4);
    pub const OAK_PLANKS: Self = Self(5);
    pub const STICK: Self = Self(6);
    pub const APPLE: Self = Self(7);
    pub const BREAD: Self = Self(8);
    pub const OAK_LEAVES: Self = Self(9);
    pub const SPRUCE_LOG: Self = Self(10);
    pub const SPRUCE_LEAVES: Self = Self(11);
    pub const ACACIA_LOG: Self = Self(12);
    pub const ACACIA_LEAVES: Self = Self(13);
    pub const COPPER_ORE: Self = Self(14);
    pub const GOLD_ORE: Self = Self(15);
    pub const RAW_COPPER: Self = Self(16);
    pub const RAW_GOLD: Self = Self(17);
}

/// Static gameplay metadata for one registered item.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ItemDefinition {
    pub id: ItemId,
    pub key: &'static str,
    pub display_name: &'static str,
    pub max_stack: u8,
    pub block: Option<Block>,
}

/// Initial block-item definitions. Additional tools, materials, food, and
/// equipment are added through later gameplay-content milestones.
pub const ITEM_DEFINITIONS: [ItemDefinition; 18] = [
    ItemDefinition {
        id: ItemId::AIR,
        key: "air",
        display_name: "Air",
        max_stack: 0,
        block: Some(Block::AIR),
    },
    ItemDefinition {
        id: ItemId::STONE,
        key: "stone",
        display_name: "Stone",
        max_stack: 64,
        block: Some(Block::STONE),
    },
    ItemDefinition {
        id: ItemId::DIRT,
        key: "dirt",
        display_name: "Dirt",
        max_stack: 64,
        block: Some(Block::DIRT),
    },
    ItemDefinition {
        id: ItemId::GRASS,
        key: "grass",
        display_name: "Grass Block",
        max_stack: 64,
        block: Some(Block::GRASS),
    },
    ItemDefinition {
        id: ItemId::OAK_LOG,
        key: "oak_log",
        display_name: "Oak Log",
        max_stack: 64,
        block: Some(Block::OAK_LOG),
    },
    ItemDefinition {
        id: ItemId::OAK_PLANKS,
        key: "oak_planks",
        display_name: "Oak Planks",
        max_stack: 64,
        block: None,
    },
    ItemDefinition {
        id: ItemId::STICK,
        key: "stick",
        display_name: "Stick",
        max_stack: 64,
        block: None,
    },
    ItemDefinition {
        id: ItemId::APPLE,
        key: "apple",
        display_name: "Apple",
        max_stack: 64,
        block: None,
    },
    ItemDefinition {
        id: ItemId::BREAD,
        key: "bread",
        display_name: "Bread",
        max_stack: 64,
        block: None,
    },
    ItemDefinition {
        id: ItemId::OAK_LEAVES,
        key: "oak_leaves",
        display_name: "Oak Leaves",
        max_stack: 64,
        block: Some(Block::OAK_LEAVES),
    },
    ItemDefinition {
        id: ItemId::SPRUCE_LOG,
        key: "spruce_log",
        display_name: "Spruce Log",
        max_stack: 64,
        block: Some(Block::SPRUCE_LOG),
    },
    ItemDefinition {
        id: ItemId::SPRUCE_LEAVES,
        key: "spruce_leaves",
        display_name: "Spruce Leaves",
        max_stack: 64,
        block: Some(Block::SPRUCE_LEAVES),
    },
    ItemDefinition {
        id: ItemId::ACACIA_LOG,
        key: "acacia_log",
        display_name: "Acacia Log",
        max_stack: 64,
        block: Some(Block::ACACIA_LOG),
    },
    ItemDefinition {
        id: ItemId::ACACIA_LEAVES,
        key: "acacia_leaves",
        display_name: "Acacia Leaves",
        max_stack: 64,
        block: Some(Block::ACACIA_LEAVES),
    },
    ItemDefinition {
        id: ItemId::COPPER_ORE,
        key: "copper_ore",
        display_name: "Copper Ore",
        max_stack: 64,
        block: Some(Block::COPPER_ORE),
    },
    ItemDefinition {
        id: ItemId::GOLD_ORE,
        key: "gold_ore",
        display_name: "Gold Ore",
        max_stack: 64,
        block: Some(Block::GOLD_ORE),
    },
    ItemDefinition {
        id: ItemId::RAW_COPPER,
        key: "raw_copper",
        display_name: "Raw Copper",
        max_stack: 64,
        block: None,
    },
    ItemDefinition {
        id: ItemId::RAW_GOLD,
        key: "raw_gold",
        display_name: "Raw Gold",
        max_stack: 64,
        block: None,
    },
];

/// Looks up a registered item without allocating.
pub fn item_definition(id: ItemId) -> Option<&'static ItemDefinition> {
    ITEM_DEFINITIONS
        .iter()
        .find(|definition| definition.id == id)
}

/// Resolves the registered placeable item for a block without allocating.
/// Air intentionally has no inventory item.
pub fn item_for_block(block: Block) -> Option<ItemId> {
    if block.is_air() {
        return None;
    }
    ITEM_DEFINITIONS
        .iter()
        .find(|definition| definition.block == Some(block) && definition.max_stack > 0)
        .map(|definition| definition.id)
}

/// A bounded stack suitable for inventory slots and recipe ingredients.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ItemStack {
    pub item: ItemId,
    pub count: u8,
}

impl ItemStack {
    pub const EMPTY: Self = Self {
        item: ItemId::AIR,
        count: 0,
    };

    /// Creates a non-empty stack only when the item exists and its stack limit
    /// is respected. Zero-count stacks use EMPTY instead.
    pub fn new(item: ItemId, count: u8) -> Result<Self, ItemStackError> {
        let definition = item_definition(item).ok_or(ItemStackError::UnknownItem { item })?;
        if count == 0 || item == ItemId::AIR {
            return Err(ItemStackError::EmptyStack);
        }
        if count > definition.max_stack {
            return Err(ItemStackError::CountExceedsLimit {
                item,
                count,
                maximum: definition.max_stack,
            });
        }
        Ok(Self { item, count })
    }

    pub const fn is_empty(self) -> bool {
        self.count == 0 || self.item.0 == 0
    }

    pub fn remaining_capacity(self) -> u8 {
        if self.is_empty() {
            return 0;
        }
        item_definition(self.item)
            .map(|definition| definition.max_stack.saturating_sub(self.count))
            .unwrap_or(0)
    }

    /// Returns the combined stack when both stacks match and fit in one slot.
    pub fn merged_with(self, other: Self) -> Option<Self> {
        if self.is_empty() || other.is_empty() || self.item != other.item {
            return None;
        }
        let count = self.count.checked_add(other.count)?;
        Self::new(self.item, count).ok()
    }
}

/// Reasons an item stack failed validation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ItemStackError {
    UnknownItem {
        item: ItemId,
    },
    EmptyStack,
    CountExceedsLimit {
        item: ItemId,
        count: u8,
        maximum: u8,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_ids_are_unique_and_keys_are_non_empty() {
        for (index, definition) in ITEM_DEFINITIONS.iter().enumerate() {
            assert!(!definition.key.is_empty());
            assert!(!definition.display_name.is_empty());
            assert!(ITEM_DEFINITIONS[index + 1..]
                .iter()
                .all(|other| other.id != definition.id));
        }
    }

    #[test]
    fn placeable_items_resolve_to_their_block_ids() {
        assert_eq!(
            item_definition(ItemId::STONE).unwrap().block,
            Some(Block::STONE)
        );
        assert_eq!(
            item_definition(ItemId::DIRT).unwrap().block,
            Some(Block::DIRT)
        );
        assert_eq!(
            item_definition(ItemId::GRASS).unwrap().block,
            Some(Block::GRASS)
        );
        assert_eq!(
            item_definition(ItemId::OAK_LOG).unwrap().block,
            Some(Block::OAK_LOG)
        );
        assert_eq!(
            item_definition(ItemId::OAK_LEAVES).unwrap().block,
            Some(Block::OAK_LEAVES)
        );
        for (item, block) in [
            (ItemId::SPRUCE_LOG, Block::SPRUCE_LOG),
            (ItemId::SPRUCE_LEAVES, Block::SPRUCE_LEAVES),
            (ItemId::ACACIA_LOG, Block::ACACIA_LOG),
            (ItemId::ACACIA_LEAVES, Block::ACACIA_LEAVES),
            (ItemId::COPPER_ORE, Block::COPPER_ORE),
            (ItemId::GOLD_ORE, Block::GOLD_ORE),
        ] {
            assert_eq!(item_definition(item).unwrap().block, Some(block));
            assert_eq!(item_for_block(block), Some(item));
        }
    }

    #[test]
    fn stack_creation_enforces_item_and_count_limits() {
        assert_eq!(
            ItemStack::new(ItemId::STONE, 64),
            Ok(ItemStack {
                item: ItemId::STONE,
                count: 64
            })
        );
        assert_eq!(
            ItemStack::new(ItemId::STONE, 65),
            Err(ItemStackError::CountExceedsLimit {
                item: ItemId::STONE,
                count: 65,
                maximum: 64,
            })
        );
        assert_eq!(
            ItemStack::new(ItemId::AIR, 1),
            Err(ItemStackError::EmptyStack)
        );
        assert_eq!(
            ItemStack::new(ItemId(999), 1),
            Err(ItemStackError::UnknownItem { item: ItemId(999) })
        );
    }

    #[test]
    fn stacks_merge_only_when_the_result_fits() {
        let first = ItemStack::new(ItemId::DIRT, 20).unwrap();
        let second = ItemStack::new(ItemId::DIRT, 12).unwrap();
        assert_eq!(
            first.merged_with(second),
            Some(ItemStack {
                item: ItemId::DIRT,
                count: 32
            })
        );
        assert_eq!(
            first.merged_with(ItemStack::new(ItemId::DIRT, 50).unwrap()),
            None
        );
        assert_eq!(
            first.merged_with(ItemStack::new(ItemId::STONE, 1).unwrap()),
            None
        );
        assert_eq!(ItemStack::EMPTY.remaining_capacity(), 0);
    }
}
