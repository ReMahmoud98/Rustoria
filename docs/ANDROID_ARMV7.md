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

The engine crate builds as both a Rust library (`rlib`) and a C-compatible
shared library (`cdylib`). On Android it exports the
`rustoria_android_smoke_value` C ABI marker and the JNI entry point
`Java_dev_rustoria_app_MainActivity_nativeSmoke`.

The Android app has a Rustoria-branded diagnostic landing/status screen, SAF world catalogue, and a separate GLES2 gameplay prototype driven by the Rust `NativeTerrainSession`. Rust owns terrain generation, streaming, meshing, player movement/look, targeting, mining/placement, HUD/inventory/crafting state, stable world/player snapshot construction, and adaptive work scheduling; Android forwards platform input/surface events, performs GLES2 API calls, and executes SAF document operations. The prototype has touch controls and background save tickets, but remains visually provisional and is not a finished main-menu/gameplay product. Lifecycle, provider behavior, full emulator instrumentation, and physical ARMv7 save/reopen/performance acceptance remain outstanding.

GitHub Actions run
[47877318249](https://github.com/ReMahmoud98/Rustoria/actions/runs/47877318249)
passed Rust formatting/workspace checks/Clippy and all Rust tests (71 engine,
29 renderer, 209 world), Android JVM unit tests, and ARMv7/x86_64 native ABI/JNI
checks. The APK packaging job was skipped; this run does not produce an APK.

A previous smoke run [47063637273](https://github.com/ReMahmoud98/Rustoria/actions/runs/47063637273)
passed the Android ARMv7 APK job before the current 256-high renderer/storage
changes. The manual Android job:

1. Installs Rust target `armv7-linux-androideabi`, Java 17, Android SDK 35,
   and NDK `27.2.12479018`.
2. Builds the engine shared library with the API-24 ARMv7 NDK linker.
3. Verifies ELF32 / ARM and both exported smoke symbols.
4. Packages the library at `lib/armeabi-v7a/librustoria_engine.so`.
5. Builds the debug APK with Gradle 8.9.
6. Checks the APK application ID, extracts the packaged library and verifies
   its ELF architecture and JNI symbol again, then validates the APK debug
   signature with `apksigner`.
7. Uploads the APK as the 14-day workflow artifact
   `rustoria-armv7-smoke-apk`.

The previous APK run predates the 256-high chunk and ten-byte vertex changes. A new smoke APK must be explicitly authorized, packaged, installed, and exercised on a physical ARMv7 phone before claiming device support.

## What is not verified yet

CI package checks do not prove that Android on the target phone can install
and launch the app, that the JNI call succeeds at runtime, or that pause,
resume, and process shutdown work correctly. Those require a physical-device
test.

The app has a working renderer preview, native session bridge, and SAF diagnostic.
The production world list/create/open flow, player-controlled gameplay surface,
and SAF-backed gameplay save/reopen lifecycle are still incomplete.

## Remaining validation

1. Build the updated debug APK and inspect its contents and signature.
2. Install it on a physical ARMv7 Android device.
3. Confirm the Rustoria icon and landing screen appear.
4. Confirm the JNI engine-status card reports the expected result.
5. Test cold start, shutdown, pause/resume, memory behavior, touch input, and
   back navigation.
6. Validate graphics APIs and GPU driver behavior separately; ABI compatibility
   alone does not guarantee rendering support.

Do not claim ARMv7 device support complete until the updated APK has been
launched and the JNI smoke call has succeeded on real hardware.
