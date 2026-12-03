//! JNI-backed adapter implementing the portable Rust WorldStorage contract.
//!
//! Android document operations remain in Java/SAF. This module marshals
//! logical file keys and byte arrays across JNI; it never creates filesystem
//! paths or uses app-private storage.

use jni::objects::{JByteArray, JObject, JValue};
use jni::JNIEnv;
use rustoria_world::{
    load_world, save_world, Block, Chunk, ChunkPosition, TerrainConfig, World, WorldFile,
    WorldMetadata, WorldStorage,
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

    fn read(&mut self, file: WorldFile) -> Result<Option<Vec<u8>>, Self::Error> {
        self.read_named(&Self::file_name(file))
    }

    fn write_atomic(&mut self, file: WorldFile, bytes: &[u8]) -> Result<(), Self::Error> {
        self.write_named(&Self::file_name(file), bytes)
    }

    fn list_chunks(&mut self) -> Result<Vec<ChunkPosition>, Self::Error> {
        self.list_chunk_positions()
    }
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
