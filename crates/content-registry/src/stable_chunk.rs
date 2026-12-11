//! Stable-key chunk codec for Rustoria base-game worlds.
//!
//! Each chunk stores a sorted content-key dictionary plus compact u16 indices.
//! Runtime block IDs are never persisted, so source registration order cannot
//! silently change the meaning of saved terrain.

#![forbid(unsafe_code)]

use crate::{BlockRegistry, ContentKey, LEGACY_EXTERNAL_BLOCK_ID_START, MAX_CONTENT_KEY_LENGTH};
use rustoria_world::{
    Block, Chunk, ChunkLighting, ChunkPosition, PackedLightArray, SnapshotBuildError, World,
    WorldMetadata, WorldSnapshot, CHUNK_DEPTH, CHUNK_HEIGHT, CHUNK_WIDTH, MAX_SNAPSHOT_CHUNKS,
    MAX_SNAPSHOT_TOTAL_CHUNK_BYTES, PACKED_LIGHT_BYTES,
};
use std::collections::{BTreeMap, BTreeSet};

pub const STABLE_CHUNK_VERSION: u16 = 3;
pub const PREVIOUS_STABLE_CHUNK_VERSION: u16 = 2;
pub const LEGACY_STABLE_CHUNK_VERSION: u16 = 1;
pub const MAX_STABLE_WORLD_SNAPSHOT_CHUNK_BYTES: usize = MAX_SNAPSHOT_TOTAL_CHUNK_BYTES;
pub const STABLE_CHUNK_BLOCK_COUNT: usize = CHUNK_WIDTH * CHUNK_HEIGHT * CHUNK_DEPTH;
const MAGIC: &[u8; 4] = b"RSCK";
const HEADER_SIZE: usize = 4 + 2 + 4 + 4 + 4 + 2;
const CHECKSUM_SIZE: usize = 4;
/// Must match the Rust world codec and Android SAF per-file read/write cap.
pub const MAX_STABLE_CHUNK_SIZE: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StableChunkError {
    InvalidLength,
    InvalidMagic,
    UnsupportedVersion,
    InvalidBlockCount,
    InvalidDictionaryCount,
    InvalidKey,
    InvalidDictionaryOrder,
    InvalidDictionaryIndex,
    UnknownContentKey,
    UnknownBlockId(u16),
    MissingLegacyMapping(u16),
    DuplicateLegacyMapping(u16),
    InvalidChecksum,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StableWorldSnapshotBuildError {
    Snapshot(SnapshotBuildError),
    Chunk {
        position: ChunkPosition,
        error: StableChunkError,
    },
    TotalChunkBytesExceeded {
        found: usize,
        maximum: usize,
    },
}

/// Builds a generation snapshot whose chunk payloads use stable content keys.
pub fn build_stable_world_snapshot(
    metadata: &WorldMetadata,
    world: &World,
    registry: &BlockRegistry,
) -> Result<WorldSnapshot, StableWorldSnapshotBuildError> {
    if world.chunk_count() > MAX_SNAPSHOT_CHUNKS {
        return Err(StableWorldSnapshotBuildError::Snapshot(
            SnapshotBuildError::TooManyChunks {
                found: world.chunk_count(),
                maximum: MAX_SNAPSHOT_CHUNKS,
            },
        ));
    }

    let mut chunks = Vec::with_capacity(world.chunk_count());
    let mut total_chunk_bytes = 0usize;
    for position in world.chunk_positions() {
        let chunk = world
            .get_chunk(position)
            .ok_or(StableWorldSnapshotBuildError::Snapshot(
                SnapshotBuildError::MissingChunk { position },
            ))?;
        let bytes = encode_stable_chunk(chunk, registry)
            .map_err(|error| StableWorldSnapshotBuildError::Chunk { position, error })?;
        total_chunk_bytes = total_chunk_bytes
            .checked_add(bytes.len())
            .filter(|total| *total <= MAX_STABLE_WORLD_SNAPSHOT_CHUNK_BYTES)
            .ok_or(StableWorldSnapshotBuildError::TotalChunkBytesExceeded {
                found: total_chunk_bytes.saturating_add(bytes.len()),
                maximum: MAX_STABLE_WORLD_SNAPSHOT_CHUNK_BYTES,
            })?;
        chunks.push((position, bytes));
    }

    Ok(WorldSnapshot {
        metadata: metadata.to_bytes().to_vec(),
        chunks,
        player: None,
    })
}

/// Encodes a chunk using stable content keys, independent of runtime ID order.
pub fn encode_stable_chunk(
    chunk: &Chunk,
    registry: &BlockRegistry,
) -> Result<Vec<u8>, StableChunkError> {
    encode_stable_chunk_with(chunk, |block| {
        registry
            .key_for(block)
            .cloned()
            .ok_or(StableChunkError::UnknownBlockId(block.0))
    })
}

/// Migrates a legacy numeric-ID chunk using explicit mappings for legacy external-content block IDs.
///
/// Built-in IDs below LEGACY_EXTERNAL_BLOCK_ID_START resolve through their stable built-in
/// registry entries. Legacy external-content IDs never infer meaning from their numeric order.
pub fn encode_legacy_chunk_with_mapping(
    chunk: &Chunk,
    registry: &BlockRegistry,
    legacy_mapping: &[(Block, ContentKey)],
) -> Result<Vec<u8>, StableChunkError> {
    encode_stable_chunk_with(chunk, |block| {
        if block.0 < LEGACY_EXTERNAL_BLOCK_ID_START {
            return registry
                .key_for(block)
                .cloned()
                .ok_or(StableChunkError::UnknownBlockId(block.0));
        }

        let mut matched: Option<&ContentKey> = None;
        for (legacy_id, key) in legacy_mapping {
            if *legacy_id == block {
                if matched.is_some() {
                    return Err(StableChunkError::DuplicateLegacyMapping(block.0));
                }
                matched = Some(key);
            }
        }
        let key = matched.ok_or(StableChunkError::MissingLegacyMapping(block.0))?;
        if registry.get(key).is_none() {
            return Err(StableChunkError::UnknownContentKey);
        }
        Ok(key.clone())
    })
}

fn encode_stable_chunk_with(
    chunk: &Chunk,
    mut resolve_key: impl FnMut(Block) -> Result<ContentKey, StableChunkError>,
) -> Result<Vec<u8>, StableChunkError> {
    let mut unique_keys = BTreeSet::new();

    for y in 0..CHUNK_HEIGHT {
        for z in 0..CHUNK_DEPTH {
            for x in 0..CHUNK_WIDTH {
                let block = chunk
                    .get(x, y, z)
                    .ok_or(StableChunkError::InvalidBlockCount)?;
                unique_keys.insert(resolve_key(block)?);
            }
        }
    }

    if unique_keys.is_empty() || unique_keys.len() > u16::MAX as usize {
        return Err(StableChunkError::InvalidDictionaryCount);
    }

    let indices: BTreeMap<ContentKey, u16> = unique_keys
        .into_iter()
        .enumerate()
        .map(|(index, key)| (key, index as u16))
        .collect();

    let mut bytes = Vec::with_capacity(
        HEADER_SIZE + indices.len() * (1 + 16) + STABLE_CHUNK_BLOCK_COUNT * 2 + CHECKSUM_SIZE,
    );
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&STABLE_CHUNK_VERSION.to_le_bytes());
    bytes.extend_from_slice(&chunk.position().x.to_le_bytes());
    bytes.extend_from_slice(&chunk.position().z.to_le_bytes());
    bytes.extend_from_slice(&(STABLE_CHUNK_BLOCK_COUNT as u32).to_le_bytes());
    bytes.extend_from_slice(&(indices.len() as u16).to_le_bytes());

    for key in indices.keys() {
        let raw = key.as_str().as_bytes();
        if raw.is_empty() || raw.len() > MAX_CONTENT_KEY_LENGTH {
            return Err(StableChunkError::InvalidKey);
        }
        bytes.push(raw.len() as u8);
        bytes.extend_from_slice(raw);
    }

    for y in 0..CHUNK_HEIGHT {
        for z in 0..CHUNK_DEPTH {
            for x in 0..CHUNK_WIDTH {
                let block = chunk
                    .get(x, y, z)
                    .ok_or(StableChunkError::InvalidBlockCount)?;
                let key = resolve_key(block)?;
                let index = indices
                    .get(&key)
                    .copied()
                    .ok_or(StableChunkError::InvalidDictionaryIndex)?;
                bytes.extend_from_slice(&index.to_le_bytes());
            }
        }
    }

    bytes.extend_from_slice(chunk.lighting().sky().as_bytes());
    bytes.extend_from_slice(chunk.lighting().block().as_bytes());
    bytes.push(u8::from(chunk.lighting_is_valid()));

    let checksum = checksum32(&bytes);
    bytes.extend_from_slice(&checksum.to_le_bytes());
    if bytes.len() > MAX_STABLE_CHUNK_SIZE {
        return Err(StableChunkError::InvalidLength);
    }
    Ok(bytes)
}

/// Decodes a stable-key chunk against the active registry.
///
/// Unknown keys fail closed; no numeric-ID fallback or substitution is used.
pub fn decode_stable_chunk(
    bytes: &[u8],
    registry: &BlockRegistry,
) -> Result<Chunk, StableChunkError> {
    if bytes.len() < HEADER_SIZE + 1 + STABLE_CHUNK_BLOCK_COUNT * 2 + CHECKSUM_SIZE
        || bytes.len() > MAX_STABLE_CHUNK_SIZE
    {
        return Err(StableChunkError::InvalidLength);
    }
    if &bytes[..4] != MAGIC {
        return Err(StableChunkError::InvalidMagic);
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version != STABLE_CHUNK_VERSION
        && version != PREVIOUS_STABLE_CHUNK_VERSION
        && version != LEGACY_STABLE_CHUNK_VERSION
    {
        return Err(StableChunkError::UnsupportedVersion);
    }

    let position = ChunkPosition {
        x: i32::from_le_bytes(
            bytes[6..10]
                .try_into()
                .map_err(|_| StableChunkError::InvalidLength)?,
        ),
        z: i32::from_le_bytes(
            bytes[10..14]
                .try_into()
                .map_err(|_| StableChunkError::InvalidLength)?,
        ),
    };
    let block_count = u32::from_le_bytes(
        bytes[14..18]
            .try_into()
            .map_err(|_| StableChunkError::InvalidLength)?,
    ) as usize;
    if block_count != STABLE_CHUNK_BLOCK_COUNT {
        return Err(StableChunkError::InvalidBlockCount);
    }
    let dictionary_count = u16::from_le_bytes([bytes[18], bytes[19]]) as usize;
    if dictionary_count == 0 || dictionary_count > STABLE_CHUNK_BLOCK_COUNT {
        return Err(StableChunkError::InvalidDictionaryCount);
    }

    let payload_end = bytes.len() - CHECKSUM_SIZE;
    let stored_checksum = u32::from_le_bytes(
        bytes[payload_end..]
            .try_into()
            .map_err(|_| StableChunkError::InvalidLength)?,
    );
    if checksum32(&bytes[..payload_end]) != stored_checksum {
        return Err(StableChunkError::InvalidChecksum);
    }

    let mut cursor = HEADER_SIZE;
    let mut dictionary = Vec::with_capacity(dictionary_count);
    let mut previous: Option<ContentKey> = None;
    for _ in 0..dictionary_count {
        let key_len = *bytes.get(cursor).ok_or(StableChunkError::InvalidLength)? as usize;
        cursor += 1;
        if key_len == 0
            || key_len > MAX_CONTENT_KEY_LENGTH
            || cursor
                .checked_add(key_len)
                .map_or(true, |end| end > payload_end)
        {
            return Err(StableChunkError::InvalidKey);
        }
        let raw = std::str::from_utf8(&bytes[cursor..cursor + key_len])
            .map_err(|_| StableChunkError::InvalidKey)?;
        cursor += key_len;
        let key = ContentKey::new(raw.to_owned()).map_err(|_| StableChunkError::InvalidKey)?;
        if previous.as_ref().is_some_and(|prior| prior >= &key) {
            return Err(StableChunkError::InvalidDictionaryOrder);
        }
        if registry.get(&key).is_none() {
            return Err(StableChunkError::UnknownContentKey);
        }
        previous = Some(key.clone());
        dictionary.push(key);
    }

    let expected_indices_size = block_count
        .checked_mul(2)
        .ok_or(StableChunkError::InvalidLength)?;
    let light_bytes = if version >= PREVIOUS_STABLE_CHUNK_VERSION {
        PACKED_LIGHT_BYTES * 2
    } else {
        0
    };
    let validity_bytes = usize::from(version == STABLE_CHUNK_VERSION);
    if cursor
        .checked_add(expected_indices_size)
        .and_then(|end| end.checked_add(light_bytes))
        .and_then(|end| end.checked_add(validity_bytes))
        != Some(payload_end)
    {
        return Err(StableChunkError::InvalidLength);
    }

    let mut blocks = Vec::with_capacity(STABLE_CHUNK_BLOCK_COUNT);
    let indices_end = cursor + expected_indices_size;
    for pair in bytes[cursor..indices_end].chunks_exact(2) {
        let index = u16::from_le_bytes([pair[0], pair[1]]) as usize;
        let key = dictionary
            .get(index)
            .ok_or(StableChunkError::InvalidDictionaryIndex)?;
        let definition = registry
            .get(key)
            .ok_or(StableChunkError::UnknownContentKey)?;
        blocks.push(definition.runtime_id);
    }

    let has_light_channels = version >= PREVIOUS_STABLE_CHUNK_VERSION;
    let lighting = if has_light_channels {
        let sky_end = indices_end + PACKED_LIGHT_BYTES;
        let block_end = sky_end + PACKED_LIGHT_BYTES;
        let sky = PackedLightArray::from_bytes(bytes[indices_end..sky_end].to_vec())
            .map_err(|_| StableChunkError::InvalidLength)?;
        let block = PackedLightArray::from_bytes(bytes[sky_end..block_end].to_vec())
            .map_err(|_| StableChunkError::InvalidLength)?;
        ChunkLighting::from_channels(sky, block)
    } else {
        ChunkLighting::default()
    };
    let lighting_valid = if version == STABLE_CHUNK_VERSION {
        let marker = bytes[payload_end - 1];
        if marker > 1 {
            return Err(StableChunkError::InvalidLength);
        }
        marker == 1
    } else {
        false
    };
    Chunk::from_blocks_with_lighting_validity(position, blocks, lighting, lighting_valid)
        .ok_or(StableChunkError::InvalidBlockCount)
}

fn checksum32(bytes: &[u8]) -> u32 {
    let mut hash = 0x811c9dc5u32;
    for byte in bytes {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(0x01000193);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_world::Block;

    fn registry_with_builtin_content(order: &[&str]) -> BlockRegistry {
        let mut registry = BlockRegistry::new();
        for name in order {
            let id = match *name {
                "ruby" => 12,
                "sapphire" => 13,
                _ => unreachable!(),
            };
            registry
                .register_builtin_block(
                    ContentKey::new(format!("rustoria:{name}")).unwrap(),
                    Block(id),
                    true,
                    true,
                    0,
                )
                .unwrap();
        }
        registry
    }

    #[test]
    fn stable_codec_caps_match_world_transaction_and_android_storage_limits() {
        assert_eq!(MAX_STABLE_CHUNK_SIZE, 2 * 1024 * 1024);
        assert_eq!(
            MAX_STABLE_WORLD_SNAPSHOT_CHUNK_BYTES,
            rustoria_world::MAX_SNAPSHOT_TOTAL_CHUNK_BYTES
        );
        assert_eq!(
            MAX_STABLE_CHUNK_SIZE,
            rustoria_world::chunk_codec::MAX_STABLE_CHUNK_ENCODED_SIZE
        );
    }

    #[test]
    fn legacy_stable_v1_chunk_migrates_with_empty_light_channels_and_invalid_lighting() {
        let registry = BlockRegistry::new();
        let chunk = Chunk::new(ChunkPosition::default());
        let mut bytes = encode_stable_chunk(&chunk, &registry).unwrap();
        bytes.truncate(bytes.len() - PACKED_LIGHT_BYTES * 2 - 1 - CHECKSUM_SIZE);
        bytes[4..6].copy_from_slice(&LEGACY_STABLE_CHUNK_VERSION.to_le_bytes());
        let checksum = checksum32(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        let decoded = decode_stable_chunk(&bytes, &registry).unwrap();
        assert_eq!(decoded.lighting().sky().get(0), Some(0));
        assert_eq!(decoded.lighting().block().get(0), Some(0));
        assert!(!decoded.lighting_is_valid());
        assert!(!decoded.is_dirty());
    }

    #[test]
    fn stable_chunk_v2_round_trip_preserves_both_light_channels() {
        let registry = BlockRegistry::new();
        let mut chunk = Chunk::new(ChunkPosition { x: -11, z: 4 });
        chunk.lighting_mut().sky_mut().set(123, 15);
        chunk.lighting_mut().block_mut().set(123, 9);
        let bytes = encode_stable_chunk(&chunk, &registry).unwrap();
        assert_eq!(
            u16::from_le_bytes([bytes[4], bytes[5]]),
            STABLE_CHUNK_VERSION
        );
        let decoded = decode_stable_chunk(&bytes, &registry).unwrap();
        assert_eq!(decoded.lighting().sky().get(123), Some(15));
        assert_eq!(decoded.lighting().block().get(123), Some(9));
        assert!(decoded.lighting_is_valid());
        assert!(!decoded.is_dirty());
    }

    #[test]
    fn stable_v2_light_channels_migrate_as_uninitialized() {
        let registry = BlockRegistry::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        chunk.lighting_mut().sky_mut().set(7, 14);
        let mut bytes = encode_stable_chunk(&chunk, &registry).unwrap();
        bytes.remove(bytes.len() - CHECKSUM_SIZE - 1);
        bytes[4..6].copy_from_slice(&PREVIOUS_STABLE_CHUNK_VERSION.to_le_bytes());
        let checksum = checksum32(&bytes[..bytes.len() - CHECKSUM_SIZE]);
        let checksum_start = bytes.len() - CHECKSUM_SIZE;
        bytes[checksum_start..].copy_from_slice(&checksum.to_le_bytes());
        let decoded = decode_stable_chunk(&bytes, &registry).unwrap();
        assert_eq!(decoded.lighting().sky().get(7), Some(14));
        assert!(!decoded.lighting_is_valid());
    }

    #[test]
    fn stable_world_snapshot_uses_stable_chunk_envelopes() {
        let registry = BlockRegistry::new();
        let metadata = WorldMetadata::default_for_seed(91);
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition { x: -2, z: 5 }));

        let snapshot = build_stable_world_snapshot(&metadata, &world, &registry).unwrap();
        assert_eq!(snapshot.metadata, metadata.to_bytes().to_vec());
        assert_eq!(snapshot.chunks.len(), 1);
        assert!(snapshot.chunks[0].1.starts_with(MAGIC));
    }

    #[test]
    fn stable_chunk_round_trip_preserves_world_position_and_builtin_content() {
        let registry = registry_with_builtin_content(&["ruby", "sapphire"]);
        let ruby = registry
            .get(&ContentKey::new("rustoria:ruby").unwrap())
            .unwrap()
            .runtime_id;
        let mut chunk = Chunk::new(ChunkPosition { x: -7, z: 12 });
        chunk.set(0, 0, 0, Block::BEDROCK);
        chunk.set(2, 10, 3, ruby);

        let bytes = encode_stable_chunk(&chunk, &registry).unwrap();
        let decoded = decode_stable_chunk(&bytes, &registry).unwrap();
        assert_eq!(decoded.position(), chunk.position());
        assert_eq!(decoded.get(0, 0, 0), Some(Block::BEDROCK));
        assert_eq!(decoded.get(2, 10, 3), Some(ruby));
        assert!(!decoded.is_dirty());
    }

    #[test]
    fn stable_chunk_bytes_do_not_depend_on_content_registration_order() {
        let first_registry = registry_with_builtin_content(&["ruby", "sapphire"]);
        let second_registry = registry_with_builtin_content(&["sapphire", "ruby"]);
        let ruby_key = ContentKey::new("rustoria:ruby").unwrap();
        let sapphire_key = ContentKey::new("rustoria:sapphire").unwrap();
        let first_ruby = first_registry.get(&ruby_key).unwrap().runtime_id;
        let first_sapphire = first_registry.get(&sapphire_key).unwrap().runtime_id;
        let second_ruby = second_registry.get(&ruby_key).unwrap().runtime_id;
        let second_sapphire = second_registry.get(&sapphire_key).unwrap().runtime_id;

        let mut first = Chunk::new(ChunkPosition { x: 3, z: -4 });
        first.set(1, 5, 2, first_ruby);
        first.set(8, 9, 7, first_sapphire);
        let mut second = Chunk::new(ChunkPosition { x: 3, z: -4 });
        second.set(1, 5, 2, second_ruby);
        second.set(8, 9, 7, second_sapphire);

        assert_eq!(
            encode_stable_chunk(&first, &first_registry).unwrap(),
            encode_stable_chunk(&second, &second_registry).unwrap()
        );
    }

    #[test]
    fn stable_chunk_rejects_unknown_runtime_ids_and_content_keys() {
        let source_registry = registry_with_builtin_content(&["ruby"]);
        let mut chunk = Chunk::new(ChunkPosition::default());
        chunk.set(0, 0, 0, Block(60_000));
        assert_eq!(
            encode_stable_chunk(&chunk, &source_registry),
            Err(StableChunkError::UnknownBlockId(60_000))
        );

        let ruby = source_registry
            .get(&ContentKey::new("rustoria:ruby").unwrap())
            .unwrap()
            .runtime_id;
        chunk.set(0, 0, 0, ruby);
        let bytes = encode_stable_chunk(&chunk, &source_registry).unwrap();
        assert!(matches!(
            decode_stable_chunk(&bytes, &BlockRegistry::new()),
            Err(StableChunkError::UnknownContentKey)
        ));
    }

    #[test]
    fn stable_chunk_rejects_corrupt_checksum() {
        let registry = BlockRegistry::new();
        let chunk = Chunk::new(ChunkPosition::default());
        let mut bytes = encode_stable_chunk(&chunk, &registry).unwrap();
        bytes[HEADER_SIZE] ^= 1;
        assert!(matches!(
            decode_stable_chunk(&bytes, &registry),
            Err(StableChunkError::InvalidChecksum)
        ));
    }
}
