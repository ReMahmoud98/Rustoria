//! Backward-compatible envelope joining player and creature state in one manifest payload.
//!
//! Older player-only snapshots remain readable. New snapshots are committed and
//! digest-verified by the existing world-generation transaction as one unit.

use crate::{EntityManager, EntitySaveError};

const MAGIC: [u8; 4] = *b"RSGS";
const VERSION: u16 = 1;
const HEADER: usize = 16;
const TRAILER: usize = 8;
pub const MAX_PLAYER_BYTES: usize = 4096;
pub const MAX_ENTITY_BYTES: usize = 32 + 64 * 40 + 8;

/// Packages a legacy-compatible player payload and the bounded entity codec.
pub fn encode_session_bundle(
    player: &[u8],
    entities: &EntityManager,
) -> Result<Vec<u8>, EntitySaveError> {
    if player.is_empty() || player.len() > MAX_PLAYER_BYTES {
        return Err(EntitySaveError::InvalidLength);
    }
    let entity_bytes = entities.encode_save()?;
    if entity_bytes.len() > MAX_ENTITY_BYTES {
        return Err(EntitySaveError::InvalidLength);
    }
    let player_len = u32::try_from(player.len()).map_err(|_| EntitySaveError::InvalidLength)?;
    let entity_len =
        u32::try_from(entity_bytes.len()).map_err(|_| EntitySaveError::InvalidLength)?;
    let mut bytes = Vec::with_capacity(HEADER + player.len() + entity_bytes.len() + TRAILER);
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&VERSION.to_le_bytes());
    bytes.extend_from_slice(&0_u16.to_le_bytes());
    bytes.extend_from_slice(&player_len.to_le_bytes());
    bytes.extend_from_slice(&entity_len.to_le_bytes());
    bytes.extend_from_slice(player);
    bytes.extend_from_slice(&entity_bytes);
    bytes.extend_from_slice(&digest64(&bytes).to_le_bytes());
    Ok(bytes)
}

/// Unwraps a bundled snapshot, or returns a legacy player-only payload unchanged.
pub fn decode_session_bundle(bytes: &[u8]) -> Result<(Vec<u8>, Option<Vec<u8>>), EntitySaveError> {
    if bytes.get(..4) != Some(&MAGIC[..]) {
        return Ok((bytes.to_vec(), None));
    }
    if bytes.len() < HEADER + TRAILER || read_u16(bytes, 4) != VERSION || read_u16(bytes, 6) != 0 {
        return Err(EntitySaveError::InvalidHeader);
    }
    let player_len = read_u32(bytes, 8) as usize;
    let entity_len = read_u32(bytes, 12) as usize;
    if player_len == 0
        || player_len > MAX_PLAYER_BYTES
        || entity_len == 0
        || entity_len > MAX_ENTITY_BYTES
    {
        return Err(EntitySaveError::InvalidLength);
    }
    let expected = HEADER
        .checked_add(player_len)
        .and_then(|size| size.checked_add(entity_len))
        .and_then(|size| size.checked_add(TRAILER))
        .ok_or(EntitySaveError::InvalidLength)?;
    if bytes.len() != expected {
        return Err(EntitySaveError::InvalidLength);
    }
    let checksum_offset = bytes.len() - TRAILER;
    if read_u64(bytes, checksum_offset) != digest64(&bytes[..checksum_offset]) {
        return Err(EntitySaveError::ChecksumMismatch);
    }
    let player_end = HEADER + player_len;
    Ok((
        bytes[HEADER..player_end].to_vec(),
        Some(bytes[player_end..checksum_offset].to_vec()),
    ))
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
    fn bundle_round_trip_keeps_player_and_entities_together() {
        let mut entities = EntityManager::new(42);
        entities
            .spawn(EntityKind::Cow, Vec3::new(2.0, 3.0, 4.0))
            .unwrap();
        let encoded = encode_session_bundle(b"player-save", &entities).unwrap();
        let (player, entity_bytes) = decode_session_bundle(&encoded).unwrap();
        assert_eq!(player, b"player-save");
        let restored = EntityManager::decode_save(&entity_bytes.unwrap()).unwrap();
        assert_eq!(restored.snapshots().count(), 1);
        assert_eq!(restored.snapshots().next().unwrap().kind, EntityKind::Cow);
    }

    #[test]
    fn legacy_player_payload_remains_unchanged() {
        assert_eq!(
            decode_session_bundle(b"RPLY-old-save").unwrap(),
            (b"RPLY-old-save".to_vec(), None)
        );
    }

    #[test]
    fn bundle_checksum_rejects_corruption() {
        let entities = EntityManager::new(7);
        let mut encoded = encode_session_bundle(b"player-save", &entities).unwrap();
        encoded[HEADER] ^= 1;
        assert_eq!(
            decode_session_bundle(&encoded),
            Err(EntitySaveError::ChecksumMismatch)
        );
    }
}
