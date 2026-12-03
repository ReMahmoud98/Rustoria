//! Rustoria's small top-level engine facade.
//!
//! This crate intentionally starts with no platform or graphics dependencies.
//! Android lifecycle and a concrete GPU backend will be added after the
//! ARMv7 toolchain and device capabilities are validated.

pub use rustoria_renderer as renderer;
pub use rustoria_world as world;

#[cfg(target_os = "android")]
mod android_storage;

#[cfg(target_os = "android")]
use jni::objects::{JClass, JObject};
#[cfg(target_os = "android")]
use jni::sys::jint;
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
