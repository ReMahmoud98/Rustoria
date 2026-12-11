# Rustoria mainline continuation roadmap

Last reconciled: 2026-12-10
Repository: `ReMahmoud98/Rustoria`
Only working branch: `main`
Reconciliation base: `71a3d946d3ef8ab7293a82efe70644110a27c452`

This document supersedes older "next task" paragraphs in historical audit notes when they conflict with the current verified mainline state. It does not erase historical evidence or mark a subsystem complete merely because an API or test exists.

## Operating contract

- Inspect the current `main` HEAD, pending CI, relevant source, ownership docs, and save compatibility before every implementation batch.
- Preserve the current Rust workspace, JNI ABI, packed 10-byte terrain vertex record, GPU residency/retirement ledger, draw planner, content keys, and all save-version compatibility.
- No mod loader, plugin loader, or user-installed content extension system. All gameplay/content systems are built-in first-party game systems.
- Android Java is limited to Android lifecycle, View construction, MotionEvent/DragEvent collection, SAF/ContentResolver, EGL/GLES context operations, and thin JNI forwarding. Gameplay rules, UI state, layout/style policy, render policy, and simulation remain Rust-owned.
- Work only on `main`. Never create, switch to, or update another branch.
- Build coherent feature batches. Do not trigger a full validation cycle after every small change. Run the agreed matrix after a meaningful batch, before claiming success.
- Every batch updates this roadmap and `MASTER_EXECUTION_CHECKLIST.md` with commit SHA, exact tests, CI URL, and explicit device-validation limitations.
- Never claim APK, emulator, GLES visual, or physical-device acceptance unless that exact gate ran successfully.

## Verified baseline at reconciliation

### Already implemented; extend rather than rebuild

- Rust workspace split across `world`, `gameplay`, `content-registry`, `renderer`, and `engine`.
- Authoritative world/session integration, generation-scoped transactional saves, manifest-last publication, legacy compatibility, bounded storage policy, recovery planning, and SAF adapter.
- Terrain/chunk generation, worker pools, greedy meshing, streaming budgets, camera/frustum math, particles, draw planning, GPU residency/LRU/retirement, and packed vertex format.
- Rust-owned shader sources and immutable terrain/dropped-item/villager program contracts, validation, GLES compile/link implementation, and target-outline geometry/depth/line policy. The Android side still owns the EGL context and invokes GLES only while that context is current.
- Rust-owned HUD descriptors, labels, style metrics, inventory/crafting selection policy, touch gesture mapping, and gameplay HUD state. Android still constructs native Views and collects platform events; do not confuse native View construction with game policy.
- Built-in block/item/recipe/material registries, item browser, recipe detail queries, atlas source/regions, terrain atlas metadata and shader sampling.
- Deterministic villages and structures, persistent region ledgers, terrain biome/ore/water generation through algorithm v8, water-aware movement, and a partial registry-driven creature/projectile simulation.
- Android ARMv7 and x86_64 native ABI/JNI checks and Android JVM/storage tests in push CI.

### Explicitly not accepted as complete

- APK packaging and connected emulator instrumentation have been skipped in normal push CI.
- No physical-device GLES visual, lifecycle, thermal, frame-time, PSS, or long-session acceptance has been demonstrated.
- The Android home surface still needs a player-facing launcher flow; native view construction remains in Java.
- Natural spawning has a bounded Rust batch API and native bridge, but no automatic candidate discovery/scheduling, block-light sampling, or spawn-group population cap.
- Creature AI is partial; archetype-specific behavior and complete interaction/progression are not finished.
- Projectile simulation/impact and a bounded render feed exist, but dedicated archetype geometry/effects/audio and complete input/persistence acceptance remain open.
- Structures have templates, resident-chunk stamping, and persistent progress; expand site scoring/content only where it improves the live integrated pipeline.
- Water generation and swimming exist, but flowing fluids, transparent water rendering, buckets, underwater effects/audio remain open.
- Block/sky lighting, final material/texture completeness, animated assets, and broad visual acceptance remain open.
- Save/reopen coverage must continue to expand across entities, villagers, projectiles, structures, inventory, and interrupted Android process/provider cases.
- Performance claims require real measurements on constrained ARMv7 hardware.

## Execution order and detailed tasks

### Batch 1 — Finish renderer and presentation integration

The shader/program interface, target-outline policy, HUD policy, and touch policy already have Rust implementations. Do not recreate them.

- [ ] Audit every GLES program path (terrain, dropped items, villagers, particles, outline, and future water) against one Rust-owned descriptor: source, required attributes, fixed attribute locations, uniforms, texture units, vertex format, depth/blend/cull policy, and resource limits.
- [ ] Find and remove any remaining Java-side shader names, program-specific attribute/uniform policy, duplicated GL constants, outline policy, and per-feature render decisions. Keep only context-bound calls and opaque GL handles in Java.
- [ ] Consolidate GLES error handling and resource creation/deletion into bounded Rust renderer entry points; retain Android context/thread ownership.
- [ ] Audit context-loss/recreation: all programs, textures, buffers, and acknowledgements must be invalidated and re-uploaded without leaking or double-charging GPU budget.
- [ ] Add bounded renderer-owned animation state for entity/villager models and connect existing CPU geometry to the existing GPU residency/draw planner.
- [ ] Implement opaque, cutout, and transparent render queues with deterministic ordering; preserve opaque terrain and foliage depth behavior.
- [ ] Add water material/render path only after the transparent queue and depth policy are explicit.
- [ ] Keep the packed vertex stride and existing GPU budget stable unless a measured, versioned migration proves a change is necessary.

**Acceptance:** Rust owns every renderer decision; Android only executes GLES calls on the current context. Host tests cover descriptor validation, queue ordering, bounds, and context reset. GLES2 emulator/device render output is a separate required gate.

### Batch 2 — Complete automatic natural spawning and creature simulation

- [ ] Add a deterministic bounded candidate sampler over already-loaded chunks. Never force-load terrain for spawning.
- [ ] Derive candidate positions from stable world seed, chunk coordinates, simulation epoch, and a bounded attempt index so frame order does not change results.
- [ ] Read biome, surface/ground block, height, player distance, time/weather inputs, and authoritative light values from Rust-owned world state.
- [ ] Add spawn-group population caps and per-region/per-archetype budgets; enforce the caps inside EntityManager, not in JNI/Java.
- [ ] Schedule spawn batches from the fixed simulation tick with a strict per-tick work budget and cancellation/back-pressure when chunks unload.
- [ ] Add block-light and sky-light data with bounded propagation queues, chunk-edge invalidation, save/version compatibility, and safe default migration for old worlds.
- [ ] Audit every registered archetype: spawn conditions, health, damage, drops, navigation, movement medium, target selection, attack style, cooldowns, retaliation, special abilities, despawn, and save/restore.
- [ ] Finish missing boss/special behavior and hostile-vs-hostile/villager target rules without parallel AI managers.
- [ ] Add regression coverage for determinism, chunk boundaries, caps, unloaded chunks, light obstruction, pause/resume, and save/reload.

**Acceptance:** automatic spawning is invoked by the normal simulation loop, remains bounded, respects light/biome/distance/population rules, and survives save/reload without duplicate populations.

### Batch 3 — Complete projectile and combat loop

- [ ] Wire selected-item input to typed Rust projectile actions with atomic inventory consumption and projectile creation.
- [ ] Complete collision against blocks, player, creatures, and villagers with authoritative damage/knockback and deterministic impact reports.
- [ ] Add archetype-specific geometry for arrows and other projectiles; do not keep the generic dropped-item cube as the final presentation.
- [ ] Add bounded impact particles, sounds, cooldowns, and resource limits.
- [ ] Add hostile ranged attacks to the fixed-step AI loop using the existing projectile manager.
- [ ] Verify projectile save/restore, ammunition mismatch rejection, owner immunity, and no duplicated impacts across chunk unload/reload.

**Acceptance:** player and creature projectiles work through normal input/simulation, inventory changes are transactional, visuals consume immutable Rust snapshots, and save/reload is regression-tested.

### Batch 4 — World generation, caves, ores, fluids, and structures

- [ ] Preserve terrain algorithm versions already shipped; new terrain behavior must use an explicit new version and keep old-world generation deterministic.
- [ ] Expand caves and underground regions with deterministic, negative-coordinate-safe, chunk-order-independent feature ownership.
- [ ] Extend ore families/depth bands/harvest progression only through stable IDs, registry definitions, drops, tools, and recipes.
- [ ] Implement flowing-fluid simulation using bounded per-tick work, cross-chunk queues, source/flow state, and save-compatible block representation.
- [ ] Integrate transparent water rendering after Batch 1's transparent queue; add underwater fog/audio and bucket interactions only with complete item/gameplay integration.
- [ ] Extend biome-aware structure site scoring, interiors, farms, landmarks, loot containers, and encounter hooks through existing structure/village planners and persistent ledgers.
- [ ] Add deterministic tests for negative coordinates, chunk order, boundaries, obstruction, retry, region transitions, and save/reload.
- [ ] Add region-ledger compaction/paging before the existing capacity becomes a real exploration limit.

**Acceptance:** generated features are deterministic across chunk order and reload, do not overwrite player edits, and remain within streaming/edit budgets.

### Batch 5 — HUD, inventory, crafting, menus, and touch completion

- [ ] Audit all HUD/menu/view constants and ensure Java consumes Rust-provided descriptors/metrics/labels instead of duplicating policy.
- [ ] Move remaining pause/inventory/crafting transitions, focus/selection/drag semantics, and action enablement into Rust presentation/gameplay state.
- [ ] Keep Android View creation, dp-to-pixel conversion, accessibility/platform widgets, and event collection in Java only where Android requires them.
- [ ] Add bounded Rust layout models for different aspect ratios, screen insets, density classes, and touch target sizing.
- [ ] Complete item icons/names/localization presentation from stable registry and atlas keys; avoid hard-coded Java item maps.
- [ ] Add end-to-end tests for multi-touch, pointer cancellation, drag/drop, pause while saving, crafting atomicity, and orientation/surface recreation.

**Acceptance:** Android forwards events and renders the Rust-described state; it does not decide gameplay/UI policy. Touch and UI behavior is validated on emulator and device.

### Batch 6 — Android launcher and world lifecycle

- [ ] Replace diagnostic-first home screen with create/list/open/resume-last-played/rename/delete/recover flows.
- [ ] Put world catalogue sorting, validation, last-played policy, creation defaults, and error classification in Rust.
- [ ] Keep SAF URI grants, document enumeration, ContentResolver operations, and Activity lifecycle in the minimal Android adapter.
- [ ] Add progress, cancellation, and explicit loading/error/recovery states for world generation/open/save.
- [ ] Connect the selected world to the single authoritative Rust session; never create a second render-only or save-only world copy.
- [ ] Add first-run, permission-revocation, storage-full, corrupt-manifest, interrupted-write, and provider-failure tests.

**Acceptance:** user can create a world, enter gameplay, save, close, reopen, resume, rename/delete, and recover safely through the actual Android app.

### Batch 7 — Save compatibility and long-session reliability

- [ ] Expand end-to-end snapshot tests to inventory, crafting state where intended, entities, villagers, quests, projectiles, structures, world time/rules, and player state.
- [ ] Verify every new persisted field has a versioned codec, checksum/bounds, migration behavior, and rollback/fail-closed handling.
- [ ] Exercise interrupted process death at each atomic publication stage and verify previous committed generation remains readable.
- [ ] Add bounded dirty-state coalescing and save scheduling under gameplay mutation while paused.
- [ ] Verify storage quota and provider failure paths without deleting the last known-good generation.
- [ ] Document all compatibility promises and migration fixtures.

**Acceptance:** repeated save/reopen and interrupted-save recovery preserve a coherent world; no silent data loss or unbounded memory/queue growth.

### Batch 8 — Android performance and release acceptance

- [ ] Add opt-in APK packaging and connected emulator instrumentation as an explicit release workflow.
- [ ] Test install/launch, JNI load, world create/open/save/reopen, touch, pause/resume, EGL context loss, shader compile/link, and GLES visuals.
- [ ] Measure frame time, memory/PSS, GPU residency, streaming queue depth, save latency, thermal throttling, and long-session stability.
- [ ] Run on physical constrained ARMv7 hardware and x86_64 emulator; record device, Android version, ABI, commit SHA, metrics, and failures.
- [ ] Tune only against measured bottlenecks while retaining strict allocation, upload, and per-frame work bounds.
- [ ] Publish a truthful supported-device matrix; do not infer device support from cross-compilation alone.

**Acceptance:** APK and emulator/device gates pass on a recorded commit, and sustained performance is measured rather than estimated.

## Immediate next implementation batch

1. Extend the first automatic natural-spawn pass from exposed-sky surface candidates to authoritative block/sky lighting and underground/water spawn conditions; the initial scheduler is now integrated into fixed simulation ticks.
2. Continue Batch 2 with biome-specific spawn tables, spawn-group budgets, loaded-region fairness, and complete entity archetype audit. Reuse EntityManager and NativeTerrainSession; do not add a second manager.
3. Follow with projectile input/impact completion (Batch 3), then flowing fluids and transparent rendering (Batches 1 and 4).
4. Keep launcher and real-device acceptance as release-critical work, not optional polish.

## CI and device evidence at reconciliation

- Current main HEAD: `71a3d946d3ef8ab7293a82efe70644110a27c452`.
- Push CI run [48600886430](https://github.com/ReMahmoud98/Rustoria/actions/runs/48600886430) targets this exact commit. At the time of reconciliation, Rust formatting, workspace check, Clippy, Rust tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks had completed successfully in their jobs, but the overall workflow was still reported `in_progress`. Recheck its final conclusion before treating the run as green.
- APK packaging was skipped. No emulator GLES execution or physical-device acceptance is claimed.


## Automatic natural spawning — first integrated pass

- [x] Added deterministic candidate discovery over the existing lexicographically ordered resident chunk set; the scheduler never requests or generates a chunk.
- [x] Integrated bounded natural-spawn work into active fixed-step gameplay at a 20-tick cadence, using the persisted EntityManager simulation tick and saved world seed.
- [x] Added biome routing for common surface creatures plus Desert husks, Taiga strays, Forest ocelots, and Plains/Savanna equines.
- [x] Added conservative exposed-sky surface checks, headroom validation, day/night sky-light sampling, and explicit exclusion of unsupported structure/water/ambient archetypes from this first surface pass.
- [x] Added per-spawn-group population caps and a maximum of two successful insertions per batch while preserving the existing global 64-entity hard cap and same-species spacing.
- [x] Added regression tests for biome routing and deterministic candidate hashing.
- [ ] Full block-light propagation, torch lighting, underground cave spawning, aquatic spawn candidates, and world-time persistence remain open; this pass intentionally does not claim those systems.
- [ ] CI and runtime validation for this increment are pending.


## Validation correction — automatic spawning batch

- [x] GitHub Actions run [48602389401](https://github.com/ReMahmoud98/Rustoria/actions/runs/48602389401) identified rustfmt-only differences in the first source commit; workspace check, Clippy, and tests were skipped by the workflow after the formatting gate failed.
- [x] Applied the exact rustfmt layout reported by CI; rerun the full matrix on the corrected commit before marking this batch validated.


## Automatic spawning regression hardening

- [x] Added a deterministic registry fixture proving a natural-spawn batch stops after two successful insertions even when more eligible candidates remain.
- [x] Aligned the saved entity simulation cycle's initial phase with daylight at tick zero; nighttime monster selection begins after the daylight half-cycle.
- [ ] Full CI validation for the corrected and expanded source batch remains pending.


## Lighting storage foundation — packed nibble channels

- [x] Added reusable 4-bit packed light-channel storage with strict 0..=15 validation and exact chunk coordinate ordering.
- [x] Added separate sky-light and block-light channels; each channel uses 32 KiB per chunk and both channels use 64 KiB when allocated.
- [x] Kept lighting storage independent of resident Chunk allocation in this foundation pass, avoiding a mandatory 64 KiB increase for every loaded chunk on constrained Android devices.
- [x] Added tests for even/odd nibble packing, bounds, coordinate mapping, channel independence, exact memory footprint, and byte reconstruction.
- [ ] Not yet connected to Chunk revisions, light propagation, block emission/opacity, chunk-edge queues, stable/legacy chunk codecs, or save migration. Do not treat lighting as gameplay-authoritative until those integrations land together.
- [x] Previous natural-spawn CI run [48603248016](https://github.com/ReMahmoud98/Rustoria/actions/runs/48603248016) completed successfully on `26e596752c94c1f25dc45e53c47bc49a7938fd05`; APK packaging was skipped and no device/emulator acceptance is claimed.


## Formatting correction — packed lighting primitives

- [x] The initial lighting-foundation push run [48604937094](https://github.com/ReMahmoud98/Rustoria/actions/runs/48604937094) caught rustfmt-only ordering/layout differences; the workspace check, Clippy, and Rust tests were skipped by the workflow.
- [x] Applied the exact module ordering and formatting corrections to `crates/world/src/lib.rs` and `crates/world/src/lighting.rs`.
- [ ] Await a fresh full CI run for the corrected mainline head; no compile/test success is claimed yet.


## Chunk-owned lighting and backward-compatible persistence

- [x] Integrated packed sky/block light channels into authoritative `Chunk` state; light mutations advance the existing chunk revision so dirty-save scheduling sees them.
- [x] Upgraded legacy numeric `RSTC` records to v3 with both packed channels; decode continues to accept v1 (64-high) and v2 (256-high) records, initializing absent light data to zero.
- [x] Upgraded stable-key `RSCK` records to v2 with both channels protected by the existing checksum; decoder retains v1 compatibility and zero-initializes absent light data.
- [x] Kept both encodings within the existing 2 MiB per-chunk cap and retained the existing world manifest/snapshot framing.
- [x] Added regression tests for light-channel round trips, dirty revision tracking, previous numeric-v2 compatibility, and stable-v1 compatibility.
- [ ] No light propagation, opacity/emission lookup, skylight column solver, cross-chunk propagation, renderer sampling, or gameplay spawn integration is implemented yet.
- [ ] Await full CI on the current integrated persistence head before treating this increment as validated.


## Lighting codec validation follow-up

- [x] The first integrated CI attempt caught rustfmt differences; those formatting changes were applied.
- [x] The next Clippy attempt identified an obsolete private constructor left unused after introducing the lighting-aware decoder; removed the obsolete constructor.
- [ ] Full CI must be rechecked on the post-fix mainline head. Earlier failures were formatting/dead-code gates, not successful validation of the final integrated head.

 
## Lighting solver increment — bounded per-chunk propagation (2026-12-11)

- [x] Added caller-supplied per-block opacity/emission properties and a chunk-local block-light rebuild from emission sources.
- [x] Added direct skylight column evaluation and six-direction diffusion with partial-opacity attenuation and opaque-cell blocking.
- [x] The propagation queue tracks membership so each voxel has at most one live queue entry; temporary state is bounded by one chunk.
- [x] Added regression tests covering source propagation, occlusion, stale-light clearing, partial-opacity skylight, and chunk-edge bounds.
- [x] Follow-up completed below: world-level loaded-chunk scheduling, cross-chunk propagation, and base-game opacity/emission lookup. Renderer sampling and gameplay spawn integration remain open.
- [x] Full CI run [48779925542](https://github.com/ReMahmoud98/Rustoria/actions/runs/48779925542) passed on source commit cb8afd611854b13b974418a18940f37b86edd655: formatting, workspace check, Clippy, Rust tests, Android JVM/storage tests, ARMv7/x86_64 native builds, and JNI/ELF checks succeeded.
- [x] Earlier formatting and Clippy findings were corrected and the final source checkpoint passed all enabled checks.
- [ ] APK packaging/smoke test was skipped; no GLES emulator or physical-device validation is claimed.
- Source commit validated by that run: cb8afd611854b13b974418a18940f37b86edd655.

 
## World lighting integration — loaded chunks and runtime bridge (2026-12-11)

- [x] Implemented deterministic world-level sky/block propagation across all currently loaded chunks, including horizontal chunk-boundary exchange.
- [x] Direct skylight columns are evaluated top-down; six-neighbor diffusion then fills shaded regions with block opacity attenuation.
- [x] The solver processes one chunk's voxel frontier at a time, bounding temporary voxel queue/membership storage independently of loaded-world size.
- [x] BaseGameContent now resolves block opacity and luminance from BlockRegistry definitions, with explicit air/water/leaves behavior and opaque fallback for unknown IDs.
- [x] WorldLightingReport reports lit-cell totals, changed chunk count, and processed chunk passes.
- [x] Lighting revisions are change-aware: rebuilding identical light data leaves clean chunks clean.
- [x] WorldSession exposes persistence-aware lighting rebuilds; TerrainRuntime exposes an explicit registry-backed rebuild entry point.
- [x] Regression coverage includes cross-chunk propagation, opaque boundaries, skylight across a chunk edge, source removal, no-op rebuild revisions, and base-game optics.
- [ ] Automatic incremental lighting scheduling on chunk insertion/block edits is not yet connected to the tick loop; full rebuild remains explicit to avoid an unbounded frame-time spike.
- [ ] Renderer sampling/GLES shading and gameplay-authoritative spawn integration remain open.
- [x] Full CI run [48782589744](https://github.com/ReMahmoud98/Rustoria/actions/runs/48782589744) passed on code commit 8ec5b6afb124162e0f587a238e652a6b780ba210: formatting, workspace, Clippy, Rust tests, Android JVM/storage tests, ARMv7/x86_64 native builds, and JNI/ELF checks succeeded.
- [ ] APK packaging/smoke test was skipped; no GLES emulator or physical-device validation is claimed.
