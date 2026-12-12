# Rustoria mainline execution plan — 2026-12-11

> This is the active implementation queue for `main`. It is a continuation plan, not a claim that the listed work is already implemented.
> Scope: the complete repository is in scope, including industry, energy, generators, machines, fluids, conveyors, Android integration, persistence, rendering, and gameplay. Earlier exclusion notes below are historical and superseded.

## Execution rules

- Work only on `main`; do not create branches or pull requests.
- Inspect the current implementation and preserve existing APIs, save formats, identifiers, and working systems.
- Extend existing Rust owners; Android Java may only collect platform events, create native Android views, manage Activity/EGL/SAF lifecycle, and pass bounded data through JNI.
- No ModLoader, mod API, plug-in host, external mod content, or downloadable mod support.
- Do not package APKs during implementation batches.
- Accumulate coherent work before running the comprehensive validation matrix. Record every test actually run and never infer a pass.
- Audit and maintain every relevant source area. Modify only where justified; do not mass-edit unrelated files.

## Current verified baseline and blockers

- Branch inventory includes pre-existing `main`, `fix/saf-instrumentation-format-bounds`, and `rustoria/continuous-world-performance`; this workstream modifies `main` only and creates/updates no other branch.
- Latest main source commit in this batch: `7f18ebbb263f0690ad9ef7ffe713757459976040`. The intervening generator/industry commits `508a196` and `58ab452` were preserved and not edited; this workstream does not expand the energy/generator project.
- CI run `48833210580` (before the later battery API commits): formatting, workspace check, Clippy, Android JVM/instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks passed; 284 Rust tests passed and two world-lighting save-acknowledgement tests failed. Their test setup used `get_chunk_mut` for a persistence-only acknowledgement, despite the dedicated `mark_chunk_saved` API; the tests have now been corrected, but not rerun.
- CI run `48833583629` was blocked by intervening battery/power changes outside this plan: formatting differences and an ARMv7 compile error for `rustoria_industry::BatteryPowerState` in `crates/engine/src/industry_runtime.rs`. The later mainline commits added the missing export and formatting, but this plan still does not touch the excluded power project. Android JVM tests passed in that run; other gated checks were skipped or failed before execution.
- CI run `48835613409` completed Android JVM storage tests, Android DocumentsProvider instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks successfully. Its Rust job stopped at formatting differences in `crates/world/src/lib.rs` and `crates/world/src/metadata.rs`; both files were corrected afterward.
- CI run `48972562661` passed formatting and Android JVM/native ABI checks, but `cargo check --workspace --all-targets` found an ambiguous integer type in the v9 aquifer regression loop (`crates/world/src/terrain.rs`). The test range is now explicitly `usize` in commit `a93e5ff5a526d3e9c7e743f96d01697c43d4fcc5`.
- The follow-up Rust-owned villager overlay visibility work is in commits `626592a`, `428b78a`, `5f244bd`, and `7f18ebb`: native session state, JNI accessors, Java bridge, and panel rendering now read/write the same Rust-owned boolean. A default-closed/open/close regression test was added. CI run `48972810464` is still in progress on source commit `7f18ebbb263f0690ad9ef7ffe713757459976040`; no pass is claimed until it completes.
- APK packaging remains intentionally skipped.
- Recent world-lighting work includes a bounded queue and incremental propagation integrated into `TerrainRuntime`; its full batch still needs a clean comprehensive validation run. Preserve it.
- Existing shader contracts already cover terrain, dropped items, and villager models. Existing target-outline geometry/depth/line policies and HUD layout/style/action contracts must be extended, not recreated.
- Existing Rust UI/session logic owns inventory/crafting transactions, HUD flags, item-browser search and recipe data, villager interaction rows, touch mapping, and most display labels. The item-browser category, bounded query, page size, and page navigation state have now been moved into Rust; Java only forwards query text and button intent.

## Batch 1 — Renderer program policy and target outline

- [x] Make GLES program creation consume the existing `ShaderProgramContract` generically: compile/link from contract sources, bind exactly its declared attributes, resolve exactly its declared uniforms, and reject any mismatch against fixed attribute locations.
- [x] Keep existing JNI-facing program result layouts stable while removing per-program duplicated compile/link/location lookup code.
- [ ] Audit all built-in programs (terrain, dropped item, villager model) for complete source/interface contracts and stable sampler/uniform/attribute bindings.
- [ ] Audit context-loss and shutdown paths for all program/texture/buffer handles; preserve one Rust deletion/policy owner and the active-EGL-thread requirement.
- [x] Complete target-outline render-policy coverage: packed sentinel, line color/width, depth compare, depth-state restoration, invalid-target behavior, and GLES error cleanup.
- [ ] Add source-level regression tests for every program contract and policy invariant. Device shader compilation/visual acceptance remains a separate opt-in/device gate.

## Batch 2 — HUD, inventory, crafting, item browser, pause

- [ ] Audit every HUD panel/action against the existing `HudState`, `ui_presentation`, inventory, crafting, and content-registry APIs.
- [x] Move item-browser category/page/query/visibility decisions into Rust; Java forwards search text and navigation intent.
- [x] Move villager-panel open/close visibility into the native Rust session; Java forwards intent and renders the queried state.
- [ ] Keep all stack moves, splits, swaps, crafting output, recipe matching, and validation transactional in Rust.
- [ ] Complete missing full inventory-slot migration without discarding legacy overflow metadata; preserve save compatibility.
- [ ] Make pause/resume and overlay visibility derive only from Rust session state; prevent stale Java-side view state after lifecycle recreation.
- [ ] Keep Android native view construction and density conversion as platform adapters; source colors, labels, layout metrics, typography, and interaction policy from Rust contracts.
- [ ] Add integration coverage for open/close, pause/resume, selection, drag/drop, crafting, save while paused, and restored HUD state.

## Batch 2A — Complete the 36-slot inventory migration

<escape>Implementation complete on mainline.</escape> The legacy 36-slot metadata is now fully represented by the active Rust content inventory while the hotbar remains nine slots.

- [x] Expand the existing Rust gameplay and content inventory owners to 36 slots; keep the hotbar at nine.
- [x] Introduce the versioned RITM v3 stable item payload with an explicit 36-slot layout.
- [x] Keep decoding the existing 27-slot stable payload versions; migrate them into a 36-slot runtime inventory with the added slots empty.
- [x] Keep the older block-only stable inventory codec readable as-is; do not silently reinterpret its slot count.
- [x] Migrate all 36 legacy metadata slots into the active stable content inventory, including slots 27–35.
- [x] Recalculate payload/JNI snapshot, label, and durability offsets from the Rust-owned slot count.
- [x] Ensure Android inventory presentation consumes the Rust-provided 36-slot layout.
- [x] Add regression coverage for legacy 36-slot migration, old 27-slot payload decode, new 36-slot encode/decode, durability round-trip, and legacy slot 35.
- [x] Preserve transactional inventory selection and actions through the existing Rust inventory/session APIs.

Acceptance: implementation meets the 36-slot compatibility contract. Comprehensive Rust execution and physical-device layout/save-reopen acceptance remain pending.

## Batch 2B — Finish pause and overlay lifecycle ownership

- [ ] Audit pause, inventory, item-browser, villager, and crafting overlay state against the existing Rust session owners.
- [ ] Ensure every open/close transition is an intent sent to Rust and every Android visibility update is read back from Rust.
- [ ] Clear inventory/crafting selections and held HUD actions on overlay close, pointer cancellation, Activity pause, and session replacement.
- [ ] Prevent stale Java view state after EGL recreation, Activity recreation, or world-session replacement.
- [ ] Add regression coverage for pause/resume while inventory is open, save while paused, overlay close/reopen, and lifecycle cancellation.
- [ ] Keep native Android view creation, density conversion, and platform callbacks in Java; keep gameplay decisions and presentation metadata in Rust.

Acceptance: Android views render the latest Rust session state and never become a second authoritative HUD/inventory/pause state store.

## Validation checkpoint — 2026-12-12

- GitHub Actions run [48976670912](https://github.com/ReMahmoud98/Rustoria/actions/runs/48976670912): Android JVM unit tests and DocumentsProvider instrumentation-source compilation passed; ARMv7 and x86_64 native builds and JNI/ELF export checks passed.
- The Rust job failed at `cargo fmt --all -- --check` because of formatting differences in `crates/industry/src/fluids.rs`, `handbook.rs`, and `machines.rs`. Workspace check, Clippy, and Rust tests were skipped.
- The industry/energy files are now in scope. This run is not a successful Rust validation of the renderer, inventory, lighting, gameplay, or industrial changes.
- APK packaging and emulator/device GLES/SAF execution were skipped.

## Batch 3 — Touch and control policy

- [ ] Audit raw MotionEvent forwarding, pointer ownership, gesture cancellation, HUD press/release, look sensitivity, movement-zone geometry, and touch-to-action mapping.
- [ ] Move remaining non-platform thresholds, gesture state, drag/drop interpretation, and gameplay intent into Rust.
- [ ] Leave Android only pointer sampling, native drag event capture where required by Android, coordinate/density conversion, and JNI forwarding.
- [ ] Add deterministic multi-pointer, cancellation, focus-loss, overlay-gating, and lifecycle-reset tests.

## Batch 4 — World generation and environment

- [ ] Finish incremental lighting scheduling across chunk arrival/removal, edits, cross-chunk boundaries, darkness removal, and bounded per-tick budgets.
- [ ] Connect authoritative sky/block light to cave/environment conditions and registered natural spawning.
- [ ] Add bounded deterministic natural-spawn candidate discovery from resident chunks, biome, time, light, and entity population caps.
- [ ] Integrate existing structure and village planners into normal generation with region ownership, overlap arbitration, idempotent chunk stamps, and persistent completion ledgers.
- [ ] Extend terrain features (caves, ores, trees, water/coasts, biome transitions) through versioned deterministic algorithms; preserve old world-generation versions. A v9 aquifer pass is now added, while v1–v8 feature thresholds and metadata decoding are kept explicit.
- [ ] Keep world/chunk residency, queues, mesh generation, and persistence bounded for ARMv7; do not silently discard authoritative chunks.

## Batch 5 — Entities, AI, combat, progression

- [ ] Complete registry-driven spawn scheduling and species-specific movement/behavior using the existing entity/session owners.
- [ ] Add bounded target selection, melee/ranged attack scheduling, cooldowns, damage/armor rules, knockback, projectile impacts, and persistence.
- [ ] Integrate projectile player input, rendering records, collision, impact feedback, and save/restore without duplicating Java simulation.
- [ ] Extend villager targeting/dialogue/quest UI wiring through existing Rust APIs.
- [ ] Add deterministic AI/combat regression coverage and population/work budgets.

## Batch 6 — Materials, lighting, textures, audio

- [ ] Finish atlas-backed material mapping and original licensed texture assets.
- [ ] Integrate transparent/cutout/blended material passes, water rendering, lighting, and environment effects through Rust-owned renderer policy.
- [ ] Add sound event definitions, bounded audio command policy, and a minimal Android audio-device adapter; simulation decides events in Rust.
- [ ] Preserve GPU budget/LRU/retirement/context-loss invariants and packed vertex/JNI ABI unless a versioned migration is required.

## Batch 7 — Android launcher, worlds, recovery

- [ ] Replace diagnostic-only entry flow with a complete first-run, create/open/resume, rename/delete, and recovery-oriented world catalogue.
- [ ] Keep SAF/document-provider operations in Android while Rust owns logical identifiers, validation, generation selection, atomic replacement, cleanup, and save policy.
- [ ] Add robust lifecycle, permission-revocation/reselection, storage-full, interrupted-write, and process-death recovery tests.
- [ ] Keep the native library/ABI targets and JNI bridges bounded; no game rules or product policy in Java.

## Batch 8 — Consolidated validation and device acceptance

- [ ] Run `cargo fmt --all -- --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` after a coherent implementation batch.
- [ ] Run Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks.
- [ ] Track excluded industrial test failures separately; do not alter the excluded project merely to obtain a green aggregate run.
- [ ] Run opt-in emulator SAF/GLES tests and package an APK only after the source/ABI checks pass and packaging is the next agreed gate.
- [ ] Measure real ARMv7 device frame-time percentiles, process PSS, GPU memory, thermal behavior, touch latency, and long-session save/reopen reliability.

## Renderer shader and target-outline hardening — 2026-12-12

- [x] Strengthened `ShaderProgramContract` validation to require actual GLSL attribute/uniform declarations for all built-in terrain, dropped-item, and villager program contracts.
- [x] Added regression coverage proving that a varying or ordinary symbol reference cannot satisfy an attribute/uniform contract.
- [x] Added target-outline geometry coverage for all twelve edges and both endpoints, including negative chunk coordinates.
- [ ] Run formatting, workspace check, Clippy, and Rust tests on these commits. Do not change the excluded industry/energy files to clear the global formatting gate.
- [ ] Complete the remaining source audit of program/texture/buffer context-loss and shutdown paths; device GLES compilation/visual acceptance remains a separate gate.
- Source commits: `3b13832d2541ee79bfd0af64c9ead759f2dcfba1` and `e5dc8fb1a15548f7312616f0f9720ed614c6b2ae`.
- CI run `48974623692` checked an earlier HEAD and stopped at `cargo fmt` in `crates/industry/src/machines.rs`; workspace check, Clippy, and Rust tests were skipped. This is not validation of the renderer changes.

## GLES program retirement acknowledgement — 2026-12-12

- [x] The existing shared Rust program-deletion function now drains bounded stale GLES errors and returns success only when the deletion call reports no GLES error.
- [x] Preserved the existing JNI/Java API and the single Rust deletion owner for terrain, dropped-item, and villager programs.
- [ ] Validate this change with the consolidated source/ABI matrix; the current global formatting blocker is in the excluded industrial machine catalogue.
- Source commit: `30145370b5403c7af753ed8c9faf1f48e3c2292a`.

## Current next action

Continue Batch 1 by finishing target-outline policy regression coverage and GLES cleanup review. Batch 2 now has Rust-owned item-browser and villager-panel visibility; next audit pause/inventory lifecycle and remaining HUD presentation decisions in the existing session owner. Then continue Batch 3 touch policy. The lighting save-acknowledgement tests now use the dedicated non-invalidating `mark_chunk_saved` API, with an added regression for save acknowledgement during an in-flight incremental lighting job. Terrain v9 adds deterministic underground aquifer pockets and explicit v8 metadata/shoreline compatibility checks; built-in water light attenuation has a regression test. The formatting fixes and new tests await a fresh CI result. Battery/energy code is in scope; maintain its behavior while resolving shared workspace validation.


## Rust-owned villager overlay visibility — 2026-12-12

- [x] Added `villager_panel_open` to `NativeTerrainSession`, defaulting closed, with explicit set/read methods.
- [x] Exposed open/read through JNI and the existing `NativeTerrainBridge` / `TerrainRenderer` adapters; no new session, manager, or persistence format was introduced.
- [x] The villager panel open and close controls now forward intent to Rust; `publishHudState` reads the Rust value and applies Android View visibility.
- [x] Added a native-session regression test for closed-by-default and open/close transitions.
- [ ] Validate this batch with the in-progress CI run `48972810464`; no Rust or Android pass is claimed yet. APK packaging and live GLES/device acceptance remain skipped.

## Aquifer regression compile correction — 2026-12-12

- [x] Corrected the v9 aquifer test depth range to `6_usize..=18`, resolving the ambiguous integer type reported by `cargo check` in CI run `48972562661`.
- [ ] Confirm the correction in a completed CI run; do not treat the earlier failed workspace check as validation.


## Lifecycle touch reset regression — 2026-12-12

- [x] Added `lifecycle_touch_reset_clears_pointer_ownership_and_held_hud_actions` in `crates/engine/src/native_session.rs`.
- [x] The regression simulates a held movement pointer and held/one-shot HUD actions, calls the same Rust reset path used by Android pause/cancel, and asserts movement plus all latched actions are cleared.
- [ ] CI run `48973201639` stopped at global `cargo fmt --all -- --check` before workspace check, Clippy, or tests. The only reported formatting difference is in `crates/engine/src/industry_runtime.rs`, introduced by an out-of-scope industry/power change. This plan includes that file; the historical note records the state at that time only. The new test has not yet been executed by CI.
- [x] Android ABI and JVM jobs in run `48973201639` are tracked separately; check their final conclusions before treating them as validated.

- Follow-up CI run `48973271336` also stopped at formatting, this time in the `crates/engine/src/lib.rs` industry re-export list introduced by intervening mainline power API commits. The import-only rustfmt correction is committed as `919841e903646077691b7aa484e8b21beaebc190`; it changes no power behavior. No workflow run for that exact formatting-only commit was returned at the time of this update, so the lifecycle regression test remains unexecuted in CI. The Android jobs from run `48973271336` were still in progress when checked.


## Renderer rustfmt follow-up — 2026-12-12

- [x] Corrected rustfmt output in the shader-contract and target-outline regression tests.
- [ ] Re-run the complete matrix on the current mainline after the protected industrial file is formatted by its owner. Do not modify that file as part of this workstream.
- Formatting commits: `43f92300bfca66fd3ee973461901a4d556bb39fa`, `4b9c4134cc2207cc301938e5dd59d141d0fd9d19`, and `18ef540403c513d6ce666077f6406ded8104b17d`.


## Active inventory expansion — 2026-12-12

- [x] Expanded the authoritative content inventory and tool-durability arrays from 27 to 36 slots; hotbar remains nine slots.
- [x] Versioned the stable item payload as RITM v3 with 36 slots and 36 durability entries.
- [x] Kept the RINV block-only codec at its original 27-slot layout and RITM v1/v2 decoding at 27 slots.
- [x] Added compatibility decoding that pads old 27-slot RITM payloads with nine empty runtime slots.
- [x] Updated legacy block-only player-save migration to explicitly populate the first 27 slots and initialize the remaining nine as empty.
- [x] Updated legacy WorldMetadata migration to consume all 36 slots, including indices 27–35.
- [x] Updated Rust HUD presentation, inventory selection bounds, gameplay-frame snapshots, JNI dimensions, and the Android state-buffer offsets for 36 slots.
- [x] Added regression coverage for RITM v2 restoration, the final 36th slot round trip, RPLY v4 readability, and migration/selection of legacy slot 35.
- [ ] Run formatting, workspace check, Clippy, Rust tests, Android JVM tests, ARMv7/x86_64 native checks, and JNI/ELF validation on a clean current mainline head.
- [ ] Confirm Android instrumentation-source compilation and verify the 36-slot panel layout on a physical device.
- Scope guard: no files in the industry/energy workstream were modified.

Implementation commits: `ae8f0975bbf4566b1f4368a49401093fabf5fd77`, `8713d4aff8296aebab2f1aa9e234d3606572151f`, `0bb4ec2288b1726bbf2bf5e8aeb5cb47c9c52b5d`, `202bf021f8b65a411a27ce017d17e14943729cd5`, `450780a770dd8c0c3e972c3a3ac41773f360eb8b`, `e0a27450470e3acf3c0d3b7cd2c42dfba2404ed6`, `30a822e015aaf66c2125e504891d353b483d3bed`, `2b05475c0ae52522a6e7e2d8d52bd2526b396974`, `a27a1e1e4d51f84c9b4b69b67959113b8b8efc80`, `69740a55433e9f184330d98d33fa9369bab6aa10`, `58aba6494707748a36d9fc1a4f66774c3f377fad`, `ea55c693c7f238ac7cf4043a3a30150f35e0def9`, `07821f3fa2551e2a1e8d154b6ce1af373623fba1`, `55641bda537b199c379ac00ee7d6dfa52241a049`, `56950b12279a43fe458d6afa23c1cccd942c6baf`, `d60cbfb82df67897489a9a8c3e0d338ce0429ea3`, `3109c356885803723056428b8825f07bae5af3ab`, `ec7bf4ffcca4c7f9a18474bb376a7f7e1be45a00`.


- [x] Increased the Rust-owned inventory panel height to fit the fourth 9-slot row, and added a layout regression assertion for the 36-slot presentation.


## CI result — current mainline validation — 2026-12-12

- Validated head: `63b9ef58b48ef1810c8825a25b15067e54e0cdec`; workflow `48976670912` completed.
- [x] Android JVM unit tests and DocumentsProvider instrumentation-source compilation passed.
- [x] Android ARMv7 and x86_64 native builds passed.
- [x] ELF and JNI export checks passed for both Android ABIs.
- [ ] Rust formatting gate failed before workspace check, Clippy, or Rust tests; those stages were skipped.
- Formatting differences are confined to protected `crates/industry/src/fluids.rs`, `handbook.rs`, and `machines.rs`. This workstream did not modify them.
- [ ] Re-run Rust workspace check, Clippy, and tests after the industry-file owner resolves formatting.
- [ ] Physical-device validation of the 36-slot inventory layout and save/reopen remains outstanding.


## Full-repository implementation scope — 2026-12-12

The previous workstream guard that excluded `crates/industry`, `crates/engine/src/industry_runtime.rs`, industrial docs, energy/generator balance, and power-network behavior is superseded. These systems are now explicitly in scope alongside rendering, gameplay, world generation, Android, and persistence. Historical CI notes remain as historical evidence only; do not treat them as a continuing prohibition. Inspect every tracked project area and preserve existing behavior. "Work on every file" means audit and maintain all relevant files, not make meaningless edits to unrelated files.

### Industrial and energy continuation

- [x] Add deterministic `FluidNetworkSnapshot` capture/restore and reject malformed tank IDs/states and invalid pipe references.
- [x] Export `FluidNetworkSnapshot` from the industry crate public API.
- [ ] Connect fluid snapshot data to the authoritative industrial/world save format; define a versioned schema before persistence integration.
- [ ] Persist and restore machine runtime progress, pending output, generator configuration, battery state/policy, power wires/nodes, fluid network topology/tank contents, conveyor lane stacks/positions, and queued work orders where safe.
- [ ] Add validation and migration tests for all industrial snapshot types; transient requests must be explicitly replayed or discarded, never silently serialized as authoritative completed work.
- [ ] Connect world block edits and multiblock validation to machine placement/removal, power pole/wire placement, pipes, pumps, and conveyor routing.
- [ ] Ensure machine input consumption/output insertion is one atomic gameplay inventory transaction and output is not duplicated on save/reopen.
- [ ] Finish generator environmental sampling from world wind/water systems, machine power dispatch, battery charge/discharge policy, fluid pump orders, and conveyor transfer handoff.
- [ ] Complete machine interaction UI, engineering handbook, energy/fluid meters, and Rust-owned UI state.
- [ ] Review every industrial module: `fluids.rs`, `handbook.rs`, `machines.rs`, `power.rs`, `conveyor.rs`, `multiblock.rs`, `units.rs`, `industry_runtime.rs`, and crate exports.

### CI checkpoint — 2026-12-12

- Run `48994231760`: Rust formatting, workspace check, Clippy, and all Rust tests passed; Android JVM tests and instrumentation-source compilation passed; ARMv7/x86_64 native builds and JNI/ELF checks passed; debug APK and androidTest APK assembly completed.
- SAF DocumentsProvider emulator tests failed. Four catalogue cases used the picker root identifier where the test fixture's actual document identifier (`primary:`) was required. The UI test also looked for "Choose storage folder" on Home, while the current app exposes it under the Storage drawer section.
- [x] Corrected the fixture tree/document URI to use `ROOT_DOCUMENT_ID`.
- [x] Updated the SAF picker test to navigate through the current navigation drawer to Storage before invoking the system picker.
- [ ] Re-run the SAF suite and confirm APK verification/signature and artifact upload.
- [ ] Do not claim this CI run as a full pass; the emulator SAF tests failed and APK verification/upload did not run.
- New fluid snapshot commits: `acb69872f4d79b63673a55daaaae612571864161`, `746ec719e2662f16618e72caf69809f65c511b68`.
- SAF test repair commits: `7ccddb854b854c1b70c3060826493443463ab0f6`, `63c4bcfb7115bb6e9b66f4c5585efe9fa0be9dbb`.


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


## Industrial aggregate snapshot continuation — 2026-12-12

- [x] Add a versioned aggregate in-memory snapshot covering power-grid nodes/wires/battery policies, fluid tanks/pipes, machine runtime and generator/storage totals, conveyor lanes/stacks, poles, pump orders, queued machine completions, queued conveyor outputs, ID allocators, simulation tick, and lifetime energy totals.
- [x] Add aggregate restore validation for machine/power-node ownership, duplicate identifiers, conveyor-drive references, power-pole positions, pump/tank references, recipe/output consistency, queued output bounds, and allocator monotonicity.
- [x] Add a round-trip regression that retains an uncommitted machine completion, conveyor output, pump order, fluid state, pole, and power topology.
- [ ] Encode the aggregate snapshot into the versioned world-save payload and include it in the committed world manifest generation.
- [ ] Add crash/interrupted-save recovery tests proving pending outputs cannot be lost or duplicated.
- [ ] Run full Rust workspace check, Clippy, Rust tests, Android JVM tests, SAF instrumentation, ARMv7/x86_64 native ABI checks, and JNI/ELF verification against the final aggregate snapshot implementation. Do not claim a pass until the exact current HEAD completes.

The aggregate snapshot API is an in-memory engine boundary at this checkpoint; it is not yet wired to persistent world storage. It uses the existing subsystem snapshots and deliberately preserves queued outputs instead of silently draining them during save.

## Android-to-Rust ownership continuation — 2026-12-12

- [x] Move the terrain streaming 30 Hz cadence from `GlesPreviewActivity.java` into `NativeTerrainSession`. Android now forwards monotonic frame time on each vsync; Rust decides whether the frame advances terrain streaming and returns `-1` when no streaming tick is due.
- [x] Keep adaptive generation/meshing budgets in Rust and update them from frame pacing without allowing Java to decide the simulation cadence.
- [x] Add a native-session regression covering first tick, a skipped frame inside the interval, and the next due tick.
- [ ] Validate the updated JNI signature and Java call sites on ARMv7 and x86_64, then complete the full SAF and APK verification matrix.
- [ ] Continue auditing Android source for any remaining game-rule, simulation, input, rendering-policy, persistence-policy, or UI-state decisions that still live outside Rust. Keep only Android lifecycle, native view construction, SAF/EGL operations, and bounded platform-event forwarding in Java.
