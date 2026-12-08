//! Generation-based snapshot commit protocol.
//!
//! A backend stores generation-scoped files separately from the single committed
//! manifest. Implementations must make commit_manifest atomic: it is the only
//! operation that changes which generation is authoritative. Old generations
//! are deliberately retained; garbage collection is a separate, later operation.

use crate::{
    Chunk, ChunkCodecError, ChunkPosition, ManifestChunkEntry, WorldManifest, WorldManifestError,
    WorldMetadata, WorldMetadataError, MAX_WORLD_GENERATION,
};

/// Conservative in-memory limit for the current full-snapshot/session loader.
/// The on-disk manifest may describe more chunks for future windowed streaming.
pub const MAX_SNAPSHOT_CHUNKS: usize = 512;
/// Bounds the combined encoded chunk payload held by a full snapshot transaction.
pub const MAX_SNAPSHOT_TOTAL_CHUNK_BYTES: usize = 32 * 1024 * 1024;

/// Loaded metadata, chunk payloads, and optional player-state bytes.
type LoadedSnapshot = (WorldMetadata, Vec<Chunk>, Option<Vec<u8>>);

/// Physical storage contract for immutable generation-scoped snapshots.
pub trait GenerationWorldStorage {
    type Error;

    fn read_committed_manifest(&mut self) -> Result<Option<Vec<u8>>, Self::Error>;
    fn write_generation_metadata(
        &mut self,
        generation: u64,
        bytes: &[u8],
    ) -> Result<(), Self::Error>;
    fn read_generation_metadata(&mut self, generation: u64)
        -> Result<Option<Vec<u8>>, Self::Error>;
    fn write_generation_chunk(
        &mut self,
        generation: u64,
        position: ChunkPosition,
        bytes: &[u8],
    ) -> Result<(), Self::Error>;
    fn read_generation_chunk(
        &mut self,
        generation: u64,
        position: ChunkPosition,
    ) -> Result<Option<Vec<u8>>, Self::Error>;

    /// Store and retrieve the bounded player payload for this immutable generation.
    fn write_generation_player(&mut self, generation: u64, bytes: &[u8])
        -> Result<(), Self::Error>;
    fn read_generation_player(&mut self, generation: u64) -> Result<Option<Vec<u8>>, Self::Error>;

    /// Atomically replace the committed manifest. On error, the old manifest
    /// must remain authoritative and readable.
    fn commit_manifest(&mut self, bytes: &[u8]) -> Result<(), Self::Error>;

    /// Serializes a complete stage/verify/manifest transaction or a pinned
    /// committed-generation read for this world. Backends shared by multiple
    /// session objects should override this hook with a world-scoped lock so
    /// readers cannot race post-commit generation cleanup. The default is
    /// suitable for exclusive in-memory/test storage borrowed by one caller.
    fn with_transaction<R, E>(
        &mut self,
        operation: impl FnOnce(&mut Self) -> Result<R, E>,
    ) -> Result<Result<R, E>, Self::Error>
    where
        Self: Sized,
    {
        Ok(operation(self))
    }
}

/// Immutable bytes for one complete world snapshot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldSnapshot {
    pub metadata: Vec<u8>,
    pub chunks: Vec<(ChunkPosition, Vec<u8>)>,
    /// Optional validated-by-caller player save; bounded again by the manifest layer.
    pub player: Option<Vec<u8>>,
}

impl WorldSnapshot {
    pub fn with_player_snapshot(mut self, player: Vec<u8>) -> Self {
        self.player = Some(player);
        self
    }
}

impl WorldSnapshot {
    pub fn from_world(
        metadata: &WorldMetadata,
        world: &crate::World,
    ) -> Result<Self, SnapshotBuildError> {
        if world.chunk_count() > MAX_SNAPSHOT_CHUNKS {
            return Err(SnapshotBuildError::TooManyChunks {
                found: world.chunk_count(),
                maximum: MAX_SNAPSHOT_CHUNKS,
            });
        }
        let mut chunks = Vec::with_capacity(world.chunk_count());
        let mut total_chunk_bytes = 0usize;
        for position in world.chunk_positions() {
            let chunk = world
                .get_chunk(position)
                .ok_or(SnapshotBuildError::MissingChunk { position })?;
            let bytes = chunk.to_bytes();
            total_chunk_bytes = checked_snapshot_chunk_total(total_chunk_bytes, bytes.len())
                .map_err(|found| SnapshotBuildError::TotalChunkBytesExceeded {
                    found,
                    maximum: MAX_SNAPSHOT_TOTAL_CHUNK_BYTES,
                })?;
            chunks.push((position, bytes));
        }
        Ok(Self {
            metadata: metadata.to_bytes().to_vec(),
            chunks,
            player: None,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SnapshotBuildError {
    TooManyChunks { found: usize, maximum: usize },
    MissingChunk { position: ChunkPosition },
    TotalChunkBytesExceeded { found: usize, maximum: usize },
}

#[derive(Debug, PartialEq)]
pub enum SnapshotCommitError<E> {
    Storage(E),
    InvalidMetadata(WorldMetadataError),
    InvalidChunk(ChunkCodecError),
    ChunkPositionMismatch {
        expected: ChunkPosition,
        found: ChunkPosition,
    },
    DuplicateChunk {
        position: ChunkPosition,
    },
    TooManyChunks {
        found: usize,
        maximum: usize,
    },
    TotalChunkBytesExceeded {
        found: usize,
        maximum: usize,
    },
    GenerationNotIncreasing {
        committed: u64,
        requested: u64,
    },
    GenerationOutOfRange {
        requested: u64,
    },
    VerificationReadMissingMetadata,
    VerificationMetadataMismatch,
    VerificationReadMissingChunk {
        position: ChunkPosition,
    },
    VerificationChunkMismatch {
        position: ChunkPosition,
    },
    InvalidPlayerSnapshotLength {
        found: usize,
        maximum: usize,
    },
    VerificationReadMissingPlayer,
    VerificationPlayerMismatch,
    Manifest(WorldManifestError),
}

#[derive(Debug, PartialEq)]
pub enum SnapshotLoadError<E> {
    Storage(E),
    MissingManifest,
    Manifest(WorldManifestError),
    TooManyChunks {
        found: usize,
        maximum: usize,
    },
    TotalChunkBytesExceeded {
        found: usize,
        maximum: usize,
    },
    MissingMetadata,
    MetadataDigestMismatch,
    MetadataDecode(WorldMetadataError),
    MissingChunk {
        position: ChunkPosition,
    },
    ChunkDigestMismatch {
        position: ChunkPosition,
    },
    ChunkDecode(ChunkCodecError),
    ChunkPositionMismatch {
        expected: ChunkPosition,
        found: ChunkPosition,
    },
    MissingPlayerSnapshot,
    PlayerDigestMismatch,
}

fn checked_snapshot_chunk_total(current: usize, additional: usize) -> Result<usize, usize> {
    let total = current.checked_add(additional).ok_or(usize::MAX)?;
    if total > MAX_SNAPSHOT_TOTAL_CHUNK_BYTES {
        Err(total)
    } else {
        Ok(total)
    }
}

/// Commits a snapshot using the next generation number while holding the
/// storage transaction lock, preventing concurrent sessions from choosing the
/// same generation.
pub fn commit_next_snapshot<S: GenerationWorldStorage>(
    storage: &mut S,
    snapshot: &WorldSnapshot,
) -> Result<WorldManifest, SnapshotCommitError<S::Error>> {
    storage
        .with_transaction(|storage| {
            let previous = storage
                .read_committed_manifest()
                .map_err(SnapshotCommitError::Storage)?
                .map(|bytes| WorldManifest::from_bytes(&bytes))
                .transpose()
                .map_err(SnapshotCommitError::Manifest)?;
            let generation = match previous {
                Some(manifest) => manifest.generation().checked_add(1).ok_or(
                    SnapshotCommitError::GenerationOutOfRange {
                        requested: u64::MAX,
                    },
                )?,
                None => 1,
            };
            if generation > MAX_WORLD_GENERATION {
                return Err(SnapshotCommitError::GenerationOutOfRange {
                    requested: generation,
                });
            }
            commit_snapshot_inner(storage, generation, snapshot)
        })
        .map_err(SnapshotCommitError::Storage)?
}

/// Stage and verify a complete generation, then publish its manifest as commit point.
///
/// No old-generation data is deleted here. A failed stage or manifest replacement
/// therefore cannot invalidate the previous committed snapshot.
pub fn commit_snapshot<S: GenerationWorldStorage>(
    storage: &mut S,
    generation: u64,
    snapshot: &WorldSnapshot,
) -> Result<WorldManifest, SnapshotCommitError<S::Error>> {
    storage
        .with_transaction(|storage| commit_snapshot_inner(storage, generation, snapshot))
        .map_err(SnapshotCommitError::Storage)?
}

fn commit_snapshot_inner<S: GenerationWorldStorage>(
    storage: &mut S,
    generation: u64,
    snapshot: &WorldSnapshot,
) -> Result<WorldManifest, SnapshotCommitError<S::Error>> {
    if snapshot.chunks.len() > MAX_SNAPSHOT_CHUNKS {
        return Err(SnapshotCommitError::TooManyChunks {
            found: snapshot.chunks.len(),
            maximum: MAX_SNAPSHOT_CHUNKS,
        });
    }
    // Reject every bounded payload before creating generation-scoped files.
    let mut total_chunk_bytes = 0usize;
    for (_, bytes) in &snapshot.chunks {
        total_chunk_bytes =
            checked_snapshot_chunk_total(total_chunk_bytes, bytes.len()).map_err(|found| {
                SnapshotCommitError::TotalChunkBytesExceeded {
                    found,
                    maximum: MAX_SNAPSHOT_TOTAL_CHUNK_BYTES,
                }
            })?;
    }
    WorldMetadata::from_bytes(&snapshot.metadata).map_err(SnapshotCommitError::InvalidMetadata)?;
    if let Some(player) = snapshot.player.as_ref() {
        if player.is_empty() || player.len() > crate::MAX_PLAYER_SNAPSHOT_SIZE {
            return Err(SnapshotCommitError::InvalidPlayerSnapshotLength {
                found: player.len(),
                maximum: crate::MAX_PLAYER_SNAPSHOT_SIZE,
            });
        }
    }

    let previous = storage
        .read_committed_manifest()
        .map_err(SnapshotCommitError::Storage)?
        .map(|bytes| WorldManifest::from_bytes(&bytes))
        .transpose()
        .map_err(SnapshotCommitError::Manifest)?;

    if generation > MAX_WORLD_GENERATION {
        return Err(SnapshotCommitError::GenerationOutOfRange {
            requested: generation,
        });
    }
    if let Some(previous) = previous {
        if generation <= previous.generation() {
            return Err(SnapshotCommitError::GenerationNotIncreasing {
                committed: previous.generation(),
                requested: generation,
            });
        }
    } else if generation == 0 {
        return Err(SnapshotCommitError::GenerationNotIncreasing {
            committed: 0,
            requested: generation,
        });
    }

    let mut entries = Vec::with_capacity(snapshot.chunks.len());
    let mut sorted_positions = snapshot
        .chunks
        .iter()
        .map(|(position, _)| *position)
        .collect::<Vec<_>>();
    sorted_positions.sort_unstable_by_key(|position| (position.x, position.z));
    for pair in sorted_positions.windows(2) {
        if pair[0] == pair[1] {
            return Err(SnapshotCommitError::DuplicateChunk { position: pair[0] });
        }
    }

    // Validate payload coordinates before writing any staged bytes.
    for (expected, bytes) in &snapshot.chunks {
        let found =
            Chunk::position_from_encoded_bytes(bytes).map_err(SnapshotCommitError::InvalidChunk)?;
        if found != *expected {
            return Err(SnapshotCommitError::ChunkPositionMismatch {
                expected: *expected,
                found,
            });
        }
    }

    storage
        .write_generation_metadata(generation, &snapshot.metadata)
        .map_err(SnapshotCommitError::Storage)?;

    for (position, bytes) in &snapshot.chunks {
        storage
            .write_generation_chunk(generation, *position, bytes)
            .map_err(SnapshotCommitError::Storage)?;
    }
    if let Some(player) = snapshot.player.as_ref() {
        storage
            .write_generation_player(generation, player)
            .map_err(SnapshotCommitError::Storage)?;
    }

    let staged_metadata = storage
        .read_generation_metadata(generation)
        .map_err(SnapshotCommitError::Storage)?
        .ok_or(SnapshotCommitError::VerificationReadMissingMetadata)?;
    if staged_metadata != snapshot.metadata {
        return Err(SnapshotCommitError::VerificationMetadataMismatch);
    }

    for (position, bytes) in &snapshot.chunks {
        let staged = storage
            .read_generation_chunk(generation, *position)
            .map_err(SnapshotCommitError::Storage)?
            .ok_or(SnapshotCommitError::VerificationReadMissingChunk {
                position: *position,
            })?;
        if staged != *bytes {
            return Err(SnapshotCommitError::VerificationChunkMismatch {
                position: *position,
            });
        }
        entries.push(ManifestChunkEntry::from_bytes(*position, &staged));
    }

    let manifest = if let Some(expected_player) = snapshot.player.as_ref() {
        let staged_player = storage
            .read_generation_player(generation)
            .map_err(SnapshotCommitError::Storage)?
            .ok_or(SnapshotCommitError::VerificationReadMissingPlayer)?;
        if staged_player != *expected_player {
            return Err(SnapshotCommitError::VerificationPlayerMismatch);
        }
        WorldManifest::new_with_player(generation, &staged_metadata, &staged_player, entries)
            .map_err(SnapshotCommitError::Manifest)?
    } else {
        WorldManifest::new(generation, &staged_metadata, entries)
            .map_err(SnapshotCommitError::Manifest)?
    };
    storage
        .commit_manifest(&manifest.to_bytes())
        .map_err(SnapshotCommitError::Storage)?;
    Ok(manifest)
}

/// Load the committed world snapshot. Player bytes are validated and retained in storage.
pub fn load_committed_snapshot<S: GenerationWorldStorage>(
    storage: &mut S,
) -> Result<(WorldMetadata, Vec<Chunk>), SnapshotLoadError<S::Error>> {
    let (metadata, chunks, _) = load_committed_snapshot_with_player(storage)?;
    Ok((metadata, chunks))
}

/// Load world and optional player bytes from one pinned committed generation.
/// Legacy v1 manifests return `None`; v2 manifests require a valid player payload.
pub fn load_committed_snapshot_with_player<S: GenerationWorldStorage>(
    storage: &mut S,
) -> Result<LoadedSnapshot, SnapshotLoadError<S::Error>> {
    storage
        .with_transaction(|storage| {
            let manifest_bytes = storage
                .read_committed_manifest()
                .map_err(SnapshotLoadError::Storage)?
                .ok_or(SnapshotLoadError::MissingManifest)?;
            let manifest =
                WorldManifest::from_bytes(&manifest_bytes).map_err(SnapshotLoadError::Manifest)?;
            load_snapshot_for_manifest_with_player(storage, &manifest)
        })
        .map_err(SnapshotLoadError::Storage)?
}

/// Raw chunk payloads returned after manifest digest and coordinate-header validation.
pub type LoadedSnapshotBytes = (
    WorldMetadata,
    Vec<(ChunkPosition, Vec<u8>)>,
    Option<Vec<u8>>,
);

/// Loads a committed snapshot without assuming a particular chunk content codec.
///
/// Use this entry point when the active content registry must resolve stable
/// namespaced block keys before chunks can become live in the world.
pub fn load_committed_snapshot_bytes_with_player<S: GenerationWorldStorage>(
    storage: &mut S,
) -> Result<LoadedSnapshotBytes, SnapshotLoadError<S::Error>> {
    storage
        .with_transaction(|storage| {
            let manifest_bytes = storage
                .read_committed_manifest()
                .map_err(SnapshotLoadError::Storage)?
                .ok_or(SnapshotLoadError::MissingManifest)?;
            let manifest =
                WorldManifest::from_bytes(&manifest_bytes).map_err(SnapshotLoadError::Manifest)?;
            load_snapshot_bytes_for_manifest_with_player(storage, &manifest)
        })
        .map_err(SnapshotLoadError::Storage)?
}

/// Loads raw chunks from one already-pinned manifest and validates all digests.
/// Callers using shared storage must hold `with_transaction` for the entire read.
pub fn load_snapshot_bytes_for_manifest_with_player<S: GenerationWorldStorage>(
    storage: &mut S,
    manifest: &WorldManifest,
) -> Result<LoadedSnapshotBytes, SnapshotLoadError<S::Error>> {
    if manifest.chunks().len() > MAX_SNAPSHOT_CHUNKS {
        return Err(SnapshotLoadError::TooManyChunks {
            found: manifest.chunks().len(),
            maximum: MAX_SNAPSHOT_CHUNKS,
        });
    }

    let metadata_bytes = storage
        .read_generation_metadata(manifest.generation())
        .map_err(SnapshotLoadError::Storage)?
        .ok_or(SnapshotLoadError::MissingMetadata)?;
    manifest
        .validate_metadata(&metadata_bytes)
        .map_err(|_| SnapshotLoadError::MetadataDigestMismatch)?;
    let metadata =
        WorldMetadata::from_bytes(&metadata_bytes).map_err(SnapshotLoadError::MetadataDecode)?;

    let mut chunks = Vec::with_capacity(manifest.chunks().len());
    let mut total_chunk_bytes = 0usize;
    for entry in manifest.chunks() {
        let bytes = storage
            .read_generation_chunk(manifest.generation(), entry.position)
            .map_err(SnapshotLoadError::Storage)?
            .ok_or(SnapshotLoadError::MissingChunk {
                position: entry.position,
            })?;
        manifest
            .validate_chunk(entry.position, &bytes)
            .map_err(|_| SnapshotLoadError::ChunkDigestMismatch {
                position: entry.position,
            })?;
        let found =
            Chunk::position_from_encoded_bytes(&bytes).map_err(SnapshotLoadError::ChunkDecode)?;
        if found != entry.position {
            return Err(SnapshotLoadError::ChunkPositionMismatch {
                expected: entry.position,
                found,
            });
        }
        total_chunk_bytes =
            checked_snapshot_chunk_total(total_chunk_bytes, bytes.len()).map_err(|found| {
                SnapshotLoadError::TotalChunkBytesExceeded {
                    found,
                    maximum: MAX_SNAPSHOT_TOTAL_CHUNK_BYTES,
                }
            })?;
        chunks.push((entry.position, bytes));
    }

    let player = if manifest.player_digest().is_some() {
        let bytes = storage
            .read_generation_player(manifest.generation())
            .map_err(SnapshotLoadError::Storage)?
            .ok_or(SnapshotLoadError::MissingPlayerSnapshot)?;
        manifest
            .validate_player(&bytes)
            .map_err(|_| SnapshotLoadError::PlayerDigestMismatch)?;
        Some(bytes)
    } else {
        None
    };

    Ok((metadata, chunks, player))
}

/// Loads the exact world and player payload described by an already-pinned manifest.
pub fn load_snapshot_for_manifest_with_player<S: GenerationWorldStorage>(
    storage: &mut S,
    manifest: &WorldManifest,
) -> Result<LoadedSnapshot, SnapshotLoadError<S::Error>> {
    let (metadata, chunks) = load_snapshot_for_manifest_inner(storage, manifest, false)?;
    let player = if manifest.player_digest().is_some() {
        let bytes = storage
            .read_generation_player(manifest.generation())
            .map_err(SnapshotLoadError::Storage)?
            .ok_or(SnapshotLoadError::MissingPlayerSnapshot)?;
        manifest
            .validate_player(&bytes)
            .map_err(|_| SnapshotLoadError::PlayerDigestMismatch)?;
        Some(bytes)
    } else {
        None
    };
    Ok((metadata, chunks, player))
}

/// Loads the exact world described by an already-read manifest and validates any attached player.
pub fn load_snapshot_for_manifest<S: GenerationWorldStorage>(
    storage: &mut S,
    manifest: &WorldManifest,
) -> Result<(WorldMetadata, Vec<Chunk>), SnapshotLoadError<S::Error>> {
    let (metadata, chunks) = load_snapshot_for_manifest_inner(storage, manifest, true)?;
    Ok((metadata, chunks))
}

fn load_snapshot_for_manifest_inner<S: GenerationWorldStorage>(
    storage: &mut S,
    manifest: &WorldManifest,
    verify_player: bool,
) -> Result<(WorldMetadata, Vec<Chunk>), SnapshotLoadError<S::Error>> {
    if manifest.chunks().len() > MAX_SNAPSHOT_CHUNKS {
        return Err(SnapshotLoadError::TooManyChunks {
            found: manifest.chunks().len(),
            maximum: MAX_SNAPSHOT_CHUNKS,
        });
    }
    let metadata_bytes = storage
        .read_generation_metadata(manifest.generation())
        .map_err(SnapshotLoadError::Storage)?
        .ok_or(SnapshotLoadError::MissingMetadata)?;
    manifest
        .validate_metadata(&metadata_bytes)
        .map_err(|_| SnapshotLoadError::MetadataDigestMismatch)?;
    let metadata =
        WorldMetadata::from_bytes(&metadata_bytes).map_err(SnapshotLoadError::MetadataDecode)?;

    let mut chunks = Vec::with_capacity(manifest.chunks().len());
    let mut total_chunk_bytes = 0usize;
    for entry in manifest.chunks() {
        let bytes = storage
            .read_generation_chunk(manifest.generation(), entry.position)
            .map_err(SnapshotLoadError::Storage)?
            .ok_or(SnapshotLoadError::MissingChunk {
                position: entry.position,
            })?;
        manifest
            .validate_chunk(entry.position, &bytes)
            .map_err(|_| SnapshotLoadError::ChunkDigestMismatch {
                position: entry.position,
            })?;
        total_chunk_bytes =
            checked_snapshot_chunk_total(total_chunk_bytes, bytes.len()).map_err(|found| {
                SnapshotLoadError::TotalChunkBytesExceeded {
                    found,
                    maximum: MAX_SNAPSHOT_TOTAL_CHUNK_BYTES,
                }
            })?;
        let chunk = Chunk::from_bytes(&bytes).map_err(SnapshotLoadError::ChunkDecode)?;
        if chunk.position() != entry.position {
            return Err(SnapshotLoadError::ChunkPositionMismatch {
                expected: entry.position,
                found: chunk.position(),
            });
        }
        chunks.push(chunk);
    }
    // Preserve the legacy two-value API's integrity guarantee: callers cannot
    // accidentally accept a v2 world while ignoring a missing/corrupt player file.
    if verify_player && manifest.player_digest().is_some() {
        let player = storage
            .read_generation_player(manifest.generation())
            .map_err(SnapshotLoadError::Storage)?
            .ok_or(SnapshotLoadError::MissingPlayerSnapshot)?;
        manifest
            .validate_player(&player)
            .map_err(|_| SnapshotLoadError::PlayerDigestMismatch)?;
    }
    Ok((metadata, chunks))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Block, TerrainConfig, World};
    use std::collections::HashMap;

    #[derive(Default)]
    struct MemoryGenerationStorage {
        manifests: Vec<Vec<u8>>,
        metadata: HashMap<u64, Vec<u8>>,
        chunks: HashMap<(u64, ChunkPosition), Vec<u8>>,
        players: HashMap<u64, Vec<u8>>,
        fail_chunk_write_after: Option<usize>,
        corrupt_chunk_readback: bool,
        fail_manifest_commit: bool,
        transaction_active: bool,
        transactions_started: usize,
    }

    impl GenerationWorldStorage for MemoryGenerationStorage {
        type Error = &'static str;

        fn read_committed_manifest(&mut self) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(self.manifests.last().cloned())
        }

        fn write_generation_metadata(
            &mut self,
            generation: u64,
            bytes: &[u8],
        ) -> Result<(), Self::Error> {
            assert!(
                self.transaction_active,
                "snapshot writes must run inside a transaction"
            );
            self.metadata.insert(generation, bytes.to_vec());
            Ok(())
        }

        fn read_generation_metadata(
            &mut self,
            generation: u64,
        ) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(self.metadata.get(&generation).cloned())
        }

        fn write_generation_chunk(
            &mut self,
            generation: u64,
            position: ChunkPosition,
            bytes: &[u8],
        ) -> Result<(), Self::Error> {
            assert!(
                self.transaction_active,
                "snapshot writes must run inside a transaction"
            );
            if let Some(remaining) = self.fail_chunk_write_after.as_mut() {
                if *remaining == 0 {
                    return Err("interrupted staged chunk write");
                }
                *remaining -= 1;
            }
            self.chunks.insert((generation, position), bytes.to_vec());
            Ok(())
        }

        fn read_generation_chunk(
            &mut self,
            generation: u64,
            position: ChunkPosition,
        ) -> Result<Option<Vec<u8>>, Self::Error> {
            let mut bytes = self.chunks.get(&(generation, position)).cloned();
            if self.corrupt_chunk_readback {
                if let Some(bytes) = bytes.as_mut() {
                    if let Some(first) = bytes.first_mut() {
                        *first ^= 0x01;
                    }
                }
            }
            Ok(bytes)
        }

        fn write_generation_player(
            &mut self,
            generation: u64,
            bytes: &[u8],
        ) -> Result<(), Self::Error> {
            assert!(
                self.transaction_active,
                "player writes must run inside a transaction"
            );
            self.players.insert(generation, bytes.to_vec());
            Ok(())
        }

        fn read_generation_player(
            &mut self,
            generation: u64,
        ) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(self.players.get(&generation).cloned())
        }

        fn commit_manifest(&mut self, bytes: &[u8]) -> Result<(), Self::Error> {
            assert!(
                self.transaction_active,
                "manifest publication must run inside a transaction"
            );
            if self.fail_manifest_commit {
                return Err("manifest commit failed");
            }
            // Atomic replacement model: only the new complete bytes become visible.
            if self.manifests.is_empty() {
                self.manifests.push(bytes.to_vec());
            } else {
                *self.manifests.last_mut().unwrap() = bytes.to_vec();
            }
            Ok(())
        }

        fn with_transaction<R, E>(
            &mut self,
            operation: impl FnOnce(&mut Self) -> Result<R, E>,
        ) -> Result<Result<R, E>, Self::Error> {
            if self.transaction_active {
                return Err("nested snapshot transaction");
            }
            self.transaction_active = true;
            self.transactions_started += 1;
            let result = operation(self);
            self.transaction_active = false;
            Ok(result)
        }
    }

    fn metadata() -> WorldMetadata {
        WorldMetadata::new(77, TerrainConfig::default()).unwrap()
    }

    fn snapshot(block: crate::Block) -> WorldSnapshot {
        let mut world = World::new();
        let position = ChunkPosition { x: -2, z: 5 };
        let mut chunk = Chunk::new(position);
        assert!(chunk.set(1, 2, 3, block));
        world.insert_chunk(chunk);
        WorldSnapshot::from_world(&metadata(), &world).unwrap()
    }

    #[test]
    fn commits_complete_generation_and_loads_verified_bytes() {
        let mut storage = MemoryGenerationStorage::default();
        let expected = snapshot(Block::STONE);
        let manifest = commit_snapshot(&mut storage, 1, &expected).unwrap();
        assert_eq!(manifest.generation(), 1);
        assert_eq!(storage.transactions_started, 1);
        assert!(!storage.transaction_active);
        let (loaded_metadata, chunks) = load_committed_snapshot(&mut storage).unwrap();
        assert_eq!(loaded_metadata, metadata());
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].get(1, 2, 3), Some(Block::STONE));
    }

    #[test]
    fn player_payload_is_staged_verified_and_required_for_v2_loads() {
        let mut storage = MemoryGenerationStorage::default();
        let player = b"validated-player-save-v2".to_vec();
        let snapshot = snapshot(Block::STONE).with_player_snapshot(player.clone());
        let manifest = commit_snapshot(&mut storage, 1, &snapshot).unwrap();
        assert_eq!(manifest.version(), 2);
        assert!(manifest.player_digest().is_some());
        assert_eq!(storage.players.get(&1), Some(&player));

        let loaded = load_committed_snapshot_with_player(&mut storage).unwrap();
        assert_eq!(loaded.1[0].get(1, 2, 3), Some(Block::STONE));
        assert_eq!(loaded.2, Some(player.clone()));

        let original = storage.players.get(&1).cloned().unwrap();
        storage.players.insert(1, b"corrupted-player-save".to_vec());
        assert!(matches!(
            load_committed_snapshot_with_player(&mut storage),
            Err(SnapshotLoadError::PlayerDigestMismatch)
        ));
        storage.players.insert(1, original);
        assert_eq!(
            load_committed_snapshot_with_player(&mut storage).unwrap().2,
            Some(player.clone())
        );

        storage.players.remove(&1);
        assert!(matches!(
            load_committed_snapshot(&mut storage),
            Err(SnapshotLoadError::MissingPlayerSnapshot)
        ));
    }

    #[test]
    fn committed_snapshot_reads_are_serialized_as_one_storage_transaction() {
        let mut storage = MemoryGenerationStorage::default();
        let snapshot = snapshot(Block::STONE).with_player_snapshot(b"player-state".to_vec());
        commit_snapshot(&mut storage, 1, &snapshot).unwrap();
        let transactions_before_load = storage.transactions_started;

        load_committed_snapshot_bytes_with_player(&mut storage).unwrap();

        assert_eq!(storage.transactions_started, transactions_before_load + 1);
        assert!(!storage.transaction_active);
    }

    #[test]
    fn legacy_v1_generation_remains_loadable_without_player_payload() {
        let mut storage = MemoryGenerationStorage::default();
        let manifest = commit_snapshot(&mut storage, 1, &snapshot(Block::DIRT)).unwrap();
        assert_eq!(manifest.version(), 1);
        assert!(manifest.player_digest().is_none());
        assert!(storage.players.is_empty());
        assert_eq!(
            load_committed_snapshot(&mut storage).unwrap().1[0].get(1, 2, 3),
            Some(Block::DIRT)
        );
    }

    #[test]
    fn interrupted_stage_keeps_previous_manifest_authoritative() {
        let mut storage = MemoryGenerationStorage::default();
        commit_snapshot(&mut storage, 1, &snapshot(Block::STONE)).unwrap();
        let old_manifest = storage.manifests.last().cloned().unwrap();
        storage.fail_chunk_write_after = Some(0);

        assert!(matches!(
            commit_snapshot(&mut storage, 2, &snapshot(Block::DIRT)),
            Err(SnapshotCommitError::Storage(
                "interrupted staged chunk write"
            ))
        ));
        assert_eq!(storage.manifests.last().unwrap(), &old_manifest);
        let (_, chunks) = load_committed_snapshot(&mut storage).unwrap();
        assert_eq!(chunks[0].get(1, 2, 3), Some(Block::STONE));
    }

    #[test]
    fn failed_manifest_commit_keeps_previous_generation_readable() {
        let mut storage = MemoryGenerationStorage::default();
        commit_snapshot(&mut storage, 1, &snapshot(Block::STONE)).unwrap();
        let old_manifest = storage.manifests.last().cloned().unwrap();
        storage.fail_manifest_commit = true;

        assert!(matches!(
            commit_snapshot(&mut storage, 2, &snapshot(Block::DIRT)),
            Err(SnapshotCommitError::Storage("manifest commit failed"))
        ));
        assert_eq!(storage.manifests.last().unwrap(), &old_manifest);
        let (_, chunks) = load_committed_snapshot(&mut storage).unwrap();
        assert_eq!(chunks[0].get(1, 2, 3), Some(Block::STONE));
    }

    #[test]
    fn refuses_to_publish_manifest_when_staged_chunk_readback_is_corrupt() {
        let mut storage = MemoryGenerationStorage {
            corrupt_chunk_readback: true,
            ..MemoryGenerationStorage::default()
        };
        assert!(matches!(
            commit_snapshot(&mut storage, 1, &snapshot(Block::STONE)),
            Err(SnapshotCommitError::VerificationChunkMismatch { .. })
        ));
        assert!(storage.manifests.is_empty());
    }

    #[test]
    fn loader_rejects_corrupt_committed_metadata_and_chunk_bytes() {
        let mut metadata_storage = MemoryGenerationStorage::default();
        commit_snapshot(&mut metadata_storage, 1, &snapshot(Block::STONE)).unwrap();
        metadata_storage.metadata.get_mut(&1).unwrap()[0] ^= 1;
        assert!(matches!(
            load_committed_snapshot(&mut metadata_storage),
            Err(SnapshotLoadError::MetadataDigestMismatch)
        ));

        let mut chunk_storage = MemoryGenerationStorage::default();
        commit_snapshot(&mut chunk_storage, 1, &snapshot(Block::STONE)).unwrap();
        let position = ChunkPosition { x: -2, z: 5 };
        chunk_storage.chunks.get_mut(&(1, position)).unwrap()[0] ^= 1;
        assert!(matches!(
            load_committed_snapshot(&mut chunk_storage),
            Err(SnapshotLoadError::ChunkDigestMismatch { position: found }) if found == position
        ));
    }

    #[test]
    fn loader_reports_missing_generation_files_without_falling_back() {
        let mut storage = MemoryGenerationStorage::default();
        commit_snapshot(&mut storage, 1, &snapshot(Block::STONE)).unwrap();
        storage.chunks.remove(&(1, ChunkPosition { x: -2, z: 5 }));
        assert!(matches!(
            load_committed_snapshot(&mut storage),
            Err(SnapshotLoadError::MissingChunk {
                position: ChunkPosition { x: -2, z: 5 }
            })
        ));
    }

    #[test]
    fn rejects_non_increasing_generation_and_corrupted_staged_data() {
        let mut storage = MemoryGenerationStorage::default();
        commit_snapshot(&mut storage, 4, &snapshot(Block::STONE)).unwrap();
        assert!(matches!(
            commit_snapshot(&mut storage, 4, &snapshot(Block::DIRT)),
            Err(SnapshotCommitError::GenerationNotIncreasing {
                committed: 4,
                requested: 4
            })
        ));
    }

    #[test]
    fn full_snapshot_writer_rejects_chunk_count_above_resident_limit() {
        let position = ChunkPosition::default();
        let snapshot = WorldSnapshot {
            metadata: metadata().to_bytes().to_vec(),
            chunks: vec![(position, Vec::new()); MAX_SNAPSHOT_CHUNKS + 1],
            player: None,
        };
        let mut storage = MemoryGenerationStorage::default();
        assert!(matches!(
            commit_snapshot(&mut storage, 1, &snapshot),
            Err(SnapshotCommitError::TooManyChunks {
                found,
                maximum
            }) if found == MAX_SNAPSHOT_CHUNKS + 1 && maximum == MAX_SNAPSHOT_CHUNKS
        ));
        assert!(storage.metadata.is_empty());
    }

    #[test]
    fn full_snapshot_loader_rejects_large_manifest_before_allocating_chunks() {
        let entries = (0..=MAX_SNAPSHOT_CHUNKS)
            .map(|index| {
                ManifestChunkEntry::from_bytes(
                    ChunkPosition {
                        x: index as i32,
                        z: 0,
                    },
                    b"unused",
                )
            })
            .collect();
        let manifest = WorldManifest::new(1, &metadata().to_bytes(), entries).unwrap();
        let mut storage = MemoryGenerationStorage::default();
        storage.manifests.push(manifest.to_bytes());
        assert!(matches!(
            load_committed_snapshot(&mut storage),
            Err(SnapshotLoadError::TooManyChunks {
                found,
                maximum
            }) if found == MAX_SNAPSHOT_CHUNKS + 1 && maximum == MAX_SNAPSHOT_CHUNKS
        ));
    }

    #[test]
    fn rejects_generation_outside_android_signed_long_range() {
        let mut storage = MemoryGenerationStorage::default();
        assert_eq!(
            commit_snapshot(&mut storage, (i64::MAX as u64) + 1, &snapshot(Block::STONE)),
            Err(SnapshotCommitError::GenerationOutOfRange {
                requested: (i64::MAX as u64) + 1,
            })
        );
        assert!(storage.metadata.is_empty());
        assert!(storage.manifests.is_empty());
    }

    #[test]
    fn rejects_invalid_metadata_before_staging_any_files() {
        let mut storage = MemoryGenerationStorage::default();
        let invalid = WorldSnapshot {
            metadata: b"not world metadata".to_vec(),
            chunks: Vec::new(),
            player: None,
        };
        assert!(matches!(
            commit_snapshot(&mut storage, 1, &invalid),
            Err(SnapshotCommitError::InvalidMetadata(_))
        ));
        assert!(storage.metadata.is_empty());
        assert!(storage.chunks.is_empty());
        assert!(storage.manifests.is_empty());
    }

    #[test]
    fn rejects_duplicate_and_wrong_coordinate_chunks_before_staging() {
        let position = ChunkPosition { x: 0, z: 0 };
        let bytes = Chunk::new(position).to_bytes();
        let duplicate = WorldSnapshot {
            metadata: metadata().to_bytes().to_vec(),
            chunks: vec![(position, bytes.clone()), (position, bytes.clone())],
            player: None,
        };
        let mut storage = MemoryGenerationStorage::default();
        assert!(matches!(
            commit_snapshot(&mut storage, 1, &duplicate),
            Err(SnapshotCommitError::DuplicateChunk { position: found }) if found == position
        ));
        assert!(storage.metadata.is_empty());

        let wrong = WorldSnapshot {
            metadata: metadata().to_bytes().to_vec(),
            chunks: vec![(
                position,
                Chunk::new(ChunkPosition { x: 1, z: 0 }).to_bytes(),
            )],
            player: None,
        };
        assert!(matches!(
            commit_snapshot(&mut storage, 1, &wrong),
            Err(SnapshotCommitError::ChunkPositionMismatch { expected, found })
                if expected == position && found == ChunkPosition { x: 1, z: 0 }
        ));
    }
    #[test]
    fn next_snapshot_generation_is_allocated_inside_each_transaction() {
        let mut storage = MemoryGenerationStorage::default();
        let first = commit_next_snapshot(&mut storage, &snapshot(Block::STONE)).unwrap();
        let second = commit_next_snapshot(&mut storage, &snapshot(Block::DIRT)).unwrap();
        assert_eq!(first.generation(), 1);
        assert_eq!(second.generation(), 2);
        assert_eq!(storage.transactions_started, 2);
    }

    #[test]
    fn pinned_manifest_load_is_not_redirected_by_a_later_commit() {
        let mut storage = MemoryGenerationStorage::default();
        commit_snapshot(&mut storage, 1, &snapshot(Block::STONE)).unwrap();
        let first_manifest = WorldManifest::from_bytes(storage.manifests.last().unwrap()).unwrap();

        commit_snapshot(&mut storage, 2, &snapshot(Block::DIRT)).unwrap();

        let (loaded_metadata, chunks) =
            load_snapshot_for_manifest(&mut storage, &first_manifest).unwrap();
        assert_eq!(loaded_metadata, metadata());
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].get(1, 2, 3), Some(Block::STONE));
    }
}
