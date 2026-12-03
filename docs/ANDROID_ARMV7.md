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

A minimal Android application shell exists at `android/app`. Its activity
loads `librustoria_engine.so`, calls the JNI smoke method, and displays whether
the expected marker was returned. It is a native-loading test shell, not the
game UI or gameplay runtime.

GitHub Actions run
[47063637273](https://github.com/ReMahmoud98/Rustoria/actions/runs/47063637273)
passed both the Rust checks and the Android ARMv7 APK job. The Android job:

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

The build log reported `BUILD SUCCESSFUL`; all verification steps passed.
The uploaded artifact is available from the workflow's Artifacts section.

## What is not verified yet

CI proves that an installable debug APK is assembled and contains the expected
32-bit native library. It does not prove that Android on the target phone can
install and launch it, that the JNI call succeeds at runtime, or that pause,
resume, and process shutdown work correctly. Those require a physical-device
test.

The shell currently has no world UI, renderer, player, gameplay, SAF storage,
or world saving.

## Remaining validation

1. Install the debug APK on a physical ARMv7 Android device.
2. Launch it and confirm the screen says
   `Rustoria native engine loaded successfully. ARMv7 JNI smoke test passed.`
3. Record any installation, launch, or native-linker error before proceeding.
4. Test cold start, shutdown, pause/resume, memory behavior, touch input, and
   back navigation.
5. Validate graphics APIs and GPU driver behavior separately; ABI compatibility
   alone does not guarantee rendering support.

Do not claim ARMv7 device support complete until the APK has been launched and
the JNI smoke call has succeeded on real hardware.
