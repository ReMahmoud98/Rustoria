//! Explicit migration from legacy block-only player saves to the content-key v5 format.
//!
//! New saves should use v5; v4 remains readable with full starting tool durability. This decoder exists for controlled world migration and
//! deliberately rejects legacy content that cannot be mapped without guessing.

use crate::save::{ContentPlayerSave, PlayerSave, PlayerSaveError};
use rustoria_content_registry::{items::ItemRegistry, BlockRegistry, ContentKey};

/// Decode a player payload and migrate v2/v3 block-only inventories into v5.
///
/// Version 2 numeric external IDs require an explicit mapping. Version 3 stable
/// block keys still require a registered placeable-item binding. Version 4 keeps all item kinds and is decoded with full starting tool durability;
/// version 5 additionally restores the persisted per-slot durability values.
pub fn decode_content_player_save(
    bytes: &[u8],
    blocks: &BlockRegistry,
    items: &ItemRegistry,
    legacy_mapping: &[(rustoria_world::Block, ContentKey)],
) -> Result<ContentPlayerSave, PlayerSaveError> {
    if bytes.len() < 6 {
        return Err(PlayerSaveError::InvalidLength);
    }
    if bytes.get(..4) != Some(&b"RPLY"[..]) {
        return Err(PlayerSaveError::InvalidMagic);
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    match version {
        4 | ContentPlayerSave::VERSION => ContentPlayerSave::decode(bytes, items),
        3 => {
            let legacy = PlayerSave::decode_stable(bytes, blocks)?;
            ContentPlayerSave::from_legacy(legacy, blocks, items)
        }
        2 => {
            let stable = PlayerSave::migrate_v2_to_stable(bytes, legacy_mapping, blocks)?;
            let legacy = PlayerSave::decode_stable(&stable, blocks)?;
            ContentPlayerSave::from_legacy(legacy, blocks, items)
        }
        _ => Err(PlayerSaveError::UnsupportedVersion),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inventory::Inventory, PlayerState, Vec3};
    use rustoria_content_registry::{BaseGameContent, ContentKey, LEGACY_EXTERNAL_BLOCK_ID_START};
    use rustoria_world::Block;

    #[test]
    fn migrates_v2_with_explicit_legacy_mapping() {
        let content = BaseGameContent::new();
        let legacy_block = Block(LEGACY_EXTERNAL_BLOCK_ID_START);
        let mut inventory = Inventory::new();
        inventory.insert(legacy_block, 6).unwrap();
        inventory.select_hotbar(2);
        let bytes = PlayerSave::new(PlayerState::spawn(Vec3::new(2.0, 4.0, 3.0)), inventory, 71)
            .encode()
            .unwrap();
        let mapping = [(legacy_block, ContentKey::new("rustoria:stone").unwrap())];

        let migrated =
            decode_content_player_save(&bytes, &content.blocks, &content.items, &mapping).unwrap();
        assert_eq!(migrated.tick, 71);
        assert_eq!(migrated.inventory.selected_hotbar(), 2);
        let stack = migrated.inventory.slot(0).unwrap();
        assert_eq!(stack.item.as_str(), "rustoria:stone");
        assert_eq!(stack.count, 6);
    }

    #[test]
    fn rejects_v2_external_ids_without_explicit_mapping() {
        let content = BaseGameContent::new();
        let mut inventory = Inventory::new();
        inventory
            .insert(Block(LEGACY_EXTERNAL_BLOCK_ID_START), 1)
            .unwrap();
        let bytes = PlayerSave::new(PlayerState::spawn(Vec3::new(2.0, 4.0, 3.0)), inventory, 0)
            .encode()
            .unwrap();
        assert_eq!(
            decode_content_player_save(&bytes, &content.blocks, &content.items, &[]),
            Err(PlayerSaveError::MissingLegacyBlockMapping)
        );
    }

    #[test]
    fn migrates_v3_stable_blocks_only_when_placeable_binding_exists() {
        let content = BaseGameContent::new();
        let mut inventory = Inventory::new();
        inventory.insert(Block::STONE, 9).unwrap();
        let bytes = PlayerSave::new(PlayerState::spawn(Vec3::new(2.0, 4.0, 3.0)), inventory, 88)
            .encode_stable(&content.blocks)
            .unwrap();

        let migrated =
            decode_content_player_save(&bytes, &content.blocks, &content.items, &[]).unwrap();
        assert_eq!(migrated.tick, 88);
        assert_eq!(
            migrated.inventory.slot(0).unwrap().item.as_str(),
            "rustoria:stone"
        );
        assert_eq!(migrated.inventory.slot(0).unwrap().count, 9);
    }

    #[test]
    fn v5_preserves_non_block_items_without_coercion() {
        let content = BaseGameContent::new();
        let mut inventory = rustoria_content_registry::items::ContentInventory::new();
        inventory
            .insert_registered(
                ContentKey::new("rustoria:stick").unwrap(),
                5,
                &content.items,
            )
            .unwrap();
        let bytes = ContentPlayerSave::new(
            PlayerState::spawn(Vec3::new(2.0, 4.0, 3.0)),
            inventory,
            99,
            crate::survival::SurvivalState::new(),
        )
        .encode()
        .unwrap();

        let restored =
            decode_content_player_save(&bytes, &content.blocks, &content.items, &[]).unwrap();
        assert_eq!(restored.tick, 99);
        assert_eq!(
            restored.inventory.slot(0).unwrap().item.as_str(),
            "rustoria:stick"
        );
        assert_eq!(restored.inventory.slot(0).unwrap().count, 5);
    }
}
