//! Backward-compatible envelope joining player, creature, and dropped-item state.
use crate::{
    DroppedItemError, DroppedItemManager, EntityManager, EntitySaveError, VillagerManager,
    MAX_VILLAGER_SAVE_BYTES,
};
const MAGIC: [u8; 4] = *b"RSGS";
const VERSION_V1: u16 = 1;
const VERSION_V2: u16 = 2;
const VERSION_V3: u16 = 3;
const VERSION_V4: u16 = 4;
const VERSION_V5: u16 = 5;
const HEADER_V1: usize = 16;
const HEADER_V2: usize = 20;
const HEADER_V3: usize = 24;
const HEADER_V4: usize = 28;
const HEADER_V5: usize = 32;
const TRAILER: usize = 8;
pub const MAX_PLAYER_BYTES: usize = 4096;
pub const MAX_ENTITY_BYTES: usize = 32 + 64 * 40 + 8;
pub const MAX_DROPPED_ITEM_BYTES: usize = crate::MAX_DROPPED_ITEM_SAVE_BYTES;
pub const MAX_PROJECTILE_BYTES: usize = crate::MAX_PROJECTILE_SAVE_BYTES;
pub const MAX_STRUCTURE_BYTES: usize = crate::MAX_STRUCTURE_LEDGER_SAVE_BYTES;

type DecodedSessionBundle = (Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>);
type DecodedSessionBundleWithProjectiles = (
    Vec<u8>,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
);
type DecodedSessionBundleWithStructures = (
    Vec<u8>,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
);


pub fn encode_session_bundle(
    player: &[u8],
    entities: &EntityManager,
    dropped_items: &DroppedItemManager,
    villagers: &VillagerManager,
) -> Result<Vec<u8>, EntitySaveError> {
    if player.is_empty() || player.len() > MAX_PLAYER_BYTES {
        return Err(EntitySaveError::InvalidLength);
    }
    let entity_bytes = entities.encode_save()?;
    let dropped_bytes = dropped_items
        .encode_save()
        .map_err(map_dropped_item_error)?;
    let villager_bytes = villagers.encode_save()?;
    if entity_bytes.len() > MAX_ENTITY_BYTES
        || dropped_bytes.len() > MAX_DROPPED_ITEM_BYTES
        || villager_bytes.len() > MAX_VILLAGER_SAVE_BYTES
    {
        return Err(EntitySaveError::InvalidLength);
    }
    let player_len = u32::try_from(player.len()).map_err(|_| EntitySaveError::InvalidLength)?;
    let entity_len =
        u32::try_from(entity_bytes.len()).map_err(|_| EntitySaveError::InvalidLength)?;
    let dropped_len =
        u32::try_from(dropped_bytes.len()).map_err(|_| EntitySaveError::InvalidLength)?;
    let villager_len =
        u32::try_from(villager_bytes.len()).map_err(|_| EntitySaveError::InvalidLength)?;
    let mut bytes = Vec::with_capacity(
        HEADER_V3
            + player.len()
            + entity_bytes.len()
            + dropped_bytes.len()
            + villager_bytes.len()
            + TRAILER,
    );
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&VERSION_V3.to_le_bytes());
    bytes.extend_from_slice(&0_u16.to_le_bytes());
    bytes.extend_from_slice(&player_len.to_le_bytes());
    bytes.extend_from_slice(&entity_len.to_le_bytes());
    bytes.extend_from_slice(&dropped_len.to_le_bytes());
    bytes.extend_from_slice(&villager_len.to_le_bytes());
    bytes.extend_from_slice(player);
    bytes.extend_from_slice(&entity_bytes);
    bytes.extend_from_slice(&dropped_bytes);
    bytes.extend_from_slice(&villager_bytes);
    bytes.extend_from_slice(&digest64(&bytes).to_le_bytes());
    if bytes.len() > rustoria_world::MAX_PLAYER_SNAPSHOT_SIZE {
        return Err(EntitySaveError::InvalidLength);
    }
    Ok(bytes)
}

/// Encodes a v4 envelope including bounded in-flight projectile state.
pub fn encode_session_bundle_with_projectiles(
    player: &[u8],
    entities: &EntityManager,
    dropped_items: &DroppedItemManager,
    villagers: &VillagerManager,
    projectiles: &crate::ProjectileManager,
) -> Result<Vec<u8>, EntitySaveError> {
    let legacy = encode_session_bundle(player, entities, dropped_items, villagers)?;
    let projectile_bytes = projectiles.encode_save().map_err(map_projectile_error)?;
    if projectile_bytes.len() > MAX_PROJECTILE_BYTES {
        return Err(EntitySaveError::InvalidLength);
    }
    let player_len = read_u32(&legacy, 8);
    let entity_len = read_u32(&legacy, 12);
    let dropped_len = read_u32(&legacy, 16);
    let villager_len = read_u32(&legacy, 20);
    let projectile_len =
        u32::try_from(projectile_bytes.len()).map_err(|_| EntitySaveError::InvalidLength)?;
    let payload = &legacy[HEADER_V3..legacy.len() - TRAILER];
    let mut bytes =
        Vec::with_capacity(HEADER_V4 + payload.len() + projectile_bytes.len() + TRAILER);
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&VERSION_V4.to_le_bytes());
    bytes.extend_from_slice(&0_u16.to_le_bytes());
    for len in [
        player_len,
        entity_len,
        dropped_len,
        villager_len,
        projectile_len,
    ] {
        bytes.extend_from_slice(&len.to_le_bytes());
    }
    bytes.extend_from_slice(payload);
    bytes.extend_from_slice(&projectile_bytes);
    bytes.extend_from_slice(&digest64(&bytes).to_le_bytes());
    if bytes.len() > rustoria_world::MAX_PLAYER_SNAPSHOT_SIZE {
        return Err(EntitySaveError::InvalidLength);
    }
    Ok(bytes)
}

/// Encodes a v5 envelope with both projectile and persistent structure-generation state.
pub fn encode_session_bundle_with_structures(
    player: &[u8],
    entities: &EntityManager,
    dropped_items: &DroppedItemManager,
    villagers: &VillagerManager,
    projectiles: &crate::ProjectileManager,
    structures: &crate::StructureGenerationLedger,
) -> Result<Vec<u8>, EntitySaveError> {
    let legacy = encode_session_bundle(player, entities, dropped_items, villagers)?;
    let projectile_bytes = projectiles.encode_save().map_err(map_projectile_error)?;
    let structure_bytes = structures.encode_save().map_err(map_structure_error)?;
    if projectile_bytes.len() > MAX_PROJECTILE_BYTES || structure_bytes.len() > MAX_STRUCTURE_BYTES {
        return Err(EntitySaveError::InvalidLength);
    }
    let lengths = [
        read_u32(&legacy, 8),
        read_u32(&legacy, 12),
        read_u32(&legacy, 16),
        read_u32(&legacy, 20),
        u32::try_from(projectile_bytes.len()).map_err(|_| EntitySaveError::InvalidLength)?,
        u32::try_from(structure_bytes.len()).map_err(|_| EntitySaveError::InvalidLength)?,
    ];
    let payload = &legacy[HEADER_V3..legacy.len() - TRAILER];
    let mut bytes = Vec::with_capacity(
        HEADER_V5 + payload.len() + projectile_bytes.len() + structure_bytes.len() + TRAILER,
    );
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&VERSION_V5.to_le_bytes());
    bytes.extend_from_slice(&0_u16.to_le_bytes());
    for length in lengths {
        bytes.extend_from_slice(&length.to_le_bytes());
    }
    bytes.extend_from_slice(payload);
    bytes.extend_from_slice(&projectile_bytes);
    bytes.extend_from_slice(&structure_bytes);
    bytes.extend_from_slice(&digest64(&bytes).to_le_bytes());
    if bytes.len() > rustoria_world::MAX_PLAYER_SNAPSHOT_SIZE {
        return Err(EntitySaveError::InvalidLength);
    }
    Ok(bytes)
}

/// Reads v1-v5 envelopes and returns the optional projectile payload separately.
pub fn decode_session_bundle_with_structures(
    bytes: &[u8],
) -> Result<DecodedSessionBundleWithStructures, EntitySaveError> {
    if bytes.get(..4) == Some(&MAGIC[..]) && bytes.len() >= 6 && read_u16(bytes, 4) == VERSION_V5 {
        if bytes.len() < HEADER_V5 + TRAILER || read_u16(bytes, 6) != 0 {
            return Err(EntitySaveError::InvalidHeader);
        }
        let lengths = [
            read_u32(bytes, 8) as usize,
            read_u32(bytes, 12) as usize,
            read_u32(bytes, 16) as usize,
            read_u32(bytes, 20) as usize,
            read_u32(bytes, 24) as usize,
            read_u32(bytes, 28) as usize,
        ];
        let [player_len, entity_len, dropped_len, villager_len, projectile_len, structure_len] =
            lengths;
        if player_len == 0
            || player_len > MAX_PLAYER_BYTES
            || entity_len == 0
            || entity_len > MAX_ENTITY_BYTES
            || dropped_len == 0
            || dropped_len > MAX_DROPPED_ITEM_BYTES
            || villager_len == 0
            || villager_len > MAX_VILLAGER_SAVE_BYTES
            || projectile_len == 0
            || projectile_len > MAX_PROJECTILE_BYTES
            || structure_len == 0
            || structure_len > MAX_STRUCTURE_BYTES
        {
            return Err(EntitySaveError::InvalidLength);
        }
        let expected = lengths
            .iter()
            .try_fold(HEADER_V5 + TRAILER, |total, len| total.checked_add(*len))
            .ok_or(EntitySaveError::InvalidLength)?;
        if bytes.len() != expected || bytes.len() > rustoria_world::MAX_PLAYER_SNAPSHOT_SIZE {
            return Err(EntitySaveError::InvalidLength);
        }
        let checksum_offset = bytes.len() - TRAILER;
        if read_u64(bytes, checksum_offset) != digest64(&bytes[..checksum_offset]) {
            return Err(EntitySaveError::ChecksumMismatch);
        }
        let player_start = HEADER_V5;
        let entity_start = player_start + player_len;
        let dropped_start = entity_start + entity_len;
        let villager_start = dropped_start + dropped_len;
        let projectile_start = villager_start + villager_len;
        let structure_start = projectile_start + projectile_len;
        return Ok((
            bytes[player_start..entity_start].to_vec(),
            Some(bytes[entity_start..dropped_start].to_vec()),
            Some(bytes[dropped_start..villager_start].to_vec()),
            Some(bytes[villager_start..projectile_start].to_vec()),
            Some(bytes[projectile_start..structure_start].to_vec()),
            Some(bytes[structure_start..checksum_offset].to_vec()),
        ));
    }
    if bytes.get(..4) == Some(&MAGIC[..]) && bytes.len() >= 6 && read_u16(bytes, 4) == VERSION_V4 {
        let (player, entities, dropped, villagers, projectiles) = decode_v4_bundle(bytes)?;
        return Ok((player, entities, dropped, villagers, projectiles, None));
    }
    let (player, entities, dropped, villagers) = decode_session_bundle(bytes)?;
    Ok((player, entities, dropped, villagers, None, None))
}

pub fn decode_session_bundle_with_projectiles(
    bytes: &[u8],
) -> Result<DecodedSessionBundleWithProjectiles, EntitySaveError> {
    let (player, entities, dropped, villagers, projectiles, _) =
        decode_session_bundle_with_structures(bytes)?;
    Ok((player, entities, dropped, villagers, projectiles))
}

fn decode_v4_bundle(bytes: &[u8]) -> Result<DecodedSessionBundleWithProjectiles, EntitySaveError> {
    if bytes.len() < HEADER_V4 + TRAILER || read_u16(bytes, 6) != 0 {
        return Err(EntitySaveError::InvalidHeader);
    }
    let lengths = [
        read_u32(bytes, 8) as usize,
        read_u32(bytes, 12) as usize,
        read_u32(bytes, 16) as usize,
        read_u32(bytes, 20) as usize,
        read_u32(bytes, 24) as usize,
    ];
    let [player_len, entity_len, dropped_len, villager_len, projectile_len] = lengths;
    if player_len == 0
        || player_len > MAX_PLAYER_BYTES
        || entity_len == 0
        || entity_len > MAX_ENTITY_BYTES
        || dropped_len == 0
        || dropped_len > MAX_DROPPED_ITEM_BYTES
        || villager_len == 0
        || villager_len > MAX_VILLAGER_SAVE_BYTES
        || projectile_len == 0
        || projectile_len > MAX_PROJECTILE_BYTES
    {
        return Err(EntitySaveError::InvalidLength);
    }
    let expected = lengths
        .iter()
        .try_fold(HEADER_V4 + TRAILER, |total, len| total.checked_add(*len))
        .ok_or(EntitySaveError::InvalidLength)?;
    if bytes.len() != expected || bytes.len() > rustoria_world::MAX_PLAYER_SNAPSHOT_SIZE {
        return Err(EntitySaveError::InvalidLength);
    }
    let checksum_offset = bytes.len() - TRAILER;
    if read_u64(bytes, checksum_offset) != digest64(&bytes[..checksum_offset]) {
        return Err(EntitySaveError::ChecksumMismatch);
    }
    let player_start = HEADER_V4;
    let entity_start = player_start + player_len;
    let dropped_start = entity_start + entity_len;
    let villager_start = dropped_start + dropped_len;
    let projectile_start = villager_start + villager_len;
    Ok((
        bytes[player_start..entity_start].to_vec(),
        Some(bytes[entity_start..dropped_start].to_vec()),
        Some(bytes[dropped_start..villager_start].to_vec()),
        Some(bytes[villager_start..projectile_start].to_vec()),
        Some(bytes[projectile_start..checksum_offset].to_vec()),
    ))
}

/// Reads legacy player-only payloads and RSGS v1/v2/v3 envelopes.
pub fn decode_session_bundle(bytes: &[u8]) -> Result<DecodedSessionBundle, EntitySaveError> {
    if bytes.get(..4) == Some(&MAGIC[..]) && bytes.len() >= 6 {
        match read_u16(bytes, 4) {
            VERSION_V4 => {
                let (player, entities, dropped, villagers, _) = decode_v4_bundle(bytes)?;
                return Ok((player, entities, dropped, villagers));
            }
            VERSION_V5 => {
                let (player, entities, dropped, villagers, _, _) =
                    decode_session_bundle_with_structures(bytes)?;
                return Ok((player, entities, dropped, villagers));
            }
            _ => {}
        }
    }
    if bytes.get(..4) != Some(&MAGIC[..]) {
        return Ok((bytes.to_vec(), None, None, None));
    }
    if bytes.len() < HEADER_V1 + TRAILER || read_u16(bytes, 6) != 0 {
        return Err(EntitySaveError::InvalidHeader);
    }
    let version = read_u16(bytes, 4);
    let (header, player_len, entity_len, dropped_len, villager_len) = match version {
        VERSION_V1 => (
            HEADER_V1,
            read_u32(bytes, 8) as usize,
            read_u32(bytes, 12) as usize,
            0,
            0,
        ),
        VERSION_V2 => {
            if bytes.len() < HEADER_V2 + TRAILER {
                return Err(EntitySaveError::InvalidLength);
            }
            (
                HEADER_V2,
                read_u32(bytes, 8) as usize,
                read_u32(bytes, 12) as usize,
                read_u32(bytes, 16) as usize,
                0,
            )
        }
        VERSION_V3 => {
            if bytes.len() < HEADER_V3 + TRAILER {
                return Err(EntitySaveError::InvalidLength);
            }
            (
                HEADER_V3,
                read_u32(bytes, 8) as usize,
                read_u32(bytes, 12) as usize,
                read_u32(bytes, 16) as usize,
                read_u32(bytes, 20) as usize,
            )
        }
        _ => return Err(EntitySaveError::UnsupportedVersion),
    };
    if player_len == 0
        || player_len > MAX_PLAYER_BYTES
        || entity_len == 0
        || entity_len > MAX_ENTITY_BYTES
        || dropped_len > MAX_DROPPED_ITEM_BYTES
        || villager_len > MAX_VILLAGER_SAVE_BYTES
        || (version >= VERSION_V2 && dropped_len == 0)
        || (version == VERSION_V3 && villager_len == 0)
    {
        return Err(EntitySaveError::InvalidLength);
    }
    let expected = header
        .checked_add(player_len)
        .and_then(|v| v.checked_add(entity_len))
        .and_then(|v| v.checked_add(dropped_len))
        .and_then(|v| v.checked_add(villager_len))
        .and_then(|v| v.checked_add(TRAILER))
        .ok_or(EntitySaveError::InvalidLength)?;
    if bytes.len() != expected || bytes.len() > rustoria_world::MAX_PLAYER_SNAPSHOT_SIZE {
        return Err(EntitySaveError::InvalidLength);
    }
    let checksum_offset = bytes.len() - TRAILER;
    if read_u64(bytes, checksum_offset) != digest64(&bytes[..checksum_offset]) {
        return Err(EntitySaveError::ChecksumMismatch);
    }
    let player_end = header + player_len;
    let entity_end = player_end + entity_len;
    let dropped_end = entity_end + dropped_len;
    let villager_end = dropped_end + villager_len;
    Ok((
        bytes[header..player_end].to_vec(),
        Some(bytes[player_end..entity_end].to_vec()),
        (dropped_len != 0).then(|| bytes[entity_end..dropped_end].to_vec()),
        (villager_len != 0).then(|| bytes[dropped_end..villager_end].to_vec()),
    ))
}
fn map_structure_error(error: crate::StructureLedgerError) -> EntitySaveError {
    match error {
        crate::StructureLedgerError::ChecksumMismatch => EntitySaveError::ChecksumMismatch,
        crate::StructureLedgerError::UnsupportedVersion => EntitySaveError::UnsupportedVersion,
        _ => EntitySaveError::InvalidEntity,
    }
}
fn map_projectile_error(error: crate::ProjectileSaveError) -> EntitySaveError {
    match error {
        crate::ProjectileSaveError::ChecksumMismatch => EntitySaveError::ChecksumMismatch,
        crate::ProjectileSaveError::UnsupportedVersion => EntitySaveError::UnsupportedVersion,
        crate::ProjectileSaveError::InvalidLength => EntitySaveError::InvalidLength,
        _ => EntitySaveError::InvalidEntity,
    }
}
fn map_dropped_item_error(error: DroppedItemError) -> EntitySaveError {
    match error {
        DroppedItemError::ChecksumMismatch => EntitySaveError::ChecksumMismatch,
        DroppedItemError::UnsupportedVersion => EntitySaveError::UnsupportedVersion,
        DroppedItemError::InvalidLength => EntitySaveError::InvalidLength,
        _ => EntitySaveError::InvalidEntity,
    }
}
fn read_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}
fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("bounded header"),
    )
}
fn read_u64(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(
        bytes[offset..offset + 8]
            .try_into()
            .expect("bounded checksum"),
    )
}
fn digest64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EntityKind, Vec3};
    #[test]
    fn bundle_round_trip_keeps_player_entities_and_dropped_items_together() {
        let mut entities = EntityManager::new(42);
        entities
            .spawn(EntityKind::Cow, Vec3::new(2.0, 3.0, 4.0))
            .unwrap();
        let mut dropped = DroppedItemManager::new();
        dropped
            .spawn_stack(
                rustoria_content_registry::ContentKey::new("rustoria:beef").unwrap(),
                3,
                64,
                [2.0, 3.0, 4.0],
                [0.0, 1.0, 0.0],
            )
            .unwrap();
        let encoded =
            encode_session_bundle(b"player-save", &entities, &dropped, &VillagerManager::new())
                .unwrap();
        let (player, entity_bytes, dropped_bytes, villager_bytes) =
            decode_session_bundle(&encoded).unwrap();
        assert_eq!(player, b"player-save");
        assert_eq!(
            EntityManager::decode_save(&entity_bytes.unwrap())
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            DroppedItemManager::decode_save(&dropped_bytes.unwrap())
                .unwrap()
                .len(),
            1
        );
        assert!(villager_bytes.is_some());
    }
    #[test]
    fn v4_bundle_round_trip_preserves_projectile_payload_and_legacy_decoder_compatibility() {
        let mut registry = rustoria_content_registry::EntityRegistry::new();
        rustoria_content_registry::entities::register_base_game_entities(&mut registry).unwrap();
        let mut projectiles = crate::ProjectileManager::new();
        projectiles
            .spawn(
                &registry,
                &rustoria_content_registry::ContentKey::new("rustoria:arrow").unwrap(),
                Vec3::new(2.0, 4.0, 6.0),
                Vec3::new(0.0, 1.0, 8.0),
                None,
            )
            .unwrap();
        let entities = EntityManager::new(3);
        let dropped = DroppedItemManager::new();
        let encoded = encode_session_bundle_with_projectiles(
            b"player-v4",
            &entities,
            &dropped,
            &VillagerManager::new(),
            &projectiles,
        )
        .unwrap();
        assert_eq!(read_u16(&encoded, 4), VERSION_V4);
        let (player, entity_bytes, dropped_bytes, villager_bytes, projectile_bytes) =
            decode_session_bundle_with_projectiles(&encoded).unwrap();
        assert_eq!(player, b"player-v4");
        assert!(entity_bytes.is_some());
        assert!(dropped_bytes.is_some());
        assert!(villager_bytes.is_some());
        let restored =
            crate::ProjectileManager::decode_save(&projectile_bytes.unwrap(), &registry).unwrap();
        assert_eq!(
            projectiles.snapshots().collect::<Vec<_>>(),
            restored.snapshots().collect::<Vec<_>>()
        );
        assert_eq!(decode_session_bundle(&encoded).unwrap().0, b"player-v4");
    }

    #[test]
    fn v5_bundle_round_trip_preserves_structure_generation_ledger() {
        let entities = EntityManager::new(17);
        let dropped = DroppedItemManager::new();
        let villagers = VillagerManager::new();
        let projectiles = crate::ProjectileManager::new();
        let mut structures = crate::StructureGenerationLedger::new();
        let plan = crate::structure_placement::StructurePlacement {
            structure_key: rustoria_content_registry::ContentKey::new(
                "rustoria:forest_shrine".to_owned(),
            )
            .unwrap(),
            origin_x: -19,
            origin_z: -19,
            ground_y: 64,
            width: 16,
            depth: 18,
            rotation_quarters: 3,
            region_x: -1,
            region_z: -1,
        };
        let first_chunk = crate::structure_placement::structure_plan_chunk_positions(&plan)
            .unwrap()[0];
        structures.mark_chunk_stamped(&plan, first_chunk).unwrap();
        let encoded = encode_session_bundle_with_structures(
            b"player-v5",
            &entities,
            &dropped,
            &villagers,
            &projectiles,
            &structures,
        )
        .unwrap();
        assert_eq!(read_u16(&encoded, 4), VERSION_V5);
        let (player, _, _, _, projectile_bytes, structure_bytes) =
            decode_session_bundle_with_structures(&encoded).unwrap();
        assert_eq!(player, b"player-v5");
        assert!(projectile_bytes.is_some());
        let restored = crate::StructureGenerationLedger::decode_save(
            &structure_bytes.unwrap(),
        )
        .unwrap();
        assert_eq!(restored, structures);
        assert_eq!(decode_session_bundle(&encoded).unwrap().0, b"player-v5");
    }

    #[test]
    fn legacy_v1_session_bundle_restores_player_and_entity_payloads() {
        let player = b"legacy-player";
        let entities = EntityManager::new(7).encode_save().unwrap();
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&MAGIC);
        bytes.extend_from_slice(&VERSION_V1.to_le_bytes());
        bytes.extend_from_slice(&0_u16.to_le_bytes());
        bytes.extend_from_slice(&(player.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&(entities.len() as u32).to_le_bytes());
        bytes.extend_from_slice(player);
        bytes.extend_from_slice(&entities);
        let digest = digest64(&bytes);
        bytes.extend_from_slice(&digest.to_le_bytes());

        let (restored_player, restored_entities, restored_drops, restored_villagers) =
            decode_session_bundle(&bytes).unwrap();
        assert_eq!(restored_player, player);
        assert_eq!(
            EntityManager::decode_save(&restored_entities.unwrap())
                .unwrap()
                .len(),
            0
        );
        assert!(restored_drops.is_none());
        assert!(restored_villagers.is_none());
    }

    #[test]
    fn legacy_player_only_payload_remains_readable() {
        assert_eq!(
            decode_session_bundle(b"legacy-player").unwrap(),
            (b"legacy-player".to_vec(), None, None, None)
        );
    }
    #[test]
    fn rejects_corruption_and_trailing_bytes() {
        let entities = EntityManager::new(1);
        let dropped = DroppedItemManager::new();
        let mut bytes =
            encode_session_bundle(b"player", &entities, &dropped, &VillagerManager::new()).unwrap();
        bytes[HEADER_V3] ^= 1;
        assert_eq!(
            decode_session_bundle(&bytes),
            Err(EntitySaveError::ChecksumMismatch)
        );
        let mut bytes =
            encode_session_bundle(b"player", &entities, &dropped, &VillagerManager::new()).unwrap();
        bytes.push(0);
        assert_eq!(
            decode_session_bundle(&bytes),
            Err(EntitySaveError::InvalidLength)
        );
    }
}
