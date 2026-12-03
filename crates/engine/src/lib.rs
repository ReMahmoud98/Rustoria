//! Rustoria's small top-level engine facade.
//!
//! This crate intentionally starts with no platform or graphics dependencies.
//! Android lifecycle and a concrete GPU backend will be added after the
//! ARMv7 toolchain and device capabilities are validated.

pub use frame_metrics::{FrameMetrics, FrameTimeWindow};
pub use rustoria_renderer as renderer;
pub use rustoria_world as world;

pub mod frame_metrics;
mod generation_worker_pool;
pub mod mesh_jobs;
pub mod mesh_worker_pool;
pub mod terrain_runtime;
pub use mesh_jobs::{MeshBuildInput, MeshBuildResult};
pub use mesh_worker_pool::{MeshWorkerPool, MAX_MESH_WORKERS, MAX_QUEUED_MESH_JOBS};
pub use terrain_runtime::{
    PerformanceSettings, TerrainEditError, TerrainMemoryStats, TerrainRuntime, TerrainTickReport,
};

#[cfg(any(target_os = "android", test))]
use rustoria_renderer::{build_chunk_mesh_greedy_with_neighbors, ChunkNeighbors};
#[cfg(any(target_os = "android", test))]
use rustoria_world::{ChunkPosition, TerrainGenerator};

#[cfg(target_os = "android")]
mod android_storage;

#[cfg(target_os = "android")]
use jni::objects::{JClass, JObject};
#[cfg(target_os = "android")]
use jni::sys::{jfloatArray, jint};
#[cfg(target_os = "android")]
use jni::JNIEnv;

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
pub extern "system" fn Java_dev_rustoria_app_MainActivity_nativeGenerationStorageRoundTrip<'local>(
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
                if pending { env.exception_clear() } else { Ok(()) }
            });
            -1
        }
        Err(_) => {
            let _ = env.exception_check().and_then(|pending| {
                if pending { env.exception_clear() } else { Ok(()) }
            });
            -2
        }
    }
}

#[cfg(any(target_os = "android", test))]
/// Builds a 3×3 terrain window using the world's deterministic terrain generator.
/// Neighbor-aware greedy meshing removes internal faces between loaded chunks.
fn preview_terrain_vertices(seed: u64, center_x: i32, center_z: i32) -> Vec<f32> {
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
        let chunk_dx = (index % 3) as f32 - 1.0;
        let chunk_dz = (index / 3) as f32 - 1.0;
        for index in mesh.indices {
            let vertex = mesh.vertices[index as usize];
            let x = (chunk_dx * 16.0 + f32::from(vertex.position[0]) - 8.0) / 24.0;
            let y = f32::from(vertex.position[1]) / 64.0 - 0.65;
            let z = (chunk_dz * 16.0 + f32::from(vertex.position[2]) - 8.0) / 24.0;
            vertices.extend([
                x,
                y,
                z,
                f32::from(vertex.color[0]) / 255.0,
                f32::from(vertex.color[1]) / 255.0,
                f32::from(vertex.color[2]) / 255.0,
            ]);
        }
        // Keep JNI transfer bounded even if terrain settings later become denser.
        if vertices.len() > 1_500_000 {
            return Vec::new();
        }
    }
    vertices
}

/// Supplies a deterministic 3×3 Rust terrain window to the GLES2 preview.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_GlesPreviewActivity_nativeTerrainMesh<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    seed: jni::sys::jlong,
    center_x: jint,
    center_z: jint,
) -> jfloatArray {
    let result =
        std::panic::catch_unwind(|| preview_terrain_vertices(seed as u64, center_x, center_z));
    let Ok(vertices) = result else {
        return std::ptr::null_mut();
    };
    if vertices.is_empty() || vertices.len() > i32::MAX as usize {
        return std::ptr::null_mut();
    }
    let Ok(array) = env.new_float_array(vertices.len() as i32) else {
        return std::ptr::null_mut();
    };
    if env.set_float_array_region(&array, 0, &vertices).is_err() {
        return std::ptr::null_mut();
    }
    array.into_raw()
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    #[test]
    fn rust_terrain_window_contains_finite_greedy_triangles() {
        let vertices = preview_terrain_vertices(0x5255_5354_4F52_4941, 0, 0);
        assert!(!vertices.is_empty());
        assert_eq!(vertices.len() % 18, 0);
        assert!(vertices.iter().all(|value| value.is_finite()));
        assert!(vertices
            .iter()
            .step_by(6)
            .all(|value| (-1.1..=1.1).contains(value)));
    }

    #[test]
    fn terrain_window_rejects_chunk_coordinate_overflow() {
        assert!(preview_terrain_vertices(1, i32::MAX, 0).is_empty());
        assert!(preview_terrain_vertices(1, 0, i32::MIN).is_empty());
    }

    #[test]
    fn terrain_window_is_deterministic_for_the_same_seed_and_center() {
        let first = preview_terrain_vertices(77, -2, 3);
        let second = preview_terrain_vertices(77, -2, 3);
        assert_eq!(first, second);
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
