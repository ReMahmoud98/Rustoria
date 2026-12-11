# Rustoria mainline execution plan — 2026-12-11

> This is the active implementation queue for `main`. It is a continuation plan, not a claim that the listed work is already implemented.
> Scope exclusion: do not implement, refactor, validate by changing, or expand the energy/generator/industrial power project. Preserve its files and current CI failures as separately tracked.

## Execution rules

- Work only on `main`; do not create branches or pull requests.
- Inspect the current implementation and preserve existing APIs, save formats, identifiers, and working systems.
- Extend existing Rust owners; Android Java may only collect platform events, create native Android views, manage Activity/EGL/SAF lifecycle, and pass bounded data through JNI.
- No ModLoader, mod API, plug-in host, external mod content, or downloadable mod support.
- Do not package APKs during implementation batches.
- Accumulate coherent work before running the comprehensive validation matrix. Record every test actually run and never infer a pass.
- Do not modify `crates/industry`, `crates/engine/src/industry_runtime.rs`, industrial docs, energy/generator balance, or power-network behavior as part of this plan.

## Current verified baseline and blockers

- Branch inventory currently returns only `main`.
- Latest observed main commit before this plan refresh: `e8b211efce4335d90f1833acd83136b29f7f7535`; branch inventory still shows only `main`. Intervening battery/energy commits (`5a99f3a`, `b4642de`) were left untouched.
- CI run `48833210580` (before the later battery API commits): formatting, workspace check, Clippy, Android JVM/instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks passed; 284 Rust tests passed and two world-lighting save-acknowledgement tests failed. Their test setup used `get_chunk_mut` for a persistence-only acknowledgement, despite the dedicated `mark_chunk_saved` API; the tests have now been corrected, but not rerun.
- CI run `48833583629` was blocked by intervening battery/power changes outside this plan: formatting differences and an ARMv7 compile error for `rustoria_industry::BatteryPowerState` in `crates/engine/src/industry_runtime.rs`. The later mainline commits added the missing export and formatting, but this plan still does not touch the excluded power project. Android JVM tests passed in that run; other gated checks were skipped or failed before execution.
- CI run `48835613409` completed Android JVM storage tests, Android DocumentsProvider instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks successfully. Its Rust job stopped at formatting differences in `crates/world/src/lib.rs` and `crates/world/src/metadata.rs`; both files were corrected afterward. Rust workspace check, Clippy, and unit tests were skipped in that run. No CI result for the formatting fixes or subsequent aquifer/water tests is available yet.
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
- [x] Move item-browser category/page/query/visibility decisions into Rust; Java forwards search text and navigation intent. Remaining HUD panel/action state is still open.
- [ ] Keep all stack moves, splits, swaps, crafting output, recipe matching, and validation transactional in Rust.
- [ ] Complete missing full inventory-slot migration without discarding legacy overflow metadata; preserve save compatibility.
- [ ] Make pause/resume and overlay visibility derive only from Rust session state; prevent stale Java-side view state after lifecycle recreation.
- [ ] Keep Android native view construction and density conversion as platform adapters; source colors, labels, layout metrics, typography, and interaction policy from Rust contracts.
- [ ] Add integration coverage for open/close, pause/resume, selection, drag/drop, crafting, save while paused, and restored HUD state.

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

## Current next action

Continue Batch 1 by finishing target-outline policy regression coverage and GLES cleanup review. Batch 2 has moved item-browser navigation into Rust; next move pause/overlay and remaining HUD presentation decisions into the existing session owner. Then continue Batch 3 touch policy. The lighting save-acknowledgement tests now use the dedicated non-invalidating `mark_chunk_saved` API, with an added regression for save acknowledgement during an in-flight incremental lighting job. Terrain v9 adds deterministic underground aquifer pockets and explicit v8 metadata/shoreline compatibility checks; built-in water light attenuation has a regression test. The formatting fixes and new tests await a fresh CI result. Do not change the excluded battery/energy code to unblock unrelated CI failures.
