//! Registered food values for the bounded player hunger system.

use crate::ItemId;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FoodDefinition {
    pub item: ItemId,
    pub key: &'static str,
    pub hunger_restore: u8,
    pub saturation_restore_milli: u16,
}

pub const FOOD_DEFINITIONS: [FoodDefinition; 2] = [
    FoodDefinition {
        item: ItemId::APPLE,
        key: "apple",
        hunger_restore: 4,
        saturation_restore_milli: 2_400,
    },
    FoodDefinition {
        item: ItemId::BREAD,
        key: "bread",
        hunger_restore: 5,
        saturation_restore_milli: 3_000,
    },
];

pub fn food_definition(item: ItemId) -> Option<&'static FoodDefinition> {
    FOOD_DEFINITIONS.iter().find(|food| food.item == item)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn food_registry_has_valid_unique_entries() {
        for (index, food) in FOOD_DEFINITIONS.iter().enumerate() {
            assert!(!food.key.is_empty());
            assert!(food.hunger_restore > 0);
            assert!(food.hunger_restore <= 20);
            assert!(food.saturation_restore_milli > 0);
            assert!(FOOD_DEFINITIONS[index + 1..]
                .iter()
                .all(|other| other.item != food.item));
        }
    }
}
