//! Versioned inventory for a committed world snapshot.
//!
//! The manifest is a deterministic integrity index, not a transaction by itself.
//! A storage coordinator must write and verify every referenced file before
//! atomically publishing a newer manifest generation. Chunk digests use FNV-1a
//! for accidental-corruption detection; they are not cryptographic signatures.

use crate::ChunkPosition;

pub const WORLD_MANIFEST_VERSION: u16 = 2;
pub const WORLD_MANIFEST_V1_VERSION: u16 = 1;
pub const WORLD_MANIFEST_V1_HEADER_SIZE: usize = 28;
pub const WORLD_MANIFEST_HEADER_SIZE: usize = 36;
pub const MAX_PLAYER_SNAPSHOT_SIZE: usize = 16 * 1024;
pub const WORLD_MANIFEST_ENTRY_SIZE: usize = 16;
pub const WORLD_MANIFEST_TRAILER_SIZE: usize = 8;
pub const MAX_MANIFEST_CHUNKS: usize = 65_536;
pub const MAX_WORLD_GENERATION: u64 = i64::MAX as u64;

const MAGIC: [u8; 4] = *b"RSTM";

/// One chunk expected in a committed world generation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManifestChunkEntry {
    pub position: ChunkPosition,
    pub digest: u64,
}

impl ManifestChunkEntry {
    pub fn from_bytes(position: ChunkPosition, bytes: &[u8]) -> Self {
        Self {
            position,
            digest: digest64(bytes),
        }
    }

    pub fn matches_bytes(self, bytes: &[u8]) -> bool {
        self.digest == digest64(bytes)
    }
}

/// A deterministic inventory of the chunk files belonging to one save generation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldManifest {
    version: u16,
    generation: u64,
    metadata_digest: u64,
    player_digest: Option<u64>,
    chunks: Vec<ManifestChunkEntry>,
}

impl WorldManifest {
    /// Creates a manifest and sorts its chunk inventory into stable coordinate order.
    pub fn new(
        generation: u64,
        metadata_bytes: &[u8],
        mut chunks: Vec<ManifestChunkEntry>,
    ) -> Result<Self, WorldManifestError> {
        if generation == 0 {
            return Err(WorldManifestError::InvalidGeneration);
        }
        if generation > MAX_WORLD_GENERATION {
            return Err(WorldManifestError::GenerationOutOfRange { found: generation });
        }
        if chunks.len() > MAX_MANIFEST_CHUNKS {
            return Err(WorldManifestError::TooManyChunks {
                found: chunks.len(),
                maximum: MAX_MANIFEST_CHUNKS,
            });
        }

        chunks.sort_unstable_by_key(|entry| (entry.position.x, entry.position.z));
        for pair in chunks.windows(2) {
            if pair[0].position == pair[1].position {
                return Err(WorldManifestError::DuplicateChunk {
                    position: pair[0].position,
                });
            }
        }

        Ok(Self {
            version: WORLD_MANIFEST_V1_VERSION,
            generation,
            metadata_digest: digest64(metadata_bytes),
            player_digest: None,
            chunks,
        })
    }

    /// Creates a v2 world-only manifest with an explicit absent-player flag.
    pub fn new_v2_without_player(
        generation: u64,
        metadata_bytes: &[u8],
        chunks: Vec<ManifestChunkEntry>,
    ) -> Result<Self, WorldManifestError> {
        let mut manifest = Self::new(generation, metadata_bytes, chunks)?;
        manifest.version = WORLD_MANIFEST_VERSION;
        Ok(manifest)
    }

    /// Creates a v2 manifest that authenticates the player snapshot in the same generation.
    pub fn new_with_player(
        generation: u64,
        metadata_bytes: &[u8],
        player_bytes: &[u8],
        chunks: Vec<ManifestChunkEntry>,
    ) -> Result<Self, WorldManifestError> {
        if player_bytes.is_empty() || player_bytes.len() > MAX_PLAYER_SNAPSHOT_SIZE {
            return Err(WorldManifestError::InvalidPlayerSnapshotLength {
                found: player_bytes.len(),
                maximum: MAX_PLAYER_SNAPSHOT_SIZE,
            });
        }
        let mut manifest = Self::new(generation, metadata_bytes, chunks)?;
        manifest.version = WORLD_MANIFEST_VERSION;
        manifest.player_digest = Some(digest64(player_bytes));
        Ok(manifest)
    }

    pub const fn version(&self) -> u16 {
        self.version
    }

    pub const fn player_digest(&self) -> Option<u64> {
        self.player_digest
    }

    pub fn validate_player(&self, bytes: &[u8]) -> Result<(), WorldManifestError> {
        if bytes.is_empty() || bytes.len() > MAX_PLAYER_SNAPSHOT_SIZE {
            return Err(WorldManifestError::InvalidPlayerSnapshotLength {
                found: bytes.len(),
                maximum: MAX_PLAYER_SNAPSHOT_SIZE,
            });
        }
        match self.player_digest {
            Some(expected) if expected == digest64(bytes) => Ok(()),
            Some(_) => Err(WorldManifestError::PlayerDigestMismatch),
            None => Err(WorldManifestError::PlayerSnapshotAbsent),
        }
    }

    pub const fn generation(&self) -> u64 {
        self.generation
    }

    pub const fn metadata_digest(&self) -> u64 {
        self.metadata_digest
    }

    pub fn chunks(&self) -> &[ManifestChunkEntry] {
        &self.chunks
    }

    pub fn matches_metadata(&self, bytes: &[u8]) -> bool {
        self.metadata_digest == digest64(bytes)
    }

    pub fn validate_metadata(&self, bytes: &[u8]) -> Result<(), WorldManifestError> {
        if self.matches_metadata(bytes) {
            Ok(())
        } else {
            Err(WorldManifestError::MetadataDigestMismatch)
        }
    }

    pub fn validate_chunk(
        &self,
        position: ChunkPosition,
        bytes: &[u8],
    ) -> Result<(), WorldManifestError> {
        let entry = self
            .chunks
            .binary_search_by_key(&(position.x, position.z), |item| {
                (item.position.x, item.position.z)
            })
            .ok()
            .map(|index| self.chunks[index])
            .ok_or(WorldManifestError::UnexpectedChunk { position })?;

        if !entry.matches_bytes(bytes) {
            return Err(WorldManifestError::ChunkDigestMismatch { position });
        }
        Ok(())
    }

    /// Encodes the header, sorted entries, and a trailing digest of the whole record.
    pub fn to_bytes(&self) -> Vec<u8> {
        let header_size = if self.version == WORLD_MANIFEST_VERSION {
            WORLD_MANIFEST_HEADER_SIZE
        } else {
            WORLD_MANIFEST_V1_HEADER_SIZE
        };
        let mut bytes = Vec::with_capacity(
            header_size
                + self.chunks.len() * WORLD_MANIFEST_ENTRY_SIZE
                + WORLD_MANIFEST_TRAILER_SIZE,
        );
        bytes.extend_from_slice(&MAGIC);
        bytes.extend_from_slice(&self.version.to_le_bytes());
        bytes.extend_from_slice(
            &(if self.player_digest.is_some() {
                1_u16
            } else {
                0_u16
            })
            .to_le_bytes(),
        );
        bytes.extend_from_slice(&self.generation.to_le_bytes());
        bytes.extend_from_slice(&self.metadata_digest.to_le_bytes());
        bytes.extend_from_slice(&(self.chunks.len() as u32).to_le_bytes());
        if self.version == WORLD_MANIFEST_VERSION {
            bytes.extend_from_slice(&self.player_digest.unwrap_or(0).to_le_bytes());
        }

        for entry in &self.chunks {
            bytes.extend_from_slice(&entry.position.x.to_le_bytes());
            bytes.extend_from_slice(&entry.position.z.to_le_bytes());
            bytes.extend_from_slice(&entry.digest.to_le_bytes());
        }

        let record_digest = digest64(&bytes);
        bytes.extend_from_slice(&record_digest.to_le_bytes());
        bytes
    }

    /// Decodes a bounded manifest and rejects corrupt, unordered, or duplicate entries.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, WorldManifestError> {
        if bytes.len() < WORLD_MANIFEST_V1_HEADER_SIZE + WORLD_MANIFEST_TRAILER_SIZE {
            return Err(WorldManifestError::InvalidLength);
        }
        if bytes[0..4] != MAGIC {
            return Err(WorldManifestError::InvalidMagic);
        }

        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if version != WORLD_MANIFEST_V1_VERSION && version != WORLD_MANIFEST_VERSION {
            return Err(WorldManifestError::UnsupportedVersion { found: version });
        }
        let flags = u16::from_le_bytes([bytes[6], bytes[7]]);
        if (version == WORLD_MANIFEST_V1_VERSION && flags != 0)
            || (version == WORLD_MANIFEST_VERSION && flags > 1)
        {
            return Err(WorldManifestError::UnsupportedFlags { found: flags });
        }
        let header_size = if version == WORLD_MANIFEST_V1_VERSION {
            WORLD_MANIFEST_V1_HEADER_SIZE
        } else {
            WORLD_MANIFEST_HEADER_SIZE
        };
        if bytes.len() < header_size + WORLD_MANIFEST_TRAILER_SIZE {
            return Err(WorldManifestError::InvalidLength);
        }

        let generation = read_u64(bytes, 8);
        if generation == 0 {
            return Err(WorldManifestError::InvalidGeneration);
        }
        if generation > MAX_WORLD_GENERATION {
            return Err(WorldManifestError::GenerationOutOfRange { found: generation });
        }
        let metadata_digest = read_u64(bytes, 16);
        let count = read_u32(bytes, 24) as usize;
        let player_digest = if version == WORLD_MANIFEST_VERSION && flags == 1 {
            Some(read_u64(bytes, 28))
        } else {
            None
        };
        if version == WORLD_MANIFEST_VERSION && flags == 0 && read_u64(bytes, 28) != 0 {
            return Err(WorldManifestError::UnsupportedFlags { found: flags });
        }
        if count > MAX_MANIFEST_CHUNKS {
            return Err(WorldManifestError::TooManyChunks {
                found: count,
                maximum: MAX_MANIFEST_CHUNKS,
            });
        }

        let expected_length = header_size
            .checked_add(
                count
                    .checked_mul(WORLD_MANIFEST_ENTRY_SIZE)
                    .ok_or(WorldManifestError::InvalidLength)?,
            )
            .and_then(|length| length.checked_add(WORLD_MANIFEST_TRAILER_SIZE))
            .ok_or(WorldManifestError::InvalidLength)?;
        if bytes.len() != expected_length {
            return Err(WorldManifestError::InvalidLength);
        }

        let trailer_offset = bytes.len() - WORLD_MANIFEST_TRAILER_SIZE;
        if read_u64(bytes, trailer_offset) != digest64(&bytes[..trailer_offset]) {
            return Err(WorldManifestError::RecordDigestMismatch);
        }

        let mut chunks = Vec::with_capacity(count);
        let mut offset = header_size;
        let mut previous: Option<ChunkPosition> = None;
        for _ in 0..count {
            let position = ChunkPosition {
                x: read_i32(bytes, offset),
                z: read_i32(bytes, offset + 4),
            };
            let digest = read_u64(bytes, offset + 8);
            if let Some(previous) = previous {
                if (position.x, position.z) <= (previous.x, previous.z) {
                    return Err(if position == previous {
                        WorldManifestError::DuplicateChunk { position }
                    } else {
                        WorldManifestError::UnsortedChunks
                    });
                }
            }
            chunks.push(ManifestChunkEntry { position, digest });
            previous = Some(position);
            offset += WORLD_MANIFEST_ENTRY_SIZE;
        }

        Ok(Self {
            version,
            generation,
            metadata_digest,
            player_digest,
            chunks,
        })
    }
}

/// Errors produced while validating or decoding a world manifest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorldManifestError {
    InvalidLength,
    InvalidMagic,
    UnsupportedVersion { found: u16 },
    UnsupportedFlags { found: u16 },
    InvalidGeneration,
    GenerationOutOfRange { found: u64 },
    TooManyChunks { found: usize, maximum: usize },
    DuplicateChunk { position: ChunkPosition },
    UnsortedChunks,
    RecordDigestMismatch,
    MetadataDigestMismatch,
    UnexpectedChunk { position: ChunkPosition },
    ChunkDigestMismatch { position: ChunkPosition },
    InvalidPlayerSnapshotLength { found: usize, maximum: usize },
    PlayerSnapshotAbsent,
    PlayerDigestMismatch,
}

fn digest64(bytes: &[u8]) -> u64 {
    let mut digest = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        digest ^= u64::from(*byte);
        digest = digest.wrapping_mul(0x0000_0100_0000_01B3);
    }
    digest
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn read_i32(bytes: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn read_u64(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
        bytes[offset + 4],
        bytes[offset + 5],
        bytes[offset + 6],
        bytes[offset + 7],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn position(x: i32, z: i32) -> ChunkPosition {
        ChunkPosition { x, z }
    }

    #[test]
    fn manifest_round_trips_in_stable_coordinate_order() {
        let manifest = WorldManifest::new(
            7,
            b"metadata-v1",
            vec![
                ManifestChunkEntry::from_bytes(position(2, -1), b"east"),
                ManifestChunkEntry::from_bytes(position(-3, 4), b"west"),
            ],
        )
        .unwrap();

        let decoded = WorldManifest::from_bytes(&manifest.to_bytes()).unwrap();
        assert_eq!(decoded, manifest);
        assert_eq!(decoded.generation(), 7);
        assert_eq!(decoded.chunks()[0].position, position(-3, 4));
        assert_eq!(decoded.chunks()[1].position, position(2, -1));
    }

    #[test]
    fn validates_metadata_and_each_chunk_payload() {
        let chunk = b"chunk-payload";
        let chunk_position = position(-1, 8);
        let manifest = WorldManifest::new(
            1,
            b"world-metadata",
            vec![ManifestChunkEntry::from_bytes(chunk_position, chunk)],
        )
        .unwrap();

        assert!(manifest.matches_metadata(b"world-metadata"));
        assert_eq!(
            manifest.validate_metadata(b"changed-metadata"),
            Err(WorldManifestError::MetadataDigestMismatch)
        );
        assert_eq!(manifest.validate_chunk(chunk_position, chunk), Ok(()));
        assert_eq!(
            manifest.validate_chunk(chunk_position, b"corrupted"),
            Err(WorldManifestError::ChunkDigestMismatch {
                position: chunk_position
            })
        );
        assert_eq!(
            manifest.validate_chunk(position(9, 9), chunk),
            Err(WorldManifestError::UnexpectedChunk {
                position: position(9, 9)
            })
        );
    }

    #[test]
    fn rejects_duplicate_entries_and_zero_generation() {
        assert_eq!(
            WorldManifest::new(
                1,
                b"metadata",
                vec![
                    ManifestChunkEntry::from_bytes(position(1, 2), b"a"),
                    ManifestChunkEntry::from_bytes(position(1, 2), b"b"),
                ],
            ),
            Err(WorldManifestError::DuplicateChunk {
                position: position(1, 2)
            })
        );
        assert_eq!(
            WorldManifest::new(0, b"metadata", Vec::new()),
            Err(WorldManifestError::InvalidGeneration)
        );
    }

    #[test]
    fn rejects_truncated_extended_and_corrupted_records() {
        let manifest = WorldManifest::new(3, b"metadata", Vec::new()).unwrap();
        let bytes = manifest.to_bytes();

        assert_eq!(
            WorldManifest::from_bytes(&bytes[..bytes.len() - 1]),
            Err(WorldManifestError::InvalidLength)
        );
        let mut extended = bytes.clone();
        extended.push(0);
        assert_eq!(
            WorldManifest::from_bytes(&extended),
            Err(WorldManifestError::InvalidLength)
        );
        let mut corrupted = bytes;
        corrupted[8] ^= 1;
        assert_eq!(
            WorldManifest::from_bytes(&corrupted),
            Err(WorldManifestError::RecordDigestMismatch)
        );
    }

    #[test]
    fn rejects_manifest_inventory_over_limit_before_allocating_entries() {
        let mut bytes = WorldManifest::new(1, b"metadata", Vec::new())
            .unwrap()
            .to_bytes();
        bytes[24..28].copy_from_slice(&((MAX_MANIFEST_CHUNKS as u32) + 1).to_le_bytes());
        let trailer = bytes.len() - WORLD_MANIFEST_TRAILER_SIZE;
        let digest = digest64(&bytes[..trailer]);
        bytes[trailer..].copy_from_slice(&digest.to_le_bytes());

        assert_eq!(
            WorldManifest::from_bytes(&bytes),
            Err(WorldManifestError::TooManyChunks {
                found: MAX_MANIFEST_CHUNKS + 1,
                maximum: MAX_MANIFEST_CHUNKS,
            })
        );
    }

    #[test]
    fn rejects_generation_ids_outside_signed_android_storage_range() {
        let generation = MAX_WORLD_GENERATION + 1;
        let metadata = b"metadata";
        assert_eq!(
            WorldManifest::new(generation, metadata, Vec::new()),
            Err(WorldManifestError::GenerationOutOfRange { found: generation })
        );

        let mut bytes = WorldManifest::new(1, metadata, Vec::new())
            .unwrap()
            .to_bytes();
        bytes[8..16].copy_from_slice(&generation.to_le_bytes());
        let trailer = bytes.len() - WORLD_MANIFEST_TRAILER_SIZE;
        let digest = digest64(&bytes[..trailer]);
        bytes[trailer..].copy_from_slice(&digest.to_le_bytes());
        assert_eq!(
            WorldManifest::from_bytes(&bytes),
            Err(WorldManifestError::GenerationOutOfRange { found: generation })
        );
    }

    #[test]
    fn rejects_unknown_header_values_and_unsorted_entries() {
        let manifest = WorldManifest::new(
            2,
            b"metadata",
            vec![
                ManifestChunkEntry::from_bytes(position(-1, 0), b"a"),
                ManifestChunkEntry::from_bytes(position(1, 0), b"b"),
            ],
        )
        .unwrap();

        let mut unknown_version = manifest.to_bytes();
        unknown_version[4..6].copy_from_slice(&99_u16.to_le_bytes());
        let trailer = unknown_version.len() - WORLD_MANIFEST_TRAILER_SIZE;
        let digest = digest64(&unknown_version[..trailer]);
        unknown_version[trailer..].copy_from_slice(&digest.to_le_bytes());
        assert_eq!(
            WorldManifest::from_bytes(&unknown_version),
            Err(WorldManifestError::UnsupportedVersion { found: 99 })
        );

        let mut unknown_flags = manifest.to_bytes();
        unknown_flags[6] = 1;
        let trailer = unknown_flags.len() - WORLD_MANIFEST_TRAILER_SIZE;
        let digest = digest64(&unknown_flags[..trailer]);
        unknown_flags[trailer..].copy_from_slice(&digest.to_le_bytes());
        assert_eq!(
            WorldManifest::from_bytes(&unknown_flags),
            Err(WorldManifestError::UnsupportedFlags { found: 1 })
        );

        let mut unsorted = manifest.to_bytes();
        let first = WORLD_MANIFEST_V1_HEADER_SIZE;
        let second = first + WORLD_MANIFEST_ENTRY_SIZE;
        for index in 0..WORLD_MANIFEST_ENTRY_SIZE {
            unsorted.swap(first + index, second + index);
        }
        let trailer = unsorted.len() - WORLD_MANIFEST_TRAILER_SIZE;
        let digest = digest64(&unsorted[..trailer]);
        unsorted[trailer..].copy_from_slice(&digest.to_le_bytes());
        assert_eq!(
            WorldManifest::from_bytes(&unsorted),
            Err(WorldManifestError::UnsortedChunks)
        );
    }

    #[test]
    fn v1_manifest_bytes_remain_compatible_and_v2_authenticates_player() {
        let legacy = WorldManifest::new(4, b"metadata", Vec::new()).unwrap();
        let legacy_bytes = legacy.to_bytes();
        assert_eq!(u16::from_le_bytes([legacy_bytes[4], legacy_bytes[5]]), 1);
        assert_eq!(WorldManifest::from_bytes(&legacy_bytes).unwrap(), legacy);
        assert_eq!(legacy.player_digest(), None);

        let v2_world_only =
            WorldManifest::new_v2_without_player(4, b"metadata", Vec::new()).unwrap();
        let v2_world_only_bytes = v2_world_only.to_bytes();
        assert_eq!(
            u16::from_le_bytes([v2_world_only_bytes[4], v2_world_only_bytes[5]]),
            2
        );
        assert_eq!(
            WorldManifest::from_bytes(&v2_world_only_bytes).unwrap(),
            v2_world_only
        );
        assert_eq!(v2_world_only.player_digest(), None);

        let player = b"validated-player-state";
        let current = WorldManifest::new_with_player(5, b"metadata", player, Vec::new()).unwrap();
        let encoded = current.to_bytes();
        assert_eq!(u16::from_le_bytes([encoded[4], encoded[5]]), 2);
        let decoded = WorldManifest::from_bytes(&encoded).unwrap();
        assert_eq!(decoded, current);
        assert_eq!(decoded.validate_player(player), Ok(()));
        assert_eq!(
            decoded.validate_player(b"changed-player-state"),
            Err(WorldManifestError::PlayerDigestMismatch)
        );
    }

    #[test]
    fn v2_manifest_rejects_invalid_player_payload_lengths() {
        assert!(matches!(
            WorldManifest::new_with_player(1, b"metadata", &[], Vec::new()),
            Err(WorldManifestError::InvalidPlayerSnapshotLength { .. })
        ));
        let oversized = vec![0_u8; MAX_PLAYER_SNAPSHOT_SIZE + 1];
        assert!(matches!(
            WorldManifest::new_with_player(1, b"metadata", &oversized, Vec::new()),
            Err(WorldManifestError::InvalidPlayerSnapshotLength { .. })
        ));
    }
}
