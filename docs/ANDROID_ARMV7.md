# Android ARMv7 build notes

Rust's Android target for 32-bit ARM is:

```text
armv7-linux-androideabi
```

The corresponding Android ABI name used by APK packaging is:

```text
armeabi-v7a
```

## Current status

This repository does not yet contain an Android application shell, JNI bridge, NDK build script, or APK pipeline. The workspace is currently host-buildable Rust code only.

## Planned validation

1. Install a stable Rust toolchain and Android NDK.
2. Add the `armv7-linux-androideabi` Rust target.
3. Build a minimal Rust shared library for the target.
4. Package it in a minimal Android app.
5. Test installation, launch, lifecycle, input, and memory use on a physical ARMv7 device.
6. Validate graphics APIs and GPU driver behavior separately; ABI compatibility alone does not guarantee rendering support.

Do not claim ARMv7 support is complete until a packaged build has been run successfully on real hardware.
