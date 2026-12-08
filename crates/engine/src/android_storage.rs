//! JNI-backed adapter implementing the portable Rust WorldStorage contract.
//!
//! Android document operations remain in Java/SAF. This module marshals
//! logical file keys and byte arrays across JNI; it never creates filesystem
//! paths or uses app-private storage.

use crate::{NativeGameplaySaveTicket, NativeTerrainSession, MAX_MOBILE_LOADED_CHUNKS};
use jni::objects::{JByteArray, JObject, JValue};
use jni::JNIEnv;
use rustoria_content_registry::BaseGameContent;
use rustoria_world::{
    commit_snapshot, load_world, save_world, Block, Chunk, ChunkPosition, GenerationWorldStorage,
    TerrainConfig, World, WorldFile, WorldMetadata, WorldSaveSnapshot, WorldSession, WorldStorage,
    MAX_LOADED_CHUNKS,
};

struct JniWorldStorage<'env, 'local> {
    env: &'env mut JNIEnv<'local>,
    storage: JObject<'local>,
}

impl<'env, 'local> JniWorldStorage<'env, 'local> {
    fn new(env: &'env mut JNIEnv<'local>, storage: JObject<'local>) -> Self {
        Self { env, storage }
    }

    fn file_name(file: WorldFile) -> String {
        match file {
            WorldFile::Metadata => "world.rstw".to_owned(),
            WorldFile::Chunk(position) => format!("chunk_{}_{}.rstc", position.x, position.z),
        }
    }

    fn read_named(&mut self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let java_name = self
            .env
            .new_string(name)
            .map_err(|error| error.to_string())?;
        let value = self
            .env
            .call_method(
                &self.storage,
                "readFile",
                "(Ljava/lang/String;)[B",
                &[JValue::Object(java_name.as_ref())],
            )
            .map_err(|error| error.to_string())?;
        let object = value.l().map_err(|error| error.to_string())?;
        if object.is_null() {
            return Ok(None);
        }
        self.env
            .convert_byte_array(JByteArray::from(object))
            .map(Some)
            .map_err(|error| error.to_string())
    }

    fn write_named(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let java_name = self
            .env
            .new_string(name)
            .map_err(|error| error.to_string())?;
        let java_bytes = self
            .env
            .byte_array_from_slice(bytes)
            .map_err(|error| error.to_string())?;
        self.env
            .call_method(
                &self.storage,
                "writeFile",
                "(Ljava/lang/String;[B)V",
                &[
                    JValue::Object(java_name.as_ref()),
                    JValue::Object(java_bytes.as_ref()),
                ],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn java_bytes(&mut self, bytes: &[u8]) -> Result<JByteArray<'local>, String> {
        self.env
            .byte_array_from_slice(bytes)
            .map_err(|error| error.to_string())
    }

    /// Cleanup is deliberately best-effort and runs only after manifest publication.
    /// The Rust planner chooses deletions; Java performs the SAF document operations.
    fn cleanup_obsolete_generations(&mut self, committed_generation: u64) {
        let result = self.env.call_method(
            &self.storage,
            "cleanupObsoleteGenerationFiles",
            "(J)I",
            &[JValue::Long(committed_generation as i64)],
        );
        if result.is_err() && self.env.exception_check().unwrap_or(false) {
            let _ = self.env.exception_clear();
        }
    }

    fn list_chunk_positions(&mut self) -> Result<Vec<ChunkPosition>, String> {
        let value = self
            .env
            .call_method(&self.storage, "listChunkCoordinates", "()[I", &[])
            .map_err(|error| error.to_string())?;
        let object = value.l().map_err(|error| error.to_string())?;
        if object.is_null() {
            return Err("Java storage returned a null chunk coordinate array".to_owned());
        }
        let array = jni::objects::JIntArray::from(object);
        let length = self
            .env
            .get_array_length(&array)
            .map_err(|error| error.to_string())?;
        if length % 2 != 0 {
            return Err("Java storage returned an incomplete chunk coordinate pair".to_owned());
        }
        if length as usize / 2 > MAX_LOADED_CHUNKS {
            return Err(format!(
                "Java storage returned more than {MAX_LOADED_CHUNKS} legacy chunks"
            ));
        }
        let mut coordinates = vec![0_i32; length as usize];
        self.env
            .get_int_array_region(&array, 0, &mut coordinates)
            .map_err(|error| error.to_string())?;
        Ok(coordinates
            .chunks_exact(2)
            .map(|pair| ChunkPosition {
                x: pair[0],
                z: pair[1],
            })
            .collect())
    }
}

impl WorldStorage for JniWorldStorage<'_, '_> {
    type Error = String;

    fn read(&mut self, file: WorldFile) -> Result<Option<Vec<u8>>, Self::Error> {
        self.read_named(&Self::file_name(file))
    }

    fn write_atomic(&mut self, file: WorldFile, bytes: &[u8]) -> Result<(), Self::Error> {
        self.write_named(&Self::file_name(file), bytes)
    }

    fn list_chunks(&mut self) -> Result<Vec<ChunkPosition>, Self::Error> {
        self.list_chunk_positions()
    }

    fn with_transaction<R, E>(
        &mut self,
        operation: impl FnOnce(&mut Self) -> Result<R, E>,
    ) -> Result<Result<R, E>, Self::Error> {
        if let Err(error) = self
            .env
            .call_method(&self.storage, "beginWorldTransaction", "()V", &[])
        {
            if self.env.exception_check().unwrap_or(false) {
                let _ = self.env.exception_clear();
            }
            return Err(error.to_string());
        }

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| operation(self)));
        if self.env.exception_check().unwrap_or(false) {
            let _ = self.env.exception_clear();
        }
        let unlock_result = self
            .env
            .call_method(&self.storage, "endWorldTransaction", "()V", &[])
            .map(|_| ())
            .map_err(|error| error.to_string());
        if unlock_result.is_err() && self.env.exception_check().unwrap_or(false) {
            let _ = self.env.exception_clear();
        }

        match result {
            Ok(operation_result) => match unlock_result {
                Ok(()) => Ok(operation_result),
                Err(error) => {
                    // An unlock failure is a storage/ownership failure even if
                    // the operation also failed. Never hide it as a domain error:
                    // the process-wide Java lock may otherwise remain held.
                    let _ = operation_result;
                    Err(error)
                }
            },
            Err(payload) => {
                let message = payload
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                    .unwrap_or("unknown panic");
                match unlock_result {
                    Ok(()) => Err(format!("world storage transaction panicked: {message}")),
                    Err(unlock_error) => Err(format!(
                        "world storage transaction panicked: {message}; transaction unlock failed: {unlock_error}"
                    )),
                }
            }
        }
    }
}

impl GenerationWorldStorage for JniWorldStorage<'_, '_> {
    type Error = String;

    fn read_committed_manifest(&mut self) -> Result<Option<Vec<u8>>, Self::Error> {
        let value = self
            .env
            .call_method(&self.storage, "readCommittedManifest", "()[B", &[])
            .map_err(|error| error.to_string())?;
        let object = value.l().map_err(|error| error.to_string())?;
        if object.is_null() {
            return Ok(None);
        }
        self.env
            .convert_byte_array(JByteArray::from(object))
            .map(Some)
            .map_err(|error| error.to_string())
    }

    fn write_generation_metadata(
        &mut self,
        generation: u64,
        bytes: &[u8],
    ) -> Result<(), Self::Error> {
        let array = self.java_bytes(bytes)?;
        self.env
            .call_method(
                &self.storage,
                "writeGenerationMetadata",
                "(J[B)V",
                &[
                    JValue::Long(generation as i64),
                    JValue::Object(array.as_ref()),
                ],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn read_generation_metadata(
        &mut self,
        generation: u64,
    ) -> Result<Option<Vec<u8>>, Self::Error> {
        let value = self
            .env
            .call_method(
                &self.storage,
                "readGenerationMetadata",
                "(J)[B",
                &[JValue::Long(generation as i64)],
            )
            .map_err(|error| error.to_string())?;
        let object = value.l().map_err(|error| error.to_string())?;
        if object.is_null() {
            return Ok(None);
        }
        self.env
            .convert_byte_array(JByteArray::from(object))
            .map(Some)
            .map_err(|error| error.to_string())
    }

    fn write_generation_chunk(
        &mut self,
        generation: u64,
        position: ChunkPosition,
        bytes: &[u8],
    ) -> Result<(), Self::Error> {
        let array = self.java_bytes(bytes)?;
        self.env
            .call_method(
                &self.storage,
                "writeGenerationChunk",
                "(JII[B)V",
                &[
                    JValue::Long(generation as i64),
                    JValue::Int(position.x),
                    JValue::Int(position.z),
                    JValue::Object(array.as_ref()),
                ],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn read_generation_chunk(
        &mut self,
        generation: u64,
        position: ChunkPosition,
    ) -> Result<Option<Vec<u8>>, Self::Error> {
        let value = self
            .env
            .call_method(
                &self.storage,
                "readGenerationChunk",
                "(JII)[B",
                &[
                    JValue::Long(generation as i64),
                    JValue::Int(position.x),
                    JValue::Int(position.z),
                ],
            )
            .map_err(|error| error.to_string())?;
        let object = value.l().map_err(|error| error.to_string())?;
        if object.is_null() {
            return Ok(None);
        }
        self.env
            .convert_byte_array(JByteArray::from(object))
            .map(Some)
            .map_err(|error| error.to_string())
    }

    fn write_generation_player(
        &mut self,
        generation: u64,
        bytes: &[u8],
    ) -> Result<(), Self::Error> {
        let array = self.java_bytes(bytes)?;
        self.env
            .call_method(
                &self.storage,
                "writeGenerationPlayer",
                "(J[B)V",
                &[
                    JValue::Long(generation as i64),
                    JValue::Object(array.as_ref()),
                ],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn read_generation_player(&mut self, generation: u64) -> Result<Option<Vec<u8>>, Self::Error> {
        let value = self
            .env
            .call_method(
                &self.storage,
                "readGenerationPlayer",
                "(J)[B",
                &[JValue::Long(generation as i64)],
            )
            .map_err(|error| error.to_string())?;
        let object = value.l().map_err(|error| error.to_string())?;
        if object.is_null() {
            return Ok(None);
        }
        self.env
            .convert_byte_array(JByteArray::from(object))
            .map(Some)
            .map_err(|error| error.to_string())
    }

    fn commit_manifest(&mut self, bytes: &[u8]) -> Result<(), Self::Error> {
        let array = self.java_bytes(bytes)?;
        self.env
            .call_method(
                &self.storage,
                "commitManifest",
                "([B)V",
                &[JValue::Object(array.as_ref())],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn with_transaction<R, E>(
        &mut self,
        operation: impl FnOnce(&mut Self) -> Result<R, E>,
    ) -> Result<Result<R, E>, Self::Error> {
        if let Err(error) = self
            .env
            .call_method(&self.storage, "beginWorldTransaction", "()V", &[])
        {
            if self.env.exception_check().unwrap_or(false) {
                let _ = self.env.exception_clear();
            }
            return Err(error.to_string());
        }

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| operation(self)));
        // A failed Java storage call may leave a pending exception. Clear it
        // before invoking the unlock method so the process-wide lock is never
        // stranded by JNI's pending-exception rules.
        if self.env.exception_check().unwrap_or(false) {
            let _ = self.env.exception_clear();
        }
        let unlock_result = self
            .env
            .call_method(&self.storage, "endWorldTransaction", "()V", &[])
            .map(|_| ())
            .map_err(|error| error.to_string());
        if unlock_result.is_err() && self.env.exception_check().unwrap_or(false) {
            let _ = self.env.exception_clear();
        }

        match result {
            Ok(operation_result) => match unlock_result {
                Ok(()) => Ok(operation_result),
                Err(error) => {
                    // An unlock failure is a storage/ownership failure even if
                    // the operation also failed. Never hide it as a domain error:
                    // the process-wide Java lock may otherwise remain held.
                    let _ = operation_result;
                    Err(error)
                }
            },
            Err(payload) => {
                let message = payload
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                    .unwrap_or("unknown panic");
                match unlock_result {
                    Ok(()) => Err(format!("snapshot transaction panicked: {message}")),
                    Err(unlock_error) => Err(format!(
                        "snapshot transaction panicked: {message}; transaction unlock failed: {unlock_error}"
                    )),
                }
            }
        }
    }
}

/// Opens an existing manifest/legacy world, or creates a new in-memory world
/// when neither committed metadata nor a manifest exists. A corrupt manifest
/// or legacy record is an error; it is never silently replaced with a new world.
pub(crate) fn open_or_create_world_session<'local>(
    env: &mut JNIEnv<'local>,
    storage: JObject<'local>,
    seed: u64,
) -> Result<WorldSession, String> {
    let mut backend = JniWorldStorage::new(env, storage);
    WorldSession::open_or_create(&mut backend, seed)
        .map_err(|error| format!("could not open or create world safely: {error:?}"))
}

/// Commits an immutable snapshot on the calling worker thread. The JNIEnv is
/// supplied by that thread's JNI entry point and is never moved across threads.
pub(crate) fn commit_world_save_snapshot<'local>(
    env: &mut JNIEnv<'local>,
    storage: JObject<'local>,
    saved: &WorldSaveSnapshot,
) -> Result<(), String> {
    let mut backend = JniWorldStorage::new(env, storage);
    let manifest = commit_snapshot(&mut backend, saved.generation, &saved.snapshot)
        .map_err(|error| format!("background world snapshot commit failed: {error:?}"))?;
    backend.cleanup_obsolete_generations(manifest.generation());
    Ok(())
}

/// Opens the last committed built-in world, or creates a new native session.
pub(crate) fn load_or_create_native_session<'local>(
    env: &mut JNIEnv<'local>,
    storage: JObject<'local>,
    seed: u64,
) -> Result<NativeTerrainSession, String> {
    let mut backend = JniWorldStorage::new(env, storage);
    let has_manifest = backend.read_committed_manifest()?.is_some();
    if !has_manifest {
        let legacy_chunk_count = backend
            .list_chunks()
            .map_err(|error| format!("could not inspect legacy world size: {error}"))?
            .len();
        if legacy_chunk_count > MAX_MOBILE_LOADED_CHUNKS {
            return Err(format!(
                "legacy world has {legacy_chunk_count} chunks; this mobile runtime supports at most {MAX_MOBILE_LOADED_CHUNKS}"
            ));
        }
        let legacy = WorldSession::open_or_create(&mut backend, seed)
            .map_err(|error| format!("{error:?}"))?;
        return NativeTerrainSession::from_session(legacy).map_err(|error| format!("{error:?}"));
    }

    match NativeTerrainSession::load_committed_stable(&mut backend, &BaseGameContent::new().blocks)
    {
        Ok((_, session)) => Ok(session),
        Err(crate::NativeGameplayLoadError::Load(
            rustoria_gameplay::session::CommittedSessionLoadError::MissingPlayerSnapshot,
        )) => {
            // Version-1 manifests predate the separate stable player payload.
            // Keep their world and legacy player metadata intact rather than
            // treating the save as corrupt or replacing it with a new world.
            let legacy = WorldSession::load(&mut backend).map_err(|error| format!("{error:?}"))?;
            NativeTerrainSession::from_session(legacy).map_err(|error| format!("{error:?}"))
        }
        Err(error) => Err(format!("{error:?}")),
    }
}

/// Commits an immutable gameplay snapshot without holding the live session mutex.
pub(crate) fn commit_gameplay_snapshot<'local>(
    env: &mut JNIEnv<'local>,
    storage: JObject<'local>,
    ticket: &mut NativeGameplaySaveTicket,
) -> Result<u64, String> {
    let mut backend = JniWorldStorage::new(env, storage);
    let manifest = rustoria_world::commit_next_snapshot(&mut backend, ticket.snapshot())
        .map_err(|error| format!("{error:?}"))?;
    ticket.mark_committed(manifest.generation());
    backend.cleanup_obsolete_generations(manifest.generation());
    Ok(manifest.generation())
}

/// Exercises the generation commit point and verified load through the real SAF adapter.
pub(crate) fn verify_generation_snapshot_round_trip<'local>(
    env: &mut JNIEnv<'local>,
    storage: JObject<'local>,
) -> Result<(), String> {
    let mut backend = JniWorldStorage::new(env, storage);
    let metadata = WorldMetadata::new(0x5255_5354_4F52_4941, TerrainConfig::default())
        .map_err(|error| format!("invalid session test metadata: {error:?}"))?;
    let has_manifest = backend.read_committed_manifest()?.is_some();
    let has_legacy_metadata = backend.read(WorldFile::Metadata)?.is_some();
    let mut session = if has_manifest || has_legacy_metadata {
        WorldSession::open(&mut backend)
            .map_err(|error| format!("could not open committed/legacy world session: {error:?}"))?
    } else {
        WorldSession::create(metadata)
    };
    if session.metadata() != metadata {
        return Err("existing session metadata differs from the diagnostic world".to_owned());
    }

    let position = ChunkPosition { x: -3, z: 6 };
    let block_x = position.x * 16 + 4;
    let block_z = position.z * 16 + 2;
    if session.world().get_chunk(position).is_none() {
        session
            .insert_chunk(Chunk::new(position))
            .map_err(|error| format!("could not insert diagnostic chunk: {error:?}"))?;
    }
    let expected_block = if session.world().get_block(block_x, 9, block_z) == Some(Block::DIRT) {
        Block::STONE
    } else {
        Block::DIRT
    };
    session
        .edit_block(block_x, 9, block_z, expected_block)
        .map_err(|error| format!("diagnostic world edit failed: {error:?}"))?;

    session
        .close(&mut backend)
        .map_err(|error| format!("world session close/save failed: {error:?}"))?;
    let reopened = WorldSession::open(&mut backend)
        .map_err(|error| format!("world session reopen failed: {error:?}"))?;
    if reopened.metadata() != metadata {
        return Err("world session metadata changed after close/reopen".to_owned());
    }
    if reopened.world().get_block(block_x, 9, block_z) != Some(expected_block) {
        return Err("world session block changed after close/reopen".to_owned());
    }
    Ok(())
}

/// Runs the real Rust save/load orchestration through the Java SAF adapter.
/// The diagnostic world is isolated under the supplied adapter's world ID.
pub(crate) fn verify_storage_round_trip<'local>(
    env: &mut JNIEnv<'local>,
    storage: JObject<'local>,
) -> Result<(), String> {
    let mut backend = JniWorldStorage::new(env, storage);
    let position = ChunkPosition { x: -2, z: 3 };
    let mut chunk = Chunk::new(position);
    assert!(chunk.set(2, 12, 4, Block::GRASS));
    let mut world = World::new();
    world.insert_chunk(chunk);
    let metadata = WorldMetadata::new(0x5255_5354_4F52_4941, TerrainConfig::default())
        .map_err(|error| format!("invalid test metadata: {error:?}"))?;

    save_world(&mut backend, &mut world, metadata)
        .map_err(|error| format!("native save failed: {error:?}"))?;
    let (loaded_metadata, loaded_world) =
        load_world(&mut backend).map_err(|error| format!("native load failed: {error:?}"))?;

    if loaded_metadata != metadata {
        return Err("world metadata changed during JNI/SAF round trip".to_owned());
    }
    if loaded_world.get_block(-30, 12, 52) != Some(Block::GRASS) {
        return Err("world block changed during JNI/SAF round trip".to_owned());
    }
    Ok(())
}
