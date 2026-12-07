# Rustoria Master Execution Checklist

> Canonical project sequence and progress tracker. Update this file as work is completed; do not restart completed systems or silently reorder phases.
>
> Repository: `ReMahmoud98/Rustoria`  
> Working branch: `rustoria/continuous-world-performance`  
> Baseline reviewed: commit `12fcb20b68f7cecc9db040de6e245959a655603e` (2026-12-07)  
> Product: a playable Minecraft-like voxel sandbox game, not a launcher.

## Working rules

1. Continue from the current working branch and inspect the current implementation before changing anything.
2. Preserve existing working code, save formats, world data, tests, and attribution/license notices.
3. Implement the game, simulation, world systems, rendering support, content registry, and mod engine in Rust. Keep Android Java/Kotlin limited to platform lifecycle, permissions, document picker/SAF, and the smallest JNI bridge that Android requires.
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
- [ ] Android ARMv7/x86_64 native ABI job result must be confirmed; at last inspection the NDK/ABI job was still running.
- [ ] Inspect remaining source files and tests before modifying the next subsystem.
- [ ] Reconcile this checklist with the existing `docs/EXECUTION_PLAN.md` and `docs/ENGINE_WORKLIST.md` without discarding useful requirements.

## First-pass architecture findings (2026-12-07)

- `WorldSession` in `crates/world/src/session.rs` owns a `World` and already centralizes metadata, player state, inventory, game rules, block edits, and generation-snapshot save/load.
- `TerrainRuntime` in `crates/engine/src/terrain_runtime.rs` separately owns another `World`; it also owns streaming state, generation/mesh workers, mesh revisions, and render-side chunk lifecycle.
- `NativeTerrainSession` currently owns `TerrainRuntime` only; it does not yet own or coordinate a `WorldSession`.
- This confirms the Phase 1 integration risk: gameplay/save state and streamed/rendered terrain can become separate world copies unless their ownership boundary is deliberately unified.
- There are two persistence paths: the generation-manifest snapshot API used by `WorldSession`, and the older per-file `WorldStorage` path used by `TerrainRuntime::save_dirty_chunks`. Do not combine or delete either path until the intended migration and compatibility behavior is proven by tests.
- `WorldDocumentStorage.java` contains the Android SAF adapter and transaction locking; keep this platform-specific layer narrow while Rust owns world/session decisions.
- Existing `WorldSession` already persists player state, inventory, rules, and chunk snapshots, but its current player movement operates on the session-owned `World`, not automatically on `TerrainRuntime`'s streamed world.
- No code refactor has been made as part of this audit; the checklist addition is documentation-only.

## Phase 0 — Repository control and architecture audit

- [ ] Re-read the current branch HEAD, open PRs, CI status, and working tree before each implementation batch.
- [ ] Read all Rust crate manifests, module trees, public APIs, tests, Android Gradle configuration, manifest, JNI bridge, and storage integration.
- [ ] Map ownership and data flow between world session, world/chunk storage, terrain runtime, renderer, player state, and Android lifecycle.
- [ ] Identify duplicate sources of truth, stubs, TODOs, unsafe blocks, unbounded allocations, and platform-specific assumptions.
- [ ] Write/refresh an architecture map and dependency boundaries.
- [ ] Confirm the supported Android ABIs and actual minimum Android/API requirements from project configuration.

## Phase 1 — One authoritative world/session and durable persistence

- [ ] Define one authoritative world/session state; rendering, simulation, and persistence must consume the same state.
- [ ] Connect generated/edited chunks to the authoritative world manager rather than maintaining disconnected render-only and save-only copies.
- [ ] Define stable world identity, metadata, seed, generator version, game mode, difficulty, and world format version.
- [ ] Implement transactional chunk/world writes and safe recovery from interrupted writes.
- [ ] Persist player position, rotation, health, hunger, inventory, selected hotbar slot, game rules, and world time.
- [ ] Load and validate saved worlds; handle missing, corrupt, older, and unsupported data safely.
- [ ] Preserve backward compatibility or provide explicit, tested migrations for existing save data.
- [ ] Integrate Android SAF/document-tree access without blocking the render thread.
- [ ] Add round-trip, interrupted-write, corruption, migration, and Android storage tests.

## Phase 2 — Playable runtime loop and interaction

- [ ] Establish a deterministic fixed-step simulation loop separated from rendering.
- [ ] Connect Android lifecycle pause/resume, surface recreation, and app backgrounding to the Rust runtime safely.
- [ ] Complete camera orientation, movement input, touch controls, and configurable sensitivity.
- [ ] Implement player collision, gravity, jumping, ground detection, and safe spawn resolution.
- [ ] Implement ray selection against world blocks.
- [ ] Implement block breaking, placement, reach limits, and correct world/chunk dirty marking.
- [ ] Connect block drops and pickup collection to player inventory.
- [ ] Add a functional in-game HUD and pause/menu flow; launch directly into game/world selection, not a launcher workflow.
- [ ] Add end-to-end tests for create world → enter world → edit blocks → save → exit → reload.

## Phase 3 — World streaming, terrain, and rendering completion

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

## Phase 7 — Rustoria Mod Engine

- [ ] Specify a versioned mod manifest, namespaced IDs, dependency constraints, and compatibility policy.
- [ ] Choose a safe extension boundary (data-driven packs first; sandboxed executable extensions only with a defined security model).
- [ ] Implement mod discovery, validation, dependency resolution, ordering, and conflict reporting.
- [ ] Allow mods to register blocks, items, recipes, entities, assets, and configuration through stable Rust APIs/data schemas.
- [ ] Add resource-pack and asset override rules with deterministic precedence.
- [ ] Add save compatibility checks and clear warnings when a world depends on missing mods.
- [ ] Implement mod profiles per world and reproducible mod lists.
- [ ] Add install/remove/update flows with staging, integrity checks, rollback, and no partial writes.
- [ ] Build sample mods and compatibility tests before exposing the system as stable.

## Phase 8 — Android product integration and UI

- [ ] Keep platform glue minimal and route game logic through Rust/JNI.
- [ ] Complete Android surface, input, lifecycle, storage, permissions, and audio integration.
- [ ] Build original Rustoria menus: title, world list/create, settings, pause, inventory, crafting, and mod management.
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
- [ ] Confirm mod failure recovery and world safety.
- [ ] Audit licenses, notices, original assets, and third-party dependencies.
- [ ] Produce release build artifacts only after the full validation batch passes.
- [ ] Publish release notes listing implemented features and known limitations accurately.

## Current execution pointer

**Next exact work:** complete the Phase 0 inventory of remaining crate modules, tests, Android JNI/lifecycle wiring, ABI configuration, and CI results. Then design (before coding) a single authoritative ownership boundary connecting `WorldSession` gameplay/persistence state with `TerrainRuntime` streaming/meshing state. Do not create a third world copy, discard either persistence format, or begin Phase 2 gameplay expansion until the migration strategy and round-trip tests are explicit.

**Current batch rule:** inspect first, document the ownership/persistence design, then implement a coherent group of Phase 1 tasks. Update this file after each coherent group and run the comprehensive validation suite once at the batch boundary. No intermediate APK packaging.
