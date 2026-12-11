# Rustoria execution plan — 2026-12-11

Repository: `ReMahmoud98/Rustoria`  
Only permitted branch: `main`  
Reconciled source baseline: `8ec5b6afb124162e0f587a238e652a6b780ba210`  
Latest mainline documentation head at reconciliation: `111886d5b6f780cfaa55c4fe005684225c8f9322`

This plan is the active forward worklist. It supersedes stale historical status statements where later entries in the master checklist document completed work. It does not treat an API, source file, or host test as proof of Android visual/runtime acceptance.

## 1. Verified baseline — preserve and extend

The following systems already exist and must not be rebuilt:

- Rust workspace: `world`, `gameplay`, `content-registry`, `renderer`, and `engine`.
- Chunk/world generation, versioned terrain algorithms through v8, biome/ore/water generation, chunk streaming, bounded generation/mesh worker pools, and resident-chunk memory limits.
- Generation-scoped world/player persistence, manifest-last commits, legacy import, checksummed chunk codecs, atomic replacement/recovery, storage policy, bounded generation cleanup, and Android SAF primitive adapter.
- Stable namespaced content keys, built-in block/item/recipe/tool/drop registries, atlas/material metadata, item browser data, and stable inventory/player payloads.
- GPU residency accounting, reservation/replacement/retirement, LRU eviction, bounded draw planning, frustum culling, 10-byte packed terrain/outline vertices, camera math, and Rust-owned GLES execution.
- Rust-owned terrain/dropped-item/villager shader sources and program contracts, target-outline geometry and depth/line policy, HUD palette/typography/layout/labels, inventory/crafting/pause state, and touch gesture/action policy.
- Villager/entity/session foundations, deterministic structure/village planning and stamping, projectile manager/input foundation, and bounded natural-spawn scheduling integrated into fixed simulation ticks.
- Packed sky/block-light storage is part of Chunk and both legacy-numeric and stable-key chunk persistence. World-level light propagation crosses loaded chunk boundaries, resolves base-game opacity/emission from the registry, tracks revisions, and is exposed through WorldSession/TerrainRuntime.

Do not create a parallel manager, registry, UI contract, GPU budget, save path, or JNI bridge where an existing owner already exists.

## 2. Validation snapshot

- Latest code-bearing lighting integration: `8ec5b6afb124162e0f587a238e652a6b780ba210`.
- Code CI: [48782589744](https://github.com/ReMahmoud98/Rustoria/actions/runs/48782589744) — success. Rust formatting, workspace check, Clippy, Rust tests, Android JVM/storage tests, ARMv7/x86_64 native builds, and JNI/ELF checks passed.
- Latest source CI: [48806260877](https://github.com/ReMahmoud98/Rustoria/actions/runs/48806260877) — success on `e82f3c51af00692df4dfc500d6cd1cb333010a68`, including the valid-dark vs uninitialized-light regression. Rust format/check/Clippy/tests, Android JVM/storage tests, ARMv7/x86_64 native builds, and JNI/ELF checks passed.
- Documentation reconciliation commits followed the validated source head; current main HEAD is `cd268b61028138e00c03e9f17c99f8802d3a049b`.
- APK packaging was skipped. No connected emulator GLES execution, visual acceptance, or physical-device performance run is claimed.

## 3. Next implementation batches

### Batch 1 — Make lighting authoritative in rendered terrain

Status: authoritative validity, backward-compatible codecs, packed mesh brightness, shader shading, explicit runtime remeshing, and TerrainRuntime queue ownership are implemented. Actual incremental light propagation and darkness removal remain open.

- [x] Define and persist explicit per-chunk lighting validity. Uninitialized chunks retain neutral/full-bright preview behavior; valid dark chunks render dark. Block edits invalidate the cached lighting state. Do not infer validity from all-zero light bytes.
- [x] Version numeric RSTC to v4 and stable-key RSCK to v3. Preserve numeric v1/v2/v3 and stable v1/v2 decoding; every old record without a validity marker loads as uninitialized.
- [x] Extend the existing 10-byte mesh vertex contract without changing its stride: per-face combined sky/block brightness occupies the existing blue color component for atlas-backed faces.
- [x] Greedy-face merging compares block/material identity and light brightness, preventing differently lit faces from merging.
- [x] Update the Rust terrain fragment shader to multiply atlas RGB by supplied brightness while preserving alpha cutout; untextured fallback colors are shaded on the CPU and the sentinel path remains intact.
- [x] TerrainRuntime lighting rebuild enqueues only chunks whose final persisted light changed, and marks their revisions dirty so eviction is blocked until save acknowledgement.
- [x] Add regression coverage for full skylight, block-light falloff/obstruction, valid darkness vs uninitialized state, face splits at light boundaries, idempotent multi-chunk rebuilds, atlas UVs, legacy codec migration, and unchanged packed stride.
- [x] Connect the bounded coalescing lighting queue to restored/generated chunk insertion, successful block edits, and loaded topology neighbors; expose pending-work and overflow state in the terrain tick report.
- [x] Preserve queued positions across streaming eviction/reload and do not clear them after a resident-only full rebuild, which cannot prove evicted positions were covered.
- [x] Expose budget-limited work extraction and explicit requeue APIs so an incremental executor cannot silently lose unfinished chunk tasks.
- [ ] Implement the bounded incremental executor: cap chunk passes and voxel work per tick, propagate across loaded chunk boundaries, remove stale light on obstruction/source changes, and publish revision-safe results.
- [ ] Keep full rebuild as an explicit maintenance/recovery operation until incremental scheduling is proven equivalent.

Acceptance: valid lighting affects terrain visuals through the existing Rust mesh/shader path; old saves remain readable; no per-frame unbounded work; GPU budgets and 10-byte vertex ABI remain unchanged.

### Batch 2 — Connect lighting to natural spawning and finish creature simulation

- [ ] Extend the existing EntityManager natural-spawn pass to use authoritative sky/block light, including cave/underground conditions.
- [ ] Add aquatic spawn candidates only where loaded water volume, biome, depth, player distance, and population budgets all qualify.
- [ ] Keep deterministic candidate hashing, resident-chunk-only sampling, the fixed-tick cadence, attempt caps, same-species spacing, and the global entity cap.
- [ ] Add per-region fairness so frequently visited chunks do not starve other eligible loaded chunks.
- [ ] Audit every registered archetype for spawn conditions, movement medium, navigation, target selection, damage, cooldowns, retaliation, drops, despawn, and save/restore.
- [ ] Complete missing special/boss behavior and hostile-vs-hostile/villager target rules in the existing AI/session owners.
- [ ] Add tests for torch-lit caves, unlit caves, chunk-edge light changes, aquatic candidates, unloaded chunks, pause/resume, deterministic order, caps, and save/reload.

Acceptance: natural spawning uses persisted authoritative world lighting and remains deterministic, bounded, and duplicate-safe.

### Batch 3 — Complete projectile and combat loop

- [ ] Complete block/player/creature/villager projectile collision and deterministic impact reporting.
- [ ] Add archetype-specific projectile geometry instead of the generic dropped-item cube.
- [ ] Add bounded impact particles, sound events, cooldowns, and resource limits.
- [ ] Connect hostile ranged attacks to the existing fixed-step AI and projectile managers.
- [ ] Verify ammunition consumption, owner immunity, impact idempotency, chunk unload/reload, and projectile persistence.

Acceptance: player and creature ranged combat run through the normal Rust simulation/input path with atomic inventory and save behavior.

### Batch 4 — World generation, fluids, structures, and content depth

- [ ] Preserve every shipped terrain algorithm version; new generation behavior requires a new explicit version.
- [ ] Expand deterministic caves/underground regions and ore depth bands using negative-coordinate-safe, chunk-order-independent ownership.
- [ ] Implement flowing fluids with bounded per-tick work, source/flow state, cross-chunk queues, and versioned persistence.
- [ ] Add buckets and fluid interactions only with complete registry, inventory, crafting, and save integration.
- [ ] Expand existing structure/village planners with interiors, farms, landmarks, loot containers, and retry-safe chunk stamping.
- [ ] Add built-in blocks/items/tools/recipes through stable namespaced IDs; never reorder frozen IDs or replace existing registries.
- [ ] Add deterministic boundary, obstruction, retry, region-transition, and save/reload tests.

Acceptance: generation remains deterministic across chunk order and reload, does not overwrite player edits, and respects streaming/edit budgets.

### Batch 5 — Finish HUD, inventory, crafting, menus, and touch

- [ ] Audit all remaining Android view constants, action enablement, selection/focus/drag behavior, and strings against the existing Rust presentation contract.
- [ ] Add any missing declarative Rust descriptors for settings, world creation, recovery, and villager actions without duplicating current HUD contracts.
- [ ] Complete inventory/crafting drag-drop and recipe-book/item-browser visible interaction wiring.
- [ ] Add aspect-ratio, screen-inset, density, accessibility, and touch-target layout variants in Rust; Java may perform dp-to-pixel conversion and create native Views.
- [ ] Add multi-touch, pointer cancellation, drag/drop, orientation, pause-during-save, and crafting atomicity instrumentation.

Acceptance: Android forwards platform events and renders Rust-described state; it does not decide game/UI policy.

### Batch 6 — Finish Android launcher and world lifecycle

- [ ] Replace the diagnostic-first home screen with create/list/open/resume-last-played/rename/delete/recover flows.
- [ ] Keep catalogue sorting, world-ID policy, creation defaults, last-played policy, and error classification in Rust.
- [ ] Keep SAF grants, document enumeration, ContentResolver operations, Activity lifecycle, EGL context ownership, native Views, and MotionEvent collection in the minimal Android adapter.
- [ ] Add bounded progress/cancellation and explicit loading/error/recovery states.
- [ ] Connect selected worlds to one authoritative Rust session; do not create parallel render-only or save-only copies.
- [ ] Add first-run, revoked-grant, storage-full, corrupt-manifest, interrupted-write, provider-failure, and process-restart coverage.

Acceptance: a player can create, enter, save, close, reopen, resume, rename, delete, and recover a world through the actual Android application.

### Batch 7 — Save compatibility and long-session reliability

- [ ] Expand end-to-end snapshots to entities, villagers, quests, projectiles, structures, world time/rules, inventory, and player state.
- [ ] Require a versioned codec, checksum/bounds, migration, and rollback/fail-closed behavior for every persisted field.
- [ ] Exercise process death at every atomic publication stage; preserve the last known-good generation.
- [ ] Add bounded dirty-state coalescing and save scheduling for paused gameplay mutations.
- [ ] Verify storage quotas and provider failures without deleting the last readable generation.

Acceptance: repeated save/reopen and interrupted saves preserve a coherent world without silent data loss or unbounded queues.

### Batch 8 — Performance and release acceptance

- [ ] Keep APK packaging and connected emulator instrumentation as explicit opt-in release gates.
- [ ] Verify install/launch, JNI load, world create/open/save/reopen, touch, pause/resume, EGL context loss, shader compile/link, and GLES output.
- [ ] Measure frame time, process PSS, GPU residency, streaming queue depth, save latency, thermal throttling, and long-session stability.
- [ ] Run physical constrained ARMv7 hardware and x86_64 emulator acceptance; record device, Android version, ABI, commit, metrics, and failures.
- [ ] Tune only measured bottlenecks while preserving allocation, upload, and per-frame work bounds.
- [ ] Publish a truthful supported-device matrix.

Acceptance: release claims are backed by APK/emulator/device evidence on a recorded commit, not cross-compilation alone.

## 4. Batch cadence and branch safety

- Work only on `main`; do not create, switch to, or update any other branch.
- Before each source batch, inspect current HEAD, pending CI, relevant Rust/Java adapters, save codecs, and ownership docs.
- Implement a coherent group of related changes and regression tests before running the full matrix. Do not run the full matrix after every small edit.
- At the end of each batch, run formatting, workspace check, Clippy with warnings denied, all Rust tests, Android JVM/instrumentation-source checks, ARMv7/x86_64 native builds, and JNI/ELF export checks.
- Run opt-in APK/emulator tests only at meaningful Android/GLES/storage integration boundaries.
- Update this plan and the master checklist with exact commit SHA, test commands/results, CI run URL, and skipped device gates.
- Never mark a task complete because a file or API exists; completion requires authoritative Rust ownership, real integration, regression coverage, and the relevant validation gate.


## Authoritative light sampling API — 2026-12-11

- Added `WorldLightSample` with separate sky/block channels and a combined-light helper.
- `World::light_at_world` and the read-only `WorldSession::light_at_world` expose samples in world coordinates only when the target chunk is loaded, Y is in range, and the chunk lighting validity marker is set. Negative world coordinates use the existing chunk-coordinate mapping.
- Added regression coverage for unloaded chunks, invalid/uninitialized lighting, out-of-range Y, negative coordinates, valid skylight, and invalidation after a block edit.
- This is a read-only integration seam for natural-spawn sampling; it does not yet connect a spawn-candidate discovery pass or complete the incremental lighting scheduler.
- CI run [48808341469](https://github.com/ReMahmoud98/Rustoria/actions/runs/48808341469) passed on final code commit `2698780bf5c12d0a8dec52e6b5c2e18bbf6d7ddc`: formatting, workspace check, Clippy, all Rust tests, Android JVM/storage tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF verification. APK packaging was skipped.

- Follow-up formatting correction: the first run on the unformatted helper stopped at `cargo fmt --check`; the helper was formatted in `2698780` and the complete CI matrix above passed on that corrected code commit.


## Natural-spawn lighting integration — 2026-12-11

- `NaturalSpawnCandidate::refresh_light_from_world` now replaces supplied light/residency hints with an authoritative `World::light_at_world` sample at the candidate voxel.
- An unloaded chunk or chunk with invalid/uninitialized lighting is explicitly ineligible; it is not treated as a valid dark/bright sample. Valid samples use max(sky, block) light.
- Added `GameSession::try_spawn_registered_natural_batch_in_world`, which refreshes only the bounded prefix covered by the attempt budget before invoking the existing registry-driven spawn policy. The legacy caller-sampled API remains available for compatibility/tests.
- Added regression tests for unlit chunks, light invalidation after block edits, rebuilt dark light, and the world-backed gameplay-session path.
- CI run [48811480791](https://github.com/ReMahmoud98/Rustoria/actions/runs/48811480791) passed on code commit `346c879405984f760f731f693b6b763a219bbdfb`: formatting, workspace check, Clippy, Rust tests, Android JVM/storage tests, Android instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF verification. APK packaging was skipped.
- Remaining: automatic candidate discovery/biome-surface selection is not implemented; this batch wires authoritative light into the existing bounded candidate pipeline, not an autonomous spawn scheduler. The incremental lighting scheduler also remains open.


## Incremental lighting scheduler foundation — 2026-12-11

- [x] Added the standalone bounded FIFO/coalescing queue primitive in `crates/world/src/lighting_scheduler.rs`.
- [x] Added explicit dirty-chunk enqueue APIs for chunk topology impacts and block-edit neighbor impacts.
- [x] Added a hard pending-work cap (4,096 distinct chunks) with a latched rescan-required signal; overflow is never silently discarded.
- [x] Added bounded caller-owned draining and separate rescan-start/full-rebuild acknowledgements.
- [x] Added unit coverage for duplicate coalescing, FIFO order, topology/edit overlap, drain budgets, and overflow signaling.
- [x] Integrate the queue into `TerrainRuntime`: enqueue on generated/restored/session-resident chunks and successful block edits; preserve evicted coordinates until a completed resident snapshot explicitly acknowledges coverage; expose bounded tick reports.
- [x] Implement a budgeted incremental executor in `World`: direct sky scan, sky seed scan, sky frontier propagation, block-emission scan, and block frontier propagation. Working light remains private until the complete revision-checked snapshot can be published atomically.
- [x] Add cross-chunk horizontal propagation, darkness removal by rebuilding from empty working channels, stale-job cancellation on world/topology/direct mutable access, and durable chunk/snapshot revision updates.
- [x] Account for in-flight lighting buffers/frontier/snapshot capacity in world lighting memory statistics.
- [ ] Run the complete CI matrix on the integrated implementation. The current Rust gate is blocked by formatting differences in the separately maintained industrial files; do not modify those files from this workstream.
- Source commits: `dc62108`, `ca9aac4`, `d0315a5`.


## Scheduler foundation CI result — 2026-12-11

- CI run [48817230972](https://github.com/ReMahmoud98/Rustoria/actions/runs/48817230972) was started on the scheduler source changes.
- The Rust job stopped at `cargo fmt --all -- --check` because the pre-existing, concurrently maintained `crates/engine/src/industry_runtime.rs` contains formatting differences.
- The scheduler source and `crates/world/src/lib.rs` did not appear in the formatter diff on the corrected run.
- Workspace check, Clippy, and Rust tests were skipped by the workflow after the formatting gate failed. Android JVM and ARMv7/x86_64 jobs were still running when this note was recorded; their final outcomes must be checked separately.
- The industry file was intentionally not changed because it belongs to the protected industrial workstream.
- This is not a passing CI result. Re-run the full matrix after the owner of the protected file has reconciled its formatting and after the scheduler is integrated with actual lighting work.


## Incremental lighting executor implementation — 2026-12-11

- [x] Added a budgeted world-owned executor that advances direct-sky scans, sky propagation, block-emission scans, and block-light propagation across ticks.
- [x] Propagation crosses loaded horizontal chunk boundaries; source removal and newly opaque blocks are handled by rebuilding private working channels from a dark baseline before publication.
- [x] Captured chunk revisions plus a world mutation epoch. Any block edit, chunk insertion/removal, or revision change invalidates the in-flight snapshot; no partial/stale light data is published.
- [x] Publish all covered resident chunks atomically at job completion and expose processed-unit, changed-chunk, stale, completion, and covered-position reporting.
- [x] Integrated a fixed 4,096 voxel scan/frontier-unit budget per TerrainRuntime tick; natural-spawn sampling continues to reject chunks until their lighting validity marker is authoritative.
- [x] Keep queued coordinates for evicted chunks after a resident rebuild and avoid repeatedly rebuilding when the queue contains only evicted coordinates. A later chunk insertion makes its retained work eligible again.
- [x] Added world tests for cross-chunk propagation, source removal, topology invalidation, stale snapshot cancellation, and queue acknowledgement that preserves evicted positions; added a runtime per-tick budget test.
- [ ] Validation of the corrected final batch remains pending. The earlier run 48828691135 reached Rust tests and reported 132 passed / 1 failed; the one failure was the existing explicit-lighting runtime test whose setup assumed no automatic lighting remesh. That test was updated to wait for the remesh and force a fresh edit before exercising the explicit rebuild.
- [ ] Subsequent runs were blocked at cargo fmt --check by formatting differences in the concurrently maintained crates/industry/src/lib.rs and crates/industry/src/machines.rs. These files are outside this lighting change and were not modified here. Workspace check, Clippy, and Rust tests did not run on those blocked attempts.
- [ ] Re-run the full CI matrix after the concurrent industry workstream has reconciled its formatting. APK packaging and device/GLES acceptance remain separate gates.
- Implementation commits include c94fa64, 04e3b52, 3b40456, d82c97d, 73742ce, b5dad67, 2b2d4b1, 6322fe9, 6578ea0, and e45c087.


## Incremental lighting executor integration — 2026-12-11

- `World::step_incremental_lighting` now performs bounded voxel/frontier work per call. `TerrainRuntime::tick` caps this at 4,096 work units and reports processed units, changed chunks, and whether work remains.
- The solver snapshots chunk revisions and a world mutation epoch. Any topology change, `World::set_block`, or direct mutable chunk access invalidates the job. No partial light channels are published; stale work is discarded and restarted from a fresh snapshot.
- Sky and block light propagate across loaded horizontal chunk edges. Starting each working snapshot from empty channels removes obsolete light after source removal or newly placed occluders.
- Only completed snapshots publish. Changed chunks advance durable revisions, are marked dirty for save, and invalidate/rebuild their meshes. `WorldSession` marks the complete world snapshot dirty only after successful publication.
- `LightingWorkQueue::acknowledge_resident_rebuild` removes only positions included in the completed snapshot; pending coordinates for evicted chunks remain queued. Restored chunks, generated chunks, and existing session chunks becoming resident all schedule lighting.
- Persistence acknowledgements now use `World::mark_chunk_saved`, avoiding accidental lighting invalidation when a save merely acknowledges a revision.
- Regression coverage includes budget enforcement, cross-chunk propagation, source-removal darkness, topology invalidation, direct mutable-access cancellation, runtime tick budgeting, and session-chunk scheduling.
- CI run [48829385509](https://github.com/ReMahmoud98/Rustoria/actions/runs/48829385509) reached the formatting gate but failed only on formatter diffs in `crates/engine/src/industry_runtime.rs` and `crates/industry/src/*`, which belong to the protected industrial workstream. Workspace check, Clippy, and Rust tests were skipped by that gate. Android JVM and native ABI jobs were still running at the time of inspection; APK packaging was skipped. No full CI pass is claimed for this integration.
- The latest code work is on `main`; do not modify the protected industrial files to clear this gate.
