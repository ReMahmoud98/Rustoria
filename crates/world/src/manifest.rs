//! Versioned inventory for a committed world snapshot.
//!
//! The manifest is a deterministic integrity index, not a transaction by itself.
//! A storage coordinator must write and verify every referenced file before
//! atomically publishing a newer manifest generation. Chunk digests use FNV-1a
//! for accidental-corruption detection; they are not cryptographic signatures.

use crate::ChunkPosition;

pub const WORLD_MANIFEST_VERSION: u16 = 1;
pub const WORLD_MANIFEST_HEADER_SIZE: usize = 28;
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
    generation: u64,
    metadata_digest: u64,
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
            generation,
            metadata_digest: digest64(metadata_bytes),
            chunks,
        })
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
        let mut bytes = Vec::with_capacity(
            WORLD_MANIFEST_HEADER_SIZE
                + self.chunks.len() * WORLD_MANIFEST_ENTRY_SIZE
                + WORLD_MANIFEST_TRAILER_SIZE,
        );
        bytes.extend_from_slice(&MAGIC);
        bytes.extend_from_slice(&WORLD_MANIFEST_VERSION.to_le_bytes());
        bytes.extend_from_slice(&0_u16.to_le_bytes());
        bytes.extend_from_slice(&self.generation.to_le_bytes());
        bytes.extend_from_slice(&self.metadata_digest.to_le_bytes());
        bytes.extend_from_slice(&(self.chunks.len() as u32).to_le_bytes());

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
        if bytes.len() < WORLD_MANIFEST_HEADER_SIZE + WORLD_MANIFEST_TRAILER_SIZE {
            return Err(WorldManifestError::InvalidLength);
        }
        if bytes[0..4] != MAGIC {
            return Err(WorldManifestError::InvalidMagic);
        }

        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if version != WORLD_MANIFEST_VERSION {
            return Err(WorldManifestError::UnsupportedVersion { found: version });
        }
        let flags = u16::from_le_bytes([bytes[6], bytes[7]]);
        if flags != 0 {
            return Err(WorldManifestError::UnsupportedFlags { found: flags });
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
        if count > MAX_MANIFEST_CHUNKS {
            return Err(WorldManifestError::TooManyChunks {
                found: count,
                maximum: MAX_MANIFEST_CHUNKS,
            });
        }

        let expected_length = WORLD_MANIFEST_HEADER_SIZE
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
        let mut offset = WORLD_MANIFEST_HEADER_SIZE;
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
            generation,
            metadata_digest,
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
        let first = WORLD_MANIFEST_HEADER_SIZE;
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
}
