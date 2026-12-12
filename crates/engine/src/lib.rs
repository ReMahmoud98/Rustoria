//! Rustoria's top-level Rust engine and application-state facade.
//!
//! Gameplay, world simulation, input mapping, navigation state and session
//! orchestration are authoritative in Rust. Android-specific JNI and SAF
//! adapters forward platform events and storage operations at the OS boundary.

pub use frame_budget::{FrameBudgetController, FrameWorkBudget};
pub use frame_metrics::{FrameMetrics, FrameTimeWindow};
pub use rustoria_industry as industry;
pub use rustoria_renderer as renderer;
pub use rustoria_world as world;

pub mod app_shell;
pub mod frame_budget;
pub mod frame_metrics;
pub mod frame_pacing;
mod generation_worker_pool;
pub mod industry_runtime;
pub mod mesh_jobs;
pub mod mesh_worker_pool;
pub mod native_session;
pub mod terrain_runtime;
pub mod ui_presentation;
pub mod world_catalogue;
pub use industry_runtime::{
    ConveyorLaneId, ConveyorLaneSnapshot, ConveyorOutput, FluidPumpOrder, GeneratorEnergyTotals,
    IndustrialEnergyTotals, IndustrialError, IndustrialSimulation, IndustrialSimulationSnapshot,
    IndustrialTickReport, MachineCompletion, MachineInstanceId, MachineInstanceSnapshot,
    MachinePowerState, MachineWorkOrder, PowerEndpoint, PowerPoleId, PowerPoleSnapshot,
    StorageEnergyTotals, INDUSTRIAL_SNAPSHOT_VERSION, MAX_CONVEYOR_LANES, MAX_INDUSTRIAL_MACHINES,
    MAX_PENDING_CONVEYOR_OUTPUTS, MAX_POWER_POLES, MAX_WIRE_SPAN_BLOCKS,
};
pub use mesh_jobs::{MeshBuildInput, MeshBuildResult};
pub use mesh_worker_pool::{MeshWorkerPool, MAX_MESH_WORKERS, MAX_QUEUED_MESH_JOBS};
pub use native_session::{
    InventoryDragEndpoint, NativeGameplayLoadError, NativeGameplaySaveError,
    NativeGameplaySaveTicket, NativeSaveTicket, NativeTerrainSession, MAX_GPU_MESH_BYTES,
    MAX_GPU_RESIDENT_CHUNKS, MAX_MOBILE_LOADED_CHUNKS, MAX_NATURAL_SPAWN_ATTEMPTS_PER_BATCH,
    MAX_VILLAGER_RENDER_SNAPSHOT_BYTES,
};
pub use terrain_runtime::{
    PerformanceSettings, TerrainEditError, TerrainMemoryStats, TerrainRestoreError, TerrainRuntime,
    TerrainTickReport, MAX_PACKED_MESH_BYTES_PER_CHUNK,
};

#[cfg(any(target_os = "android", test))]
use rustoria_renderer::{build_chunk_mesh_greedy_with_neighbors, ChunkNeighbors};
#[cfg(any(target_os = "android", test))]
use rustoria_world::{ChunkPosition, TerrainGenerator};

#[cfg(target_os = "android")]
mod android_storage;

#[cfg(target_os = "android")]
use jni::objects::{
    JByteArray, JByteBuffer, JClass, JFloatArray, JIntArray, JObject, JObjectArray, JString,
};
#[cfg(target_os = "android")]
use jni::sys::{jboolean, jbyteArray, jfloat, jfloatArray, jint, jintArray, jobjectArray, jstring};
#[cfg(target_os = "android")]
use jni::JNIEnv;
#[cfg(target_os = "android")]
use std::sync::{Mutex, OnceLock};

/// Runs a native save/load round trip through the Java SAF document adapter.
/// This is a diagnostic integration entry point; it writes only to the
/// explicitly supplied world's storage adapter.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_MainActivity_nativeStorageRoundTrip<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    storage: JObject<'local>,
) -> jint {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        android_storage::verify_storage_round_trip(&mut env, storage)
    }));
    match result {
        Ok(Ok(())) => 0,
        Ok(Err(_)) => {
            let _ = env.exception_check().and_then(|pending| {
                if pending {
                    env.exception_clear()
                } else {
                    Ok(())
                }
            });
            -1
        }
        Err(_) => {
            let _ = env.exception_check().and_then(|pending| {
                if pending {
                    env.exception_clear()
                } else {
                    Ok(())
                }
            });
            -2
        }
    }
}

/// Runs a generation-scoped snapshot commit/load round trip through Java SAF.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_MainActivity_nativeGenerationStorageRoundTrip<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    storage: JObject<'local>,
) -> jint {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        android_storage::verify_generation_snapshot_round_trip(&mut env, storage)
    }));
    match result {
        Ok(Ok(())) => 0,
        Ok(Err(_)) => {
            let _ = env.exception_check().and_then(|pending| {
                if pending {
                    env.exception_clear()
                } else {
                    Ok(())
                }
            });
            -1
        }
        Err(_) => {
            let _ = env.exception_check().and_then(|pending| {
                if pending {
                    env.exception_clear()
                } else {
                    Ok(())
                }
            });
            -2
        }
    }
}

#[cfg(any(target_os = "android", test))]
/// Builds a compact, non-indexed 3×3 terrain window for GLES2.
///
/// Each emitted vertex is ten bytes: native-endian u16 XYZ, RGB, and one padding byte. This
/// preserves the Y=256 top boundary while keeping transfers compact.
fn preview_terrain_packed_vertices(seed: u64, center_x: i32, center_z: i32) -> Vec<i8> {
    const MAX_PREVIEW_BYTES: usize = 1_500_000;
    let generator = TerrainGenerator::new(seed);
    let mut chunks = Vec::with_capacity(9);
    for dz in -1..=1 {
        for dx in -1..=1 {
            let Some(x) = center_x.checked_add(dx) else {
                return Vec::new();
            };
            let Some(z) = center_z.checked_add(dz) else {
                return Vec::new();
            };
            let Ok(chunk) = generator.generate_chunk(ChunkPosition { x, z }) else {
                return Vec::new();
            };
            chunks.push(chunk);
        }
    }

    let mut vertices = Vec::new();
    for index in 0..chunks.len() {
        let west = if index % 3 > 0 {
            Some(&chunks[index - 1])
        } else {
            None
        };
        let east = if index % 3 < 2 {
            Some(&chunks[index + 1])
        } else {
            None
        };
        let north = if index / 3 > 0 {
            Some(&chunks[index - 3])
        } else {
            None
        };
        let south = if index / 3 < 2 {
            Some(&chunks[index + 3])
        } else {
            None
        };
        let mesh = build_chunk_mesh_greedy_with_neighbors(
            &chunks[index],
            ChunkNeighbors {
                west,
                east,
                north,
                south,
            },
        );
        let chunk_x = ((index % 3) as u16).saturating_mul(16);
        let chunk_z = ((index / 3) as u16).saturating_mul(16);
        for index in mesh.indices {
            let vertex = mesh.vertices[index as usize];
            for coordinate in [
                chunk_x.saturating_add(vertex.position[0]),
                vertex.position[1],
                chunk_z.saturating_add(vertex.position[2]),
            ] {
                vertices.extend(coordinate.to_ne_bytes().map(|byte| byte as i8));
            }
            vertices.extend(vertex.color.map(|byte| byte as i8));
            vertices.push(0);
            if vertices.len() > MAX_PREVIEW_BYTES {
                return Vec::new();
            }
        }
    }
    vertices
}

/// Supplies compact packed terrain vertices to the GLES2 preview.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_GlesPreviewActivity_nativeTerrainMeshPacked<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    seed: jni::sys::jlong,
    center_x: jint,
    center_z: jint,
) -> jbyteArray {
    let result = std::panic::catch_unwind(|| {
        preview_terrain_packed_vertices(seed as u64, center_x, center_z)
    });
    let Ok(vertices) = result else {
        return std::ptr::null_mut();
    };
    if vertices.is_empty() || vertices.len() > i32::MAX as usize {
        return std::ptr::null_mut();
    }
    let Ok(array) = env.new_byte_array(vertices.len() as i32) else {
        return std::ptr::null_mut();
    };
    if env.set_byte_array_region(&array, 0, &vertices).is_err() {
        return std::ptr::null_mut();
    }
    array.into_raw()
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    #[test]
    fn packed_terrain_window_has_valid_compact_vertices() {
        let vertices = preview_terrain_packed_vertices(0x5255_5354_4F52_4941, 0, 0);
        assert!(!vertices.is_empty());
        assert_eq!(vertices.len() % rustoria_renderer::PACKED_VERTEX_STRIDE, 0);
        assert!(vertices.len() <= 1_500_000);
        // X/Z occupy the 3×3 window and Y remains within the chunk height.
        assert!(vertices
            .chunks_exact(rustoria_renderer::PACKED_VERTEX_STRIDE)
            .all(|v| {
                let x = u16::from_ne_bytes([v[0] as u8, v[1] as u8]);
                let y = u16::from_ne_bytes([v[2] as u8, v[3] as u8]);
                let z = u16::from_ne_bytes([v[4] as u8, v[5] as u8]);
                (0..=48).contains(&x) && (0..=256).contains(&y) && (0..=48).contains(&z)
            }));
    }

    #[test]
    fn packed_terrain_window_rejects_chunk_coordinate_overflow() {
        assert!(preview_terrain_packed_vertices(1, i32::MAX, 0).is_empty());
        assert!(preview_terrain_packed_vertices(1, 0, i32::MIN).is_empty());
    }

    #[test]
    fn packed_terrain_window_is_deterministic() {
        let first = preview_terrain_packed_vertices(77, -2, 3);
        let second = preview_terrain_packed_vertices(77, -2, 3);
        assert_eq!(first, second);
    }

    #[test]
    fn packed_vertices_preserve_256_height_with_less_than_half_float_payload() {
        let packed_bytes_per_vertex = rustoria_renderer::PACKED_VERTEX_STRIDE;
        let previous_float_bytes_per_vertex = 6 * std::mem::size_of::<f32>();
        assert!(packed_bytes_per_vertex * 2 < previous_float_bytes_per_vertex);
    }
}

/// Engine identity exposed to launchers, diagnostics, and tests.
pub const ENGINE_NAME: &str = "Rustoria";

/// Current workspace prototype version.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Stable C ABI smoke-test symbol for the first Android native-library build.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn rustoria_android_smoke_value() -> u32 {
    0x5253_5452
}

/// Process-wide Rust owner for the Android-rendered application shell.
#[cfg(target_os = "android")]
static APP_SHELL_STATE: OnceLock<Mutex<app_shell::AppShellState>> = OnceLock::new();

#[cfg(target_os = "android")]
fn app_shell_state() -> &'static Mutex<app_shell::AppShellState> {
    APP_SHELL_STATE.get_or_init(|| Mutex::new(app_shell::AppShellState::default()))
}

/// Navigates to a stable section ID. Invalid IDs are rejected without mutation.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_MainActivity_nativeShellNavigate(
    _env: JNIEnv,
    _class: JClass,
    section_id: jint,
) -> jint {
    let Ok(mut state) = app_shell_state().lock() else {
        return -1;
    };
    state.navigate_id(section_id).unwrap_or(-1) as jint
}

/// Sets the Rust-owned navigation drawer visibility.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_MainActivity_nativeShellSetDrawerOpen(
    _env: JNIEnv,
    _class: JClass,
    open: jboolean,
) -> jboolean {
    let Ok(mut state) = app_shell_state().lock() else {
        return 0;
    };
    state.set_drawer_open(open != 0);
    1
}

/// Returns the current Rust-owned application section ID.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_MainActivity_nativeShellCurrentSection(
    _env: JNIEnv,
    _class: JClass,
) -> jint {
    let Ok(state) = app_shell_state().lock() else {
        return -1;
    };
    state.current_section_id() as jint
}

/// Returns the Rust-owned launcher copy for a section:
/// navigation label, eyebrow, title, and description.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_MainActivity_nativeShellSectionDescriptor(
    mut env: JNIEnv,
    _class: JClass,
    section_id: jint,
) -> jobjectArray {
    let Some(section) = app_shell::AppSection::from_id(section_id) else {
        return std::ptr::null_mut();
    };
    let descriptor = section.descriptor();
    let values = [
        descriptor.navigation_label,
        descriptor.eyebrow,
        descriptor.title,
        descriptor.description,
    ];
    let Ok(output) =
        env.new_object_array(values.len() as jint, "java/lang/String", JObject::null())
    else {
        return std::ptr::null_mut();
    };
    for (index, value) in values.iter().enumerate() {
        let Ok(value) = env.new_string(*value) else {
            return std::ptr::null_mut();
        };
        if env
            .set_object_array_element(&output, index as jint, value)
            .is_err()
        {
            return std::ptr::null_mut();
        }
    }
    output.into_raw()
}

/// Returns the maximum number of legacy chunk filenames accepted from an Android provider.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeMaxLegacyChunkListingEntries(
    _env: JNIEnv,
    _class: JClass,
) -> jint {
    rustoria_world::MAX_LEGACY_CHUNK_LISTING_ENTRIES as jint
}

/// Parses, sorts, and duplicate-checks legacy chunk coordinates in Rust.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeLegacyChunkCoordinates(
    mut env: JNIEnv,
    _class: JClass,
    names: JObjectArray,
) -> jni::sys::jintArray {
    if names.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(length) = env.get_array_length(&names) else {
        return std::ptr::null_mut();
    };
    if length < 0 || length as usize > rustoria_world::MAX_LEGACY_CHUNK_LISTING_ENTRIES {
        return std::ptr::null_mut();
    }
    let mut values = Vec::with_capacity(length as usize);
    for index in 0..length {
        let Ok(object) = env.get_object_array_element(&names, index) else {
            return std::ptr::null_mut();
        };
        if object.is_null() {
            continue;
        }
        let value = JString::from(object);
        let Ok(value) = env.get_string(&value) else {
            return std::ptr::null_mut();
        };
        values.push(value.to_string_lossy().into_owned());
    }
    let Ok(coordinates) = rustoria_world::legacy_chunk_coordinates(values) else {
        return std::ptr::null_mut();
    };
    let mut flattened = Vec::with_capacity(coordinates.len() * 2);
    for (x, z) in coordinates {
        flattened.push(x);
        flattened.push(z);
    }
    let Ok(output) = env.new_int_array(flattened.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&output, 0, &flattened).is_err() {
        return std::ptr::null_mut();
    }
    output.into_raw()
}

/// Returns the maximum number of provider entries accepted by generation cleanup.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeMaxGenerationCleanupFiles(
    _env: JNIEnv,
    _class: JClass,
) -> jint {
    rustoria_world::MAX_GENERATION_CLEANUP_FILES as jint
}

/// Chooses obsolete generation files in Rust, preserving the committed and previous generation.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeObsoleteGenerationFiles<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    names: JObjectArray<'local>,
    manifest: JByteArray<'local>,
) -> jni::sys::jobjectArray {
    if names.is_null() || manifest.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(length) = env.get_array_length(&names) else {
        return std::ptr::null_mut();
    };
    if length < 0 || length as usize > rustoria_world::MAX_GENERATION_CLEANUP_FILES {
        return std::ptr::null_mut();
    }
    let mut values = Vec::with_capacity(length as usize);
    for index in 0..length {
        let Ok(object) = env.get_object_array_element(&names, index) else {
            return std::ptr::null_mut();
        };
        if object.is_null() {
            continue;
        }
        let value = JString::from(object);
        let Ok(value) = env.get_string(&value) else {
            return std::ptr::null_mut();
        };
        values.push(value.to_string_lossy().into_owned());
    }
    let Ok(manifest_bytes) = env.convert_byte_array(manifest) else {
        return std::ptr::null_mut();
    };
    let Ok(committed_manifest) = rustoria_world::WorldManifest::from_bytes(&manifest_bytes) else {
        return std::ptr::null_mut();
    };
    let Ok(obsolete) =
        rustoria_world::obsolete_generation_files(values, committed_manifest.generation())
    else {
        return std::ptr::null_mut();
    };
    let Ok(output) =
        env.new_object_array(obsolete.len() as jint, "java/lang/String", JObject::null())
    else {
        return std::ptr::null_mut();
    };
    for (index, name) in obsolete.iter().enumerate() {
        let Ok(value) = env.new_string(name) else {
            return std::ptr::null_mut();
        };
        if env
            .set_object_array_element(&output, index as jint, value)
            .is_err()
        {
            return std::ptr::null_mut();
        }
    }
    output.into_raw()
}

#[cfg(target_os = "android")]
fn android_jni_error(env: &mut JNIEnv<'_>, message: &str) -> jstring {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    env.new_string(message)
        .map(|value| value.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// Runs the Rust-owned atomic replacement state machine against Android SAF primitives.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeAtomicReplace<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    storage: JObject<'local>,
    name: JString<'local>,
    bytes: JByteArray<'local>,
) -> jstring {
    if storage.is_null() || name.is_null() || bytes.is_null() {
        return android_jni_error(&mut env, "Invalid atomic replacement arguments");
    }
    let Ok(name) = env.get_string(&name) else {
        return android_jni_error(&mut env, "Could not read the logical save filename");
    };
    let name = name.to_string_lossy().into_owned();
    let Ok(bytes) = env.convert_byte_array(bytes) else {
        return android_jni_error(&mut env, "Could not read the save payload");
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        android_storage::replace_world_document(&mut env, storage, &name, &bytes)
    }));
    let error = match result {
        Ok(Ok(())) => return std::ptr::null_mut(),
        Ok(Err(error)) => error,
        Err(_) => "Rust atomic document replacement failed unexpectedly".to_owned(),
    };
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    match env.new_string(error) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Runs the Rust-owned backup recovery state machine against Android SAF primitives.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeRecoverDocument<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    storage: JObject<'local>,
    name: JString<'local>,
) -> jstring {
    if storage.is_null() || name.is_null() {
        return android_jni_error(&mut env, "Invalid backup recovery arguments");
    }
    let Ok(name) = env.get_string(&name) else {
        return android_jni_error(&mut env, "Could not read the logical save filename");
    };
    let name = name.to_string_lossy().into_owned();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        android_storage::recover_world_document(&mut env, storage, &name)
    }));
    let error = match result {
        Ok(Ok(())) => return std::ptr::null_mut(),
        Ok(Err(error)) => error,
        Err(_) => "Rust backup recovery failed unexpectedly".to_owned(),
    };
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    match env.new_string(error) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Returns Rust-owned minimum/maximum byte bounds for a logical world storage file.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeWorldFileBounds(
    mut env: JNIEnv,
    _class: JClass,
    name: JString,
) -> jni::sys::jlong {
    if name.is_null() {
        return 0;
    }
    let Ok(name) = env.get_string(&name) else {
        return 0;
    };
    let Some((minimum, maximum)) =
        rustoria_world::world_file_size_bounds(name.to_string_lossy().as_ref())
    else {
        return 0;
    };
    ((minimum as u64) << 32 | maximum as u64) as jni::sys::jlong
}

/// Returns the maximum number of directory entries accepted from an Android provider.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeMaxWorldCatalogueEntries(
    _env: JNIEnv,
    _class: JClass,
) -> jint {
    world_catalogue::MAX_WORLD_CATALOGUE_ENTRIES as jint
}

/// Filters, sorts, and duplicate-checks world IDs using Rust-owned catalogue policy.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeSortWorldIds(
    mut env: JNIEnv,
    _class: JClass,
    ids: JObjectArray,
) -> jni::sys::jobjectArray {
    if ids.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(length) = env.get_array_length(&ids) else {
        return std::ptr::null_mut();
    };
    if length < 0 || length as usize > world_catalogue::MAX_WORLD_CATALOGUE_ENTRIES {
        return std::ptr::null_mut();
    }
    let mut values = Vec::with_capacity(length as usize);
    for index in 0..length {
        let Ok(object) = env.get_object_array_element(&ids, index) else {
            return std::ptr::null_mut();
        };
        if object.is_null() {
            continue;
        }
        let value = JString::from(object);
        let Ok(value) = env.get_string(&value) else {
            return std::ptr::null_mut();
        };
        values.push(value.to_string_lossy().into_owned());
    }
    let Ok(sorted) = world_catalogue::sort_world_ids(values) else {
        return std::ptr::null_mut();
    };
    let Ok(output) =
        env.new_object_array(sorted.len() as jint, "java/lang/String", JObject::null())
    else {
        return std::ptr::null_mut();
    };
    for (index, value) in sorted.into_iter().enumerate() {
        let Ok(value) = env.new_string(value) else {
            return std::ptr::null_mut();
        };
        if env
            .set_object_array_element(&output, index as jint, value)
            .is_err()
        {
            return std::ptr::null_mut();
        }
    }
    output.into_raw()
}

/// Creates a new world catalogue identifier using Rust-owned uniqueness policy.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeNewWorldId(
    mut env: JNIEnv,
    _class: JClass,
) -> jni::sys::jstring {
    match env.new_string(world_catalogue::new_world_id()) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Validates a world catalogue identifier using Rust-owned path policy.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeIsValidWorldId(
    mut env: JNIEnv,
    _class: JClass,
    world_id: JString,
) -> jboolean {
    let Ok(value) = env.get_string(&world_id) else {
        return 0;
    };
    if world_catalogue::is_valid_world_id(value.to_string_lossy().as_ref()) {
        1
    } else {
        0
    }
}

/// JNI entry point called by the minimal Android shell.
///
/// Keep this function dependency-free: the two opaque pointers are the JNI
/// environment and activity instance supplied by the VM. The function only
/// returns the engine marker and does not retain either pointer.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_MainActivity_nativeSmoke(
    _env: *mut core::ffi::c_void,
    _activity: *mut core::ffi::c_void,
) -> i32 {
    rustoria_android_smoke_value() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_project_identity() {
        assert_eq!(ENGINE_NAME, "Rustoria");
        assert!(!ENGINE_VERSION.is_empty());
    }
}

#[cfg(target_os = "android")]
fn native_session_ptr(handle: jni::sys::jlong) -> Option<*mut Mutex<NativeTerrainSession>> {
    if handle == 0 {
        None
    } else {
        Some(handle as *mut Mutex<NativeTerrainSession>)
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCreate(
    _env: JNIEnv,
    _class: JClass,
    seed: jni::sys::jlong,
) -> jni::sys::jlong {
    std::panic::catch_unwind(|| {
        Box::into_raw(Box::new(Mutex::new(NativeTerrainSession::new(seed as u64))))
            as jni::sys::jlong
    })
    .unwrap_or(0)
}

/// Opens an existing SAF-backed world or creates a new session without
/// ever replacing an invalid existing save. The Java storage object remains
/// the platform boundary; world/session ownership stays in Rust.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCreateFromStorage<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    storage: JObject<'local>,
    seed: jni::sys::jlong,
) -> jni::sys::jlong {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        android_storage::open_or_create_world_session(&mut env, storage, seed as u64)
    }));
    match result {
        Ok(Ok(world)) => match NativeTerrainSession::from_session(world) {
            Ok(session) => Box::into_raw(Box::new(Mutex::new(session))) as jni::sys::jlong,
            Err(_) => 0,
        },
        Ok(Err(_)) | Err(_) => {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
            0
        }
    }
}

/// Persists first-person yaw/pitch on the native session owner thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeSetPlayerViewRotation(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    yaw_degrees: jfloat,
    pitch_degrees: jfloat,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session
        .set_player_view_rotation(yaw_degrees, pitch_degrees)
        .is_ok() as jni::sys::jboolean
}

/// Returns [x, y, z, yaw, pitch] from the authoritative Rust world session.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativePlayerPose(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jfloatArray {
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let pose = session.player_pose();
    let Ok(array) = env.new_float_array(pose.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_float_array_region(&array, 0, &pose).is_err() {
        return std::ptr::null_mut();
    }
    array.into_raw()
}

/// Returns bounded little-endian render records for authoritative dropped item stacks.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeDroppedItemRenderSnapshot(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jbyteArray {
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let bytes = session.dropped_item_render_snapshot();
    let Ok(length) = jint::try_from(bytes.len()) else {
        return std::ptr::null_mut();
    };
    let Ok(array) = env.new_byte_array(length) else {
        return std::ptr::null_mut();
    };
    let signed_bytes: Vec<jni::sys::jbyte> = bytes
        .into_iter()
        .map(|byte| byte as jni::sys::jbyte)
        .collect();
    if env.set_byte_array_region(&array, 0, &signed_bytes).is_err() {
        return std::ptr::null_mut();
    }
    array.into_raw()
}

/// Returns the authoritative player's normalized view direction as [x, y, z].
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativePlayerViewDirection(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jfloatArray {
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let direction = session.player_view_direction();
    let Ok(array) = env.new_float_array(direction.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_float_array_region(&array, 0, &direction).is_err() {
        return std::ptr::null_mut();
    }
    array.into_raw()
}

/// Advances the session-owned player using a bounded delta supplied by the game loop.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeStepPlayerMovement(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    strafe: jfloat,
    forward: jfloat,
    jump: jni::sys::jboolean,
    delta_seconds: jfloat,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    let input = rustoria_world::PlayerMovementInput {
        strafe,
        forward,
        jump: jump != 0,
    };
    session.step_player_movement(input, delta_seconds).is_ok() as jni::sys::jboolean
}

/// Returns the targeted block position as [x, y, z], or null when no block is hit.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeTargetedBlockPosition(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jintArray {
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let Some(position) = session.targeted_block_position() else {
        return std::ptr::null_mut();
    };
    let Ok(array) = env.new_int_array(3) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&array, 0, &position).is_err() {
        return std::ptr::null_mut();
    }
    array.into_raw()
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeBreakTargetedBlock(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.break_targeted_block() as jni::sys::jboolean
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativePlaceSelectedBlock(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.place_selected_block() as jni::sys::jboolean
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeSelectHotbarSlot(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    slot: jint,
) -> jni::sys::jboolean {
    let Ok(slot) = u8::try_from(slot) else {
        return 0;
    };
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.select_hotbar_slot(slot) as jni::sys::jboolean
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeConsumeSelectedFood(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.consume_selected_food() as jni::sys::jboolean
}

/// Captures a save payload on the native owner thread. Returns zero when
/// there is no immediate job, a positive opaque ticket on success, or -1 on error.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativePrepareSave(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    reason: jint,
) -> jni::sys::jlong {
    let reason = match reason {
        0 => rustoria_world::SaveReason::Autosave,
        1 => rustoria_world::SaveReason::Pause,
        2 => rustoria_world::SaveReason::Close,
        _ => return -1,
    };
    let Some(pointer) = native_session_ptr(handle) else {
        return -1;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return -1;
    };
    if session.request_save(reason).is_err() {
        return -1;
    }
    match session.prepare_next_save() {
        Ok(Some(ticket)) => Box::into_raw(Box::new(ticket)) as jni::sys::jlong,
        Ok(None) => 0,
        Err(_) => -1,
    }
}

/// Commits the immutable ticket on this JNI caller's thread. Java must call
/// nativeCompleteSave on the owner thread after this function returns.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCommitSaveSnapshot<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ticket_handle: jni::sys::jlong,
    storage: JObject<'local>,
) -> jint {
    if ticket_handle == 0 || ticket_handle == -1 || storage.is_null() {
        return -1;
    }
    let ticket = unsafe { &*(ticket_handle as *const NativeSaveTicket) };
    match android_storage::commit_world_save_snapshot(&mut env, storage, &ticket.snapshot) {
        Ok(()) => 0,
        Err(_) => {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
            -1
        }
    }
}

/// Completes and releases a save ticket on the native owner thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCompleteSave(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    ticket_handle: jni::sys::jlong,
    succeeded: jni::sys::jboolean,
) -> jni::sys::jboolean {
    if ticket_handle == 0 || ticket_handle == -1 {
        return 0;
    }
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    let ticket = unsafe { *Box::from_raw(ticket_handle as *mut NativeSaveTicket) };
    session.finish_save(ticket, succeeded != 0).is_ok() as jni::sys::jboolean
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCreateOrLoad<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    seed: jni::sys::jlong,
    storage: JObject<'local>,
) -> jni::sys::jlong {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        android_storage::load_or_create_native_session(&mut env, storage, seed as u64)
    }));
    match result {
        Ok(Ok(session)) => Box::into_raw(Box::new(Mutex::new(session))) as jni::sys::jlong,
        Ok(Err(error)) => {
            let _ = env.exception_check().and_then(|pending| {
                if pending {
                    env.exception_clear()
                } else {
                    Ok(())
                }
            });
            let _ = env.throw_new("java/lang/IllegalStateException", error);
            0
        }
        Err(_) => {
            let _ = env.exception_check().and_then(|pending| {
                if pending {
                    env.exception_clear()
                } else {
                    Ok(())
                }
            });
            let _ = env.throw_new(
                "java/lang/IllegalStateException",
                "Native world initialization failed unexpectedly",
            );
            0
        }
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativePrepareGameplaySave(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jni::sys::jlong {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        session.prepare_gameplay_save_ticket()
    })) {
        Ok(Ok(ticket)) => Box::into_raw(Box::new(ticket)) as jni::sys::jlong,
        _ => 0,
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCommitGameplaySaveSnapshot<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ticket_handle: jni::sys::jlong,
    storage: JObject<'local>,
) -> jni::sys::jlong {
    if ticket_handle == 0 {
        return 0;
    }
    let ticket = unsafe { &mut *(ticket_handle as *mut NativeGameplaySaveTicket) };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        android_storage::commit_gameplay_snapshot(&mut env, storage, ticket)
    })) {
        Ok(Ok(generation)) => generation as jni::sys::jlong,
        _ => 0,
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCompleteGameplaySave(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    ticket_handle: jni::sys::jlong,
    succeeded: jboolean,
) -> jint {
    if ticket_handle == 0 {
        return 0;
    }
    let ticket = unsafe { Box::from_raw(ticket_handle as *mut NativeGameplaySaveTicket) };
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        session.complete_gameplay_save_ticket(*ticket, succeeded != 0)
    })) {
        Ok(Some(true)) => 2,
        Ok(Some(false)) => 1,
        _ => 0,
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeDestroy(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) {
    if let Some(pointer) = native_session_ptr(handle) {
        // Java serializes close with every operation and calls it exactly once.
        unsafe {
            drop(Box::from_raw(pointer));
        }
    }
}

/// Returns renderer-owned GPU residency limits to the thin GLES adapter.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeGpuLimits(
    mut env: JNIEnv,
    _class: JClass,
) -> jintArray {
    let values = [
        MAX_GPU_MESH_BYTES as jint,
        MAX_GPU_RESIDENT_CHUNKS as jint,
        rustoria_renderer::MAX_RETIRED_GPU_BUFFERS as jint,
        MAX_PACKED_MESH_BYTES_PER_CHUNK as jint,
        rustoria_renderer::GLES_DRAW_RECORD_BYTES as jint,
        rustoria_renderer::PACKED_VERTEX_STRIDE as jint,
        rustoria_renderer::PACKED_POSITION_COMPONENTS as jint,
        rustoria_renderer::PACKED_POSITION_OFFSET as jint,
        rustoria_renderer::PACKED_COLOR_COMPONENTS as jint,
        rustoria_renderer::PACKED_COLOR_OFFSET as jint,
        rustoria_renderer::TARGET_OUTLINE_BYTES as jint,
    ];
    let Ok(output) = env.new_int_array(values.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&output, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    output.into_raw()
}

/// Returns the authoritative dropped-item CPU/GLES buffer contract.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeDroppedItemRenderLimits(
    mut env: JNIEnv,
    _class: JClass,
) -> jintArray {
    let values = [
        rustoria_renderer::MAX_DROPPED_ITEM_RECORDS as jint,
        rustoria_renderer::DROPPED_ITEM_RECORD_BYTES as jint,
        rustoria_renderer::DROPPED_ITEM_VERTICES_PER_STACK as jint,
        rustoria_renderer::PACKED_VERTEX_STRIDE as jint,
        12 as jint,
    ];
    let Ok(output) = env.new_int_array(values.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&output, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    output.into_raw()
}

/// Maps raw Android multi-pointer samples using the Rust gameplay gesture tracker.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeTouchEvent(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    action: jint,
    action_pointer_id: jint,
    view_width_px: jint,
    density: jfloat,
    pointer_buffer: JObject,
    pointer_count: jint,
) -> jfloatArray {
    use rustoria_gameplay::controls::{TouchPointerSample, MAX_TOUCH_POINTERS};

    if pointer_buffer.is_null() || pointer_count < 0 || pointer_count as usize > MAX_TOUCH_POINTERS
    {
        return std::ptr::null_mut();
    }
    let required = match (pointer_count as usize).checked_mul(12) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let pointer_buffer = JByteBuffer::from(pointer_buffer);
    if env.get_direct_buffer_capacity(&pointer_buffer).unwrap_or(0) < required {
        return std::ptr::null_mut();
    }
    let Ok(address) = env.get_direct_buffer_address(&pointer_buffer) else {
        return std::ptr::null_mut();
    };
    if address.is_null() && required > 0 {
        return std::ptr::null_mut();
    }

    let mut pointers = [TouchPointerSample::default(); MAX_TOUCH_POINTERS];
    if required > 0 {
        // SAFETY: JNI checked the direct-buffer capacity; each record is 12 bytes.
        let bytes = unsafe { std::slice::from_raw_parts(address.cast::<u8>(), required) };
        for (index, sample) in pointers.iter_mut().take(pointer_count as usize).enumerate() {
            let offset = index * 12;
            sample.id = i32::from_ne_bytes(bytes[offset..offset + 4].try_into().unwrap_or([0; 4]));
            sample.x =
                f32::from_ne_bytes(bytes[offset + 4..offset + 8].try_into().unwrap_or([0; 4]));
            sample.y =
                f32::from_ne_bytes(bytes[offset + 8..offset + 12].try_into().unwrap_or([0; 4]));
        }
    }

    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let values = session.map_touch_event(
        action,
        action_pointer_id,
        view_width_px as f32,
        density,
        &pointers[..pointer_count as usize],
    );
    let Ok(output) = env.new_float_array(values.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_float_array_region(&output, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    output.into_raw()
}

/// Resets Rust pointer ownership when the Android surface is paused or cancelled.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCancelTouchGesture(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) {
    let Some(pointer) = native_session_ptr(handle) else {
        return;
    };
    if let Ok(mut session) = (unsafe { &*pointer }).lock() {
        session.reset_touch_gesture();
    }
}

/// Resets transient overlay and selection state when gameplay is backgrounded.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeResetTransientUiState(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) {
    let Some(pointer) = native_session_ptr(handle) else {
        return;
    };
    if let Ok(mut session) = (unsafe { &*pointer }).lock() {
        session.reset_transient_ui_state();
    }
}

/// Returns canonical Rust gameplay UI dimensions: hotbar, inventory, crafting slots and columns.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeGameplayUiLimits(
    mut env: JNIEnv,
    _class: JClass,
) -> jintArray {
    let values = [
        rustoria_gameplay::inventory::HOTBAR_SLOTS as jint,
        rustoria_content_registry::items::CRAFTING_INVENTORY_SLOTS as jint,
        rustoria_content_registry::items::CRAFTING_GRID_SLOTS as jint,
        rustoria_gameplay::controls::CRAFTING_GRID_COLUMNS as jint,
        rustoria_gameplay::controls::MAX_TOUCH_POINTERS as jint,
    ];
    let Ok(output) = env.new_int_array(values.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&output, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    output.into_raw()
}

/// Returns Rust-owned dp metrics for the Android gameplay HUD layout.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeHudLayoutMetrics(
    mut env: JNIEnv,
    _class: JClass,
) -> jintArray {
    let values = rustoria_gameplay::controls::HUD_LAYOUT_METRICS;
    let Ok(output) = env.new_int_array(values.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&output, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    output.into_raw()
}

/// Returns the canonical Rust-owned HUD palette and typography values.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeHudStyleMetrics(
    mut env: JNIEnv,
    _class: JClass,
) -> jintArray {
    let values = ui_presentation::HUD_STYLE_METRICS;
    let Ok(output) = env.new_int_array(values.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&output, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    output.into_raw()
}

/// Returns the flattened Rust-owned action, gravity and placement descriptors.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeHudActionDescriptors(
    mut env: JNIEnv,
    _class: JClass,
) -> jintArray {
    let values = ui_presentation::HUD_ACTION_DESCRIPTORS;
    let Ok(output) = env.new_int_array(values.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&output, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    output.into_raw()
}

/// Returns labels aligned with the Rust-owned HUD action descriptors.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeHudActionLabels(
    mut env: JNIEnv,
    _class: JClass,
) -> jobjectArray {
    let labels = ui_presentation::HUD_ACTION_LABELS;
    let Ok(output) =
        env.new_object_array(labels.len() as jint, "java/lang/String", JObject::null())
    else {
        return std::ptr::null_mut();
    };
    for (index, label) in labels.iter().enumerate() {
        let Ok(value) = env.new_string(*label) else {
            return std::ptr::null_mut();
        };
        if env
            .set_object_array_element(&output, index as jint, value)
            .is_err()
        {
            return std::ptr::null_mut();
        }
    }
    output.into_raw()
}

/// Returns Rust-owned static labels used by the built-in HUD panels and banner.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeHudStaticLabels(
    mut env: JNIEnv,
    _class: JClass,
) -> jobjectArray {
    let labels = ui_presentation::HUD_STATIC_LABELS;
    let Ok(output) =
        env.new_object_array(labels.len() as jint, "java/lang/String", JObject::null())
    else {
        return std::ptr::null_mut();
    };
    for (index, label) in labels.iter().enumerate() {
        let Ok(value) = env.new_string(*label) else {
            return std::ptr::null_mut();
        };
        if env
            .set_object_array_element(&output, index as jint, value)
            .is_err()
        {
            return std::ptr::null_mut();
        }
    }
    output.into_raw()
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeTick(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    center_x: jint,
    center_z: jint,
    frame_interval_ns: jni::sys::jlong,
    target_frame_ns: jni::sys::jlong,
    now_ns: jni::sys::jlong,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.tick_with_frame_clock(
        ChunkPosition {
            x: center_x,
            z: center_z,
        },
        now_ns.max(0) as u64,
        frame_interval_ns.max(0) as u64,
        target_frame_ns.max(0) as u64,
    ) as jint
}

/// Latches one HUD action in the authoritative Rust gameplay session.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeSetHudActionState(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    action_id: jint,
    pressed: jboolean,
) -> jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if session.set_hud_action_state(action_id, pressed != 0) {
        1
    } else {
        0
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeGameplayFrame(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    move_x: jfloat,
    move_y: jfloat,
    look_dx: jfloat,
    look_dy: jfloat,
    jump: jni::sys::jboolean,
    hotbar_slot: jint,
    delta_seconds: jfloat,
    state_output: JObject,
) -> jint {
    const INVENTORY_SLOTS: usize = rustoria_content_registry::items::CRAFTING_INVENTORY_SLOTS;
    const STATE_FLOATS: usize = 14 + 3 * INVENTORY_SLOTS;
    const STATE_BYTES: usize = STATE_FLOATS * std::mem::size_of::<f32>();
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    if state_output.is_null() {
        return 0;
    }
    let state_output = JByteBuffer::from(state_output);
    let Ok(output_capacity) = env.get_direct_buffer_capacity(&state_output) else {
        return 0;
    };
    if output_capacity < STATE_BYTES {
        return 0;
    }
    let Ok(output_address) = env.get_direct_buffer_address(&state_output) else {
        return 0;
    };
    if output_address.is_null() || (output_address as usize) % std::mem::align_of::<f32>() != 0 {
        return 0;
    }
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };

    let report = session.gameplay_frame(
        rustoria_gameplay::GameFrameInput {
            touch: rustoria_gameplay::controls::TouchFrame {
                move_x,
                move_y,
                look_dx,
                look_dy,
                jump: jump != 0,
                mine: false,
                place: false,
            },
            pause_pressed: false,
            inventory_pressed: false,
            resume_pressed: false,
            hotbar_slot: (hotbar_slot >= 0).then_some(hotbar_slot as usize),
        },
        delta_seconds,
    );

    let (target_present, target_x, target_y, target_z) =
        report.target.map_or((0.0, 0.0, 0.0, 0.0), |hit| {
            (
                1.0,
                hit.position[0] as f32,
                hit.position[1] as f32,
                hit.position[2] as f32,
            )
        });
    let interaction_code = match report.interaction {
        None => 0.0,
        Some(rustoria_gameplay::InteractionResult::Success(
            rustoria_gameplay::InteractionOutcome::Mined(_),
        )) => 1.0,
        Some(rustoria_gameplay::InteractionResult::Success(
            rustoria_gameplay::InteractionOutcome::Placed(_),
        )) => 2.0,
        Some(rustoria_gameplay::InteractionResult::Failed(
            rustoria_gameplay::InteractionFailure::Mine(_),
        )) => -1.0,
        Some(rustoria_gameplay::InteractionResult::Failed(
            rustoria_gameplay::InteractionFailure::Place(_),
        )) => -2.0,
        Some(rustoria_gameplay::InteractionResult::Success(
            rustoria_gameplay::InteractionOutcome::Attacked(_, _),
        )) => 3.0,
        Some(rustoria_gameplay::InteractionResult::Failed(
            rustoria_gameplay::InteractionFailure::Combat(_),
        )) => -3.0,
        Some(rustoria_gameplay::InteractionResult::Success(
            rustoria_gameplay::InteractionOutcome::Collected(_),
        )) => 4.0,
        Some(rustoria_gameplay::InteractionResult::Failed(
            rustoria_gameplay::InteractionFailure::Pickup(_),
        )) => -4.0,
    };
    let hud_flags = report.hud.presentation_flags();
    let player = report.player;
    let mut values = [0.0f32; STATE_FLOATS];
    values[..12].copy_from_slice(&[
        player.position.x,
        player.position.y,
        player.position.z,
        player.yaw,
        player.pitch,
        report.tick_number as f32,
        target_present,
        target_x,
        target_y,
        target_z,
        interaction_code,
        hud_flags as f32,
    ]);
    values[12] = report.selected_hotbar as f32;
    for (slot, (item_index, count)) in report.item_inventory.iter().enumerate() {
        let offset = 13 + slot * 2;
        values[offset] = *item_index as f32;
        values[offset + 1] = *count as f32;
    }
    values[13 + 2 * INVENTORY_SLOTS] = report.mining_progress.clamp(0.0, 1.0);
    for (slot, durability) in report.item_durability.iter().enumerate() {
        values[14 + 2 * INVENTORY_SLOTS + slot] = *durability as f32;
    }
    let output =
        unsafe { std::slice::from_raw_parts_mut(output_address as *mut f32, STATE_FLOATS) };
    output.copy_from_slice(&values);
    1
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCraftingState(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jni::sys::jintArray {
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let values = session.crafting_state();
    let Ok(output) = env.new_int_array(values.len() as i32) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&output, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    output.into_raw()
}

/// Updates the Rust-owned built-in item-browser overlay visibility.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeSetItemBrowserOpen(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    open: jni::sys::jboolean,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.set_item_browser_open(open != 0);
    1
}

/// Reads the authoritative Rust-owned item-browser overlay visibility.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeItemBrowserIsOpen(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if session.item_browser_is_open() {
        1
    } else {
        0
    }
}

/// Updates the Rust-owned villager interaction overlay visibility.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeSetVillagerPanelOpen(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    open: jni::sys::jboolean,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.set_villager_panel_open(open != 0);
    1
}

/// Reads the authoritative Rust-owned villager interaction overlay visibility.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeVillagerPanelIsOpen(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if session.villager_panel_is_open() {
        1
    } else {
        0
    }
}

/// Returns one bounded page from the built-in Rust-owned item and recipe browser.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeItemBrowserPage<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jni::sys::jlong,
    query: JString<'local>,
    category: jint,
    navigation: jint,
    page_size: jint,
) -> jobjectArray {
    if query.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(query) = env.get_string(&query) else {
        return std::ptr::null_mut();
    };
    let query = query.to_string_lossy().into_owned();
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let rows = session.item_browser_page_rows(
        &query,
        category,
        navigation,
        usize::try_from(page_size.max(1)).unwrap_or(1),
    );
    let Ok(output) = env.new_object_array(rows.len() as jint, "java/lang/String", JObject::null())
    else {
        return std::ptr::null_mut();
    };
    for (index, row) in rows.iter().enumerate() {
        let Ok(value) = env.new_string(row) else {
            return std::ptr::null_mut();
        };
        if env
            .set_object_array_element(&output, index as jint, value)
            .is_err()
        {
            return std::ptr::null_mut();
        }
    }
    output.into_raw()
}

/// Returns full bounded recipe details for one item from the Rust-owned catalogue.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeItemBrowserRecipes<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jni::sys::jlong,
    item_key: JString<'local>,
    direction: jint,
) -> jobjectArray {
    if item_key.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(item_key) = env.get_string(&item_key) else {
        return std::ptr::null_mut();
    };
    let item_key = item_key.to_string_lossy().into_owned();
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let direction = u8::try_from(direction).unwrap_or(u8::MAX);
    let rows = session.item_browser_recipe_rows(&item_key, direction);
    let Ok(output) = env.new_object_array(rows.len() as jint, "java/lang/String", JObject::null())
    else {
        return std::ptr::null_mut();
    };
    for (index, row) in rows.iter().enumerate() {
        let Ok(value) = env.new_string(row) else {
            return std::ptr::null_mut();
        };
        if env
            .set_object_array_element(&output, index as jint, value)
            .is_err()
        {
            return std::ptr::null_mut();
        }
    }
    output.into_raw()
}

/// Splits half of an inventory stack into the first empty visible inventory slot.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeSplitInventoryStackToFirstEmptySlot(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    source_slot: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if source_slot < 0 {
        return 0;
    }
    session.split_inventory_stack_to_first_empty_slot(source_slot as usize) as jint
}

/// Applies the Rust-owned two-tap inventory selection/swap/split policy.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeTapInventorySlot(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    slot: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return -1;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return -1;
    };
    if slot < 0 {
        return -1;
    }
    session.tap_inventory_slot(slot as usize)
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeClearInventorySelection(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) {
    let Some(pointer) = native_session_ptr(handle) else {
        return;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return;
    };
    session.clear_inventory_selection();
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeInventorySelectionSlot(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return -1;
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return -1;
    };
    session.inventory_selection_slot()
}

/// Forwards a crafting-cell tap to the Rust-owned two-way inventory interaction.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeTapCraftingSlot(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    slot: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if slot < 0 {
        return 0;
    }
    session.tap_crafting_slot(slot as usize) as jint
}

/// Returns the selected crafting source cell, or -1 when no cell is selected.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCraftingSelectionSlot(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return -1;
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return -1;
    };
    session.crafting_selection_slot()
}

/// Returns renderer-owned limits for villager model upload buffers.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeVillagerModelRenderLimits(
    mut env: JNIEnv,
    _class: JClass,
) -> jintArray {
    let result = [
        rustoria_renderer::MAX_VILLAGER_MODEL_INSTANCES as jint,
        rustoria_renderer::MAX_VILLAGER_MODEL_BATCH_VERTICES as jint,
        rustoria_renderer::VILLAGER_MODEL_VERTEX_STRIDE as jint,
        rustoria_renderer::MAX_VILLAGER_MODEL_BATCH_BYTES as jint,
    ];
    match env.new_int_array(result.len() as jint) {
        Ok(array) => {
            if env.set_int_array_region(&array, 0, &result).is_ok() {
                array.into_raw()
            } else {
                std::ptr::null_mut()
            }
        }
        Err(_) => std::ptr::null_mut(),
    }
}

/// Returns a bounded checksummed snapshot of registered villager presentation data.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeVillagerRenderSnapshot(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jni::sys::jbyteArray {
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let snapshot = session.villager_render_snapshot();
    env.byte_array_from_slice(&snapshot)
        .map(|array| array.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// Returns the nearest registered villager within the requested interaction radius.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeNearestVillager(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    max_distance: jni::sys::jfloat,
) -> jni::sys::jlong {
    if !max_distance.is_finite() || max_distance < 0.0 {
        return 0;
    }
    let pointer = handle as *const Mutex<NativeTerrainSession>;
    if pointer.is_null() {
        return 0;
    }
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.nearest_villager_id(max_distance).unwrap_or(0) as jni::sys::jlong
}

/// Offers a quest to a registered villager using Rust-owned quest state.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeOfferVillagerQuest(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    entity_id: jni::sys::jlong,
) -> jint {
    if entity_id <= 0 {
        return 0;
    }
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.offer_villager_quest(entity_id as u64) as jint
}

/// Completes a villager quest using Rust-owned quest state.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCompleteVillagerQuest(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    entity_id: jni::sys::jlong,
) -> jint {
    if entity_id <= 0 {
        return 0;
    }
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.complete_villager_quest(entity_id as u64) as jint
}

/// Returns one bounded, Rust-authored dialogue record for a registered villager.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeVillagerInteractionRow(
    env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    entity_id: jni::sys::jlong,
) -> jstring {
    if entity_id <= 0 {
        return std::ptr::null_mut();
    }
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let Some(row) = session.villager_interaction_row(entity_id as u64) else {
        return std::ptr::null_mut();
    };
    env.new_string(row)
        .map(|value| value.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// Builds world-space villager vertices directly into a caller-owned direct buffer.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeBuildVillagerModelRenderBatch(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    vertex_output: JObject,
) -> jintArray {
    if vertex_output.is_null() {
        return std::ptr::null_mut();
    }
    let output = JByteBuffer::from(vertex_output);
    if env.get_direct_buffer_capacity(&output).unwrap_or(0)
        < rustoria_renderer::MAX_VILLAGER_MODEL_BATCH_BYTES
    {
        return std::ptr::null_mut();
    }
    let Ok(address) = env.get_direct_buffer_address(&output) else {
        return std::ptr::null_mut();
    };
    if address.is_null() {
        return std::ptr::null_mut();
    }
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let Some(batch) = session.villager_model_render_batch() else {
        return std::ptr::null_mut();
    };
    if batch.vertices.len() > rustoria_renderer::MAX_VILLAGER_MODEL_BATCH_BYTES {
        return std::ptr::null_mut();
    }
    // SAFETY: the direct buffer capacity was checked against the maximum bounded output size.
    unsafe {
        std::ptr::copy_nonoverlapping(
            batch.vertices.as_ptr(),
            address.cast::<u8>(),
            batch.vertices.len(),
        );
    }
    let result = [batch.vertex_count as jint];
    match env.new_int_array(1) {
        Ok(array) => {
            if env.set_int_array_region(&array, 0, &result).is_ok() {
                array.into_raw()
            } else {
                std::ptr::null_mut()
            }
        }
        Err(_) => std::ptr::null_mut(),
    }
}

/// Compiles the solid-color villager model program on the current GLES thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCreateVillagerModelProgram(
    mut env: JNIEnv,
    _class: JClass,
) -> jintArray {
    let Some(program) = rustoria_renderer::gles::create_villager_model_program() else {
        return std::ptr::null_mut();
    };
    match env.new_int_array(program.len() as jint) {
        Ok(array) => {
            if env.set_int_array_region(&array, 0, &program).is_ok() {
                array.into_raw()
            } else {
                let _ = rustoria_renderer::gles::delete_terrain_program(program[0]);
                std::ptr::null_mut()
            }
        }
        Err(_) => {
            let _ = rustoria_renderer::gles::delete_terrain_program(program[0]);
            std::ptr::null_mut()
        }
    }
}

/// Draws a bounded solid-color villager model vertex buffer on the owning GLES thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeDrawVillagerModels(
    mut env: JNIEnv,
    _class: JClass,
    program: jint,
    position_location: jint,
    color_location: jint,
    matrix_location: jint,
    matrix_array: JFloatArray,
    vertex_buffer: jint,
    vertex_count: jint,
) -> jint {
    if matrix_array.is_null()
        || vertex_count < 0
        || vertex_count as usize > rustoria_renderer::MAX_VILLAGER_MODEL_BATCH_VERTICES
        || env.get_array_length(&matrix_array).unwrap_or(0) < 16
    {
        return -1;
    }
    if vertex_count == 0 {
        return 0;
    }
    let mut matrix = [0.0_f32; 16];
    if env
        .get_float_array_region(&matrix_array, 0, &mut matrix)
        .is_err()
    {
        return -1;
    }
    match rustoria_renderer::gles::draw_villager_models(
        program,
        position_location,
        color_location,
        matrix_location,
        &matrix,
        vertex_buffer,
        vertex_count as usize,
    ) {
        Some(draw_calls) => draw_calls as jint,
        None => -1,
    }
}

/// Executes one bounded Rust-owned villager interaction.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeInteractVillager(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    entity_id: jni::sys::jlong,
    action: jint,
    trade_available: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if entity_id <= 0 || !(0..=23).contains(&action) {
        return 0;
    }
    session.interact_villager(entity_id as u64, action as u8, trade_available != 0) as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeVillagerAppearance(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    entity_id: jni::sys::jlong,
) -> jni::sys::jlong {
    let Some(pointer) = native_session_ptr(handle) else {
        return -1;
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return -1;
    };
    if entity_id <= 0 {
        return -1;
    }
    session.villager_appearance_code(entity_id as u64)
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeVillagerMarriageStatus(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    entity_id: jni::sys::jlong,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return -1;
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return -1;
    };
    if entity_id <= 0 {
        return -1;
    }
    session.villager_marriage_status(entity_id as u64)
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeProposeVillagerMarriage(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    entity_id: jni::sys::jlong,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if entity_id <= 0 {
        return 0;
    }
    session.propose_villager_marriage(entity_id as u64) as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeAcceptVillagerMarriage(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    entity_id: jni::sys::jlong,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if entity_id <= 0 {
        return 0;
    }
    session.accept_villager_marriage(entity_id as u64) as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCancelVillagerMarriage(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    entity_id: jni::sys::jlong,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if entity_id <= 0 {
        return 0;
    }
    session.cancel_villager_marriage(entity_id as u64) as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeDivorceVillagerFromPlayer(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    entity_id: jni::sys::jlong,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if entity_id <= 0 {
        return 0;
    }
    session.divorce_villager_from_player(entity_id as u64) as jint
}

/// Moves an inventory stack into the first available crafting cell using Rust slot/count policy.
/// Moves an entire inventory stack into a chosen crafting cell using Rust-owned counts.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeMoveInventoryToCraftingAll(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    inventory_slot: jint,
    grid_slot: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if inventory_slot < 0 || grid_slot < 0 {
        return 0;
    }
    session.move_inventory_to_crafting_all(inventory_slot as usize, grid_slot as usize) as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeMoveInventoryToFirstCraftingSlot(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    inventory_slot: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if inventory_slot < 0 {
        return 0;
    }
    session.move_inventory_to_first_crafting_slot(inventory_slot as usize) as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeMoveInventoryToCrafting(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    inventory_slot: jint,
    grid_slot: jint,
    amount: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if inventory_slot < 0 || grid_slot < 0 || amount <= 0 || amount > u16::MAX as jint {
        return 0;
    }
    session.move_inventory_to_crafting(inventory_slot as usize, grid_slot as usize, amount as u16)
        as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeReturnCraftingSlot(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    grid_slot: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if grid_slot < 0 {
        return 0;
    }
    session.return_crafting_slot(grid_slot as usize) as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeMoveCraftingToInventory(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    grid_slot: jint,
    inventory_slot: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if grid_slot < 0 || inventory_slot < 0 {
        return 0;
    }
    session.move_crafting_to_inventory(grid_slot as usize, inventory_slot as usize) as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeReturnAllCrafting(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.return_all_crafting() as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCraftOne(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.craft_one() as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeMoveInventoryStack(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    from: jint,
    to: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if from < 0 || to < 0 {
        return 0;
    }
    session.move_inventory_stack(from as usize, to as usize) as jint
}

/// Applies one typed inventory/crafting drag using Rust-owned transaction rules.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeApplyInventoryDrag(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    source_kind: jint,
    source_slot: jint,
    destination_kind: jint,
    destination_slot: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if source_slot < 0 || destination_slot < 0 {
        return 0;
    }
    let endpoint = |kind: jint, slot: jint| match kind {
        0 => Some(InventoryDragEndpoint::Inventory(slot as usize)),
        1 => Some(InventoryDragEndpoint::Crafting(slot as usize)),
        _ => None,
    };
    let (Some(source), Some(destination)) = (
        endpoint(source_kind, source_slot),
        endpoint(destination_kind, destination_slot),
    ) else {
        return 0;
    };
    session.apply_inventory_drag(source, destination) as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeSplitInventoryStack(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    from: jint,
    to: jint,
    amount: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if from < 0 || to < 0 || amount <= 0 || amount > u16::MAX as jint {
        return 0;
    }
    session.split_inventory_stack(from as usize, to as usize, amount as u16) as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeSwapInventorySlots(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    first: jint,
    second: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    if first < 0 || second < 0 {
        return 0;
    }
    session.swap_inventory_slots(first as usize, second as usize) as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeNextMeshUploadInto(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    position_out: jintArray,
    output_buffer: JObject,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    if position_out.is_null() || output_buffer.is_null() {
        return 0;
    }
    let position_out = unsafe { JIntArray::from_raw(position_out) };
    if env.get_array_length(&position_out).unwrap_or(0) < 2 {
        return 0;
    }
    let output_buffer = JByteBuffer::from(output_buffer);
    let Ok(output_capacity) = env.get_direct_buffer_capacity(&output_buffer) else {
        return 0;
    };
    if output_capacity < MAX_PACKED_MESH_BYTES_PER_CHUNK {
        return 0;
    }
    let Ok(output_address) = env.get_direct_buffer_address(&output_buffer) else {
        return 0;
    };
    if output_address.is_null() {
        return 0;
    }
    // The Java direct buffer remains alive for this synchronous JNI call.
    // Limit the Rust slice to the shared cap even if the supplied buffer is larger.
    let output =
        unsafe { std::slice::from_raw_parts_mut(output_address, MAX_PACKED_MESH_BYTES_PER_CHUNK) };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    let Some((position, packed_len)) = session.next_mesh_upload_into(output) else {
        return 0;
    };
    if packed_len == 0
        || packed_len > MAX_PACKED_MESH_BYTES_PER_CHUNK
        || packed_len > i32::MAX as usize
    {
        return 0;
    }
    let coordinates = [position.x, position.z];
    if env
        .set_int_array_region(&position_out, 0, &coordinates)
        .is_err()
    {
        return 0;
    }
    packed_len as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeAcknowledgeMeshUpload(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    x: jint,
    z: jint,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.acknowledge_mesh_upload(ChunkPosition { x, z }) as jni::sys::jboolean
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeReleaseMeshUpload(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    x: jint,
    z: jint,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.release_mesh_upload(ChunkPosition { x, z }) as jni::sys::jboolean
}

/// Tests whether Rust's GPU budget can stage a complete mesh replacement.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCanReserveGpuUpload(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    x: jint,
    z: jint,
    bytes: jint,
) -> jni::sys::jboolean {
    let Ok(bytes) = usize::try_from(bytes) else {
        return 0;
    };
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.can_reserve_gpu_upload(ChunkPosition { x, z }, bytes) as jni::sys::jboolean
}

/// Reserves GPU bytes before asking GLES to allocate a new buffer.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeReserveGpuUpload(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    x: jint,
    z: jint,
    bytes: jint,
) -> jni::sys::jboolean {
    let Ok(bytes) = usize::try_from(bytes) else {
        return 0;
    };
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.reserve_gpu_upload(ChunkPosition { x, z }, bytes) as jni::sys::jboolean
}

/// Reserves fixed renderer-owned GPU bytes within the shared memory budget.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeReserveGpuAuxiliaryBytes(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    bytes: jint,
) -> jni::sys::jboolean {
    let Ok(bytes) = usize::try_from(bytes) else {
        return 0;
    };
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.reserve_gpu_auxiliary_bytes(bytes) as jni::sys::jboolean
}

/// Releases a fixed renderer allocation after the GLES buffer is deleted.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeReleaseGpuAuxiliaryBytes(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    bytes: jint,
) -> jni::sys::jboolean {
    let Ok(bytes) = usize::try_from(bytes) else {
        return 0;
    };
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.release_gpu_auxiliary_bytes(bytes) as jni::sys::jboolean
}

/// Cancels a staged allocation and preserves its charge when GLES deletion failed.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCancelGpuUpload(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    x: jint,
    z: jint,
    staged_buffer_deleted: jni::sys::jboolean,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.cancel_gpu_upload(ChunkPosition { x, z }, staged_buffer_deleted != 0)
        as jni::sys::jboolean
}

/// Releases an active VBO after the GLES deletion attempt.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeReleaseGpuBuffer(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    x: jint,
    z: jint,
    buffer_deleted: jni::sys::jboolean,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.release_gpu_buffer(ChunkPosition { x, z }, buffer_deleted != 0) as jni::sys::jboolean
}

/// Charges an old buffer whose deletion failed after a successful replacement.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeReleaseRetiredGpuBytes(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    bytes: jint,
) -> jni::sys::jboolean {
    let Ok(bytes) = usize::try_from(bytes) else {
        return 0;
    };
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.release_retired_gpu_bytes(bytes) as jni::sys::jboolean
}

/// Returns the least-recently-used Rust-tracked resident, excluding a protected key.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeOldestGpuChunk(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    protected_x: jint,
    protected_z: jint,
    position_out: jintArray,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return -1;
    };
    if position_out.is_null() {
        return -1;
    }
    let output = unsafe { JIntArray::from_raw(position_out) };
    if env.get_array_length(&output).unwrap_or(0) < 2 {
        return -1;
    }
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return -1;
    };
    let Some(position) = session.oldest_gpu_chunk(ChunkPosition {
        x: protected_x,
        z: protected_z,
    }) else {
        return 0;
    };
    if env
        .set_int_array_region(&output, 0, &[position.x, position.z])
        .is_err()
    {
        return -1;
    }
    1
}

/// Updates the Rust LRU clock for a chunk that was actually drawn.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeMarkGpuChunkUsed(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    x: jint,
    z: jint,
    frame: jni::sys::jlong,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.mark_gpu_chunk_used(ChunkPosition { x, z }, frame.max(0) as u64) as jni::sys::jboolean
}

/// Returns [active bytes, reserved bytes, retired bytes, residents, pending, retired count].
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeGpuMemoryStats(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jintArray {
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let stats = session.gpu_memory_stats();
    let values = [
        stats.active_bytes.min(i32::MAX as usize) as jint,
        stats.reserved_bytes.min(i32::MAX as usize) as jint,
        stats.retired_bytes.min(i32::MAX as usize) as jint,
        stats.resident_buffers as jint,
        stats.pending_uploads as jint,
        stats.retired_buffers as jint,
    ];
    let Ok(output) = env.new_int_array(values.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&output, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    output.into_raw()
}

/// Clears GPU handles/accounting after the current EGL context has been discarded.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeResetGpuContext(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) {
    let Some(pointer) = native_session_ptr(handle) else {
        return;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return;
    };
    session.reset_gpu_context();
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeNextGpuRemoval(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    position_out: jni::sys::jintArray,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return -1;
    };
    if position_out.is_null() {
        return -1;
    }
    let position_out = unsafe { JIntArray::from_raw(position_out) };
    if env.get_array_length(&position_out).unwrap_or(0) < 2 {
        return -1;
    }
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return -1;
    };
    let Some(position) = session.peek_gpu_removal() else {
        return 0;
    };
    let coordinates = [position.x, position.z];
    // Delivery is not deletion: Java acknowledges only after GLES confirms
    // the corresponding buffer deletion on the active context thread.
    if env
        .set_int_array_region(&position_out, 0, &coordinates)
        .is_err()
    {
        return -1;
    }
    1
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeAcknowledgeGpuRemoval(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    x: jint,
    z: jint,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.acknowledge_gpu_removal(ChunkPosition { x, z }) as jni::sys::jboolean
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeRecordFrameInterval(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    interval_ns: jni::sys::jlong,
) -> jni::sys::jboolean {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.record_frame_interval_ns(interval_ns.max(0) as u64) as jni::sys::jboolean
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeFrameMetrics(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jni::sys::jintArray {
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let metrics = session.frame_metrics();
    // Integer scaling avoids platform-dependent float formatting across JNI.
    let values: [jint; 7] = [
        metrics.samples.min(i32::MAX as usize) as jint,
        (metrics.average_frame_ms * 1_000.0)
            .round()
            .clamp(0.0, i32::MAX as f32) as jint,
        (metrics.worst_frame_ms * 1_000.0)
            .round()
            .clamp(0.0, i32::MAX as f32) as jint,
        (metrics.estimated_fps * 1_000.0)
            .round()
            .clamp(0.0, i32::MAX as f32) as jint,
        (metrics.p50_frame_ms * 1_000.0)
            .round()
            .clamp(0.0, i32::MAX as f32) as jint,
        (metrics.p95_frame_ms * 1_000.0)
            .round()
            .clamp(0.0, i32::MAX as f32) as jint,
        (metrics.p99_frame_ms * 1_000.0)
            .round()
            .clamp(0.0, i32::MAX as f32) as jint,
    ];
    let Ok(array) = env.new_int_array(values.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&array, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    array.into_raw()
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeMemoryStats(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jni::sys::jintArray {
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let stats = session.memory_stats();
    let values: [jint; 7] = [
        stats.chunk_payload_bytes.min(i32::MAX as usize) as jint,
        stats.mesh_payload_bytes.min(i32::MAX as usize) as jint,
        stats.particle_payload_bytes.min(i32::MAX as usize) as jint,
        stats.worker_payload_bytes.min(i32::MAX as usize) as jint,
        stats.total_payload_bytes.min(i32::MAX as usize) as jint,
        stats.loaded_chunks.min(i32::MAX as usize) as jint,
        stats.meshes.min(i32::MAX as usize) as jint,
    ];
    let Ok(array) = env.new_int_array(values.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&array, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    array.into_raw()
}

/// Estimates a frame interval from Android vsync observations using Rust-owned policy.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeEstimateFrameInterval(
    _env: JNIEnv,
    _class: JClass,
    elapsed_vsyncs: jni::sys::jlong,
    target_interval_nanos: jni::sys::jlong,
    observed_vsync_gap_nanos: jni::sys::jlong,
) -> jni::sys::jlong {
    frame_pacing::estimate_frame_interval(
        elapsed_vsyncs,
        target_interval_nanos,
        observed_vsync_gap_nanos,
    )
}

/// Builds a bounded GLES draw list using Rust-owned visibility and candidate policy.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeBuildDrawCommands(
    mut env: JNIEnv,
    _class: JClass,
    matrix: jni::sys::jfloatArray,
    candidate_buffer: JObject,
    output_buffer: JObject,
    count: jint,
    stats_out: jintArray,
) -> jint {
    if matrix.is_null()
        || candidate_buffer.is_null()
        || output_buffer.is_null()
        || stats_out.is_null()
        || count < 0
        || count as usize > MAX_GPU_RESIDENT_CHUNKS
    {
        return 0;
    }
    let matrix = unsafe { JFloatArray::from_raw(matrix) };
    if env.get_array_length(&matrix).unwrap_or(0) < 16 {
        return 0;
    }
    let mut matrix_values = [0.0_f32; 16];
    if env
        .get_float_array_region(&matrix, 0, &mut matrix_values)
        .is_err()
    {
        return 0;
    }

    let count = count as usize;
    let required = count.saturating_mul(rustoria_renderer::GLES_DRAW_RECORD_BYTES);
    let candidate_buffer = JByteBuffer::from(candidate_buffer);
    let output_buffer = JByteBuffer::from(output_buffer);
    if env
        .get_direct_buffer_capacity(&candidate_buffer)
        .unwrap_or(0)
        < required
        || env.get_direct_buffer_capacity(&output_buffer).unwrap_or(0) < required
    {
        return 0;
    }
    let stats_array = unsafe { JIntArray::from_raw(stats_out) };
    let Ok(stats_length) = env.get_array_length(&stats_array) else {
        return 0;
    };
    if stats_length < 2 {
        return 0;
    }

    let stats = if count == 0 {
        Some(rustoria_renderer::DrawListStats::default())
    } else {
        let Ok(candidate_address) = env.get_direct_buffer_address(&candidate_buffer) else {
            return 0;
        };
        let Ok(output_address) = env.get_direct_buffer_address(&output_buffer) else {
            return 0;
        };
        if candidate_address.is_null() || output_address.is_null() {
            return 0;
        }
        let candidates = unsafe { std::slice::from_raw_parts(candidate_address, required) };
        let output = unsafe { std::slice::from_raw_parts_mut(output_address, required) };
        rustoria_renderer::build_gles_draw_commands(&matrix_values, candidates, output, count)
    };
    let Some(stats) = stats else {
        return 0;
    };
    let values = [stats.visible as jint, stats.culled as jint];
    if env.set_int_array_region(&stats_array, 0, &values).is_err() {
        return 0;
    }
    1
}

/// Returns decoded Rust HUD selection and visibility metadata.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeHudMetadata(
    mut env: JNIEnv,
    _class: JClass,
    state: JIntArray,
) -> jintArray {
    if state.is_null() {
        return std::ptr::null_mut();
    }
    let required = rustoria_content_registry::items::CRAFTING_INVENTORY_SLOTS * 2 + 2;
    if env.get_array_length(&state).unwrap_or(0) < required as jint {
        return std::ptr::null_mut();
    }
    let mut values = vec![0_i32; required];
    if env.get_int_array_region(&state, 0, &mut values).is_err() {
        return std::ptr::null_mut();
    }
    let Some(metadata) = ui_presentation::hud_metadata(&values) else {
        return std::ptr::null_mut();
    };
    let Ok(output) = env.new_int_array(metadata.len() as jint) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&output, 0, &metadata).is_err() {
        return std::ptr::null_mut();
    }
    output.into_raw()
}

/// Returns whether the Rust crafting output stack is currently available.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCraftingOutputAvailable(
    mut env: JNIEnv,
    _class: JClass,
    state: JIntArray,
) -> jboolean {
    if state.is_null() {
        return 0;
    }
    let required = rustoria_content_registry::items::CRAFTING_GRID_SLOTS * 2 + 2;
    if env.get_array_length(&state).unwrap_or(0) < required as jint {
        return 0;
    }
    let mut values = vec![0_i32; required];
    if env.get_int_array_region(&state, 0, &mut values).is_err() {
        return 0;
    }
    ui_presentation::crafting_output_available(&values).unwrap_or(false) as jboolean
}

/// Formats hotbar and inventory labels using the Rust base-game content registry.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeFormatHudLabels(
    mut env: JNIEnv,
    _class: JClass,
    state: JIntArray,
) -> jobjectArray {
    if state.is_null() {
        return std::ptr::null_mut();
    }
    let required = rustoria_content_registry::items::CRAFTING_INVENTORY_SLOTS * 2 + 2;
    if env.get_array_length(&state).unwrap_or(0) < required as jint {
        return std::ptr::null_mut();
    }
    let mut values = vec![0_i32; required];
    if env.get_int_array_region(&state, 0, &mut values).is_err() {
        return std::ptr::null_mut();
    }
    let Some(labels) = ui_presentation::format_hud_labels(&values) else {
        return std::ptr::null_mut();
    };
    let Ok(output) =
        env.new_object_array(labels.len() as jint, "java/lang/String", JObject::null())
    else {
        return std::ptr::null_mut();
    };
    for (index, label) in labels.iter().enumerate() {
        let Ok(value) = env.new_string(label) else {
            return std::ptr::null_mut();
        };
        if env
            .set_object_array_element(&output, index as jint, value)
            .is_err()
        {
            return std::ptr::null_mut();
        }
    }
    output.into_raw()
}

/// Formats crafting cells and recipe output using Rust content and empty-slot policy.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeFormatCraftingLabels(
    mut env: JNIEnv,
    _class: JClass,
    state: JIntArray,
) -> jobjectArray {
    if state.is_null() {
        return std::ptr::null_mut();
    }
    let required = rustoria_content_registry::items::CRAFTING_GRID_SLOTS * 2 + 2;
    if env.get_array_length(&state).unwrap_or(0) < required as jint {
        return std::ptr::null_mut();
    }
    let mut values = vec![0_i32; required];
    if env.get_int_array_region(&state, 0, &mut values).is_err() {
        return std::ptr::null_mut();
    }
    let Some(labels) = ui_presentation::format_crafting_labels(&values) else {
        return std::ptr::null_mut();
    };
    let Ok(output) =
        env.new_object_array(labels.len() as jint, "java/lang/String", JObject::null())
    else {
        return std::ptr::null_mut();
    };
    for (index, label) in labels.iter().enumerate() {
        let Ok(value) = env.new_string(label) else {
            return std::ptr::null_mut();
        };
        if env
            .set_object_array_element(&output, index as jint, value)
            .is_err()
        {
            return std::ptr::null_mut();
        }
    }
    output.into_raw()
}

/// Updates a reusable Java matrix array with the Rust-owned camera transform.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCameraMatrix(
    mut env: JNIEnv,
    _class: JClass,
    pose: jni::sys::jfloatArray,
    width: jint,
    height: jint,
    output: jni::sys::jfloatArray,
) -> jboolean {
    if pose.is_null() || output.is_null() || width <= 0 || height <= 0 {
        return 0;
    }
    let pose = unsafe { JFloatArray::from_raw(pose) };
    let output = unsafe { JFloatArray::from_raw(output) };
    if env.get_array_length(&pose).unwrap_or(0) < 5
        || env.get_array_length(&output).unwrap_or(0) < 16
    {
        return 0;
    }
    let mut pose_values = [0.0_f32; 5];
    if env
        .get_float_array_region(&pose, 0, &mut pose_values)
        .is_err()
    {
        return 0;
    }
    let Some(matrix) =
        rustoria_renderer::view_projection_matrix(&pose_values, width as u32, height as u32)
    else {
        return 0;
    };
    env.set_float_array_region(&output, 0, &matrix).is_ok() as jboolean
}

/// Builds a bounded CPU item mesh directly into caller-owned direct buffers.
/// Result: [vertex_count, range_count, accepted, culled, invalid].
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeBuildDroppedItemRenderBatch(
    mut env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    matrix_array: JFloatArray,
    vertex_output: JObject,
    range_output: JObject,
) -> jintArray {
    use rustoria_renderer::{
        build_dropped_item_render_batch_with_uvs, decode_dropped_item_records,
        MAX_DROPPED_ITEM_RECORDS, MAX_DROPPED_ITEM_VERTEX_BYTES,
    };
    const RANGE_BYTES: usize = 12;
    if matrix_array.is_null()
        || vertex_output.is_null()
        || range_output.is_null()
        || env.get_array_length(&matrix_array).unwrap_or(0) < 16
    {
        return std::ptr::null_mut();
    }

    let vertex_buffer = JByteBuffer::from(vertex_output);
    let range_buffer = JByteBuffer::from(range_output);
    if env.get_direct_buffer_capacity(&vertex_buffer).unwrap_or(0) < MAX_DROPPED_ITEM_VERTEX_BYTES
        || env.get_direct_buffer_capacity(&range_buffer).unwrap_or(0)
            < MAX_DROPPED_ITEM_RECORDS * RANGE_BYTES
    {
        return std::ptr::null_mut();
    }
    let Ok(vertex_address) = env.get_direct_buffer_address(&vertex_buffer) else {
        return std::ptr::null_mut();
    };
    let Ok(range_address) = env.get_direct_buffer_address(&range_buffer) else {
        return std::ptr::null_mut();
    };
    if vertex_address.is_null() || range_address.is_null() {
        return std::ptr::null_mut();
    }

    let mut matrix = [0.0_f32; 16];
    if env
        .get_float_array_region(&matrix_array, 0, &mut matrix)
        .is_err()
    {
        return std::ptr::null_mut();
    }
    let Some(pointer) = native_session_ptr(handle) else {
        return std::ptr::null_mut();
    };
    let Ok(session) = (unsafe { &*pointer }).lock() else {
        return std::ptr::null_mut();
    };
    let snapshot = session.dropped_item_render_snapshot();
    let Some(instances) = decode_dropped_item_records(&snapshot) else {
        return std::ptr::null_mut();
    };
    let atlas_uvs: Vec<Option<[[f32; 2]; 4]>> = (0..24)
        .map(|index| {
            session
                .content()
                .item_atlas_region(index)
                .map(|region| region.uv_corners())
        })
        .collect();
    let Some(batch) = build_dropped_item_render_batch_with_uvs(&instances, &matrix, &atlas_uvs)
    else {
        return std::ptr::null_mut();
    };

    // SAFETY: both direct buffers were checked for the maximum bounded output size.
    unsafe {
        std::ptr::copy_nonoverlapping(
            batch.vertices.as_ptr(),
            vertex_address.cast::<u8>(),
            batch.vertices.len(),
        );
        let mut cursor = range_address.cast::<u8>();
        for range in &batch.ranges {
            std::ptr::copy_nonoverlapping(range.chunk_x.to_ne_bytes().as_ptr(), cursor, 4);
            cursor = cursor.add(4);
            std::ptr::copy_nonoverlapping(range.chunk_z.to_ne_bytes().as_ptr(), cursor, 4);
            cursor = cursor.add(4);
            std::ptr::copy_nonoverlapping(range.first_vertex.to_ne_bytes().as_ptr(), cursor, 2);
            cursor = cursor.add(2);
            std::ptr::copy_nonoverlapping(range.vertex_count.to_ne_bytes().as_ptr(), cursor, 2);
            cursor = cursor.add(2);
        }
    }

    let result = [
        batch.vertex_count() as jint,
        batch.ranges.len() as jint,
        batch.stats.accepted as jint,
        batch.stats.culled as jint,
        batch.stats.invalid as jint,
    ];
    match env.new_int_array(result.len() as jint) {
        Ok(array) => {
            if env.set_int_array_region(&array, 0, &result).is_ok() {
                array.into_raw()
            } else {
                std::ptr::null_mut()
            }
        }
        Err(_) => std::ptr::null_mut(),
    }
}

/// Compiles and links the built-in terrain GLES2 program on the current GL thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCreateTerrainProgram(
    mut env: JNIEnv,
    _class: JClass,
) -> jintArray {
    let Some(program) = rustoria_renderer::gles::create_terrain_program() else {
        return std::ptr::null_mut();
    };
    match env.new_int_array(program.len() as jint) {
        Ok(array) => {
            if env.set_int_array_region(&array, 0, &program).is_ok() {
                array.into_raw()
            } else {
                let _ = rustoria_renderer::gles::delete_terrain_program(program[0]);
                std::ptr::null_mut()
            }
        }
        Err(_) => {
            let _ = rustoria_renderer::gles::delete_terrain_program(program[0]);
            std::ptr::null_mut()
        }
    }
}

/// Fills a caller-owned direct buffer with the canonical 256x256 RGBA8 base-game atlas.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeBuildItemAtlas(
    mut env: JNIEnv,
    _class: JClass,
    output: JObject,
) -> jboolean {
    const ATLAS_BYTES: usize = 256 * 256 * 4;
    if output.is_null() {
        return 0;
    }
    let buffer = JByteBuffer::from(output);
    if env.get_direct_buffer_capacity(&buffer).unwrap_or(0) < ATLAS_BYTES {
        return 0;
    }
    let Ok(address) = env.get_direct_buffer_address(&buffer) else {
        return 0;
    };
    if address.is_null() {
        return 0;
    }
    let atlas = rustoria_content_registry::BaseGameContent::new()
        .materials
        .build_rgba_atlas();
    if atlas.len() != ATLAS_BYTES {
        return 0;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(atlas.as_ptr(), address.cast::<u8>(), ATLAS_BYTES);
    }
    1
}

/// Uploads the generated atlas to a GLES2 texture on the active context thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCreateItemAtlasTexture(
    mut env: JNIEnv,
    _class: JClass,
    pixels: JObject,
) -> jint {
    const ATLAS_BYTES: usize = 256 * 256 * 4;
    if pixels.is_null() {
        return 0;
    }
    let buffer = JByteBuffer::from(pixels);
    if env.get_direct_buffer_capacity(&buffer).unwrap_or(0) < ATLAS_BYTES {
        return 0;
    }
    let Ok(address) = env.get_direct_buffer_address(&buffer) else {
        return 0;
    };
    if address.is_null() {
        return 0;
    }
    rustoria_renderer::gles::create_item_atlas_texture(
        address.cast_const().cast::<std::ffi::c_void>(),
        ATLAS_BYTES,
    )
    .unwrap_or(0)
}

/// Deletes the atlas texture on its owning GLES context thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeDeleteItemAtlasTexture(
    _env: JNIEnv,
    _class: JClass,
    texture: jint,
) -> jboolean {
    rustoria_renderer::gles::delete_item_atlas_texture(texture) as jboolean
}

/// Compiles the dedicated dropped-item GLES2 program on the current GL thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCreateDroppedItemProgram(
    mut env: JNIEnv,
    _class: JClass,
) -> jintArray {
    let Some(program) = rustoria_renderer::gles::create_dropped_item_program() else {
        return std::ptr::null_mut();
    };
    match env.new_int_array(program.len() as jint) {
        Ok(array) => {
            if env.set_int_array_region(&array, 0, &program).is_ok() {
                array.into_raw()
            } else {
                let _ = rustoria_renderer::gles::delete_terrain_program(program[0]);
                std::ptr::null_mut()
            }
        }
        Err(_) => {
            let _ = rustoria_renderer::gles::delete_terrain_program(program[0]);
            std::ptr::null_mut()
        }
    }
}

/// Deletes a Rust-created terrain GLES2 program on the current GL thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeDeleteTerrainProgram(
    _env: JNIEnv,
    _class: JClass,
    program: jint,
) {
    let _ = rustoria_renderer::gles::delete_terrain_program(program);
}

/// Initializes renderer GLES state on the active Android context thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeInitializeGlesContext(
    _env: JNIEnv,
    _class: JClass,
) {
    rustoria_renderer::gles::initialize_context();
}

/// Updates the renderer viewport for the current Android surface dimensions.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeResizeGlesViewport(
    _env: JNIEnv,
    _class: JClass,
    width: jint,
    height: jint,
) -> jboolean {
    rustoria_renderer::gles::resize_viewport(width, height) as jboolean
}

/// Clears the current GLES color and depth targets for a new frame.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeClearGlesFrame(
    _env: JNIEnv,
    _class: JClass,
) {
    rustoria_renderer::gles::clear_frame();
}

/// Executes Rust-generated terrain draw commands on the active GLES context thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeDrawTerrain(
    mut env: JNIEnv,
    _class: JClass,
    program: jint,
    position_location: jint,
    color_location: jint,
    uv_location: jint,
    atlas_tile_location: jint,
    matrix_location: jint,
    chunk_offset_location: jint,
    sampler_location: jint,
    atlas_texture: jint,
    matrix_array: JFloatArray,
    command_buffer: JObject,
    count: jint,
    outline_buffer: jint,
    outline_enabled: jboolean,
    block_x: jint,
    block_y: jint,
    block_z: jint,
) -> jint {
    use rustoria_renderer::GLES_DRAW_RECORD_BYTES;

    if matrix_array.is_null()
        || command_buffer.is_null()
        || count < 0
        || count as usize > rustoria_renderer::MAX_GPU_RESIDENT_CHUNKS
    {
        return -1;
    }
    if env.get_array_length(&matrix_array).unwrap_or(0) < 16 {
        return -1;
    }
    let mut matrix = [0.0_f32; 16];
    if env
        .get_float_array_region(&matrix_array, 0, &mut matrix)
        .is_err()
    {
        return -1;
    }

    let required = match (count as usize).checked_mul(GLES_DRAW_RECORD_BYTES) {
        Some(value) => value,
        None => return -1,
    };
    let command_buffer = JByteBuffer::from(command_buffer);
    if env.get_direct_buffer_capacity(&command_buffer).unwrap_or(0) < required {
        return -1;
    }
    let Ok(address) = env.get_direct_buffer_address(&command_buffer) else {
        return -1;
    };
    if address.is_null() && required > 0 {
        return -1;
    }
    let commands = if required == 0 {
        &[][..]
    } else {
        // SAFETY: JNI verified a direct buffer with at least required bytes;
        // Rust reads only that immutable prefix during this synchronous call.
        unsafe { std::slice::from_raw_parts(address.cast::<u8>(), required) }
    };
    let target = if outline_enabled != 0 {
        Some([block_x, block_y, block_z])
    } else {
        None
    };
    match rustoria_renderer::gles::draw_terrain_commands(
        program,
        position_location,
        color_location,
        uv_location,
        atlas_tile_location,
        matrix_location,
        chunk_offset_location,
        sampler_location,
        atlas_texture,
        &matrix,
        commands,
        count as usize,
        outline_buffer,
        target,
    ) {
        Some(draw_calls) => draw_calls as jint,
        None => -1,
    }
}

/// Draws a bounded packed dropped-item vertex buffer with per-chunk ranges.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeDrawDroppedItems(
    mut env: JNIEnv,
    _class: JClass,
    program: jint,
    position_location: jint,
    uv_location: jint,
    matrix_location: jint,
    chunk_offset_location: jint,
    sampler_location: jint,
    atlas_texture: jint,
    matrix_array: JFloatArray,
    vertex_buffer: jint,
    vertex_count: jint,
    range_buffer: JObject,
    range_count: jint,
) -> jint {
    const RANGE_BYTES: usize = 12;
    if matrix_array.is_null()
        || range_buffer.is_null()
        || vertex_count < 0
        || range_count < 0
        || vertex_count as usize > rustoria_renderer::MAX_DROPPED_ITEM_VERTICES
        || range_count as usize > rustoria_renderer::MAX_DROPPED_ITEM_RECORDS
        || env.get_array_length(&matrix_array).unwrap_or(0) < 16
    {
        return -1;
    }

    let mut matrix = [0.0_f32; 16];
    if env
        .get_float_array_region(&matrix_array, 0, &mut matrix)
        .is_err()
    {
        return -1;
    }
    let required = match (range_count as usize).checked_mul(RANGE_BYTES) {
        Some(value) => value,
        None => return -1,
    };
    let buffer = JByteBuffer::from(range_buffer);
    if env.get_direct_buffer_capacity(&buffer).unwrap_or(0) < required {
        return -1;
    }
    let Ok(address) = env.get_direct_buffer_address(&buffer) else {
        return -1;
    };
    if address.is_null() && required > 0 {
        return -1;
    }
    let ranges = if required == 0 {
        &[][..]
    } else {
        // SAFETY: JNI verified the direct-buffer capacity and this call reads only its bounded prefix.
        unsafe { std::slice::from_raw_parts(address.cast::<u8>(), required) }
    };

    match rustoria_renderer::gles::draw_dropped_item_ranges(
        program,
        position_location,
        uv_location,
        matrix_location,
        chunk_offset_location,
        sampler_location,
        atlas_texture,
        &matrix,
        vertex_buffer,
        vertex_count as usize,
        ranges,
        range_count as usize,
    ) {
        Some(calls) => calls as jint,
        None => -1,
    }
}

/// Creates an array buffer and optionally uploads the supplied direct-buffer data.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCreateArrayBuffer(
    mut env: JNIEnv,
    _class: JClass,
    size: jint,
    data: JObject,
) -> jintArray {
    if size <= 0 || size as usize > rustoria_renderer::MAX_GPU_MESH_BYTES {
        return std::ptr::null_mut();
    }
    let data_ptr = if data.is_null() {
        None
    } else {
        let buffer = JByteBuffer::from(data);
        if env.get_direct_buffer_capacity(&buffer).unwrap_or(0) < size as usize {
            return std::ptr::null_mut();
        }
        let Ok(address) = env.get_direct_buffer_address(&buffer) else {
            return std::ptr::null_mut();
        };
        if address.is_null() {
            return std::ptr::null_mut();
        }
        Some(address.cast_const().cast::<std::ffi::c_void>())
    };
    let (buffer, succeeded) = rustoria_renderer::gles::create_array_buffer(size as usize, data_ptr);
    let result = [buffer, succeeded as jint];
    match env.new_int_array(2) {
        Ok(array) => {
            if env.set_int_array_region(&array, 0, &result).is_ok() {
                array.into_raw()
            } else {
                if buffer > 0 {
                    let _ = rustoria_renderer::gles::delete_array_buffers(&[buffer]);
                }
                std::ptr::null_mut()
            }
        }
        Err(_) => {
            if buffer > 0 {
                let _ = rustoria_renderer::gles::delete_array_buffers(&[buffer]);
            }
            std::ptr::null_mut()
        }
    }
}

/// Updates a Rust-managed GLES array buffer from an Android direct buffer.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeUpdateArrayBufferSubData(
    mut env: JNIEnv,
    _class: JClass,
    buffer: jint,
    data: JObject,
    size: jint,
) -> jboolean {
    if buffer <= 0 || size <= 0 || data.is_null() {
        return 0;
    }
    let data = JByteBuffer::from(data);
    if env.get_direct_buffer_capacity(&data).unwrap_or(0) < size as usize {
        return 0;
    }
    let Ok(address) = env.get_direct_buffer_address(&data) else {
        return 0;
    };
    if address.is_null() {
        return 0;
    }
    rustoria_renderer::gles::update_array_buffer_sub_data(
        buffer,
        address.cast_const().cast::<std::ffi::c_void>(),
        size as usize,
    ) as jboolean
}

/// Deletes one GLES array buffer on the active context thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeDeleteArrayBuffer(
    _env: JNIEnv,
    _class: JClass,
    buffer: jint,
) -> jboolean {
    rustoria_renderer::gles::delete_array_buffers(&[buffer]) as jboolean
}

/// Deletes a bounded array of GLES buffer names on the active context thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeDeleteArrayBuffers(
    mut env: JNIEnv,
    _class: JClass,
    buffers: jintArray,
) -> jboolean {
    if buffers.is_null() {
        return 0;
    }
    let buffers = unsafe { JIntArray::from_raw(buffers) };
    let Ok(length) = env.get_array_length(&buffers) else {
        return 0;
    };
    if length <= 0
        || length as usize
            > rustoria_renderer::MAX_RETIRED_GPU_BUFFERS
                + rustoria_renderer::MAX_GPU_RESIDENT_CHUNKS
                + 1
    {
        return 0;
    }
    let mut names = vec![0_i32; length as usize];
    if env.get_int_array_region(&buffers, 0, &mut names).is_err() {
        return 0;
    }
    rustoria_renderer::gles::delete_array_buffers(&names) as jboolean
}

/// Clears a bounded number of pending GLES errors on the active context thread.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeClearGlErrors(
    _env: JNIEnv,
    _class: JClass,
) -> jboolean {
    rustoria_renderer::gles::clear_gl_errors() as jboolean
}
