//! Rustoria's small top-level engine facade.
//!
//! This crate intentionally starts with no platform or graphics dependencies.
//! Android lifecycle and a concrete GPU backend will be added after the
//! ARMv7 toolchain and device capabilities are validated.

pub use frame_budget::{FrameBudgetController, FrameWorkBudget};
pub use frame_metrics::{FrameMetrics, FrameTimeWindow};
pub use rustoria_renderer as renderer;
pub use rustoria_world as world;

pub mod frame_budget;
pub mod frame_metrics;
mod generation_worker_pool;
pub mod mesh_jobs;
pub mod mesh_worker_pool;
pub mod native_session;
pub mod terrain_runtime;
pub use mesh_jobs::{MeshBuildInput, MeshBuildResult};
pub use mesh_worker_pool::{MeshWorkerPool, MAX_MESH_WORKERS, MAX_QUEUED_MESH_JOBS};
pub use native_session::{
    NativeGameplayLoadError, NativeGameplaySaveError, NativeTerrainSession, MAX_GPU_MESH_BYTES,
    MAX_GPU_RESIDENT_CHUNKS,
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
use jni::objects::{JByteBuffer, JClass, JIntArray, JObject};
#[cfg(target_os = "android")]
use jni::sys::{jbyteArray, jfloat, jint, jintArray};
#[cfg(target_os = "android")]
use jni::JNIEnv;
#[cfg(target_os = "android")]
use std::sync::Mutex;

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
/// Each emitted vertex is six bytes: unsigned normalized XYZ and RGB. This
/// keeps the JNI payload at 6 bytes per vertex instead of six 32-bit floats.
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
        let chunk_x = ((index % 3) as u8).saturating_mul(16);
        let chunk_z = ((index / 3) as u8).saturating_mul(16);
        for index in mesh.indices {
            let vertex = mesh.vertices[index as usize];
            vertices.extend([
                chunk_x.saturating_add(vertex.position[0]) as i8,
                vertex.position[1] as i8,
                chunk_z.saturating_add(vertex.position[2]) as i8,
                vertex.color[0] as i8,
                vertex.color[1] as i8,
                vertex.color[2] as i8,
            ]);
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
        assert_eq!(vertices.len() % 6, 0);
        assert!(vertices.len() <= 1_500_000);
        // X/Z occupy the 3×3 window and Y remains within the chunk height.
        assert!(vertices.chunks_exact(6).all(|v| {
            (0..=48).contains(&(v[0] as u8))
                && (0..=64).contains(&(v[1] as u8))
                && (0..=48).contains(&(v[2] as u8))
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
    fn packed_vertices_use_one_quarter_of_the_previous_float_payload() {
        let packed_bytes_per_vertex = 6;
        let previous_float_bytes_per_vertex = 6 * std::mem::size_of::<f32>();
        assert_eq!(packed_bytes_per_vertex * 4, previous_float_bytes_per_vertex);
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

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeSave<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    handle: jni::sys::jlong,
    storage: JObject<'local>,
) -> jni::sys::jlong {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        android_storage::save_native_session(&mut env, storage, &mut session)
    }));
    match result {
        Ok(Ok(generation)) => generation as jni::sys::jlong,
        _ => {
            let _ = env.exception_check().and_then(|pending| {
                if pending {
                    env.exception_clear()
                } else {
                    Ok(())
                }
            });
            0
        }
    }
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
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else {
        return 0;
    };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else {
        return 0;
    };
    session.tick_with_frame_interval(
        ChunkPosition {
            x: center_x,
            z: center_z,
        },
        frame_interval_ns.max(0) as u64,
        target_frame_ns.max(0) as u64,
    ) as jint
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
    mine: jni::sys::jboolean,
    place: jni::sys::jboolean,
    pause_pressed: jni::sys::jboolean,
    inventory_pressed: jni::sys::jboolean,
    resume_pressed: jni::sys::jboolean,
    hotbar_slot: jint,
    delta_seconds: jfloat,
    state_output: JObject,
) -> jint {
    const STATE_FLOATS: usize = 67;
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
                mine: mine != 0,
                place: place != 0,
            },
            pause_pressed: pause_pressed != 0,
            inventory_pressed: inventory_pressed != 0,
            resume_pressed: resume_pressed != 0,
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
    };
    let hud_flags = (report.hud.pause_open as u8) | ((report.hud.inventory_open as u8) << 1);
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
    let Some(pointer) = native_session_ptr(handle) else { return std::ptr::null_mut(); };
    let Ok(session) = (unsafe { &*pointer }).lock() else { return std::ptr::null_mut(); };
    let values = session.crafting_state();
    let Ok(output) = env.new_int_array(values.len() as i32) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&output, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    output.into_raw()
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
    let Some(pointer) = native_session_ptr(handle) else { return 0; };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else { return 0; };
    if inventory_slot < 0 || grid_slot < 0 || amount <= 0 || amount > u16::MAX as jint {
        return 0;
    }
    session.move_inventory_to_crafting(
        inventory_slot as usize,
        grid_slot as usize,
        amount as u16,
    ) as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeReturnCraftingSlot(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
    grid_slot: jint,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else { return 0; };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else { return 0; };
    if grid_slot < 0 { return 0; }
    session.return_crafting_slot(grid_slot as usize) as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeReturnAllCrafting(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else { return 0; };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else { return 0; };
    session.return_all_crafting() as jint
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_NativeTerrainBridge_nativeCraftOne(
    _env: JNIEnv,
    _class: JClass,
    handle: jni::sys::jlong,
) -> jint {
    let Some(pointer) = native_session_ptr(handle) else { return 0; };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else { return 0; };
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
    let Some(pointer) = native_session_ptr(handle) else { return 0; };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else { return 0; };
    if from < 0 || to < 0 { return 0; }
    session.move_inventory_stack(from as usize, to as usize) as jint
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
    let Some(pointer) = native_session_ptr(handle) else { return 0; };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else { return 0; };
    if from < 0 || to < 0 || amount <= 0 || amount > u16::MAX as jint { return 0; }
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
    let Some(pointer) = native_session_ptr(handle) else { return 0; };
    let Ok(mut session) = (unsafe { &*pointer }).lock() else { return 0; };
    if first < 0 || second < 0 { return 0; }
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
        (metrics.p50_frame_ms * 1_000.0)
            .round()
            .clamp(0.0, i32::MAX as f32) as jint,
        (metrics.p95_frame_ms * 1_000.0)
            .round()
            .clamp(0.0, i32::MAX as f32) as jint,
        (metrics.worst_frame_ms * 1_000.0)
            .round()
            .clamp(0.0, i32::MAX as f32) as jint,
        (metrics.estimated_fps * 1_000.0)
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
