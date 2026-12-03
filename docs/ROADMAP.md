# Rustoria master task board

The ordered phase sequence, exit criteria, and current milestone snapshot are maintained in [docs/EXECUTION_PLAN.md](EXECUTION_PLAN.md). Update both documents when a milestone changes.

A checkbox is marked complete only after code exists and the relevant checks pass. Android and ARMv7 runtime tasks require a physical target-device test before completion.

## Current milestone: connect chunk streaming and mesh invalidation to the first playable-world path

- [x] Add Rust Android target armv7-linux-androideabi to CI.
- [x] Build the Rust engine as an ARMv7 Android shared library.
- [x] Verify ELF32 / ARM / EABI5 and exported native smoke symbol.
- [x] Add a minimal Android application shell and JNI smoke entry point.
- [x] Package librustoria_engine.so under lib/armeabi-v7a/ in a debug APK.
- [x] Verify the packaged ELF architecture and JNI export.
- [x] Verify APK application ID and debug signature.
- [x] Upload the ARMv7 debug APK as a GitHub Actions artifact.
- [x] Replace the JNI-only text screen with a branded Rustoria prototype status screen.
- [x] Add a vector launcher icon and user-facing app label.
- [x] Rebuild and verify the updated APK in CI (workflow run 47073267494; static package checks passed).
- [ ] Install and launch the updated APK on a physical ARMv7 phone.
- [ ] Confirm the JNI smoke marker appears at runtime.
- [ ] Test pause/resume, shutdown, touch, and back navigation on the phone.

Verification evidence:
- Latest branded ARMv7 APK and Rust checks: [CI run 47073267494](https://github.com/ReMahmoud98/Rustoria/actions/runs/47073267494) — both jobs passed.
- Earlier native cross-build: [CI run 47062240911](https://github.com/ReMahmoud98/Rustoria/actions/runs/47062240911).
- The APK remains a diagnostic shell, not a playable game. The GLES2 cube is an isolated graphics probe; the Rust CPU mesher is not yet connected to GPU drawing, world creation, or gameplay.

## A. Build foundation and project hygiene

- [x] Create the Rust workspace.
- [x] Separate engine, world, and renderer crates.
- [x] Add CI formatting, workspace check, Clippy, and test jobs.
- [ ] Pin the Rust toolchain and document the MSRV policy.
- [ ] Add dependency and license audit policy.
- [ ] Add contribution and coding conventions.
- [ ] Add release and versioning policy.

## B. Android and ARMv7 feasibility

- [ ] Record target CPU, GPU, Android API, RAM, and ABI baseline.
- [x] Cross-compile the Rust engine for armv7-linux-androideabi.
- [x] Produce an ELF32 ARM EABI5 shared library.
- [x] Package the shared library in an armeabi-v7a debug APK.
- [x] Add native loading and JNI smoke-call code to the diagnostic activity.
- [x] Add branded launcher icon, app name, and prototype landing screen.
- [ ] Verify updated APK installation and native loading on a physical ARMv7 phone.
- [ ] Verify SAF folder selection, persisted permission, and directory creation on a physical phone.
- [ ] Verify cold start, shutdown, pause/resume, touch, and back navigation.
- [ ] Record APK size and startup time.
- [ ] Add a phone-side build guide for Termux where feasible.

## C. Renderer research and first frame

**Top product priority:** get a real world rendered and enterable before expanding the mod platform.

- [ ] Compare OpenGL ES 2.0 and 3.x support on target hardware (GLES2 probe added; device result pending).
- [ ] Benchmark Rust graphics crates for ARMv7 Android support.
- [ ] Check shader compiler and driver compatibility.
- [ ] Select backend only after a real ARMv7 smoke test.
- [ ] Create renderer initialization and teardown interfaces.
- [x] Clear screen with a known color in the Android GLES2 preview.
- [x] Draw one colored triangle in the Android GLES2 preview.
- [x] Draw a colored 3D cube in the Android GLES2 device preview (not yet connected to Rust chunk meshes).
- [ ] Draw a textured cube from the Rust renderer backend.
- [ ] Add camera matrices, projection, and touch-controlled camera look.
- [ ] Add frame-time instrumentation.
- [ ] Handle pause, resume, and graphics context loss.

## D. World coordinates and chunk data

- [x] Define chunk coordinates and negative-coordinate conversion.
- [x] Define fixed chunk dimensions and block storage.
- [x] Add safe block indexing and tests.
- [x] Track dirty chunk revisions and saved-state acknowledgement.
- [x] Add world-coordinate block read/edit methods with chunk-boundary checks.
- [x] Add versioned binary chunk encode/decode with strict validation.
- [x] Add loaded horizontal neighbor lookup for block-edit invalidation.
- [x] Add safe world-level block edit API.
- [ ] Add configurable world height strategy.
- [ ] Add compact block palette storage.
- [ ] Track individual dirty block positions.
- [ ] Connect revision changes to a real mesh invalidation queue.
- [ ] Add block metadata/state representation.
- [ ] Add biome and dimension identifiers.

## E. View distance and world streaming

- [x] Add adjustable view-distance field to streaming configuration.
- [x] Make view distance change the planner selected visible area.
- [x] Clamp the initial setting and prioritize visible chunks.
- [x] Add maximum request budget and bounded generation queue.
- [x] Add streaming manager with chunk lifecycle states.
- [x] Add request deduplication and cooperative cancellation signaling.
- [ ] Add Android settings slider and persist view distance.
- [ ] Apply changes live without restarting the world.
- [x] Reprioritize queued chunk-generation work around the newest player center after movement (running jobs remain undisturbed; covered by a regression test).\n- [ ] Add per-frame generation time budget and measured worker limits.
- [ ] Add camera-frustum visibility selection.
- [ ] Add resident chunk tracking and memory accounting.
- [ ] Add total CPU chunk-payload byte budget and telemetry.
- [ ] Add LRU/distance eviction and save-before-evict.
- [ ] Add stress tests for rapid movement and view-distance changes.

## F. Terrain generation

- [x] Define deterministic world seed format in versioned metadata.
- [x] Implement seeded integer value-noise primitives.
- [x] Generate basic rolling hills, valleys, and baseline surface layers.
- [x] Add cancellation-token polling to terrain generation.
- [ ] Add flat test world and deterministic reload integration tests.
- [ ] Add caves, biome distribution, and structures.
- [ ] Benchmark generation time per chunk on ARMv7.

## G. Meshing and rendering performance

- [x] Implement CPU visible-face meshing for individual chunks.
- [x] Skip faces adjacent to non-air blocks within the same chunk.
- [x] Replace duplicated six-vertex faces with indexed quads (4 vertices + 6 indices per face).
- [x] Pack chunk-local vertex positions and RGB colors into six bytes per vertex.
- [x] Add greedy meshing to merge adjacent coplanar faces of the same block type.
- [x] Add greedy-mesh outward-winding regression test covering all six face directions.
- [x] Add greedy mesher support for loaded west/east/north/south neighbor chunks and suppress shared boundary faces.
- [x] Connect world topology changes to the bounded mesh queue and CPU rebuild loop through engine TerrainRuntime.
- [ ] Benchmark simple versus greedy meshing on representative terrain chunks.
- [ ] Connect live gameplay block-edit events to the engine mesh queue (queue API exists; player/world edit loop is not playable yet).
- [x] Provide neighbor-aware greedy meshing that suppresses shared faces across loaded horizontal chunk boundaries.
- [x] Provide a bounded per-frame mesh-build queue budget.
- [ ] Upload meshes incrementally within a GPU transfer budget.
- [ ] Batch compatible materials.
- [ ] Add frustum culling.
- [ ] Evaluate greedy meshing against simple meshing.
- [ ] Measure draw calls, triangles, upload time, and GPU frame time.
- [x] Add validated engine performance settings that affect render distance, generation budget, mesh-build budget, and particle limits.
- [ ] Add low/medium/high presets with measured device-specific limits for visible chunks, worker count, memory, and per-frame GPU uploads.
- [x] Add bounded CPU particle simulation with enable/disable, capacity, per-tick spawn budget, gravity, lifetime cleanup, and clamped delta time.
- [ ] Add memory/CPU/frame-time telemetry and thermal-aware workload reduction.

## H. Player and basic gameplay

- [ ] Add player state and camera controller.
- [ ] Add movement, jump, collision, gravity, and fixed-step physics.
- [ ] Add ray-based block targeting.
- [ ] Add block breaking and placement.
- [ ] Add hotbar and inventory data model.
- [ ] Add basic touch controls, pause menu, and world settings.

## I. Persistence and world lifecycle

- [x] Define user-visible shared internal-storage folder policy.
- [x] Define versioned world metadata.
- [x] Add backend-neutral WorldStorage interface and save/load orchestration.
- [x] Add desktop/test filesystem adapter with atomic per-file replacement.
- [x] Add tests for world round-trip, dirty-only saves, failed writes, and validation.
- [x] Save world seed and terrain settings through the persistence API.
- [x] Save chunk data individually and save dirty chunks by revision.
- [x] Add SAF shared-storage root picker, persist read/write URI permission, and prepare Rustoria/Worlds, Mods, and Backups folders.
- [x] Implement initial SAF document read/write adapter for metadata/chunk files.
- [x] Validate JNI-backed Rust `WorldStorage` adapter, JNI exports, and native save/load diagnostic build in CI (runs 47076778747 and 47076817898 passed).
- [x] Run the isolated SAF/JNI diagnostic on a physical ARMv7 device; user screenshot confirms Rust ↔ Android SAF round-trip passed.
- [x] Add an on-device OpenGL ES 2.0 first-frame triangle preview with pause/resume handling.
- [ ] Run the GLES2 preview on the physical ARMv7 phone and verify shader compile/link and visible frame.\n- [ ] Invoke the bridge from the real world lifecycle and verify end-to-end read/write on device.
- [ ] Add whole-world journal/manifest transaction and crash recovery.
- [ ] Save player state and add autosave scheduling.
- [ ] Ensure dirty chunks are saved before eviction.
- [ ] Add world format migration strategy.
- [ ] Benchmark chunk compression.

Storage constraint: world files must be saved in the user's selected shared internal-storage folder under Rustoria/. Never silently use Android/data or app-private /data/user/0. SAF and persisted URI permissions are required. The Java SAF adapter is callable from Rust through a JNI `WorldStorage` implementation. The home screen now exposes an isolated `Worlds/jni_storage_check` diagnostic action that exercises Rust save/load through SAF. Rust tests, Clippy, ARMv7 cross-build, JNI export verification, APK packaging, and APK checks passed in runs 47076778747 and 47076817898. The isolated storage diagnostic passed on the user's physical ARMv7 phone. The separate GLES2 preview now draws a touch-rotatable colored cube; it still needs a physical-device run and is not yet connected to the Rust engine or voxel chunks. The Rust renderer crate now has both indexed visible-face meshing and a greedy mesher that merges adjacent coplanar faces of the same block type. The greedy implementation has tests for flat-surface merging, block-type boundaries, and index bounds. Packed vertices remain six bytes each. GPU upload, connecting world block-edit impacts to the rebuild queue, representative benchmarks, and physical-device profiling remain pending. A bounded deduplicated mesh queue now limits how many chunk positions can be scheduled per frame. It is not connected to gameplay world creation/autosave, so end-to-end player world saving/loading is not implemented.

## J. Modding foundation (after playable core, controls, settings, and stability)

Direction: independently rebuild gameplay concepts inspired by selected Minecraft 1.10.2-era mods; do not run Forge or Java JARs, and do not copy third-party code, assets, names, or protected content. CurseForge/Modrinth can be reference catalogs, not sources for unlicensed redistribution.

- [ ] Define mod goals and threat model.
- [ ] Prefer data-driven block and item definitions first.
- [ ] Define versioned Rustoria content-pack manifest and namespaced identifiers.
- [ ] Add data-driven blocks, items, recipes, crops, machines, and entity definitions.
- [ ] Store enabled content-pack IDs and versions per world/profile.
- [ ] Load the last world's enabled pack set automatically when resuming that world.
- [ ] Add dependency and load-order validation.
- [ ] Add content-pack loading limits and safe script/runtime boundary.
- [ ] Benchmark WebAssembly option before choosing it.
- [ ] Do not load arbitrary native code by default.
- [ ] Add mod API compatibility versioning, error isolation, and conflict reporting.
- [ ] Add a sample block/content mod.

## K. UI, audio, accessibility, and localization

- [ ] Add functional graphics UI settings (quality preset, supported lighting/effects, frame cap/VSync); engine render-distance control is implemented but not yet exposed in UI.
- [x] Add engine-side validated render-distance, generation, mesh-build, and particle budgets.
- [ ] Add settings UI/persistence, worker-count controls, cache/memory limits, and background loading.
- [ ] Add touch-control customization (sensitivity, button size/position/opacity, handedness, visibility).
- [ ] Add interface/HUD settings (UI scale, HUD scale, crosshair, hotbar, language, accessibility).
- [ ] Persist settings and provide reset-to-defaults; do not show nonfunctional options.

- [x] Add a branded prototype landing/status screen and launcher icon.
- [ ] Build the navigable main menu and world list/create flow.
- [ ] Add direct resume of the last world on app launch, with safe first-launch and recovery fallback.
- [ ] Choose audio backend after Android compatibility tests.
- [ ] Add master, music, and effects volume controls.
- [ ] Add scalable HUD and configurable touch controls.
- [ ] Add Arabic and English localization foundation.
- [ ] Add right-to-left layout testing.
- [ ] Add UI scale, text-size, color, and contrast options.
- [ ] Add settings descriptions for performance impact.

## L. Quality, profiling, and release

- [ ] Add integration/property tests for world, streaming, and persistence invariants.
- [ ] Add deterministic generation tests.
- [ ] Add memory, CPU, and frame-time telemetry.
- [ ] Add thermal and long-session testing.
- [ ] Profile low and high view distance on ARMv7.
- [ ] Test modded content under memory pressure.
- [ ] Add crash logs and diagnostic export.
- [ ] Define alpha acceptance criteria.
- [ ] Produce signed release APK after Android pipeline and device tests pass.
- [ ] Publish known limitations and compatibility matrix.

## Product priority and acceptance gate

A milestone is not considered playable until the user can create a world, enter it, move and look around using touch controls, interact with blocks, leave safely, and reopen the same world with saved changes. The settings screen must affect real engine/UI behavior and persist across launches. Performance work must be measured on the ARMv7 target; do not claim stability or FPS improvements from desktop CI alone. Modding remains secondary until this gate passes.

## Execution rules

1. Work in dependency order: Android ABI proof, physical-device smoke test, SAF storage, renderer smoke test, streaming lifecycle, terrain, gameplay, persistence hardening, then modding.
2. Keep ARMv7 as the minimum performance target; do not optimize only for desktop CI.
3. Every performance feature needs measurements before being called an optimization.
4. Every mod-facing feature must respect memory, CPU, and content-size budgets.
5. Never mark an item complete merely because it is documented.
6. Keep Rustoria independent from Starling and NovaCraft; reuse third-party code only after license review.
7. Run CI after every code change and update this board and EXECUTION_PLAN.md together.
