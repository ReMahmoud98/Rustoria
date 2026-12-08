# Rustoria master roadmap

This is the canonical task board for the project. Work proceeds in dependency order; a task is not complete merely because code compiles. Each milestone needs automated checks and, where relevant, a real-device acceptance test. Keep this file updated in every meaningful implementation batch.

## Product rules and non-negotiable constraints

- [ ] Keep Rustoria an independent clean-room Minecraft-like voxel game. Do not bundle Minecraft/Forge code, proprietary assets, branding, Java Edition, or external modloaders.
- [ ] Product identity: Rustoria is a standalone game app, never a Minecraft launcher. Tapping its app icon must enter the game flow directly; do not show version pickers, account managers, install/download dashboards, or launcher-style controls.
- [ ] Once a valid world exists, app launch resumes the last-played world directly. On first launch, perform only the minimum one-time setup/world creation needed, then enter gameplay; do not require a launcher-style home screen.
- [ ] Keep developer diagnostics and storage test tools out of the player-facing game flow; expose them only through a deliberate developer-only path or instrumentation.
- [ ] Keep all user worlds and managed game files under shared internal storage: `Internal storage/Rustoria/` via SAF. Never silently use app-private storage or `Android/data`.
- [ ] Preserve existing worlds through app upgrades, failed saves, permission loss, and interrupted writes.
- [ ] ARMv7 / `armeabi-v7a` remains a first-class target; test on the Samsung Galaxy M13 4G / Android 14 when device access is available.
- [ ] Do not expose settings until each option changes a real runtime behavior and survives restart.
- [ ] Do not advertise performance gains without repeatable measurements on the target phone.
- [ ] Do not ship a release APK until core acceptance gates pass. CI debug/smoke APKs are permitted for validation.
- [ ] Keep gameplay work off the UI/render thread where possible; all queues and memory use must be bounded.
- [ ] Every user-visible failure must be actionable and must not imply that data was saved when it was not.

## Milestone 0 — Repository health and delivery discipline

- [x] Rust workspace formatting, check, Clippy, and unit-test workflow.
- [x] Android ARMv7 native build and debug smoke-APK packaging in CI.
- [x] Verify ELF32 ARM ABI, JNI exports, packaged native library, and APK debug signature.
- [ ] Add CI artifact metadata (commit SHA, build variant, ABI) and document artifact retrieval.
- [ ] Add Android instrumentation/smoke coverage for app launch, JNI load, and storage picker.
- [ ] Add a repeatable emulator/device test checklist and attach test evidence per milestone.
- [ ] Add dependency/license inventory and third-party notices before distributing builds.
- [ ] Add crash-safe diagnostics export with user consent and without private world contents.

**Acceptance gate:** `cargo fmt --all -- --check`, workspace check, Clippy with warnings denied, all workspace tests, ARMv7 shared-library verification, APK assembly/signature verification. Current baseline passed in CI run [47104316487](https://github.com/ReMahmoud98/Rustoria/actions/runs/47104316487).

## Milestone 1 — Shared storage and durable world persistence

### SAF adapter hardening
- [x] Folder picker and persistable read/write URI permission.
- [x] Prepare/reuse `Rustoria/Worlds` and `Backups` under the selected shared internal-storage tree.
- [x] Per-world Java SAF adapter for metadata/chunk read, write, and chunk listing.
- [x] Temporary-document write, sync, backup/rename replacement, rollback, and backup recovery path.
- [x] JNI-backed Rust `WorldStorage` adapter and isolated diagnostic round-trip.
- [x] Confirm isolated Rust↔SAF diagnostic on the target ARMv7 phone (previously reported by user).
- [ ] Test supported Android DocumentsProviders for create, query, rename, delete, open, sync, and persisted grants. (Still requires device/provider matrix testing.)
- [ ] Complete the documented emulator/physical-device SAF matrix in `docs/SAF_TEST_MATRIX.md`; distinguish injected provider denial from actual persisted-grant revocation.
- [ ] Fault-inject every write stage: temp creation, partial stream write, fsync, old-file rename, new-file rename, rollback, and backup restore.
- [ ] Define cleanup policy for stale `.tmp` files; never delete the only recoverable `.bak` copy.
- [x] Reject duplicate same-name documents and wrong-type name collisions during SAF lookup/bootstrap; provider document-ID changes after rename still require matrix testing.
- [ ] Test permission revocation, re-selection, app restart, reboot, low storage, and provider unavailable.
- [ ] Review 16 MiB per-file ceiling and replace with bounded streaming/chunked IO if format growth requires it.
- [x] Reject chunk coordinate overflow and duplicate coordinates; bound SAF chunk listings to 65,536 entries.
- [ ] Add provider-backed Android tests for malformed names, coordinate overflow, duplicate chunk coordinates, duplicate document names, and oversized files.

### World format and recovery
- [x] Versioned world metadata and chunk codecs.
- [x] Revision-aware chunk snapshot saving and dirty acknowledgement.
- [x] Generic load-world validation and deterministic chunk enumeration.
- [x] Add a versioned deterministic world-manifest codec with bounded inventory, sorted coordinates, metadata/chunk digests, and corruption checks. (Codec only; not wired into persistence.)
- [x] Add generation-scoped snapshot commit/load API with staged-byte readback verification and manifest-last commit semantics; preserve previous generations on failure (used by Rust `WorldSession`; production Android gameplay lifecycle is still pending).
- [x] Add Android SAF generation-named file operations and JNI adapter, plus internal diagnostic and instrumentation cases for generation files and manifest rollback (implemented, not yet built or executed).
- [ ] Integrate generation-scoped chunk storage, manifest commit point, crash recovery, and legacy-world migration policy.
- [ ] Add a journal or generation-manifest protocol so a multi-chunk save can recover after process death.
- [ ] Define backup rotation and restore UI/API; verify backup before replacing current data.
- [ ] Persist world display name, seed, terrain settings, creation time, last-played time, and format version.
- [ ] Persist player position, orientation, selected slot, health/state if those systems are implemented, and last safe spawn.
- [ ] Persist gameplay settings per world where appropriate.
- [x] Bound the current eager snapshot/session loader to 512 resident chunks while retaining the larger on-disk manifest ceiling for future streaming; reject oversized manifests before allocating chunk payloads.
- [ ] Add broader streaming load limits and validation for corrupt metadata, provider listings, and windowed chunk requests.
- [ ] Add corruption reporting with safe recovery choices; never silently overwrite damaged worlds.

### Engine/runtime integration
- [x] Guard block edits through `TerrainRuntime::set_block`; dirty chunks are protected from eviction.
- [x] Save dirty chunks through generic `WorldStorage` and reconcile successful save lifecycle states.
- [x] Introduce an owned synchronous world-session core with create, load, edit, insert/remove chunk, save, close, and reopen lifecycle; failed saves remain retryable and do not acknowledge dirty chunks. (Tick/dispose scheduling and gameplay integration remain.)
- [ ] Load persisted chunks into the session and register their streaming lifecycle as resident.
- [ ] Connect the JNI SAF adapter to the owned session; use safe handle ownership and reject stale/double-disposed handles.
- [ ] Keep JNI calls synchronous only within a valid Java call context; if storage runs on a worker, invoke JNI from that Java worker thread or attach it correctly.
- [ ] Add a bounded single-writer save queue with coalescing by chunk coordinate and revision.
- [ ] Snapshot immutable chunk revisions before queueing; acknowledge only the exact revision successfully committed.
- [ ] Ensure failed/partial saves leave affected chunks dirty and non-evictable.
- [ ] Save metadata and player state as part of explicit save/close; report partial failure honestly.
- [ ] Add autosave interval, save-on-background, save-on-close, and manual save behavior.
- [ ] Add shutdown timeout policy that never reports success if pending writes were dropped.
- [ ] Add create → edit → save → close → process restart → reopen → verify block data acceptance test on device.
- [ ] Verify the visible files exist under `Internal storage/Rustoria/Worlds/<world-id>/`.

**Acceptance gate:** a real world survives app force-stop/restart and device reboot; metadata, chunk edits, and player state are restored; injected failures preserve the last valid save; no world data appears under `Android/data` or app-private directories.

## Milestone 2 — World catalogue and playable world lifecycle

- [ ] Replace the current "coming next" placeholder with a real world catalogue backed by SAF metadata.
- [ ] Create-world flow: name validation, seed entry/random seed, world options, progress, cancel.
- [ ] Prevent duplicate/unsafe world IDs; separate display name from storage ID.
- [ ] Show existing worlds, last-played timestamp, seed, and recoverable backup/corruption state.
- [ ] Add direct resume-last-world behavior from the Rustoria app icon; do not insert a launcher/home dashboard between app launch and gameplay.
- [ ] First launch or no saved world: guide user to storage setup, then create a world.
- [ ] Add loading screen with cancellable stages and clear error reporting.
- [ ] Add world close/dispose path that stops workers, flushes saves, releases renderer resources, and returns to menu.
- [ ] Add world deletion only behind explicit confirmation and a recoverable backup/trash policy.
- [ ] Add rename/export/import only after the storage transaction model is reliable.
- [ ] Add tests for empty catalogue, invalid metadata, missing chunks, duplicate names, and interrupted creation.

**Acceptance gate:** create two worlds, switch between them, close/reopen each, and verify they remain isolated and intact.

## Milestone 3 — Runtime scheduling and streaming
- [x] Use 16×256×16 world chunks for the initial Minecraft 1.10.2-era vertical range.
- [x] Migrate legacy 16×64×16 chunk records without data loss and represent Y=256 mesh vertices with 16-bit coordinates.

- [x] Deterministic terrain generation foundation.
- [x] Bounded chunk request queue and request deduplication.
- [x] Player-center refresh reprioritizes queued generation.
- [x] Cooperative cancellation tokens and cancelled-job slot release.
- [x] Bounded generation/mesh budgets per runtime tick.
- [x] Neighbor-aware greedy meshing and shared-boundary face suppression.
- [x] Mesh invalidation after block edits/topology changes.
- [x] Payload memory accounting and dirty-chunk eviction protection prototype.
- [x] Evict clean resident chunks outside the view + preload window even when memory is below budget; retain dirty chunks until a successful save acknowledgement.
- [x] Validate asynchronous generation completions against the exact cancellation token; discard late results and release cancelled worker slots safely, including cancellation/error races.
- [ ] Move chunk generation to a bounded worker pool; never generate full chunks synchronously on render thread.
- [ ] Move meshing to bounded workers with immutable snapshots and generation/revision checks.
- [ ] Add a main-thread completion queue for world insertion and GPU upload.
- [ ] Prevent stale worker results from replacing newer chunk revisions.
- [ ] Add cancellation checks within terrain generation and meshing loops, not only before/after jobs.
- [ ] Separate urgent visible chunks from preload/background work.
- [ ] Prioritize chunks by distance and view direction; avoid queue starvation.
- [ ] Add load/unload hysteresis to prevent thrashing near view-distance boundaries.
- [ ] Bound worker count by device CPU cores and a conservative memory estimate.
- [ ] Implement memory-pressure callbacks and graceful quality reduction.
- [ ] Protect dirty, saving, and in-flight chunks from eviction.
- [ ] Add telemetry for queue depth, generation duration, mesh duration, cancellations, and evictions.

**Acceptance gate:** moving rapidly across terrain does not grow queues without bound, stale jobs do not corrupt current state, and frame-thread work remains within a measured budget.

## Milestone 5 — Complete gameplay content systems

- [x] Add stable item identifiers, an initial item-definition registry, block-item mappings, and validated stack limits for the existing starter blocks.
- [x] Define stable Survival, Creative, Adventure, and Spectator identifiers with baseline engine capability rules; session damage/edit policies and non-Hardcore respawn are implemented, while Android input wiring remains pending.
- [x] Add Peaceful, Easy, Normal, and Hard difficulty identifiers with baseline gameplay capability values (Peaceful suppresses hostile damage/spawning and hunger; environmental damage remains separate; Easy/Normal/Hard hostile damage scales 0.75x/1.0x/1.5x).
- [x] Add versioned per-world Hardcore rules: Survival + Hard only, death-lock state, spectator viewing after death, and no world deletion; death locking and save/reopen behavior are implemented, while Android UI integration remains pending.
- [x] Embed world rules, player state, and the fixed inventory in committed generation snapshots with backward-compatible world/player metadata migrations.
- [ ] Connect the committed snapshot adapter to Android SAF lifecycle and autosave scheduling.
- [x] Connect difficulty capabilities to movement hunger exhaustion and hostile-damage scaling; Peaceful disables movement hunger costs.
- [ ] Connect difficulty capabilities to hostile spawning and timed health regeneration/starvation when entity/tick systems exist.
- [x] Connect Hardcore death-lock to authoritative player damage/death state, block progression and respawn, and verify persistence across world save/reopen.
- [x] Add starter wood materials, oak block items, apple, bread, and food values alongside the initial terrain items.
- [ ] Expand the registry with tools, equipment, crops, utility items, and the full original content catalog.
- [x] Add stable item IDs and versioned inventory/player/world metadata records with v1/v2 migration paths.
- [x] Implement a fixed 36-slot inventory, nine-slot hotbar, stack insertion/remainder, take, swap, selected-slot persistence, and selected-slot block placement/food use.
- [ ] Add world pickup/drop entities and container slots; cursor stack splitting remains pending.
- [x] Implement a fixed data-driven starter shapeless recipe registry with ingredient/output counts and atomic inventory crafting.
- [ ] Add shaped recipes, crafting grids/stations, recipe discovery, and the complete recipe catalog.
- [ ] Implement crafting UI that calls the same recipe matcher used by gameplay; no UI-only recipe results.
- [x] Persist all four game-mode identifiers and enforce initial Creative/Adventure/Spectator damage and block-edit capabilities in the session API.
- [ ] Complete runtime mode behavior across movement, inventory UI, entity AI, and the Android gameplay loop.
- [x] Add a Creative catalogue grant API that uses the fixed inventory and returns remainders when full.\n- [ ] Build the player-facing Creative catalogue UI and category/search navigation.
- [ ] Add original, licensed UI icons and textures with an asset attribution/license inventory; do not copy Minecraft artwork or interface assets.
- [x] Test duplicate item/recipe IDs, item references, stack bounds, recipe rollback, food behavior, and metadata migration.
- [ ] Add full-catalog dependency/cycle validation when multi-step recipe graphs are introduced.

**Acceptance gate:** items can be acquired, stored, moved, crafted, consumed or placed through the real gameplay runtime; mode rules are enforced by the engine and persist across save/reopen. A visual inventory alone does not pass this gate.

## Milestone 4 — Real renderer and Android gameplay loop

- [x] GLES2 context/device preview and touch-rotatable cube probe.
- [x] CPU-side packed mesh and greedy meshing foundations.
- [x] JNI terrain preview mesh transfer for a fixed 3×3 window.
- [ ] Replace fixed preview activity with a gameplay surface owned by a world session.
- [ ] Add renderer backend interface with explicit device capability detection.
- [ ] Upload chunk meshes to GPU buffers incrementally; never upload an unbounded batch in one frame.
- [ ] Add GPU mesh cache keyed by chunk coordinate and mesh revision.
- [ ] Reuse VBO/IBO allocations and avoid per-frame large Java/Rust copies.
- [ ] Add frustum/view-distance culling and distance-based chunk visibility.
- [ ] Add depth testing, face winding/culling, camera matrices, and robust resize/surface recreation.
- [ ] Add basic directional/ambient lighting with low-cost shader path for GLES2.
- [ ] Add texture atlas/material lookup using original or properly licensed textures.
- [ ] Add opaque and transparent render queues with correct sorting policy.
- [ ] Add sky/fog/underwater or other effects only after base rendering is stable.
- [ ] Add device loss/context recreation handling and resource cleanup.
- [ ] Add render-thread ownership rules and prevent GL calls from worker threads.
- [ ] Add on-device screenshots/video evidence for terrain, movement, edits, and reload.

**Acceptance gate:** a real generated world is rendered from the session, the player can move, chunks stream around the camera, and surface recreation does not crash or lose world state.

## Milestone 5 — Player, input, collision, and interaction

- [x] Define bounded persistent player state and world-space position/velocity conventions.
- [ ] Implement camera yaw/pitch and touch-look with configurable sensitivity.
- [ ] Add virtual joystick or touch movement controls with adjustable layout.
- [x] Add bounded jump, gravity, grounded detection, configurable movement speed, sub-stepped block collision, and player-safe block placement.
- [x] Implement sub-stepped player AABB collision against loaded solid blocks; unloaded chunks are temporary solid boundaries.
- [x] Bound movement substeps to reduce tunneling through blocks at low frame rates.
- [x] Add bounded 3D DDA raycast targeting with a five-block reach; camera yaw/pitch and touch-look integration remain pending.
- [x] Add session-owned inventory-backed block placement/removal and registered drops.
- [x] Stop ray traversal at unloaded chunks and place only into the hit-adjacent air cell.
- [ ] Connect camera yaw/pitch and Android touch-look direction to the raycast API, with interaction feedback.
- [x] Ensure session block edits mark world/chunk state dirty for the generation snapshot.
- [ ] Connect player edits to Android autosave scheduling and renderer neighbor-remesh queue.
- [ ] Add pause/resume lifecycle and input focus handling.
- [ ] Add keyboard/controller support only where reliable and testable.
- [ ] Add control layout editor with reset-to-default.
- [ ] Add accessibility options for button size, opacity, and sensitivity.

**Acceptance gate:** player can spawn, walk, look, jump, collide, select and edit blocks; edits survive close/reopen.

## Milestone 6 — Settings and user experience

- [ ] Build a complete but staged settings system; expose only settings already wired to real behavior.
- [ ] Persist global settings safely and migrate setting versions.
- [ ] Graphics: view distance, render scale, frame cap, VSync policy, fog, lighting, particles, transparency.
- [ ] Performance: worker budgets, generation budget, mesh budget, memory target, background throttling.
- [ ] Particles: enable/disable, max count, spawn budget, gravity, lifetime/size presets, quality.
- [ ] Controls: sensitivity, joystick size/opacity/position, button positions, invert axes.
- [ ] HUD: show/hide elements, scale, opacity, safe-area positioning.
- [ ] Audio: master/music/effects volumes and mute; only expose after audio mixer exists.
- [ ] Add per-world overrides with clear global/default precedence.
- [ ] Add settings validation and safe defaults for low-memory ARMv7 devices.
- [ ] Add "reset settings" with confirmation.
- [ ] Add live preview where rollback is possible.
- [ ] Add localization infrastructure and Arabic/English UI pass.
- [ ] Ensure no overlapping text/buttons on small screens and system insets are respected.

**Acceptance gate:** every visible setting has a test proving it changes runtime behavior and persists after process restart.

## Milestone 7 — Audio and game feedback

- [ ] Choose a small, Android-compatible audio backend after ABI and licensing review.
- [ ] Add bounded audio command queue and resource limits.
- [ ] Add original or properly licensed sound assets.
- [ ] Implement block interaction, footsteps, ambience, and UI feedback.
- [ ] Add audio focus, interruption, mute, and lifecycle handling.
- [ ] Add particle rendering only after CPU particle system is connected to the gameplay renderer.
- [ ] Add quality scaling and hard caps for particles and audio voices.

**Acceptance gate:** audio/particles remain optional, bounded, and do not cause frame spikes on ARMv7.

## Milestone 8 — Built-in gameplay content and feature parity

- [ ] Expand Rust-owned block/item registries with stable save-safe IDs, block properties, tools, drops, durability, and equipment.
- [ ] Implement complete crafting progression, shaped recipes, crafting stations, furnaces, fuel, smelting, and persistent containers.
- [ ] Implement farming, crops, growth, food acquisition, and survival progression.
- [ ] Implement built-in mechanisms, signals, automation, and interactive blocks as native simulation features.
- [ ] Expand biomes, caves, ores, structures, vegetation, and deterministic world-generation passes.
- [ ] Expand built-in passive/hostile entities, AI, combat, drops, day/night, and world events.
- [ ] Integrate every included feature with the Rust simulation, renderer, UI, and versioned world persistence.
- [ ] Keep all content in the shipped game; do not introduce external mod installation, a modloader, plugin runtime, or per-world mod profiles.

**Acceptance gate:** included built-in content is playable, saved/reloaded, bounded for ARMv7, and covered by registry and gameplay tests.

## Milestone 9 — Performance, reliability, and target-device validation

- [x] Rolling CPU-observed frame interval metrics foundation.
- [x] Chunk/mesh/particle payload memory accounting foundation.
- [ ] Add frame-time percentiles (P50/P90/P95/P99), dropped-frame counts, and hitch markers.
- [ ] Measure CPU generation, meshing, JNI transfer, GPU upload, and render timings separately.
- [ ] Add device profile for ARMv7 low-memory phones without hard-coding a single model.
- [ ] Create reproducible benchmark worlds/seeds and scripted camera paths.
- [ ] Benchmark cold start, warm start, world create, world load, chunk generation, movement, save, and reopen.
- [ ] Compare settings configurations using identical seeds and camera paths.
- [ ] Record temperature/throttling and test sustained sessions, not only short bursts.
- [ ] Add low-memory and storage-full fault tests.
- [ ] Add stress tests for rapid movement, repeated edits, save contention, app background/foreground, and process death.
- [ ] Fix all crashes, data loss, unbounded allocations, and queue starvation before tuning visuals.
- [ ] Set evidence-based default view distance and worker budgets for ARMv7.
- [ ] Do not claim a target FPS until multiple repeat runs support it.

**Acceptance gate:** stable multi-minute gameplay on the target phone with no data loss, bounded memory/queues, and published measured frame-time results.

## Milestone 10 — Release readiness

- [ ] Complete all critical acceptance gates above.
- [ ] Add app version/build metadata and migration tests.
- [ ] Add signed release build and verify ARMv7 package contents.
- [ ] Add privacy policy and data-handling disclosure if any network/analytics features are introduced.
- [ ] Add attribution and third-party notices for every dependency/asset.
- [ ] Add backup/restore instructions and storage permission troubleshooting.
- [ ] Test upgrade from previous debug/release build without losing worlds.
- [ ] Test fresh install, update, uninstall/reinstall policy, permission revocation, and backup restore.
- [ ] Create release notes with known limitations and tested devices.
- [ ] Keep release blocked if world recovery or save integrity tests fail.

**Acceptance gate:** install, create, play, save, update, reopen, restore backup, and uninstall/reinstall behavior are documented and verified.

## Bounded world-save scheduling foundation

- [x] Add a bounded FIFO save scheduler with one active writer globally.
- [x] Pin session loading to the single manifest snapshot selected at open, avoiding a second manifest read that could redirect generation selection.
- [x] Coalesce duplicate pending requests per world and upgrade urgency (autosave < pause < close).
- [x] Coalesce requests arriving during an active save into one follow-up for that world.
- [x] Reject new world requests when capacity is exhausted; callers must keep dirty state and retry.
- [x] Report failed saves without tight-loop retries; stale completion tickets cannot release another job.
- [ ] Connect the scheduler to an owned worker that exclusively owns each session/storage handle.
- [ ] Add lifecycle triggers, retry/backoff policy, and shutdown drain semantics.
- [ ] Add Android SAF integration and instrumentation proving UI/render threads never perform save I/O.

**Boundary:** this commit adds scheduling metadata only. It does not spawn threads, perform I/O, or connect the scheduler to gameplay. No tests or builds have been run.

## Current execution order (do not skip gates)

1. Complete the 256-high world migration and packed-renderer validation batch.
2. Connect manifest-first world create/open/resume to the Android SAF adapter through one authoritative Rust `WorldSession`.
3. Wire the bounded save worker to autosave, pause, close, and process recreation with owner-thread completion.
4. Replace the diagnostic preview camera with Rust-owned player camera state, fixed-step movement, touch-look, collision, and camera-driven streaming.
5. Connect block targeting, breaking, placement, inventory, crafting, and the gameplay HUD to the existing Rust session APIs.
6. Implement manifest-backed chunk paging/carry-forward so clean chunks can leave RAM without disappearing from saved worlds.
7. Expand built-in blocks, items, crafting stations, farming, creatures, biomes, structures, and the agreed additional feature set as native Rust systems.
8. Add original/licensed textures, audio, UI polish, and accessibility.
9. Validate sustained gameplay, memory, persistence, and recovery on the target ARMv7 phone before release.

## Definition of done for every implementation batch

- [ ] Change is scoped and documented; no unrelated feature churn.
- [ ] Rust formatting, check, Clippy, and relevant tests pass.
- [ ] Android ARMv7 build/JNI/APK checks pass when native or Android code changes.
- [ ] Failure paths and resource limits are tested.
- [ ] User-visible claims match implemented behavior.
- [ ] Roadmap and execution plan are updated with completed work and remaining limitations.
- [ ] No final/release APK is declared ready solely because CI packaged a debug smoke APK.


### Revision-safe background mesh jobs
- Added an owned mesh input that snapshots the target chunk and its four horizontal neighbors, so CPU meshing can move to a bounded worker without borrowing the live world.
- Each result carries target/neighbor presence and content revisions; the world-owning thread must reject stale results before installing or uploading the mesh.
- This is an execution seam only: the current terrain tick remains synchronous, and no worker pool or render-thread handoff is wired yet.
- Regression coverage was added for target edits and neighbor appearance/removal. Tests and builds have intentionally not been run.


### Bounded mesh worker pool
- Added a fixed-size CPU mesh worker pool with conservative worker and queue caps, non-blocking submission, and non-blocking completion draining.
- Input and result channels are bounded. Workers receive owned chunk snapshots and never touch the live world or GPU state.
- Shutdown closes the result receiver before joining workers so a worker blocked publishing a result can exit cleanly.
- Historical note: this integration was completed later. `TerrainRuntime` now validates revision stamps before installing results and retains/requeues inputs rejected by a full queue.
- Tests were added but intentionally not run; no APK build or CI was started.


### TerrainRuntime background mesh integration
- Connected the bounded CPU mesh worker pool to `TerrainRuntime::tick` using owned chunk snapshots; the live world and renderer remain on the owning thread.
- Mesh submissions are non-blocking and limited by the configured per-tick mesh budget. Queue saturation re-enqueues the position rather than dropping work.
- Completed results are drained with a per-tick bound and accepted only when target and horizontal-neighbor revisions/presence still match. Stale results are discarded and requeued while the target remains loaded.
- A per-chunk in-flight map prevents duplicate concurrent builds, while invalidation epochs reject late results even if a chunk is unloaded and reinserted with a coincidentally matching revision. The ARMv7-oriented runtime starts with two workers and an eight-job input queue.
- `meshes_built` now counts validated results installed this tick; `mesh_jobs_submitted` reports accepted background jobs.
- Regression tests were updated for asynchronous completion and stale-result validation. They have not been run. No build or CI was started.
- At the time of this entry, generation was still synchronous; the following bounded-generation integration entry records its completion. Remaining: account for worker-snapshot/result memory in the runtime budget and connect validated CPU meshes to incremental GPU upload.


### Bounded terrain generation worker integration
- Added a fixed two-worker terrain generator with a two-job bounded input queue and bounded completion channel.
- The worker receives the streaming manager's `GenerationJob` and cooperative cancellation token, generates an owned chunk, and returns the original job with its result.
- `TerrainRuntime::tick` now drains completion results, validates the exact generation token through the manager, discards late cancelled chunks, and inserts accepted chunks only on the world-owning thread.
- In-flight accounting includes active and queued jobs; the runtime never asks the manager for more jobs than the executor can retain. Submission is non-blocking, unexpected saturation releases the manager slot so a still-desired chunk can be requested again on the next refresh, and `generation_jobs_submitted` exposes accepted work in the tick report.
- Generation and meshing are now both off the tick's CPU path. World mutation, mesh-result validation, and mesh installation remain on the owner thread.
- Tests were added/updated for async completion, cancellation, and lifecycle handling. They have not been run. No build or CI was started.
- Remaining: measure and include worker-owned chunk snapshots/results in memory accounting, harden worker panic reporting, connect mesh output to incremental GPU upload, and validate sustained ARMv7 performance on-device.


### Rust-first rendering and ARMv7 payload reduction
- Replaced the preview's original six-float-per-vertex JNI payload with a compact Rust-generated vertex stream. The original six-byte u8 coordinate format was later superseded by a ten-byte aligned u16 XYZ + RGB + padding format to preserve the 256-block vertical boundary.
- GLES2 now consumes the packed byte layout directly with normalized `GL_UNSIGNED_BYTE` attributes; Java no longer expands each vertex into a direct float buffer.
- The current transfer footprint is ten bytes rather than 24 bytes per vertex (about 58% fewer bytes), before considering allocator overhead.
- Added a strict 1.5 MB preview payload cap and Rust-side checks for packed coordinate ranges and deterministic output.
- Configured the Rust release profile for optimized Android hot paths and lower runtime/debug footprint: opt-level 3, thin LTO, one codegen unit, panic abort, symbol stripping, and no incremental release artifacts.
- This change covers the existing GLES preview path; the production chunk renderer still needs a native session/GPU upload interface before it can use the same zero-expansion path.
- No tests or builds were run as part of this change. Actual frame-time and memory impact still require device measurement.


### Reusable Rust mesh-upload bridge
- Added `TerrainRuntime::mesh_positions_into` to expose a stable, sorted list of ready chunk positions into a caller-owned reusable vector.
- Added `TerrainRuntime::copy_mesh_vertices_packed` to expand a validated indexed CPU mesh into a caller-owned ten-byte aligned per-vertex triangle stream (XYZ + RGB), ready for GLES2 `glDrawArrays` without Java-side float conversion or index expansion.
- The API clears stale output on missing/invalid meshes, checks index access, enforces a 1.5 MB per-chunk output cap, and reuses caller capacity between uploads.
- Historical note: this initial engine-side bridge was later connected to `NativeTerrainSession`, JNI, and the GLES terrain preview. It still does not prove production gameplay integration or frame-time improvements.
- Added regression tests for reusable-buffer clearing and deterministic upload ordering. Tests and builds remain intentionally unrun.


### Rust-owned terrain session and incremental mesh revisions
- Added the `NativeTerrainSession` facade as the owner-thread entry point for a world session. It owns `TerrainRuntime` inside Rust and exposes bounded ticks, block edits, memory stats, and packed mesh extraction without mirroring world state in Java.
- Added monotonically advancing per-chunk mesh content revisions. A GPU-side owner can retain each chunk buffer and replace it only when the corresponding revision changes.
- The session keeps a reusable sorted position buffer and records the last uploaded revision per chunk. `next_mesh_upload` skips unchanged meshes, returns only changed packed XYZ/RGB streams, and clears the caller buffer when no upload is pending.
- The default session uses a conservative 96-chunk tracked limit, view distance 4, one preload ring, two generation jobs per tick, and two mesh jobs per tick. These are initial guardrails, not measured optimal settings.
- Added a regression check for empty upload behavior and retained buffer capacity. Tests and Android builds remain intentionally unrun.
- Remaining: add JNI handle lifecycle and Java bridge, consume changed mesh uploads on the GLES context thread, release GPU buffers on chunk eviction, and validate memory/frame pacing on real ARMv7 hardware.


### GPU upload acknowledgement and eviction cleanup
- Added an explicit `acknowledge_mesh_upload` step. The session records a mesh revision as GPU-resident only after the GLES owner confirms a successful buffer replacement; failed uploads are offered again on a later tick.
- Acknowledgements for missing or superseded revisions are rejected, preventing a stale upload from being treated as current.
- Added `next_gpu_removal` notifications for chunks whose previously uploaded GPU buffers became obsolete after streaming eviction. The Android GLES owner must drain these notifications and delete the corresponding buffers on the GL context thread.
- The JNI/Java bridge and incremental GLES upload/delete calls are connected in the terrain preview; the production gameplay renderer and persisted-world flow are still not connected.


## Native Android terrain bridge

- [x] Add a serialized Java owner for an opaque Rust terrain-session handle.
- [x] Expose bounded tick reports, packed mesh transfer, explicit post-upload acknowledgement, GPU-removal notifications, and CPU payload statistics through JNI.
- [x] Reuse a Rust-owned packed-mesh scratch buffer across JNI upload calls.
- [x] Enforce a single Java engine-owner thread for session operations; GLES upload/deletion remains the caller's responsibility on the GL context thread.
- [ ] Connect the bridge to the actual world renderer and GLES buffer lifecycle.
- [ ] Add explicit native block-edit and world-session lifecycle integration.
- [ ] Validate JNI symbols, ARMv7 build, and real-device GL upload/deletion behavior after implementation is complete.

The bridge API exists but is not yet called by the production renderer. No build or tests were run for this implementation batch.


## Incremental GLES terrain preview integration

- [x] Replace the static one-shot preview mesh with a live NativeTerrainSession.
- [x] Tick bounded Rust terrain streaming on the GL owner thread at a paced preview cadence.
- [x] Upload at most two changed chunk meshes per tick into per-chunk GLES2 VBOs.
- [x] Acknowledge mesh revisions only after GLES reports a successful buffer upload.
- [x] Drain GPU-removal notifications and delete matching VBOs on the GL context thread.
- [x] Reuse a direct Java upload buffer and cap preview frame requests to approximately 30 Hz.
- [ ] Connect this preview renderer to the actual world/player camera and persisted world session.
- [ ] Add camera-driven center chunk updates, block edits, and save acknowledgements.
- [ ] Validate context-loss, lifecycle, memory ceilings, and ARMv7 device behavior after the implementation batch is complete.

This is a streamed renderer preview, not yet the complete playable world renderer. No build, tests, or CI were run.


### GLES renderer memory and eviction safeguards

- The Android preview processes native GPU-removal notifications before uploading new meshes, preventing a stale removal for a recycled chunk coordinate from deleting its newly uploaded VBO.
- GPU mesh payload residency is capped at 24 MiB in the preview renderer. Least-recently-used VBOs are deleted on the GLES context thread; the corresponding Rust residency acknowledgement is released so the CPU mesh can be uploaded again when needed.
- GL error draining is bounded to avoid an unbounded loop on a faulty driver.
- This cap covers tracked mesh payload bytes, not driver-side allocation overhead or total process/GPU memory.
- No build, tests, CI, or device measurements have been run for this change.
- The preview tick JNI call no longer allocates an unused eight-counter array; it now returns only Rust's adaptive mesh-upload allowance.


## Display-paced rendering and adaptive Rust work scheduling

- Replaced the preview's fixed 33 ms frame pump with Android Choreographer callbacks, so render requests follow the device display cadence rather than being capped at approximately 30 FPS.
- Terrain streaming remains independently paced at approximately 30 Hz; drawing continues between terrain updates.
- Added a Rust `FrameBudgetController` that consumes observed GL-thread frame intervals and tracked CPU-payload memory pressure. It applies hysteresis to background generation, CPU meshing, and GPU mesh-upload allowances: after repeated slow-frame intervals or memory pressure it pauses generation and new GPU uploads, limits mesh work, then restores normal throughput only after sustained stability.
- The Java bridge now passes the worst observed elapsed-vsync interval since the previous terrain tick plus the current display refresh interval to Rust, so intermittent missed frames are not lost between 30 Hz terrain updates and refresh-rate changes are not mistaken for missed frames. It uses Rust's returned upload allowance. The scheduler does not claim to measure GPU execution time; GLES2 GPU timer telemetry is not wired.
- CPU memory pressure now includes tracked chunk, mesh, and particle payload capacities plus a conservative estimate for in-flight generation chunks and mesh snapshots (target plus up to four neighbors). Allocator/map overhead, JNI arrays, and GPU driver allocations remain outside that estimate. The preview VBO payload cap remains 24 MiB.
- Added deterministic controller tests for stable ramp-up, slow-frame backoff, memory pressure, and invalid samples. They have not been run.
- No build, CI, device test, GPU timing, or FPS benchmark has been run. This change removes the artificial 30 FPS preview cap but does not establish a measured FPS result.


## Player state, inventory, difficulty, and Hardcore foundations

- [x] Add a bounded player-state model for position, velocity, health, hunger, saturation, and selected hotbar slot.
- [x] Add first-person movement physics with normalized movement input, jump, gravity, terminal velocity, sub-stepped AABB collision, and save-dirty tracking.
- [x] Add fixed-size, versioned player-state encoding with finite-vector and vital-range validation.
- [x] Add difficulty-aware player damage: hostile-creature damage scaling, independent environmental damage, and Creative/Spectator invulnerability.
- [x] Connect lethal Hardcore damage to the authoritative world-rules death lock and effective Spectator mode in the gameplay model.
- [x] Add a fixed 36-slot player inventory with a nine-slot hotbar, deterministic stack insertion, remainder reporting, take, swap, and versioned encoding.
- [x] Expose session-owned inventory insert/take/swap and selected-hotbar APIs with Hardcore mutation locks.
- [x] Add a fixed recipe registry for oak logs → planks and planks → sticks, with atomic ingredient consumption/output insertion and session persistence.
- [x] Connect Survival and Creative block placement/breaking to inventory consumption and drops; reject Adventure/Spectator edits and prevent block loss when inventory is full.
- [x] Own player state, inventory, and world rules inside WorldSession and commit them atomically with world snapshots.
- [x] Upgrade world metadata through version 4 while retaining versions 1–3 decoding; legacy worlds receive safe default player data and migrate on their next successful save.
- [ ] Connect camera look and Android touch/controller input to the player movement model.
- [ ] Connect terrain streaming/prefetch to the session world; currently unloaded chunks are treated as solid collision boundaries.
- [x] Add persisted exhaustion accumulation, saturation-before-hunger drain from player movement, and registered apple/bread consumption.
- [x] Add non-Hardcore respawn with health/vitals reset, position reset, inventory preservation, and Hardcore respawn rejection.
- [ ] Add timed starvation damage, natural health regeneration, and actual hostile-entity attack events.
- [ ] Connect inventory and hotbar intents to Android gameplay UI, item pickup/drop entities, and player camera targeting.
- [ ] Expand the block/item registry beyond the initial stone/dirt/grass set and add block-specific drops.
- [x] Add end-to-end save/reopen tests for player state, inventory, difficulty, and Hardcore death lock.
- [ ] Add Android SAF integration coverage for metadata v1-to-v2 migration and process-death recovery.

WorldSession now owns player state, inventory, and world rules; these values are serialized atomically with the existing generation metadata. Metadata v1 remains readable and upgrades to v2 on the next save. The Rust tests are written but have not been run; Android SAF migration tests, CI, Android build, and device validation remain pending.


## Mainline audit checkpoint — 2026-12-08

- [x] Rust world/player generation persistence is integrated with the Android SAF gameplay path and a bounded background save worker.
- [x] Touch movement/look, block interaction, hotbar, provisional HUD/inventory/crafting and pause controls are wired through the Rust gameplay frame path.
- [x] World ID generation/validation is Rust-owned; Android world catalogue uses JNI.
- [x] Fixed generation-player SAF size validation, paused inventory save-race detection, and stable chunk/aggregate size mismatches.
- [ ] Safe generation garbage collection; old generation files remain retained.
- [ ] Move Java atomic replacement and storage filename policy into Rust.
- [ ] Finish Rust-owned UI/GLES policy migration and replace the flat-color preview with the material/texture pipeline.
- [ ] Execute the opt-in connected Android instrumentation job and physical ARMv7 acceptance.

See `docs/MAINLINE_AUDIT_2026-12-08.md` for the detailed findings and exact validation limits. Older milestone notes above are historical snapshots where they conflict with this checkpoint.
