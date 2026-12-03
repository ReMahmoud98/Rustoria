# Rustoria master task board

The ordered phase sequence, exit criteria, and current milestone snapshot are maintained in [`docs/EXECUTION_PLAN.md`](EXECUTION_PLAN.md). Update both documents when a milestone changes.

This is the project-wide execution backlog. A checkbox is marked complete only after code exists and the relevant checks have passed. Android/ARMv7 tasks require a real target build or device test before completion.

## A. Build foundation and project hygiene

- [x] Create the Rust workspace.
- [x] Separate engine, world, and renderer crates.
- [x] Add initial CI workflow.
- [x] Confirm CI is green for world-metadata code commit `39dcfef` (run 47058153358: fmt, check, Clippy, and tests passed; 48 world tests).
- [x] Confirm CI is green for chunk-codec implementation `2ec931d` (run 47059319612: fmt, check, Clippy, and tests passed; 55 world tests).
- [x] Add cargo fmt check.
- [x] Add Clippy check for all targets.
- [ ] Add dependency and license audit policy.
- [ ] Document minimum supported Rust version and toolchain pinning.
- [ ] Add contribution and coding conventions.
- [ ] Add release and versioning policy.

## B. Android and ARMv7 feasibility

- [ ] Record target CPU, GPU, Android API, RAM, and ABI baseline.
- [x] Verify Rust target armv7-linux-androideabi with NDK (CI run 47062240911).
- [x] Build a minimal ARMv7 Rust shared library (ELF32 ARM EABI5; CI run 47062240911).
- [ ] Verify 32-bit library packaging in an Android APK.
- [ ] Add Android application shell and activity lifecycle.
- [ ] Add native library loading and error reporting.
- [ ] Verify cold start and clean shutdown.
- [ ] Verify pause/resume and graphics context recreation.
- [ ] Verify touch input and back button.
- [ ] Record APK size and startup time.
- [ ] Add a phone-side build guide for Termux where feasible.

## C. Renderer research and first frame

- [ ] Compare OpenGL ES 2.0 and 3.x support on target hardware.
- [ ] Benchmark Rust graphics crates for ARMv7 Android support.
- [ ] Check shader compiler and driver compatibility.
- [ ] Select backend only after a real ARMv7 smoke test.
- [ ] Create renderer initialization and teardown interfaces.
- [ ] Clear screen with a known color.
- [ ] Draw one colored triangle.
- [ ] Draw one textured cube.
- [ ] Add camera matrices and projection.
- [ ] Add touch-controlled camera look.
- [ ] Add frame-time instrumentation.
- [ ] Handle pause, resume, and graphics context loss.

## D. World coordinates and chunk data

- [x] Define chunk coordinates and negative-coordinate conversion.
- [x] Define fixed chunk dimensions and block storage.
- [x] Add safe block indexing.
- [x] Add unit tests for chunk indexing.
- [ ] Add configurable world height strategy.
- [ ] Add compact block palette storage.
- [x] Track dirty chunk revisions and saved-state acknowledgement.
- [x] Add world-coordinate block read/edit methods with chunk-boundary checks.
- [ ] Track individual dirty block positions.
- [x] Add tested per-chunk allocated block-payload byte reporting.
- [x] Track chunk revisions for save invalidation.
- [x] Add versioned binary chunk encode/decode with strict validation (disk I/O remains planned).
- [ ] Connect revision changes to a real mesh invalidation queue (world edit API returns loaded-neighbor invalidation hints; no mesh queue exists yet).
- [x] Add loaded horizontal neighbor lookup for block-edit invalidation.
- [x] Add safe world-level block edit API.
- [ ] Add block metadata/state representation.
- [ ] Add biome and dimension identifiers.

## E. View distance and world streaming

- [x] Add adjustable view-distance field to streaming configuration.
- [x] Make view distance change the planner selected visible area.
- [x] Clamp the initial setting to a supported range.
- [x] Prioritize visible chunks over the prefetch ring.
- [x] Add a maximum chunk-request budget.
- [ ] Add Android settings slider for view distance.
- [ ] Persist view distance between sessions.
- [ ] Apply changes live without restarting the world.
- [ ] Show estimated performance impact in settings.
- [ ] Add low, balanced, and high device profiles.
- [x] Add streaming manager with chunk lifecycle states.
- [x] Add request deduplication and cooperative cancellation signaling (worker polling remains planned).
- [x] Add bounded generation queue.
- [x] Add cancellation signaling for obsolete in-flight jobs and polling in the terrain generator (real worker-pool integration remains planned).
- [ ] Add per-frame generation time budget.
- [ ] Add priority updates as player moves.
- [ ] Add camera-frustum visibility selection.
- [ ] Add optional occlusion culling after profiling.
- [ ] Add resident chunk tracking and memory accounting.
- [ ] Add total CPU chunk-payload byte budget and telemetry.
- [ ] Add LRU and distance-based eviction.
- [ ] Save modified chunks before eviction.
- [ ] Avoid unloading chunks used by renderer or physics.
- [ ] Add stress tests for rapid movement and view-distance changes.

## F. Terrain generation

- [x] Define deterministic world seed format in versioned metadata.
- [x] Implement seeded integer value-noise primitives.
- [ ] Generate a flat test world.
- [x] Generate basic rolling hills and valleys.
- [x] Generate baseline surface layers and underground strata (grass/dirt/stone).
- [ ] Add caves after baseline terrain performance is measured.
- [ ] Add biome distribution.
- [ ] Make generation deterministic across reloads.
- [x] Add cancellation-token polling to terrain generation (checked before work, between Z rows, and before return; worker-pool scheduling remains planned).
- [ ] Benchmark generation time per chunk on ARMv7.

## G. Meshing and rendering performance

- [ ] Implement visible-face meshing.
- [ ] Skip faces adjacent to opaque blocks.
- [ ] Add mesh invalidation on block edits.
- [ ] Add chunk mesh build queue.
- [ ] Limit mesh work per frame.
- [ ] Upload meshes incrementally.
- [ ] Batch compatible materials.
- [ ] Add frustum culling.
- [ ] Add distance-based detail policy if needed.
- [ ] Evaluate greedy meshing against simple meshing.
- [ ] Measure draw calls, triangles, upload time, and GPU frame time.
- [ ] Keep transparency out of the hot path until opaque rendering is stable.

## H. Player and basic gameplay

- [ ] Add player state and camera controller.
- [ ] Add movement and jump.
- [ ] Add collision against voxel terrain.
- [ ] Add gravity and fixed-step physics.
- [ ] Add ray-based block targeting.
- [ ] Add block breaking and placement.
- [ ] Add hotbar and inventory data model.
- [ ] Add basic touch controls.
- [ ] Add pause menu and world settings.

## I. Persistence and world lifecycle

- [x] Define user-visible shared internal-storage folder policy (Android SAF integration remains planned).
- [x] Define versioned world metadata (19-byte encode/decode contract).
- [x] Add backend-neutral `WorldStorage` interface and save/load orchestration.
- [x] Add desktop/test filesystem adapter with atomic per-file replacement (Android excluded).
- [x] Add tests for world round-trip, dirty-only saves, failed writes, coordinate validation, and filesystem replacement.
- [x] Save world seed and terrain settings through the persistence API.
- [x] Save chunk data individually and save dirty chunks by revision.
- [x] Add desktop/test filesystem adapter with temporary-file replacement and sync.
- [x] Load metadata and listed chunks with strict validation.
- [ ] Implement Android SAF adapter for the user-selected shared internal-storage folder.
- [ ] Add shared-folder picker and persist URI permissions.
- [ ] Add whole-world journal/manifest transaction and crash recovery across multiple chunk writes.
- [ ] Save player state.
- [ ] Benchmark chunk compression.
- [ ] Add autosave scheduling.
- [ ] Ensure dirty chunks are saved before eviction.
- [ ] Add world format migration strategy.

## J. Modding foundation

- [ ] Define mod goals and threat model.
- [ ] Prefer data-driven block and item definitions first.
- [ ] Define versioned manifest format.
- [ ] Define namespaced identifiers.
- [ ] Add dependency and load-order validation.
- [ ] Add content-pack loading limits.
- [ ] Define safe script/runtime boundary.
- [ ] Benchmark WebAssembly option before choosing it.
- [ ] Do not load arbitrary native code by default.
- [ ] Add mod API compatibility versioning.
- [ ] Add mod error isolation and diagnostics.
- [ ] Add a sample block/content mod.
- [ ] Add mod conflict reporting.

## K. Audio, UI, accessibility, and localization

- [ ] Choose audio backend after Android compatibility tests.
- [ ] Add master, music, and effects volume controls.
- [ ] Add scalable HUD layout.
- [ ] Add configurable touch controls.
- [ ] Add Arabic and English localization foundation.
- [ ] Add right-to-left layout testing.
- [ ] Add UI scale and text-size settings.
- [ ] Add color and contrast options.
- [ ] Add settings descriptions for performance impact.

## L. Quality, profiling, and release

- [ ] Add unit tests for world and streaming invariants.
- [ ] Add integration tests for save and load.
- [ ] Add deterministic generation tests.
- [ ] Add property tests for chunk coordinate math.
- [ ] Add memory budget telemetry.
- [ ] Add CPU and frame-time telemetry.
- [ ] Add thermal and long-session testing.
- [ ] Profile low view distance on ARMv7.
- [ ] Profile high view distance on ARMv7.
- [ ] Test modded content under memory pressure.
- [ ] Add crash logs and diagnostic export.
- [ ] Define alpha acceptance criteria.
- [ ] Produce signed test APK after Android pipeline is verified.
- [ ] Publish known limitations and compatibility matrix.

## Current terrain-generation boundary

The first dependency-free integer value-noise generator creates deterministic rolling surface terrain from a caller-supplied seed. It currently produces grass, dirt, stone, and air only. Its initial implementation passed CI run `47056860862`; cancellation-token polling passed in run `47057198641` (41 world tests). The cancellable entry point checks before work, between Z rows, and before return; it does not replace a real worker pool. The versioned 19-byte metadata encode/decode contract captures the seed and terrain settings and passed CI run `47058153358` (48 world tests); it does not write files. A versioned chunk-record codec is now implemented with validation tests; it also remains in-memory only until a storage adapter is added. Caves and biomes are absent, and ARMv7 performance has not been measured. See `docs/TERRAIN_GENERATION.md` and `docs/WORLD_METADATA.md`.

## Current world-storage boundary

`World` owns only explicitly inserted chunks in an in-memory map. World-coordinate reads and edits route to the correct loaded chunk, including negative coordinates and chunk boundaries. Edits report missing chunks and invalid vertical coordinates instead of generating chunks implicitly. Per-chunk revisions and saved-snapshot acknowledgements support dirty tracking. Boundary edits return visibility-aware neighbor mesh invalidation hints, but no mesh builder or renderer queue consumes them yet. Chunk records have a versioned 18-byte-header binary codec (32,786 bytes per uncompressed chunk). A backend-neutral persistence API now saves metadata, individual chunks, and dirty chunks and reconstructs worlds from storage. A desktop/test filesystem adapter uses temporary-file replacement and sync; Android SAF integration and whole-world multi-file crash recovery remain pending.

## Current streaming-manager boundary

The first manager tracks request/generation/residency/dirty/eviction metadata, deduplicates requests, and limits queued plus in-flight work using configured budgets. Obsolete in-flight jobs receive a cooperative cancellation signal and remain counted until the caller acknowledges completion. The terrain generator polls the cancellation token, but there is no worker thread pool or automatic dispatch/commit loop yet. Chunk block edits now carry content revisions and saved-snapshot acknowledgements, but no chunk bytes are written to disk yet. Renderer/physics resource coordination remains future work.

## Execution rules

1. Work in dependency order: ABI proof, renderer smoke test, streaming lifecycle, terrain, gameplay, persistence, then modding.
2. Keep ARMv7 as the minimum performance target; do not optimize only for desktop CI.
3. Every performance feature needs measurements before being called an optimization.
4. Every mod-facing feature must respect memory, CPU, and content-size budgets.
5. Never mark an item complete merely because it is documented.
6. Keep Rustoria independent from Starling and NovaCraft; reuse third-party code only after license review.

## Android storage requirement

World saves and user-managed files are intended for the visible shared internal-storage folder `Internal storage/Rustoria/`, never `Android/data` or app-private `/data/user/0`. Android 10+ integration must use SAF directory access and persist the user's URI grant where required. This is documented in `docs/ANDROID_STORAGE.md`; no SAF or device file I/O exists yet.

## Persistence implementation status

The persistence orchestration is covered by in-memory adapter tests. The non-Android filesystem adapter is covered by filesystem round-trip tests and is excluded from Android builds. Neither is evidence of a working Android save location yet: the Android SAF adapter must use the user's selected folder under shared internal storage, and must never fall back to `Android/data` or app-private storage. See `docs/PERSISTENCE.md` and `docs/ANDROID_STORAGE.md`.

## Android ARMv7 cross-build status

The engine `cdylib` cross-compiles successfully for `armv7-linux-androideabi`. GitHub Actions run `47062240911` verified the ELF32 ARM EABI5 shared library, API 24, and exported smoke symbol, and uploaded a workflow artifact. This does not yet include an Android application shell, APK packaging, JNI loading, or a physical-device test. See `docs/ANDROID_ARMV7.md`.

## Execution-plan control

The ordered phases, task dependencies, acceptance gates, and change-control rules are tracked in `docs/EXECUTION_PLAN.md`. Persistence orchestration commit `3a7fcb2` passed CI run `47060651632` with 63 world tests. ARMv7 native cross-build commit `7e4c885` passed CI run `47062240911`, including ELF ABI and symbol checks.
