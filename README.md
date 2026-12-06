# Rustoria

Rustoria is an Android launcher project targeting Minecraft Java 1.10.2 + Forge + mods, with ARMv7 as a first-class compatibility target. Rust owns launcher services; the Java runtime remains necessary for Minecraft and existing Forge mods.

Rustoria does not reimplement Minecraft or Forge in Rust: doing so would break compatibility with existing Java Forge mods. Game files must be obtained through permitted official download flows; this repository must not bundle proprietary Minecraft code or assets. Rust is intended to handle version/profile management, downloads and verification, install transactions, mod inventory, launch planning, storage, and diagnostics. Minecraft 1.10.2, Forge, and Java mods still execute on a compatible Java runtime.

## Current status

**Early prototype — Rust engine foundations and Android shell.** The repository contains Rust crates for voxel-world primitives, versioned world/chunk codecs, save/load orchestration, JNI storage bridges, and a GLES2 preview probe. The Android shell now has a navigation drawer with Home, Play Minecraft 1.10.2, Worlds, Mods, Storage, Multiplayer, Settings, and Engine status sections.

This is **not yet a working Minecraft launcher**. The Play entry is UI scaffolding and currently explains the missing runtime; it does not start Minecraft. The repository still lacks the Java 8 Android runtime, official version installer, Minecraft 1.10.2 profile assembly, Forge installation, game process controller, and functional Mods manager. The SAF emulator picker test is also still failing and needs system-log diagnostics. See `docs/MINECRAFT_LAUNCHER_MIGRATION.md` for the ordered conversion plan and compatibility boundary.

## Product priorities

The immediate goal is a working Minecraft 1.10.2 + Forge launch path on ARMv7, followed by isolated mod profiles, reliable save preservation, and real-device compatibility tests. The Rust voxel prototype remains separate and must not be presented as Minecraft. Settings and launch controls must not claim functionality until connected to a real runtime.

## Workspace

- `crates/engine` — top-level runtime facade.
- `crates/world` — block and chunk data primitives.
- `crates/renderer` — renderer-facing types and backend boundary.
- `docs/ROADMAP.md` — detailed project task board.
- `docs/EXECUTION_PLAN.md` — ordered phases, dependencies, and acceptance gates.
- `docs/PERSISTENCE.md` — save/load API and storage adapter guarantees.
- `docs/WORLD_MANIFEST.md` — additive manifest binary format and the required future commit/recovery protocol.
- `docs/SAF_TEST_MATRIX.md` — planned provider and failure-path validation matrix.
- `docs/ANDROID_ARMV7.md` — Android target notes and validation checklist.

## Build and test

Install a stable Rust toolchain, then run:

```sh
cargo test --workspace
cargo check --workspace
```

The Android debug APK is packaged by the GitHub Actions workflow. CI packaging does not prove the GLES2 cube preview works on the physical phone; that screen still needs a device check. The isolated SAF/JNI round-trip has passed on the user's phone, but gameplay world creation and save/load are not connected yet. See `docs/ANDROID_STORAGE.md` and `docs/ANDROID_ARMV7.md`.

## Principles

1. Rust owns portable launcher services and the independent voxel-engine prototype.
2. Keep Minecraft/Forge Java compatibility intact; do not claim Java mods can run on a Rust-only replacement.
3. Keep version profiles isolated and preserve all user data during updates and failed installs.
4. Validate ARMv7 JVM, native libraries, graphics translation, and input on real devices.
5. Use official permitted download sources and respect the licenses/terms for Forge and third-party mods.

## License

No project license has been selected yet. Until one is added, all rights are reserved by the respective copyright holder(s).
