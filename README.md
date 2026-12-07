# Rustoria

Rustoria is an independent, Rust-first voxel sandbox project for Android, beginning with an ARMv7 feasibility target.

Rustoria aims for broad Minecraft-like gameplay parity, using an independent clean-room implementation with Rust owning the world, simulation, gameplay rules, content, and renderer core. Rustoria is a standalone game, not a launcher. It does not bundle Minecraft source code, proprietary assets, Java Edition, a JVM, Forge, Fabric, or any external modloader. Features traditionally supplied by mods are implemented as permanent built-in Rustoria game systems.

## Current status

**Prototype 0.1 — engine foundations and Android shell.** The repository contains Rust crates for voxel-world primitives, versioned world/chunk codecs, an additive world-manifest integrity codec, save/load orchestration, and a desktop/test filesystem adapter. The Android ARMv7 diagnostic APK now has a Rustoria-branded landing screen and launcher icon, and attempts a JNI smoke check at startup.

This is **not a playable game**. The Android shell now includes a GLES2 device-preview screen that draws a touch-rotatable colored cube, and the Rust↔SAF diagnostic passed on the user's phone. That preview is an isolated graphics probe, not the Rust engine renderer: world creation/listing, terrain rendering, player controls, gameplay loop, and gameplay save/load integration are still missing. The current home screen is a progress/status shell, not a finished game menu. Android shared-storage access must use SAF; world data must stay in the user's selected shared internal-storage folder under `Rustoria/`, never `Android/data` or app-private storage.

## Product priorities

The immediate goal is a genuinely playable Android game: create/enter/reopen a world, render 3D terrain, move and interact with touch controls, and save progress in shared internal storage. Then deliver functional settings for graphics, performance, controls, and HUD/interface, followed by measured ARMv7 stability work. Built-in content expansion follows the playable core and uses the same versioned Rust systems and save formats. Settings must not be displayed as functional until they are connected to real engine behavior.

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

1. Rust owns gameplay and engine logic.
2. Keep the core workspace portable and testable on a desktop host.
3. Validate ARMv7 and graphics-driver support on real devices before choosing a rendering backend.
4. Keep gameplay content built into the game; do not add a modloader, plugin runtime, or external mod installation workflow.
5. Use only original or properly licensed code and assets.

## License

No project license has been selected yet. Until one is added, all rights are reserved by the respective copyright holder(s).
