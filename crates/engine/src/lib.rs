//! Rustoria's small top-level engine facade.
//!
//! This crate intentionally starts with no platform or graphics dependencies.
//! Android lifecycle and a concrete GPU backend will be added after the
//! ARMv7 toolchain and device capabilities are validated.

pub use rustoria_renderer as renderer;
pub use rustoria_world as world;

/// Engine identity exposed to launchers, diagnostics, and tests.
pub const ENGINE_NAME: &str = "Rustoria";

/// Current workspace prototype version.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Stable C ABI smoke-test symbol for the first Android native-library build.
///
/// The value is deliberately just an identity marker: it proves that the
/// shared library exports a callable Rust-owned symbol, not that an Android
/// activity, JNI bridge, or game runtime exists yet.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn rustoria_android_smoke_value() -> u32 {
    0x5253_5452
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
