# Rustoria

Rustoria is an independent, Rust-first voxel sandbox project for Android, beginning with an ARMv7 feasibility target.

The long-term design aims to recreate selected gameplay systems associated with the Minecraft 1.10.2 era through a clean-room implementation. Rustoria does **not** bundle Minecraft code, assets, Java, a JVM, or Forge. Compatibility with existing Java mods is not a project goal; extensions will use a Rustoria-owned mod API.

## Current status

**Prototype 0.1 — world-core and persistence foundations.** The repository contains dependency-light Rust crates for the engine facade, voxel-world primitives, versioned world/chunk codecs, save/load orchestration, and a desktop/test filesystem adapter. Android SAF storage and ARMv7 packaging are not implemented yet. This is not a playable game or an Android APK.

## Workspace

- `crates/engine` — top-level runtime facade.
- `crates/world` — block and chunk data primitives.
- `crates/renderer` — renderer-facing types and backend boundary.
- `docs/ROADMAP.md` — detailed project task board.
- `docs/EXECUTION_PLAN.md` — ordered phases, dependencies, and acceptance gates.
- `docs/PERSISTENCE.md` — save/load API and storage adapter guarantees.
- `docs/ANDROID_ARMV7.md` — Android target notes and validation checklist.

## Build and test

Install a stable Rust toolchain, then run:

```sh
cargo test --workspace
cargo check --workspace
```

Android cross-compilation is not configured as a finished pipeline yet. The desktop filesystem adapter is excluded from Android builds; Android must use the SAF-backed storage adapter under the user's selected shared internal-storage folder. See `docs/ANDROID_STORAGE.md` and the Android notes before attempting an APK build.

## Principles

1. Rust owns gameplay and engine logic.
2. Keep the core workspace portable and testable on a desktop host.
3. Validate ARMv7 and graphics-driver support on real devices before choosing a rendering backend.
4. Keep mod loading isolated behind a documented API; arbitrary native mod code is not sandboxed.
5. Use only original or properly licensed code and assets.

## License

No project license has been selected yet. Until one is added, all rights are reserved by the respective copyright holder(s).
