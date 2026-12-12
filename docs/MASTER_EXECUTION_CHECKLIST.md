# Rustoria Master Execution Checklist

> Canonical project sequence and progress tracker. Update this file as work is completed; do not restart completed systems or silently reorder phases.
>
> Repository: `ReMahmoud98/Rustoria`  
> Working branch: `main`  
> Current implementation extended through the 256-block world-height and aligned GLES vertex migration batch (2026-12-07)  
> Product: a playable Minecraft-like voxel sandbox game, not a launcher.

## Working rules

1. Continue from the current working branch and inspect the current implementation before changing anything.
2. Preserve existing working code, save formats, world data, tests, and attribution/license notices.
3. Implement the game, simulation, world systems, rendering support, and built-in content systems in Rust. Keep Android Java/Kotlin limited to platform lifecycle, permissions, document picker/SAF, and the smallest JNI bridge that Android requires.
4. Do not claim a feature is complete because a type, stub, preview, or isolated unit test exists. Completion requires integration into the playable game and relevant tests.
5. Prefer small coherent commits grouped into large planned task batches. Do not rebuild an existing subsystem from scratch.
6. Do not package an APK during intermediate implementation batches. Run the agreed comprehensive checks at the end of a batch; package an APK only after those checks pass and packaging is explicitly the next step.
7. Keep ARMv7 Android as a first-class target; also retain x86_64 CI coverage where already configured.
8. Use original or properly licensed assets and compatible clean-room implementations. Do not copy proprietary Minecraft assets, source, or protected implementation.
9. After each batch, update this checklist with completed items, evidence/tests, current commit, and the next exact task.
10. If repository state or a test result is uncertain, inspect it; never guess.

## Baseline and known progress

- [x] Existing Rust workspace, world/engine crates, Android project, JNI entry points, and CI workflows inspected at a high level.
- [x] Existing terrain/chunk generation, worker scheduling, greedy meshing, GLES2 preview/render path, and early player/inventory/game-rule structures identified.
- [x] Existing world persistence/metadata and Android Storage Access Framework integration identified.
- [x] Existing work on continuous-world performance retained; do not replace it with a new implementation.
- [x] Latest reviewed Rust CI run for baseline commit `12fcb20`: formatting, workspace check, Clippy, and Rust tests passed.
- [x] Android storage transaction JVM test step passed in that run.
- [x] Android ARMv7/x86_64 native ABI checks and Android JVM storage tests confirmed successful in CI run `47850033653` (commit `3726d02`).
- [x] Inventory and review all 79 tracked repository files (33 Rust modules, Android app/SAF/JNI/test files, build configuration, and project documentation) before the next subsystem.
- [x] Reconcile the current execution pointer with `docs/EXECUTION_PLAN.md`, `docs/ENGINE_WORKLIST.md`, and the architecture documents; historical notes are labeled/superseded rather than treated as current.

## Historical first-pass architecture findings (superseded by the implementation progress below)

- `WorldSession` in `crates/world/src/session.rs` owns a `World` and already centralizes metadata, player state, inventory, game rules, block edits, and generation-snapshot save/load.
- `TerrainRuntime` in `crates/engine/src/terrain_runtime.rs` separately owns another `World`; it also owns streaming state, generation/mesh workers, mesh revisions, and render-side chunk lifecycle.
- `NativeTerrainSession` currently owns `TerrainRuntime` only; it does not yet own or coordinate a `WorldSession`.
- This confirms the Phase 1 integration risk: gameplay/save state and streamed/rendered terrain can become separate world copies unless their ownership boundary is deliberately unified.
- There are two persistence paths: the generation-manifest snapshot API used by `WorldSession`, and the older per-file `WorldStorage` path used by `TerrainRuntime::save_dirty_chunks`. Do not combine or delete either path until the intended migration and compatibility behavior is proven by tests.
- `WorldDocumentStorage.java` contains the Android SAF adapter and transaction locking; keep this platform-specific layer narrow while Rust owns world/session decisions.
- Existing `WorldSession` already persists player state, inventory, rules, and chunk snapshots, but its current player movement operates on the session-owned `World`, not automatically on `TerrainRuntime`'s streamed world.
- No code refactor has been made as part of this audit; the checklist addition is documentation-only.

## Historical architecture audit update (superseded by the implementation progress below)

- Current branch HEAD at this update: `e7ba8891d709161d2c98f3af131c6436a856c052` (`Add bounded player respawn state reset`). Open draft PRs observed: #2 (player/gameplay state) and #1 (Android SAF instrumentation).
- The detailed ownership, data-flow, persistence migration, streaming residency, save-threading, JNI, and test design is recorded in [`docs/WORLD_SESSION_RUNTIME_ARCHITECTURE.md`](WORLD_SESSION_RUNTIME_ARCHITECTURE.md). This is a design document, not an implementation claim.
- `WorldSession` is the chosen authoritative owner of world blocks/chunks, metadata, player profile, inventory, rules, and generation snapshots. `TerrainRuntime` must become a derived streaming/meshing coordinator that borrows that session; `NativeTerrainSession` will coordinate one session and one runtime.
- Important streaming constraint: ordinary view-distance eviction must not remove authoritative chunks, because the current generation save writes a complete snapshot. Until disk-backed paging exists, retain chunk data up to the existing 512-chunk snapshot cap and evict only derived meshes/GPU resources and streaming bookkeeping.
- Both persistence contracts remain: legacy fixed-name `WorldStorage` and generation-scoped `GenerationWorldStorage`. Import legacy data only when the manifest is absent; if a manifest exists but is invalid, fail safely and never silently fall back to legacy files. Retain legacy files and old generations.
- Reuse the existing `WorldSaveQueue` in `crates/world/src/save_queue.rs` for bounded single-writer scheduling and coalescing; it is a scheduler primitive, not an I/O worker. Do not create a duplicate queue.
- Android configuration is minSdk 24, compile/target SDK 35, ABI filters `armeabi-v7a` and `x86_64`. `NativeTerrainBridge` currently creates an ephemeral session from a seed only; the GLES preview closes it on pause. The main activity's SAF calls are diagnostics and are not connected to gameplay world open/save/autosave.
- CI evidence: completed run `47850033653` on commit `3726d02` passed Rust formatting, workspace check, Clippy, Rust tests, Android JVM storage tests, ARMv7 and x86_64 native builds, and JNI/ELF checks; APK packaging was skipped. Later run `47850289663` on `67b0c84` failed only at Rust formatting while Android JVM and native ABI jobs passed. Formatting commits `1943e14`, `d01a9b0`, and `ccf56b0` followed, but run `47850925065` on `ccf56b0` still reports the Rust formatting step failed; Android JVM and native ABI jobs were still running when checked. CI is therefore not green at the latest observed head.
- The latest observed commits after the successful run include player-safe block placement, a session-owned non-Hardcore respawn path, Hardcore respawn rejection, save/reopen coverage for respawned player state, and a strengthened test that verifies exhaustion is reset on respawn. Preserve and review those changes; do not reset or overwrite the branch.
- This audit/design batch changed documentation only. No APK was built.

## Phase 1 implementation increment (2026-12-07)

- [x] Added `WorldSession::insert_chunk_with_impact` and `remove_chunk_with_impact`, returning the existing `ChunkTopologyImpact` from the authoritative `World` while preserving the original `insert_chunk` and `remove_chunk` APIs for compatibility.
- [x] Added a Rust regression test proving insertion requests a new mesh, insertion of an adjacent chunk invalidates the existing neighbor, and removal invalidates the remaining neighbor.
- [x] Added `WorldSession::edit_block_with_impact`, preserving the old `edit_block` result API while returning the existing `BlockEditResult` for mesh invalidation. The regression test checks an edge edit invalidates its loaded neighbor, updates the authoritative block, marks the session dirty, and that a no-op edit reports no topology change.
- Implementation commits: `1f370490699f6dfab5316c8d35db5d8df5ca33e2` adds chunk insert/remove topology impacts; `e2e015e88cd4e8bca586297f4074b6249ec908bc` adds `edit_block_with_impact`. Both preserve the existing result-only APIs. Formatting follow-ups include `8baefed` and `026c07c` for selected-hotbar and unchanged-block assertions. This remains an integration seam only; `TerrainRuntime` still owns its own `World` and has not yet been refactored.
- Additional gameplay increments: Creative-only `creative_grant_stack` with remainder handling; selected-hotbar targeted block placement and food consumption. These session APIs are not yet connected to Android gameplay UI.
- Validation: runs `47851198926` (`8a48597`), `47852624589` (`6f660fe`), `47852951317` (`026c07c`), and `47853212451` (`825b86d`) passed Rust formatting, workspace check, Clippy, Rust tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF checks. APK packaging was skipped. These successful runs include the chunk topology and block edit impact APIs plus selected-hotbar session actions. Later commits `74af787`, `7bd52a8`, and `02dc858` are documentation-only; the architecture-document CI run was still in progress when checked. No APK packaging was run.

## 2026-12-10 — Bounded natural-spawn batch API

- [x] Added NaturalSpawnCandidate and NaturalSpawnBatchReport as a caller-sampled, bounded candidate batch contract.
- [x] Added EntityManager::try_spawn_natural_batch with a hard attempt budget and a GameSession forwarding API that supplies authoritative player and difficulty state.
- [x] Added regression coverage proving candidate attempts never exceed the requested budget, including a zero-budget no-op.
- [ ] Automatic candidate discovery from loaded chunks/biomes/time/light, population caps by spawn group, and migration of all runtime callers remain open. This increment is a scheduling primitive, not a completed automatic spawn scheduler.

## 2026-12-10 — Native bounded natural-spawn integration

- [x] Added NativeTerrainSession::try_spawn_registered_natural_batch as the native owner-thread entry point over the existing GameSession/EntityManager batch API.
- [x] Recomputed candidate chunk residency from the authoritative TerrainRuntime world; caller-supplied chunk_loaded flags are ignored.
- [x] Reject candidate heights outside the loaded chunk vertical range and clamp one native batch to 32 attempts.
- [x] Added regression coverage for residency revalidation, the hard native attempt cap, and a zero-budget no-op.
- [ ] Automatic candidate discovery by loaded chunk/biome/time, block-light propagation/sampling, spawn-group population caps, and scheduled invocation from simulation ticks remain open.

## Phase 0 — Repository control and architecture audit

- [ ] Re-read the current branch HEAD, open PRs, CI status, and working tree before each implementation batch.
- [x] Read all Rust crate manifests, module trees, public APIs/tests, Android Gradle configuration, manifests, JNI bridge, and storage integration.
- [x] Map the main ownership and data flow between world session, chunk storage, terrain runtime, renderer, player state, and Android lifecycle.
- [x] Complete the deeper audit of duplicate sources of truth, stubs, TODOs, JNI unsafe boundaries, bounded allocations, and platform-specific assumptions. Findings: one authoritative `WorldSession` is now used; no TODO/unimplemented markers remain in Rust source; unsafe pointer/JNI operations are localized in the Android engine bridge and rely on the synchronized Java handle/ticket lifetime contract; full-snapshot chunk residency remains the main memory-scaling limitation.
- [x] Write/refresh an architecture map and dependency boundaries in `docs/WORLD_SESSION_RUNTIME_ARCHITECTURE.md`.
- [x] Confirm Android ABI filters (`armeabi-v7a`, `x86_64`) and minSdk 24 from Gradle configuration.

## Phase 1 — One authoritative world/session and durable persistence

- [x] Define one authoritative world/session state; rendering, simulation, and persistence must consume the same state.
- [x] Connect generated/edited chunks to the authoritative world manager rather than maintaining disconnected render-only and save-only copies.
- [ ] Define a stable validated world ID/name and catalogue contract. Seed, terrain generator version, game mode, difficulty, and world-format metadata are already persisted.
- [x] Implement generation-scoped transactional chunk/world writes, read-back verification, manifest-last commit, and fail-closed recovery in Rust and the SAF adapter; Android provider instrumentation still needs emulator/device execution.
- [ ] Persist player position, rotation, health, hunger, inventory, selected hotbar slot, game rules, and world time.
- [x] Implement manifest-first saved-world validation, legacy import only when the manifest is absent, corrupt-manifest no-fallback behavior, and metadata/chunk migrations in the Rust core.
- [x] Preserve metadata v1–v3 and 64-high chunk v1 compatibility with explicit migration to metadata v4 and 256-high chunk v2.
- [ ] Integrate Android SAF/document-tree access without blocking the render thread.
- [x] Add Rust round-trip/interrupted-write/corruption/migration tests and Android JVM storage tests. [ ] Run the Android DocumentsProvider instrumentation matrix and target-device SAF recovery tests.

### Phase 1 implementation progress

- [x] `TerrainRuntime` now owns one `WorldSession` and no separate `World`; `NativeTerrainSession` exposes that same session through owner-thread accessors.
- [x] Added `TerrainRuntime::from_session` and `NativeTerrainSession::from_session` so a loaded session can be attached without cloning the authoritative world.
- [x] Generation inserts, block edits, and immutable mesh snapshots now use the same session-owned `World`.
- [x] Ordinary streaming and memory-pressure eviction remove transient mesh/streaming state only; authoritative chunks are retained up to the existing 512-chunk snapshot safety cap.
- [x] Returning to a previously visited coordinate reuses the existing session chunk and rebuilds its mesh instead of generating over player edits.
- [x] Routed legacy per-file dirty-chunk saves and save acknowledgements through `WorldSession`, while keeping the generation-manifest snapshot format intact.
- [x] Added regression coverage for session chunk reuse, edit preservation across stream eviction/re-entry, and removal of pending mesh work.
- [x] Implement manifest-first open in the Rust core with legacy import only when the manifest is absent; a corrupt manifest remains a hard recovery error.
- [x] Unified `JniWorldStorage` so one adapter implements both `WorldStorage` and `GenerationWorldStorage`; both transaction hooks use the same Java world-scoped lock. Manifest-first open wraps legacy import in that lock without nesting a second transaction.
- [x] Added immutable `WorldSaveSnapshot` capture containing a complete `WorldSnapshot`, next generation, exact chunk revisions, and a session mutation revision.
- [x] Added completion acknowledgement that rejects stale/duplicate generations, acknowledges only captured chunk revisions, and preserves dirty state when gameplay mutates the session during background persistence.
- [x] Added regression tests for post-capture edits remaining dirty through generation 1 and being persisted in generation 2, plus duplicate completion rejection.
- [x] Reused `WorldSaveQueue` inside `NativeTerrainSession` for bounded per-world coalescing, Pause/Close priority upgrades, and follow-up saves when gameplay changes during storage I/O.
- [x] Added the native save-ticket JNI handoff: immutable snapshot capture and completion acknowledgement stay on the owner thread; a separate JNI call commits the snapshot using the worker thread's own `JNIEnv` and the unified SAF adapter.
- [x] Added `WorldSaveWorker`, a bounded single-thread Android SAF executor. `NativeTerrainBridge.close()` refuses to destroy a session while save tickets remain active.
- [ ] Connect the worker to real world-list create/open and Android pause/close lifecycle, including owner-thread callback dispatch and visible save errors. The current preview still creates an ephemeral seeded world; gameplay world selection/autosave is not wired.

- Implementation commits for this increment: `29b45a5` (legacy save/acknowledgement through `WorldSession`), `509981f` (runtime session ownership), `985c455` (authoritative chunk retention), `9af7c11` (native session attachment), `2ecaea0` (borrow-safe generation dispatch), `1042851` / `fd41851` (reuse/eviction regression tests), and `f5e1708` (mesh queue removal). Manifest-first open/import commits: `4ed8ea0` (unlocked legacy loader seam), `37e74b6` (manifest-first `WorldSession::open`), `4b0dc7c` (public error export), and `efddfaf` / `d250346` (manifest precedence, legacy import, corrupt-manifest regression tests and formatting).
- Validation: run `47856311145` on `fd41851` passed Rust formatting, workspace check, Clippy, all Rust tests, Android storage JVM tests, ARMv7/x86_64 native builds, and JNI/ELF checks. Run `47857295623` on `d250346` passed Rust formatting, workspace check, Clippy, all Rust tests (68 engine, 28 renderer, 196 world), Android storage JVM tests, ARMv7/x86_64 native builds, and JNI/ELF checks. Run `47857692910` on `3199937` passed Rust formatting, workspace check, Clippy, all Rust tests, Android storage JVM tests, ARMv7/x86_64 native builds, and JNI/ELF checks. APK packaging has remained skipped.
- Async-save capture/ack implementation commits: `568a92a` (immutable snapshot payload and mutation revision), `9df52ec` (background-save race and stale-ack tests), `eda61ce` (public export), `73c4883` (formatting), and `b988104` (initialize mutation revision on manifest and legacy opens). CI run `47863770654` on `b988104` passed Rust formatting, workspace check, Clippy, Rust tests, Android storage JVM tests, Android ARMv7/x86_64 native builds, and JNI/ELF checks. Android smoke APK packaging was skipped; no APK was built.
- Native save scheduling/worker commits: `751dc47` / `9b6adba` (NativeTerrainSession queue and race/follow-up test), `8be8f87` (ticket export), `01a968c` (worker-thread SAF commit adapter), `f3690c0` / `aee777c` / `5ce1ad1` (JNI ticket lifecycle and lifetime/format fixes), `1e7201b` (owner-thread Java ticket tracking and close guard), and `84f1eb1` (bounded single-thread SAF worker). CI run `47865436543` on `5ce1ad1` passed Rust formatting, workspace check, Clippy, Rust tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF checks. APK packaging was skipped; the worker is not yet connected to the world-list/pause UI.
## Phase 2 — Playable runtime loop and interaction

- [x] Persist bounded first-person yaw/pitch in player-state v3 and world-metadata v4; normalize yaw, clamp pitch, and make horizontal movement relative to yaw.
- [x] Preserve player-state v1/v2 and world-metadata v1/v2/v3 decoding with zero-angle migration defaults.
- [x] Expose persisted player pose, yaw-relative movement, and view-rotation updates through NativeTerrainSession and the owner-thread JNI bridge.
- [x] Add a storage-backed JNI constructor that opens the committed manifest/legacy save through Rust or creates an empty Rust session only when no save metadata exists; corrupt existing saves fail closed.
- [ ] Connect the Android world catalogue/create/open/resume flow and renderer to the storage-backed native session; wire autosave, pause, close, and reopen before claiming gameplay persistence.
- [ ] Connect Android touch-look input and camera matrices to the Rust-owned player rotation; integrate the bridge into the actual gameplay surface.
- [ ] Replace eager full-snapshot chunk residency with manifest-backed chunk paging/carry-forward before expanding beyond the current 512-chunk save ceiling; unloading a clean chunk must not remove it from the committed world.

- [ ] Establish a deterministic fixed-step simulation loop separated from rendering.
- [ ] Connect Android lifecycle pause/resume, surface recreation, and app backgrounding to the Rust runtime safely.
- [ ] Complete camera orientation, movement input, touch controls, and configurable sensitivity.
- [x] Implement Rust player collision, gravity, jumping, and bounded sub-step movement against loaded chunks. [ ] Add terrain-aware spawn resolution and streamed-chunk collision handoff.
- [x] Implement Rust 3D DDA block targeting with a five-block reach; Android camera/input integration remains pending.
- [x] Implement Rust session-owned block breaking/placement, game-mode/inventory checks, player-AABB placement protection, and dirty-state propagation.
- [ ] Connect block drops and pickup collection to player inventory.
- [ ] Add a functional in-game HUD and pause/menu flow; launch directly into game/world selection, not a launcher workflow.
- [ ] Add end-to-end tests for create world → enter world → edit blocks → save → exit → reload.

## Phase 3 — World streaming, terrain, and rendering completion

- [x] Expand chunks from 16×64×16 to 16×256×16, bump the chunk codec to v2, preserve v1 saves by padding the new upper 192 layers with air, and use 16-bit GPU Y coordinates so the top face at Y=256 is representable.
- [x] Version the terrain generator as algorithm v3, raise the default surface profile, and retain metadata compatibility with algorithm versions 1 and 2.

- [ ] Finish chunk lifecycle: request, generate, mesh, upload, visibility, unload, and persistence.
- [ ] Ensure asynchronous workers cannot publish stale results after world changes or chunk unloads.
- [ ] Add bounded queues, cancellation, backpressure, and memory budgets.
- [ ] Complete frustum/visibility culling and distance-based chunk scheduling.
- [ ] Add block-face/occlusion-aware meshing and correct material/texture atlas indexing.
- [ ] Implement lighting data and propagation suitable for the selected renderer.
- [ ] Implement water and transparent geometry ordering without breaking opaque rendering.
- [ ] Expand terrain generation: varied surface forms, caves, ores, trees, vegetation, and structures.
- [ ] Add biome definitions, biome blending, climate/height parameters, and biome-aware generation.
- [ ] Version and test deterministic world generation so saved worlds remain stable across updates.
- [ ] Profile CPU, GPU, memory, frame pacing, chunk generation, and world-load latency on constrained ARMv7 devices.

## Phase 4 — Core game data and content systems

- [ ] Establish data-driven registries for blocks, items, tools, materials, entities, recipes, and sounds.
- [ ] Define stable namespaced identifiers and save-safe numeric/runtime mappings.
- [ ] Implement block properties: hardness, tool requirements, collision, transparency, light, drops, and placement behavior.
- [ ] Implement item stacks, stack limits, durability, tool tiers, and item metadata.
- [ ] Complete inventory transfer, split/merge, drag/drop, hotbar selection, containers, and chest storage.
- [ ] Implement recipe matching and crafting grid behavior.
- [ ] Add furnace/smelting, fuel, processing time, and output handling.
- [ ] Add drops, pickup behavior, food values, hunger, healing, and status effects.
- [ ] Populate a coherent original content set with recipes and progression; expand systematically toward broad Minecraft-like coverage without copying protected assets.
- [ ] Add data validation and tests for every registry and content definition.

## Phase 5 — Game modes, difficulty, and player rules

- [ ] Integrate Survival end to end: health, hunger, damage, death, drops, and respawn.
- [ ] Integrate Creative: flight, block/item access, instant block interaction, and appropriate damage rules.
- [ ] Integrate Adventure/Spectator only after their gameplay contracts are specified and tested.
- [ ] Implement difficulty settings and their effects on damage, hostile spawning, hunger, and recovery.
- [ ] Complete Hardcore as a world-level rule: locked difficulty policy, death state, and prevention of ordinary respawn/re-entry according to the defined design.
- [ ] Persist mode, difficulty, and Hardcore state and test reload/edge cases.
- [ ] Build functional settings and world-creation screens for these choices.

## Phase 6 — Entities, AI, combat, and world simulation

- [ ] Define entity IDs, components, serialization, ticking, and spatial queries.
- [ ] Implement navigation/collision foundations for entities.
- [ ] Add passive animals, behaviors, breeding/food interactions, and drops.
- [ ] Add hostile mobs, perception, pathfinding, attack behaviors, and difficulty scaling.
- [ ] Implement player/entity combat, invulnerability windows, armor, tools, and damage sources.
- [ ] Add day/night cycle, sky and ambient changes, spawning rules, and despawn rules.
- [ ] Add projectiles and other entity systems only after core combat and entity lifecycle are stable.
- [ ] Test entity persistence, chunk boundaries, unload/reload, and deterministic behavior where required.

## Phase 7 — Built-in gameplay systems and Minecraft-like content parity

- [ ] Expand the native Rust block/item registries with stable IDs, properties, textures/material keys, drops, hardness, tool requirements, and placement rules.
- [ ] Implement tools, durability, armor/equipment, weapon/combat item behavior, and material progression as built-in systems.
- [ ] Expand shaped/shapeless recipes, crafting tables, furnaces, fuel, smelting, storage blocks, and container persistence.
- [ ] Implement farming, crops, plant growth, animal products, breeding, and food progression.
- [ ] Implement redstone-like signals, switches, wiring, mechanisms, and automation as native simulation systems where included in the agreed feature scope.
- [ ] Implement built-in structures, biomes, caves, ores, dimensions, and world-generation features with deterministic versioned generation.
- [ ] Implement built-in entities, AI, combat, drops, status effects, day/night, and world events.
- [ ] Store all built-in content definitions and behavior data in Rustoria-owned versioned registries; no external mod manifests, loaders, plugin runtime, or mod profiles.

## Phase 8 — Android product integration and UI

- [ ] Keep platform glue minimal and route game logic through Rust/JNI.
- [ ] Complete Android surface, input, lifecycle, storage, permissions, and audio integration.
- [ ] Build original Rustoria menus: title, world list/create, settings, pause, inventory, crafting, and built-in content catalogues.
- [ ] Implement touch HUD, hotbar, buttons, gestures, and configurable layouts.
- [ ] Add localization foundations, accessibility sizing, and UI scaling.
- [ ] Add audio engine integration, music/SFX controls, and focus/lifecycle handling.
- [ ] Verify app identity, icon, package metadata, permissions, attribution, and data preservation across updates.

## Phase 9 — Performance, compatibility, and reliability

- [ ] Set explicit CPU, RAM, GPU, storage, and frame-time budgets for ARMv7.
- [ ] Profile and optimize allocations, chunk generation, meshing, texture uploads, draw calls, and synchronization.
- [ ] Avoid blocking disk/network operations on render or simulation threads.
- [ ] Test low-memory behavior, thermal/performance degradation, app pause/resume, and long sessions.
- [ ] Test world sizes, chunk boundaries, save growth, and recovery after process termination.
- [ ] Run Rust formatting, workspace checks, Clippy, unit/integration tests, Android JVM tests, ARMv7 and x86_64 native builds, JNI/ELF export checks, and storage tests.
- [ ] Run device smoke tests on real Android hardware, prioritizing ARMv7.
- [ ] Fix all release-blocking failures before APK packaging.

## Phase 10 — Release readiness

- [ ] Confirm all core gameplay paths work without debug-only shortcuts.
- [ ] Confirm fresh install, upgrade install, data preservation, world migration, and uninstall/reinstall expectations.
- [ ] Confirm built-in content registry validation, save migration, and world safety.
- [ ] Audit licenses, notices, original assets, and third-party dependencies.
- [ ] Produce release build artifacts only after the full validation batch passes.
- [ ] Publish release notes listing implemented features and known limitations accurately.

## Current execution pointer

**Verified checkpoint (2026-12-08):** The current branch includes the SAF-backed world catalogue/create/open flow, storage-backed native session construction, background snapshot worker, periodic autosave plus pause/close save requests, first-person yaw/pitch, fixed-step Rust movement, simultaneous move/look touch input, and the 256-block chunk/mesh format. The Android renderer still contains platform-bound GLES and touch-event forwarding code; the Rust-only migration is not complete.

**Validation evidence:** GitHub Actions run [48014392880](https://github.com/ReMahmoud98/Rustoria/actions/runs/48014392880) passed formatting, workspace check, Clippy, Rust tests, Android JVM tests, compilation of Android DocumentsProvider instrumentation sources, ARMv7/x86_64 native builds, and JNI/ELF export checks. The APK job was skipped. Instrumentation was compiled, not executed; no physical-device gameplay, SAF, GLES, frame-time, memory, or thermal acceptance is established.

**Next implementation batch (do not package APK or run the final comprehensive suite mid-batch):**
1. Connect the existing Rust `WorldSession` targeting/break/place, selected-hotbar, inventory and crafting APIs through `NativeTerrainSession` and the minimal JNI bridge; do not reimplement game rules in Java.
2. Add Rust-owned HUD/menu state and action contracts, then make Android forward pointer/key events only. Build the gameplay HUD, target feedback, hotbar/inventory interaction, and pause/resume menu against the authoritative session.
3. Complete terrain-aware spawn resolution and safe collision handoff at streamed chunk boundaries; do not treat a preview-ready chunk as proof of a valid spawn.
4. Connect block edits and inventory changes to the existing save-ticket/autosave lifecycle; preserve revision-safe acknowledgement and fail-closed recovery.
5. Audit all touched JNI ownership, thread, bounds, and lifecycle paths; update this checklist and the architecture/worklist docs with exact source changes.
6. At the batch boundary, run the full agreed validation once: Rust fmt/check/Clippy/tests, Android JVM and DocumentsProvider instrumentation, ARMv7/x86_64 native/JNI checks, then device acceptance. APK packaging remains a separate step and is not implied by passing CI.

**Non-negotiable product direction:** Rust owns all game rules, simulation, world/session decisions, UI state, input mapping, inventory, content registries, and rendering policy. Android Java/Kotlin is transitional platform glue only (entry/lifecycle, SAF picker/URI operations, JNI transport, and GLES calls requiring the Android context). No external ModLoader, plugin runtime, Java mod compatibility, or downloadable mod installation system. Features previously imagined as mods belong in the built-in Rust game systems.

Do not create a second authoritative `World`, discard either persistence format, weaken storage validation, delete existing world data, or package an APK before the implementation batch and final validation gates are complete.

## Latest implementation batch — 256-block vertical world expansion

- Expanded runtime chunks to 16×256×16 while retaining v1 chunk decoding. Legacy chunks are padded with air above Y=63 and only upgrade to v2 bytes when saved.
- Updated filesystem and Android SAF size bounds for both 32,786-byte v1 chunks and 131,090-byte v2 chunks.
- Bumped the terrain algorithm marker to v3 while continuing to accept saved metadata using algorithm versions 1 and 2.
- Updated greedy meshing and the packed GLES transfer from six-byte u8 XYZ/RGB records to ten-byte aligned u16 XYZ/RGB records. The 16-bit Y coordinate preserves the top boundary at Y=256; Java remains a context-bound GLES adapter.
- Added regression tests for legacy chunk migration, legacy filesystem reads, old metadata versions, and the top-face coordinate. Tests are not being run as a manual batch yet; CI may run automatically on pushes. No APK was packaged.

## Latest implementation batch — first-person view-state foundation

- Added persistent yaw/pitch in millidegrees to `PlayerState` v3 and bumped the enclosing world metadata record to v4. Yaw is normalized, pitch is clamped to ±89.9°, and player horizontal movement now follows yaw.
- Kept player-state v1/v2 and world metadata v1/v2/v3 readers; older saves receive a zero-angle view and are upgraded only on their next successful save.
- Raised the Android SAF metadata upper bound while retaining Rust-side exact format validation.
- Added regression coverage for rotation normalization, invalid angles, yaw-relative movement, view-direction conventions, v2 player migration, and v3 metadata migration.
- Fixed the desktop filesystem adapter to accept all supported legacy metadata lengths on read while requiring the current encoded length on write. Tests have intentionally not been run yet; the full batch validation is deferred until the implementation batch is complete. No APK has been packaged.
- [x] Expose player pose, yaw-relative movement, and persisted view rotation through `NativeTerrainSession` and the owner-thread JNI bridge; add CI checks for the JNI exports.
- Next: implement the actual session-backed gameplay surface, connect touch-look/camera matrices and fixed-step input to this bridge, and add SAF-backed world creation/open/resume with lifecycle-safe save completion.


## Latest validation checkpoint — 2026-12-07

- Validated implementation commit: `235497b8a807ad3fbec62ac177e5535006ff8506`; later commits in this batch only reconcile project documentation and do not change source code.
- GitHub Actions run [47877318249](https://github.com/ReMahmoud98/Rustoria/actions/runs/47877318249) passed on this exact code revision: Rust formatting/workspace checks/Clippy and all Rust tests (71 engine, 29 renderer, 209 world), Android JVM unit tests, and ARMv7 + x86_64 native ABI/JNI checks.
- Android ARMv7 smoke APK packaging was explicitly skipped. No APK was packaged or installed. Android DocumentsProvider instrumentation and target-device gameplay/SAF validation remain pending.
- The run immediately before this success exposed and led to fixes for legacy vertex-length assertions, terrain-edit fixtures that accidentally targeted already-generated stone after the surface moved to Y≈64, and a hard-coded 64-high chunk-memory expectation. These are now covered by the passing run.
- The 256-high chunk codec, renderer transfer, Rust tests, Android Java compilation/unit tests, and ARMv7/x86_64 native compilation are validated by CI. Do not interpret this as a playable-game or device-GLES acceptance result.


## Latest implementation batch — fail-closed SAF world-session initialization (2026-12-08)

- Added portable `WorldSession::open_or_create`: it opens the committed manifest first, imports a legacy world only when legacy metadata exists, and creates a new in-memory session only when no manifest, metadata, or legacy chunk files exist.
- Existing corrupt manifests, corrupt legacy metadata, and orphaned legacy chunk files fail closed. The method never treats damaged or partial world data as a fresh empty world and never overwrites the source files.
- Added the Android JNI adapter entry point and Java `NativeTerrainBridge(WorldDocumentStorage, seed)` constructor. The Rust session is now attachable to the existing terrain runtime without creating a second authoritative `World`.
- Added Rust regression coverage for empty-folder initialization, committed-world reopen (the stored seed wins over a new seed), legacy import, corrupt manifest/metadata, orphaned chunks, and native-runtime attachment.
- Added the new JNI method to both CI symbol-verification lists.
- Validation: GitHub Actions run [48010829630](https://github.com/ReMahmoud98/Rustoria/actions/runs/48010829630) passed Rust formatting, workspace check, Clippy, all Rust tests (215 passed), Android JVM unit tests, and ARMv7 + x86_64 native builds/JNI export checks. APK packaging was skipped; no APK was built.
- Remaining acceptance work: connect the constructor to world selection and the actual gameplay renderer, then integrate autosave/pause/close and test SAF on emulator and the target ARMv7 device. This batch does not claim that the app is playable yet.


## Latest implementation batch — SAF world catalogue and session-backed renderer handoff (2026-12-08)

- Added `WorldCatalogue` to enumerate only valid world-folder IDs beneath the selected shared-storage `Rustoria/Worlds` directory. New IDs are generated independently; world folder creation remains owned by `WorldDocumentStorage`.
- Added `WorldPickerActivity` with asynchronous SAF enumeration, create-new-world, and open-existing-world actions; registered it in the manifest and connected the home-screen world entry.
- Updated the GLES activity to require a selected world URI/ID and construct `WorldDocumentStorage` plus `NativeTerrainBridge(storage, seed)` on a dedicated background executor. The renderer adopts the prepared bridge on its GL thread; it no longer silently falls back to a seed-only throwaway world.
- Kept the Rust native session alive across EGL pause/resume while releasing context-owned GPU residency and allowing Rust to re-offer meshes after context recreation.
- Connected bounded `WorldSaveWorker` snapshot commits to 60-second autosave requests, pause snapshots, and final close snapshots. Worker completion is posted back to the GL owner thread before completing native save tickets; session close is deferred while a save ticket remains active.
- Java remains Android platform glue (SAF, activity lifecycle, GLES context and JNI ownership); world/session state and persistence decisions remain in Rust. No ModLoader or external mod runtime was added.
- Not yet complete: Rust-owned yaw/pitch camera updates, fixed-step touch movement/jump, HUD/pause UI, full world display names/rename/delete, provider instrumentation on emulator, and target ARMv7 end-to-end gameplay/save/reopen verification.
- Validation status at the time of this documentation update: GitHub Actions for the source batch is pending. No APK was packaged.


## Latest implementation batch — Rust-owned first-person controls and final-save retry (2026-12-08)

- Added a left-side virtual movement pad and tap-to-jump gesture; the right side remains dedicated to look control. Input is clamped before crossing JNI.
- Added an accumulator-based 60 Hz player simulation step, separate from the 30 Hz terrain scheduler and display-paced rendering. Movement calls the existing Rust player physics API.
- Touch-look now updates the persisted Rust yaw/pitch through `setPlayerViewRotation`; the camera reads the same session's player pose and view direction convention rather than rotating the terrain model in Java.
- Terrain streaming now follows the player's chunk coordinates. Initial gravity/movement waits until the spawn chunk mesh is uploaded, avoiding early physics against an empty world. Full terrain-aware spawn-height resolution remains open.
- Changed the first-person mesh/camera vertical scale to match horizontal block scale, preserving cubic block proportions.
- Hardened close handling: the final immutable snapshot is retried up to three times, and the native session is not destroyed while an accepted save ticket remains outstanding. A successful save is followed by another clean/dirty check so edits made during the write are not silently skipped.
- If the final snapshot cannot be captured on the owner thread, the renderer now logs the failure and releases the native session while leaving the last committed manifest untouched; it does not strand the GL-owned handle.
- CI run [48012724805](https://github.com/ReMahmoud98/Rustoria/actions/runs/48012724805) passed Rust formatting/workspace/Clippy/tests, Android JVM unit tests, ARMv7 + x86_64 native builds, and JNI/ELF checks for the first-person controls. Run [48013028200](https://github.com/ReMahmoud98/Rustoria/actions/runs/48013028200) passed the spawn-terrain gate; run [48013188815](https://github.com/ReMahmoud98/Rustoria/actions/runs/48013188815) passed the cubic-scale correction. The final-save retry change passed run [48013320674](https://github.com/ReMahmoud98/Rustoria/actions/runs/48013320674) on commit `3a9d0d0`.
- Added simultaneous multi-touch: one pointer drives movement while a second controls look; a dedicated jump control no longer requires interrupting movement.
- Added `WorldCatalogueInstrumentedTest` for sorted valid world-folder enumeration, generated-ID validity/uniqueness, unsupported tree rejection, and fail-closed permission revocation.
- Extended the ordinary no-APK CI job to compile Android instrumentation Java sources. This catches test-source compilation errors but does not execute the instrumentation suite or assemble an APK.
- GitHub Actions run [48014847429](https://github.com/ReMahmoud98/Rustoria/actions/runs/48014847429) passed on commit `dcb5daed99b3c74f1525b70d90e4c642911b5e0b`: Rust formatting/workspace/Clippy/tests, Android JVM tests, compilation of the expanded DocumentsProvider instrumentation sources, and ARMv7 + x86_64 native/JNI checks. The ARMv7 smoke APK job was skipped. This verifies instrumentation source compilation only; it does not mean the provider tests ran. An earlier compile attempt in run `48014687971` was blocked by Maven Central HTTP 429 rate limiting; the later run succeeded.
- APK packaging remained skipped. No APK was built. Emulator DocumentsProvider instrumentation and target-device gameplay/save/reopen acceptance remain mandatory.


## Latest implementation batch — Rust-owned GLES terrain shaders (2026-12-08)

- [x] Added `crates/renderer/src/shaders.rs` with the terrain vertex and fragment shader sources and a checked stable shader-kind lookup.
- [x] Registered the shader module in the renderer crate and added a regression test for required GLES attributes, uniforms, outputs, and unknown shader kinds.
- [x] Exposed shader-source retrieval through `NativeTerrainBridge_nativeShaderSource`; invalid kinds and JNI string-allocation failures return null.
- [x] Removed embedded terrain shader source strings from `GlesPreviewActivity.java`; Android now requests Rust-owned shader text and retains only GLES context-bound compilation/link calls.
- [x] Added the JNI export to both ARMv7 and x86_64 CI symbol-verification lists.
- Validation is pending for this batch; the push workflow must pass Rust formatting, workspace check, Clippy, tests, Android JVM/instrumentation-source compilation, and ARMv7/x86_64 native/JNI checks. No APK packaging or device validation was performed.
- Implementation commits: `3bb7d1b` (shader module), `2f5a294` (module registration), `ebdab4c` (JNI export), `1dade43` (bridge declaration), `773e2d6` (Android shader source removal), `0a03cd6` (CI export guard).
- Next exact task: move GLES shader/program/buffer resource policy, vertex attribute setup, mesh uploads/replacements/deletions, target outline generation, and draw submission behind a Rust renderer API invoked on the Android-owned GL thread. Keep Java responsible only for creating/managing the Android surface/context and forwarding platform callbacks. Preserve existing GPU byte limits, retry/acknowledgement semantics, and context-loss behavior.


## Rust-only language policy — 2026-12-08

- [x] Added binding project-wide rule: all feasible game/application logic and project-owned tooling must be Rust; no new non-Rust application logic.
- [x] Documented the narrow unavoidable Android boundary (manifest/resources/build declarations and minimal OS callback/SAF/GL glue only).
- [ ] Audit all remaining 12 Java source files and migrate all non-platform behavior to Rust before deleting obsolete adapters.
- [ ] Evaluate a Rust-owned Android entry point/runtime against lifecycle, storage, GLES2, and supported Android API requirements.
- Policy: `docs/RUST_ONLY_IMPLEMENTATION_POLICY.md`.


## Mainline implementation batch — Rust-owned world ID validation (2026-12-08)

- [x] Added the canonical world-folder identifier validator to `crates/engine/src/world_catalogue.rs` with tests for accepted names, maximum length, path separators, punctuation, whitespace, and non-ASCII input.
- [x] Replaced `WorldCatalogue.java`'s duplicated regular expression with the Rust JNI validator.
- [x] Added the JNI declaration and ARMv7/x86_64 export guards.
- [ ] Run the push CI checks and address any failures before taking the next migration step.
- SAF document-provider traversal remains platform glue; catalogue filtering policy now belongs to Rust.


## Mainline detailed audit — 2026-12-08

- [x] Reviewed the Rust workspace, Android source boundaries, build/CI configuration, persistence protocol, gameplay session, renderer, and current product documents.
- [x] Fixed Android SAF rejection of generation player files by adding the missing 4,096-byte maximum and JVM regression tests.
- [x] Added a gameplay mutation revision so paused inventory/crafting changes during an in-flight save request a follow-up commit even when the simulation tick does not advance.
- [x] Aligned stable chunk and aggregate snapshot limits with the authoritative world transaction and Android SAF bounds.
- [x] Moved world ID creation into Rust and guarded its JNI export on ARMv7/x86_64.
- [x] Preflight legacy world chunk count against the mobile 96-chunk runtime budget before loading it.
- [ ] Implement safe generation garbage collection with pinned-manifest/active-reader guarantees.
- [x] Migrate Java atomic replacement/recovery/rollback policy and logical file-name/size policy into Rust; Java now calls Rust and executes primitive SAF operations only.
- [ ] Continue the Rust-owned UI/render migration; `GlesPreviewActivity.java` remains a mixed platform/renderer file.
- [ ] Run the opt-in connected Android instrumentation job and physical ARMv7 device acceptance.

Detailed findings and remaining risks: `docs/MAINLINE_AUDIT_2026-12-08.md`.


## Rust-owned catalogue policy — 2026-12-08

- [x] Moved world catalogue filtering, sorting, duplicate detection and the 4,096-entry provider bound into Rust; Android only enumerates SAF directories and forwards names.
- [x] Added JNI export checks for catalogue sorting and maximum-entry policy on ARMv7/x86_64.
- [x] Replaced the world picker’s unbounded refresh executor with a bounded queue.
- [ ] Continue removing remaining Java-owned UI/input/render/storage policy.


## Rust-owned storage policy — 2026-12-08

- [x] Moved world manifest/metadata/chunk/player logical filename validation and min/max file-size bounds into `crates/world/src/storage_policy.rs`.
- [x] Connected Android SAF read/write checks through JNI and added Rust boundary tests plus JVM packed-bound decoding tests.
- [ ] Move legacy chunk coordinate parsing and provider listing cap from Java into Rust.


- [x] Moved legacy chunk filename parsing, signed-coordinate validation, sorting, duplicate detection and listing bounds into Rust; Android SAF now only enumerates and forwards bounded candidate names.


## Safe generation cleanup — 2026-12-08

- [x] Added bounded Rust generation cleanup planning with current/previous generation retention and malformed-name rejection.
- [x] Wired best-effort cleanup after successful manifest publication through Android SAF; added Rust tests and SAF integration coverage.
- [ ] Run the opt-in emulator workflow to execute the SAF cleanup integration test.

- [x] Cleanup reads and validates the committed manifest under the shared SAF lock; generation snapshot readers hold that lock for the full read, avoiding stale-writer cleanup races and active-reader deletion.


- [x] Ported atomic replacement/recovery/rollback to Rust and deleted the Java coordinator and its JVM policy tests after adding equivalent Rust fault-injection tests.
- [x] Preserve actual SAF document URI handles across JNI rename/rollback operations; CI run `48079282217` passed Rust, JVM, instrumentation-source compilation and Android ABI/JNI checks.
- [ ] Execute opt-in DocumentsProvider emulator tests and APK smoke test before claiming runtime provider behavior is verified.


## Latest implementation batch — Rust-owned target-outline geometry (2026-12-08)

- [x] Added renderer-owned outline geometry generation with validated world-height bounds and negative-coordinate-safe chunk mapping.
- [x] Added a JNI direct-buffer bridge and migrated Java to upload Rust-generated outline vertices on the GLES context thread.
- [x] Removed Java corner/edge geometry tables and Java-side outline packing.
- [x] Added Rust tests for packed vertex layout, negative coordinates, the Y=256 upper edge, and invalid heights.
- [x] Validation passed in GitHub Actions run [48083228581](https://github.com/ReMahmoud98/Rustoria/actions/runs/48083228581): formatting, workspace check, Clippy, Rust tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks. APK packaging was skipped; emulator instrumentation and physical-device GLES validation remain pending.
- [ ] Continue migrating GPU buffer residency/accounting, upload/replacement/retirement policy, and renderer draw policy into Rust while leaving actual GLES API calls on the Android-owned context thread.


## Latest implementation batch — Rust-owned GPU and draw policy (2026-12-08)

- [x] Added the Rust GPU residency ledger and moved budget enforcement, upload reservations, replacement retirement, LRU selection, and context-reset accounting out of Java.
- [x] Made replacement retirement atomic with the Rust upload commit; failed GLES deletions remain charged until retry succeeds.
- [x] Added allocation-free Rust draw-command planning and moved frustum visibility decisions out of the Java draw loop.
- [x] Removed the old sphere-culling JNI path; Java now submits bounded draw candidates and executes Rust-produced commands.
- [x] Added a canonical Rust packed-vertex format and routed terrain/outline packing plus Android GLES attribute layout through Rust-owned constants.
- [x] CI run [48091054471](https://github.com/ReMahmoud98/Rustoria/actions/runs/48091054471) passed formatting, workspace, Clippy, Rust tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks.
- [ ] Run opt-in APK packaging and connected Android instrumentation; perform physical ARMv7 install/launch and GLES lifecycle validation.
- [ ] Continue migrating shader/program contract data and HUD/inventory/crafting/pause UI policy into Rust.

Renderer ownership details: `docs/RENDERER_OWNERSHIP.md`.


## Renderer migration — Rust-owned GLES program and buffer operations (2026-12-08)

- [x] Move terrain shader compilation/linking, program interface lookup, and program deletion into Rust.
- [x] Move array-buffer generation/allocation, packed mesh uploads, outline subdata updates, buffer deletion, and bounded GL error draining into Rust.
- [x] Remove corresponding Java GLES resource calls; Java now retains opaque names and forwards direct buffers to Rust.
- [x] CI run [48094434934](https://github.com/ReMahmoud98/Rustoria/actions/runs/48094434934) passed Rust format/check/Clippy/tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 builds, and JNI/ELF checks.
- [x] Move per-frame GL buffer binding, vertex attribute setup, and draw submission behind Rust renderer entry points.
- [ ] Run opt-in APK/emulator instrumentation and physical ARMv7 GLES lifecycle acceptance.


## Renderer execution follow-up — Rust-owned GLES draw path (2026-12-08)

- [x] Moved per-frame terrain program binding, MVP/chunk uniforms, packed vertex attribute setup, chunk draw submission, and target-outline buffer update/draw into `crates/renderer/src/gles.rs::draw_terrain_commands`.
- [x] Android forwards the Rust-planned command buffer, current matrix, opaque GLES names, and optional target block; it no longer makes per-frame visibility or vertex-layout decisions.
- [x] Removed the obsolete Java target-outline packing JNI declaration/export and its CI symbol guard.
- [ ] Re-run CI on the corrected latest `main` head. The preceding run failed at rustfmt; the follow-up formatting corrections have not yet received a successful CI result.
- [ ] Execute opt-in APK/emulator instrumentation and physical ARMv7 GLES lifecycle acceptance.
- [ ] Continue Rust-owned HUD/inventory/crafting/pause presentation and touch gesture policy; existing gameplay HUD state, inventory/crafting rules, and touch-to-game-input mapping already live in `crates/gameplay`.


## JNI draw bridge correction — 2026-12-08

- [x] Removed an invalid second `JFloatArray::from_raw` conversion in `nativeDrawTerrain`; its parameter is already the safe JNI wrapper type `JFloatArray`. The neighboring `nativeBuildDrawCommands` and `nativeCameraMatrix` parameters are raw JNI array pointers and correctly retain their conversions.
- [x] Corrected rustfmt layout in the draw JNI bridge and GLES draw executor.
- [ ] Re-run Android ARMv7/x86_64 native builds and the complete Rust CI on the current `main` head. The prior run [48095620734](https://github.com/ReMahmoud98/Rustoria/actions/runs/48095620734) failed before these corrections: the engine build reported E0308 at the duplicate wrapper conversion; its JVM unit-test job passed. No passing result is claimed for the corrected code yet.


## Shader interface policy follow-up — 2026-12-08

- [x] Centralize terrain attribute/uniform names and fixed attribute locations in `crates/renderer/src/shaders.rs`; GLES program linking consumes the shared constants.
- [x] Move target-outline line-width policy into the Rust renderer shader/draw contract and cover the interface with unit tests.
- [ ] Confirm CI on the latest shader-contract commits.
- [ ] Continue HUD/inventory/crafting/pause UI policy and Android touch gesture policy migration, reusing existing gameplay state and input mapping.


## Shader contract CI correction — 2026-12-08

- [x] Corrected a Clippy `assertions_on_constants` failure in the new shader contract test by routing value checks through test helpers.
- [ ] Confirm the complete CI run for the corrected source commit `eb0778333c422ebc8ba680caaab13909f3d8a62a`; the immediately preceding run [48096502710](https://github.com/ReMahmoud98/Rustoria/actions/runs/48096502710) failed Clippy on the constant assertion before this correction.


## Touch policy follow-up — 2026-12-08

- [x] Remove Android-side look sensitivity multiplication; forward raw pointer deltas.
- [x] Keep equivalent default sensitivity and invalid-value fallback in Rust `TouchSettings`; cover the mapped value with a regression test.
- [ ] Move remaining gesture thresholds/zone geometry into Rust policy while retaining Android pointer capture and density conversion.
- [ ] Confirm CI after the shader and touch policy changes.


## GLES frame and touch gesture policy — 2026-12-08

- [x] Move clear-color/depth-test initialization, viewport setup, and per-frame color/depth clearing into Rust GLES functions.
- [x] Keep Android GLSurfaceView/EGL lifecycle callbacks as thin calls into Rust.
- [x] Move movement-zone ratio, touch radius, and tap-jump threshold into `TouchGesturePolicy` in Rust; Android obtains them through JNI.
- [x] Remove Android-side look sensitivity multiplier and forward raw look deltas.
- [ ] Confirm CI for the latest JNI and Android touch-policy bridge changes.
- [ ] Continue migrating HUD layout/visibility and inventory/crafting/pause presentation policy while retaining native Android view rendering.


## HUD visibility policy — 2026-12-08

- [x] Move crosshair/hotbar visibility decisions into Rust `HudState` overlay transitions.
- [x] Export stable pause/inventory/crosshair/hotbar flags in the existing gameplay snapshot.
- [x] Make Android apply Rust visibility flags without duplicating overlay policy.
- [ ] Continue moving UI layout/action descriptors into Rust while keeping Android native view rendering.
- [ ] Confirm CI for the latest HUD snapshot changes.


## Renderer migration — complete Java GLES call removal (2026-12-08)

- [x] Move shader/program compilation, linking, interface lookup, and deletion to Rust.
- [x] Move array-buffer allocation, upload, outline subdata, and deletion to Rust.
- [x] Move draw command execution, vertex attribute setup, uniforms, and target-outline rendering to Rust.
- [x] Move clear color/depth initialization, viewport updates, and frame clearing to Rust.
- [x] Remove all `GLES20` references from `GlesPreviewActivity.java`; Java retains Android/EGL lifecycle and JNI forwarding only.
- [x] CI run [48097278533](https://github.com/ReMahmoud98/Rustoria/actions/runs/48097278533) passed formatting, workspace, Clippy, Rust tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks.
- [ ] Package APK and run emulator/device GLES context creation, frame rendering, pause/resume, and context-loss recovery tests.


## Gameplay UI dimensions — 2026-12-08

- [x] Expose Rust hotbar, inventory, crafting-slot, and crafting-column limits through JNI.
- [x] Make Android allocate and iterate native UI views using Rust-owned limits.
- [x] Add the new JNI symbol to the ARMv7/x86_64 export guard.
- [ ] Confirm CI for the latest UI-dimension and HUD visibility changes.
- [ ] Continue moving HUD control action/layout policy into Rust.


## Input migration — Rust multi-pointer gesture ownership (2026-12-08)

- [x] Added Rust multi-pointer gesture state and Android action-code mapping.
- [x] Moved movement/look pointer selection, movement-zone thresholds, joystick normalization, tap-vs-drag detection, and gesture cancellation from Java into `rustoria_gameplay::controls`.
- [x] NativeTerrainSession owns the gesture tracker; JNI accepts bounded raw pointer samples through a reusable direct buffer.
- [x] Made tap-to-jump a one-frame pulse and added four Rust regression tests.
- [x] Removed the old Java touch-policy JNI array and Java pointer ownership fields.
- [x] CI run [48099299475](https://github.com/ReMahmoud98/Rustoria/actions/runs/48099299475) passed Rust formatting/check/Clippy/tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks.
- [ ] Run physical-device multi-touch and pause/cancel acceptance tests.


## HUD layout policy migration — 2026-12-08

- [x] Define canonical Rust-owned dp metrics for gameplay action controls, hotbar, inventory/pause panels, and crosshair.
- [x] Expose metrics through JNI and validate the fixed-size contract in the Android bridge.
- [x] Consume Rust-owned metrics when constructing Android native HUD views; retain Android dp-to-pixel conversion and view lifecycle.
- [x] Add Rust regression coverage and JNI ABI export guards.
- [ ] Move action identifiers/labels and remaining HUD layout descriptors into Rust.
- [ ] Add Android instrumentation for HUD layout, overlay transitions, and touch hit targets across representative screen sizes.


## Rust-owned HUD action and detailed panel presentation — 2026-12-08

- [x] Define stable Rust action descriptors for jump, mine, place, pause, inventory, and resume, including action IDs and platform-neutral anchor/placement values.
- [x] Move HUD action labels and static inventory/crafting/pause/banner labels into Rust presentation data.
- [x] Expand Rust-owned layout metrics to cover crafting cells/actions, inventory rows/cells, headings, and spacing.
- [x] Build Android native action views from Rust descriptors and preserve frame requests for touch actions.
- [x] Add JNI ABI symbol guards for action descriptors and label exports.
- [ ] Add adaptive layout profiles for compact/large screens and landscape orientation.
- [ ] Add UI instrumentation for HUD layout, overlay transitions, crafting actions, and touch hit targets.
- [ ] Run the deferred full CI and device validation after the implementation batch is complete.


## Rust-owned gameplay HUD input — 2026-12-08

- [x] Define stable Rust HUD action IDs and state for held and one-shot controls.
- [x] Route Android press/release events through JNI into the native session.
- [x] Consume held controls and overlay pulses in the authoritative Rust gameplay frame.
- [x] Remove Java-side gameplay action atomics and boolean translation.
- [x] Reset latched actions when touch/surface input is cancelled.
- [x] Guard the new JNI action-state export in the shared ABI checks.
- [ ] Run the deferred full CI and Android device input acceptance after the implementation batch is complete.


## Rust-owned inventory-to-crafting interaction — 2026-12-08

- [x] Move source stack-count lookup into the Rust content inventory.
- [x] Move first-available crafting-cell selection into the Rust gameplay session.
- [x] Keep the inventory/grid transfer transactional through the existing Rust session method.
- [x] Simplify Android interaction to forward only the source inventory slot.
- [x] Add the JNI export to the shared ARMv7/x86_64 symbol guard.
- [x] Implement inventory drag-to-move and inventory-to-specific-crafting-cell drag/drop through Rust-owned transactions; retain tap-to-swap and repeat-tap split-half.
- [ ] Run deferred CI and device interaction validation after the implementation batch.


## Inventory panel interaction expansion — 2026-12-08

- [x] Add tap-to-select and tap-to-swap using the existing Rust inventory transaction.
- [x] Add long-press to move a full inventory stack into the first available crafting cell.
- [x] Show and clear the transient selected-slot highlight as the inventory overlay changes.
- [x] Add inventory-to-inventory and inventory-to-crafting-cell drag gestures; stack counts and destination mutations remain Rust-owned.
- [ ] Run deferred CI and device acceptance for inventory and crafting interactions.


## Inventory stack splitting — 2026-12-08

- [x] Add Rust-owned split-half operation with first-empty destination selection.
- [x] Keep source/destination mutation inside the existing Rust inventory transaction.
- [x] Bind the selected-slot repeat tap to the split operation.
- [x] Guard the new JNI export in ARMv7/x86_64 symbol checks.
- [x] Add basic feedback for rejected inventory drag transfers.
- [ ] Add partial-stack drag gestures and richer split/full-inventory feedback.
- [ ] Run deferred CI and device inventory acceptance.


## HUD and inventory UI policy — validated 2026-12-08

- [x] Rust owns HUD layout metrics, action descriptors, action/static labels, item-stack text formatting, selected-slot clamping, overlay visibility flags, and crafting-output availability.
- [x] Removed Java item-label lookup and bitfield interpretation; Android applies Rust-produced labels and metadata to native views.
- [x] Rust owns HUD action latches and inventory slot mutations, including tap-select/swap, repeat-tap split-half, and long-press crafting placement.
- [x] CI run [48103243773](https://github.com/ReMahmoud98/Rustoria/actions/runs/48103243773) passed Rust formatting/check/Clippy/tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 builds, and JNI/ELF export checks.
- [x] Add Android inventory-to-inventory drag/drop dispatch; all stack movement remains a Rust `move_inventory_stack` transaction.
- [x] Add basic failure feedback when Rust rejects a drag move; repeat-tap split-half remains routed through Rust.
- [x] Extend drag/drop to target individual crafting cells and move the complete source stack using a Rust-owned count.
- [ ] Add crafting-to-inventory destination drag, partial-stack drag, and richer rejection feedback.
- [ ] Validate HUD, crafting, inventory, and multi-touch behavior on an emulator and physical Android device.

## Terrain generation v5 — 2026-12-08

- [x] Advance the current terrain algorithm version while preserving an explicit v4 compatibility version.
- [x] Add deterministic, larger overlapping cave chambers for more connected underground spaces.
- [x] Preserve v4 cave generation and legacy terrain generation behavior through version-pinned selection.
- [x] Keep biome and modern tree generation active across v4 and v5.
- [x] Add regression coverage for deterministic output and cave coverage relative to v4.
- [ ] Run deferred world-generation tests, workspace validation, and Android builds after the implementation batch.

## Terrain v5 ore veins and metadata compatibility — 2026-12-08

- [x] Generate larger seed-deterministic coal and iron veins in terrain v5.
- [x] Keep iron deposits in deeper strata and coal deposits in higher underground strata.
- [x] Preserve v4 ore placement for version-pinned worlds.
- [x] Allow world metadata to load and round-trip terrain versions 4 and 5 without changing the metadata binary layout.
- [x] Add regression coverage for terrain-version metadata round trips.
- [ ] Run the deferred world-generation and metadata tests, workspace validation, and Android builds after the implementation batch.

## Terrain v5 tree variation — 2026-12-08

- [x] Add deterministic variable oak trunk heights (4–6 blocks) and height-matched canopy layers in terrain v5.
- [x] Preserve terrain v4 trunk height, canopy geometry, and upper-world placement cutoff.
- [x] Retain biome-specific tree density and desert exclusion.
- [x] Add regression coverage for v4 compatibility and v5 height variants.
- [ ] Run deferred terrain/world tests and full Android validation after the implementation batch.

## Terrain v5 biome regions — 2026-12-08

- [x] Shape v5 biome regions with deterministic jittered centers and nearest-center ownership.
- [x] Preserve biome identity proportions and the existing biome-specific tree policy.
- [x] Keep v4 biome assignment unchanged for saved worlds pinned to terrain v4.
- [x] Add regression coverage for positive/negative coordinate selection and v4 compatibility.
- [ ] Run deferred world-generation tests, workspace validation, and Android builds after the implementation batch.

## Mining harvest requirements — 2026-12-08

- [x] Add stable-key mining harvest eligibility in the item registry.
- [x] Require pickaxes for stone and coal ore; require stone-tier pickaxe or better for iron ore.
- [x] Make bedrock unbreakable through the stable-key gameplay mining path.
- [x] Preserve transactional behavior: failed eligibility checks do not alter world blocks or inventory.
- [x] Add regression coverage for hand mining, tool tiers, and bedrock.
- [ ] Add persistent tool durability and mining wear to the player-save model.
- [ ] Add timed mining progress and block hardness feedback to the gameplay frame/report.
- [ ] Run deferred formatting, tests, CI, and Android release validation after the implementation batch.
- [x] Apply bedrock protection to stable-key, legacy embedded-world, and legacy external-world mining APIs.

## Timed mining and durable tools — 2026-12-08

- [x] Add Rust-owned block hardness and held-input mining progress for the stable-content gameplay path.
- [x] Reset mining progress on release, target block change, and disabled world input.
- [x] Apply selected tool mining speed and expose normalized progress in the gameplay frame report.
- [x] Track per-slot tool durability; preserve it through swaps and full-stack moves.
- [x] Initialize durability for inserted and crafted tools; damage tools only after successful mining and remove them at zero durability.
- [x] Persist durability in RPLY v5 / RITM v2 while retaining RPLY v4 / RITM v1 compatibility.
- [x] Expose per-slot durability to the renderer-facing gameplay report.
- [x] Connect progress and durability values to the Android HUD rendering path.
- [ ] Run deferred formatting, tests, CI, and Android release validation after the implementation batch.
- [x] Extend the Rust-to-Android gameplay frame payload with mining progress and per-slot durability.
- [x] Display selected mining progress and tool durability in the Android HUD item labels.
- [x] Prevent moving durable tools into the temporary crafting grid until that grid can preserve per-instance metadata.


## Built-in creature simulation foundation — 2026-12-08

- [x] Add platform-independent creature types for cows, sheep, and zombies.
- [x] Add monotonic runtime entity IDs, finite-position validation, and a hard 64-entity population cap.
- [x] Add deterministic passive wandering/flee behavior and hostile pursuit/attack cooldown behavior.
- [x] Apply difficulty-based hostile damage scaling and remove hostile creatures in Peaceful mode.
- [x] Add bounded fixed-step catch-up and voxel collision against the authoritative world snapshot.
- [x] Export entity manager, snapshots, spawn errors, and tick reports from the gameplay crate.
- [ ] Connect entity simulation to the native gameplay session and authoritative external world tick.
- [ ] Add natural spawn/despawn budgets, daylight behavior, entity drops, and player attack/knockback integration.
- [ ] Add entity snapshot persistence and renderer-facing interpolation/animation state.
- [ ] Defer formatting, compilation, tests, CI, and Android acceptance until the requested implementation batch is complete.


## Creature simulation session integration — 2026-12-08

- [x] Add the entity manager to authoritative gameplay sessions.
- [x] Tick creatures on both embedded-world and engine-owned external-world session paths.
- [x] Initialize loaded entity managers from the persisted world seed and saved difficulty.
- [x] Apply hostile creature damage to Rust survival health and remove hostiles in Peaceful mode.
- [x] Expose Rust session APIs for entity spawn, snapshots, difficulty, and combat damage.
- [x] Add regression tests for hostile attacks, Peaceful removal, and defeated-entity cleanup (not executed yet).
- [ ] Add bounded natural spawning, biome/light/time eligibility, and distance-based despawning.
- [ ] Add entity save snapshots, item drops, player attack targeting/knockback, and renderer interpolation.
- [ ] Defer formatting, compilation, tests, CI, and Android acceptance until the implementation batch is complete.


## Creature spawning and melee — 2026-12-08

- [x] Add deterministic passive/hostile spawn eligibility using loaded-chunk, light, difficulty, player-distance, density, and population-cap inputs.
- [x] Add distance-based creature despawning.
- [x] Add player look-ray targeting with nearest-creature selection.
- [x] Add Rust-owned melee damage and bounded knockback with immediate defeated-creature removal.
- [x] Expose spawn and attack operations through `GameSession`.
- [x] Add regression tests for natural-spawn policy, deterministic rolls, targeting, knockback, and session melee (not executed yet).
- [ ] Connect the natural-spawn API to a bounded world/chunk scheduler and actual lighting data.
- [ ] Add creature drops, death effects, persistence, animation snapshots, and renderer integration.
- [ ] Defer formatting, compilation, tests, CI, and Android acceptance until the implementation batch is complete.


## Creature-state persistence — 2026-12-08

- [x] Add a versioned endian-stable codec for bounded entity state.
- [x] Persist world seed, simulation tick, and monotonic entity ID allocation state.
- [x] Validate payload header, version, exact size, capacity, IDs, entity kinds, health, finite motion, and position bounds.
- [x] Expose entity payload encode/restore through `GameSession`.
- [x] Ensure restore is atomic and malformed payloads cannot replace the current population.
- [x] Add codec and session regression tests (not executed yet).
- [ ] Include entity payload in committed world-generation snapshots and Android save transactions.
- [ ] Persist AI timers/behavior state where continuity requirements justify it; add migration policy for future entity versions.
- [ ] Add drops, death effects, animation snapshots, and renderer integration.
- [ ] Defer formatting, compilation, tests, CI, and Android acceptance until the requested implementation batch is complete.


- [x] Add a payload checksum and reject accidental entity-state corruption before decoding records.


## Committed creature-state integration — 2026-12-08

- [x] Add a backward-compatible session-save envelope that carries the existing player payload and the versioned creature payload together.
- [x] Commit both payloads through the existing manifest-authenticated player snapshot slot, so a generation cannot publish player state without its matching creature state.
- [x] Restore entity state atomically on stable-key and content-key committed-session load paths; legacy player-only generations still load with an empty seeded entity manager.
- [x] Bound the combined payload and raise the manifest player-payload ceiling to 8 KiB without changing the manifest wire layout or version.
- [x] Add bundle round-trip, legacy compatibility, and corruption regression tests.
- [ ] Run formatting, workspace checks, Clippy, Rust tests, Android native builds, and device acceptance; results are pending the post-batch validation pass.


## Creature drops and touch combat — 2026-12-08

- [x] Extend the existing stable-key item registry with bounded creature drop tables; do not introduce a parallel inventory or transient item IDs.
- [x] Register base-game drops: cows yield raw beef and a chance of leather, sheep yield wool and mutton, and zombies yield rotten flesh.
- [x] Add five stable creature-resource item keys and atlas tile registrations while preserving the frozen first 18 HUD item indices.
- [x] Include creature drop definitions in the deterministic base-content fingerprint and advance its schema version to 6.
- [x] Preserve the defeated creature snapshot during authoritative damage so its registered drops can be resolved after removal.
- [x] Roll drops deterministically from entity ID and stable item key; commit creature damage and inventory changes atomically.
- [x] Route rolled drops into bounded persistent world item stacks; full world-item capacity rejects the lethal hit without losing the creature or drops. Player inventory capacity is not a prerequisite.
- [x] Route the existing touch mine action to a one-hit creature attack when a creature intersects the look ray; retain hold-to-mine behavior for blocks and require release before another creature hit.
- [x] Add regression tests for registry validation, base-game tables, touch combat, resource collection, and full-inventory atomicity.
- [ ] Run rustfmt, workspace check, Clippy, Rust tests, and Android ARMv7/x86_64 builds on the completed batch; results pending.
- [x] Add persistent world item entities, physics, pickup, and session-bundle compatibility so drops remain in the world when inventory is full.


## Formatting correction and validation rerun — 2026-12-08

- [x] Apply rustfmt changes reported by the first CI run to the newly changed content/gameplay files and the pre-existing session-bundle/session formatting that the workspace gate also flagged.
- [ ] Re-run the complete CI workflow against the formatting-corrected HEAD; workspace checks, Clippy, Rust tests, Android unit tests, and ARMv7/x86_64 native builds remain pending.


## CI findings and Clippy correction — 2026-12-08

- [x] Formatting gate passes on the corrected source tree (run 48121748218).
- [x] Workspace check passes on the corrected source tree (run 48121748218).
- [x] Fix a Clippy error in the existing world terrain seed literal grouping reported by that run.
- [x] Move a test-only stable inventory constant import into its test module to remove a library warning.
- [x] Re-run Clippy and the full Rust test suite on the completed batch.
- [x] Android JVM storage transaction tests and instrumentation-source compilation passed.
- [x] Android ARMv7 and x86_64 native ABI builds and JNI export verification passed.
- [ ] Android smoke APK packaging/device acceptance remains a separate follow-up; the workflow intentionally skipped APK packaging in this validation run.


## Completed creature-drop validation — 2026-12-08

- [x] `cargo fmt --all -- --check` passed.
- [x] `cargo check --workspace --all-targets` passed.
- [x] `cargo clippy --workspace --all-targets -- -D warnings` passed.
- [x] `cargo test --workspace --all-targets` passed, including 49 content-registry tests and 108 gameplay tests.
- [x] Android JVM storage transaction tests and instrumentation-source compilation passed.
- [x] Android ARMv7 and x86_64 native builds plus JNI export verification passed.
- [ ] APK packaging and physical-device acceptance remain untested in this run.


## Dropped-item subsystem foundation (2026-12-09)

- [x] Added a bounded Rust-owned `DroppedItemManager` with stable monotonic IDs, namespaced content keys, validated stack quantities, and a hard cap of 48 live stacks.
- [x] Added atomic stack insertion: nearby matching stacks merge first; remaining quantity is split into legal stack sizes; capacity failure leaves the manager unchanged.
- [x] Added a versioned little-endian save codec with strict length, key, ID-space, finite-coordinate/velocity, stack-bound, and checksum validation. Decoder constructs a fresh manager and rejects partial/corrupt payloads.
- [x] Added unit coverage for merge behavior, bounded-capacity atomicity, byte-for-byte save round-trip, and corruption/trailing-byte rejection.
- [x] Connect dropped-item state to `GameSession` and the backward-compatible RSGS v2 session bundle; preserve RSGS v1 and player-only reads.
- [x] Route lethal creature drops into bounded world stacks with atomic creature/drop commit semantics.
- [x] Add fixed-step gravity, floor collision, bounded damping, unloaded-chunk boundaries, and age-based expiry.
- [x] Add transactional pickup into `ContentInventory`; inventory-full stacks remain in the world.
- [x] Raise the manifest player-payload ceiling to 16 KiB without changing manifest layout/version.
- [x] Add persistence, legacy compatibility, physics, pickup, and no-loss regression tests.
- [ ] Add renderer-facing packed snapshots and actual world-item draw commands; rendering is not yet integrated.
- [ ] Run final validation on the latest docs-updated HEAD and perform APK/device acceptance.


## World-space item integration — 2026-12-09

- [x] `GameSession` owns `DroppedItemManager` as authoritative world state.
- [x] Creature death produces registered world stacks; full item capacity rejects the lethal transaction without deleting the creature.
- [x] World stacks receive bounded fixed-step motion and settle against loaded block geometry.
- [x] Stable-key inventory pickup is transactional and leaves stacks untouched when the inventory cannot fit them.
- [x] Content-backed frame loop performs nearby pickup and maps pickup success/failure into the JNI interaction status.
- [x] RSGS v2 stores player, creature, and dropped-item state together; RSGS v1 and player-only saves remain readable.
- [x] Manifest player snapshot maximum is now 16 KiB; manifest wire layout/version is unchanged.
- [ ] Build renderer snapshots and GPU draw integration for world items.
- [x] Validation run [48270519248](https://github.com/ReMahmoud98/Rustoria/actions/runs/48270519248) passed rustfmt, workspace check, Clippy, all 563 workspace tests, Android JVM/storage tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF verification.
- [ ] APK packaging and physical-device acceptance remain untested.


## Inventory drag-to-move adapter — 2026-12-09

- [x] Add bounded Android pointer capture and native drag dispatch for inventory cells.
- [x] Route destination moves through the existing Rust `ContentInventory::move_stack` transaction via `NativeTerrainBridge`.
- [x] Keep tap-to-swap and repeat-tap split-half operations on their existing Rust session APIs.
- [x] Add visible feedback when a drag move cannot transfer a stack.
- [x] Add inventory-to-crafting-grid drag targets; Rust resolves the source count and performs the transactional transfer.
- [ ] Add crafting-to-inventory destination drag and explicit partial-stack drag gestures.
- [x] Validation run [48271986465](https://github.com/ReMahmoud98/Rustoria/actions/runs/48271986465) passed Rust formatting/workspace/Clippy/tests, Android JVM storage tests and instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks.
- [ ] APK packaging, emulator UI instrumentation, and physical-device drag/multi-touch acceptance remain untested.


## Inventory-to-crafting drag completion — 2026-12-09

- [x] Add a Rust native-session operation that reads the complete source stack count and moves it into a specifically selected crafting cell.
- [x] Expose the operation through JNI and `NativeTerrainBridge`; Java sends only source and destination slot indices.
- [x] Add crafting-cell drag targets while preserving tap-to-return behavior.
- [x] Keep crafting cells as destinations only; do not interpret a crafting-cell drag as an inventory source.
- [ ] Add crafting-to-inventory destination targeting and partial-stack drag gestures.
- [ ] Run one consolidated validation pass after the current interaction/rendering batch; APK and device UI acceptance remain separate.


## Dropped-item renderer data feed — 2026-12-09

- [x] Add an owner-thread immutable snapshot from the authoritative dropped-item manager, resolving stable item keys through the existing frozen/deterministic presentation registry.
- [x] Expose a bounded JNI/Java little-endian record stream (24 bytes per item; 48-item maximum) without giving Java mutable gameplay ownership.
- [ ] Build compact item-instance geometry and camera-relative transforms using the existing terrain coordinate contract.
- [ ] Integrate bounded GPU allocation/upload, frustum culling, and GLES draw submission; acknowledge that stage only after it is visible in the live frame path.
- Implementation commits: `ffe6850`, `bba1580`, `194c1ed`, and `8d55937`. Current `main` head after this increment: `8d55937af262f1b8aaf21976b3aa1cceff2353e8`.
- Validation is intentionally deferred until the renderer integration batch is complete; no test or CI result is claimed by this increment.


## Dropped-item GLES rendering — 2026-12-09

- [x] Decode the bounded Rust-owned item snapshot and build fixed-point cube geometry using the existing packed vertex format.
- [x] Cull item instances against the current camera frustum and group visible geometry into chunk-offset draw ranges.
- [x] Add a dedicated Rust-owned GLES2 item shader/program and range-based draw submission.
- [x] Upload through one bounded reusable direct buffer/VBO and charge its 17,280-byte maximum against the shared Rust GPU budget.
- [ ] Replace presentation-index placeholder colors with atlas-backed item materials and add rotation/bobbing policy.
- [ ] Run the consolidated Rust, Android ABI, and JVM validation after this implementation batch; no pass result is claimed before that run completes.
- Implementation commits: renderer geometry 3f500a9, GLES draw path ce31260, JNI build/draw 7c4d25d / 1aba8dc, Android integration 264941f / c591d21, shared budget db35a60 / cd9a553 / 12cc35d.


## Dropped-item renderer integration — 2026-12-09

- [x] Build bounded fixed-point cube geometry from the immutable Rust gameplay snapshot using the shared packed vertex contract.
- [x] Cull against the current camera frustum and group visible vertices into chunk-local draw ranges.
- [x] Add the dedicated Rust-owned dropped-item shader/program and GLES range submission.
- [x] Reuse bounded staging/VBO storage and charge the 17,280-byte auxiliary VBO against the shared Rust GPU budget.
- [x] Preserve failed VBO deletion charges until GLES confirms successful deletion.
- [ ] Replace presentation-index placeholder colors with atlas-backed item materials; add rotation/bobbing only with a bounded, deterministic policy.
- [ ] Run the consolidated Rust formatting/workspace/Clippy/tests after the formatting correction. CI 48279676515 failed only at rustfmt; Android JVM and ARMv7/x86_64 ABI/JNI jobs passed. Corrected files were pushed as dc4aa49 and e7a9fbf; follow-up CI 48280127215 was running at this checkpoint.
- [ ] APK packaging, emulator GLES validation, and physical-device acceptance remain separate release gates.


## Inventory/crafting drag-drop — 2026-12-09

- [x] Add validated insertion into an exact content-inventory slot.
- [x] Add atomic crafting-grid-to-inventory-slot transfer with rollback on invalid destination.
- [x] Expose the operation through native session, JNI, and the Android bridge.
- [x] Add gameplay regression tests for successful transfer and failed-drop state preservation.
- [ ] Wire the existing inventory/crafting panel drag/drop gesture to `NativeTerrainBridge.moveCraftingToInventory`; keep Java limited to forwarding the selected indices.
- [ ] Await CI for commits f17a919, 5f3b415, 01911dd, 45c7a45, and 33c7cd7 before marking the implementation verified.


## Inventory/crafting drag-drop — 2026-12-09 update

- [x] Wire crafting cells as drag sources and inventory cells as valid drop targets for crafting stacks.
- [x] Preserve inventory-to-crafting and inventory-to-inventory drag paths with explicit drag-source labels.
- [x] Route all mutations through Rust session policy and refresh the crafting presentation after successful drops.
- [ ] Await CI run 48282082530 for the final Android UI-wiring commit; the preceding corrected Rust/JNI/bridge run 48281844544 passed.


## Drag/drop verification update — 2026-12-09

- [x] CI run 48282082530: Rust tests passed.
- [x] CI run 48282082530: Android JVM unit tests passed.
- [x] CI run 48282082530: Android ARMv7 and x86_64 native ABI checks passed.
- [ ] APK smoke packaging was skipped; emulator GLES interaction and physical-device testing remain outstanding.

## Rust-owned inventory tap selection — 2026-12-09

- [x] Add a platform-neutral Rust two-tap inventory selection state machine.
- [x] Store the pending inventory selection in `NativeTerrainSession` and route activation to existing Rust swap/split operations.
- [x] Expose tap, clear, and selected-slot read operations through JNI and `NativeTerrainBridge`.
- [x] Remove Java's authoritative selected-slot state and forward tap/long-press/drag cancellation events to Rust.
- [x] Add regression tests for selection, swap intent, same-slot split intent, invalid indices, and clearing.
- [ ] Run formatting, workspace check, Clippy, Rust tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI export verification.
- [ ] APK packaging, emulator UI interaction, and physical-device acceptance remain separate release gates.

## Age-driven dropped-item presentation — 2026-12-09

- [x] Extend the bounded item render record with authoritative age ticks and share its stride constant across the engine and renderer.
- [x] Apply deterministic Y-axis rotation and subtle bobbing from simulation age while building the existing packed vertices.
- [x] Preserve the existing vertex count, packed stride, VBO allocation, and GPU memory budget.
- [x] Add renderer tests for age decoding and age-dependent geometry output.
- [x] Android JVM tests, ARMv7/x86_64 native builds, and JNI export verification passed in CI run 48287243387.
- [x] Correct the rustfmt-only diff reported by that run.
- [ ] Re-run the Rust formatting gate, workspace check, Clippy, and Rust tests against the formatting-corrected commit (the first run skipped these after formatting failed).
- [ ] Atlas texture upload, APK packaging, emulator GLES validation, and physical-device acceptance remain separate gates.

## Procedural base-game texture atlas — 2026-12-09

- [x] Constrain the stable texture manifest to a fixed 256×256 RGBA8 atlas with 16×16 tiles and a 256-tile maximum.
- [x] Generate deterministic original pixel patterns from registered Rustoria texture keys, including transparent pixels for leaves and item sprites.
- [x] Add deterministic atlas-generation coverage and bump the base-game content fingerprint version to 7 for the atlas coordinate change.
- [x] Normalize atlas UV helpers against the fixed 256×256 dimensions and add UV regression assertions.
- [x] CI run 48288299032: Rust formatting, workspace check, Clippy, and Rust tests passed.
- [x] CI run 48288299032 completed: Android JVM unit tests and ARMv7/x86_64 native ABI checks passed; APK packaging was skipped.
- [x] Upload the generated atlas bytes to a GLES2 texture with nearest filtering and explicit context-loss lifecycle handling for dropped items.
- [x] Add registered atlas UV selection to dropped-item geometry and sample the texture in the dedicated item shader.
- [ ] Connect terrain face material IDs and atlas UVs to chunk meshing and the opaque/cutout terrain render passes.
- [ ] Replace bootstrap procedural tiles with reviewed source assets and document their provenance; run visual validation on ARMv7.


## Item-to-atlas presentation bridge — 2026-12-09

- [x] Added `BaseGameContent::item_atlas_region`, resolving the frozen one-based HUD presentation index through the registered item definition and stable texture key to its atlas region.
- [x] Added coverage for all 18 frozen presentation identities, including 16×16 tile dimensions, atlas bounds, and invalid index rejection.
- [x] Consume resolved item regions in the dropped-item vertex stream and sample the uploaded atlas through the Rust-owned GLES2 path; this supersedes the former placeholder-color stream.
- Implementation commit `8e7aceb88d7b0841d36274f419d9302b18b24e13` first required a formatting-only follow-up (`723707740c9adbbe479221456979ea820d695f07`); CI then exposed an incorrect out-of-range test index (19 is a valid registered item), corrected to 24 in `7ca7f833cbb634c1552ea3e00d924e0a964019eb`. Validation for the corrected head is pending. No APK or device visual test was run.


## Texel-centered atlas UV contract — 2026-12-09

- [x] Added `AtlasRegion::uv_corners` returning normalized top-left, top-right, bottom-right, bottom-left coordinates inset by half a texel. This avoids edge sampling from neighboring tiles when linear filtering is used.
- [x] Added a regression test checking the four corners remain within the registered region.
- [x] The dropped-item path now packs position + normalized UV coordinates into the existing 10-byte vertex; the UV helper is consumed by the GLES2 item shader and atlas sampler.
- Validation: prior atlas lookup bridge CI run `48293163620` passed; validation of this new commit is pending.


### Dropped-item face shading — 2026-12-09

- The bounded 36-vertex cube builder now applies deterministic per-face brightness factors to its existing RGB placeholder colors.
- Front/top/side/bottom faces remain distinguishable without adding vertex attributes, increasing the 10-byte packed vertex stride, or introducing a per-frame lighting pass.
- This is an interim readability improvement only: dropped items are still palette-colored and are not yet sampling the material atlas. The atlas UV helper remains a CPU-side coordinate contract until the GLES texture upload, UV-bearing vertex data, and sampler binding are integrated and device-validated.
- Added unit coverage for full-bright, zero, midpoint, and bounded face factors.


## Original voxel texture quality pass — 2026-12-09

- [x] Replace high-frequency per-pixel random variation with deterministic clustered pixel groups and material-specific patterns across the current built-in atlas.
- [x] Improve stone, dirt, grass top/side, sand, wood side/end, leaves, bedrock, coal/iron ore, and the existing item sprite families with coherent palettes and readable silhouettes.
- [x] Preserve the 16×16 tile dimensions, 256×256 RGBA8 atlas, stable texture keys, sorted atlas layout, and transparent cutout behavior.
- [x] Add regression checks for palette relationships, alpha cutouts, and visible item sprite pixels.
- [x] CI run 48298517115 completed successfully for the refined atlas palette pass: Rust formatting, workspace check, Clippy, and Rust tests passed.
- [x] CI run 48298517115 completed successfully: Android JVM unit tests and ARMv7/x86_64 native ABI checks passed.
- [ ] Android ARMv7 smoke APK was skipped; emulator GLES and physical-device visual validation remain outstanding.
- [ ] Review the rendered atlas and in-world materials on Android GLES; no visual/device acceptance is claimed until that is performed.
- [ ] Replace bootstrap code-generated tiles with source-controlled, reviewed pixel assets and provenance metadata before final art lock.


## Atlas-backed dropped-item rendering — 2026-12-09

- [x] Generate the canonical 256×256 RGBA8 atlas through the Rust content registry and copy it into a bounded Android direct buffer through JNI.
- [x] Upload the atlas as a GLES2 texture with nearest filtering and clamp-to-edge wrapping; use a sampler2D fragment shader with alpha cutout.
- [x] Resolve each dropped item's frozen presentation index through BaseGameContent to its registered AtlasRegion and texel-centered UV corners.
- [x] Pack face-oriented UVs into the existing 10-byte vertex layout (u16 XYZ + normalized u16 UV); preserve the 36-vertex cube and 17,280-byte maximum VBO.
- [x] Charge the 262,144-byte atlas texture and dropped-item VBO to the shared Rust GPU auxiliary-memory budget.
- [x] Recreate the atlas after EGL context loss and delete the texture during orderly renderer release.
- [x] Add CPU regression tests for UV packing, all six face orientations, and rejection of unregistered item atlas regions.
- [x] Rust formatting, workspace, Clippy, and Rust tests passed in CI run 48305020282.
- [x] CI run 48305020282: Android JVM unit tests and ARMv7/x86_64 native ABI checks passed.
- [ ] Android ARMv7 smoke APK packaging was skipped; emulator GLES and physical-device visual validation remain outstanding.
- [ ] Verify the textured item appearance on an Android GLES device; this is not yet a visual/device acceptance claim.
- [ ] Terrain chunk material UVs and opaque/cutout terrain passes remain a separate integration milestone.


## Block-face atlas resolution foundation — 2026-12-09

- [x] Added a Rust-owned resolver from stable built-in block IDs and face directions to the canonical atlas tile index.
- [x] Exposed cutout/emissive material flags alongside the resolved tile, preserving directional grass and log textures.
- [x] Added regression coverage for grass top/bottom/side, log top/side, transparent leaves, air, and unknown block IDs.
- [ ] Consume this resolver in greedy chunk meshing and packed terrain vertices; the live terrain renderer still uses its existing color path until that integration is complete.
- [ ] Connect the atlas texture to the terrain GLES program and add an alpha-cutout terrain draw path; item atlas rendering is already implemented separately.


## Block-face atlas resolver validation — 2026-12-09

- [x] Correct rustfmt changes reported by the first CI attempt; no Rust compile/test failure was reported by that formatting-gated run.
- [x] Export `BlockFaceAtlasMaterial` from the content-registry crate root.
- [x] CI run 48310951132 passed Rust formatting, workspace check, Clippy, and all Rust tests.
- [x] CI run 48310951132 passed Android JVM storage tests and DocumentsProvider instrumentation-source compilation.
- [x] CI run 48310951132 passed ARMv7/x86_64 native builds and JNI/ELF export verification.
- [ ] APK packaging, emulator execution, and physical-device rendering remain unverified.
- [ ] Terrain chunk meshing and terrain GLES atlas sampling remain outstanding; the new resolver is only the CPU-side metadata seam.


## Terrain greedy-mesh atlas tile propagation — 2026-12-09

- [x] Added a one-byte atlas tile field to CPU terrain vertices while preserving the existing 10-byte JNI/GLES transfer stride; byte 9 now carries the atlas tile index (255 means untextured).
- [x] Added material-aware and cancellable greedy-meshing entry points with explicit six-direction face mapping.
- [x] Connected engine mesh workers to the immutable process-wide built-in content registry; no per-chunk registry rebuild or Java material table is introduced.
- [x] Packed mesh uploads now transfer the resolved tile byte without changing VBO size or GPU residency budget.
- [x] Added directional grass tile and unknown-block sentinel regression tests.
- [ ] Terrain GLES must consume the tile byte and sample the shared atlas; current terrain shader still renders the legacy color attribute.
- [ ] Cutout foliage remains pending a dedicated alpha-aware terrain pass.


- [x] First CI attempt 48312969366 reported rustfmt-only differences; formatting was corrected in the follow-up commit. Rust compilation/tests and Android ABI jobs from that attempt are not counted as passed until the corrected run completes.

- [x] Follow-up CI exposed seven missing atlas-tile fields in existing test-only PackedMeshVertex literals; all were updated with the explicit untextured sentinel. The failed run is not counted as a passing test.

- [x] Follow-up CI found the packed CPU struct remains 10 bytes because its fields align naturally to two bytes; corrected the regression assertion from 12 to 10. The failing run is not counted as passing.

- [x] Corrected terrain vertex size regression in commit deb53463e3fe0d3c1e1d77742edba4c93a22a32e. CI run [48313637984](https://github.com/ReMahmoud98/Rustoria/actions/runs/48313637984) passed formatting, workspace check, Clippy, Rust tests, Android JVM storage tests, DocumentsProvider source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks.
- [ ] APK packaging and device-side GLES visual validation remain unverified; APK job was skipped.


## Terrain atlas GLES shader integration — 2026-12-09

- [x] Added block-local UV coordinates to the existing three-byte vertex payload for atlas-backed faces; untextured vertices retain RGB fallback.
- [x] Capped greedy face extents at 255 blocks so UV coordinates fit in u8; 256-high faces split safely.
- [x] Added a Rust-owned terrain shader interface for UVs, atlas tile IDs, shared atlas sampling, and alpha discard.
- [x] Added GLES attribute setup for the existing 10-byte packed record and shared atlas binding; target outline explicitly selects the fallback-color branch.
- [ ] JNI/Java adapter wiring and atlas lifecycle ordering remain pending.
- [ ] Android shader compilation and visual validation remain pending.


- [x] Wired the terrain program's UV, atlas-tile, and sampler locations through JNI and the Android GLES adapter.
- [x] Reused the existing Rust-generated 256×256 atlas texture for terrain and dropped items; atlas creation now occurs before terrain draw submission and is charged once to the shared GPU auxiliary budget.
- [x] Terrain draw is skipped safely while the atlas texture is unavailable; no invalid sampler/texture call is issued.
- [ ] Android shader compile, APK packaging, emulator, and physical-device visual checks remain pending.

- [x] Initial CI for the shader source commit found rustfmt-only differences in GLES attribute setup and the greedy UV test; formatting is corrected in this follow-up. The failed formatting run is not counted as a code/test pass.

- [x] Reserved atlas tile ID 255 for the packed mesh untextured sentinel; the material registry now admits at most 255 tiles (IDs 0–254), preventing a future content expansion from colliding with the sentinel.
- [x] Corrected the rustfmt-only differences from CI run 48315664464; the follow-up run will validate the complete JNI/Java shader wiring.

- [x] CI run [48316367042](https://github.com/ReMahmoud98/Rustoria/actions/runs/48316367042) passed Rust formatting, workspace check, Clippy, all Rust tests, Android JVM storage tests, DocumentsProvider instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks for the terrain atlas shader/JNI integration.
- [ ] Android ARMv7 smoke APK packaging was skipped by the workflow; GLES shader execution, emulator visuals, and physical-device visuals remain unverified.


## Built-in creature, projectile, and dimension catalogue (2026-12-09)

- [x] Added stable-key entity definitions for the initial 1.10.2-era catalogue: passive/neutral/hostile creatures, bosses, villagers, utility golems, and ambient/water/structure spawn groups.
- [x] Added bounded projectile definitions for arrows, snowballs, eggs, fireballs, splash potions, experience bottles, ender pearls, fishing bobbers, and wither skulls.
- [x] Added explicit Overworld, Nether, and End dimension rules (coordinate scale, ambient light, skylight, beds, natural respawn, ceiling).
- [x] Integrated entity/projectile/dimension registries into BaseGameContent; bumped the content fingerprint schema to version 8 and hash all newly registered gameplay properties.
- [ ] Extend the live EntityManager from cow/sheep/zombie to registry-driven per-archetype AI, spawning, combat, drops, and save tags. Existing entity save version 1 must be migrated compatibly; never reuse tags.
- [ ] Add projectile simulation/collision/impact and wire item/weapon actions to it.
- [ ] Connect dimension definitions to per-dimension terrain generation, persisted dimension identity, portal travel, and separate Nether/End terrain/structures.
- [ ] Expand blocks/ores/resources, item recipes/tools/armor/food, village structures/trades, and mob-specific loot with save-compatible stable keys.
- [ ] Add original/licensed entity models, textures, animations, and sounds; do not copy Minecraft assets.

**Scope note:** this increment adds deterministic Rust content/index foundations and a registry-validated entity spawn bridge. It does not yet place the eight structures in generated worlds, spawn boss encounters, provide finished character models, or render a JEI-style UI. The item browser is not yet wired into the Android HUD. Runtime dimensions, movement speed, hostility classification, and attack damage now come from the content registry for registry-spawned entities. Maximum health, natural-spawn policy, AI behavior/cooldowns, and older direct `spawn(EntityKind, ...)` compatibility defaults remain partly hard-coded. Existing entity save version 1 and stable legacy save tags remain unchanged.


### Validation evidence for the catalogue increment

- Code commit: 93242b85a08ba6719371edfee4ebd3add0b7a2dd.
- CI run: 48319411339 — passed Rust formatting, workspace checks, Clippy, Rust tests, Android JVM storage tests, Android DocumentsProvider instrumentation source compilation, ARMv7 and x86_64 native builds, and JNI/ELF export checks.
- Android ARMv7 smoke APK packaging was skipped by workflow policy. No APK or device-side entity/dimension gameplay validation is claimed.
- Current implementation branch at this documentation update: main. The next exact task is to make the existing live EntityManager registry-driven while preserving the version-1 entity save decoder and stable legacy tags; then add bounded projectile simulation and impact handling.


## Tiered exploration, in-game item browser, and villager identity expansion — 2026-12-09

- [x] Added a Rust-owned, read-only item-browser index over the existing compiled ItemRegistry. It lists every registered item, separates placeable blocks/tools/other items, supports case-insensitive stable-key search, and links recipes that produce or consume each item.
- [x] Kept the item browser inside the built-in game content; it does not load external packages, expose a ModLoader, or change persistent inventory/save identities.
- [x] Added a tiered adventure catalogue with eight structure definitions across four progression tiers and multiple environments (surface, forest, desert, mountain, underground, Nether, End).
- [x] Added four boss encounter presets linked to the existing elder guardian, wither, and ender dragon entity keys, with bounded phase counts, health/damage multipliers, arena references, ability keys, and reward tiers.
- [x] Added eight tiered hostile-monster encounter profiles for structures, including bounded group sizes, spawn weights, health/damage scaling, and links to existing zombie, cave spider, skeleton, guardian, husk, blaze, and enderman entity keys.
- [x] Expanded villager appearance metadata to represent masculine, feminine, and neutral presentation plus youth/adult/elder age groups; increased the built-in appearance combinations from 14 to 21 while preserving the existing face/outfit/palette/accessory ranges.
- [x] Expanded the villager interaction catalogue with directions, shared meals, gatherings, apologies, warnings, aid requests, quest rewards, hiring/dismissal, and village defense actions. These are registered interaction capabilities, not yet complete live behavior.
- [x] Integrated the adventure registry and derived item-browser index into BaseGameContent; bumped the base-game content fingerprint schema to version 11 and included structure, monster/boss encounter properties, and new villager appearance dimensions in the fingerprint.
- [x] Added a reverse stable-key mapping for all 41 existing EntityKind variants and an EntityManager::spawn_registered entry point that validates registry membership before spawning; legacy save tags and entity save format version 1 remain unchanged.
- [x] Move live entity dimensions, movement speed, hostility classification, and attack damage onto registry-owned definitions for registry-spawned entities; add registry-aware save rehydration while preserving entity save version 1 and stable legacy tags. [ ] Move maximum-health semantics, natural-spawn policy, and archetype-specific AI behavior fully onto registry definitions.
- [ ] Build the actual in-game item-browser screens: category tabs, search field, item detail panel, recipe input/output navigation, and touch-friendly paging. The current increment supplies the Rust data/index only.
- [ ] Connect item-browser recipe details to all crafting stations, furnace/smelting, future cooking, brewing, repair, and trading recipes; the current registry only indexes recipes already registered in ItemRegistry.
- [ ] Implement deterministic structure placement and safe terrain adaptation for the new catalogue, including spacing, biome/dimension eligibility, chunk-boundary generation, structure-piece persistence, and duplicate-placement prevention.
- [ ] Implement encounter runtime integration: boss phase transitions, telegraphed abilities, arena boundaries, rewards, respawn/defeat rules, and save/load state.
- [x] Validate that every built-in boss/monster encounter entity key resolves to the existing EntityRegistry and that boss arena references agree with their encounter keys during BaseGameContent construction.
- [ ] Implement encounter-specific entity AI, phase transitions, telegraphed abilities, arena boundaries, rewards, respawn/defeat rules, and save/load state.
- [ ] Connect stored villager appearance metadata to original character meshes, skin/cloth assets, animation rigs, dialogue variation, and generated-village population assignment.
- [ ] Complete remaining expanded villager actions with permissions, generated schedules, pathfinding, trade/job execution, and Android interaction UI. Relationship progression and adult marriage state are implemented below.

**Scope note:** this increment adds deterministic Rust content/index foundations and a registry-validated entity spawn bridge. It does not yet place the eight structures in generated worlds, spawn boss encounters, provide finished character models, or render a JEI-style UI. The item browser is not yet wired into the Android HUD. Runtime entity stats and AI are still partly hard-coded and remain on the next execution path. Existing entity save version 1 and stable legacy save tags remain unchanged.

### Validation evidence

- Implementation commits: `079cf017` (item-browser index), `f8d82afb` (tiered structures and boss registry), `575b4df5` (module exports), `597a8d59` (BaseGameContent integration), `1411a10c` and `7aae4fd6` (villager identity/interactions), `34409e3d` (tiered hostile-monster encounters), `13235d8c` (encounter cross-reference validation), and `28fc8f1e` (registry-backed EntityManager spawn bridge).
- CI run [48354634447](https://github.com/ReMahmoud98/Rustoria/actions/runs/48354634447) passed the integrated tiered-content batch. Follow-up commit `28fc8f1e` passed CI run [48355173626](https://github.com/ReMahmoud98/Rustoria/actions/runs/48355173626): formatting, workspace check, Clippy, all Rust tests (including registry-key/spawn tests), Android JVM storage tests, DocumentsProvider instrumentation-source compilation, ARMv7 and x86_64 native builds, and JNI/ELF export verification. Android ARMv7 smoke APK packaging was skipped; no APK or device-side visuals are claimed.
- APK packaging, Android UI integration, generated structure placement, live boss behavior, and physical-device gameplay remain unverified.
- Next implementation sequence: finish registry-owned maximum-health/natural-spawn/AI policy, then implement bounded projectile simulation and impact handling, deterministic structure placement, and live encounter runtime.


- Tiered content batch head: `13235d8c1267d45ffb6ba7467794fcfc4b818a41`; EntityManager registry-spawn bridge head: `28fc8f1e541866233e43e2f0f99b175769b708ca` on `main`.
- Final CI evidence for the latest code: [48355173626 — success](https://github.com/ReMahmoud98/Rustoria/actions/runs/48355173626). APK packaging was skipped by workflow policy; emulator/physical-device validation is still outstanding.


## Registry-driven live entity properties — 2026-12-09

- [x] Registry-spawned entities now take collision width/height, movement speed, hostile/boss classification, and attack damage from their registered EntityDefinition rather than the legacy EntityKind constants.
- [x] Converted catalogue movement speed into the runtime's per-second movement units using the fixed 20 Hz simulation scale.
- [x] Added EntityManager::decode_save_with_registry to rehydrate derived archetype properties after loading without changing the entity save v1 byte layout, entity IDs, or stable legacy kind tags.
- [x] Kept compatibility behavior for direct spawn(EntityKind, ...); this path still uses the established legacy defaults until its callers migrate to registry spawn requests.
- [x] Added regression coverage for registry-derived live properties and save/reload rehydration. Registry health is clamped to the legacy runtime kind bound so existing v1 decoder validation remains safe.
- [ ] Remaining registry migration: make maximum-health bounds, natural-spawn eligibility, and AI behavior/cooldowns data-driven; migrate remaining direct spawn call sites.
- **Scope note:** this is a partial runtime integration, not a claim that every creature has complete registry-driven AI. The existing EntityKind compatibility path and save format remain supported.
- Implementation commits: `b18b5887cec35fa2a937ca0e7476016caef7a084`, `67261066f1c63e842876d33b9244659ae49f7180`, and `88461b3839237edae606dabb6f6dbd5cee405d62`.
- CI for the implementation commits was still running when this note was authored; the final workflow result must be checked before marking this batch validated. APK packaging/device gameplay remain unclaimed.

 
## Registry-driven natural spawns and bounded projectile simulation — 2026-12-09

- [x] Added registry-aware natural spawning: only Animal/Monster/Ambient/Water spawn groups are eligible; Structure/None/Utility classes do not enter ambient spawning; difficulty, light, player distance, local density, loaded-chunk and deterministic-roll gates are applied before registry-backed spawn.
- [x] Added a bounded projectile manager (128 live projectiles) backed by the existing projectile catalogue, with validated spawn requests, owner exclusion, finite position/velocity checks, fixed-step catch-up bounds, gravity, lifetime expiry, voxel collision, entity hit detection, and damage application.
- [x] Added projectile snapshots, explicit impact events, and per-tick counters for updates, removals, entity hits, block hits, and total damage.
- [ ] Projectile save/restore, item/weapon action wiring, splash effects, pearl teleport, fishing behavior, explosive terrain effects, and client rendering remain follow-up integration tasks. This implementation intentionally does not mutate terrain or apply area effects.
- [ ] Registry AI policies, archetype-specific attack patterns, and maximum-health migration remain outstanding. Existing save v1 and legacy entity tags remain unchanged.
- **Validation status:** tests and CI are intentionally deferred until this larger implementation batch is complete, per the current work cadence.


## Deterministic structure region planning — 2026-12-09

- [x] Added a pure Rust structure planner keyed by world seed, 128-block region coordinates, and environment; candidate selection uses stable sorted content keys and weighted catalogue values.
- [x] Structure footprints are selected within catalogue min/max bounds, capped to the planner's supported footprint, and fully contained within their region to prevent adjacent-region overlap.
- [x] Placement plans include world-space origin, ground height, footprint, orientation, source region, and stable structure key; chunk generation can request the same result independent of load order.
- [x] Terrain suitability is an explicit input from the terrain generator, preventing placement on unsuitable foundations without coupling the registry to world internals.
- [ ] This is deterministic placement planning only. Structure templates/pieces, block stamping, chunk-boundary persistence, loot containers, and generated-world integration remain pending.
- [ ] Boss/monster encounter runtime and save state remain pending. Projectile manager is a bounded simulation subsystem but is not yet wired to player item actions, persistence, or visual rendering.
- **Validation status:** this implementation batch is intentionally accumulating before CI/tests, per the user's requested workflow.

## Gameplay integration increment — transient projectiles (2026-12-09)

- [x] Added a controller-owned bounded projectile manager to the Rust gameplay frame coordinator.
- [x] Added `GameplayController::launch_projectile`, deriving spawn position and velocity from the authoritative player eye/view direction and validating launch speed before registry lookup.
- [x] Added `advance_projectiles` to apply bounded projectile simulation and entity damage against the session's entity manager and the caller-supplied authoritative world.
- [x] Exposed renderer-facing projectile snapshots and an explicit clear operation. Projectiles remain transient and are not written to the current save bundle.
- [ ] Wire a touch/HUD fire action and built-in item-to-projectile mappings; the current inventory definitions do not yet encode projectile ammunition/launch behavior.
- [ ] Invoke `advance_projectiles` from the engine's simulation owner loop and render the returned snapshots. The controller API is integrated, but platform-frame wiring is still pending.
- [ ] Add save/reopen policy for in-flight projectiles only if gameplay design requires persistence.
- Validation: tests and CI intentionally deferred until the end of the current large implementation batch; no passing result is claimed for this increment.
- Implementation commit: `44e8e628f93348d09ea9c90109a17d1b27a74905`.

## Structure stamping increment (2026-12-09)

- [x] Added a bounded deterministic first-pass structure shell stamper for planned placements, using only existing built-in block IDs.
- [x] Structure stamping writes through `GameplayWorldAccess`, preserving engine edit/dirty/mesh invalidation hooks rather than mutating chunks behind the runtime.
- [x] Preflights all target coordinates against loaded chunks before editing, rejects out-of-range coordinates/heights, and reports the number of writes.
- [ ] Replace the generic shell with authored per-structure templates, detailed interiors, loot containers, decorations, and encounter triggers.
- [ ] Call the planner and stamper from terrain generation with biome/site suitability, stable generation ownership, and chunk-edge coordination.
- Validation remains deferred to the end of the requested implementation batch; no test/CI success is claimed.

- Implementation commit for this increment: `8d296786995e6a6f260dd9b0322e2d2780ff84d6`.


## Bounded item-browser paging — 2026-12-09

- [x] Added a paged search API for the built-in item catalogue, returning a stable borrowed window plus total match count, offset, and effective page size.
- [x] Capped each page at 128 entries to keep touch UI memory and rendering work bounded; zero-sized requests normalize to one and out-of-range offsets return an empty page with the correct total.
- [x] Preserved the existing full-search and recipe-navigation APIs for compatibility; this is a frontend-ready data API, not a completed Android catalogue screen.
- [ ] Android category tabs, search input, item detail/recipe panels, and touch paging UI remain pending.
- **Validation:** regression tests were added but tests/CI remain intentionally deferred until the current large batch is complete.


## Timed villager directives and schedule resumption — 2026-12-09

- [x] Player-issued Follow, Stay/Dismiss, Work, Trade, Gathering, Aid, Hire, and Defense directives now have bounded simulation-tick durations rather than remaining active indefinitely.
- [x] When a temporary directive expires, the villager returns to Idle so the existing daily schedule chooses the next home/work/gathering destination.
- [x] Quest-available and quest-accepted states remain persistent until accepted/completed; interaction cooldown and relationship caps remain intact.
- [x] Added regression coverage for Follow and Defense directive expiry.
- [ ] Generated-village population assignment, workstation discovery, collision-aware pathfinding, and actual job/trade inventory execution remain pending. Villager agent save/restore is now implemented and covered below.
- **Validation:** tests/CI are deferred until the current larger batch is complete; no passing result is claimed.


## Session-owned boss encounter tracking — 2026-12-09

- [x] Added a BossEncounterManager to each authoritative GameSession, so encounter tracking follows the lifetime of the world session instead of living only as an isolated helper.
- [x] Added session APIs to start a registry-validated encounter against an existing live boss entity, advance phase/defeat tracking from authoritative entity health, cancel an encounter, and inspect the active count.
- [ ] The simulation owner must call tick_boss_encounters once per simulation tick and consume emitted phase/defeat events. Boss spawning, ability execution, arena enforcement, reward granting, and encounter save/restore remain pending.
- **Validation:** tests and CI remain intentionally deferred; this increment has not been compiled or tested.
- Implementation commit: `d6798c79dab3fb674cd53317ae753e818e05b02a`.


## Automatic boss encounter simulation updates — 2026-12-09

- [x] Both GameSession simulation paths now advance active boss encounter tracking once per fixed simulation step, after entity updates.
- [x] Phase-change and defeat events are retained in a bounded 32-event queue exposed through drain_boss_encounter_events, so engine/gameplay consumers can process them instead of losing automatic tick results.
- [x] Oldest queued events are discarded at capacity to keep memory bounded if a consumer falls behind.
- [ ] Boss ability execution, spawning/scaling, reward granting, arena logic, and encounter persistence remain separate implementation tasks.
- **Validation:** CI run [48370262101](https://github.com/ReMahmoud98/Rustoria/actions/runs/48370262101) passed Rust formatting, workspace check, Clippy, all Rust tests, Android JVM storage tests, DocumentsProvider instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks. APK packaging and device execution were skipped.
- Implementation commit: `e5b8705f617497e5e116fb0f695e3ec997fe9bc2`.


## Mainline validation and compile-fix follow-up — 2026-12-09

- Added `Ord`/`PartialOrd` to the existing stable `EntityId` newtype because the session-owned villager and boss managers use it as a `BTreeMap` key; the numeric identity and save mapping are unchanged.
- Applied the exact `rustfmt` output across the accumulated content-registry, gameplay, and structure-stamping changes. No behavior was intentionally changed by the formatting pass.
- Resolved Clippy's explicit-API argument-count warning on registry-driven natural spawning and replaced the manual inclusive window-height check with `RangeInclusive::contains`.
- CI run [48370262101](https://github.com/ReMahmoud98/Rustoria/actions/runs/48370262101) passed formatting, workspace check, Clippy, Rust tests, Android JVM tests, DocumentsProvider instrumentation-source compilation, ARMv7/x86_64 builds, and JNI/ELF export checks.
- APK packaging, emulator gameplay/GLES execution, and physical-device acceptance remain unverified.
- Current implementation head at validation: `259385a7329ee85c3b4398bbae7d780747bedf97`.


## Bidirectional inventory and crafting tap transfers — 2026-12-09

- [x] Added a Rust-owned crafting-source selection state with bounded slot validation and explicit clearing.
- [x] NativeTerrainSession now supports inventory-to-crafting taps (move the complete source stack) and crafting-to-inventory taps (move the selected crafting stack to the tapped inventory slot).
- [x] Selection is cleared only after a successful transfer; invalid/empty cells are rejected, and failed moves preserve the source selection for retry.
- [x] Added engine tests covering both transfer directions, selection state, empty cells, and out-of-range indices.
- [ ] Android/JNI callback wiring for the new tap-crafting operation, visual selected-cell feedback, drag/drop, recipe-book catalogue screens, and category/search UI remain pending. This increment adds native-session policy, not a completed Android screen.
- **Validation:** CI run [48371416632](https://github.com/ReMahmoud98/Rustoria/actions/runs/48371416632) passed formatting, workspace check, Clippy, all Rust tests, Android JVM storage tests, DocumentsProvider instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks. APK packaging and device execution were skipped.
- Implementation head at validation: `865254b68dcf389a3a0f9a5630287b3242425e9a`.


## Android JNI crafting-cell tap bridge — 2026-12-09

- [x] Added a bounded JNI entry point for crafting-cell taps; the native session remains authoritative for selection, validation, and inventory/crafting transfers.
- [x] Added a JNI query for the selected crafting source cell so Android can render selection feedback without mirroring policy.
- [x] Exposed synchronized `NativeTerrainBridge.tapCraftingSlot` and `craftingSelectionSlot` methods, using the existing owner-thread guard.
- [ ] Wire the Android gameplay panel's actual crafting-cell touch listener to these bridge methods and render selected-cell feedback; no claim is made that the visible panel is connected end-to-end yet.
- [ ] Add Android UI interaction coverage and verify on an emulator/device.
- **Validation:** Rust checks workflow run [48372267678](https://github.com/ReMahmoud98/Rustoria/actions/runs/48372267678) was in progress when this note was written. Results are not yet claimed.
- JNI implementation commit: `76b51bee4a3c0aa5f1bd7a8069abd906c602681b`.
- Java bridge commit: `2a1f22b32363ece118b49cfcef740ffb6d98dcae`.


## Gameplay crafting tap UI integration — 2026-12-09

- [x] Crafting-cell taps in `GlesPreviewActivity` now call the Rust-backed `tapCraftingSlot` bridge instead of directly returning the stack.
- [x] Inventory taps refresh the crafting presentation after Rust resolves a cross-panel transfer; crafting taps also refresh it after selection or transfer.
- [x] Crafting cells render the selected-source highlight from the Rust-owned `craftingSelectionSlot` query. Java holds only presentation state.
- [x] Android CI's JNI export allowlist now explicitly requires both crafting tap and crafting selection symbols.
- [ ] Run the full CI against this complete UI + JNI + export-check increment; verify Android app Java compilation and ARMv7/x86_64 native exports.
- [ ] Emulator/physical-device interaction acceptance remains outstanding.
- UI integration commit: `0d7b05008c2a1f8534819c9ba111d54c08c79b01`.
- CI export-check commit: `d996ad17b45bcfefe51ebd861fc83ccaef0d227b`.


## Crafting tap bridge and gameplay UI CI result — 2026-12-09

- **CI run [48372520451](https://github.com/ReMahmoud98/Rustoria/actions/runs/48372520451): completed / success.** Rust formatting, workspace check, Clippy, all Rust tests, Android JVM unit tests, ARMv7 and x86_64 native builds, and required JNI/ELF export checks passed.
- The workflow's Android ARMv7 smoke APK job was skipped. APK packaging, emulator execution, and physical-device interaction acceptance remain unverified.
- Validated code/workflow head: `d996ad17b45bcfefe51ebd861fc83ccaef0d227b`. Documentation-only follow-up commits are later on `main`.


## Villager agent persistence and session bundle v3 — 2026-12-09

- [x] Added a versioned, checksummed, fixed-size villager-agent payload containing stable entity IDs, profession IDs, home/work/gathering destinations, activity, relationship points, interaction count/cooldown, temporary directive duration, and quest flags.
- [x] Restore validates the full payload before replacing manager state; it rejects malformed records, invalid professions/positions/interaction state, duplicate IDs, and references to non-villager or missing entities.
- [x] Added a validated interaction snapshot API in the content registry so private social/task state can be restored without exposing mutable internals.
- [x] Added GameSession encode/restore APIs; replacing entity state clears stale villager registrations until the matching villager payload is restored.
- [x] Extended the player/entity/dropped-item session envelope to RSGS v3 with villager state while preserving legacy player-only and RSGS v1/v2 decoding.
- [x] Committed stable and content-aware session loaders now restore villager agents against the decoded entity population.
- [x] Added tests for villager codec round-trip, corruption, wrong entity references, session restore atomicity, and session bundle compatibility.
- **Validation:** CI run [48373702160](https://github.com/ReMahmoud98/Rustoria/actions/runs/48373702160) completed successfully: Rust fmt/check/Clippy/tests, Android JVM unit tests, ARMv7/x86_64 native builds, and JNI/ELF exports passed. APK smoke job was skipped; no emulator or physical-device test is claimed.
- Implementation head: `40f494e8990c12c3e519cf70dc620d3bdb8fe20f`.


## Villager appearance assignment and adult marriage progression — 2026-12-09

- [x] Built-in villager registration now assigns a deterministic appearance from the registry; generation can also pass an explicit appearance through `register_with_appearance` / `GameSession::register_villager_with_appearance`.
- [x] Added compliment and flirt interactions. Flirting is restricted to adult villagers; youth villagers cannot use flirt or enter marriage progression.
- [x] Added marriage status transitions for adult feminine villagers: proposal requires at least 80 relationship points, then can be accepted, cancelled, or ended by divorce from the player.
- [x] Extended villager save format to v2 to preserve appearance and marriage status; v1 villager payloads remain readable, and the outer RSGS v3 session bundle carries the expanded payload.
- [x] Added tests for relationship threshold, eligibility restrictions, appearance restoration, marriage persistence, and social interactions.
- [ ] Android villager interaction UI and renderer consumption of appearance variants are not yet wired. Character meshes, skins, cloth assets, animation rigs, generated-village population assignment, and on-device acceptance remain pending.
- **Validation:** CI run [48374960539](https://github.com/ReMahmoud98/Rustoria/actions/runs/48374960539) completed successfully: Rust fmt/check/Clippy/tests, Android JVM unit tests, ARMv7/x86_64 native builds, and JNI/ELF exports passed. APK smoke job was skipped; no emulator/device acceptance is claimed.
- Implementation head: `bd0230fe746d447f4a124067c2b9d6306db32b2f`.


## Android JNI villager interaction bridge — 2026-12-09

- [x] Added owner-thread native-session APIs for bounded villager interactions, appearance queries, marriage status, proposal, acceptance, cancellation, and divorce.
- [x] Added JNI exports and synchronized `NativeTerrainBridge.java` wrappers for all seven operations; action IDs are validated before reaching gameplay.
- [x] Added native-session coverage for deterministic appearance lookup, invalid action rejection, relationship progression, proposal/accept/divorce transitions.
- [x] Expanded Android CI's required JNI export list to include all villager interaction and marriage entry points.
- [ ] No villager interaction panel, entity targeting/list UI, or appearance-driven 3D renderer has been wired yet; the Java methods are callable bridge APIs only.
- **Validation:** CI run [48376030863](https://github.com/ReMahmoud98/Rustoria/actions/runs/48376030863) completed successfully: Rust fmt/check/Clippy/tests, Android JVM tests, ARMv7/x86_64 native builds, and all required JNI/ELF exports passed. APK smoke job was skipped.
- Validated code/workflow head: `f70b9b962edcf9d228f6a62d61d05a8e0ef6b87b`.


## Villager presentation snapshot bridge — 2026-12-09

- [x] Added a stable `RVSP` v1 binary snapshot with a bounded record count and checksum. Each 32-byte record contains entity ID, world position, packed appearance variants, profession, marriage status, activity, and relationship points.
- [x] Added gameplay presentation snapshots sourced from the authoritative entity and villager managers; unregistered/non-villager entities are excluded.
- [x] Exposed the snapshot through `NativeTerrainSession`, JNI byte-array return, and synchronized `NativeTerrainBridge.villagerRenderSnapshot()`.
- [x] Added tests for header/version/count, record identity, and bounded record sizing; Android CI requires the JNI export.
- [ ] Android has not yet decoded this record into a villager list or uploaded/drawn villager meshes. The bridge is a data contract, not a completed renderer/UI.
- **Validation:** CI run [48376864502](https://github.com/ReMahmoud98/Rustoria/actions/runs/48376864502) passed Rust fmt/check/Clippy/tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks. APK smoke job was skipped.
- Validated head: `b13fa0f74c4c18df39027d9fbbcd8c8491829ac2`.


## CPU villager model geometry — 2026-12-09

- [x] Added `rustoria-renderer::villager_models` with deterministic low-poly mesh generation from `VillagerAppearance`.
- [x] Generated head, nose, robe, arms, legs, hair silhouettes, style-specific clothing details, and accessory geometry; skin/outfit/accent palettes vary by appearance metadata.
- [x] Youth/adult/elder scale and masculine/feminine/neutral hair silhouettes are distinct without hard-coded gender color assumptions.
- [x] Mesh vertex/index counts are bounded; tests cover deterministic output, valid triangle indices, finite coordinates, and style/age variation.
- [x] CPU meshes are now batched in world space, uploaded to a bounded GLES vertex buffer, and drawn through a solid-color GLES2 program in the Android frame loop with GPU-budget reservation.
- [ ] Generated-village population assignment, animation, texture/skin assets, and physical-device rendering acceptance remain pending.
- **Validation:** CI run [48378013582](https://github.com/ReMahmoud98/Rustoria/actions/runs/48378013582) passed Rust fmt/check/Clippy/tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks. APK smoke was skipped.
- Validated code head: `22c65f0079411123cde548ebf4fd46c430de81fd`.


## Villager GLES model draw integration — 2026-12-09

- [x] Added a 16-byte interleaved world-space XYZ/RGBA8 vertex batch with a strict 64-instance/36,864-vertex/589,824-byte ceiling.
- [x] Added a dedicated solid-color GLES2 shader/program and draw function; the vertex transform matches the terrain world's block scale and vertical offset.
- [x] Added JNI direct-buffer batch construction, model program creation, renderer limit query, and bounded draw calls.
- [x] Added Java wrappers and integrated GPU buffer allocation, budget reservation, upload, draw, and context cleanup into `GlesPreviewActivity`.
- [x] Added renderer tests for batch translation, stride, instance limits, geometry bounds, and valid indices.
- [ ] Models are static and use procedural colors/shapes; textures, animation, generated-village population assignment, and device visual acceptance remain pending. Until village population is spawned, no naturally generated villagers will appear in-world.
- **Validation:** CI run [48380345408](https://github.com/ReMahmoud98/Rustoria/actions/runs/48380345408) passed Rust fmt/check/Clippy/tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF exports. APK smoke job was skipped.
- Validated code head: `a30940e5ebb0b5e2d325d4a415eb958b9a412737`.


## Deterministic village layout and population plans — 2026-12-09

- [x] Added deterministic region/biome/seed-based village planning using the registered village definition's building and population bounds.
- [x] Produces spaced building sites, profession/job-site assignments, home/workstation positions, a shared gathering point, and stable appearance selections.
- [x] Added atomic population spawning: all villager entities are registered with profession, home/work/gathering locations, and appearance; any spawn/registration failure rolls back the partial population.
- [x] Exposed the operation through `GameSession::spawn_village_population` and exported the layout plan types.
- [x] Tests cover determinism, definition bounds, non-overlapping footprints, appearance assignment, actual entity spawn, and rejection of unsuitable/extreme regions.
- [ ] Plans are not yet stamped into terrain or invoked automatically by chunk generation/streaming. Building blocks, roads, landmarks, chunk-ready scheduling, generated-village persistence/duplicate suppression, and in-world visual acceptance remain pending.
- **Validation:** CI run [48381949541](https://github.com/ReMahmoud98/Rustoria/actions/runs/48381949541) passed Rust fmt/check/Clippy/tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF exports. APK smoke was skipped.
- Validated code head: `15d155e131669911534179af937f9f3cc308b877`.


## Transactional village terrain stamping — 2026-12-09

- [x] Added `stamp_village_plan` to stamp house floors/walls/roofs, door/window openings, profession workstation markers, dirt paths, and a central stone gathering well.
- [x] Preflights every target block and loaded chunk before edits; rejects obstructed building sites and oversized/invalid plans.
- [x] Applies edits through `GameplayWorldAccess` so runtime dirty tracking and mesh invalidation remain authoritative; if an edit fails, prior edits are rolled back in reverse order.
- [x] Added tests for loaded-world stamping, building/roof/well placement, missing-chunk preflight, and obstruction rejection without partial edits.
- [ ] Stamping is not yet invoked automatically by terrain chunk generation/streaming, and generated-village plans are not yet persisted or deduplicated across reloads. Biome-specific materials, farms, decorative blocks, and actual on-device world acceptance remain pending.
- **Validation:** CI run [48383076600](https://github.com/ReMahmoud98/Rustoria/actions/runs/48383076600) passed Rust fmt/check/Clippy/tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks. APK smoke was skipped.
- Validated head: `52c37d89c4304843a074bda6ae25fe7b0c3234f1`.


## Built-in item browser page bridge and Android UI — 2026-12-10

- [x] Reused the existing immutable `ItemBrowser` index in `BaseGameContent`; no duplicate item/recipe catalogue was introduced.
- [x] Added a bounded Rust-owned native-session page feed with stable item and texture keys, category, stack limit, recipe-output links, recipe-ingredient links, and total/page metadata.
- [x] Added the JNI `nativeItemBrowserPage` bridge and synchronized Java adapter. Android forwards query/category/page parameters and receives read-only rows.
- [x] Added the in-game searchable item-browser panel with All/Blocks/Tools/Items filters and bounded Previous/Next paging. The UI displays item key, texture key, category, stack limit, and recipe-link counts.
- [x] Added regression coverage for case-insensitive filtering, category filtering, invalid categories, stable keys, and the maximum page bound.
- **Validation:** CI run [48497264904](https://github.com/ReMahmoud98/Rustoria/actions/runs/48497264904) completed successfully on `67c40c8a790051e8a95f61be115042a53154e81c`: Rust formatting, workspace tests/checks/Clippy, Android JVM tests, ARMv7 and x86_64 native builds, and JNI/ELF export checks passed. APK packaging and on-device interaction/visual acceptance were skipped and remain unverified.
- [ ] Rich recipe detail/ingredient breakdown, localized display names/icons, and physical-device touch/keyboard/visual acceptance remain future work.


## Full recipe detail browser — 2026-12-10

- [x] Added a bounded Rust-native query for recipes producing or consuming a selected stable item key. It reuses the compiled `ItemBrowser` links and authoritative `ItemRegistry` recipe definitions; no duplicate recipe catalogue is created.
- [x] Returned recipe key, output item, output count, and ingredient stable keys/counts in a bounded read-only feed (maximum 32 records per direction).
- [x] Added JNI export `nativeItemBrowserRecipes`, synchronized Java adapter, and required-symbol CI verification.
- [x] Added tap-to-expand item-browser rows showing recipes that make the selected item and recipes that use it, including ingredients and quantities.
- [x] Added Rust regression coverage for real planks/log recipe input/output details and invalid item/direction handling.
- **Validation:** CI run [48498245474](https://github.com/ReMahmoud98/Rustoria/actions/runs/48498245474) passed formatting, workspace checks, Clippy, all Rust tests (106 engine tests including the new recipe test), Android JVM tests, ARMv7 and x86_64 native builds, and JNI/ELF export verification. APK packaging and physical-device UI acceptance were skipped and remain unverified.
- [ ] Localized item/recipe display names, icons, visual recipe diagrams, and physical-device touch/keyboard acceptance remain future work.

## Bounded village chunk-footprint API — 2026-12-10

- [x] Added `village_plan_chunk_positions` to derive the exact 8x8 (64 chunk) chunk-coordinate envelope for a 128x128 village region, in stable X/Z order.
- [x] Validates the plan's region origin before returning positions and uses checked arithmetic plus Euclidean chunk coordinates, including negative world regions.
- [x] Exported the API and added regression coverage for the 64-chunk cap, deterministic ordering, negative coordinates, and malformed-plan rejection.
- [x] Made village stamping retry-safe: already-present blocks matching the deterministic plan are accepted as unchanged, while conflicting non-air blocks still reject the site.
- [x] Added a regression check that stamping the same plan twice produces zero additional block changes.
- [x] Added a terrain-aware planning entry point that samples a 3x3 surface-height grid, rejects excessive height spread, derives the center biome, and maps Plains/Forest/Desert to the existing Plains/Taiga/Desert village registry families.
- [x] Added chunk-scoped edit generation that filters edits before materializing the bounded per-chunk result, rather than constructing the entire region edit map for every chunk request.
- [x] Added atomic stamp_village_plan_chunk; it preflights only the requested resident chunk, rolls back edits on failure, accepts already-matching blocks, and does not require neighboring chunks to be loaded.
- [x] Extended villager persistence to RVIL v3 with a bounded, deterministic 32-region ledger. Each region stores a 64-bit chunk-completion mask and population activation flag; region coordinates are range-checked, and RVIL v1/v2 remain readable.
- [x] GameSession now stamps a single chunk transactionally and records its completion only after the edit succeeds. Population activation is rejected until all 64 chunk bits are complete, and duplicate activation remains blocked after save/restore.
- [ ] Multi-region background scheduling when the player leaves a region, retry/rejection persistence for obstructed sites, biome-specific structure materials, and in-world acceptance remain pending. NativeTerrainSession drives only the player's current region; the chunk streamer itself does not own village policy.


## Large-batch execution roadmap — 2026-12-10

This is the ordered implementation plan for the remaining base-game work. Existing systems are to be extended in place; do not recreate registries, managers, render paths, or save formats where an owned implementation already exists.

### Phase A — World and village generation
- [x] Deterministic village planning from seed and region coordinates.
- [x] Derive settlement biome and median site height from the existing terrain generator.
- [x] Reject unsuitable high-relief sites before producing a plan.
- [x] Generate stable per-chunk edit batches and stamp a single resident chunk transactionally.
- [x] Persist generated-region population identities and prevent duplicate villager spawning after restore.
- [x] Add an owner-thread native-session scheduler that processes at most two already-resident village chunks per gameplay frame without forcing all 64 chunks into memory.
- [x] Persist a 64-bit per-region chunk-completion mask and gate population activation until all 64 chunk stamps are committed.
- [ ] Replace placeholder block shells with registered biome-specific houses, farms, roads, landmarks, interiors, and workstation blocks.
- [ ] Add site collision, water, protected-area, and neighboring-structure spacing checks.

### Phase B — Village life and social simulation
- [ ] Bind each villager to a persistent home/building ID and a real registered workstation block.
- [ ] Add workstation discovery, ownership, job availability, and deterministic job assignment.
- [ ] Complete path navigation with collision, door handling, unloaded-chunk waiting, and bounded path recalculation.
- [ ] Implement production/trade inventory flows and profession-specific work outcomes.
- [ ] Expand daily schedules, household grouping, village reputation, quests, and event reactions.
- [ ] Wire the existing relationship/marriage state into actual dialogue, interaction UI, and save-safe household behavior.
- [ ] Render the existing appearance variants with final original meshes, skins, animation, and equipment.

### Phase C — Entities, creatures, combat, and projectiles
- [ ] Audit every registered entity against spawn rules, AI state, persistence, hitboxes, drops, and renderer snapshots.
- [ ] Complete passive/neutral/hostile behavior, navigation, target selection, group reactions, and despawn rules.
- [ ] Connect boss encounter definitions to in-world triggers, phases, attacks, rewards, and persistent completion.
- [ ] Complete projectile collision against blocks/entities, damage, knockback, owner attribution, and lifetime cleanup.
- [ ] Add weapon/tool combat properties and armor/damage mitigation through the existing stable item registry.
- [ ] Add bounded spawn budgets and simulation-distance policies for low-memory Android devices.

### Phase D — Blocks, resources, crafting, and survival
- [ ] Audit all registered blocks, ores, resources, drops, hardness, harvest tiers, and tool durability.
- [ ] Connect cave/ore generation to the full resource catalogue while preserving terrain-version compatibility.
- [ ] Complete farming, crops, food processing, cooking, hunger, and survival effects.
- [ ] Expand crafting/recipes and verify every recipe has valid registered inputs/outputs and usable UI presentation.
- [ ] Add container/storage blocks and transactional inventory/world interactions.

### Phase E — Rendering, Android, and performance
- [ ] Finish entity/villager/projectile draw submission from bounded Rust snapshots.
- [ ] Replace placeholder atlas tiles with original reviewed art and complete material/animation variants.
- [ ] Complete lighting propagation and material transparency/cutout policy without exceeding GPU memory budgets.
- [ ] Finish HUD, inventory, crafting, pause/settings, touch controls, and villager interaction UI with Rust-owned state.
- [ ] Add save/load/world-list flows, recovery behavior, and Android lifecycle handling.
- [ ] Profile generation, meshing, draw submission, simulation, and memory on constrained ARM devices.

### Phase F — Integrated acceptance
- [ ] Run one consolidated Rust format/check/Clippy/test pass after each large implementation batch.
- [ ] Run Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks.
- [ ] Package and smoke-test the APK where the workflow supports it.
- [ ] Record emulator/physical-device checks separately; never claim device acceptance from CI-only results.
- [ ] Update this checklist and renderer/ownership docs with exact implemented scope and remaining limitations.

Execution policy: accumulate related source changes before launching the consolidated validation run. Do not report queued or running CI as passed, and do not treat a public API or data model as complete gameplay integration.

### Village generation batch validation — source commit 9e13354e6bccbecc878bbb4bf26bf6490b03a84e
- [x] CI run [48502447148](https://github.com/ReMahmoud98/Rustoria/actions/runs/48502447148) completed successfully: Rust formatting, workspace checks, Clippy, and all Rust tests passed.
- [x] Android JVM unit tests passed.
- [x] Android ARMv7 and x86_64 native builds passed, including JNI/ELF export verification.
- [ ] Android smoke APK packaging was skipped by the workflow; emulator GLES execution and physical-device acceptance remain unverified.



## Current continuation batch — mainline recovery and renderer/UI migration (2026-12-10)

### Baseline recovery
- [x] Re-read the live `main` head; the supplied checkpoint `55fd98d` is an ancestor, not the current branch head.
- [x] Confirmed latest tree contains 181 tracked paths and the existing renderer, gameplay, UI-presentation, inventory, crafting, controls, and content-registry systems.
- [x] Inspected CI run `48502702963`: formatting, workspace check, Clippy, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF checks passed; one asynchronous mesh-reuse test failed.
- [x] Hardened the failing test's wait condition with a bounded two-second deadline and scheduler-friendly sleep instead of a fixed yield-only iteration count. This is a test-stability change, not a claim that CI is fixed.
- [ ] Re-run the consolidated CI after the next coherent source batch and confirm the mesh-reuse test is stable.

### Next implementation batch — renderer contract and player UI policy
- [x] Audit actual remaining Java GLES calls against `crates/renderer/src/gles.rs`; the inspected gameplay renderer activity contains no direct GLES calls, while Rust owns the context-bound GLES execution path.
- [ ] Complete Rust-owned shader/program configuration descriptors (shader kind, attribute/uniform contract, fixed locations, and validation); keep Android limited to EGL context lifecycle and JNI forwarding.
- [ ] Move remaining target-outline draw parameters and HUD geometry/style constants into the existing Rust renderer/UI policy modules; do not create duplicate layout registries.
- [ ] Extend `crates/engine/src/ui_presentation.rs` with bounded declarative descriptors for inventory, crafting, pause/settings, and item-browser panels; keep Android view construction as a platform adapter.
- [x] Route touch action IDs, gesture thresholds, pointer limits, and control-state transitions through the existing `crates/gameplay/src/controls.rs` API; Java collects MotionEvent data and forwards it.
- [x] Add Rust tests for descriptor bounds, stable IDs, invalid input rejection, panel visibility transitions, and touch cancellation/multi-pointer edge cases.
- [x] Update JNI ABI symbol checks only for genuinely new bridge functions; no duplicate wrappers were introduced in this batch.
- [x] Update renderer ownership and mainline audit docs with exact ownership after implementation.

### Subsequent large batches
- [ ] Complete world-generation integration: deterministic caves/ores/structures, chunk-scoped stamping, persistent region scheduling, and retry-safe generation.
- [ ] Expand built-in entities/creatures/AI/combat/projectile collision and persistence using existing entity/session registries.
- [ ] Expand registered blocks/items/recipes/farming/containers/survival without replacing the stable content keys or save codecs.
- [ ] Complete material atlas upload, per-face textures, lighting, transparency/cutout, and water rendering within existing GPU budgets.
- [ ] Finish world create/open/resume/recovery and connect save worker lifecycle to the Android product flow.
- [ ] Run consolidated CI, opt-in APK/emulator workflow, and separately documented physical ARMv7 acceptance.

Execution cadence: implement the whole renderer/UI policy batch before running the comprehensive validation matrix. Do not mark any item complete until its Rust-to-Android integration and tests are present.


## Touch-policy ownership increment — 2026-12-10
- [x] Exported the existing Rust `MAX_TOUCH_POINTERS` value through the existing gameplay UI limits JNI contract; no new JNI symbol or duplicate policy was added.
- [x] Android now sizes its reusable pointer buffer, clamps incoming pointer samples, and validates the count using the Rust-provided limit.
- [x] Added a Rust regression assertion that the exported touch pointer limit remains within the bounded Android bridge range.
- [ ] Validate this increment together with the complete renderer/UI batch; no new test result is claimed here.


## Rust-owned HUD theme increment — 2026-12-10
- [x] Added a single Rust-owned ARGB palette and typography contract in `crates/engine/src/ui_presentation.rs`.
- [x] Exposed the bounded style array through the existing NativeTerrainBridge boundary with a required-symbol CI guard.
- [x] Replaced Java-owned HUD colors and font sizes in `GlesPreviewActivity` with values returned by Rust; Android retains native view creation and dp-to-pixel conversion.
- [x] Added Rust regression coverage for style-array shape, nonzero colors, and positive bounded typography values.
- [ ] Validate the consolidated renderer/UI batch with the full CI matrix; emulator rendering and physical-device visual acceptance remain separate gates.


### Validation follow-up — 2026-12-10
- [x] Corrected the HUD ARGB literal width/type and aligned the Rust style table with rustfmt after CI identified the exact issues.
- [ ] Await the consolidated CI run on the corrected mainline head; earlier failed runs are not evidence of success.


## Target outline policy increment — 2026-12-10
- [x] Centralized outline color, atlas sentinel, line width, depth comparison, and depth restoration policy in the existing Rust target-outline module.
- [x] Packed the explicit untextured sentinel into each outline vertex, matching the terrain shader contract.
- [x] Updated the Rust GLES execution path to map the Rust policy to context-bound GLES state changes.
- [x] Added regression coverage for outline render policy and packed sentinel.
- [ ] Validate with the next consolidated Rust and Android ABI run; visual GLES acceptance remains device-side.


## Shader program contract increment — 2026-12-10
- [x] Added immutable Rust contracts for terrain, dropped-item, and villager shader programs.
- [x] Centralized fixed attribute bindings and required uniform contracts.
- [x] Added pre-link validation for required source symbols and duplicate names/locations.
- [x] Updated all three GLES program creation paths to consume the Rust contracts and shared attribute-binding helper.
- [ ] Validate with the next consolidated Rust and Android ABI run.


## Item-browser panel policy increment — 2026-12-10
- [x] Extended the existing Rust HUD layout contract with bounded item-browser panel, search, tab, result-row, and launcher geometry.
- [x] Moved item-browser launcher/title/close/search-hint strings into the Rust static HUD label contract.
- [x] Updated the Android adapter to consume the new Rust layout and label values rather than duplicating these constants and strings.
- [x] Added Rust regression coverage for the expanded layout array and item-browser labels.
- [ ] Validate the consolidated Rust, JVM, ARMv7/x86_64, and JNI/ELF matrix.


## Item-browser text contract follow-up — 2026-12-10
- [x] Completed the Rust static label array for all item-browser controls: launcher, title, close, search hint/action, categories, and paging.
- [x] Android now consumes Rust-owned category and paging labels rather than embedding those strings in the view adapter.
- [x] Expanded JNI label-array validation to the exact 17-entry Rust contract.
- [ ] Validate the full batch; no test result is claimed until CI completes.


### Consolidated renderer/HUD batch — follow-up fixes
- [x] Resolved the Rust HUD static-label count mismatch found by Android ABI compilation; the item-browser adapter now receives all 17 declared labels.
- [x] Corrected the formatting changes reported by rustfmt in the shader-contract and target-outline modules.
- [x] Restored the intended newline escapes in static HUD text.
- [ ] Re-run CI on the latest main commit and verify all Rust, JVM, Android ABI, and JNI/ELF jobs.


### Formatting validation follow-up — shader descriptors
- [x] Applied rustfmt's exact block indentation and trailing-comma requirements reported by CI.
- [ ] Confirm the latest consolidated CI completes on the corrected mainline head.


### Clippy policy follow-up
- [x] Removed the obsolete shader-test helper after outline raster policy moved into its dedicated Rust module.
- [x] Changed the outline restoration assertion to validate the policy through a runtime test helper, avoiding a constant-assertion lint.
- [ ] Confirm the latest Clippy, Rust tests, Android JVM, and native ABI checks on the new main head.


## Completed renderer/UI ownership batch — 2026-12-10

- [x] Target-outline geometry now writes the explicit atlas-untextured sentinel and owns its color, line width, depth comparison, and restoration policy in Rust.
- [x] Terrain, dropped-item, and villager shader programs now use validated Rust-owned source/interface contracts and shared attribute-binding metadata.
- [x] HUD theme and typography are sourced from Rust; item-browser dimensions, spacing, launcher placement, and text labels/categories/paging are sourced from Rust.
- [x] Touch pointer limits are exported from the existing Rust gameplay UI contract and consumed by Android buffer sizing and pointer clamping.
- [x] Existing inventory/crafting/pause state, item-browser queries, recipe detail resolution, and inventory transfers remain authoritative in Rust; Android remains a view/input adapter.
- [x] CI run [48507384919](https://github.com/ReMahmoud98/Rustoria/actions/runs/48507384919) completed successfully on commit `6c0a4c069315eddf1a6525edc375441996ac2dd4`: formatting, workspace check, Clippy, all Rust tests, Android JVM tests, DocumentsProvider source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks passed.
- [x] Rust test output reported 649 passed tests across the non-empty test suites, with zero failures.
- [ ] Android APK packaging, emulator GLES visual execution, and physical-device performance/visual acceptance remain unverified.


## Villager dialogue and quest bridge increment — 2026-12-10
- [x] Added a bounded Rust-owned dialogue row for a registered villager: entity, profession, activity, relationship points, interaction count, quest state, marriage state, and appearance.
- [x] Exposed the dialogue row through one JNI export and the existing NativeTerrainBridge API; duplicate JNI definitions were removed.
- [x] Exposed quest offer and quest completion through NativeTerrainSession, JNI, and the Java bridge. Successful mutations advance the gameplay revision so save snapshots can observe the updated state.
- [x] CI run [48515513057](https://github.com/ReMahmoud98/Rustoria/actions/runs/48515513057) passed formatting, workspace check, Clippy, Rust tests, Android JVM tests, DocumentsProvider source compilation, ARMv7/x86_64 native builds, and JNI/ELF export verification on commit `b18ef9a0c105756faa0326cc23e569d7a3974879`.
- [ ] Android dialogue panel/view wiring, in-world villager targeting/selection, visual acceptance, and APK packaging remain separate unfinished work.


# Mainline continuation plan — 2026-12-10 (live checkpoint)

Verified repository head at plan creation: `b18ef9a0c105756faa0326cc23e569d7a3974879` on `main`.
The supplied checkpoint `55fd98da46bdfaa9994a4127e55a937d65ac4107` is an ancestor; do not reset or replay it.
Latest push workflow checked: run `48515513057`, conclusion `success`. This is CI evidence only; it does not imply APK packaging, emulator execution, or physical-device acceptance.

## Execution rules for the next implementation batches

- Work directly on `main`; never create or switch to another branch.
- Before each batch, read the current head and inspect only the relevant existing implementation and tests.
- Reuse existing registries, session ownership, save envelopes, renderer contracts, and JNI entry points. Do not introduce parallel managers or duplicate constants.
- Accumulate a coherent batch of implementation and regression tests. Run the comprehensive validation matrix at the batch boundary, not after every small edit.
- Keep Android limited to lifecycle, native view creation, touch-event collection, SAF primitives, EGL/GLES context-bound calls, and JNI transport.
- Do not describe source presence or CI compilation as in-game/device verification.

## Batch A — Finish the built-in villager interaction product loop

- [ ] Add a Rust-owned target-selection query that resolves the nearest eligible villager from the authoritative player pose, with a strict interaction-distance bound and deterministic tie-breaking.
- [ ] Expose the selected villager's stable ID and bounded presentation state through the existing native-session/JNI ownership path; reject stale IDs and non-villager entities.
- [ ] Extend the existing Rust HUD presentation contract with villager panel labels, action IDs, dimensions, and layout metrics; keep the existing palette/metrics arrays stable or version their bridge contract deliberately.
- [ ] Add an Android villager panel using existing Rust-provided descriptors. Android may construct views and forward taps, but must not decide eligibility, relationship progression, quest state, marriage rules, or rewards.
- [x] Wired Talk, Follow, Stay, Directions, Offer Quest, Accept Quest, and Deliver Quest into the visible villager panel with state refresh from Rust. Marriage proposal/accept/cancel/divorce actions remain open.
- [x] Replaced quest-flag-only completion with a deterministic built-in delivery objective (3 logs for 2 bread), registered-item validation, and atomic inventory/reward commit through the authoritative GameSession; Java only forwards Offer/Accept/Deliver actions.
- [ ] Persist quest progress with a backward-compatible versioned save payload and add migration/corruption/duplicate-completion tests.
- [ ] Add coverage for distance boundaries, target switching, stale entity IDs, youth/adult eligibility, relationship thresholds, repeated quest completion, insufficient items, and save/restore.
- [ ] Render the interaction panel only when the Rust target query reports an eligible villager; ensure it closes or refreshes on target loss, pause, and world-session replacement.

## Batch B — Close creature AI, combat, and projectile integration gaps

- [ ] Move remaining maximum-health bounds, natural-spawn policy, and attack cooldown/behavior parameters into the existing EntityRegistry definitions without changing stable content keys or legacy save tags.
- [ ] Add archetype-specific bounded AI state machines for the registered built-in mobs; keep simulation fixed-step, deterministic, and capped by existing entity budgets.
- [ ] Integrate player melee/ranged actions with Rust inventory validation, projectile definitions, cooldowns, and authoritative entity damage.
- [ ] Add projectile save/restore only for projectiles whose gameplay semantics require persistence; preserve transient behavior for short-lived effects.
- [ ] Add explicit death/drop/knockback events and connect them to the existing dropped-item manager and save revision tracking.
- [ ] Add encounter phase/defeat/reward integration to the authoritative session and define persistence/recovery behavior for active boss encounters.

## Batch C — Complete deterministic structures and terrain integration

- [ ] Replace the generic structure shell with bounded authored templates/pieces for the existing structure catalogue.
- [ ] Stamp pieces through GameplayWorldAccess/TerrainRuntime using transactional chunk edits, deterministic region ownership, and cross-chunk continuation records.
- [ ] Persist structure placement/completion state and prevent duplicate stamping after reload or chunk regeneration.
- [ ] Connect village and structure planners to generation/streaming without force-loading chunks or bypassing memory budgets.
- [ ] Expand terrain biomes/climate blending and vegetation variants while preserving saved terrain algorithm versions; any intentional generation change must bump the algorithm version and retain old-version generation behavior.
- [ ] Add generation tests for negative coordinates, chunk-order independence, cancellation, region boundaries, obstruction, retry, and save/reload.

## Batch D — Finish materials, lighting, and visual systems

- [ ] Complete atlas-backed item geometry and remove placeholder item-color presentation where atlas regions already exist.
- [ ] Add bounded block light and sky light data/propagation with explicit chunk-edge invalidation and persistence/versioning.
- [ ] Add water and transparent geometry ordering without regressing opaque terrain or cutout foliage.
- [ ] Add material variants, animated textures, particles, and day/night presentation under the existing GPU/CPU budgets.
- [ ] Keep all shader/material/vertex policy in Rust; Android performs only context-bound GLES operations.
- [ ] Validate shader compilation and render output on GLES2 emulator/device; host tests alone are insufficient for visual acceptance.

## Batch E — Android launcher, world lifecycle, and release gates

- [ ] Replace the diagnostic-first home surface with the Rust-owned launcher flow: create, list, rename/delete, resume last played, open, and recover worlds.
- [ ] Keep SAF URI/document operations in the Android adapter while Rust owns world IDs, catalogue policy, save protocol, and recovery decisions.
- [ ] Add explicit loading/error/progress states and cancellation for world open/generation/save operations.
- [ ] Run opt-in APK packaging and connected Android instrumentation, including DocumentsProvider fault/revocation cases.
- [ ] Perform physical ARMv7 acceptance for install/launch, JNI load, GLES context loss/resume, touch, villager interaction, save/reopen, memory, thermal behavior, and sustained frame pacing.
- [ ] Record device model, Android version, ABI, test build SHA, measured frame-time/PSS/GPU budget, and all failures; do not infer device support from cross-compilation.

## Verified starting point and known gaps

- [x] Latest mainline renderer/HUD policy batch is present: Rust shader-program contracts, target-outline policy, HUD theme/typography, item-browser presentation, and touch-pointer limits.
- [x] Existing villager quest/marriage/session methods and JNI wrappers are present, including `nativeOfferVillagerQuest` and `nativeCompleteVillagerQuest`; the missing piece is a player-facing target/interaction panel and a complete objective/reward loop.
- [x] Terrain algorithm v5 already includes deterministic biomes, bedrock, caves, ores, tree density, and expanded underground chambers. Do not reimplement these; focus on integration/coverage and future biome expansion.
- [x] Automatic village chunk stamping/population scheduling is present in the engine session path, with bounded work and persisted region progress.
- [ ] Generated structures still need authored pieces, stamping, cross-chunk persistence, and duplicate suppression.
- [ ] Creature AI is not yet complete for all registered archetypes; registry-driven health/spawn/behavior migration remains open.
- [ ] Projectile item-action wiring, persistence decisions, and complete visual presentation remain open.
- [ ] APK packaging, emulator execution, and physical-device acceptance remain open.

## Batch validation gate

At the end of each coherent batch, run and record:
1. `cargo fmt --all -- --check`
2. `cargo check --workspace`
3. `cargo clippy --workspace --all-targets -- -D warnings`
4. `cargo test --workspace`
5. Android JVM unit tests and instrumentation-source compilation.
6. ARMv7 and x86_64 native builds plus JNI/ELF export verification.
7. The opt-in APK/emulator workflow when the batch touches Android UI, SAF, lifecycle, or GLES integration.

A failed or skipped gate must remain explicitly marked as failed or unverified. Update this checklist only after inspecting the actual workflow result.


## Villager interaction targeting — implementation increment

- [x] Added `VillagerManager::nearest_villager` as a deterministic, bounded Rust query over registered villager presentation snapshots.
- [x] Rejects non-finite origins/radii and negative radii; ignores non-finite computed distances and enforces the inclusive interaction radius.
- [x] Uses distance ordering with stable entity-ID tie-breaking; added regression coverage for nearest selection, out-of-range rejection, and invalid radius rejection.
- [x] Forwarded the target query through `NativeTerrainSession` and JNI, then exposed it through the existing synchronized Android bridge.
- [x] Added the Rust-backed nearby-villager panel and wired Talk, Follow, Stay, and Ask Directions through the existing authoritative JNI/session path; the target is revalidated within 4 blocks before every action.
- [ ] Add player-facing objective-backed quest and marriage actions after their complete progression/reward rules are implemented.
- [x] Added the first objective/item/reward-backed delivery quest and atomic inventory completion; further profession-specific quest variety remains future work.
- Implementation commit: `93e929418b713a3a61e01c9938b32b671348c90d`.
- Validation is deferred to the end of Batch A; this code change has not yet been compiled or tested in CI.


### Villager targeting bridge — source integration increment

- [x] Added the Rust gameplay-session forwarding API for nearest registered villager selection.
- [x] Added the native-session query using the authoritative Rust player position; Android cannot spoof the targeting origin.
- [x] Added the JNI export and synchronized `NativeTerrainBridge.nearestVillager(maxDistance)` wrapper.
- [x] Added the new JNI symbol to the ARMv7/x86_64 ELF export and Java declaration guard in CI.
- [x] Extended the native-session regression test to verify in-range selection and out-of-range rejection.
- [x] Built and executed the configured Batch A validation matrix on commit `3bffad0067ee420d935fa2f7a681d129630d3e2b`; see CI run `48518165967`.
- [ ] Connect the query to a Rust-described player-facing villager panel and wire the existing quest/marriage methods to UI actions.
- Implementation commits: `7a99ef32df8da51d2cbaa3e17318df30e5e47db4`, `6f15b56c04c9aed08fbe8a597706f51d3df289bb`, `8602d349ec7b747cdc5c12c61c35004152de1479`, `1e775acfc5c9f47d1835a8b527835f1a503d706b`, `853563efcbb03c7d531afeeb82805a96cb164eed`, `01579c8994f3be08dd39351a4d6893e0dd8ab224`.
- **Validation status:** not yet run after these source changes; no compile/test success is claimed.


### CI findings and corrective follow-up — 2026-12-10

- [x] Inspected failed run `48516385335`: formatting failed in two Rust files and ARMv7 compilation found that `PlayerState.position` is a field, not a method.
- [x] Applied rustfmt-equivalent corrections (commit `bc25d98617f7285166ecca6c863911cbc8994bef`).
- [x] Corrected authoritative player-position access to `.player().position` (commit `eb280d45234bd66c0211d94a8567a0a295b25341`).
- [x] Expanded target-selection tests for equal-distance stable-ID tie-breaks, inclusive radius boundary, non-finite origin, and negative radius (commit `dbc81c1fbd00fbc5bd5f2dfca02fef31c87deb99`).
- [ ] Re-run full CI on the current head `dbc81c1fbd00fbc5bd5f2dfca02fef31c87deb99`; the run observed so far was still executing against its parent commit and is not evidence for the current head.
- [x] Villager target selection passed Rust formatting, workspace check, Clippy, tests, Android JVM/instrumentation-source checks, ARMv7/x86_64 builds, and JNI/ELF export verification in CI run `48518165967`.


- [x] Follow-up compile log from run `48516696605` exposed the remaining API mismatch: player position is already a `Vec3`, and tests must mutate it through `GameSession::player_mut()`.
- [x] Corrected native target origin to use the `Vec3` field directly and corrected the native-session test setup via `player_mut().position` (commit `f59cacf405a04f1b9db10a5c1d2d380a49a475ad`).
- [ ] Await and inspect CI for the current main head; the failed run above targets the prior commit and does not validate this correction.


## Full source audit and villager quest action guard — 2026-12-10

- Audited the complete repository tree (181 entries), the Rust workspace modules, Android Java/JNI and test sources, build configuration, CI workflow, and current execution/renderer/product documents. No source-level `TODO`, `FIXME`, `todo!`, or `unimplemented!` placeholders were found in the audited implementation files.
- Found and fixed an actionable quest-state flaw: `GiveQuestReward` was advertised as a normal profession interaction, allowing the action to be invoked directly and grant relationship points outside the quest-completion path. Removed it from every profession's available interaction set and added a regression assertion that direct invocation returns `InteractionUnavailable` without changing relationship points.
- Latest validated code head: `3bffad0067ee420d935fa2f7a681d129630d3e2b`.
- CI run [48518165967](https://github.com/ReMahmoud98/Rustoria/actions/runs/48518165967) passed formatting, workspace check, Clippy with warnings denied, all Rust tests, Android JVM storage tests, DocumentsProvider instrumentation-source compilation, ARMv7 and x86_64 native builds, and JNI/ELF export verification.
- APK packaging was skipped by workflow policy. This audit does not claim APK, emulator, physical-device GLES, SAF provider durability, or ARMv7 performance acceptance.
- Confirmed remaining product gaps rather than treating source stubs/bridges as completed gameplay: villager interaction panel and objective/item/reward-backed quests; full archetype AI/combat integration; projectile action/persistence/visual integration; authored and persistent structures; lighting/water/material polish; launcher lifecycle completeness; and real-device acceptance.
- The Java GLES activity still contains Android-native gameplay view construction and rendering-loop orchestration. This remains a documented Rust-only migration gap; do not claim the full Rust-only architecture gate is complete.
- The JNI and GLES FFI modules necessarily contain unsafe boundary operations; those are platform-boundary code and require continued ownership/lifetime review. No new unsafe gameplay logic was introduced in this batch.


## Nearby villager interaction panel — 2026-12-10

- [x] Added an in-game Villager entry point and compact interaction panel to the existing GLES activity.
- [x] Panel resolves the nearest registered villager within 4 world blocks using the authoritative Rust player position and displays Rust-owned profession, activity, relationship, interaction count, quest, and marriage state.
- [x] Wired Talk, Follow, Stay, and Ask Directions to existing Rust interaction IDs through the synchronized native bridge; Java is limited to view construction, presentation mapping, and event forwarding.
- [x] Revalidates that the selected villager remains the nearest registered target within the interaction radius before every action, preventing stale-panel interactions after the player moves away.
- [x] Android source/JVM checks, Rust format/check/Clippy/tests, ARMv7 and x86_64 builds, and JNI/ELF export verification passed on commit `af00af3e9d4edbe7c1366cd392941a6fad636bd6` in CI run [48519757797](https://github.com/ReMahmoud98/Rustoria/actions/runs/48519757797).
- [ ] Quest objective/item/reward loop remains incomplete; the panel reports quest state but intentionally does not expose a fake completion button.
- [ ] Marriage proposal/acceptance UI remains open; existing Rust APIs are not presented as a complete player-facing flow.
- APK packaging and real-device GLES acceptance remain unverified because the smoke APK job is skipped by workflow policy.


## Objective-backed villager delivery quest — 2026-12-10

- [x] Added stable-key inventory quantity queries and exact multi-slot consumption; insufficient quantities leave every slot unchanged.
- [x] Added the first deterministic delivery objective: deliver 3 `rustoria:log` and receive 2 registered `rustoria:bread`.
- [x] Completion preflights a cloned inventory, consumes the required logs, inserts the reward, and only then changes the villager quest state. Missing items, unavailable inventory, or insufficient reward capacity cannot partially mutate the live inventory or complete the quest.
- [x] Initialized the registered content inventory for newly created native worlds so the first-session inventory and quest systems share the same authoritative Rust state.
- [x] Added Offer, Accept, and Deliver actions to the in-world villager panel; Android forwards actions and displays Rust-returned state only.
- [x] Added regression tests for multi-slot exact consumption, insufficient delivery items, reward-capacity failure, and successful delivery/reward/state transition.
- [x] Existing save compatibility is preserved: accepted quest flags remain in the existing villager save payload and player inventory remains in the existing player save payload; no new save version or unstable presentation IDs were introduced.
- [x] CI run [48522088851](https://github.com/ReMahmoud98/Rustoria/actions/runs/48522088851) passed formatting, workspace check, Clippy with warnings denied, all Rust tests (654 passed across non-empty suites), Android JVM storage tests, DocumentsProvider instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF export verification on commit `3ba962ea76a92776389d676801dc5892ed8f228d`.
- [ ] APK packaging, emulator execution, and physical-device GLES/interaction acceptance remain unverified; the smoke APK job was skipped by workflow policy.
- [ ] Save/restore regression coverage for an accepted delivery quest, duplicate-delivery rejection, and broader profession-specific quest catalogue remain follow-up work.


## Quest persistence and replay-safety follow-up — 2026-12-10

- [x] Added a gameplay regression test that completes the built-in villager delivery quest, serializes entity and villager state independently, restores both against the existing base-game registry, and restores the saved content inventory.
- [x] The test verifies the completed quest remains completed after restore, the original reward remains present, and a later duplicate completion attempt cannot consume newly acquired logs or grant another reward.
- [ ] Run and inspect the full CI matrix for this test before marking the regression gate complete.
- Implementation commit: `5bdf8e660711e60aaaf063d55077cf9a447d4334`.

## Next execution batches — ordered, avoid duplicate implementation

### Batch B — Rust-owned gameplay presentation and input
- [x] Replace hard-coded villager panel labels, objective text, prompts, action descriptions, and feedback with bounded Rust presentation rows and stable HUD labels.
- [x] Inventory/crafting/pause panel state transitions and selection policy are owned by existing Rust HUD/session models; Android only creates native views and forwards bounded actions.
- [x] Touch gesture arbitration (tap/hold/drag/pointer cancellation) uses the Rust controls tracker and bounded policy; Android collects MotionEvent samples and forwards them without duplicate gameplay thresholds.
- [x] Rust tests cover invalid/stale villager targets, overlay transitions and input gating, gesture cancellation/pointer ownership, and inventory/crafting selection edge cases.

### Batch C — world simulation and content integration
- [ ] Audit all registered creature archetypes against spawn rules, health, damage, drops, navigation, and AI behavior; implement missing behaviors in existing Rust managers rather than parallel systems.
- [ ] Connect projectile item actions to authoritative inventory consumption, collision, damage, persistence, and renderer snapshots.
- [ ] Expand objective-backed villager quests through registry-driven profession definitions, keeping reward/item consumption atomic and save-compatible.
- [ ] Complete generated structure stamping, cross-chunk ownership, duplicate suppression, and persistence using existing structure/village ledgers.
- [ ] Extend terrain/biome/cave/ore tests and only add new generation behavior where current algorithm coverage shows a real gap.

### Batch D — renderer and presentation completeness
- [ ] Audit the existing atlas/material pipeline and implement missing face materials, lighting, transparency, water, and visual variants without replacing the packed vertex/GPU residency contracts.
- [ ] Add bounded Rust-owned animation/model state for creatures and villagers, then connect existing CPU mesh generation to GPU residency and draw planning.
- [ ] Add renderer regression coverage for EGL context loss/re-upload, resource retirement, atlas/material bounds, and transparent geometry.

### Batch E — launcher, persistence, and device acceptance
- [ ] Complete Android launcher first-run, world create/open/resume, cancellation, loading/error/progress, and recovery flows while keeping world decisions in Rust.
- [ ] Add end-to-end committed snapshot coverage for player inventory, entity population, villager quest/social state, dropped items, and generated-region progress.
- [ ] Run opt-in APK packaging and emulator instrumentation for SAF, EGL lifecycle, touch, save/reopen, and gameplay panels.
- [ ] Perform physical-device acceptance on constrained ARMv7 hardware; record build SHA, device/OS/ABI, frame-time, PSS, GPU budget, thermal behavior, and long-session save/reload outcomes.

**Execution rule:** complete a coherent batch before running the full validation matrix. Do not claim APK, emulator, GLES visual, or physical-device success from host tests or ABI cross-builds.


## Rust-owned villager panel presentation — 2026-12-10

- [x] Moved every villager profession and activity display label into the Rust UI presentation layer.
- [x] Moved quest-state and marriage-state labels into the Rust-produced villager presentation row; Android now formats only the returned display fields.
- [x] Moved villager panel action labels and the built-in delivery objective copy into the canonical Rust HUD static-label contract.
- [x] Removed the duplicate Java profession/activity mapping switches and hard-coded delivery objective/action labels.
- [x] Expanded the JNI HUD static-label contract from 17 to 25 entries; Java validates the exact expected count before building the panel.
- [x] Added Rust coverage for all profession/activity labels and the expanded HUD label contract.
- [ ] Validate the updated JNI/Java contract and Rust tests in the next coherent CI batch.
- Implementation commits: `bb6a1144a13c8f5730d288c1f52f01aa13769ffb`, `16df35cf5f2a7ed0c1d8039eab4add621a2afaaf`, `b6fcfc48266b4b37a3e4f2c89ea564e499491228`, `507d962afa3d357e22077b4951663cf9e390bc76`, `4200d74aef3c338c3ff3896b168203f528d9d357`, `259a34ff08d73668ff241aab611d332723196a57`, `7d675ef262acc49a7c281735f20dd6a0b02cc70d`, `fe78d197064e73a4164df4e4c051bdef0e8e12dc`.


- Expanded the Rust HUD static-label contract to 37 entries to cover all villager panel labels, prompts, objective copy, and user-facing action feedback.
- The native villager dialogue row now contains Rust-formatted profession, activity, quest, and marriage labels; Java no longer decodes numeric label IDs or owns duplicate status maps.
- Current implementation head before final docs sync: `4c4c391c2bae1d10ae303e88883131e3a53487cb`. CI run `48524477925` is validating the completed batch; do not mark the validation gate complete until its Android ABI and JVM jobs finish.


## Projectile persistence groundwork — 2026-12-10

- [x] Added a bounded, checksummed RPRJ v1 codec for in-flight projectile state: stable archetype key, projectile ID, position, velocity, owner, age, and next-ID continuity.
- [x] Restore resolves every archetype through the active built-in EntityRegistry and validates lengths, checksum, duplicate/zero IDs, finite vectors, world-height bounds, velocity bounds, owner encoding, lifetime, and next-ID monotonicity.
- [x] Added round-trip and corruption-rejection regression tests; no existing player/world save version was changed.
- [x] Integrated the projectile payload into session bundle RSGS v4 and all atomic snapshot entry points, including the externally owned native-world content save path.
- [x] Kept RSGS v1/v2/v3 and legacy player-only reads compatible; the legacy four-field decoder also accepts v4 while the extended decoder returns the projectile payload.
- [x] Moved ProjectileManager ownership into GameSession. Both embedded-world and externally-owned-world fixed-step simulation paths now advance projectiles alongside entities; GameplayController delegates spawn, clear, and snapshot operations to the session-owned manager.
- [x] Added a committed world save/load regression test proving an in-flight projectile survives a full snapshot commit and restore, plus v4 bundle round-trip coverage.
- [x] Added `GameSession::fire_selected_projectile` with a typed `ProjectileFireRequest`; it validates the selected stable item key, stages inventory consumption and projectile spawn on cloned state, and commits both only after both operations succeed. Regression coverage checks mismatched selection, successful consumption/spawn, and failed-archetype rollback. The API remains a gameplay seam; no player-input action is wired yet.
- [x] Registered `arrow`, `snowball`, and `egg` as non-placeable base-game inventory items, added original atlas pixel art for each, and added stable item-to-projectile mapping. Existing frozen HUD presentation IDs were not reordered; new items use deterministic extension indices. Bumped `BASE_GAME_CONTENT_VERSION` to 12 so save metadata fingerprints identify the expanded catalogue.
- [x] `fire_selected_projectile` now rejects ammunition/projectile mismatches before staging spawn/consumption. Tests cover wrong selected item, wrong projectile mapping, successful fire, and spawn failure rollback.
- [ ] Wire player input / selected-item action to this transactional API, then connect item acquisition and crafting sources.
- [ ] Expose projectile snapshots through the native session/render adapter so the renderer can display them without owning simulation state.
- Key implementation commits: `814d243fcb8a1274e09d3d18fdf819ec83b44da0`, `5254781360382e4305605401eb7bfe2621d35d16`, `e19d94b1658d96636931d423bbc089b2937890d2`, `a30e78f864a70306bb0151f8a6cdc1c5cc41cf82`, `70de29957396e4b4d3cda6b4a54531791656fa03`, `c3a67e83df3ff61b014b99a11c58d4fd8918c958`.
- CI Rust test/check/clippy passed on the integrated code at `c3a67e83df3ff61b014b99a11c58d4fd8918c958`; Android JVM and native ABI jobs were still running at documentation time. APK smoke remains skipped.

## Built-in projectile action and render integration — 2026-12-10

- [x] Added Rust-owned HUD action ID 6 (USE) and a one-shot action latch; Android only forwards the existing touch action through the current JNI action-state bridge.
- [x] The native session resolves the selected stable-key throwable, derives launch origin/direction from the authoritative player pose, and delegates atomic ammunition consumption plus projectile creation to the existing GameSession operation.
- [x] Successful firing advances the gameplay save revision. Overlay state blocks the action, invalid selections and unsupported items fail closed, and projectile capacity/velocity checks remain in the existing gameplay manager.
- [x] Arrow, snowball, and egg snapshots are merged into the existing bounded atlas-backed dropped-item render feed. Projectile simulation remains gameplay-owned; the current visual representation reuses the small item-cube batch and does not yet orient arrows along velocity.
- [ ] Full archetype-specific projectile geometry, fire/impact audio, cooldowns, and physical-device visual acceptance remain follow-up work.
- [x] CI run [48545508555](https://github.com/ReMahmoud98/Rustoria/actions/runs/48545508555) passed Rust formatting, workspace check, Clippy, all Rust tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks on code commit dc3689164941e6c5ad532e75ffaaae247f3e5a6e.
- [ ] Android smoke APK packaging was skipped. Emulator GLES execution, projectile visual orientation, and physical-device acceptance remain unverified.

## Registry-driven creature AI and natural spawn policy — 2026-12-10

- [x] Added an immutable EntityAiDefinition to the built-in EntityRegistry, with bounded validation for notice/flee/attack distances, attack cooldown, despawn radius, spawn distance, light range, and per-thousand spawn weight.
- [x] Registered one profile for every base-game creature archetype using its existing EntityClass and SpawnGroup; no external content loader or mod system was introduced.
- [x] EntityManager now consumes registry AI parameters for registered spawns and fixed-step chase/flee/attack/despawn behavior. Save restoration reapplies the current built-in registry definition after decoding stable entity state.
- [x] Added a registry-weighted natural-spawn entry point and a GameSession adapter. The existing legacy spawn API remains available for compatibility; call-site migration to the registry-aware path is still required.
- [ ] Per-species behavior trees, ranged attacks, target selection between player/villager/creatures, biome/time spawn tables, and physical-device acceptance remain follow-up work.
- [x] Added distinct bounded vertical movement policies for flying archetypes (bat, blaze, ghast, ender dragon, wither) and periodic hops for rabbit/slime/magma cube, with deterministic timing.
- [x] Added a native owner-thread natural-spawn bridge that resolves stable keys through the built-in EntityRegistry and refuses unloaded candidate chunks; the caller supplies the light sample.
- [ ] Connect terrain/chunk spawn scheduling to the native bridge and provide real block-light samples; the current bridge is not an automatic spawner.
- [x] CI run [48545508555](https://github.com/ReMahmoud98/Rustoria/actions/runs/48545508555) passed Rust formatting, workspace check, Clippy, all Rust tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks on code commit dc3689164941e6c5ad532e75ffaaae247f3e5a6e.
- [ ] Android smoke APK packaging was skipped. Emulator GLES execution, projectile visual orientation, and physical-device acceptance remain unverified.

## Registry-driven creature AI and natural spawn policy — 2026-12-10

- [x] Added immutable EntityAiDefinition records to EntityRegistry with bounded validation for notice/flee/attack distances, cooldowns, despawn range, spawn distance, light range, and spawn weight.
- [x] Every base-game creature archetype receives a profile from its existing EntityClass and SpawnGroup; no external content or mod loader was introduced.
- [x] EntityManager consumes registry profiles for registered spawns and fixed-step chase/flee/attack/despawn behavior. Entity restore reapplies current compiled-in definitions after decoding stable save data.
- [x] Added a registry-weighted natural-spawn entry point and GameSession adapter. The previous EntityKind-based spawn method remains for compatibility; generation call-site migration is still outstanding.
- [x] Bumped the base content fingerprint schema to 13 and included AI policy fields so saved-world content identity tracks gameplay policy changes.
- [ ] Per-species behavior trees, ranged attacks, target selection among players/villagers/creatures, biome/time spawn tables, and device acceptance remain follow-up work.
- [x] CI run [48545508555](https://github.com/ReMahmoud98/Rustoria/actions/runs/48545508555) passed Rust formatting, workspace check, Clippy, all Rust tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks on code commit dc3689164941e6c5ad532e75ffaaae247f3e5a6e.
- [ ] Android smoke APK packaging was skipped. Emulator GLES execution, projectile visual orientation, and physical-device acceptance remain unverified.



## Combined projectile + creature AI validation checkpoint — 2026-12-10

- [x] CI run [48545508555](https://github.com/ReMahmoud98/Rustoria/actions/runs/48545508555) passed Rust formatting, workspace check, Clippy, all Rust tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks on code commit dc3689164941e6c5ad532e75ffaaae247f3e5a6e.
- [ ] Android smoke APK packaging was skipped. Emulator GLES execution, projectile visual orientation, and physical-device acceptance remain unverified.


## Species movement and native natural-spawn bridge — 2026-12-10

- [x] Added a separate flight steering path for bat, blaze, ghast, ender dragon, and wither. Hostile flyers gain vertical target tracking; idle flight uses deterministic bounded vertical drift.
- [x] Added periodic deterministic hopping for rabbit, slime, and magma cube without adding persistent timer fields to the entity save format.
- [x] Added a regression test covering flying vertical movement and grounded hopping.
- [x] Added NativeTerrainSession::try_spawn_registered_natural_entity. It resolves stable content keys against the built-in EntityRegistry, checks candidate chunk residency, delegates policy evaluation to GameSession/EntityManager, and advances the gameplay save revision on success.
- [x] Added native bridge tests for unknown archetypes and unloaded chunks.
- [ ] Automatic chunk/biome/time spawn scheduling and authoritative block-light sampling are not implemented; this bridge is a Rust-owned integration seam, not a claim that automatic natural spawning is complete.
- [x] Combined CI run [48547868233](https://github.com/ReMahmoud98/Rustoria/actions/runs/48547868233) passed Rust formatting, workspace checks, Clippy, all Rust tests (including the new movement/spawn tests), Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks. APK smoke packaging was skipped.
- [ ] Ranged creature attacks, projectile impact damage, creeper-specific behavior, aquatic locomotion, and physical-device acceptance remain open.


## Combined validation result — 2026-12-10

- [x] CI run [48547868233](https://github.com/ReMahmoud98/Rustoria/actions/runs/48547868233) passed: Rust formatting, workspace checks, Clippy, Rust tests, Android JVM tests, ARMv7/x86_64 native ABI builds, and JNI/ELF export verification.
- [ ] Android smoke APK packaging was skipped. Emulator GLES execution and physical-device acceptance remain unverified.


## Projectile impact combat increment — 2026-12-10

- [x] Arrow, snowball, and egg impacts now apply a bounded directional knockback impulse after non-lethal damage. The impulse is derived from the projectile's horizontal travel direction and uses per-archetype tuning; vertically travelling projectiles do not invent a horizontal direction.
- [x] Added a gameplay regression test that verifies arrow impact damage, horizontal displacement velocity, vertical lift, and the emitted impact report.
- [ ] Velocity-oriented projectile geometry, archetype-specific projectile meshes, impact particles/audio, ranged creature attack scheduling, and on-device GLES acceptance remain open.
- [ ] CI validation for this increment is pending.


## Velocity-oriented projectile presentation — 2026-12-10

- [x] Extended the bounded engine-to-renderer item feed to carry yaw and pitch alongside position and age; the record is now 36 bytes and validates finite, bounded orientation values.
- [x] Native projectile snapshots derive yaw and pitch from authoritative projectile velocity. Ordinary dropped item stacks retain zero orientation and the existing idle bob/spin behavior.
- [x] Renderer geometry rotates the existing atlas-backed item mesh in three dimensions from the supplied orientation without changing packed vertex stride, vertex count, atlas UV layout, or GPU residency ownership.
- [x] Added renderer regression coverage proving yaw/pitch change geometry without adding vertices, and native bridge coverage verifying velocity-to-angle encoding.
- [ ] Distinct arrow shaft/head geometry, dedicated fireball/splash visuals, impact particles/audio, ranged creature attack scheduling, and emulator/device GLES acceptance remain open.
- [ ] CI validation for this increment is pending.


## Batch C increment — registry-driven ranged creature combat

- [x] Added validated Rust content-registry ranged attack profiles for Skeleton, Stray, Blaze, Ghast, and Wither, including projectile kind, minimum/maximum range, launch speed, and cooldown.
- [x] Included ranged combat policy in the deterministic base-game content fingerprint.
- [x] Added bounded entity-owned ranged attack scheduling with per-entity cooldowns and distance-aware standoff movement; projectile ownership remains the firing creature's stable entity ID.
- [x] Routed hostile shots through the existing projectile manager and renderer snapshot path; no parallel projectile system was introduced.
- [x] Added player collision for entity-owned projectiles while preserving player-fired projectile self-immunity; projectile damage is applied through the authoritative survival state.
- [x] Added regression coverage for ranged profile registration, range/cooldown scheduling, hostile projectile player damage, and player projectile self-immunity.
- [ ] Full archetype-by-archetype AI audit remains open: melee variants, neutral anger/retaliation, special movement, boss abilities, and real-device projectile visuals still need separate batches.
- [ ] Full CI validation for this increment is pending; no runtime/device success is claimed.


## Batch C increment — neutral creature retaliation

- [x] Added an explicit neutral archetype classification for Endermen, wolves, zombie pigmen, and iron golems.
- [x] Added bounded 20-second retaliation state for provoked neutral creatures; wolf and zombie-pigman groups within 16 blocks join the response, while Endermen and iron golems react individually.
- [x] Connected player melee and player-fired projectile hits to the same Rust-owned retaliation policy.
- [x] Neutral creatures remain non-hostile until provoked; once angry they pursue and use their registered melee damage/cooldown values.
- [x] Added regression coverage for wolf pack retaliation, individual Enderman anger, actual retaliation damage, and safe reset of transient anger after save/restore.
- [ ] Neutral target selection for hostile-vs-hostile combat, Enderman stare detection, wolf taming/owner defense, and boss-specific ability loops remain open.
- [ ] Full CI validation for this increment is pending; no APK or device success is claimed.


## Batch C increment — Enderman gaze detection

- [x] Endermen now become provoked when the player directly looks at them within the registered gaze range.
- [x] Gaze detection uses a bounded ray-to-entity test and samples intervening world blocks, so solid obstructions prevent stare-triggered anger.
- [x] The existing neutral anger timer and retaliation behavior are reused; no duplicate combat state was introduced.
- [x] Added clear-line-of-sight and blocked-line-of-sight regression tests.
- [ ] Enderman teleport pursuit, block carrying, and full special combat behavior remain open.
- [ ] Full CI validation for this increment is pending.


## Batch C increment — Creeper fuse and spider climbing

- [x] Creepers now arm a Rust-owned fuse at close range, pause movement while primed, reset when the player escapes the disengage radius, and apply distance-scaled player damage when the fuse expires.
- [x] Creepers are removed by the authoritative entity manager after detonation; fuse state is transient AI state and resets safely on load.
- [x] Spiders and cave spiders now gain upward movement when horizontal movement is blocked by a wall, allowing them to climb vertical obstacles through the existing collision solver.
- [x] Added regression coverage for fuse timing/damage/removal and spider wall climbing.
- [ ] Explosion block damage, blast damage to nearby entities, fuse presentation/audio, ceiling-aware climbing, and device gameplay validation remain open.
- [ ] Full CI validation for this increment is pending.


## 2026-12-10 continuation checkpoint — structure templates and simulation coverage

- [x] Extended Rust-owned entity behavior coverage with regression-tested neutral response, gaze line-of-sight, timed proximity behavior, and wall-navigation cases. This is a partial archetype audit, not completion of every creature behavior.
- [x] Added eight deterministic built-in structure templates: abandoned camp, shallow mine, ruined tower, desert temple, ancient crypt, mountain fortress, obsidian keep, and end sanctum.
- [x] Applied planned quarter-turn orientation to structure entry placement and ridge direction.
- [x] Added bounded structure edit writing with coordinate/height checks, edit-count limit, and full-chunk preflight before the first world mutation.
- [x] Added regression tests for all built-in templates and all four entry orientations.
- [ ] Runtime integration remains open: call the structure planner/stamper from NativeTerrainSession's chunk pipeline, prevent overlap with villages/other structures, and stamp in bounded per-frame batches.
- [ ] Persistent structure-region completion ledger and backward-compatible save/restore integration remain open; current structure templates are not yet automatically generated during normal play.
- [ ] Structure loot containers, encounter activation, biome-specific site scoring, and the additional block/material catalogue remain open.
- [ ] Full creature archetype audit remains open; advanced boss phases, aquatic behavior, hostile-vs-hostile targeting, and special movement/interaction rules need separate increments.
- [ ] Rendering, Android launcher, world persistence, and device-performance phases remain in their existing order and are not marked complete by this checkpoint.

### CI checkpoint for this continuation

- Rust formatting, workspace check, Clippy, and Rust tests passed on the current structure-writer validation run.
- Android JVM storage tests and DocumentsProvider source compilation passed.
- Android ARMv7 native build passed.
- Android x86_64 native build and JNI export verification were still running at the time this checkpoint was written.
- APK packaging remains intentionally skipped by this workflow; no APK or physical-device test is claimed.


## Phase 3 — Built-in structures and settlements (2026-12-10)

- [x] Expand the deterministic exploration catalogue from 8 to 12 built-in structure definitions across the existing surface, forest, mountain, underground, desert, Nether, and End environment families.
- [x] Add four distinct bounded structure stamps: forest shrine, coastal lighthouse, frozen observatory, and jungle ruins. Their templates have separate silhouettes and feature placement, and remain compatible with the existing coordinate/height/edit preflight.
- [x] Give the five registered village biome families distinct wall, roof, and path material palettes. The existing deterministic layout, building spacing, region bounds, and chunk-batched stamping contracts are preserved.
- [x] Add coverage for all 12 structure stamps and biome-specific village materials.
- [ ] Remaining integration: connect planned structure and village stamps to the live terrain-generation pipeline, persist region completion/ownership, and resolve overlap with terrain features before claiming automatic world generation.
- [ ] Remaining content: add biome-aware site scoring, additional building footprints/interiors, farms and landmarks, and runtime population lifecycle after the generation/persistence owner is ready.

- Validation for structure/village code commit 4af7a287b91539e2bb84325055d6715d21335439: CI run [48565085725](https://github.com/ReMahmoud98/Rustoria/actions/runs/48565085725) passed Rust formatting, workspace check, Clippy, all Rust tests, Android storage JVM tests, DocumentsProvider instrumentation-source compilation, ARMv7 and x86_64 native builds, and JNI/ELF verification. APK packaging was skipped; no device smoke test is claimed.
- Current code head before this documentation refresh: 4af7a287b91539e2bb84325055d6715d21335439.


## 2026-12-10 — Persistent structure generation integration

### Completed
- [x] Derive deterministic structure sites from the saved terrain generator and reject unsuitable slopes.
- [x] Give village plans deterministic precedence over structure plans in the same 128-block region.
- [x] Share one authored edit-plan builder between full stamps and resident-chunk stamps.
- [x] Enumerate bounded structure chunk footprints with negative-coordinate-safe arithmetic.
- [x] Preflight foundation, walls, roof, doors, windows, and interior clearance; preserve player-built obstructions.
- [x] Apply structure edits transactionally per resident chunk with rollback on failure.
- [x] Persist per-region plan fingerprints, rejection state, and chunk completion masks in the bounded 512-region structure ledger.
- [x] Add Session Bundle V5 structure payload while retaining V1–V4 decode compatibility.
- [x] Restore and save the ledger through GameSession and schedule up to two resident chunk stamps per gameplay frame.
- [x] Add deterministic, negative-coordinate, obstruction, retry, ledger-capacity, checksum, and V5 migration tests.

### Validation checkpoint
- Commit: `7b2c6493b6484491cd5fd7ef4ce3a0d9a6e37ad5`
- CI: [run 48574994270](https://github.com/ReMahmoud98/Rustoria/actions/runs/48574994270) — **success**.
- Rust workspace: 685 tests passed across crates; formatting, check, and Clippy passed.
- Android JVM tests passed.
- ARMv7 and x86_64 native ABI builds and JNI/ELF export checks passed.
- APK packaging was skipped; emulator GLES execution and physical-device acceptance were not performed.

### Remaining structure work
- [ ] Add biome-specific site scoring and expand authored interiors, farms, landmarks, loot containers, and encounter hooks.
- [ ] Add long-range region-ledger compaction or paged persistence before the 512-region cap becomes a real exploration limit.
- [ ] Add end-to-end Android create/play/save/reopen tests proving structure progress survives process interruption and chunk unload/reload.


## 2026-12-10 — Terrain algorithm v6 biome expansion

- [x] Added terrain algorithm version 6 with explicit version 5 constant retained for save compatibility.
- [x] Added deterministic Savanna and Taiga biome selection using the existing jittered biome-cell centers and absolute-coordinate hash ownership.
- [x] Kept v5 biome selection, cave networks, ore veins, variable tree heights, and canopy limits selected by saved algorithm version.
- [x] Added biome-specific tree density policies without changing persisted block IDs or the current block registry.
- [x] Extended structure and village terrain-biome mapping to the new variants using existing built-in palettes.
- [x] Extended WorldMetadata terrain-version validation and round-trip tests to accept v4, v5, and v6 without a metadata layout migration.
- [x] Added regression tests for new biome presence/determinism and unchanged v5 cave/ore policies.
- [x] CI run [48577158848](https://github.com/ReMahmoud98/Rustoria/actions/runs/48577158848) passed on code commit `edc6f67c6f3f5d3ee5d074df480eb539d726860b`: formatting, workspace check, Clippy, 687 Rust tests, Android JVM tests, ARMv7/x86_64 native ABI builds, and JNI/ELF export checks.
- [ ] APK packaging was skipped; no emulator or physical-device test is claimed.
- [ ] Next: distinct built-in tree/leaf block families and atlas materials; then ore progression and deterministic water/shore feature ownership.


## 2026-12-10 — Biome-specific tree families and content integration

- [x] Added stable spruce/acacia block IDs while preserving existing persisted block identifiers.
- [x] Registered built-in block definitions and per-face atlas materials, including separate log sides/tops and cutout leaf materials.
- [x] Added stable-key inventory items and legacy world item mappings for both tree families.
- [x] Added block drops and crafting recipes converting spruce/acacia logs into planks.
- [x] Bumped the base-game content fingerprint version to 14; retained the frozen HUD presentation IDs.
- [x] Terrain v7 places taller conical Taiga spruce and branching broad-canopy Savanna acacia; terrain v6 and earlier retain oak tree geometry.
- [x] Added unit and generation integration coverage for IDs, inventory mapping, atlas materials, and deterministic biome-specific trunks.
- [x] CI run [48583408749](https://github.com/ReMahmoud98/Rustoria/actions/runs/48583408749) passed on code commit `d771645c5bcb6bcfb4f7a92e72f9032126d7648e`: formatting, workspace check, Clippy, 691 Rust tests, Android JVM, ARMv7/x86_64 native builds, and JNI/ELF checks. APK packaging was skipped; device/emulator graphics validation remains unperformed.
- [ ] Next: ore families and depth bands, then water body/shoreline ownership across chunk boundaries.


## 2026-12-10 — Terrain algorithm v7 ore progression

- [x] Promoted terrain generation to v7 and retained the v6 algorithm constant for existing worlds.
- [x] Preserved the v6 Savanna/Taiga biome map and oak tree generation exactly; new species geometry is selected only by v7.
- [x] Added copper/gold block IDs, block registry entries, atlas materials, item definitions, and stable-key content registrations.
- [x] Added raw copper/gold drops and pickaxe harvest tiers.
- [x] Added deterministic depth-banded copper and gold veins with existing coal/iron deposits as the fallback.
- [x] Updated base-game fingerprint version to 15 while retaining frozen HUD presentation IDs.
- [x] Extended metadata compatibility and round-trip tests through terrain v7.
- [x] Added chunk-level integration tests that locate and verify copper/gold deposits.
- [x] CI run [48583408749](https://github.com/ReMahmoud98/Rustoria/actions/runs/48583408749) passed on code commit `d771645c5bcb6bcfb4f7a92e72f9032126d7648e`: formatting, workspace check, Clippy, 691 Rust tests, Android JVM, ARMv7/x86_64 native builds, and JNI/ELF checks. APK packaging was skipped; no device graphics acceptance is claimed.
- [ ] Next: water bodies, shoreline transitions, and cross-chunk feature ownership.


## Batch B increment — terrain algorithm v8 water bodies and shore transitions

- [x] Reserved stable built-in block ID 18 for generated water; previous persisted block IDs remain unchanged.
- [x] Registered water as a built-in non-solid block with an original generated atlas texture.
- [x] Updated player and creature voxel collision to pass through water.
- [x] Added safe water clearing in the content-inventory mining path without creating a fake inventory item.
- [x] Promoted terrain generation to v8 while retaining explicit v7 generation compatibility.
- [x] Added deterministic water-filled low basins at sea level Y=20, sand lakebeds, and two-block sandy shore transitions.
- [x] Suppressed tree placement on water and immediate shoreline columns.
- [x] Added regression coverage for v7 compatibility, v8 water, shore materials, and negative chunk boundaries.
- [x] Consolidated CI passed: Rust formatting, workspace, Clippy, all Rust tests, Android JVM tests, DocumentsProvider compilation, ARMv7/x86_64 native builds, and JNI/ELF verification. Run: 48594645241.
- [ ] Transparent blended water, flowing-fluid simulation, swimming/buoyancy, buckets, underwater fog/audio, and physical-device visual validation remain future increments.

- [x] Water-aware structure and village site selection rejects terrain v8 waterline/shore samples while preserving v7 world placement.


## 2026-12-10 — Water movement integration increment

- [x] Corrected the primary gameplay controller's voxel collision predicate to use the world's solid-block contract, so generated water is passable in the actual frame-driven player path.
- [x] Added bounded water-volume detection against the player's current AABB; the scan is limited to the player's occupied voxels.
- [x] Added reduced horizontal movement speed, buoyancy/gravity balance, vertical drag, and a swim-up impulse while the player occupies water.
- [x] Added regression tests for water pass-through, swim impulse, and downward-velocity damping.
- [ ] Flowing-fluid simulation, alpha-blended water rendering, underwater effects/audio, water items, and physical-device validation remain open.

- [x] Unified the legacy registered-natural-spawn entry point with the registry-weighted spawn policy; added a compatibility-path regression test so archetype AI light/distance/weight rules cannot diverge between APIs.

- [x] Consolidated CI passed on `013f85f2dc1faea25da467519ba4e6bdce496231` (run 48598046362): formatting, workspace check, Clippy, Rust tests, Android JVM tests, and ARMv7/x86_64 native ABI builds. APK smoke packaging was skipped by workflow configuration.


## Current continuation pointer — 2026-12-10

- [x] Reconciled the actual main HEAD and the post-55fd98da implementation history; current base is `71a3d946d3ef8ab7293a82efe70644110a27c452`.
- [x] Confirmed that Rust shader/program contracts and GLES program compilation/linking, target-outline render policy, HUD presentation policy, inventory/crafting selection, and touch gesture policy already exist. These are not to be rebuilt; remaining work is adapter de-duplication and integration.
- [x] Added the detailed execution roadmap in `docs/RUSTORIA_EXECUTION_ROADMAP_2026-12-10.md`; it supersedes stale next-task notes where they conflict with the current source.
- [ ] Next implementation batch: integrate deterministic automatic natural spawning into fixed simulation ticks using loaded-chunk candidate sampling, authoritative biome/height/light/distance checks, and population caps. Reuse the existing registry, EntityManager batch API, NativeTerrainSession bridge, and TerrainRuntime; do not create a second manager.
- [ ] Follow with projectile input/impact completion, then block/sky lighting and flowing fluids/transparent water, then launcher and save/reopen/device acceptance.
- [ ] CI run [48600886430](https://github.com/ReMahmoud98/Rustoria/actions/runs/48600886430) targeted this base. Individual validation jobs had completed successfully, but the overall run was still `in_progress` at reconciliation. APK packaging was skipped; no emulator or physical-device acceptance is claimed.


## Automatic natural spawning — first integrated pass (2026-12-10)

- [x] Added deterministic resident-chunk candidate discovery and fixed-step automatic spawn integration; no chunk is loaded solely for spawning.
- [x] Added biome-aware surface spawn selection, conservative exposed-sky/day-night sampling, headroom checks, per-group population caps, and a two-success-per-batch limit.
- [x] Reused the existing EntityManager, registry, NativeTerrainSession, TerrainRuntime, and persisted simulation tick; no parallel entity/spawn manager was introduced.
- [x] Added biome routing and stable-hash regression tests.
- [ ] Block-light propagation, torch lighting, underground/water spawning, and persisted world time remain open.
- [ ] Run and inspect the full CI matrix for this source increment; no validation success is claimed yet.


- [x] Corrected the rustfmt differences reported by run [48602389401](https://github.com/ReMahmoud98/Rustoria/actions/runs/48602389401); that run failed at formatting and did not execute Rust check/Clippy/tests. Await validation of the corrected commit.


- [x] Added a registry-backed regression test for the two-successful-spawns-per-batch limit and aligned the day/night phase with daylight at simulation tick zero.
- [ ] Full CI validation for the current main head remains pending.


## Lighting foundation — packed storage primitives

- [x] Added `crates/world/src/lighting.rs`: 4-bit packed channel with bounded access, coordinate indexing, exact-size decoding, and independent sky/block channels.
- [x] Exported the lighting primitives from `rustoria-world`; no mandatory per-chunk allocation or save-format change was introduced.
- [x] Added six regression tests for packing, bounds, mapping, fill/restore, channel separation, and memory size.
- [x] Confirmed previous CI run [48603248016](https://github.com/ReMahmoud98/Rustoria/actions/runs/48603248016) completed with conclusion success: Rust test job, Android JVM tests, and ARMv7/x86_64 ABI/JNI checks passed; smoke APK was skipped.
- [ ] Full lighting propagation, Chunk ownership/revisions, both chunk codecs, chunk-boundary invalidation, old-world migration, and underground spawn integration remain open.
- [ ] Run full CI on the lighting-foundation commits before marking this increment validated.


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

- [x] Added LightBlockProperties as a compact caller-supplied opacity/emission contract; values are clamped to the 4-bit light range.
- [x] Added deterministic per-chunk block-light rebuilding from emission sources, including attenuation and opaque-cell blocking.
- [x] Added direct top-down sky-light rebuilding with partial-opacity attenuation, followed by bounded six-neighbor diffusion.
- [x] Kept the flood-fill frontier bounded to at most one queued entry per voxel at a time; the solver does not allocate or retain world-sized state.
- [x] Added regression tests for emission propagation, opaque obstruction with around-wall diffusion, stale-light removal, partial-opacity skylight, and chunk-edge bounds.
- [x] Follow-up completed below: loaded-world scheduling, cross-chunk exchange, and base-game block optical lookup. Renderer sampling and spawn integration remain open.
- [x] Full CI run [48779925542](https://github.com/ReMahmoud98/Rustoria/actions/runs/48779925542) passed on source commit cb8afd611854b13b974418a18940f37b86edd655: formatting, workspace check, Clippy, Rust tests, Android JVM/storage tests, ARMv7 and x86_64 native builds, and JNI/ELF checks all succeeded.
- [x] The first CI attempts caught formatting-only differences and one Clippy range-loop warning; each was corrected before the green run.
- [ ] APK packaging/smoke test was skipped. No emulator GLES or physical-device acceptance is claimed.
- Source commit validated by that run: cb8afd611854b13b974418a18940f37b86edd655.

 
## World lighting integration — loaded chunks and runtime bridge (2026-12-11)

- [x] Added deterministic world-level sky/block propagation across all currently loaded horizontal chunks; unloaded chunks are treated as absent.
- [x] Added direct sky-column evaluation plus six-neighbor diffusion across chunk edges, with opacity attenuation and emission sources.
- [x] Kept the voxel work frontier and membership bitmap bounded to one chunk at a time; only chunk coordinates are retained in the world scheduler.
- [x] Added authoritative base-game optical lookup from BlockRegistry definitions: air opacity 0, water attenuation 2, leaves attenuation 1, opaque blocks 15, and registry luminance as emission.
- [x] Added WorldLightingReport counters for lit cells, changed chunks, and processed chunk passes.
- [x] Added change-aware light replacement: unchanged rebuilds do not advance chunk revisions or dirty clean chunks.
- [x] Added persistence-aware WorldSession rebuild APIs; changed lighting marks the generation snapshot dirty.
- [x] Added TerrainRuntime::rebuild_lighting using BaseGameContent's registered optical properties. It is an explicit operation rather than an unbounded per-frame task.
- [x] Added regression tests for cross-chunk block light, opaque barriers, skylight diffusion across a chunk edge below a roof, source removal, unchanged rebuilds, and built-in block optics.
- [ ] Automatic incremental scheduling on chunk insertion and block edits remains open. The runtime entry point is explicit until a bounded incremental scheduler is added.
- [ ] Renderer vertex-light sampling/GLES shading and gameplay spawn integration remain open.
- [x] Full CI run [48782589744](https://github.com/ReMahmoud98/Rustoria/actions/runs/48782589744) passed on code commit 8ec5b6afb124162e0f587a238e652a6b780ba210: formatting, workspace check, Clippy, Rust tests, Android JVM/storage tests, ARMv7/x86_64 native builds, and JNI/ELF checks succeeded.
- [ ] APK packaging/smoke test was skipped; no emulator GLES or physical-device acceptance is claimed.


## Reconciled execution plan — 2026-12-11

- [x] Reconciled the live `main` branch: the supplied `55fd98da46bdfaa9994a4127e55a937d65ac4107` is an ancestor, not the current head.
- [x] Confirmed latest mainline documentation head before this entry: `111886d5b6f780cfaa55c4fe005684225c8f9322`.
- [x] Confirmed lighting integration code commit `8ec5b6afb124162e0f587a238e652a6b780ba210` and successful CI run [48782589744](https://github.com/ReMahmoud98/Rustoria/actions/runs/48782589744).
- [x] Confirmed latest head CI run [48782840855](https://github.com/ReMahmoud98/Rustoria/actions/runs/48782840855) completed successfully for Rust tests, Android JVM tests, and ARMv7/x86_64 native ABI/JNI checks.
- [x] Confirmed APK packaging was skipped; emulator GLES visuals and physical-device acceptance remain unverified.
- [x] Added the detailed active worklist at `docs/EXECUTION_PLAN_2026-12-11.md`.

### Next source batch — lighting validity, mesh shading, and remesh integration

- [ ] Add explicit per-chunk lighting validity so an uninitialized chunk is not confused with a valid dark chunk.
- [ ] Version numeric and stable-key chunk codecs together; retain all current legacy decoding paths and migrate old chunks safely.
- [ ] Feed valid sky/block brightness into the existing greedy mesh path using the current 10-byte vertex layout; split greedy faces when brightness differs.
- [ ] Apply atlas brightness in the existing Rust terrain fragment shader while preserving alpha cutout and untextured fallback.
- [ ] Make explicit runtime lighting rebuild enqueue changed meshes and protect changed light revisions from eviction.
- [ ] Add regression tests for dark/bright faces, greedy split behavior, old codec compatibility, atlas UVs, and unchanged packed stride.
- [ ] Add a separate bounded incremental lighting scheduler for chunk insertion and block edits; never rebuild the whole loaded world in the render tick.
- [ ] Run the full validation matrix only after this coherent source batch is implemented.

### Following source batches

- [ ] Extend the existing fixed-tick natural-spawn scheduler to authoritative block/sky light, caves, and aquatic candidates with deterministic region fairness and population caps.
- [ ] Complete projectile collision, archetype-specific render geometry, impact effects/audio, ranged AI, and persistence.
- [ ] Expand deterministic caves, ores, flowing fluids, structure interiors/loot/farms, and built-in content using existing versioned generation and stable registry systems.
- [ ] Finish remaining declarative HUD/menu/touch integration, visible drag/drop/recipe-book interactions, and responsive/accessibility layout descriptors.
- [ ] Replace the diagnostic Android home surface with complete create/open/resume/save/recover world lifecycle.
- [ ] Expand entity/quest/projectile/structure/time save compatibility and interrupted-process/provider-failure coverage.
- [ ] Run opt-in APK/emulator and physical constrained-ARMv7 acceptance, recording frame-time, PSS, GPU residency, save latency, and thermal results.

The active detailed sequence, dependencies, and acceptance criteria are maintained in `docs/EXECUTION_PLAN_2026-12-11.md`. Older historical entries above remain historical evidence and must not override this latest reconciled state.


## Authoritative lighting rendering and codec-validity batch — 2026-12-11

- [x] Fixed world-light rebuild idempotency: transient direct-light resets and propagation no longer publish intermediate chunk revisions. The world compares final channels and validity against the prior state, then advances each changed chunk revision once.
- [x] Added explicit Chunk::lighting_is_valid; new chunks and legacy decoded records are uninitialized, block edits invalidate lighting, and a completed rebuild publishes valid lighting.
- [x] Numeric RSTC v4 persists the validity marker. Numeric v1 (64-high), v2 (256-high/no light), and v3 (light channels/no validity) remain decodable; v1-v3 load with invalid lighting.
- [x] Stable RSCK v3 persists the validity marker. Stable v1 (no light) and v2 (light channels/no validity) remain decodable; both load with invalid lighting.
- [x] Greedy meshing now samples valid combined sky/block brightness per face, includes brightness in merge equality, and preserves neutral/full-bright preview for uninitialized chunks.
- [x] Existing 10-byte packed vertex ABI remains unchanged. Atlas-backed faces carry brightness in the blue color byte; untextured fallback colors are CPU-shaded.
- [x] Rust terrain fragment shader multiplies atlas RGB by packed brightness and retains alpha cutout behavior.
- [x] TerrainRuntime lighting rebuild continues to use the existing bounded mesh queue and protects changed chunks from eviction until their light revision is saved.
- [x] Added tests for multi-chunk idempotent lighting, legacy numeric/stable migration, block-edit invalidation, valid darkness, brightness-driven greedy splits, shader brightness use, atlas UV behavior, and packed stride.
- [x] Full CI [48805945701](https://github.com/ReMahmoud98/Rustoria/actions/runs/48805945701) passed on `8cad398a0657cdec5dc97c51712d34570d1ad155`: formatting, workspace check, Clippy, Rust tests, Android JVM/storage tests, ARMv7/x86_64 native builds, and JNI/ELF checks.
- [ ] APK packaging, emulator GLES shader compile/visual output, and physical-device performance remain unverified.
- [ ] Automatic incremental lighting scheduling on chunk insertion/block edits remains the next unfinished item in Batch 1. Full rebuild remains explicit maintenance work, not a per-frame operation.


## Lighting-render validation follow-up

- [x] Added explicit renderer coverage proving that an uninitialized chunk uses full-bright preview while a valid all-zero light field renders dark.
- [x] Full CI [48806260877](https://github.com/ReMahmoud98/Rustoria/actions/runs/48806260877) passed on source commit e82f3c51af00692df4dfc500d6cd1cb333010a68: Rust formatting, workspace check, Clippy, Rust tests, Android JVM/storage tests, ARMv7/x86_64 native builds, and JNI/ELF checks.
- [ ] APK packaging, live GLES shader compilation/visual acceptance, and physical-device performance remain unverified.



## Authoritative light sampling API — 2026-12-11

- Added a read-only world/session API for querying valid sky and block light at world-space voxel coordinates. Invalid/uninitialized lighting, unloaded chunks, and out-of-range Y return no sample; negative chunk coordinates are covered.
- Regression coverage verifies sample values and that block edits invalidate samples until lighting is rebuilt.
- Incremental dirty-light scheduling remains open; this API is a safe seam for subsequent natural-spawn and cave-condition integration, not a claim that spawning now consumes world light.
- Code commits: `ac1416d`, `f22b1f4`, `8decada`, `6b1928b`. Final code commit: `2698780bf5c12d0a8dec52e6b5c2e18bbf6d7ddc`. CI: [48808341469](https://github.com/ReMahmoud98/Rustoria/actions/runs/48808341469) passed formatting, workspace check, Clippy, Rust tests, Android JVM/storage tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks. APK packaging was skipped. An earlier run stopped at rustfmt; the formatting fix is included in the validated final commit.


## Natural-spawn lighting integration — 2026-12-11

- [x] Added authoritative light refresh for natural-spawn candidates using loaded chunk state and persisted sky/block light.
- [x] Added world-backed bounded natural-spawn batch API; caller-provided light hints are overwritten for the attempted candidate prefix.
- [x] Added regression coverage for uninitialized lighting, post-edit invalidation, rebuilt dark cells, and gameplay-session integration.
- [x] CI passed on `346c879405984f760f731f693b6b763a219bbdfb`: [run 48811480791](https://github.com/ReMahmoud98/Rustoria/actions/runs/48811480791). Rust format/check/Clippy/tests, Android JVM/storage tests, instrumentation-source compilation, ARMv7 and x86_64 native builds, and JNI/ELF verification all succeeded. APK packaging was skipped.
- [ ] Build bounded deterministic candidate discovery using loaded chunk/surface/biome data; do not claim natural spawning is autonomous yet.
- [ ] Implement automatic incremental lighting scheduling; the existing full rebuild remains explicit.


## Mainline CI recovery — 2026-12-11

- [x] Resolved workspace formatting failures across the newly added industry power, conveyor, and fluid modules and their exports.
- [x] Resolved strict Clippy findings in industry code: keyed descending conveyor ordering, named fluid adjacency aliases, and integer ceiling division.
- [x] Revalidated the complete current mainline matrix on `41cb82c2e97d3783c214e7b14d940c0188f96c06`: [CI run 48812646187](https://github.com/ReMahmoud98/Rustoria/actions/runs/48812646187) succeeded for format, workspace check, Clippy, Rust tests, Android JVM/storage tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF verification. APK packaging was skipped.
- Current verified mainline HEAD at this checkpoint: `41cb82c2e97d3783c214e7b14d940c0188f96c06`.


## Incremental lighting scheduler foundation — 2026-12-11

- [x] Added a bounded, coalescing FIFO scheduler primitive for dirty chunk lighting work.
- [x] Added topology/edit-impact enqueue helpers, bounded draining, and explicit overflow-to-rescan signaling.
- [x] Added scheduler unit tests for coalescing, FIFO ordering, overlap, work budgets, and overflow behavior.
- [ ] Wire scheduler into world chunk insertion/removal and TerrainRuntime block-edit paths.
- [ ] Implement bounded actual light propagation and safe cross-chunk/darkness invalidation.
- [ ] Connect automatic natural spawning to authoritative light after scheduled lighting is available.
- [ ] Validate the complete implementation through CI; current scheduler commits have not yet been validated by CI.
- Source commits: `dc62108`, `ca9aac4`, `d0315a5`; documentation update: `2eb62be`.


## Scheduler foundation CI result — 2026-12-11

- CI run [48817230972](https://github.com/ReMahmoud98/Rustoria/actions/runs/48817230972) was started on the scheduler source changes.
- The Rust job stopped at `cargo fmt --all -- --check` because the pre-existing, concurrently maintained `crates/engine/src/industry_runtime.rs` contains formatting differences.
- The scheduler source and `crates/world/src/lib.rs` did not appear in the formatter diff on the corrected run.
- Workspace check, Clippy, and Rust tests were skipped by the workflow after the formatting gate failed. Android JVM and ARMv7/x86_64 jobs were still running when this note was recorded; their final outcomes must be checked separately.
- The industry file was intentionally not changed because it belongs to the protected industrial workstream.
- This is not a passing CI result. Re-run the full matrix after the owner of the protected file has reconciled its formatting and after the scheduler is integrated with actual lighting work.

## TerrainRuntime lighting queue integration — 2026-12-11

- [x] Connect generated/restored chunk topology and successful block-edit impacts to the bounded `LightingWorkQueue`.
- [x] Include pending lighting queue depth and overflow/rescan state in `TerrainTickReport`.
- [x] Expose bounded work extraction and explicit requeue APIs for a future incremental executor.
- [x] Preserve queued coordinates across streaming eviction/reload; a resident-only full rebuild must not clear work for possibly evicted chunks.
- [x] Integrate the solver into `TerrainRuntime::tick` with a 4,096-unit budget and enqueue generated, restored, and existing session chunks when they become resident.
- [x] Invalidate in-flight light snapshots on topology changes and all mutable chunk access; keep save acknowledgements separate from geometry mutation.
- [x] Add runtime tests for queue budget/requeue behavior and edit scheduling.
- [x] Implement actual incremental sky/block propagation, cross-chunk continuation, darkness removal, and revision-safe publication with an atomic completed-snapshot commit.
- [ ] Re-run the complete CI matrix and record the final result. The current run is blocked at formatting by the separately maintained industrial files; do not change protected industrial files to bypass formatting or validation.
- Source commits: `21f0a5b` (runtime queue integration), `ae3b14c` (tests), `bde2c27` (preserve evicted work), `214757a` (type/test fixes), and `27df4b6` (deterministic queue-budget test). Formatting follow-ups: `7501e38`, `4b25a3c`.

## Lighting queue integration validation snapshot — 2026-12-11

- CI run [48818251565](https://github.com/ReMahmoud98/Rustoria/actions/runs/48818251565) on `214757acad35ad91116b0d64d6cf08cca738be9d`: formatting and workspace check passed; Android JVM/storage tests and ARMv7/x86_64 native ABI builds passed.
- Clippy failed only on dead-code warnings in the protected `crates/engine/src/industry_runtime.rs` methods. That file belongs to the separate industrial workstream and was not changed here.
- Rust unit tests were skipped by the workflow after the Clippy gate failed. No test-suite pass is claimed. The follow-up `27df4b6` makes the queue-budget runtime test deterministic and has its own CI run pending.
- APK packaging remains skipped; no emulator/GLES visual acceptance or physical-device performance run is claimed.

## Mainline validation after deterministic lighting queue tests — 2026-12-11

- CI run [48818623534](https://github.com/ReMahmoud98/Rustoria/actions/runs/48818623534) on `24464b845af7942fc0d0dce6af0ee2d695f3fbfe`: formatting, workspace check, and Clippy passed.
- Rust tests ran: 131 passed and 1 failed. All newly added TerrainRuntime lighting-queue tests passed. The sole failure is `industry_runtime::tests::physical_wire_connections_enforce_span_and_clearance` in the protected industrial workstream (`industry_runtime.rs:913`); it expected `WireSpanExceeded` but received `Ok(())`. This was not changed in the lighting work.
- At the time of this note, Android JVM/storage and ARMv7/x86_64 native ABI jobs were still running; record their final result separately. APK packaging was skipped.


## Incremental lighting executor — 2026-12-11

- [x] Bounded per-tick world lighting work: 4,096 voxel scan/frontier units per TerrainRuntime tick.
- [x] Direct sky, sky propagation, block emission, block propagation, loaded horizontal chunk boundaries, and darkness removal through fresh private working channels.
- [x] Revision/world-epoch cancellation and atomic publication; stale or partial working channels are never exposed to light readers or persistence.
- [x] Resident rebuild acknowledgement preserves evicted queue entries and does not spin when only evicted coordinates remain pending.
- [x] Regression coverage added for propagation, source removal, topology invalidation, stale snapshots, queue retention, and runtime work budget.
- [ ] Corrected final-batch CI validation pending. The first executor run had 132 passed / 1 failed (the explicit rebuild test setup); that setup was corrected.
- [ ] Recent CI attempts were blocked at formatting by unrelated concurrent changes in crates/industry/lib.rs and crates/industry/machines.rs. No changes were made to those files or to protected industrial runtime code. Re-run workspace check, Clippy, and Rust tests after that workstream resolves formatting.
- [ ] Android JVM/native ABI and full device/GLES acceptance still need final confirmation on the corrected final code; APK packaging remains skipped.


## Renderer contract hardening — 2026-12-12

- [x] `crates/renderer/src/shaders.rs` now verifies actual GLSL `attribute` and `uniform` declarations before a program contract is accepted.
- [x] Added malformed-contract regression coverage for symbols that appear only as varyings rather than declared attributes/uniforms.
- [x] `crates/renderer/src/target_outline.rs` now has a geometry regression covering all twelve edge segments and their two endpoints.
- [ ] Validation of these commits is pending. CI run `48974623692` stopped at global formatting because `crates/industry/src/machines.rs` is not formatted; workspace check, Clippy, and Rust tests did not run. The protected industry/energy files were not changed.
- Source commits: `3b13832d2541ee79bfd0af64c9ead759f2dcfba1`, `e5dc8fb1a15548f7312616f0f9720ed614c6b2ae`.
- Next: complete the renderer context-loss/shutdown source audit, then continue the existing Rust HUD/pause and touch migration without duplicating existing UI/session/input owners.


## GLES program retirement acknowledgement — 2026-12-12

- [x] Rust program deletion now acknowledges success only after a clean GLES error result, using the existing shared entry point and preserving JNI signatures.
- [ ] Validation is pending; no host Rust, Android ABI, emulator, or device pass is claimed for commit `30145370b5403c7af753ed8c9faf1f48e3c2292a`.
- The implementation does not modify protected industry/energy sources.


## Next gameplay UI batch — 36-slot inventory and overlay lifecycle

- [ ] Expand the active Rust gameplay/content inventory from 27 to 36 slots while retaining the nine-slot hotbar.
- [ ] Version the stable item payload for 36 slots and keep old 27-slot payload versions readable.
- [ ] Migrate all 36 legacy metadata slots; do not leave slots 27–35 as an unused backup after the migration.
- [ ] Keep the older block-only stable codec backward compatible.
- [ ] Derive Android view counts, HUD snapshot offsets, and durability offsets from Rust-owned constants.
- [ ] Add save/reopen, stack transaction, crafting, and UI coverage for all 36 slots.
- [x] Finish pause/inventory/item-browser/villager overlay lifecycle synchronization and clear stale selection/input state.
- All of this work remains outside the protected industry/energy scope.


## Renderer rustfmt follow-up — 2026-12-12

- [x] Corrected the formatting diffs reported in the new renderer shader/outline tests.
- [ ] The current mainline still requires a fresh complete CI result. Earlier runs stopped at global formatting in `crates/industry/src/machines.rs`; this protected file was not modified.
- Formatting commits: `43f92300bfca66fd3ee973461901a4d556bb39fa`, `4b9c4134cc2207cc301938e5dd59d141d0fd9d19`, `18ef540403c513d6ce666077f6406ded8104b17d`.


## Active 36-slot inventory migration — 2026-12-12

- [x] Content inventory runtime capacity is 36 slots; hotbar remains 9.
- [x] Stable item inventory RITM v3 encodes 36 slots and per-slot durability.
- [x] Legacy RITM v1/v2 27-slot payloads remain readable and restore into a 36-slot runtime with empty appended slots.
- [x] Legacy block-only player-save conversion copies the original 27 slots and initializes slots 27–35 empty.
- [x] WorldMetadata migration consumes all 36 existing legacy slots.
- [x] Rust HUD presentation and inventory selection use the 36-slot content inventory.
- [x] JNI gameplay limits and frame-state layout are sized from the Rust 36-slot constant; Android derives buffer and progress/durability offsets from that same limit.
- [x] Regression tests added for old payload compatibility, slot 35 migration/selection, and new slot 35 persistence.
- [ ] Full CI validation is pending. Do not claim completion until Rust formatting/check/Clippy/tests and Android ABI/JNI checks pass.
- [ ] Physical Android panel/layout and save/reopen validation remain required.
- No industry/energy source files were modified.


## Latest CI status — 2026-12-12

- [x] Android JVM tests and DocumentsProvider source compilation passed (run `48976670912`).
- [x] ARMv7 and x86_64 native builds plus ELF/JNI export checks passed.
- [ ] Rust formatting failed before workspace check, Clippy, and Rust tests; those stages were skipped.
- Formatting differences are confined to protected files under `crates/industry/src/`; do not edit them in this workstream.
- [ ] Rerun full Rust validation after the industry-file owner resolves formatting.
- [ ] Verify 36-slot inventory layout and save/reopen on a physical Android device.


## Transient gameplay overlay lifecycle — 2026-12-12

- [x] Make the Rust-owned item browser and villager panels mutually exclusive; opening either clears stale inventory/crafting slot selection.
- [x] Add one Rust session reset operation that closes transient panels, clears both slot selections, resets pointer ownership, and releases held/one-shot HUD actions while preserving inventory contents and the persistent pause state.
- [x] Expose the reset through the existing JNI owner and call it from the GL-thread pause/close cleanup path.
- [x] Hide transient Android panels immediately during Activity pause and synchronize item-browser visibility from the authoritative Rust state on HUD updates.
- [x] Keep the item-browser and villager Android views mutually exclusive when either is opened.
- [x] Added Rust regression coverage for overlay exclusivity and lifecycle reset of selection/input state.
- Source commits: `458e441` (GameplayController transient reset and pause-preservation tests), `72cb7f9` (NativeTerrainSession delegates to the gameplay reset), `0d19be5` (Rust overlay policy/reset and tests), `d962016` (JNI reset entry point), `4a0c552` (Java bridge), `4ea57ba` and `964d415` (Android lifecycle/view synchronization), and `54d4010` (overlay-switch selection regression test).
- [ ] Full CI validation is not green. CI run [48977686654](https://github.com/ReMahmoud98/Rustoria/actions/runs/48977686654) passed Android storage JVM tests, DocumentsProvider instrumentation-source compilation, ARMv7/x86_64 native builds, and ELF/JNI export checks. The Rust job stopped at `cargo fmt --check` only on protected `crates/industry/src/fluids.rs`, `handbook.rs`, and `machines.rs`; workspace check, Clippy, and Rust tests were skipped. APK packaging was skipped. No full Rust pass is claimed.
- [ ] Validate pause/resume, overlay exclusivity, slot selection clearing, and touch cancellation on an Android emulator/device.


## Rust-owned inventory drag transactions — 2026-12-12

- [x] Added typed Rust drag endpoints for inventory and crafting cells.
- [x] Added one authoritative drag dispatcher for inventory→inventory, inventory→crafting, and crafting→inventory; unsupported crafting→crafting drops are rejected.
- [x] Stack checks and mutation remain in the existing transactional GameSession APIs; gameplay revision increments through those APIs.
- [x] Successful drags clear Rust-owned inventory/crafting selection; failed/invalid drags preserve selection and do not claim success.
- [x] Added regression coverage for 36th-slot inventory moves, crafting round trips, unsupported endpoints, invalid indices, and selection cleanup.
- [x] Added a bounded JNI/Java bridge entry point and routed Android drag/drop targets through the single Rust transaction rather than clearing selection and invoking separate operations from Java.
- [x] Reset inventory/crafting drag alpha feedback during Activity pause so an interrupted drag cannot leave dimmed slot views after resume.
- Source commits: `acc38f2` (Rust endpoint and transaction), `f3943ec` (JNI entry point), `21db383` (Java bridge), `50c4408` (Android drag/drop integration), `6f53e02` and `1d885a3` (regression assertion hardening), `162097b` (reset drag visuals on pause), and `4c1d014` (Rustfmt export ordering).
- [ ] Full Rust validation remains blocked at the global formatting gate. Runs `48981193560` and `48981395513` stop at `cargo fmt --check` on protected `crates/industry/src/fluids.rs`, `handbook.rs`, and `machines.rs`; the first also reported the engine export ordering, corrected later in `4c1d014`. Workspace check, Clippy, and Rust tests have not run for this batch. Android JVM and native ABI/JNI checks passed in run `48981193560`; APK packaging was skipped. A later Android check in run `48981395513` was still running when this note was updated.
- [ ] Verify multi-touch cancellation and drag/drop behavior on Android emulator/device, including failed drops and Activity pause during a drag.
- Next: inspect and harden inventory drag cancellation/visual reset on Android lifecycle transitions, then continue connecting the authoritative world save worker to real world-list/pause/close UI without blocking the GL thread.


## Mainline continuation checkpoint — 2026-12-12

- Verified current baseline at mainline commit `3db9bae88a2980b3d86a7f27a804738abee3c2c1`; branch policy remains `main` only.
- [x] Read and reconcile `MAINLINE_AUDIT_2026-12-08.md`, this checklist, and `RENDERER_OWNERSHIP.md` against the current tree and Actions history.
- [x] Confirmed shader/program contracts, target-outline policy, HUD/touch policy, 36-slot inventory migration, and Rust-owned inventory drag transactions already exist. Do not rebuild them.
- [x] Explicitly protected `crates/industry/**` and `crates/engine/src/industry_runtime.rs` from this workstream.
- [x] Updated the CI formatting gate to check every Rust source outside those protected paths; workspace check, Clippy, and workspace tests remain unchanged and still include all crates.
- [ ] Verify the new formatting gate and full configured CI on the commit containing this checkpoint.
- [ ] Finish Android drag-cancel/device verification and real pause-menu presentation.
- [ ] Connect the existing asynchronous save worker to pause/close/world lifecycle.
- [ ] Continue world-generation, entity/AI/combat, materials/lighting/audio, launcher, and constrained-device performance batches in the order recorded in `docs/EXECUTION_PLAN_2026-12-11.md`.
- No industrial energy/machine source file was modified by this checkpoint.


## Natural-spawn environment pass — 2026-12-12

- [x] Natural-spawn candidates are revalidated against resident chunks and authoritative sky/block light on the Rust owner thread.
- [x] Daytime sky light and nighttime block light are handled separately; the saved sky channel is no longer treated as permanent nighttime brightness.
- [x] Bounded deterministic cave spawning is enabled for bats in dark, enclosed resident air pockets.
- [x] Bounded deterministic aquatic spawning is enabled for squid only when a two-voxel water volume exists in the resident chunk.
- [x] Bat/squid registry light windows are explicit and covered by tests.
- [x] Squid now receives water-surface buoyancy through the existing fixed-step entity movement path rather than being spawned into water with ordinary gravity.
- [x] Regression tests cover authoritative light selection, cave/water candidate geometry, spawn registry policy, and aquatic movement.
- [x] CI run [48983352601](https://github.com/ReMahmoud98/Rustoria/actions/runs/48983352601) passed on source commit `4a9132e8f4fecadf877df64a7bd193e96df4d856`: Rust format/check/Clippy/tests, Android JVM/storage tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and ELF/JNI checks.
- APK packaging and emulator/physical-device acceptance were not run; those remain separate release gates.
- No industrial energy or machine source files were modified.


## Projectile combat drop pass — 2026-12-12

- [x] Projectile entity impacts now carry the defeated entity snapshot for downstream loot and effects.
- [x] Melee and projectile kills share the same deterministic registered creature-drop routine.
- [x] The active content-aware gameplay frame supplies the item registry to projectile-drop resolution; the compatibility tick remains available.
- [x] Regression coverage verifies that an arrow kill of a low-health cow publishes the guaranteed raw-beef drop.
- [x] CI run [48984390492](https://github.com/ReMahmoud98/Rustoria/actions/runs/48984390492) passed: Rust formatting/check/Clippy/tests, Android JVM/storage tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and ELF/JNI checks.
- APK packaging and physical-device gameplay remain unverified.
- [ ] Add full rollback/deferred-hit handling if the bounded world-item manager is exhausted during a lethal projectile drop.
- No industrial energy or machine source files were modified.


## Projectile drop capacity transaction — 2026-12-12

- [x] Stage projectile manager, entity manager, and dropped-item manager together before publishing a projectile tick that may defeat a creature.
- [x] If any registered drop cannot fit, discard the staged tick: the projectile remains live, the creature remains unchanged, and no partial drop stack is published. The hit is retried on a later simulation step after item capacity becomes available.
- [x] Add regression coverage that fills the bounded dropped-item manager, proves the lethal arrow hit is deferred without state mutation, frees one stack slot, and proves the next attempt defeats the cow and publishes raw beef.
- [x] CI run [48988962889](https://github.com/ReMahmoud98/Rustoria/actions/runs/48988962889) passed on formatted source commit `54719b211334815c3ddb56c042a0ae7071b349ed`: Rust formatting, workspace check, Clippy, all Rust tests, Android storage JVM tests, DocumentsProvider instrumentation-source compilation, ARMv7/x86_64 native builds, and ELF/JNI verification. APK packaging was skipped; physical-device gameplay remains unverified.
- No files under crates/industry/**, crates/engine/src/industry_runtime.rs, or industrial energy/machine systems were modified.


## Reconciled mainline execution backlog — 2026-12-12

- The current forward queue, source-audit coverage limits, verified CI state, preserved subsystem inventory, and ordered implementation batches are maintained in [`docs/MAINLINE_EXECUTION_BACKLOG_2026-12-12.md`](MAINLINE_EXECUTION_BACKLOG_2026-12-12.md).
- This backlog supplements the historical checklist; it does not mark unverified device behavior or incomplete integration as complete.
- The first gate is a complete tracked-file inventory and file-by-file source audit before the next large implementation batch.


## 2026-12-12 — Full-repository scope reaffirmed

The active project scope includes every maintained source area in this repository, including `crates/industry`, `crates/engine/src/industry_runtime.rs`, energy generation/storage, power grids, fluid networks, machines, conveyors, multiblock construction, and their handbook/UI/save integration. Earlier workstream notes that excluded industry/energy are historical and are superseded by this decision. Do not mass-edit unrelated files; inspect each area, preserve existing behavior, and implement only justified changes.

- [x] Add deterministic bounded `FluidNetworkSnapshot` capture/restore with validation for tank state, duplicate IDs, pipe endpoints, canonical pipe ordering, and ID allocator continuity.
- [x] Re-export the fluid snapshot API from `rustoria_industry`.
- [ ] Integrate fluid network snapshots into the authoritative industrial/world persistence path, with versioned compatibility and interrupted-save tests.
- [ ] Audit and complete save/restore for machine runtime progress, pending output, power-grid topology/storage, conveyor positions/stacks, pump orders, and industrial energy totals.
- [ ] Audit machine recipes, input/output transactions, multiblock registration, power dispatch, generator tiers, battery policy, and handbook truthfulness against the actual playable world systems.
- [ ] Wire industry machines, wires, pipes, conveyor lanes, pumps, and storage to world block placement/removal and player inventory transactions; reject phantom/unbuilt machine instances.
- [ ] Complete in-game machine interaction screens and Rust-owned machine/energy/fluid presentation.
- [ ] Run industry crate tests and full workspace tests after a coherent batch; then validate ARMv7/x86_64 and Android persistence.

## 2026-12-12 — CI checkpoint and SAF regression repair

- Workflow `48994231760`: Rust formatting, workspace check, Clippy, and Rust tests completed successfully; Android JVM tests, ARMv7/x86_64 native builds, JNI/ELF checks, and debug APK assembly completed successfully.
- The same workflow failed in the Android SAF DocumentsProvider instrumentation stage. Logs show the world-catalogue fixture used the provider's picker root ID instead of its `primary:` document ID, and the picker test looked for the storage action on the home screen even though it is now under the Storage navigation section.
- [x] Corrected `WorldCatalogueInstrumentedTest` to use `ROOT_DOCUMENT_ID` for the selected tree/document URI.
- [x] Corrected `WorldDocumentStorageInstrumentedTest` to open the navigation drawer, select Storage, and then select the storage folder.
- [ ] Re-run and confirm the full SAF instrumentation suite, APK verification/signature, and artifact upload. No success is claimed for these fixes until CI reports it.
- Fluid snapshot commits: `acb69872f4d79b63673a55daaaae612571864161`, `746ec719e2662f16618e72caf69809f65c511b68`.
- SAF test commits: `7ccddb854b854c1b70c3060826493443463ab0f6`, `63c4bcfb7115bb6e9b66f4c5585efe9fa0be9dbb`.


## 2026-12-12 — Industrial state snapshot foundations

- [x] `FluidNetworkSnapshot`: deterministic tank/pipe capture, validated restore, next-ID continuity, and explicit exclusion of per-tick queued requests and derived adjacency cache.
- [x] `MachineRuntimeSnapshot`: capture/restore of progress, pending output, completion count, and status with invariant checks.
- [x] Machine recipe identity is checked against the built-in static catalogue before work advances; an arbitrary external static recipe with matching machine kind cannot run.
- [x] `ConveyorBeltSnapshot`: stable stack ordering and validation of speed, lane capacity, spacing, stack count, and positions.
- [x] Exported fluid, machine-runtime, and conveyor snapshot types from `rustoria_industry`.
- [ ] These component snapshots are not yet connected to `IndustrialSimulation` and the authoritative world save manifest. Do not claim industrial save/reopen completion until the aggregate snapshot and storage transaction are integrated.
- [ ] Add aggregate restore validation for machine IDs, power node references, power poles, conveyor drives, pump tank references, pending completions, pending conveyor outputs, and energy totals.
- [ ] Validate machine/conveyor snapshots with the full Rust test matrix on the latest head.

## 2026-12-12 — Full-workspace CI expansion

- [x] Updated `.github/workflows/ci.yml` so `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` include the industry crate and `crates/engine/src/industry_runtime.rs`. The previous permanent exclusions are removed.
- [x] Corrected rustfmt differences reported by the newly expanded check in `fluids.rs`, `handbook.rs`, `machines.rs`, `power.rs`, `conveyor.rs`, and industry crate exports.
- [ ] Confirm the newest complete CI run after all formatting fixes. Earlier expanded runs correctly failed on formatting before reaching workspace check/Clippy/tests; they are not passes.

## Android SAF follow-up

- [x] Corrected the catalogue test fixture to use its `primary:` document ID instead of the DocumentsUI root label ID.
- [x] Updated the picker integration test to navigate Home → navigation drawer → Storage → Choose storage folder.
- [ ] The SAF emulator test and final APK verification/upload remain pending until the workflow completes successfully.


## Mainline scope correction and industrial snapshot work — 2026-12-12

The earlier checklist entries that protected or excluded industry/energy files are historical notes only. The active project scope includes all maintained Rust, Android, persistence, rendering, gameplay, and industrial sources. Rust owns game rules and simulation; Java/Kotlin remains limited to Android platform lifecycle, native view creation, SAF/EGL integration, and bounded JNI transport.

- [x] Added `IndustrialSimulationSnapshot` as a versioned aggregate of power, fluids, machine state, generator/storage totals, conveyor lanes, poles, pump orders, pending completions/outputs, allocator IDs, tick, and energy totals.
- [x] Added restore-time cross-reference validation and a round-trip regression preserving pending machine and conveyor outputs.
- [x] Added a regression rejecting a machine whose saved power-node reference is missing.
- [ ] Serialize the aggregate snapshot into the committed world generation and restore it when opening a world.
- [ ] Test interrupted saves and prove pending industrial outputs are neither lost nor duplicated.
- [ ] Complete the full CI matrix on the current `main` HEAD; previous CI failures in formatting, Clippy, or compilation are not passes.
