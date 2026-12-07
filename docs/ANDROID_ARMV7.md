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

The Android app has a Rustoria-branded landing/status screen and vector launcher
icon. A separate GLES2 terrain preview is driven by the Rust `NativeTerrainSession`:
Rust performs terrain generation, streaming, meshing, packed vertex preparation,
and adaptive work scheduling; Android performs the context-bound GLES2 calls.
The preview is still not a playable game or completed main menu because it uses
a temporary seeded session and lacks world selection, player camera controls,
block interaction, and the gameplay save/resume lifecycle.

GitHub Actions run
[47063637273](https://github.com/ReMahmoud98/Rustoria/actions/runs/47063637273)
previously passed both the Rust checks and the Android ARMv7 APK job. The
Android job:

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

That run predates the branded-screen changes. The updated APK must pass CI
again, then be installed and exercised on a physical ARMv7 phone.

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
