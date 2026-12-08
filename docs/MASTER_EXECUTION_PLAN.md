# Rustoria — Master Ordered Execution Plan

This is the single source of truth for implementation order. It consolidates gameplay, persistence, Rust-only, rendering, built-in content, and ARMv7 performance tasks. Do not silently drop an unfinished item when adding new work.

## Product and engineering invariants

- Rustoria is an independent voxel sandbox game, not a Minecraft launcher or compatibility layer.
- Target broad feature depth and familiar block-survival gameplay, implemented clean-room in Rust.
- All application-owned logic belongs in Rust: simulation, world, content, inventory, crafting, UI state, input mapping, persistence orchestration, rendering policy, frame scheduling, built-in content catalogues, diagnostics.
- Android Java/Kotlin is limited to OS entry points and forwarding lifecycle, SAF/document-picker, and graphics-surface events until equivalent Rust-owned paths are proven. Gradle, manifest, resources, and signing remain packaging metadata.
- Never copy Minecraft source, proprietary textures, sounds, fonts, names, logos, branded UI, or world data. Rustoria uses original content and identity.
- ARMv7 / 32-bit Android and bounded memory are first-class constraints. Do not trade stable frame pacing for unlimited background work.
- No APK/release claim until source validation, CI, device acceptance, and data-preservation gates pass.
- Do not mark a feature complete because a data structure or interface exists. Completion requires integration, tests, and relevant device evidence.

## Current baseline — foundations only, not a playable game

- The active Rust workspace contains engine, world, renderer, gameplay, and content-registry crates. External mod API/manifest/loader crates are retired from the active workspace.
- Basic player movement/collision, DDA block targeting, mining/placement, 27-slot block inventory, hotbar, survival state, player save v2, item/recipe registry, stable content keys, material metadata, terrain generation/meshing workers, native terrain session, packed mesh bridge, GLES preview, GPU residency safeguards, and adaptive frame-work scheduling have been started.
- External mod execution is not part of the product. All game content and gameplay systems are compiled into Rustoria.
- The GLES preview is not the complete player-camera renderer.
- World chunks and player state are not yet one atomic committed save generation.
- Stable content-key inventory is not yet unified with gameplay's numeric block inventory or chunk persistence.
- No finished texture pack, complete HUD/menu, entity simulation, multiplayer, or release-ready game loop exists.
- Recent source edits have not yet passed a workspace test/CI/device validation pass. Do not infer they compile.

## Phase 0 — Repository integrity and baseline audit

- [ ] Confirm active branch and working tree; preserve the existing draft PR and do not merge without approval.
- [ ] Inspect every changed Rust file from the recent gameplay/persistence batches.
- [ ] Resolve compile errors, formatting damage, missing enum variants/imports, and Rust 1.75 compatibility.
- [ ] Audit workspace crate dependencies and prevent cyclic dependencies.
- [ ] Run formatter, workspace tests, and static checks once the source audit batch is complete.
- [ ] Record exact failing tests and fix them before adding another large subsystem.
- [ ] Keep a known-limitations section accurate; no unverified feature is labelled complete.

## Phase 1 — Durable world and player persistence

- [ ] Inspect and document the existing world manifest/generation transaction API and storage adapters.
- [ ] Extend the committed generation format to include a player snapshot alongside metadata and chunk references.
- [ ] Stage all changed chunks and player bytes under a new generation; verify lengths, versions, positions, and checksums before publication.
- [ ] Publish one new manifest pointer only after every referenced file is fully written and verified.
- [ ] Ensure failed writes leave the previous committed generation loadable.
- [ ] Add recovery for abandoned staging generations and interrupted publication.
- [ ] Keep compatibility readers for existing worlds; never silently overwrite or discard user data.
- [ ] Integrate stable namespaced block/item keys into persisted palettes; runtime numeric IDs must be remapped on load.
- [ ] Unify ContentInventory and gameplay inventory without losing stack counts, selected hotbar, or unknown content keys without destructive data loss.
- [ ] Add world creation metadata, spawn point, world options, and save migration versions.
- [ ] Add deterministic tests for corruption, interrupted writes, missing files, duplicate coordinates, old-version migration, and recovery.
- [ ] Integrate save scheduling with Rust-owned session lifecycle and Android SAF bridge; Android only forwards picker/URI operations.
- [ ] Add explicit save status, retry, and storage-full errors to Rust UI state.

## Phase 2 — Authoritative gameplay simulation

- [ ] Establish a fixed-timestep simulation with a bounded accumulator and explicit catch-up cap.
- [ ] Separate simulation tick from display refresh; rendering must never force an unbounded simulation catch-up.
- [ ] Upgrade collision to robust swept-AABB or equivalent continuous collision where profiling justifies it.
- [ ] Add configurable reach, mining cooldown, block selection outline data, and interaction validation.
- [ ] Add block hardness, mining progress, tool requirements, tool tiers, durability, and drops.
- [ ] Add block placement rules, orientation/state data, and interactive block behavior.
- [ ] Complete item definitions, stack rules, equipment slots, crafting grids, recipe categories, and recipe discovery.
- [ ] Add workstations and container inventories with server-authoritative transaction rules.
- [ ] Add health, hunger, saturation, exhaustion, damage sources, death state, respawn, and difficulty options as a coherent loop.
- [ ] Add status effects and environmental damage only after their data, UI, save, and tick budgets are defined.
- [ ] Add deterministic simulation tests and save/reload integration tests for every gameplay system.

## Phase 3 — World generation and streaming

- [ ] Audit terrain generation for deterministic seeds and cross-version reproducibility.
- [ ] Add configurable terrain layers, caves, ores, rivers/lakes, coastlines, and underground structures.
- [ ] Add a biome/region registry using stable namespaced identifiers.
- [ ] Add temperature/moisture or another bounded biome-selection model with deterministic blending.
- [ ] Add trees, vegetation, surface decoration, and structure placement with reproducible feature seeds.
- [ ] Keep generation jobs bounded, cancellable, and prioritized by distance and visibility.
- [ ] Prevent worker queues from growing with exploration speed; define explicit backpressure and cancellation.
- [ ] Ensure chunk border data is available for seamless mesh generation without loading unbounded neighbors.
- [ ] Add streaming hysteresis to prevent chunk load/unload thrashing near view-distance boundaries.
- [ ] Add persistent world edits and safe regeneration rules for missing chunks.
- [ ] Test long-distance travel, negative coordinates, world edges, cancellation, and deterministic regeneration.

## Phase 4 — Production renderer and frame pacing

- [ ] Replace the diagnostic/preview path with a production renderer driven by the Rust-owned player camera and world session.
- [ ] Keep GLES2 as the ARMv7 baseline; isolate optional renderer enhancements behind capability checks.
- [ ] Add original texture files, validated asset manifest, atlas packing, UV generation, and atlas sampling.
- [ ] Add atlas gutters or texture-array alternatives where supported to prevent texture bleeding.
- [ ] Add opaque, cutout, and transparent render queues with correct depth/blend policy.
- [ ] Add frustum and distance culling; avoid rebuilding unchanged chunk meshes.
- [ ] Add greedy or equivalent mesh optimization only after profiling, preserving face/material boundaries.
- [ ] Use packed vertex formats and reusable buffers; avoid per-frame allocations and Java-side vertex expansion.
- [ ] Add camera matrices, view/projection, touch look, block outline, crosshair, and world interaction.
- [ ] Upload only changed meshes in a strict per-frame byte/time budget; acknowledge uploads only after GL success.
- [ ] Delete GPU resources only on the GL context thread; handle context loss and surface recreation.
- [ ] Track GPU residency and enforce configurable GPU/CPU memory ceilings with safe eviction.
- [ ] Add mip/filter/anisotropy quality tiers based on actual GLES capability and memory budget.
- [ ] Add lighting in stages: directional sunlight, block light, ambient occlusion approximation, then optional effects.
- [ ] Add sky, fog, clouds, weather visuals, and particles with scalable quality levels.
- [ ] Add dynamic resolution/render scale only if measurements show it helps the target device.
- [ ] Never block the render thread on disk, world generation, mesh building, network, or external code execution.

### Frame-time and performance engineering gates

- [ ] Define a frame-time budget from the device refresh rate; 60 Hz is 16.67 ms per frame and 30 Hz is 33.33 ms, but do not promise either before measurement.
- [ ] Measure CPU frame time, simulation time, render submission time, GPU time where supported, missed-vsync count, and p50/p95/p99 frame intervals.
- [ ] Measure cold start, world entry, chunk generation, mesh build, mesh upload, inventory open, and save latency separately.
- [ ] Use Android frame pacing/Choreographer for display scheduling; do not hard-code a 30 FPS render cap.
- [ ] Keep world streaming/background generation independently paced from drawing.
- [ ] Use adaptive work budgets with hysteresis: reduce generation/meshing/upload work during slow frames and restore gradually after sustained stability.
- [ ] Reserve CPU for input, simulation, and drawing; background workers must not starve the render thread.
- [ ] Bound worker count, queue depth, in-flight chunk snapshots, temporary mesh memory, and upload bytes.
- [ ] Reuse scratch buffers, avoid hot-loop heap allocation, and avoid unnecessary JNI copies.
- [ ] Profile lock contention and avoid holding world/session locks across GL or storage calls.
- [ ] Benchmark view distance, chunk dimensions, mesh format, lighting, particles, and texture quality as independent variables.
- [ ] Establish low/medium/high graphics presets with ARMv7-safe defaults.
- [ ] Add thermal and sustained-load testing; short peak FPS is not an acceptance result.
- [ ] Report measured values and test conditions; never invent FPS gains or infer GPU timing from CPU timing.

## Phase 5 — Rust-owned UI, input, and Android boundary

- [ ] Complete Rust screen/navigation state models for title, world list, create world, pause, settings, inventory, crafting, and built-in content catalogue.
- [ ] Complete touch controls, look sensitivity, invert-Y, button layout, hotbar selection, and interaction gating in Rust.
- [ ] Add keyboard, mouse, and controller input abstraction without duplicating gameplay logic.
- [ ] Add accessibility options: UI scale, readable contrast, configurable controls, and text localization foundations.
- [ ] Connect Android touch/lifecycle/surface/SAF events through a narrow native bridge.
- [ ] Keep Android code as an OS adapter only; no gameplay decisions or authoritative UI state in Java/Kotlin.
- [ ] Define opaque handle ownership, thread affinity, error mapping, and shutdown behavior for all JNI calls.
- [ ] Add lifecycle tests for pause/resume, rotation/surface recreation, background/foreground, and process recreation.
- [ ] Preserve existing user data and SAF grants during migration; never delete a working adapter before parity tests.

## Phase 6 — Creatures, ecology, and world events

- [ ] Add entity IDs, component/state model, bounded entity storage, and deterministic tick ownership.
- [ ] Add passive creature movement, navigation, collision, and despawn rules.
- [ ] Add hostile creature AI, perception, pathfinding budgets, and safe spawn constraints.
- [ ] Add creature health, damage, drops, interaction, and persistence.
- [ ] Add breeding/behavior systems only after entity budgets and save compatibility are stable.
- [ ] Add ambient wildlife, environmental interactions, and sound event scheduling.
- [ ] Use spatial partitioning and per-region simulation budgets to keep large worlds bounded.
- [ ] Add tests for entity save/load, chunk migration, unload/reload, and deterministic behavior.

## Phase 7 — Time, lighting, weather, and sound

- [ ] Add deterministic world clock, day/night cycle, and configurable time progression.
- [ ] Add sunlight propagation and block-light propagation with incremental bounded updates.
- [ ] Add weather states and original weather visuals/audio.
- [ ] Add biome ambience and positional sound events through a Rust-owned audio event system.
- [ ] Create original sound effects/music assets; do not copy third-party game audio.
- [ ] Add audio quality and voice/effect controls, focus handling, and lifecycle-safe audio shutdown.
- [ ] Profile lighting and audio CPU/memory cost on ARMv7 before enabling expensive effects by default.

## Phase 8 — Built-in content and progression

- [ ] Expand the compiled-in Rust block catalogue with stable IDs, collision/opacity/light properties, and original material references.
- [ ] Expand the compiled-in Rust item catalogue and unify item/block identity, stack limits, inventory, and save formats.
- [ ] Add complete shaped/shapeless recipes, recipe categories, discovery, and crafting-station rules.
- [ ] Add built-in tools, mining tiers, durability, drops, equipment, and progression tables.
- [ ] Add built-in entities, biomes, structures, sounds, and world features as Rust-owned registries.
- [ ] Version and hash the compiled-in content catalogue so saves can identify the exact content schema used.
- [ ] Add non-executable, schema-validated data packs only if later required; they may configure approved data but never load external code.
- [ ] Add deterministic catalogue tests and save/reload compatibility tests for every content expansion.
- [ ] Keep all content definitions and behavior in the Rust workspace; do not add an external mod runtime or package loader.

## Phase 9 — Multiplayer and shared worlds

- [ ] Stabilize single-player simulation and atomic persistence before multiplayer implementation.
- [ ] Define a versioned network protocol and authoritative server simulation.
- [ ] Add authentication/session identity without embedding secrets in world files or logs.
- [ ] Add bounded packet sizes, rate limits, input validation, and disconnect/recovery rules.
- [ ] Add chunk streaming, entity replication, inventory transactions, and conflict-safe block edits.
- [ ] Add host/local-network discovery as an optional transport, with explicit Android permission/lifecycle handling.
- [ ] Add server-side base-game content version/hash compatibility checks.
- [ ] Add abuse prevention, moderation controls, and safe defaults for public sessions.
- [ ] Test latency, packet loss, reconnect, version mismatch, and malicious packet handling.

## Phase 10 — Quality, compatibility, and release

- [ ] Add unit, property, integration, fuzz, and regression tests for serialization, parsers, world edits, and network boundaries.
- [ ] Add CI for formatting, workspace tests, Android ARMv7 compilation, dependency/license checks, and reproducible artifacts.
- [ ] Validate on the actual 32-bit ARMv7 Android target, not only an emulator or desktop.
- [ ] Test clean install, update-over-existing-install, interrupted update, low storage, permission denial, and save recovery.
- [ ] Test long sessions, repeated world transitions, large explored worlds, entity-heavy scenes, and thermal throttling.
- [ ] Capture reproducible frame-time and memory reports for each graphics preset.
- [ ] Verify user worlds and settings survive app updates.
- [ ] Audit original assets, licenses, attribution, privacy, and data handling.
- [ ] Prepare release notes that distinguish implemented features from planned features.
- [ ] Build a release APK only after all blocking gates pass and the user approves the release step.


## Source audit findings — 2026-12-06

The following are confirmed by reading the current branch source; they are not compile/test results:

- `GameSession::save_player_state` and `load_player_state` serialize/restore player, legacy numeric-block inventory, tick, and survival independently of world chunks.
- `WorldSnapshot` and `WorldManifest` currently cover metadata and chunk payloads only. The manifest has no player-state digest or content-registry identity field.
- The older `WorldStorage::save_world` path writes metadata and chunks as individually atomic files, but its own API documentation correctly states that the multi-file save is not crash-atomic.
- `GenerationWorldStorage` is a separate generation-based protocol; it stages and verifies metadata/chunks before manifest publication. Its trait currently has no generation-scoped player-state read/write methods.
- `PlayerSave` version 2 persists runtime `Block(u16)` values. Those IDs are not a durable content identity; stable namespaced keys must replace or supplement them before future content expansion is considered safely persistent.
- `ContentInventory` uses `ContentKey`, but it is currently separate from `GameSession`'s gameplay inventory. Crafting is registry-level logic and is not yet connected to the in-world session/HUD.
- `SurvivalState::tick` caps each call's delta at one second. The planned fixed-step simulation must call it with fixed bounded steps; passing a large frame delta directly would discard elapsed survival time.
- The current session permits movement/ticking after health reaches zero; a coherent death/respawn state machine remains unfinished.
- These source observations do not establish that the current workspace compiles. A full workspace validation is still required before further integration is treated as stable.

### Atomic-save format design constraints

A detailed byte-layout and transaction contract is now recorded in [ATOMIC_WORLD_PLAYER_SAVE_PROTOCOL.md](ATOMIC_WORLD_PLAYER_SAVE_PROTOCOL.md). It is a design record only; implementation and validation remain pending.

- Keep the current manifest reader available for existing worlds; introduce a new manifest version rather than silently changing version-1 byte layout.
- New generation files must include a bounded player snapshot and a stable content-registry/schema identity.
- Manifest entries must authenticate the player snapshot bytes as well as metadata and chunks.
- Commit ordering remains: validate all inputs -> stage all generation files -> read back and verify every file -> publish exactly one manifest pointer.
- Loading must pin one parsed manifest and resolve player, metadata, and chunks from that exact generation.
- A missing/corrupt player snapshot must return an explicit load error; never silently create a default player or mix player state from another generation.
- Legacy migration must be explicit and non-destructive. Preserve the previous committed generation until the new generation is verified and published.
- The storage backend must provide an atomic manifest replacement contract and serialized world-scoped transactions; do not claim crash consistency for adapters that cannot meet it.


## Immediate next execution batch

1. Finish source audit of the recent gameplay/save/crafting edits and record any compile blockers.
2. Validate the workspace at a meaningful milestone and fix all compile/test failures.
3. Implement v2 manifest encoding/decoding while preserving exact v1 decoding behavior.
4. Extend GenerationWorldStorage and every backend/test double with required player and schema payload operations.
5. Integrate bounded stable-key player serialization; keep runtime numeric IDs out of durable saves.
6. Implement stage/read-back verification/one-manifest publication and pinned-generation load.
7. Add interruption, corruption, migration, and no-mixed-generation tests before marking Phase 1 complete.
8. Only then proceed to the next large gameplay/render integration batch.

## Work log

- 2026-12-06: Consolidated the previously tracked Rust-only policy, gameplay parity, persistence, renderer, ARMv7 frame pacing, external mod runtime (now retired), and future multiplayer tasks into this ordered master plan.
- 2026-12-06: Source inspection reconfirmed that player save v2 is separate from world chunk persistence and that recent changes have not yet been validated. The immediate batch remains source audit, meaningful validation, then atomic world/player persistence.

## Persistence design artifact

- Detailed compatibility-first player/world atomic save contract: [PLAYER_WORLD_ATOMIC_SAVE_DESIGN.md](PLAYER_WORLD_ATOMIC_SAVE_DESIGN.md). This is a design gate only; implementation and tests remain pending.

- 2026-12-06: Added `docs/ATOMIC_WORLD_PLAYER_SAVE_PROTOCOL.md` with a backward-compatible v2 manifest layout, storage contract, commit/load algorithms, migration rules, and required regression tests. This is a design milestone only; no runtime save behavior changed and no tests/build were run.


## Phase 1 implementation progress — 2026-12-06

Completed in this batch:
- Extended `GenerationWorldStorage` with generation-scoped player payload read/write operations.
- Extended `WorldSnapshot` with an optional bounded player payload.
- Commit now stages player bytes, reads them back byte-for-byte, and publishes a v2 manifest with a player digest only after verification. Snapshots without player bytes continue to emit v1 manifests.
- Pinned-manifest loading now requires and verifies the player payload whenever the manifest is v2; missing/corrupt player data is a hard load error.
- Fixed the manifest decoder's minimum-length check so valid minimal v1 manifests (zero chunks) remain readable.
- Added transaction tests for v2 player staging/verification, missing player rejection, and v1 world-only compatibility.

Commits pushed to this branch:
- `26464ea` — generation-scoped player staging and v2 commit path.
- `526b637` — minimal legacy v1 manifest decoder fix.
- `ca73f96` — v1/v2 generation transaction tests.
- `be0d8ac` — avoid duplicate player payload reads during committed load.

Still open before Phase 1 can be marked complete:
- Add and validate a production storage backend for generation-scoped files (including Android SAF semantics); the in-memory transaction test backend is not a production backend.
- Integrate `GameSession::save_player_state` and its decoder at the application/session boundary so world and player are actually submitted as one `WorldSnapshot`.
- Validate player bytes with the gameplay decoder before staging, and plan stable content-key inventory migration; the current player payload still stores numeric block IDs.
- Add interruption/corruption tests for player write and read-back, pinned-generation selection and explicit v1-to-v2 migration.
- Run formatting, workspace tests and static checks before claiming this phase validated. No APK build was started.


### Follow-up implementation commits — 2026-12-06

Additional work pushed after the initial Phase 1 batch:
- Manifest v2 now authenticates a bounded player payload while v1 encoding/decoding remains supported.
- Android JNI and the SAF document adapter now read/write generation-scoped player files (`g<generation>_player.rply`).
- SAF storage enforces a 4 KiB player payload limit and allows the larger v2 manifest bound.
- New player-aware load APIs return the verified player bytes for the same pinned manifest generation. The legacy two-value load APIs still reject missing/corrupt v2 player files.
- Added a SAF instrumented test for player-file round-trip and size-limit rejection.

Latest commits include `79d8b83` (manifest v2), `87802d1` (JNI bridge), `24b9707` (SAF player files), `0e33ed6` (player-aware load API), and `9dcc24e` (SAF instrumented test).

Remaining integration gap: `GameSession` is not yet wired to build and restore the same `WorldSnapshot`; stable content-key persistence is also pending. The CI workflow is configured for pull-request Rust checks, Android JVM tests, SAF instrumentation compilation, and ARMv7/x86_64 native checks without APK packaging. These checks have not yet been observed passing for this batch.

### Atomic save implementation continuation — 2026-12-06

Pushed incremental implementation updates:
- Manifest v2 now supports both explicit player-present and player-absent records; v1 remains the default for legacy world-only writes.
- Corrected player-aware loading to avoid reading the same player payload twice.
- Added corruption rejection coverage for a committed v2 player payload.
- Updated the WorldSession in-memory storage fixture for the expanded storage trait.
- Added GameSession::build_atomic_save_snapshot, which packages world chunks and encoded player/inventory/survival state into one WorldSnapshot for the generation commit path.
- Hardened Android SAF logical-name validation and generation-name validation for player files.

Commits in this continuation:
- 74c40a9 — explicit player-absent Manifest v2 support.
- 48e49df — avoid duplicate player reads during load.
- 8e72027 — validate SAF player generation names.
- aaa2f70 — reject corrupted player payloads.
- 2b1757b — update WorldSession test storage fixture.
- d198b3f — package GameSession state into an atomic world snapshot.

Validation status: no formatter, Rust workspace test, Android test, native build, or APK build has been run for this continuation. Phase 1 remains incomplete. The player save still serializes numeric block IDs, and the production Android storage path and full migration/failure matrix still require end-to-end validation.


### Stable inventory persistence bridge — 2026-12-06

Pushed a first bounded stable-key inventory snapshot layer:
- Added `crates/content-registry/src/stable_inventory.rs` and exported it from the crate.
- The `RINV` v1 format stores up to 27 inventory slots as namespaced `ContentKey` strings, stack counts, and selected hotbar index; it does not serialize runtime numeric block IDs.
- Decoder enforces total size, exact slot count, key length/UTF-8/namespace validation, stack limits, hotbar bounds, checksum, and registry membership.
- Restore resolves each stable key through the currently loaded `BlockRegistry`; unknown/missing content is rejected rather than silently remapped.
- Added tests for built-in round-trip, built-in content resolution, unknown key rejection, checksum corruption, and invalid stack state.

Commits pushed:
- `6b0dc18` — add stable-key block inventory snapshot format.
- `be027bf` — expose stable block inventory snapshots.

Important boundary: this is a standalone migration-safe inventory codec, not yet the payload used by `PlayerSave` or `GameSession::build_atomic_save_snapshot`. The active player payload still uses legacy numeric IDs until the gameplay/session integration and explicit v2 migration policy are implemented. No tests, formatter, Android checks, or APK build were run in this batch.


### PlayerSave v3 stable-key integration — 2026-12-06

Pushed the first gameplay integration of the stable inventory codec:
- `PlayerSave::encode_stable(&BlockRegistry)` writes a bounded `RPLY` v3 envelope containing player/survival state plus the stable `RINV` inventory payload.
- `PlayerSave::decode_stable(bytes, registry)` verifies version, declared size, checksum, inventory length, stable keys and active-registry membership. It resolves keys to current runtime IDs only after validation, then reuses the existing v2 player/survival validator.
- Existing `PlayerSave::encode/decode` remain v2 for compatibility and explicit legacy migration; v3 is a separate API and does not silently reinterpret v2 numeric IDs.
- `GameSession::build_atomic_save_snapshot_stable` now packages v3 player bytes with world chunks in one `WorldSnapshot`.
- `GameSession::load_player_state_stable` decodes completely before assigning any session fields, so an unknown/missing mod key cannot partially mutate the live session.
- Added tests for stable v3 round-trip, unknown runtime IDs, missing content, checksum rejection, legacy v2 decode preservation, atomic snapshot creation and failed restore non-mutation.

Commits pushed for this batch:
- `213b4ad` — add stable-key player save format v3.
- `6267b9b` — link gameplay to stable content registry.
- `6928685` — integrate stable-key player snapshots into game sessions.
- `e0fa6ae` — add stable save and compatibility tests.
- `7a11d8e` — correct checksum test assertion.
- `52c6964` — test stable restore through game sessions.

Remaining before calling this path production-ready:
1. Run workspace formatting and Rust tests; resolve all compile/test failures.
2. Add a pinned-generation restore entry point that loads world + player bytes from the same manifest and constructs a gameplay session only after both decode successfully.
3. Define and implement explicit v2 numeric-ID migration mapping; do not assume arbitrary old numeric IDs map to current stable content.
4. Exercise Android SAF read/write and full failure/recovery matrix.

No APK was built in this batch.


### Same-generation gameplay restore entry point — 2026-12-06

Added `GameSession::load_committed_stable(storage, registry)`:
- Reads world metadata, chunks, and optional player bytes through `load_committed_snapshot_with_player`, which pins one committed manifest for the entire load.
- Rejects legacy v1 snapshots with no player payload using an explicit `MissingPlayerSnapshot` error; no default player is silently combined with an older world.
- Decodes and validates the v3 player payload against the active content registry before constructing the live `GameSession`.
- Only after all world and player validation succeeds does it assemble the session. Missing/corrupt chunks, manifest/player digest failures, or unresolved content keys return errors without exposing a partially restored session.

Commits:
- `81f1c0e` — add pinned-generation gameplay restore entry point.
- `1c1b0ed` — correct the generic restore error declaration.

Validation status: no workflow runs were triggered for the recent push commits, and this environment has not executed Cargo formatting/tests. The new API is source-level work pending compilation. APK build remains deferred.


### Explicit legacy migration and committed-session integration tests — 2026-12-06

Extended the stable persistence path with guarded legacy migration:
- Added `PlayerSave::migrate_v2_to_stable`, which requires the caller to supply an explicit mapping from each occupied legacy numeric block ID to a `ContentKey`.
- Migration rejects missing mappings, duplicate mappings for the same legacy ID, and keys absent from the active registry. It does not infer mappings from numeric ordering.
- Player transform, velocity, orientation, ground state, tick, hotbar selection, stack counts, and survival snapshot are carried into the stable v3 payload.
- Added tests for successful explicit migration and all three mapping rejection cases.

Added gameplay-level committed restore coverage:
- A generation storage test fixture exercises the actual `commit_snapshot` → `GameSession::load_committed_stable` path.
- Tests cover restoring world blocks and player/inventory/survival state from one committed generation.
- Tests verify that a legacy generation without player data is rejected by the stable gameplay restore API.

Commits:
- `91b6b47` — add explicit legacy player save migration mapping.
- `efbdad5` — test explicit legacy save migration safeguards.
- `d25119a` — test committed stable world and player session restore.

Validation remains pending: no Cargo formatter, Rust workspace tests, Android JVM/instrumentation tests, native ARMv7 build, or APK build were run. These are authored source tests, not evidence of passing tests. Phase 1 remains open until the code compiles and the storage/device failure matrix passes.


## Ordered execution checklist — current control point (2026-12-06)

This checklist is the active order of work. Items are not marked complete merely because source code or tests were authored; completion requires the listed validation evidence.

1. **Persistence source audit — IN PROGRESS**
   - [x] Stable-key inventory codec and v3 player envelope are present.
   - [x] Explicit v2 numeric-ID migration API rejects missing, duplicate, and unregistered mappings.
   - [x] Same-manifest world/player restore entry point is present.
   - [x] Source-level tests cover explicit migration and committed restore.
   - [ ] Run `cargo fmt --all -- --check`, `cargo check --workspace --all-targets`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.
   - [ ] Fix every compile, lint, formatting, and test failure before extending persistence.
2. **Persistence failure matrix — NOT VALIDATED**
   - [ ] Corrupt/missing v3 player payload, unknown content key, invalid stable key, bad length/checksum.
   - [ ] Interrupted metadata/chunk/player staging and manifest publication.
   - [ ] Verify previous committed generation remains readable after every failed commit stage.
   - [ ] Verify legacy v1 world-only load remains available only through explicit legacy APIs.
3. **Android SAF integration — NOT VALIDATED**
   - [ ] Compile Android JVM tests and SAF instrumentation.
   - [ ] Exercise player generation read/write, bounds, missing files, provider permission loss, atomic replacement/recovery.
   - [ ] Confirm process-wide transaction locking and provider behavior under interruption.
4. **Gameplay simulation — SOURCE WORK EXISTS; VALIDATION PENDING**
   - [x] Add source tests for horizontal wall collision, unloaded-chunk blocking, loaded-neighbor collision across a negative-coordinate seam, and ceiling collision. Existing floor/jump tests retained.
   - [ ] Execute and fix collision, unloaded-boundary, mining/placement rollback, and survival tests; source coverage alone is not validation.
   - [x] Add a bounded 60 Hz fixed-step clock and route GameSession movement/survival through it; frame catch-up is capped at eight steps and accumulated backlog at 250 ms. Source tests added; execution/compilation remains pending.
   - [x] Add explicit dead-player pause and respawn entry point; block ticking, mining, and placement while dead. Respawn resets player/survival/clock and currently preserves inventory/world edits until a drop system exists. Source test added; compilation/test execution pending.
5. **World generation and streaming**
   - [ ] Audit deterministic generation and negative-coordinate seams.
   - [ ] Bound generation queues, resident chunks, cancellation, and eviction.
   - [ ] Validate load/unload and edit behavior at chunk boundaries.
6. **Renderer and performance**
   - [ ] Validate mesh correctness, GPU resource lifecycle, upload/removal backpressure.
   - [ ] Measure frame-time percentiles, memory, and thermal behavior on ARMv7 hardware; do not claim FPS gains without measurements.
7. **Rust-owned UI and Android boundary**
   - [ ] Keep Android Java/Kotlin limited to required OS integration.
   - [ ] Move game UI state, touch mapping, menus, inventory/HUD state, and game orchestration to Rust.
8. **Game systems and content**
   - [ ] Creatures/ecology, time, lighting, weather, sound, recipes, and progression.
   - [ ] Define and validate a versioned sandboxed Rustoria mod API/runtime.
9. **Multiplayer**
   - [ ] Define authority, protocol, identity, reconnect, and bounded network queues before implementation.
10. **Release gates**
    - [ ] Full workspace/Android/ARMv7 checks green.
    - [ ] Device acceptance and save-upgrade/data-preservation checks complete.
    - [ ] Only then prepare a diagnostic APK; no release or merge without explicit approval.

**Current evidence:** the source updates through `d2e8437` are pushed to `fix/saf-instrumentation-format-bounds`. The GitHub Actions lookup for that push returned no workflow runs. No Cargo, Gradle, instrumentation, ARMv7, or APK validation has been executed in this environment. Therefore steps 1–3 remain open and APK packaging remains blocked.


### Survival elapsed-time correction — 2026-12-06

- Updated `SurvivalState::tick` to consume elapsed time in bounded one-second slices, rather than silently truncating every call to at most one second.
- Regeneration and starvation timers now process every complete interval within the accepted delta.
- Added a 60-second catch-up ceiling to prevent an unbounded loop after an extreme/stalled frame delta.
- Added tests comparing one 8-second tick with eight 1-second ticks, plus the catch-up ceiling.
- Commit: `d577e79` — preserve bounded survival simulation elapsed time.

This corrects the survival subsystem's local delta handling; it does not yet provide a global fixed-step accumulator for player movement, world simulation, or rendering. Formatting, compilation, Clippy, and tests remain unexecuted, so validation is still pending.


### Fixed-step gameplay simulation — 2026-12-06

- Added `SimulationClock` with a 60 Hz fixed timestep, fractional-frame accumulation, an eight-step per-frame work cap, and a 250 ms backlog ceiling.
- Routed `GameSession::tick` through the clock. Player movement/collision and survival now receive the same fixed delta; simulation tick count advances per executed simulation step, not per rendered frame.
- Frame look deltas are applied once on the first simulation step and cleared for subsequent catch-up steps, avoiding multiplied camera rotation during a slow frame.
- Added source tests for fractional accumulation, invalid deltas, catch-up bounds, and session tick progression.
- Commits: `f186bc8` (clock) and `5b1cef6` (session integration).

Important behavior: catch-up is intentionally bounded; a long suspension does not simulate unlimited offline time. Remaining fractional time is retained within the 250 ms bound. Tests are authored but have not been executed; no compile/format/Clippy/Android checks were run.


- Follow-up source review corrected the 60-second starvation test to expect health 1, matching the implemented rule that starvation cannot reduce health below one. Commit: `8f03a81`.


### Gameplay lifecycle follow-up — 2026-12-06

- Source review found that the fixed-step integration had not added `simulation_clock` to the `GameSession` struct and committed-restore initializer. Both construction paths now initialize it.
- Added explicit dead-player behavior: simulation ticking, mining, and block placement are rejected while health is zero.
- Added `GameSession::respawn`: restores spawn transform and default survival state, resets the fixed-step accumulator, and preserves inventory/world edits for now. This is a deliberate temporary policy until a world-item drop system exists.
- Added a session test for dead-state gating and respawn.
- Corrected starvation test expectations: health 2 reaches 1 after one four-second interval; health 20 reaches 5 after the capped 60-second catch-up.
- Commits: `22f9ce8` (clock initialization), `148dfd9` / `66fad88` (survival expectations), `5a99290` (respawn), `292c642` (dead interaction guards).

Validation status is unchanged: source-level checks only. No Cargo formatter/check/Clippy/tests or Android/ARMv7 build have been run. The source audit remains open until those checks pass.


### Collision boundary coverage — 2026-12-06

- Added player-controller source tests for stopping before a solid wall, treating an unloaded neighboring chunk as a hard streaming boundary, colliding with a loaded chunk across the negative-coordinate seam, and cancelling upward motion against a ceiling.
- Kept the existing settled-floor and grounded-jump tests.
- Follow-up test-fixture correction preserves the floor terrain while adding wall/ceiling blocks, avoiding accidental chunk replacement in the fixtures.
- Commits: `9583ad1` (collision tests), `41f3292` (fixture correction).

The tests are authored only; they have not been executed. GitHub Actions lookup for the latest commit's pull-request event returned no workflow runs. The available GitHub connection exposes workflow-run inspection but no workflow-dispatch action, so no claim of CI execution is made.


- Follow-up restore hygiene: both legacy and stable in-place player restore paths now reset the fixed-step accumulator, preventing fractional time left over from the pre-restore session from leaking into the restored player state. Commit: `5f09cc5`. Test execution remains pending.


### CI formatting and compile-fix cycle — 2026-12-06

- First CI attempt exposed workspace-wide rustfmt drift (227 reported diff hunks across 18 Rust files). Applied the formatter's exact diff hunks to the affected source files.
- The subsequent CI attempt passed `cargo fmt --all -- --check`.
- `cargo check --workspace --all-targets` then found a moved `ContentKey` in `register_base_materials`: the dirt texture key was consumed by the dirt material and reused by the grass material. The dirt material now receives a clone, preserving the key for the grass face mapping.
- Commits: rustfmt batch commits across affected files; `ed885f7` fixes the moved dirt key.

The next PR check is expected to rerun formatting, workspace compilation, Clippy, tests, Android JVM/SAF source compilation, and ARMv7/x86_64 native checks. No APK packaging is requested or started.


- Second CI cycle: workspace formatting passed; workspace check then found a test fixture declaring `source_registry` immutable before calling its mutating `register_mod_block` API. Changed that fixture binding to mutable in commit `d1040a1`. Clippy and Rust tests remain blocked behind successful workspace compilation.


### Mod lifecycle, package validation, and crafting input hardening — 2026-12-07

Source work added on `fix/saf-instrumentation-format-bounds`:
- Mod runtime instance validation now requires an exact one-to-one match with registered manifests. Unknown, duplicate, and missing runtime instances are rejected before lifecycle callbacks begin.
- Added registry-owned lifecycle dispatch that follows deterministic dependency-first order rather than caller-provided instance order. Callback failures stop subsequent dispatch and are returned to the caller.
- Manifest validation now bounds version/target fields and dependency count, rejects direct self-dependencies, and validates each relative WASM path segment. Absolute paths, Windows separators/drive syntax, empty segments, dot segments, hidden path components, and non-portable path characters are rejected.
- Shapeless recipe matching now rejects crafting-grid stacks that exceed the registered item's maximum stack size.

Source commits:
- `5f5893b` — dependency-ordered lifecycle dispatch and exact instance-set validation.
- `714f949` — manifest path, field-size, and dependency validation hardening.
- `7866c3b` — reject oversized crafting input stacks.

These changes are source work only. Per the project execution rule, no formatting, compilation, Clippy, Rust tests, Android checks, emulator runs, device runs, or APK packaging were started during this work batch. The new source must be reviewed and integrated with the later full validation phase; WASM execution and Android sandboxing remain unimplemented.


### Base block catalog and deterministic tree features — 2026-12-07

- Added built-in block IDs and stable registry definitions for bedrock, sand, logs, and leaves. The material registry already contains corresponding original Rustoria texture keys; the renderer now assigns distinct base colors to these blocks.
- Terrain generation now places a bedrock foundation at Y=0.
- Added seed- and absolute-coordinate-based tree placement. Candidate regions are scanned beyond chunk borders, so trunk/canopy placement is independent of generation order and supports trees crossing chunk seams.
- Added source coverage for deterministic tree output and bedrock foundations. This remains authored source coverage only; no tests or builds have been run.

Commits: `aefd67b`, `0dbcf66`, `29fc226`, `714c2b8`, `07920e6`.


### Stable-key world chunk persistence and explicit legacy migration — 2026-12-07

- Added a stable chunk codec (`RSCK`) using a sorted namespaced content-key dictionary and compact per-block dictionary indices. The encoded bytes are independent of mod registration order; unknown IDs/keys, malformed dictionaries, invalid indices, and checksum failures are rejected.
- Added stable world snapshot construction and a raw committed-snapshot loader. The transaction layer validates chunk framing, coordinate headers, dictionary ordering/keys, index bounds, checksums, manifest digests, and read-back bytes before publishing a generation. Gameplay resolves stable content keys against the active registry before inserting chunks into a live world.
- New gameplay saves now write stable-key chunk payloads and stable-key player inventory payloads together in one generation transaction.
- Legacy numeric chunk and v2 player migration now uses built-in stable registry mappings for built-in IDs and requires explicit caller-provided `(old Block ID, ContentKey)` mappings for legacy external-content IDs. No mod meaning is inferred from registration order; missing, duplicate, or unknown mappings fail closed.
- Android SAF chunk storage bounds now allow stable chunk payloads up to 2 MiB while retaining the legacy minimum size; source instrumentation coverage was added for accepted and rejected size boundaries.
- Added source tests for registration-order-independent chunk bytes, stable world snapshot creation, world/player restore under a different built-in registration order, and explicit legacy world/player migration.

Source commits include `613d54b`, `1896e38`, `2b804f0`, `4c2ab63`, `82f472e`, `161fa27`, `5f27a24`, `1a269f7`, `c26c532`, `f2a4439`, `1cd9c69`, `fe366dc`, `8a8bb5c`, `df50259`, `43c3962`, `6464b73`, `c28a363`, and `5cdc6c5`.

No formatter, compiler, Clippy, Rust tests, Android tests, emulator, device, or APK build was run in this batch. The stable format is now wired through the generation snapshot and gameplay restore path at source level; validation remains deliberately deferred until the project source tasks are complete.


### Native runtime committed-world reopen path — 2026-12-07

- Added a bounded restore path to the streaming manager so chunks loaded from persistence enter the normal resident lifecycle without being scheduled for terrain regeneration.
- Added `TerrainRuntime::restore_world`: it enforces the configured resident-chunk cap, attaches the decoded world before the first tick, and queues initial meshes for restored chunks and loaded neighbors.
- Added runtime construction from the saved terrain configuration, rather than silently reverting custom worlds to default terrain generation settings.
- Added `NativeTerrainSession::load_committed_stable` and an explicit legacy-mapping variant. The load path restores player/inventory state, transfers world ownership out of the compatibility session, and installs that world into the authoritative engine runtime.
- Updated the native generation-save source coverage to reopen the committed stable-key generation through the actual native runtime path. Added source tests for restored resident state and over-capacity rejection.

Source commits: `653c939`, `fe612a3`, `e91051f`, `6d18ada`, `dcea169`, `a8de432`, `e595e38`, `019d41a`, `cb12cfd`, and `d7e1bc1`.

This is source implementation and authored test coverage only. No test/build/check commands have been run, in accordance with the current work order.


### Binary mod manifest ingestion — 2026-12-07

- Implemented the bounded deterministic `RSMF` binary manifest format with fixed versioning, bounded field lengths, bounded dependency count, UTF-8 validation, checksum verification, and strict trailing-byte rejection.
- Added `ModManifest::to_bytes` / `from_bytes` and `ModRegistry::register_manifest_bytes`. Binary metadata is validated before registry admission; no library file is opened by the parser.
- Signature verification, archive extraction/path confinement, actual WASM execution, host-call permissions, and Android runtime compatibility remain open work and are not claimed as implemented.

Commits: `0bece97`, `38313e7`, `4ade0b5`, `9f7ee9c`, `741d02b`.

No tests or build checks were run.


### Underground terrain and resource deposits — 2026-12-07

- Added stable built-in block IDs and registry entries for coal ore and iron ore, with original Rustoria material identifiers and renderer palette entries.
- Terrain generation now carves deterministic underground chambers using sparse integer-only 3D cellular noise while protecting the bedrock floor and surface/dirt layers.
- Added deterministic sparse coal and iron deposits based on absolute world coordinates and seed, so generation order and chunk boundaries do not affect placement.
- Added source coverage for cave/ore presence and repeatable output across generated chunks. No test execution or build was performed.

Commits: `cf2a19c`, `19b394a`, `342ddb7`, `243c8e8`, `dce3fb8`, and `edcaab1`.


### Deterministic biome layers — 2026-12-07

- Added seed- and coordinate-derived Plains, Forest, and Desert biome regions with a fixed 96-block biome cell size.
- Desert surfaces and their shallow subsurface use sand; Plains and Forest use grass/dirt. Tree placement is biome-aware: deserts suppress trees, forests use denser placement, and plains use sparse placement.
- Exported the biome classification API and adjusted terrain source coverage for biome-specific surfaces and canopy/ore variation.
- Biome classification and placement remain deterministic across chunk generation order; this is source-authored coverage only, not a test result.

Commits: `822f1fe`, `fc4329d`, `ffd5b98`, and `93b06fa`.


### WASM module policy gate — 2026-12-07

- Added a dependency-free WASM binary policy validator for registered mod modules. It enforces the WASM v1 header, bounded module/section sizes, section ordering, duplicate-section rejection, and bounded import counts.
- Denies WASI and all non-`rustoria` imports; only the initial explicit host-function allowlist is accepted. Imported memories/tables/globals/tags are rejected.
- Requires explicitly bounded linear memory (maximum 64 pages / 4 MiB), allows at most one bounded `funcref` table (maximum 1,024 elements), and rejects start functions.
- Connected the validator to `ModRegistry::validate_module_binary`, which requires a registered manifest identity before checking a module.
- This is a policy gate only. It does not execute WASM, validate function bodies with a full engine, meter instructions, or implement host-call capability grants. Runtime selection and integration remain open.

Commits: `5f0dd37`, `58762dd`, `27160ad`, and `7f59b59`.

No tests or builds were run.


- Added `ModRegistry::register_package`: the bounded manifest is decoded and the supplied WASM library passes the policy gate before the manifest enters the registry. This is still not archive extraction, signature verification, or code execution.
- Added source coverage asserting that a rejected library leaves the registry unchanged.

Commits: `7ecd167` and `2fc4d59`.


### Aggregate world snapshot memory bound — 2026-12-07

- Added a 32 MiB aggregate encoded-chunk budget in addition to the per-chunk 2 MiB ceiling and 512-chunk count limit.
- The cap is enforced during legacy/stable snapshot construction, commit preflight before storage writes, and both raw stable and legacy snapshot loading paths. Overflow is handled with checked arithmetic.
- Added source coverage for aggregate-bound arithmetic without allocating a large test payload.

Commits: `c51620f`, `78678bb`, `f40b85f`, and `83c6e6b`.

No tests or builds were run.


### Android native world open/save bridge — 2026-12-07

- The native session now retains the world's metadata and exposes a current-world commit path. Save generation numbers are allocated transactionally from the committed manifest, so Java callers cannot accidentally reuse or skip a generation.
- Added JNI-backed SAF helpers to open the last committed stable world (or create a new session only when no manifest exists) and save the current authoritative Rust world/player state.
- Added Java `NativeTerrainBridge(seed, storage)` and `save(storage)` entry points. The save method returns the committed generation number, or zero on failure.
- Invalid/corrupt committed data does not silently fall back to a new world. A present but unreadable manifest causes open to fail, preserving user data.
- The bridge currently loads the built-in content registry. Modded saves with legacy numeric IDs still require explicit migration mappings; dynamic mod package loading and UI/game-screen wiring remain open.

Commits: `9277e4b`, `d2711ab`, `239dc2f`, `e23cef8`, `b2a8bf2`, `b607824`, `546d39e`, `555609f`, `59810b2`, `6c3c4a7`, `4caab60`, and `72e75a8`.

No build, test, or device validation was run.


- Wired the GLES2 gameplay preview to the user's persisted SAF tree URI. When a valid shared folder is selected, the preview opens the committed world through `NativeTerrainBridge(seed, storage)` and saves a new generation on pause before releasing the native session. If storage was selected but cannot be opened, it refuses to silently create an unsaved replacement world; without a selected folder it clearly reports that the session is temporary.

Commit: `4a33f54`.


### Terrain algorithm version pinning and legacy world continuity — 2026-12-07

- Bumped the current terrain algorithm version to 2 for biome, cave, and ore generation while retaining algorithm version 1 as a supported legacy generator.
- `WorldMetadata` now preserves the terrain algorithm version already stored in its fixed-size record. Version-1 metadata continues to decode and recreates the original grass/dirt/stone plus original tree-placement rules; it does not silently mix in new biome/cave/ore rules.
- Native runtime restore now constructs the generator using the saved algorithm version, and subsequent saves preserve that version. New worlds use version 2.
- Added source coverage for legacy metadata round-trip and legacy terrain behavior. No tests/builds were run.

Commits: `1212ce3`, `2ad5110`, `bfbaa72`, `2da9e24`, `b81501b`, `b33efe8`, and `24e5284`.

## Performance implementation log — 2026-12-07

- The mobile terrain baseline now uses one terrain-generation worker alongside two bounded mesh workers. This intentionally reserves more CPU headroom for the render and gameplay threads; it is a stability-first scheduling choice, not a measured FPS claim.
- Frame-budget smoothing now resets its baseline after a display target interval changes by more than 20%, avoiding decisions based on a stale 60/90/120 Hz cadence.
- Rolling frame telemetry now includes nearest-rank p99 in addition to average, p50, p95, worst interval, and estimated FPS. The GLES overlay exposes p99 so rare long frames are visible instead of being hidden by average FPS.
- These are source changes only. No build, test, benchmark, CI run, or device measurement was started for this batch. The next performance gates remain CPU/GPU frame-time separation, thermal sustained-load profiling, and controlled comparison of worker counts and upload budgets on target hardware.


## Mod permission contract implementation — 2026-12-07

The mod API now defines a stable nine-bit capability set with unknown-bit rejection and deny-by-default semantics. Manifest format v2 serializes requested capabilities while the reader remains compatible with v1 manifests (v1 maps to no requested capabilities). The loader exposes requested capabilities and accepts only explicit grants that are a subset of the package request. This does not yet enforce permissions at runtime because no WASM engine or host-call bridge has been selected. Treat this as an implemented source contract pending the next batch validation, not as a completed sandbox.


The WASM static policy gate now maps imported host functions to manifest-requested capabilities and rejects imports without the corresponding declaration. The capability set includes a dedicated game-state-read bit. This is not runtime authorization: the future WASM host must still enforce the user's granted subset on every host call and apply execution metering.


## Mainline source audit refresh — 2026-12-08

This section supersedes the 2026-12-06 baseline statements above where they conflict with the current `main` source.

- [x] Generation-based atomic world/player persistence is implemented: v2 manifests pin metadata, stable-key chunk payloads, and a content-aware player snapshot; Android SAF writes staged generation files and publishes the manifest last.
- [x] The active Android gameplay prototype uses a Rust-owned native session and background save worker; touch movement/look, mining/placement, hotbar, HUD/inventory/crafting and pause state are wired through the Rust gameplay frame path.
- [x] Rust owns world ID validation and generation; Android catalogue code calls the JNI bridge.
- [x] Fixed the Android SAF generation-player size ceiling, save-race follow-up for paused inventory/crafting mutations, and stable chunk/aggregate payload-limit mismatches.
- [ ] Add safe generation garbage collection; old generation files currently accumulate intentionally.
- [ ] Move Java atomic replacement policy and storage filename/size validation into Rust.
- [ ] Continue moving HUD/view construction and GLES render policy from `GlesPreviewActivity.java` into Rust-owned systems.
- [ ] Finish direct resume/first-run/recovery product flow, texture/material rendering, broad content systems, and full device acceptance.
- [ ] Add and commit `Cargo.lock` for reproducible native builds.

The regular push CI covers Rust checks/tests, Android JVM tests, instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks. APK packaging and connected emulator instrumentation remain opt-in; no physical ARMv7 acceptance result is claimed.
