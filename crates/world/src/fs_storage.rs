//! Desktop/test filesystem adapter.
//!
//! This adapter is intentionally not compiled for Android. Android must use a
//! SAF-backed `WorldStorage` implementation rooted at the user's selected
//! shared-storage directory.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{
    ChunkPosition, WorldFile, WorldStorage, CHUNK_ENCODED_SIZE, LEGACY_WORLD_METADATA_SIZE,
    MAX_LOADED_CHUNKS, PREVIOUS_WORLD_METADATA_SIZE, WORLD_METADATA_SIZE, WORLD_V3_METADATA_SIZE,
    LEGACY_CHUNK_ENCODED_SIZE,
};

static TEMP_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct FsWorldStorage {
    world_directory: PathBuf,
}

impl FsWorldStorage {
    /// Bind this adapter to one already-selected world directory.
    ///
    /// The caller chooses the root. This module never chooses an Android
    /// app-private or `Android/data` location on the caller's behalf.
    pub fn new(world_directory: impl Into<PathBuf>) -> Self {
        Self {
            world_directory: world_directory.into(),
        }
    }

    pub fn world_directory(&self) -> &Path {
        &self.world_directory
    }

    fn path_for(&self, file: WorldFile) -> PathBuf {
        match file {
            WorldFile::Metadata => self.world_directory.join("world.rstw"),
            WorldFile::Chunk(position) => self
                .world_directory
                .join("chunks")
                .join(format!("chunk_{}_{}.rstc", position.x, position.z)),
        }
    }
}

impl WorldStorage for FsWorldStorage {
    type Error = io::Error;

    fn read(&mut self, file: WorldFile) -> Result<Option<Vec<u8>>, Self::Error> {
        let path = self.path_for(file);
        let maximum = match file {
            WorldFile::Metadata => WORLD_METADATA_SIZE,
            WorldFile::Chunk(_) => CHUNK_ENCODED_SIZE,
        };
        let mut input = match File::open(path) {
            Ok(input) => input,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut bytes = Vec::with_capacity(maximum);
        std::io::Read::by_ref(&mut input)
            .take(maximum as u64 + 1)
            .read_to_end(&mut bytes)?;
        let valid_length = match file {
            WorldFile::Metadata => matches!(
                bytes.len(),
                LEGACY_WORLD_METADATA_SIZE
                    | PREVIOUS_WORLD_METADATA_SIZE
                    | WORLD_V3_METADATA_SIZE
                    | WORLD_METADATA_SIZE
            ),
            WorldFile::Chunk(_) => {
                bytes.len() == LEGACY_CHUNK_ENCODED_SIZE || bytes.len() == maximum
            },
        };
        if !valid_length {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "world file does not match a supported encoded size",
            ));
        }
        Ok(Some(bytes))
    }

    fn write_atomic(&mut self, file: WorldFile, bytes: &[u8]) -> Result<(), Self::Error> {
        let maximum = match file {
            WorldFile::Metadata => WORLD_METADATA_SIZE,
            WorldFile::Chunk(_) => CHUNK_ENCODED_SIZE,
        };
        if bytes.len() != maximum {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "world file does not match its exact encoded size",
            ));
        }
        let destination = self.path_for(file);
        let parent = destination
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing parent folder"))?;
        fs::create_dir_all(parent)?;

        let file_name = destination
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid file name"))?;

        let (temporary, mut file) = loop {
            let sequence = TEMP_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let candidate = parent.join(format!(".{file_name}.tmp-{sequence}"));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(file) => break (candidate, file),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        };

        let write_result = (|| {
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary, &destination)?;
            sync_directory(parent)?;
            Ok(())
        })();

        if write_result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        write_result
    }

    fn list_chunks(&mut self) -> Result<Vec<ChunkPosition>, Self::Error> {
        let directory = self.world_directory.join("chunks");
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };

        let mut positions = Vec::new();
        for entry in entries {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let Some(stem) = name
                .strip_prefix("chunk_")
                .and_then(|value| value.strip_suffix(".rstc"))
            else {
                continue;
            };
            let Some((x, z)) = stem.split_once('_') else {
                continue;
            };
            let (Ok(x), Ok(z)) = (x.parse::<i32>(), z.parse::<i32>()) else {
                continue;
            };
            if positions.len() >= MAX_LOADED_CHUNKS {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "world contains more chunks than the supported resident limit",
                ));
            }
            positions.push(ChunkPosition { x, z });
        }
        positions.sort_unstable_by_key(|position| (position.x, position.z));
        Ok(positions)
    }
}

#[cfg(unix)]
fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(not(unix))]
fn sync_directory(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{load_world, save_world, Block, Chunk, TerrainConfig, World, WorldMetadata};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temporary_world_directory() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock must be after epoch")
            .as_nanos();
        std::env::temp_dir().join(format!("rustoria-world-storage-{nonce}"))
    }

    #[test]
    fn filesystem_adapter_round_trips_world_and_replaces_chunk_atomically() {
        let directory = temporary_world_directory();
        let mut storage = FsWorldStorage::new(&directory);
        let position = ChunkPosition { x: -2, z: 5 };
        let mut chunk = Chunk::new(position);
        assert!(chunk.set(3, 8, 4, Block::STONE));
        let mut world = World::new();
        world.insert_chunk(chunk);
        let metadata = WorldMetadata::new(77, TerrainConfig::default()).unwrap();

        assert_eq!(save_world(&mut storage, &mut world, metadata).unwrap(), 1);
        assert_eq!(world.dirty_chunk_count(), 0);
        let (loaded_metadata, loaded_world) = load_world(&mut storage).unwrap();
        assert_eq!(loaded_metadata, metadata);
        assert_eq!(loaded_world.get_block(-29, 8, 84), Some(Block::STONE));

        let mut changed = loaded_world.get_chunk(position).unwrap().clone();
        assert!(changed.set(3, 8, 4, Block::DIRT));
        let mut replacement_world = World::new();
        replacement_world.insert_chunk(changed);
        crate::save_chunk(&mut storage, &mut replacement_world, position).unwrap();

        let (_, reloaded) = load_world(&mut storage).unwrap();
        assert_eq!(reloaded.get_block(-29, 8, 84), Some(Block::DIRT));

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn filesystem_writer_rejects_invalid_size_without_replacing_good_file() {
        let directory = temporary_world_directory();
        let mut storage = FsWorldStorage::new(&directory);
        let valid = crate::WorldMetadata::default_for_seed(9).to_bytes();
        storage.write_atomic(WorldFile::Metadata, &valid).unwrap();

        assert_eq!(
            storage
                .write_atomic(WorldFile::Metadata, &[1, 2, 3])
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            storage.read(WorldFile::Metadata).unwrap(),
            Some(valid.to_vec())
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn filesystem_reader_rejects_oversized_world_files_before_unbounded_read() {
        let directory = temporary_world_directory();
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join("world.rstw"),
            vec![0_u8; WORLD_METADATA_SIZE + 1],
        )
        .unwrap();
        let mut storage = FsWorldStorage::new(&directory);

        assert_eq!(
            storage.read(WorldFile::Metadata).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn missing_world_directory_is_an_empty_chunk_listing() {
        let directory = temporary_world_directory();
        let mut storage = FsWorldStorage::new(&directory);
        assert_eq!(storage.list_chunks().unwrap(), Vec::<ChunkPosition>::new());
    }
    #[test]
    fn filesystem_adapter_reads_legacy_chunk_for_height_migration() {
        let directory = temporary_world_directory();
        fs::create_dir_all(directory.join("chunks")).unwrap();
        let position = ChunkPosition { x: -1, z: 2 };
        let mut legacy = vec![0_u8; LEGACY_CHUNK_ENCODED_SIZE];
        legacy[0..4].copy_from_slice(b"RSTC");
        legacy[4..6].copy_from_slice(&1_u16.to_le_bytes());
        legacy[6..10].copy_from_slice(&position.x.to_le_bytes());
        legacy[10..14].copy_from_slice(&position.z.to_le_bytes());
        legacy[14..18].copy_from_slice(&(crate::LEGACY_CHUNK_BLOCK_COUNT as u32).to_le_bytes());
        fs::write(
            directory.join("chunks").join("chunk_-1_2.rstc"),
            legacy,
        )
        .unwrap();

        let mut storage = FsWorldStorage::new(&directory);
        let bytes = storage.read(WorldFile::Chunk(position)).unwrap().unwrap();
        let migrated = crate::Chunk::from_bytes(&bytes).unwrap();
        assert_eq!(migrated.position(), position);
        assert_eq!(migrated.get(0, 64, 0), Some(crate::Block::AIR));
        assert_eq!(migrated.to_bytes().len(), CHUNK_ENCODED_SIZE);

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn filesystem_adapter_reads_legacy_metadata_for_safe_migration() {
        let directory = temporary_world_directory();
        fs::create_dir_all(&directory).unwrap();
        let current = WorldMetadata::default_for_seed(77).to_bytes();
        let mut legacy = current[..LEGACY_WORLD_METADATA_SIZE].to_vec();
        legacy[4..6].copy_from_slice(&1_u16.to_le_bytes());
        fs::write(directory.join("world.rstw"), legacy).unwrap();

        let mut storage = FsWorldStorage::new(&directory);
        let bytes = storage.read(WorldFile::Metadata).unwrap().unwrap();
        let migrated = WorldMetadata::from_bytes(&bytes).unwrap();
        assert_eq!(migrated.seed, 77);
        assert_eq!(migrated.player_state(), crate::PlayerState::default());

        fs::remove_dir_all(directory).unwrap();
    }
}
