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
- No Minecraft proprietary code/assets, Java runtime, Forge runtime, or Java JAR mod execution. Mod ideas may be independently reimplemented as original Rustoria features; do not copy source code, assets, branding, or protected content.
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
| Android shared-storage integration | Partially implemented | SAF/JNI adapter and isolated round-trip pass CI and the user's physical-phone test; gameplay lifecycle wiring remains |
| Whole-world crash recovery | Not started | Multi-file journal/manifest and recovery tests |
| ARMv7 Android APK packaging | CI verified | Branded ARMv7 APK and Rust checks passed in run 47073267494; physical phone verification remains |
| Renderer and playable game | Early foundations | Android GLES2 preview uses a VBO; engine TerrainRuntime now connects chunk streaming, terrain generation, neighbor-aware greedy meshing, and bounded mesh rebuilds; GPU batching/culling and playable world lifecycle remain |

## Modding direction and boundaries

Rustoria will not run Forge 1.10.2 or load Java `.jar` mods. CurseForge and Modrinth may be used as discovery/reference catalogs to identify gameplay concepts and feature expectations. Rustoria implementations must be independently designed and written, with original code, assets, names, balance, and data. Review each referenced project's license and terms before reusing any code, assets, or files; default to not redistributing them. The initial implementation should prioritize data-driven blocks, items, recipes, crops, machines, and entities. Behavioral extensions can use a versioned Rustoria-owned API after a sandbox/runtime decision and ARMv7 performance tests.

The in-game Mod Library should show Rustoria-native content packs, not imply that Forge JARs are installable. Each world/profile records its enabled pack IDs and versions. On normal app launch, resume the last selected world and load its saved pack set; first launch or missing-world recovery must show a setup/world selection flow instead of failing silently.

## Updated product priority

The primary release goal is a playable mobile game, not a mod platform. Work must prioritize: (1) a real rendered world that can be created, entered, saved, and reopened; (2) usable touch controls and in-game HUD; (3) real graphics, performance, control, and interface settings; (4) measured ARMv7 stability and performance; only then (5) Rustoria-native content packs inspired by gameplay concepts from the Minecraft 1.10.2-era mod ecosystem.

Settings must be functional and persisted, not decorative. The engine now has validated controls for render distance, generation work per tick, mesh rebuilds per tick, and particle enable/capacity/spawn budget/gravity. These are engine APIs, not yet a settings screen or persisted user preferences. Planned groups:

- Graphics: render distance, graphics preset, view bobbing, particles, smooth lighting/shadow options only where supported, and frame-rate cap / VSync where supported.
- Performance: chunk generation budget, worker count within safe device limits, memory/cache budget, background loading, and low-memory behavior. The current generation and mesh budgets are synchronous per-tick limits; they are not a multithreaded worker pool yet. Avoid exposing unsafe values outside validated ranges.
- Controls: touch sensitivity, invert/look behavior, button positions and sizes, opacity, left/right-handed layout, and configurable control visibility.
- Interface: HUD scale, crosshair, hotbar layout, UI scale, language, and accessibility/contrast options.
- Profiles: save settings per device and optionally per world; provide a safe Reset to defaults.

Each option must be wired to the relevant renderer, world streamer, input system, or UI component and have a documented effect. Unsupported options must remain hidden/disabled until implemented. Performance claims require before/after measurements on the target ARMv7 phone.

## Ordered phases and acceptance gates

| Order | Phase | Tasks | Exit criteria | Status |
| ---: | --- | --- | --- | --- |
| 0 | Build foundation | Pin toolchain; document Rust MSRV; dependency/license audit; contribution rules; versioning policy | Reproducible CI, license inventory, documented build commands | In progress |
| 1 | ARMv7 feasibility | Build armv7-linux-androideabi library; verify ELF ABI; package in APK; install, launch, and call JNI on device | Installable 32-bit APK loads the native library and smoke call succeeds on a real ARMv7 device | In progress |
| 2 | Android storage | SAF picker, persist URI grant, create Rustoria/Worlds/Mods/Backups, Java document adapter, JNI-backed Rust `WorldStorage`, connect to world lifecycle | Real device creates, saves, closes, and reloads a world in shared internal storage; no Android/data fallback | In progress (CI passed in runs 47076778747 and 47076817898; user confirmed on-device SAF/JNI round-trip; gameplay lifecycle wiring remains) |
| 3 | Persistence safety | World manifest/journal; recover interrupted saves; player state format; autosave scheduler; format migrations | Fault-injection tests recover the last complete world after interrupted writes; player state round-trips | In progress |
| 4 | Renderer proof | GLES2 clear, shaders, depth-tested colored cube, touch rotation, pause/resume preview implemented; target-device test and Rust backend integration remain | Stable first frame on target phone; pause/resume and context recreation tested | In progress |
| 5 | Voxel rendering | Indexed and greedy CPU meshers, cross-chunk face suppression, engine mesh invalidation/rebuild queue, and bounded per-tick CPU rebuilds implemented; GPU upload budget, batching, frustum culling, actual gameplay edit wiring, and device benchmarks remain | Correct visible terrain, bounded frame work, measured draw calls and frame time | In progress |
| 6 | Streaming and memory | Streaming lifecycle/cancellation and center reprioritization exist; TerrainRuntime now applies validated generation and mesh budgets; particle simulation has bounded capacity and per-tick spawn work. Worker threads, memory-wide accounting, eviction, save-before-evict, and telemetry remain | Regression tests cover budgets and deterministic terrain; stress and ARMv7 profiling remain | In progress |
| 7 | Terrain | ARMv7 generation benchmarks; caves; biomes; structures; deterministic reload tests | Terrain features deterministic and within measured CPU/memory budgets | In progress |
| 8 | Player and gameplay | Player state; camera; movement; collision; gravity; targeting; block interaction; hotbar | A player can enter, move through, edit, save, and reload a world | Not started |
| 9 | Modding | Data-driven content first; manifest; namespaced IDs; dependency/load-order validation; sandbox limits; compatibility version | Sample content mod loads safely with clear conflict/error reporting | Not started |
| 10 | UI, audio, accessibility | Branded prototype status screen exists; next: navigable main menu, world list/create, settings, touch controls, audio, Arabic/English, RTL | Complete navigable interface tested on target display and touch input | In progress (placeholder only) |
| 11 | Quality and release | ARMv7 profiling; long-session/thermal tests; crash diagnostics; APK size/startup; compatibility matrix; release signing | Release checklist passes on physical target device and known limitations are published | Not started |

## Verified ARMv7 native build and APK

The latest streaming queue reprioritization change passed Rust formatting, workspace checks, Clippy, tests, ARMv7 native build, JNI/ELF checks, APK packaging, and artifact upload in [workflow run 47086325016](https://github.com/ReMahmoud98/Rustoria/actions/runs/47086325016). This remains CI smoke verification, not proof of playable runtime behavior on the phone.\n\nThe native library cross-build passed in workflow run
[47062240911](https://github.com/ReMahmoud98/Rustoria/actions/runs/47062240911).
The latest SAF/JNI-enabled Android smoke APK and Rust checks passed in workflow runs
[47076778747](https://github.com/ReMahmoud98/Rustoria/actions/runs/47076778747) and
[47076817898](https://github.com/ReMahmoud98/Rustoria/actions/runs/47076817898).
Both Rust checks and the Android ARMv7 packaging job succeeded in both runs. The newer workflow run 47086325016 also passed both jobs.

The latest APK job (run 47076817898) verified the JNI symbols, packaged
lib/armeabi-v7a/librustoria_engine.so, checked the packaged binary again as
ELF32 / ARM, validated the application ID and debug APK signature, and uploaded
artifact rustoria-armv7-smoke-apk. This is static build/package verification,
not a real-phone runtime test. Physical-device installation, JNI execution, and lifecycle validation are still outstanding.

## Detailed next actions

1. Install the CI-verified branded ARMv7 debug APK on the target phone and verify launch, JNI status, pause/resume, shutdown, touch, and back navigation.
2. Run the home-screen `Test Rust ↔ Android storage` action on the target phone; verify metadata/chunk round-trip in `Internal storage/Rustoria/Worlds/jni_storage_check/`.
3. Test the selected DocumentsProvider's rename/rollback behavior, missing files, negative chunk coordinates, revoked permissions, and failed writes.
4. Wire the verified adapter into the real world create/save/load lifecycle; add fault-injection tests for interrupted writes and permission errors.
5. Add a world manifest/journal and fault-injection recovery tests before claiming
   whole-world crash safety.
6. Begin renderer backend selection only after the Android lifecycle gate passes.
7. Connect engine-side performance settings to a real settings UI and persistent preferences. Add GPU upload budgeting, render batching, culling, and actual frame-time telemetry before exposing graphics options.
8. Implement the functional settings system: graphics, performance, touch controls, HUD/interface, persistence, validation, and reset; expose only implemented options.
9. Profile and stabilize the complete ARMv7 gameplay loop, including memory limits, chunk loading, frame pacing, lifecycle recovery, and long-session behavior.
10. After the playable game and settings are stable, define the Rustoria content-pack manifest and data-driven block/item/recipe API.
11. Add a small original sample pack, then add world-specific mod profiles and automatic loading of the last world's enabled pack set.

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
