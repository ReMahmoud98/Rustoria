# Rustoria ordered execution plan

This is the active task sequence for the project. Work moves top-to-bottom within
a phase. A task is marked **Done** only after code, automated checks, and any
required target-device verification are complete. Documentation alone never
counts as implementation.

## Non-negotiable project constraints

- Independent Rust-first project; do not modify Starling or NovaCraft.
- ARMv7 / armeabi-v7a is the minimum Android target.
- User worlds and managed files belong under the user's selected
  Internal storage/Rustoria/ shared-storage folder.
- Never silently use Android/data or app-private /data/user/0 for world saves.
- Android 10+ storage access must use SAF and retain the user's granted folder
  permission.
- No Minecraft proprietary code/assets, Java runtime, Forge, or Java JAR mods.
- Reuse third-party code only after license and compatibility review.

## Current milestone snapshot

| Area | Status | Evidence / remaining boundary |
| --- | --- | --- |
| Rust workspace and CI | Done | Workspace, fmt, check, Clippy, and tests pass |
| Chunk/world core | Done (baseline) | Coordinate handling, revisions, edits, streaming, terrain |
| Versioned metadata and chunk codecs | Done (baseline) | Strict in-memory binary codecs |
| Save/load orchestration | Done (baseline) | Metadata/chunk save, dirty chunk saves, world load |
| Desktop filesystem adapter | Done (baseline) | Atomic temp-file replacement and filesystem tests |
| Android launcher shell | Implemented (placeholder) | Branded status screen, icon, JNI smoke check; not a playable game |
| Android shared-storage integration | Partially implemented | SAF picker, persisted URI grant, and directory bootstrap are coded; document adapter and device test remain |
| Whole-world crash recovery | Not started | Multi-file journal/manifest and recovery tests |
| ARMv7 Android APK packaging | Previously CI verified | Updated branded APK still needs CI and physical phone verification |
| Renderer and playable game | Not started | No selected backend, first frame, world UI, or gameplay loop yet |

## Ordered phases and acceptance gates

| Order | Phase | Tasks | Exit criteria | Status |
| ---: | --- | --- | --- | --- |
| 0 | Build foundation | Pin toolchain; document Rust MSRV; dependency/license audit; contribution rules; versioning policy | Reproducible CI, license inventory, documented build commands | In progress |
| 1 | ARMv7 feasibility | Build armv7-linux-androideabi library; verify ELF ABI; package in APK; install, launch, and call JNI on device | Installable 32-bit APK loads the native library and smoke call succeeds on a real ARMv7 device | In progress |
| 2 | Android storage | SAF picker, persist URI grant, create Rustoria/Worlds/Mods/Backups, implement document read/write and bridge to Rust WorldStorage | Real device creates, saves, closes, and reloads a world in shared internal storage; no Android/data fallback | In progress (folder bootstrap implemented; document IO pending) |
| 3 | Persistence safety | World manifest/journal; recover interrupted saves; player state format; autosave scheduler; format migrations | Fault-injection tests recover the last complete world after interrupted writes; player state round-trips | In progress |
| 4 | Renderer proof | Compare GLES 2/3; test shader/compiler support; select backend only after ARMv7 smoke test; clear screen and triangle | Stable first frame on target phone; pause/resume and context recreation tested | Not started |
| 5 | Voxel rendering | Face visibility rules; chunk meshing; mesh invalidation queue; upload budget; batching; frustum culling | Correct visible terrain, bounded frame work, measured draw calls and frame time | Not started |
| 6 | Streaming and memory | Worker pool; generation dispatch/commit; frame-time budgets; resident tracking; total memory budget; eviction; save-before-evict | Stress tests show bounded queues/memory and no dirty-data loss while moving | In progress |
| 7 | Terrain | ARMv7 generation benchmarks; caves; biomes; structures; deterministic reload tests | Terrain features deterministic and within measured CPU/memory budgets | In progress |
| 8 | Player and gameplay | Player state; camera; movement; collision; gravity; targeting; block interaction; hotbar | A player can enter, move through, edit, save, and reload a world | Not started |
| 9 | Modding | Data-driven content first; manifest; namespaced IDs; dependency/load-order validation; sandbox limits; compatibility version | Sample content mod loads safely with clear conflict/error reporting | Not started |
| 10 | UI, audio, accessibility | Branded prototype status screen exists; next: navigable main menu, world list/create, settings, touch controls, audio, Arabic/English, RTL | Complete navigable interface tested on target display and touch input | In progress (placeholder only) |
| 11 | Quality and release | ARMv7 profiling; long-session/thermal tests; crash diagnostics; APK size/startup; compatibility matrix; release signing | Release checklist passes on physical target device and known limitations are published | Not started |

## Verified ARMv7 native build and APK

The native library cross-build passed in workflow run
[47062240911](https://github.com/ReMahmoud98/Rustoria/actions/runs/47062240911).
The previous Android smoke APK build passed in workflow run
[47063637273](https://github.com/ReMahmoud98/Rustoria/actions/runs/47063637273).
Both desktop checks and the Android ARMv7 job succeeded in that run.

The previous APK job verified the JNI symbols, packaged
lib/armeabi-v7a/librustoria_engine.so, checked the packaged binary again as
ELF32 / ARM, validated the application ID and debug APK signature, and uploaded
artifact rustoria-armv7-smoke-apk. This is static build/package verification,
not a real-phone runtime test. The latest branded-screen changes still need a
fresh CI build and physical-device validation.

## Detailed next actions

1. Build the updated branded ARMv7 debug APK and inspect its contents and signature.
2. Install it on a physical ARMv7 phone and confirm the icon, landing screen, and JNI status.
3. Test pause/resume, shutdown, touch, and Android lifecycle behavior on the device.
4. Implement the SAF document read/write adapter and bridge it to Android
   WorldStorage using the already-tested logical file contract. The picker and
   persistent folder bootstrap are implemented, but world bytes are not saved yet.
5. Add a world manifest/journal and fault-injection recovery tests before claiming
   whole-world crash safety.
6. Begin renderer backend selection only after the Android lifecycle gate passes.

## Change-control rules

- One focused implementation milestone per change set.
- Read the current main state before editing; never work from stale file contents.
- Run CI after every code change and fix failures before proceeding.
- Update this plan and docs/ROADMAP.md in the same milestone.
- Do not mark Android, ARMv7, performance, renderer, or gameplay tasks complete
  based on desktop CI alone.
- Record benchmark hardware, ABI, Android version, settings, and raw measurements.
- If a task is blocked, write the blocker and its dependency here instead of
  silently skipping it.
