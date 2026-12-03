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

The engine crate now builds as both a Rust library (`rlib`) and a C-compatible
shared library (`cdylib`). On Android it exports the
`rustoria_android_smoke_value` C ABI symbol as a minimal native-load marker.

The GitHub Actions Android ARMv7 job passed in run
[47062240911](https://github.com/ReMahmoud98/Rustoria/actions/runs/47062240911).
It performed these checks:

1. Installed Rust's `armv7-linux-androideabi` target.
2. Installed Android NDK `27.2.12479018` and configured its API-24 ARMv7 Clang linker.
3. Built `rustoria-engine` in release mode for the Android target.
4. Verified the output is ELF32 / ARM and that the smoke symbol is exported.
5. Uploaded `librustoria_engine.so` as the 14-day workflow artifact
   `rustoria-engine-android-armeabi-v7a`.

The verified ELF reports ARM EABI5, Android API 24, and a 32-bit shared-object
type. The host formatting, workspace check, Clippy, and test job also passed
in the same workflow run.

This is a cross-compilation and ELF-ABI proof only. It does **not** prove that
an APK can load the library, that JNI or an Android activity works, or that the
library runs on the target phone.

## Remaining validation

1. Add the smallest Android application shell and package the library under
   `lib/armeabi-v7a/`.
2. Load and call the exported smoke symbol from Android, with clear error reporting.
3. Install and test on a physical ARMv7 device: cold start, shutdown, pause/resume,
   memory behavior, touch input, and back navigation.
4. Validate graphics APIs and GPU driver behavior separately; ABI compatibility
   alone does not guarantee rendering support.

Do not claim ARMv7 device support complete until a packaged build has been run
successfully on real hardware.
