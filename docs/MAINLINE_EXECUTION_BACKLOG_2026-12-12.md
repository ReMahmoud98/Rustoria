# Rustoria mainline execution backlog — 2026-12-12

Repository: `ReMahmoud98/Rustoria`
Only permitted branch: `main`
Audited head: `8fc82370d01b4cbe1ae7039598bdd60ff9becbf1`
Latest Actions run inspected: [48989121746](https://github.com/ReMahmoud98/Rustoria/actions/runs/48989121746)

This file is a forward execution queue reconciled against the current mainline. It supplements, and does not replace, the historical audit, renderer ownership contract, master checklist, or active execution plan. Existing systems listed below are to be extended, not recreated.

## 1. Baseline and validation

### Current CI result

Run `48989121746` completed all configured non-opt-in jobs successfully:

- Rust formatting gate: passed.
- `cargo check --workspace --all-targets`: passed.
- Scoped Clippy with warnings denied: passed.
- `cargo test --workspace`: passed.
- Android JVM storage tests: passed.
- Android DocumentsProvider instrumentation-source compilation: passed.
- ARMv7 and x86_64 Android native builds: passed.
- ELF/JNI export verification: passed.
- APK packaging: skipped by workflow configuration.
- Emulator gameplay/GLES execution and physical-device acceptance: not run.

This is a green configured CI run, not an APK/device acceptance result.

### Protected scope

Do not modify:

- `crates/industry/**`
- `crates/engine/src/industry_runtime.rs`

Keep the industry crate in workspace compilation and workspace tests. Do not remove or bypass those checks. No ModLoader, plugin loader, or external mod system is to be added.

### Review coverage and honesty

The current review read the three requested documents, the active execution plan, CI workflow, workspace manifest, and selected launcher, storage, JNI, HUD, session, lighting, and renderer source files. The repository connector exposes individual file reads but not a complete recursive tree snapshot in this session; a local clone was unavailable. Therefore this is a focused baseline review, **not a claim that every tracked source file has already been read line by line**.

Before the first large source-code batch, complete a tracked-file inventory and continue file-by-file inspection of every production Rust and Android source file, build/configuration file, test, and resource. Record reviewed paths and findings in this backlog. Never mark the exhaustive audit complete from a partial file sample.

## 2. Existing systems — preserve

The following are already present in mainline and must not be rebuilt:

- Rust workspace crates for world, gameplay, content registry, renderer, and engine.
- Deterministic terrain algorithms through v8, chunk streaming, bounded generation/mesh workers, and resident-world limits.
- Generation-scoped persistence, manifest-last commits, legacy import, checksummed chunk codecs, Rust atomic replacement/recovery, SAF policy bridge, and bounded generation cleanup.
- Stable namespaced built-in block/item/recipe/tool/drop registry and atlas/material metadata.
- GPU residency ledger, transactional reservations/replacements/retirement, LRU eviction, bounded draw planning, frustum culling, 10-byte packed vertex contract, and Rust camera/outline geometry.
- Rust shader/program contracts and active GLES-thread program linking for terrain, dropped items, and villagers.
- Rust-owned outline color/atlas sentinel/depth/line policy and GLES state restoration.
- Rust-owned HUD descriptors, labels, theme/typography/layout metrics, touch gesture tracking, pointer ownership, overlay state, and inventory/crafting state.
- 36-slot inventory migration, 9-slot hotbar, stable inventory payload, and Rust-owned atomic drag transaction API.
- Incremental world lighting queue and bounded executor, including cross-chunk propagation, darkness rebuild, revision checks, and dirty-save integration.
- Terrain v8 water generation and basic water movement.
- Entity/villager/quest persistence foundations, deterministic structure/village planners, natural-spawn integration, and projectile persistence/render-feed foundations.
- Bounded asynchronous world save worker and active-session save tickets.

An API or file existing does not prove full user-visible integration or device acceptance.

## 3. Verified gaps from the current source/docs

### Android UI and launcher

- `MainActivity.java` still contains substantial presentation strings, dimensions, color values, and diagnostic/early-prototype messaging in Java.
- `WorldPickerActivity.java` provides a basic create/list/open flow, but does not yet provide complete rename/delete/recovery/resume-last-played/first-run flows.
- `WorldPickerActivity.java` and `WorldCatalogue.java` still contain Android-specific SAF enumeration and user-facing flow glue. SAF operations may remain Java; world identity, ordering, defaults, recovery decisions, and product policy belong in Rust.
- `GlesPreviewActivity.java` remains a large mixed adapter (2,252 lines at the audited head) containing native-view construction, Android event collection, GLES execution, and some presentation/gesture glue. Keep native view creation and platform callbacks in Java, but remove duplicated game/UI decisions and hard-coded product policy.
- Pause UI exists with Resume and Save now; do not recreate it. Its next work is richer Rust-described pause/settings/world actions and robust save-state presentation.
- Inventory and crafting drag/drop already use the Rust transaction API. Remaining work is cancellation/lifecycle hardening, accessibility/responsive layout, and actual device interaction validation—not a second drag system.

### World and lighting

- Incremental lighting executor is already integrated in `TerrainRuntime`; the next step is consolidated regression/acceptance and measured performance, not a second scheduler.
- Terrain generation is deterministic through v8. New terrain behavior must use a new explicit algorithm version; never alter shipped versions in place.
- Water currently has generation and basic swimming/buoyancy behavior. Flowing fluids, source/flow persistence, transparent rendering, buckets, and underwater presentation remain open.
- Structure/village planners and bounded stamping exist. Verify exactly which templates are connected to normal region/chunk generation; do not claim every structure auto-generates until scheduling, overlap arbitration, durable ledgers, retries, and reload behavior are verified.

### Entities and built-in gameplay

- Natural surface/cave/aquatic spawn selection has a bounded integration using authoritative world light; broader biome/time/fairness coverage remains.
- Villager dialogue/quest state and persistence foundations exist; Android panel integration and actual in-world targeting/visual acceptance remain.
- Projectile state and basic rendering feed exist; collision/effect/audio/device acceptance remains. Preserve existing transactional managers and save codecs.
- Complete per-archetype behavior and save/reload coverage through existing registries/managers; do not introduce parallel entity systems.

### Rendering, materials, and audio

- Shader interfaces and GLES program linking are Rust-owned, but device shader compilation/linking and visual output are not proven by host/ABI CI.
- Atlas-backed terrain metadata and original procedural atlas assets exist. Full material/face coverage, transparency, water rendering, shader variants, weather/day-night presentation, and audio events remain open.
- Keep the existing packed vertex ABI and GPU accounting bounds unless a measured, explicitly versioned change is justified.

### Save lifecycle and performance

- The active gameplay renderer already captures snapshots and uses the bounded background save worker for periodic, manual, pause, and close saves. Verify lifecycle races and completion feedback before extending it.
- World-picker lifecycle, resume-last-played, retry UX, process-death recovery, revoked SAF grants, provider failures, and full-world snapshot coverage still need end-to-end work.
- No physical constrained-device frame-time, PSS, thermal, GPU-memory, long-session, or save/reopen measurements are established by current CI.

## 4. Ordered execution plan

Work in coherent batches. Do not run the full test matrix after each small edit. Before a batch, inspect every touched file and its callers/tests. Add regression tests with the implementation, then run the consolidated validation gate once the batch is ready.

### Batch 0 — Complete the exhaustive repository audit

- [ ] Obtain and record a complete tracked-file inventory for `main`.
- [ ] Read every production Rust source file, Android Java/Kotlin source file, Gradle/build file, manifest/resource, test, and relevant workflow/configuration file.
- [ ] Build a dependency/ownership map for each subsystem: authoritative Rust owner, JNI boundary, Android platform adapter, persistence path, and tests.
- [ ] Search for TODO/FIXME, duplicated policy constants, stale docs, unreferenced modules, duplicate JNI exports, unchecked buffers, unbounded collections/queues, and mismatched codec limits.
- [ ] Reconcile every finding with the three canonical docs and this backlog.
- [ ] Do not alter protected industry paths while auditing them; record any pre-existing issue for its owner.

Acceptance: every tracked production/test/build file has a review record; every issue is classified as defect, intentional platform boundary, or follow-up.

### Batch 1 — HUD, inventory, crafting, pause, and touch lifecycle

- [ ] Finish source audit of all HUD creation/update code in `GlesPreviewActivity.java`, `NativeTerrainBridge.java`, `ui_presentation.rs`, `native_session.rs`, and `gameplay/controls.rs`.
- [ ] Harden drag start/end/cancel, failed drop, source/target alpha reset, pointer cancellation, pause/resume, Activity destruction, and orientation changes.
- [ ] Verify all 36 inventory slots and 9 hotbar slots against Rust snapshots, selected state, durability, and labels.
- [ ] Verify crafting tap/drag/split/return/craft paths preserve atomic Rust transactions and reject stale/out-of-range payloads.
- [ ] Complete Rust-owned responsive descriptors for aspect ratio, density, screen insets, minimum touch targets, and accessibility labels.
- [ ] Expand the pause panel through Rust-owned descriptors for settings, world return, save progress, retry/failure, and confirmation states; Java only instantiates views and forwards clicks.
- [ ] Ensure overlays are mutually exclusive and their Rust state remains authoritative after pause/resume.
- [ ] Add regression coverage for cancellation, stale selections, all slot indices, overlay exclusivity, failed transactions, and save/pause overlap.

Acceptance: Java forwards Android events and renders Rust state; no parallel Java game/UI policy remains.

### Batch 2 — Android launcher and world catalogue

- [ ] Audit `MainActivity.java`, `WorldPickerActivity.java`, `WorldCatalogue.java`, `StorageAccess.java`, `WorldDocumentStorage.java`, `app_shell.rs`, and `world_catalogue.rs` with all JNI call sites.
- [ ] Move remaining home/world-picker labels, section descriptors, creation defaults, ordering, and action policy into Rust.
- [ ] Implement complete create/list/open/resume-last-played/rename/delete/recover flows.
- [ ] Add world creation settings and explicit seed/name handling through versioned Rust metadata; do not overwrite existing metadata on reopen.
- [ ] Add bounded loading progress, cancellation, empty/error/recovery states, and safe retry behavior.
- [ ] Keep SAF grants, document enumeration, ContentResolver calls, Activity lifecycle, native Views, and permission callbacks in Java only.
- [ ] Test duplicate/invalid folders, missing manifests, revoked grants, provider errors, and process restart.

Acceptance: a player can manage a saved world through the app without diagnostic screens or Java-owned world policy.

### Batch 3 — Save/recovery reliability

- [ ] Audit every snapshot builder and persistence codec for player, inventory, world rules/time, chunks, entities, villagers, quests, structures, and projectiles.
- [ ] Verify all mutable gameplay paths advance the save revision, including paused UI actions.
- [ ] Connect save progress/result/retry descriptors to the existing bounded worker and active Rust session.
- [ ] Exercise process interruption at every atomic publication phase and prove the last committed generation remains readable.
- [ ] Add provider fault injection for storage-full, rename-copy behavior, deletion failure, revoked permissions, and ambiguous backup/target pairs.
- [ ] Add repeated save/close/reopen and pause-during-save integration tests.

Acceptance: no partial state publication, silent data loss, unbounded save queue, or loss of the last known-good generation.

### Batch 4 — World generation, fluids, structures, and content

- [ ] Audit all terrain versions and compatibility fixtures before changing generation.
- [ ] Extend caves, underground regions, ore depth bands, and biome transitions under a new explicit algorithm version.
- [ ] Implement bounded cross-chunk fluid flow and versioned source/flow persistence through the existing world/chunk owner.
- [ ] Complete transparent water rendering and underwater presentation through existing Rust shader/material contracts.
- [ ] Connect existing structures/villages to normal chunk/region generation with deterministic overlap arbitration, retry-safe stamping, and durable completion ledgers.
- [ ] Expand built-in blocks/items/tools/recipes using stable namespaced keys without reordering frozen IDs.
- [ ] Add deterministic chunk-order, negative-coordinate, obstruction, retry, and save/reload tests.

Acceptance: generation is deterministic, bounded, versioned, reload-safe, and does not overwrite player edits.

### Batch 5 — Entities and simulation completeness

- [ ] Audit existing entity registries, spawn rules, movement, collision, targeting, despawn, drops, and persistence.
- [ ] Complete missing biome/time/light/water spawn rules and fair bounded discovery across resident chunks.
- [ ] Complete villager panel targeting and state presentation through the existing Rust dialogue/quest APIs.
- [ ] Complete entity/player/block collision and persistence integration through the existing simulation owners.
- [ ] Add deterministic pause/resume, chunk-boundary, capacity, and save/reload regression coverage.

Acceptance: all registered entities use one authoritative Rust simulation and bounded world/session lifecycle.

### Batch 6 — Materials, lighting, audio, and visual completeness

- [ ] Revalidate incremental lighting against source addition/removal, occluder changes, cross-chunk edges, eviction/reload, revision cancellation, and save acknowledgement.
- [ ] Complete block-face materials, atlas assets, transparency, water, and shader variants using the existing contracts.
- [ ] Add bounded particles and day/night/weather presentation.
- [ ] Add Rust-owned audio event definitions, priority/voice limits, and event generation; Java provides only Android audio API calls.
- [ ] Preserve GPU residency and per-frame work bounds; profile before optimizing.

Acceptance: all visual/audio policies are Rust-owned and render correctly through actual GLES execution.

### Batch 7 — Device and performance acceptance

- [ ] Package multi-ABI APK at the Android integration gate.
- [ ] Run connected emulator tests for SAF, world create/open/save/reopen, pause/resume, drag cancellation, shader compile/link, and EGL context loss/recreation.
- [ ] Run physical ARMv7 constrained-device acceptance.
- [ ] Measure frame-time percentiles, process PSS, GPU residency, chunk/mesh/light queue depths, save latency, thermal behavior, and long-session stability.
- [ ] Record exact device, Android version, ABI, commit, commands, metrics, and failures.
- [ ] Tune only measured bottlenecks and retain all resource/work budgets.

Acceptance: release and device-support claims are backed by reproducible APK/emulator/device evidence.

## 5. Consolidated validation protocol

At the end of each coherent source batch, run the configured CI gate once:

1. Rust format check outside the protected industry paths.
2. `cargo check --workspace --all-targets`.
3. `cargo clippy --workspace --exclude rustoria-industry --all-targets --no-deps -- -D warnings`.
4. `cargo test --workspace`.
5. Android JVM storage tests.
6. Android DocumentsProvider instrumentation-source compilation.
7. ARMv7 and x86_64 native release builds.
8. ELF/JNI symbol verification.

Run APK packaging and connected emulator instrumentation only at planned Android integration gates. Physical-device tests must be recorded separately. A skipped job is not a pass.

## 6. Change log

- 2026-12-12: Initial backlog reconciled against mainline commit `8fc82370d01b4cbe1ae7039598bdd60ff9becbf1`, requested audit docs, active execution plan, selected Rust/Android ownership files, and Actions run `48989121746`.
- 2026-12-12: All configured CI jobs in run `48989121746` were observed completed successfully; APK job was skipped. No source-code changes are claimed in this audit/backlog commit.

## 7. Launcher ownership batch — 2026-12-12

Commit: `f00fa4a95192192aca155cbb0c6ecd825e9b2e29`

- Added immutable `AppSectionDescriptor` values in `crates/engine/src/app_shell.rs` for all seven launcher sections.
- Added the JNI descriptor bridge in `crates/engine/src/lib.rs`; it validates section IDs and returns a fixed four-string payload.
- Updated `MainActivity.java` to render drawer labels and section eyebrow/title/description from Rust when the native engine is available. Java retains only a minimal degraded-mode fallback for a missing/older native library.
- Added a direct action from the Worlds section to the existing world catalogue.
- Added Rust tests covering complete, non-empty descriptors for every stable section ID.
- No existing world, renderer, inventory, or storage implementation was replaced. Protected industry paths were not touched.

Validation: the initial code commit exposed a Rust formatting failure; the descriptor strings and formatting were corrected in commits `6debbd61d214fd794f63764f3999219ce1e40afa` and `61088ddaa06811270fa957e2b5f7e3b61212dd5a`. The corrected source commit passed Actions run [48989874804](https://github.com/ReMahmoud98/Rustoria/actions/runs/48989874804): Rust formatting, workspace check, Clippy, workspace tests, Android JVM storage tests, DocumentsProvider instrumentation-source compilation, ARMv7 and x86_64 native builds, and ELF/JNI export verification all succeeded. APK packaging was skipped. Android emulator gameplay/GLES and physical-device UI acceptance remain untested.

## 8. Repository inventory progress — 2026-12-12

A recursive Git tree snapshot of `main` was obtained at commit `a590dc3332d3aeece436a52de07fb5c7f11012a2`:

- 205 total tree entries.
- 162 files and 43 directories.
- 106 source/build/resource files matching the audited source extensions.
- 94 files under `crates/`, 16 under `android/`, 44 under `docs/`, 7 root files, and 1 workflow file.

This is now a complete path inventory for that commit (the tree response was not truncated). It is **not** yet a complete line-by-line content review of all 162 files. Continue Batch 0 by reading every tracked file and recording coverage; do not mark exhaustive review complete yet.

## 9. Follow-up verification — 2026-12-12

Verified current mainline head: `a5997d1dad5823ab10a4624249ede1425403388e`.

- Latest push workflow run [48990046360](https://github.com/ReMahmoud98/Rustoria/actions/runs/48990046360) completed successfully for that exact commit.
- Confirmed successful jobs: workspace formatting/check/Clippy/tests; Android storage JVM tests; DocumentsProvider instrumentation-source compilation; ARMv7 and x86_64 native builds; ELF/JNI export verification.
- The ARMv7 smoke APK job was skipped. This run is not APK packaging, emulator gameplay/GLES, or physical-device acceptance.
- Inspected the immediately preceding failed Rust job [48989752368](https://github.com/ReMahmoud98/Rustoria/actions/runs/48989752368): the failure was a rustfmt-only diff in the two `AppSection` descriptor assertions in `crates/engine/src/app_shell.rs`. The follow-up formatting commits corrected those lines; the later source validation run [48989874804](https://github.com/ReMahmoud98/Rustoria/actions/runs/48989874804) and current documentation-head run [48990046360](https://github.com/ReMahmoud98/Rustoria/actions/runs/48990046360) both passed.
- Continued focused lifecycle review across `GlesPreviewActivity.java`, `NativeTerrainBridge.java`, `crates/gameplay/src/controls.rs`, `crates/engine/src/native_session.rs`, and the JNI reset entry points. The existing path clears movement/look/jump input, Rust pointer ownership, held HUD actions, transient overlays, and inventory/crafting selection before pausing the session. Existing Rust regression tests cover pointer cancellation and lifecycle reset; no duplicate gesture/reset implementation was added.
- The industry power, machine, fluid, and runtime files remain protected and unchanged. They remain in the workspace validation path; no protected check was removed or bypassed.

This follow-up is a verification/documentation update only. It does not claim a new gameplay implementation, APK, emulator run, or device test.

## 10. Scope and execution-pointer correction — 2026-12-12

Audited again against current `main` head `603f7ca506456a7dda248d49d30efeda4cabf28c`.

### Scope precedence

The later "Full-repository scope reaffirmed" and "Mainline scope correction and industrial snapshot work" entries in `docs/MASTER_EXECUTION_CHECKLIST.md` supersede the earlier temporary protected-path note in Section 1 of this backlog. Therefore:

- `crates/industry/**` and `crates/engine/src/industry_runtime.rs` are IN SCOPE for inspection and justified implementation.
- Do not treat their earlier protected status as an active restriction.
- Preserve the existing power, machine, fluid, conveyor, multiblock, handbook, and industrial runtime APIs; extend them in place.
- Keep the full-workspace formatting, Clippy, check, and test gates enabled. Do not exclude the industrial crate or runtime from validation.
- This correction does not authorize unrelated mass edits or rebuilding existing systems.

### Current head and validation checkpoint

- Current `main` head at this audit: `603f7ca506456a7dda248d49d30efeda4cabf28c`.
- Workflow [48998507894](https://github.com/ReMahmoud98/Rustoria/actions/runs/48998507894) is attached to that exact head.
- Observed completed successfully: complete Rust formatting, workspace check, full-workspace Clippy, Rust workspace tests, Android JVM storage tests, DocumentsProvider instrumentation-source compilation, ARMv7 and x86_64 native builds, and JNI/ELF verification.
- The Android ARMv7 smoke-APK job had completed native builds, APK assembly, and entered the SAF DocumentsProvider integration stage; the overall workflow was still in progress at the time of this update.
- Do not report the workflow as fully green until its final conclusion is `success`. APK assembly is not equivalent to emulator gameplay/GLES acceptance or physical-device acceptance.

### Newly reconciled industrial state

Already present and to be preserved:

- Deterministic bounded power graph with priorities, wire capacity/loss, batteries, and fixed-tick energy accounting.
- Built-in generator tiers and source-strength-scaled water-wheel/wind-rotor generation.
- Machine catalogue, stable machine recipes, fixed-tick work progress, output back-pressure, and machine runtime snapshots.
- Fluid tanks/pipes with deterministic bounded transfer, direction-aware valves, and fluid snapshots.
- Conveyor lanes with stable item keys, bounded stacks, fixed-point positions, and conveyor snapshots.
- Multiblock validation and live-world block lookup adapters.
- `IndustrialSimulationSnapshot` aggregating power, fluids, machine instances, conveyor lanes, poles, pump orders, pending completions/outputs, allocators, tick, and lifetime energy totals; restore validates cross-system references.
- Native session capture/restore methods for the aggregate industrial snapshot.

Still incomplete and therefore the immediate industrial priority:

1. Define and implement a bounded, checksummed, versioned binary codec for the aggregate industrial snapshot. Validate all lengths/counts before allocation, reject duplicate IDs and invalid cross-references, and keep deterministic ordering.
2. Integrate the encoded aggregate into the existing atomic world-generation save transaction. The manifest must authenticate it; a failed/partial write must never publish it independently of the world/player generation.
3. Restore the aggregate when opening a world. Legacy worlds with no industrial record must initialize an empty industrial simulation; unknown future versions must fail safely without silently discarding or overwriting the saved world.
4. Ensure industrial mutations advance the authoritative save revision and are included in autosave, pause, and close snapshots.
5. Add round-trip, corruption, truncation, oversized-count, old-world compatibility, interrupted-publication, and pending-output no-loss/no-duplication tests.
6. After persistence is safe, wire placed machine blocks, wires, poles, pipes, valves, pumps, and conveyor drives to transactional world edits and real gameplay inventory input/output. Reject phantom/unbuilt instances and stale multiblock registrations.
7. Complete machine operating controls and Rust-owned machine/energy/fluid/conveyor presentation; Android only renders descriptors and forwards bounded events.

### Updated ordered work queue

- [ ] **A — Finish the tracked-source review.** Use the 205-entry recursive tree inventory (162 files, 43 directories) as the path baseline. The inventory is complete for its audited commit, but the line-by-line review of all production Rust, Android, build, resource, test, and workflow files is not complete. Reconcile new paths at the current head before marking this gate complete.
- [ ] **B — Industrial persistence vertical slice.** Complete the codec, atomic generation integration, restore path, save-revision tracking, and failure-injection tests described above. This is the next implementation batch; do not add more machine catalogue entries ahead of persistence.
- [ ] **C — Industrial world/gameplay integration.** Make machine placement/removal, multiblock invalidation, wiring, piping, power poles, pump orders, and conveyor placement transactional against loaded world blocks and the existing Rust inventory.
- [ ] **D — HUD and player interaction.** Finish the existing Rust-owned inventory/crafting/pause/touch state lifecycle and wire villager/projectile/industrial panels through existing descriptors; do not create parallel UI/gameplay state.
- [ ] **E — World generation and content.** Extend caves, underground ore distribution, biome transitions, structures, fluids, and built-in content under explicit generation/content schema versions while preserving old worlds.
- [ ] **F — Entity simulation.** Complete archetype behavior, navigation, combat, drops, spawn fairness, and save/reload integration through the existing registries/managers.
- [ ] **G — Rendering, materials, and audio.** Complete block-face materials, transparency/water, lighting validation, day/night/weather, bounded particles, and Rust-owned audio event contracts through existing renderer/GPU budgets.
- [ ] **H — Android product flow.** Finish world create/open/resume/rename/delete/recovery and player-facing entry flow. Keep only Android lifecycle, native view creation, SAF/EGL/audio calls, and bounded JNI transport in Java.
- [ ] **I — Acceptance.** Run one consolidated CI pass after each coherent implementation batch; then opt-in APK/emulator integration and physical ARMv7 performance/long-session acceptance. Record metrics and never substitute host CI for device acceptance.

### Batch discipline reminder

Work on a coherent vertical slice at a time, inspect all touched files and callers first, and defer the broad test matrix until the batch is implemented. Commit only to `main`; never create or switch to another branch. Record exact commit SHAs and actual CI conclusions after each batch.
