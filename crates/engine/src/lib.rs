//! Rustoria's small top-level engine facade.
//!
//! This crate intentionally starts with no platform or graphics dependencies.
//! Android lifecycle and a concrete GPU backend will be added after the
//! ARMv7 toolchain and device capabilities are validated.

pub use rustoria_renderer as renderer;
pub use rustoria_world as world;

#[cfg(any(target_os = "android", test))]
use rustoria_renderer::build_chunk_mesh_greedy;
#[cfg(any(target_os = "android", test))]
use rustoria_world::{Block, Chunk, ChunkPosition};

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

#[cfg(any(target_os = "android", test))]
/// Builds a small original voxel sample using the production Rust greedy mesher.
/// The result is interleaved XYZ/RGB floats suitable for a GLES2 triangle draw.
fn preview_mesh_vertices() -> Vec<f32> {
    let mut chunk = Chunk::new(ChunkPosition::default());
    for z in 3..13 {
        for x in 3..13 {
            let height = 2 + ((x + z) % 3);
            for y in 0..height {
                let block = if y + 1 == height {
                    Block::GRASS
                } else {
                    Block::DIRT
                };
                let _ = chunk.set(x, y, z, block);
            }
        }
    }
    let mesh = build_chunk_mesh_greedy(&chunk);
    let mut vertices = Vec::with_capacity(mesh.indices.len() * 6);
    for index in mesh.indices {
        let vertex = mesh.vertices[index as usize];
        vertices.extend([
            f32::from(vertex.position[0]) / 8.0 - 1.0,
            f32::from(vertex.position[1]) / 16.0 - 1.0,
            f32::from(vertex.position[2]) / 8.0 - 1.0,
            f32::from(vertex.color[0]) / 255.0,
            f32::from(vertex.color[1]) / 255.0,
            f32::from(vertex.color[2]) / 255.0,
        ]);
    }
    vertices
}

/// Supplies Rust-generated greedy-mesh triangles to the isolated GLES2 preview.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_rustoria_app_GlesPreviewActivity_nativePreviewMesh<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jfloatArray {
    let result = std::panic::catch_unwind(preview_mesh_vertices);
    let Ok(vertices) = result else {
        return std::ptr::null_mut();
    };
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
    fn rust_preview_mesh_contains_finite_greedy_triangles() {
        let vertices = preview_mesh_vertices();
        assert!(!vertices.is_empty());
        assert_eq!(vertices.len() % 18, 0);
        assert!(vertices.iter().all(|value| value.is_finite()));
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
