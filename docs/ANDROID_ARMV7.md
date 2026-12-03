# Android ARMv7 build notes

Rust's Android target for 32-bit ARM is:

```text
armv7-linux-androideabi
```

The corresponding Android ABI name used by APK packaging is:

```text
armeabi-v7a
```

## Current implementation status

The engine crate now builds as both an Rust library (`rlib`) and a C-compatible
shared library (`cdylib`). On Android it exports the
`rustoria_android_smoke_value` C ABI symbol as a minimal native-load marker.

GitHub Actions has an `android-armv7` job that:

1. Installs Rust's `armv7-linux-androideabi` target.
2. Installs Android NDK `27.2.12479018` and configures its API-24 ARMv7 Clang linker.
3. Builds `rustoria-engine` in release mode for the Android target.
4. Checks that the output is ELF32 / ARM and that the smoke symbol is exported.
5. Uploads `librustoria_engine.so` as a 14-day workflow artifact.

This is a cross-compilation and ELF-ABI proof only. It does **not** prove that
an APK can load the library, that JNI or an Android activity works, or that the
library runs on the target phone.

## Remaining validation

1. Confirm the Android ARMv7 Actions job passes and inspect its ELF verification output.
2. Add the smallest Android application shell and package the library under
   `lib/armeabi-v7a/`.
3. Load and call the exported smoke symbol from Android, with clear error reporting.
4. Install and test on a physical ARMv7 device: cold start, shutdown, pause/resume,
   memory behavior, touch input, and back navigation.
5. Validate graphics APIs and GPU driver behavior separately; ABI compatibility
   alone does not guarantee rendering support.

Do not claim ARMv7 device support complete until a packaged build has been run
successfully on real hardware.
