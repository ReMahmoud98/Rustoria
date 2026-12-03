# Rustoria master task board

This is the project-wide execution backlog. A checkbox is marked complete only after code exists and the relevant checks have passed. Android/ARMv7 tasks require a real target build or device test before completion.

## A. Build foundation and project hygiene

- [x] Create the Rust workspace.
- [x] Separate engine, world, and renderer crates.
- [x] Add initial CI workflow.
- [ ] Confirm CI is green for the latest world-metadata changes on main (metadata code commit `37d2e17`; CI pending).
- [x] Add cargo fmt check.
- [x] Add Clippy check for all targets.
- [ ] Add dependency and license audit policy.
- [ ] Document minimum supported Rust version and toolchain pinning.
- [ ] Add contribution and coding conventions.
- [ ] Add release and versioning policy.

## B. Android and ARMv7 feasibility

- [ ] Record target CPU, GPU, Android API, RAM, and ABI baseline.
- [ ] Verify Rust target armv7-linux-androideabi with NDK.
- [ ] Build a minimal ARMv7 Rust shared library.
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

- [ ] Define deterministic world seed format (versioned in-memory metadata record implemented; awaiting CI).
- [x] Implement seeded integer value-noise primitives.
- [ ] Generate a flat test world.
- [x] Generate basic rolling hills and valleys.
- [ ] Generate surface layers and underground strata (grass/dirt/stone baseline implemented; awaiting CI for metadata branch).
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

- [ ] Define world folder layout.
- [ ] Define versioned world metadata (19-byte encode/decode contract implemented; awaiting CI; disk persistence remains planned).
- [ ] Save seed, settings, and player state.
- [ ] Save chunk data incrementally.
- [ ] Add crash-safe write strategy.
- [ ] Benchmark chunk compression.
- [ ] Add world load and recovery.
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

The first dependency-free integer value-noise generator creates deterministic rolling surface terrain from a caller-supplied seed. It currently produces grass, dirt, stone, and air only. Its initial implementation passed CI run `47056860862`; cancellation-token polling passed in run `47057198641` (41 world tests). The cancellable entry point checks before work, between Z rows, and before return; it does not replace a real worker pool. A versioned 19-byte metadata encode/decode contract now captures the seed and terrain settings, but it does not write files and is awaiting CI. Caves and biomes are absent, and ARMv7 performance has not been measured. See `docs/TERRAIN_GENERATION.md` and `docs/WORLD_METADATA.md`.

## Current world-storage boundary

`World` owns only explicitly inserted chunks in an in-memory map. World-coordinate reads and edits route to the correct loaded chunk, including negative coordinates and chunk boundaries. Edits report missing chunks and invalid vertical coordinates instead of generating chunks implicitly. Per-chunk revisions and saved-snapshot acknowledgements support dirty tracking. Boundary edits return visibility-aware neighbor mesh invalidation hints, but no mesh builder or renderer queue consumes them yet. There is no disk serialization, asynchronous save, or eviction integration.

## Current streaming-manager boundary

The first manager tracks request/generation/residency/dirty/eviction metadata, deduplicates requests, and limits queued plus in-flight work using configured budgets. Obsolete in-flight jobs receive a cooperative cancellation signal and remain counted until the caller acknowledges completion. The terrain generator polls the cancellation token, but there is no worker thread pool or automatic dispatch/commit loop yet. Chunk block edits now carry content revisions and saved-snapshot acknowledgements, but no chunk bytes are written to disk yet. Renderer/physics resource coordination remains future work.\n\n## Execution rules

1. Work in dependency order: ABI proof, renderer smoke test, streaming lifecycle, terrain, gameplay, persistence, then modding.
2. Keep ARMv7 as the minimum performance target; do not optimize only for desktop CI.
3. Every performance feature needs measurements before being called an optimization.
4. Every mod-facing feature must respect memory, CPU, and content-size budgets.
5. Never mark an item complete merely because it is documented.
6. Keep Rustoria independent from Starling and NovaCraft; reuse third-party code only after license review.
