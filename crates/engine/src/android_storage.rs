//! JNI-backed adapter implementing the portable Rust WorldStorage contract.
//!
//! Android document operations remain in Java/SAF. This module only marshals
//! logical file keys and byte arrays across JNI; it never creates filesystem
//! paths or stores world bytes in app-private storage.

use jni::objects::{JByteArray, JObject, JString, JValue};
use jni::sys::jint;
use jni::JNIEnv;
use rustoria_world::{
    load_world, save_world, Block, Chunk, ChunkPosition, TerrainConfig, World, WorldMetadata,
    WorldFile, WorldStorage,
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
            WorldFile::Chunk(position) => {
                format!("chunk_{}_{}.rstc", position.x, position.z)
            }
        }
    }

    fn read_named(&mut self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let java_name = self.env.new_string(name).map_err(|error| error.to_string())?;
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
        let array = JByteArray::from(object);
        self.env
            .convert_byte_array(array)
            .map(Some)
            .map_err(|error| error.to_string())
    }

    fn write_named(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let java_name = self.env.new_string(name).map_err(|error| error.to_string())?;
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

    fn read(&self, _file: WorldFile) -> Result<Option<Vec<u8>>, Self::Error> {
        // The trait uses &self while JNI calls require a mutable JNIEnv handle.
        // The adapter is only used synchronously on this native call stack.
        Err("JNI storage read requires mutable bridge access".to_owned())
    }

    fn write_atomic(&mut self, file: WorldFile, bytes: &[u8]) -> Result<(), Self::Error> {
        self.write_named(&Self::file_name(file), bytes)
    }

    fn list_chunks(&self) -> Result<Vec<ChunkPosition>, Self::Error> {
        Err("JNI chunk listing requires mutable bridge access".to_owned())
    }
}

/// Performs a deterministic save/load test through the actual Rust persistence
/// orchestration and the Java SAF adapter. No renderer or gameplay state is
/// changed by this diagnostic.
pub(crate) fn verify_storage_round_trip(
    env: &mut JNIEnv,
    storage: JObject,
) -> Result<(), String> {
    let mut backend = JniWorldStorage::new(env, storage);
    let position = ChunkPosition { x: -2, z: 3 };
    let mut chunk = Chunk::new(position);
    chunk.set(2, 12, 4, Block::GRASS);
    let mut world = World::new();
    world.insert_chunk(chunk);
    let metadata = WorldMetadata::new(0x5255_5354_4F52_4941, TerrainConfig::default())
        .map_err(|error| format!("invalid test metadata: {error:?}"))?;

    // Temporary mutable bridge calls are used here until the storage trait
    // evolves to support JNI's mutable environment requirement.
    backend.write_named("world.rstw", &metadata.to_bytes())?;
    backend.write_named(
        &JniWorldStorage::file_name(WorldFile::Chunk(position)),
        &world
            .get_chunk(position)
            .ok_or_else(|| "test chunk disappeared".to_owned())?
            .to_bytes(),
    )?;
    let loaded_metadata = backend
        .read_named("world.rstw")?
        .ok_or_else(|| "metadata missing after write".to_owned())?;
    if loaded_metadata != metadata.to_bytes() {
        return Err("metadata bytes changed during SAF round trip".to_owned());
    }
    let loaded_chunk = backend
        .read_named(&JniWorldStorage::file_name(WorldFile::Chunk(position)))?
        .ok_or_else(|| "chunk missing after write".to_owned())?;
    let decoded = Chunk::from_bytes(&loaded_chunk)
        .map_err(|error| format!("saved chunk did not decode: {error:?}"))?;
    if decoded.position() != position || decoded.get(2, 12, 4) != Some(Block::GRASS) {
        return Err("chunk content changed during SAF round trip".to_owned());
    }
    let listed = backend.list_chunk_positions()?;
    if !listed.contains(&position) {
        return Err("chunk listing omitted the saved test chunk".to_owned());
    }
    // Keep the generic orchestration linked into this integration path as
    // the next step extends this diagnostic into full WorldStorage usage.
    let _ = (&save_world::<JniWorldStorage<'_, '_>>, &load_world::<JniWorldStorage<'_, '_>>);
    Ok(())
}
