# Rustoria continuation roadmap — 2026-12-10

This is the active execution list for the existing `main` line. It supplements the historical audit and checklist. Never recreate a completed subsystem; extend its current owner and preserve persisted IDs/formats.

## Verified starting point
- Repository: `ReMahmoud98/Rustoria`
- Allowed branch: `main` only
- Starting mainline head inspected: `92dcbbd836397bafb7b5a2089559215431f84c77`
- The renderer ownership audit, master checklist, and mainline audit were read before this batch.
- Rust already owns shader sources and program-interface contracts, target-outline geometry and depth/line policy, camera math, draw planning/culling, GPU residency, HUD/inventory/crafting presentation and selection policy, and touch gesture mapping.
- Android remains an adapter for native views, dp conversion, MotionEvent collection, EGL lifecycle, and context-bound GL handles.
- The inspected baseline CI was green. APK packaging and real-device GLES acceptance were not part of that result.

## Current batch — terrain v8 water and shore
- [x] Stable water block ID 18 without renumbering prior blocks.
- [x] Built-in non-solid water registry definition and original generated atlas material.
- [x] Player and creature collision treat water as pass-through.
- [x] Targeted water can be cleared without manufacturing an invalid inventory item.
- [x] Terrain algorithm v8; explicit v7 compatibility remains available for old worlds.
- [x] Deterministic low-basin water fill at Y=20, sandy lakebeds, and two-block shoreline transitions.
- [x] Trees are suppressed on water/shore columns.
- [x] Structure and village site planners reject v8 waterline/shore sample sets while preserving v7 behavior.
- [x] Regression coverage added for water, shore, legacy v7 output, and negative chunk coordinates.
- [x] Consolidated CI passed on `b4a553ca7d78d836cb2350f21b84f18bc46684a8` (run 48594645241): formatting, workspace, Clippy, Rust tests, Android JVM/storage tests, DocumentsProvider compilation, ARMv7/x86_64 builds, JNI/ELF verification.
- [ ] Android emulator/physical-device visual and gameplay acceptance.

## Ordered execution plan

### Phase 1 — renderer ownership and policy closure
- [x] Shader sources, GL program attribute/uniform contracts, and required-interface validation in Rust.
- [x] GLES state, draw planning, culling, camera matrices, and target-outline draw/depth/line-width policy in Rust.
- [x] Target-outline geometry and packed vertex data in Rust.
- [ ] Validate GLES visuals on Android hardware after APK packaging is enabled.

### Phase 2 — built-in UI and input
- [x] HUD action descriptors, labels, typography/theme, and layout metrics in Rust.
- [x] Inventory two-tap selection and crafting selection policy in Rust.
- [x] Pause/inventory overlay state and world-input gating in Rust.
- [x] Multi-pointer movement/look/jump mapping and touch thresholds in Rust.
- [ ] Complete native Android views for inventory, crafting, pause, settings, and recipe-browser interactions without moving policy back into Java.
- [ ] Add end-to-end navigation tests for focus, back, pause/resume, rotation, and process recreation.

### Phase 3 — world generation and environment
- [x] Deterministic heightmap, biome families, caves, tree families, and ore bands through terrain v7.
- [x] Terrain v8 water basins and sandy shore transitions (CI pending).
- [ ] Add transparent/blended water and a dedicated water render pass.
- [ ] Add bounded fluid flow/update scheduling; never simulate the whole loaded world each frame.
- [x] Add the first integrated swimming movement foundation: pass-through collision, reduced horizontal speed, buoyancy/gravity balance, vertical drag, and swim-up impulse in the frame-driven player controller.
- [ ] Complete flowing-fluid simulation, underwater view/audio, water interaction items, and device visual validation.
- [ ] Add biome-specific snow/ice, river corridors, ocean-scale basin masks, and ground materials.
- [ ] Complete cross-chunk ownership for terrain features, structures, and village placement.
- [ ] Add authored cave variants, underground lakes, and mineral/structure interactions.
- [ ] Finish structure/village overlap arbitration and runtime loot/encounter integration.

### Phase 4 — entities, AI, and combat
- [x] Built-in entity registry and bounded generic AI profiles.
- [x] Fixed-step movement, basic chase/flee/attack, species movement, neutral retaliation, Enderman gaze, Creeper fuse, and projectile knockback foundations.
- [x] Unified the legacy registered-natural-spawn entry point with the registry-weighted archetype policy; both registered APIs now share one eligibility and deterministic weight implementation.
- [x] Added a bounded registry-driven candidate-batch API on EntityManager and GameSession; candidate attempts have a hard caller-supplied budget and reuse authoritative player/difficulty state.
- [x] Connected bounded batches to NativeTerrainSession; it clamps attempts to 32 and rechecks every candidate against actual resident chunk data and valid world height rather than trusting caller-supplied residency flags.
- [ ] Candidate discovery from loaded chunks/biomes/time and authoritative block-light data, plus automatic scheduler cadence/population caps, remain open. The native bridge is now ready for that owner but does not pretend lighting or automatic candidate discovery exists.
- [ ] Add species-specific behavior state machines, target selection, ranged attacks, and boss phases.
- [ ] Add entity navigation around obstacles and water-aware movement.
- [ ] Add distinct projectile geometry, impact particles/audio, and damage feedback.
- [ ] Complete villager selection, dialogue panels, quest UI, relationships, and persistent settlement population.
- [ ] Add per-archetype regression suites and bounded simulation-load tests.

### Phase 5 — lighting, materials, and assets
- [ ] Implement block-light and sky-light propagation with bounded queues and save-safe chunk-edge state.
- [ ] Add transparent material render classes and sorted water/leaf rendering.
- [ ] Expand original block/item/entity textures and animation metadata through the Rust asset pipeline.
- [ ] Move material physics (friction, hardness, tool tier, opacity, emission, fluid class) into registry-owned data.
- [ ] Add a sound-event registry, spatial audio policy, and bounded mixer ownership in Rust.

### Phase 6 — Android launcher and runtime
- [ ] Complete Rust-owned launcher state, world list, create/import/rename/delete flows, and settings model.
- [ ] Keep Java/Kotlin limited to Android-required lifecycle, SAF, EGL/GLES, and callback adapters.
- [ ] Add Android app packaging/signing and ARMv7/ARM64 ABI coverage; retain x86_64 emulator builds.
- [ ] Add safe world import/export and crash-recovery flows with bounded temporary storage.

### Phase 7 — persistence and world management
- [x] Versioned metadata, chunk codec/migration, atomic snapshots, save queues, and session bundle migration foundations.
- [ ] Persist dynamic fluid state only when fluid simulation is introduced; static generated water is reproducible from terrain algorithm v8.
- [ ] Add region-ledger paging/compaction and interrupted save/reopen tests.
- [ ] Finish world backup/restore, import validation, and corruption-recovery coverage.

### Phase 8 — performance and release validation
- [ ] Establish reproducible CPU/GPU/memory baselines on representative low-memory Android devices.
- [ ] Profile chunk generation, meshing, atlas upload, draw submission, entity ticks, and save latency.
- [ ] Add frame-time and memory regression thresholds to CI.
- [ ] Validate long sessions, world travel, pause/resume, EGL context loss, and save/reopen on physical devices.
- [ ] Do not claim release readiness until APK install/launch/play/save/reopen and sustained gameplay are verified on-device.

## Batch discipline
1. Inspect current `main` and target files before every batch.
2. Keep each batch coherent and large enough to avoid repeated CI cycles.
3. Preserve stable IDs, old terrain algorithms, save formats, and JNI ownership contracts.
4. Never introduce a mod loader or external runtime content loader.
5. Run one consolidated CI pass after each batch and inspect every job result.
6. Update this roadmap and the master checklist only with verified outcomes.


## 2026-12-10 — Water movement integration increment

- [x] The primary gameplay frame controller now treats water as pass-through using `Block::is_solid`, closing a mismatch where the standalone world-player collision was correct but the live gameplay controller still treated all non-air blocks as solid.
- [x] Added bounded AABB water occupancy detection and swim movement response (slower horizontal movement, buoyancy, vertical drag, and upward swim impulse).
- [x] Added regression tests for water pass-through/swim impulse and vertical drag.
- [ ] Flow simulation and transparent water rendering are not implemented by this increment.


## 2026-12-10 — Registry spawn policy consolidation

- [x] The legacy registered-natural-spawn API now forwards to the existing registry-weighted API instead of duplicating fixed distance/light/probability rules.
- [x] Added a regression assertion that the compatibility API respects a registered archetype with a 1000-permille spawn weight.
- [ ] Caller migration and the actual chunk/biome/time/light spawn scheduler remain open.


## Consolidated validation — water movement and entity spawn policy batch

- [x] Consolidated CI passed on `013f85f2dc1faea25da467519ba4e6bdce496231` (run 48598046362): formatting, workspace check, Clippy, Rust tests, Android JVM tests, and ARMv7/x86_64 native ABI builds. APK smoke packaging was skipped by workflow configuration.
- [ ] APK install/launch/gameplay/save/reopen and visual water acceptance on emulator/physical Android hardware remain unverified.
