//! Storage abstraction and revision-aware world save/load orchestration.
//!
//! Backends own the physical location and must implement atomic file replacement.
//! Android backends should map these logical files through the user's SAF folder
//! grant; this module never constructs Android or filesystem paths.

use crate::{
    Chunk, ChunkCodecError, ChunkPosition, World, WorldMetadata, WorldMetadataError,
    MAX_LOADED_CHUNKS,
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum WorldFile {
    Metadata,
    Chunk(ChunkPosition),
}

/// A storage adapter bound to one world directory.
///
/// `write_atomic` must never expose a partially written destination. On an
/// error, the destination must be a complete old or complete new file; if a
/// provider moved the old file aside, that version must remain recoverable.
/// A post-rename durability error may occur after the complete new file was
/// installed. Callers must not acknowledge dirty state on error and should
/// retry/verify. Android SAF adapters should use a temporary document plus a
/// safe replacement/recovery strategy rather than overwrite the only good copy.
pub trait WorldStorage {
    type Error;

    fn read(&mut self, file: WorldFile) -> Result<Option<Vec<u8>>, Self::Error>;
    fn write_atomic(&mut self, file: WorldFile, bytes: &[u8]) -> Result<(), Self::Error>;
    fn list_chunks(&mut self) -> Result<Vec<ChunkPosition>, Self::Error>;

    /// Serializes multi-file legacy save/load operations for shared backends.
    /// The default is sufficient for storage already exclusively borrowed.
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

#[derive(Debug, PartialEq)]
pub enum WorldPersistenceError<E> {
    Storage(E),
    MissingMetadata,
    MissingChunk {
        position: ChunkPosition,
    },
    MetadataDecode(WorldMetadataError),
    ChunkDecode(ChunkCodecError),
    ChunkPositionMismatch {
        expected: ChunkPosition,
        found: ChunkPosition,
    },
    DuplicateChunkPosition {
        position: ChunkPosition,
    },
    TooManyChunks {
        found: usize,
        maximum: usize,
    },
}

/// Save metadata and every currently loaded chunk.
///
/// Each file replacement is atomic according to the backend contract. This is
/// not a whole-world transaction: a crash between chunk writes may leave a
/// mixture of old and new chunk snapshots, while every individual file remains
/// valid. A journal/manifest transaction is a later persistence milestone.
pub fn save_world<S: WorldStorage>(
    storage: &mut S,
    world: &mut World,
    metadata: WorldMetadata,
) -> Result<usize, WorldPersistenceError<S::Error>> {
    storage
        .with_transaction(|storage| save_world_inner(storage, world, metadata))
        .map_err(WorldPersistenceError::Storage)?
}

fn save_world_inner<S: WorldStorage>(
    storage: &mut S,
    world: &mut World,
    metadata: WorldMetadata,
) -> Result<usize, WorldPersistenceError<S::Error>> {
    if world.chunk_count() > MAX_LOADED_CHUNKS {
        return Err(WorldPersistenceError::TooManyChunks {
            found: world.chunk_count(),
            maximum: MAX_LOADED_CHUNKS,
        });
    }
    save_metadata(storage, metadata)?;
    let positions = world.chunk_positions();
    for position in &positions {
        save_chunk(storage, world, *position)?;
    }
    Ok(positions.len())
}

/// Save only chunks whose in-memory revisions are dirty.
pub fn save_dirty_chunks<S: WorldStorage>(
    storage: &mut S,
    world: &mut World,
) -> Result<usize, WorldPersistenceError<S::Error>> {
    storage
        .with_transaction(|storage| save_dirty_chunks_inner(storage, world))
        .map_err(WorldPersistenceError::Storage)?
}

fn save_dirty_chunks_inner<S: WorldStorage>(
    storage: &mut S,
    world: &mut World,
) -> Result<usize, WorldPersistenceError<S::Error>> {
    if world.chunk_count() > MAX_LOADED_CHUNKS {
        return Err(WorldPersistenceError::TooManyChunks {
            found: world.chunk_count(),
            maximum: MAX_LOADED_CHUNKS,
        });
    }
    let positions: Vec<_> = world
        .chunk_positions()
        .into_iter()
        .filter(|position| {
            world
                .get_chunk(*position)
                .is_some_and(|chunk| chunk.is_dirty())
        })
        .collect();

    for position in &positions {
        save_chunk(storage, world, *position)?;
    }
    Ok(positions.len())
}

pub fn save_metadata<S: WorldStorage>(
    storage: &mut S,
    metadata: WorldMetadata,
) -> Result<(), WorldPersistenceError<S::Error>> {
    storage
        .write_atomic(WorldFile::Metadata, &metadata.to_bytes())
        .map_err(WorldPersistenceError::Storage)
}

pub fn load_metadata<S: WorldStorage>(
    storage: &mut S,
) -> Result<WorldMetadata, WorldPersistenceError<S::Error>> {
    let bytes = storage
        .read(WorldFile::Metadata)
        .map_err(WorldPersistenceError::Storage)?
        .ok_or(WorldPersistenceError::MissingMetadata)?;
    WorldMetadata::from_bytes(&bytes).map_err(WorldPersistenceError::MetadataDecode)
}

/// Persist a stable snapshot of one chunk, then acknowledge exactly that revision.
pub fn save_chunk<S: WorldStorage>(
    storage: &mut S,
    world: &mut World,
    position: ChunkPosition,
) -> Result<(), WorldPersistenceError<S::Error>> {
    let snapshot = world
        .get_chunk(position)
        .cloned()
        .ok_or(WorldPersistenceError::MissingChunk { position })?;
    let saved_revision = snapshot.revision();
    let bytes = snapshot.to_bytes();

    storage
        .write_atomic(WorldFile::Chunk(position), &bytes)
        .map_err(WorldPersistenceError::Storage)?;

    let should_acknowledge = saved_revision > 0
        && world
            .get_chunk(position)
            .is_some_and(|current| current.is_dirty());
    if should_acknowledge {
        let _ = world.mark_chunk_saved(position, saved_revision);
    }
    Ok(())
}

pub fn load_chunk<S: WorldStorage>(
    storage: &mut S,
    position: ChunkPosition,
) -> Result<Chunk, WorldPersistenceError<S::Error>> {
    let bytes = storage
        .read(WorldFile::Chunk(position))
        .map_err(WorldPersistenceError::Storage)?
        .ok_or(WorldPersistenceError::MissingChunk { position })?;
    let chunk = Chunk::from_bytes(&bytes).map_err(WorldPersistenceError::ChunkDecode)?;
    if chunk.position() != position {
        return Err(WorldPersistenceError::ChunkPositionMismatch {
            expected: position,
            found: chunk.position(),
        });
    }
    Ok(chunk)
}

/// Load every chunk reported by the backend, rejecting duplicate coordinates.
pub fn load_world<S: WorldStorage>(
    storage: &mut S,
) -> Result<(WorldMetadata, World), WorldPersistenceError<S::Error>> {
    storage
        .with_transaction(|storage| load_world_inner(storage))
        .map_err(WorldPersistenceError::Storage)?
}

pub(crate) fn load_world_inner<S: WorldStorage>(
    storage: &mut S,
) -> Result<(WorldMetadata, World), WorldPersistenceError<S::Error>> {
    let metadata = load_metadata(storage)?;
    let mut positions = storage
        .list_chunks()
        .map_err(WorldPersistenceError::Storage)?;
    if positions.len() > MAX_LOADED_CHUNKS {
        return Err(WorldPersistenceError::TooManyChunks {
            found: positions.len(),
            maximum: MAX_LOADED_CHUNKS,
        });
    }
    positions.sort_unstable_by_key(|position| (position.x, position.z));

    let mut world = World::with_capacity(positions.len());
    let mut previous = None;
    for position in positions {
        if previous == Some(position) {
            return Err(WorldPersistenceError::DuplicateChunkPosition { position });
        }
        let chunk = load_chunk(storage, position)?;
        world.insert_chunk(chunk);
        previous = Some(position);
    }
    Ok((metadata, world))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Block, TerrainConfig};
    use std::collections::HashMap;

    #[derive(Debug, Default)]
    struct MemoryStorage {
        files: HashMap<WorldFile, Vec<u8>>,
        fail_writes: bool,
        transaction_active: bool,
        transactions_started: usize,
    }

    impl WorldStorage for MemoryStorage {
        type Error = &'static str;

        fn read(&mut self, file: WorldFile) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(self.files.get(&file).cloned())
        }

        fn write_atomic(&mut self, file: WorldFile, bytes: &[u8]) -> Result<(), Self::Error> {
            if self.fail_writes {
                return Err("simulated write failure");
            }
            self.files.insert(file, bytes.to_vec());
            Ok(())
        }

        fn list_chunks(&mut self) -> Result<Vec<ChunkPosition>, Self::Error> {
            Ok(self
                .files
                .keys()
                .filter_map(|file| match file {
                    WorldFile::Chunk(position) => Some(*position),
                    WorldFile::Metadata => None,
                })
                .collect())
        }

        fn with_transaction<R, E>(
            &mut self,
            operation: impl FnOnce(&mut Self) -> Result<R, E>,
        ) -> Result<Result<R, E>, Self::Error> {
            assert!(!self.transaction_active);
            self.transaction_active = true;
            self.transactions_started += 1;
            let result = operation(self);
            self.transaction_active = false;
            Ok(result)
        }
    }

    fn metadata() -> WorldMetadata {
        WorldMetadata::new(1234, TerrainConfig::default()).unwrap()
    }

    #[test]
    fn saves_and_loads_world_with_negative_chunk_coordinates() {
        let mut storage = MemoryStorage::default();
        let mut world = World::new();
        let position = ChunkPosition { x: -4, z: 7 };
        let mut chunk = Chunk::new(position);
        assert!(chunk.set(2, 10, 3, Block::GRASS));
        world.insert_chunk(chunk);

        assert_eq!(save_world(&mut storage, &mut world, metadata()), Ok(1));
        assert_eq!(world.dirty_chunk_count(), 0);
        assert_eq!(storage.transactions_started, 1);
        assert!(!storage.transaction_active);

        let (loaded_metadata, loaded_world) = load_world(&mut storage).unwrap();
        assert_eq!(storage.transactions_started, 2);
        assert!(!storage.transaction_active);
        assert_eq!(loaded_metadata, metadata());
        assert_eq!(loaded_world.chunk_count(), 1);
        assert_eq!(loaded_world.get_block(-62, 10, 115), Some(Block::GRASS));
        assert_eq!(loaded_world.dirty_chunk_count(), 0);
    }

    #[test]
    fn failed_chunk_write_does_not_mark_chunk_saved() {
        let mut storage = MemoryStorage {
            fail_writes: true,
            ..MemoryStorage::default()
        };
        let mut world = World::new();
        let position = ChunkPosition::default();
        let mut chunk = Chunk::new(position);
        assert!(chunk.set(1, 2, 3, Block::STONE));
        world.insert_chunk(chunk);

        assert_eq!(
            save_chunk(&mut storage, &mut world, position),
            Err(WorldPersistenceError::Storage("simulated write failure"))
        );
        assert_eq!(world.dirty_chunk_count(), 1);
    }

    #[test]
    fn dirty_save_skips_clean_chunks_and_saves_changed_chunks() {
        let mut storage = MemoryStorage::default();
        let mut world = World::new();
        let clean = ChunkPosition { x: 0, z: 0 };
        let dirty = ChunkPosition { x: 1, z: 0 };
        world.insert_chunk(Chunk::new(clean));
        let mut chunk = Chunk::new(dirty);
        assert!(chunk.set(0, 0, 0, Block::DIRT));
        world.insert_chunk(chunk);

        assert_eq!(save_dirty_chunks(&mut storage, &mut world), Ok(1));
        assert!(storage.files.contains_key(&WorldFile::Chunk(dirty)));
        assert!(!storage.files.contains_key(&WorldFile::Chunk(clean)));
        assert_eq!(world.dirty_chunk_count(), 0);
    }

    #[test]
    fn load_rejects_chunk_stored_under_the_wrong_coordinate() {
        let mut storage = MemoryStorage::default();
        storage
            .write_atomic(
                WorldFile::Chunk(ChunkPosition { x: 1, z: 2 }),
                &Chunk::new(ChunkPosition { x: 8, z: 9 }).to_bytes(),
            )
            .unwrap();

        assert!(matches!(
            load_chunk(&mut storage, ChunkPosition { x: 1, z: 2 }),
            Err(WorldPersistenceError::ChunkPositionMismatch {
                expected: ChunkPosition { x: 1, z: 2 },
                found: ChunkPosition { x: 8, z: 9 },
            })
        ));
    }

    #[test]
    fn missing_metadata_is_reported_without_creating_a_world() {
        let mut storage = MemoryStorage::default();
        assert_eq!(
            load_metadata(&mut storage),
            Err(WorldPersistenceError::MissingMetadata)
        );
    }

    #[test]
    fn load_rejects_duplicate_chunk_coordinates_from_storage_provider() {
        struct DuplicateListingStorage {
            inner: MemoryStorage,
            position: ChunkPosition,
        }

        impl WorldStorage for DuplicateListingStorage {
            type Error = &'static str;

            fn read(&mut self, file: WorldFile) -> Result<Option<Vec<u8>>, Self::Error> {
                self.inner.read(file)
            }

            fn write_atomic(&mut self, file: WorldFile, bytes: &[u8]) -> Result<(), Self::Error> {
                self.inner.write_atomic(file, bytes)
            }

            fn list_chunks(&mut self) -> Result<Vec<ChunkPosition>, Self::Error> {
                Ok(vec![self.position, self.position])
            }
        }

        let position = ChunkPosition { x: -3, z: 8 };
        let mut inner = MemoryStorage::default();
        inner
            .write_atomic(WorldFile::Metadata, &metadata().to_bytes())
            .unwrap();
        inner
            .write_atomic(WorldFile::Chunk(position), &Chunk::new(position).to_bytes())
            .unwrap();
        let mut storage = DuplicateListingStorage { inner, position };

        assert!(matches!(
            load_world(&mut storage),
            Err(WorldPersistenceError::DuplicateChunkPosition { position: found })
                if found == position
        ));
    }

    #[test]
    fn rejects_chunk_listing_over_the_runtime_resident_limit() {
        struct OversizedListingStorage;

        impl WorldStorage for OversizedListingStorage {
            type Error = &'static str;

            fn read(&mut self, file: WorldFile) -> Result<Option<Vec<u8>>, Self::Error> {
                match file {
                    WorldFile::Metadata => Ok(Some(metadata().to_bytes().to_vec())),
                    WorldFile::Chunk(_) => Ok(None),
                }
            }

            fn write_atomic(&mut self, _file: WorldFile, _bytes: &[u8]) -> Result<(), Self::Error> {
                Ok(())
            }

            fn list_chunks(&mut self) -> Result<Vec<ChunkPosition>, Self::Error> {
                Ok((0..=MAX_LOADED_CHUNKS)
                    .map(|x| ChunkPosition { x: x as i32, z: 0 })
                    .collect())
            }
        }

        assert!(matches!(
            load_world(&mut OversizedListingStorage),
            Err(WorldPersistenceError::TooManyChunks {
                found,
                maximum: MAX_LOADED_CHUNKS
            }) if found == MAX_LOADED_CHUNKS + 1
        ));
    }

    #[test]
    fn world_chunk_positions_are_loaded_from_storage_in_stable_order() {
        let mut storage = MemoryStorage::default();
        for position in [
            ChunkPosition { x: 3, z: 0 },
            ChunkPosition { x: -1, z: 4 },
            ChunkPosition { x: -1, z: -2 },
        ] {
            storage
                .write_atomic(WorldFile::Chunk(position), &Chunk::new(position).to_bytes())
                .unwrap();
        }
        storage
            .write_atomic(WorldFile::Metadata, &metadata().to_bytes())
            .unwrap();

        let (_, world) = load_world(&mut storage).unwrap();
        assert_eq!(
            world.chunk_positions(),
            vec![
                ChunkPosition { x: -1, z: -2 },
                ChunkPosition { x: -1, z: 4 },
                ChunkPosition { x: 3, z: 0 },
            ]
        );
    }

    #[test]
    fn interrupted_multi_chunk_save_acknowledges_only_completed_chunks() {
        struct FailAfterOneWrite {
            inner: MemoryStorage,
            remaining_successful_writes: usize,
        }

        impl WorldStorage for FailAfterOneWrite {
            type Error = &'static str;

            fn read(&mut self, file: WorldFile) -> Result<Option<Vec<u8>>, Self::Error> {
                self.inner.read(file)
            }

            fn write_atomic(&mut self, file: WorldFile, bytes: &[u8]) -> Result<(), Self::Error> {
                if self.remaining_successful_writes == 0 {
                    return Err("simulated interruption during multi-chunk save");
                }
                self.remaining_successful_writes -= 1;
                self.inner.write_atomic(file, bytes)
            }

            fn list_chunks(&mut self) -> Result<Vec<ChunkPosition>, Self::Error> {
                self.inner.list_chunks()
            }
        }

        let positions = [
            ChunkPosition { x: -1, z: 0 },
            ChunkPosition { x: 0, z: 0 },
            ChunkPosition { x: 1, z: 0 },
        ];
        let mut world = World::new();
        for position in positions {
            let mut chunk = Chunk::new(position);
            assert!(chunk.set(1, 2, 3, Block::STONE));
            world.insert_chunk(chunk);
        }

        let mut storage = FailAfterOneWrite {
            inner: MemoryStorage::default(),
            remaining_successful_writes: 1,
        };

        assert_eq!(
            save_dirty_chunks(&mut storage, &mut world),
            Err(WorldPersistenceError::Storage(
                "simulated interruption during multi-chunk save"
            ))
        );

        assert!(storage
            .inner
            .files
            .contains_key(&WorldFile::Chunk(positions[0])));
        assert!(!storage
            .inner
            .files
            .contains_key(&WorldFile::Chunk(positions[1])));
        assert!(!storage
            .inner
            .files
            .contains_key(&WorldFile::Chunk(positions[2])));
        assert!(!world.get_chunk(positions[0]).unwrap().is_dirty());
        assert!(world.get_chunk(positions[1]).unwrap().is_dirty());
        assert!(world.get_chunk(positions[2]).unwrap().is_dirty());
        assert_eq!(world.dirty_chunk_count(), 2);
    }
}
