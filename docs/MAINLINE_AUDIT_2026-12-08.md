# Rustoria mainline source audit — 2026-12-08

## Scope and branch discipline

This audit is based on the current `main` tree. All implementation commits in this work batch were written directly to `main`; no alternate branch was created or used. The review covered the workspace manifests, CI workflow, Rust world/gameplay/content/renderer/engine modules, Android activities and SAF/JNI adapters, instrumentation fixtures, and the project execution/product documents.

This is a source audit, not a release acceptance report. A file existing does not mean its behavior is complete, and passing host/ABI checks does not prove correct behavior on a physical Android device.

## Current implementation state

### Rust workspace

- `crates/world`: 16×256×16 chunks, deterministic terrain generation, chunk codecs, world metadata, generation manifests, transactional world/player snapshot persistence, world session lifecycle, streaming planner/manager, player inventory and world rules.
- `crates/gameplay`: fixed-step player movement/collision, raycast targeting, touch input mapping, HUD state, inventory/crafting session, survival/player state, and player save codecs.
- `crates/content-registry`: stable namespaced block/item keys, built-in items/recipes/tools/drops, material/atlas metadata, stable chunk encoding and stable inventory/player payloads.
- `crates/renderer`: CPU greedy chunk meshing, camera/frustum math, particle simulation, and Rust-owned GLES2 shader source strings.
- `crates/engine`: bounded terrain/generation/mesh workers, mobile memory and GPU budgets, native session owner, JNI exports, Android SAF storage adapter, Rust world catalogue identifier policy, and adaptive frame pacing.

### Android integration

- `MainActivity.java` still owns the Android activity, storage picker/grants, and a diagnostic-oriented home/status interface.
- `WorldPickerActivity.java` owns Android Activity/view lifecycle and launches a selected world.
- `GlesPreviewActivity.java` remains a large mixed platform/renderer file: Android surface and lifecycle, touch collection, HUD/inventory/pause view construction, GLES resource calls, upload/deletion dispatch, and some renderer-side policy. It is not yet a Rust-only UI/render boundary.
- `WorldDocumentStorage.java` performs real SAF `ContentResolver`/`DocumentsContract` I/O. It now exposes primitive file lookup/validation/create/rename/delete calls; logical-name validation, size bounds, generation cleanup planning and atomic replacement/recovery policy are Rust-owned.
- `NativeTerrainBridge.java` is the JNI boundary. Its declarations should remain thin; game rules and state remain in Rust.
- Debug DocumentsProvider and Android instrumentation sources are platform-test fixtures, not production game logic.

The GLES activity now receives Rust gameplay frames and uses the returned player/target state for movement, mining/placement, hotbar and HUD behavior. Older product notes claiming the preview has no movement or block interaction are stale. It is still a prototype, not a finished player-facing game.

## Defects and mismatches found and corrected in this audit

1. **Generation player snapshots could not be read or written by Android SAF.** `minimumFileBytes` accepted `gN_player.rply`, but `maximumFileBytes` rejected it as an unsupported name. This broke the active Rust v4 player-save payload at the Java storage boundary. Added the 4,096-byte player bound and JVM regression tests for both read/write limits.
2. **A save finishing during a paused inventory action could miss its follow-up save.** The native gameplay ticket compared only the simulation tick. Inventory and crafting actions can change persisted state while the simulation tick is paused. Added a gameplay mutation revision, updated it for successful inventory/crafting changes and frame-observed tick/interaction/hotbar changes, and added a regression test that mutates inventory during an in-flight save without advancing the simulation tick.
3. **Stable codec size limits disagreed across crates and Android.** The stable chunk encoder advertised a larger theoretical per-chunk maximum and 64 MiB aggregate limit, while the world transaction validator and Android SAF adapter enforce 2 MiB per chunk and 32 MiB aggregate. Aligned the stable codec constants to the authoritative world transaction bounds and added cross-crate limit assertions.
4. **World ID policy was split across Java and Rust.** Identifier validation was moved to Rust in the prior mainline batch; this audit also moved new ID generation from Java UUID logic to Rust and added Android JNI ABI guards and a Rust uniqueness/validity test.
5. **Legacy Android worlds could be fully loaded before the 96-chunk mobile runtime limit was checked.** Added a preflight count before the legacy world is loaded into a runtime session, using one shared Rust mobile chunk-limit constant.

## Known gaps and risks still open

### Persistence and storage

- A bounded best-effort generation garbage collector is now implemented. It runs after manifest publication, pins reads/writes through the storage transaction lock, and preserves the committed generation plus its predecessor. Provider-specific deletion failures leave extra files behind for a later cleanup attempt.
- The atomic replacement state machine is now implemented and tested in `crates/world/src/atomic_replace.rs`; the Java coordinator and its JVM tests were deleted. Android retains only primitive SAF operations invoked by Rust through JNI.
- Java still formats logical generation filenames for SAF calls, but supported-name validation, numeric range checks, chunk-coordinate parsing, and file-size policy are Rust-owned.
- The active content inventory is 27 slots. The remaining legacy inventory slots are preserved in world metadata as a compatibility backup; a full 36-slot player UI/save migration is unfinished.
- The 3×3 crafting grid is session-local and is not persisted. Completed outputs are persisted in the player inventory.
- Unknown/missing stable content keys currently fail closed; a recoverable opaque-content path is not implemented.
- Storage-full behavior, actual DocumentsProvider differences, real persisted-grant revocation/reselection, and interrupted process-death recovery still need device/provider validation.

### Gameplay, renderer, and product flow

- The current world catalogue and GLES gameplay preview are early product surfaces. The app still has a diagnostic-oriented MainActivity; automatic last-played-world resume and polished first-run world creation/recovery are not complete.
- The GLES2 shader path is still flat-color terrain. Material/atlas metadata exists, but original texture assets, atlas upload, per-face materials, lighting, water, and finished visual presentation are not complete.
- `GlesPreviewActivity.java` contains substantial view construction and GLES resource/render dispatch. These must migrate into Rust-owned UI/render policy; retain only minimal Android lifecycle, input-event, surface, and GLES API calls where the platform requires them.
- There is no complete creature/entity simulation, AI, combat/progression loop, day/night/weather/audio system, LAN multiplayer, or broad built-in content parity.
- No target-device frame-time, process-PSS, thermal, GPU-memory, or long-session save/reload measurements are available from this audit.

### Build and validation

- Normal push CI runs Rust format/check/Clippy/tests, Android JVM unit tests, Android instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI export checks.
- The Android APK packaging and `connectedDebugAndroidTest` emulator path are opt-in via `workflow_dispatch`; a successful push CI run does not mean an APK was packaged or emulator instrumentation was executed.
- A physical ARMv7 device acceptance run is still required for install/launch, JNI load, touch, pause/resume, save/reopen, storage permission loss, GLES lifecycle, memory and sustained performance.
- There is no committed `Cargo.lock` in the current tree. CI resolves compatible dependency versions on each run; add a lockfile for reproducible application/native builds.
- Gradle Kotlin DSL, AndroidManifest/resources, and signing/build declarations remain platform build metadata. They are not Rust game logic, but Android tooling still requires them.

## Next execution order

1. Complete and pass the current mainline CI after the fixes above; resolve every formatting, compile, Clippy, unit-test, JVM-test, and ABI failure before the next subsystem.
2. Run the opt-in SAF emulator test for the new generation garbage collector and add provider failure/revocation fault-injection coverage.
3. Run provider-level fault-injection/emulator tests for the Rust atomic replacement state machine, then continue moving UI/GLES policy out of Java.
4. Add end-to-end Android instrumentation for a full gameplay player snapshot commit, reopen, and paused-inventory save race; run it in the opt-in emulator job.
5. Continue migrating HUD, inventory/pause UI state, rendering policy, and resource ownership out of `GlesPreviewActivity.java`.
6. Replace flat-color preview rendering with the Rust-owned material/texture pipeline and original assets.
7. Finish direct resume/first-run/recovery product flow, then broaden gameplay content and device validation.

## Definition of done

A migration is complete only when the Rust implementation is authoritative, the Android app actually calls it, the previous Java policy is removed (not duplicated), automated regression tests cover the behavior, CI passes on `main`, and the relevant Android integration/device gate has been run. No APK or device-support claim is implied by this audit.


## Additional catalogue hardening — 2026-12-08

- World catalogue filtering, stable sorting, duplicate-ID rejection, and the 4,096-entry cap are now Rust-owned and exposed through JNI. Android only enumerates SAF directory entries and passes bounded names to Rust.
- The gameplay entry and SAF storage constructor now call Rust world-ID validation rather than keeping Java regular expressions for IDs.
- The world-picker refresh executor now has a one-entry bounded queue with newest-refresh coalescing instead of an unbounded single-thread executor.
- The new Rust catalogue/JNI changes pass Rust format, workspace check, Clippy, and tests in the current run; Android JVM tests also passed. The ARMv7/x86_64 JNI ABI checks and instrumentation-source compilation are still running at this checkpoint.


## Rust-owned logical storage policy — 2026-12-08

- Added `crates/world/src/storage_policy.rs` as the canonical validator and byte-bound policy for manifests, metadata, legacy chunks, generation chunks, and generation player snapshots.
- Android SAF now delegates supported logical filename validation and minimum/maximum payload sizes to Rust through `nativeWorldFileBounds`; Java no longer maintains separate generation filename regexes or duplicate byte ceilings for reads/writes.
- The Android JVM test now verifies safe unpacking of the packed Rust bounds; the Rust tests cover supported file classes, limits, traversal strings, malformed coordinates, invalid generations, and overflow cases.
- The legacy chunk-directory enumeration still has a Java regex/coordinate parser and a Java-side listing cap; moving that parser and cap to Rust is the next storage-policy cleanup.


## Legacy chunk listing policy migration — 2026-12-08

- Rust now parses legacy `chunk_x_z.rstc` names, validates signed 32-bit coordinates, sorts coordinate pairs, rejects duplicates/overflow, and enforces the 1,024-entry cap.
- Android SAF now only enumerates child documents, filters directories/prefix candidates, and forwards the bounded names to Rust. Java no longer owns the chunk filename regex, coordinate parsing, duplicate set, or listing cap.
- JNI exports for the chunk listing parser and bound are included in the ARMv7/x86_64 symbol checks.

- Generation-number range checks in the Android SAF adapter now also delegate to the Rust logical-file policy; Java only formats the logical filename for the platform document operation.


## Safe generation garbage collection — 2026-12-08

- Added a bounded Rust planner for obsolete generation files. It validates the committed generation, caps provider input at 8,192 entries, ignores malformed/non-generation/legacy names, and rejects duplicate names.
- The planner preserves the committed generation and its immediate predecessor, while selecting older and abandoned future generations for cleanup.
- Android SAF enumerates candidate document names and performs provider deletion only for names returned by Rust. Cleanup runs after successful manifest publication and is best-effort: cleanup failures do not turn a committed save into a reported save failure.
- Added Rust planner tests and an Android DocumentsProvider integration test that verifies current/previous generations survive while old and abandoned future metadata are removed.
- The cleanup implementation still requires the opt-in emulator workflow to execute the new SAF integration test; ordinary push CI only compiles instrumentation sources.

- Cleanup now derives the active generation by parsing the actual committed manifest read while holding the shared SAF transaction lock; it no longer trusts a possibly stale generation number passed by a completed writer.
- Stable player/chunk snapshot load entry points now hold the same storage transaction lock across manifest and generation-file reads, preventing cleanup from deleting a generation while it is being loaded.


## Rust atomic replacement migration validation — 2026-12-08

- Rust now owns the full replace/recover/rollback state machine in `crates/world/src/atomic_replace.rs`; 15 Rust tests cover staging failures, existing-file validation, ambiguous target/backup pairs, provider copy-style rename behavior, rollback, cleanup failures, and idempotent recovery.
- Deleted `AtomicDocumentReplacement.java` and `AtomicDocumentReplacementTest.java` after the Rust replacement tests were in place.
- Android now returns opaque SAF document URI strings to Rust. Rust preserves those handles through lookup, validation, staging, rename, rollback and deletion; Java does not re-find a renamed document by display name.
- CI run `48079282217` passed formatting, workspace checks, Clippy, Rust tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI export checks. The opt-in emulator instrumentation tests and APK smoke workflow have not been run.


## Rust-owned target-outline geometry — 2026-12-08

- Added `crates/renderer/src/target_outline.rs` as the authoritative target-outline geometry generator.
- Added a bounded JNI direct-buffer bridge and switched `GlesPreviewActivity` to consume Rust-generated packed vertices.
- Removed Java-owned block-corner and edge tables plus local-coordinate packing. Android retains only the GLES calls that require the active EGL context.
- Added four Rust regression tests for packed layout, negative coordinates, top-of-world coordinates, and out-of-range Y rejection.
- Validation is pending the next push CI run; no emulator or physical-device GLES test is claimed.


## Target-outline Rust migration validation — 2026-12-08

- GitHub Actions run [48083228581](https://github.com/ReMahmoud98/Rustoria/actions/runs/48083228581) passed Rust formatting, workspace checks, Clippy, all Rust tests, Android JVM unit tests, Android DocumentsProvider instrumentation-source compilation, ARMv7 and x86_64 native builds, and JNI/ELF export checks.
- The new Rust target-outline tests passed for packed layout/color, negative world coordinates, the upper Y=256 outline edge, and invalid Y values.
- APK packaging was skipped. The DocumentsProvider instrumentation sources were compiled but the emulator tests were not executed; no physical-device GLES acceptance is claimed.


## Rust-owned GPU residency, draw planning, and packed vertex contract — 2026-12-08

- Added `crates/renderer/src/gpu_memory.rs` as the authoritative GPU allocation ledger. Rust owns the 24 MiB budget, 15-resident-chunk cap, 96-retired-handle bound, transactional upload reservations, active/reserved/retired byte accounting, and LRU victim selection.
- Replacement commit atomically moves the previous allocation into the retired ledger. Uploads remain back-pressured until Android confirms deletion; failed staged, evicted, or replaced buffers remain charged until a successful retry.
- EGL context reset clears Rust GPU residency and upload acknowledgements while preserving CPU-side terrain meshes for re-upload.
- Android no longer owns aggregate GPU byte accounting or LRU selection. It retains only opaque GLES names and the per-handle metadata needed to issue GLES deletion calls.
- Added `crates/renderer/src/draw.rs`, an allocation-free bounded draw planner. Rust validates candidates, performs frustum visibility tests, and emits compact draw commands; Java now forwards candidates and executes the returned GLES commands.
- Removed the previous sphere-culling JNI path and replaced it with the Rust draw-command bridge.
- Added `crates/renderer/src/mesh_format.rs` as the canonical 10-byte packed vertex contract. Terrain packing, target outlines, and GLES attribute setup now consume Rust-owned stride, component counts, and offsets through JNI.
- Added regression coverage for upload reservation/replacement/retirement/context reset, LRU selection, bounded draw planning, malformed candidates, visibility, and packed vertex layout.
- GitHub Actions run [48091054471](https://github.com/ReMahmoud98/Rustoria/actions/runs/48091054471) passed formatting, workspace checks, Clippy, Rust tests, Android JVM storage tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks.
- APK packaging was skipped. Emulator instrumentation execution and physical-device GLES acceptance are still pending; this batch does not claim on-device rendering verification.

### Next renderer and gameplay execution order

1. Move remaining renderer contract data (shader attribute/uniform names, outline draw parameters, and GL program configuration) into Rust; keep only context-bound GLES API calls in the Android adapter.
2. Move HUD, inventory, crafting, pause-menu, and touch-control state/layout policy into Rust-owned UI models, leaving Android view/lifecycle/input forwarding as thin glue.
3. Continue built-in base-game systems: block/item registry completeness, world generation, entities/AI, interaction, crafting, lighting/materials, and progression.
4. Add opt-in APK/emulator instrumentation and physical ARMv7 device acceptance before claiming install/launch, GLES lifecycle, or sustained-performance support.


## Rust-owned GLES program and array-buffer operations — 2026-12-08

- Rust now compiles/links the terrain program, binds fixed shader attributes, resolves/validates shader interface locations, and deletes the program on the active GLES thread.
- Rust now generates/allocates array buffers, uploads packed chunk data, updates target-outline buffer contents, deletes active/retired/staged buffer handles, and drains bounded stale GL errors.
- Android direct buffers are validated at the JNI boundary for directness, writability, position/limit, and capacity before Rust receives their native address.
- Removed Java GLES resource calls for shader compilation/program lifecycle and array-buffer allocation/upload/subdata/deletion/error retrieval. Remaining Java draw code still binds buffers, configures vertex attributes, sets draw uniforms/state, and submits draw calls.
- CI run [48094434934](https://github.com/ReMahmoud98/Rustoria/actions/runs/48094434934) passed all configured source, host Rust, JVM/instrumentation-source, ARMv7/x86_64 native, and JNI/ELF checks. APK packaging and device GLES tests remain unperformed.


## Renderer follow-up after the audit — 2026-12-08

The renderer has since advanced beyond the state described in the initial audit:

- Rust now owns the GLES2 terrain program binding, matrix/chunk uniform updates, packed vertex attribute setup, terrain draw submission, and target-outline update/draw through `crates/renderer/src/gles.rs::draw_terrain_commands`.
- Android retains EGL/GL context lifecycle, opaque GLES object names, input/lifecycle callbacks, and JNI forwarding. It no longer chooses visible chunks or configures the packed vertex layout in the per-frame draw path.
- The obsolete Java target-outline geometry JNI bridge and its ABI export guard were removed.
- The first CI run after this draw-path move exposed rustfmt differences in the JNI and GLES sources. Formatting corrections were committed to `main`; a successful CI result for the corrected head has not yet been confirmed.
- This source migration does not constitute emulator or physical-device GLES acceptance. APK packaging, connected instrumentation, and device lifecycle/performance validation remain open.


## JNI draw bridge follow-up — 2026-12-08

The preceding Android ABI run exposed an `E0308` type mismatch in `nativeDrawTerrain`: its `matrix_array` argument was already a `JFloatArray` wrapper but was incorrectly passed through `JFloatArray::from_raw` again. The redundant conversion has been removed. The earlier ABI run is not a validation of this correction; the full CI and ARMv7/x86_64 builds must be rerun on the current `main` head.

## Shader contract follow-up — 2026-12-08

- Centralized built-in terrain attribute/uniform names and fixed attribute locations in `crates/renderer/src/shaders.rs`; Rust GLES program creation consumes the constants rather than duplicating literals.
- Centralized target-outline line-width policy beside the shader contract and added tests tying GLSL symbols to the Rust contract.
- The draw executor remains Rust-owned. Android retains only EGL/GLES context lifecycle and JNI forwarding for the current path; no APK or device-level visual validation is implied.

## Touch input policy follow-up — 2026-12-08

- Removed the Android hard-coded look sensitivity multiplier; the activity forwards raw look deltas.
- Moved the equivalent effective sensitivity into Rust `TouchSettings`, including the invalid-value fallback, and added a regression assertion for the mapped yaw delta.
- Android still owns pointer IDs, gesture recognition, and density-based touch geometry; Rust owns clamping, sensitivity, world-input gating, and interaction intent.

## GLES frame and touch gesture policy follow-up — 2026-12-08

- The latest renderer update moves GLES context initialization, depth-test enable, clear color, viewport validation/setup, and color/depth clearing behind Rust GLES entry points. Android now forwards GLSurfaceView callbacks rather than calling GLES directly for these operations.
- Touch movement-zone ratio, dp radius, and tap threshold are now supplied by a Rust-owned `TouchGesturePolicy` JNI snapshot. Android retains pointer-ID capture and density conversion only; Rust owns look sensitivity and gameplay input mapping.
- The JNI export for `nativeTouchGesturePolicy` was restored after a concurrent mainline renderer commit replaced the same engine source region. The latest source has been rechecked; its CI run remains pending.

## HUD visibility policy follow-up — 2026-12-08

- Extended the existing Rust `HudState` so opening/closing inventory and pause overlays also updates crosshair/hotbar visibility.
- Added a stable Rust presentation bitfield and routed it through the existing gameplay snapshot. Android now applies the crosshair/hotbar visibility flags instead of deriving them from pause/inventory booleans.
- Inventory/crafting rules and hotbar selection remain in the existing gameplay crate; Android remains responsible for rendering native views.


## Full GLES API moved behind Rust — 2026-12-08

- Moved remaining renderer context state initialization (`glClearColor`, depth-test enable), viewport updates, and per-frame color/depth clears into `crates/renderer/src/gles.rs` and JNI.
- Removed the Android Java `GLES20` import and all remaining `GLES20` references from `GlesPreviewActivity.java`. Java retains GLSurfaceView/EGL lifecycle callbacks and forwards the required dimensions/frame events.
- Combined with the prior migrations, Rust now owns shader compilation/program lifecycle, GPU buffer lifecycle, terrain/outline draw submission, vertex attribute setup, uniforms, and frame state.
- CI run [48097278533](https://github.com/ReMahmoud98/Rustoria/actions/runs/48097278533) passed formatting, workspace checks, Clippy, Rust tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks. APK packaging and device GLES execution remain explicit release gates.

## Gameplay UI dimensions follow-up — 2026-12-08

- Added a Rust JNI snapshot for canonical hotbar, inventory, and crafting grid dimensions.
- Updated Android UI arrays, row/column loops, state snapshot sizes, and slot bounds to consume those Rust values instead of duplicating 9/27/3 constants.
- Added the new JNI entry point to the CI native export guard.


## Rust-owned multi-pointer input mapping — 2026-12-08

- Added `TouchGestureTracker` in `crates/gameplay/src/controls.rs` to own movement/look pointer IDs, movement-zone selection, normalized joystick axes, look deltas, tap-vs-drag detection, and cancellation.
- Added bounded JNI forwarding of Android pointer records (ID, X, Y) using a reusable direct buffer. Java now packs raw MotionEvent samples only; it no longer applies movement-zone or pointer-selection policy.
- NativeTerrainSession retains tracker state across events. Tap-to-jump is delivered as a one-frame pulse, avoiding a stuck jump-held state.
- Added tests for movement clamping, tap jump, dual-pointer movement/look, and cancel reset.
- CI run [48099299475](https://github.com/ReMahmoud98/Rustoria/actions/runs/48099299475) passed formatting, workspace, Clippy, Rust tests, Android JVM/instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks. Physical multi-touch validation remains pending.


## Rust-owned HUD layout policy — 2026-12-08

- Added a validated, ordered Rust gameplay HUD layout metric contract covering action-control geometry, hotbar geometry, inventory/pause panel dimensions, and crosshair size.
- Exported the metric array through `nativeHudLayoutMetrics`; Android validates the exact contract length and positive values before use.
- Migrated the corresponding Android view dimensions and placement margins to the Rust-supplied values. Android retains dp conversion and native view creation.
- Added the JNI export to the shared CI symbol guard (checked for both ARMv7 and x86_64) and a Rust regression test for the metric contract.
- Remaining work: move action identifiers/labels and more presentation/layout decisions into Rust descriptors, then add Android UI instrumentation for the native HUD.


## HUD action and panel presentation migration — 2026-12-08

- Added Rust-owned action descriptors for jump, mine, place, pause, inventory, and resume, including stable action IDs, anchor identifiers, and dp placement margins.
- Moved action labels, inventory/crafting/output/return/pause/banner labels into the Rust engine presentation module and exposed them through JNI.
- Expanded Rust HUD layout metrics to cover crafting cells and rows, crafting action buttons, inventory rows and cells, headings, and spacing. Android now consumes these metrics rather than duplicating those layout values.
- Consolidated the standalone jump view into the descriptor-driven action builder and ensured every action touch requests a frame under render-when-dirty mode.
- Added the three new JNI exports to the shared ABI symbol guard. Validation intentionally remains deferred until the requested implementation batch is complete.


## Gameplay HUD input ownership — 2026-12-08

- Added Rust `HudActionState` and `HudActionFrame` for held jump/mine/place actions and one-shot pause/inventory/resume actions.
- Added a JNI action-state entry point; Android now forwards stable action IDs and pressed/released state rather than maintaining gameplay action atomics or translating IDs into Java booleans.
- The native session merges latched HUD actions into each authoritative gameplay frame and consumes overlay pulses once. Touch cancellation resets the action latch as well as pointer tracking.
- Simplified the gameplay-frame JNI contract and added the new symbol to the shared ARMv7/x86_64 ABI guard. Validation remains deferred until the requested implementation batch is complete.


## Inventory/crafting interaction ownership — 2026-12-08

- Added a Rust first-fit inventory-to-crafting operation that reads the authoritative item count and selects the first free crafting cell before using the existing transactional move implementation.
- Android now forwards only the selected inventory slot. Removed Java's dependency on the latest HUD snapshot for stack counts and removed its first-empty-crafting-cell search.
- Added the new JNI entry point to the shared ABI symbol guard. Full validation remains deferred as requested.


## Inventory panel interaction expansion — 2026-12-08

- Added tap-to-select/tap-to-swap inventory interactions using the existing Rust transactional slot-swap operation.
- Added long-press to move a full stack into the first free crafting cell through the new Rust first-fit operation.
- Added a visible selected-slot state and clear/reset behavior when crafting or closing the inventory overlay. Android stores only transient view-selection state; item/slot mutation remains Rust-owned.
- Validation remains deferred until the implementation batch is complete.


## Inventory stack splitting — 2026-12-08

- Added a Rust session operation that splits half of a source stack into the first empty visible inventory slot, rejecting empty/one-item stacks or a full inventory without mutation.
- Exposed the operation through JNI and connected the inventory panel's second tap on the selected slot to the Rust split operation.
- Added the new JNI symbol to the shared ABI guard. Validation remains intentionally deferred.


## HUD and inventory presentation policy — 2026-12-08

- Added `crates/engine/src/ui_presentation.rs` for Rust-owned hotbar/inventory/crafting labels, selected-slot clamping, HUD visibility metadata, and crafting-output availability.
- Removed the old per-item JNI label call; Java now receives formatted label arrays and metadata snapshots in bounded bulk calls.
- Added Rust-owned HUD layout metrics, action descriptors, action/static labels, and held/one-shot action state.
- Moved tap-select/swap, repeat-tap split-half, and long-press inventory-to-crafting placement into Rust session operations. Java retains only native view selection/highlight and gesture forwarding.
- CI run [48103243773](https://github.com/ReMahmoud98/Rustoria/actions/runs/48103243773) passed formatting, workspace, Clippy, Rust tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks. Explicit drag/drop and physical-device UI acceptance remain pending.

## Terrain generation v5 — 2026-12-08

- Advanced the current terrain algorithm version from 4 to 5 while retaining an explicit v4 compatibility constant.
- Added larger, vertically flattened cave chambers selected from deterministic absolute-coordinate cells. The overlapping chambers create more connected underground spaces without introducing chunk-neighbor dependencies.
- Kept v4 cave carving unchanged for worlds pinned to that algorithm version; versions 1–3 continue through the historical generation path.
- Kept biomes and modern tree placement enabled for both v4 and v5.
- Added regression coverage for deterministic v5 chunks and greater cave-air coverage than v4. Tests and CI remain deferred; this entry records implementation, not validation.

## Terrain v5 ore veins and metadata compatibility — 2026-12-08

- Added deterministic, broader coal/iron veins using absolute-coordinate 6x5x6 deposit cells. Vein shape is seed-derived, and iron is restricted to deeper layers while coal occupies higher underground layers.
- Kept the v4 ore placement algorithm unchanged for worlds pinned to terrain v4.
- Updated world metadata validation to accept the explicit terrain v4 compatibility version as well as current terrain v5. The binary metadata format and save layout are unchanged.
- Added metadata round-trip coverage for both terrain versions. Tests and CI remain deferred.

## Terrain v5 tree structure variation — 2026-12-08

- Added seed-derived 4–6 block oak trunk heights and matching canopy placement to the current terrain generator.
- Preserved terrain v4's four-block trunks, three canopy layers, and previous upper-world placement cutoff to avoid changing existing v4 worlds.
- Kept the established biome density behavior: forest trees are more common than plains trees, and deserts remain treeless.
- Added regression coverage for the v4 height invariant and the complete v5 height range. No tests or CI were run as part of this implementation batch.

## Terrain v5 biome region shaping — 2026-12-08

- Replaced v5's hard square biome-cell boundaries with deterministic jittered biome centers and nearest-center region selection across a 3×3 neighborhood.
- Kept biome classification proportions and biome-specific tree density unchanged; the change reshapes region geography rather than adding new biome types.
- Preserved the original v4 biome-cell lookup for version-pinned worlds.
- Added regression coverage for deterministic selection at negative and positive coordinates and for the v4 lookup contract. Tests and CI remain deferred.

## Mining harvest progression — 2026-12-08

- The stable-key mining path now enforces registered tool harvest tiers before any world or inventory mutation: stone/coal require a pickaxe, iron ore requires stone tier or higher, and bedrock is unbreakable.
- Ordinary soil/vegetation/sand blocks remain hand-harvestable. The rule is evaluated against the selected hotbar item and the compiled Rust item registry.
- Added regression tests for missing/under-tier tools and bedrock; tests and CI have not been run in this implementation batch.
- Bedrock protection also covers the legacy block-inventory and external-world compatibility mining APIs, closing the bypass around the stable-key harvest rule.

## Timed mining and durable tools — 2026-12-08

- Stable-content mining is no longer an instant edge-triggered action: held mining advances normalized progress using Rust-owned block hardness and selected-tool mining speed. Progress resets on release, target change, or disabled world input.
- Tool durability is tracked per inventory slot, follows slot swaps/moves, is initialized for newly inserted and crafted tools, and decreases only after a successful block break. Broken tools are removed from inventory.
- RPLY v5 persists the durability array alongside stable item keys. The decoder remains compatible with RPLY v4 and RITM v1, assigning full durability to tools in older saves.
- GameFrameReport now exposes mining progress and per-slot durability for renderer/UI integration. Tests have been added but not run in this batch.
- Android's reusable gameplay buffer was extended from 67 to 95 floats. The final 28 values carry normalized mining progress and 27 slot durability values; the HUD reads and displays these values without moving gameplay rules into Java.
- Tool-to-crafting-grid transfers are rejected until that temporary grid can represent per-instance durability, preventing silent reset of worn tools.


## Built-in creature simulation foundation — 2026-12-08

- Added `crates/gameplay/src/entities.rs` as a platform-independent, bounded creature simulation foundation for cows, sheep, and zombies.
- Rust owns stable runtime entity IDs, spawn validation, a hard 64-entity population cap, deterministic wandering, passive flee steering, hostile player pursuit, attack cooldown/difficulty scaling, and voxel AABB collision.
- Entity updates use bounded catch-up time and short movement steps; missing/unloaded chunks are treated as solid boundaries. Invalid positions and non-finite deltas are rejected.
- Exported the entity manager and snapshot/report types from `rustoria-gameplay`.
- The simulation is now ticked by both embedded-world and externally owned authoritative `GameSession` paths. World metadata seeds the entity manager and supplies the saved difficulty; hostile damage is applied to the existing Rust survival state, and Peaceful removes hostile entities.
- Session APIs expose bounded spawn/despawn/damage operations, deterministic natural-spawn eligibility using caller-supplied light/chunk facts, look-ray creature targeting, and melee damage/knockback. Distant entities are culled by the simulation manager. Creature state is runtime-only at this stage: automated spawn scheduling, drops, persistence, animation, and renderer integration remain open.
- No formatting, compilation, test, CI, APK, emulator, or device validation was run for this implementation batch, per the deferred-validation instruction.


## Creature simulation session integration — 2026-12-08

- Integrated the creature manager into both `GameSession::tick` and `GameSession::tick_in_world`, so legacy embedded worlds and the engine-owned external world path advance the same Rust AI simulation.
- Loaded sessions initialize entity randomness from the saved world seed and apply the saved world difficulty. New compatibility sessions default to Normal difficulty.
- Hostile creature damage is applied through the existing survival state; Peaceful difficulty removes hostile creatures before they can attack.
- Added session-facing spawn, damage, read-only snapshot, and difficulty APIs. Entity health reaching zero removes the creature immediately.
- Added regression tests for hostile damage, Peaceful behavior, and entity defeat. These tests were added but not executed.
- No formatting, compilation, test, CI, APK, emulator, or device validation was run for this implementation batch.


## Creature spawn and melee policy — 2026-12-08

- Added deterministic natural-spawn eligibility for passive creatures and zombies. Rust validates loaded-chunk state, horizontal player-distance bands, local light thresholds, Peaceful restrictions, nearby same-kind density, population capacity, and a seed/tick/position-derived spawn roll.
- Added distance-based despawning beyond the bounded simulation radius.
- Added player look-ray creature targeting, nearest-hit selection, bounded knockback, and health damage with immediate removal at zero health.
- Exposed natural spawn and melee attack operations through the authoritative `GameSession` API.
- Added regression coverage for spawn eligibility/determinism, nearest creature targeting, knockback, and session melee integration. Tests have not been executed.
- Natural spawning is currently an explicit Rust API: the future world scheduler must supply loaded-chunk and light-level facts. No lighting engine or automatic spawn scheduler is claimed.
- No formatting, compilation, test, CI, APK, emulator, or device validation was run for this implementation batch.


## Creature-state persistence payload — 2026-12-08

- Added a versioned, little-endian entity-state codec with a fixed header and bounded records for entity IDs, kind, health, position, velocity, and yaw.
- Persisted world seed, monotonic next-ID state, and simulation tick so restored populations continue deterministic identity and spawn-roll sequencing.
- Decoder validates magic/version/exact payload length, population cap, entity tags, reserved bytes, finite/range-safe positions and motion, health bounds, unique nonzero IDs, and monotonic next-ID state before constructing a manager.
- Added `GameSession::encode_entity_state` and atomic `restore_entity_state` APIs. A failed decode leaves the existing live population untouched.
- Added codec round-trip, malformed-payload, duplicate-ID, invalid-position, stale-ID, and session atomic-restore regression tests. Tests have not been executed.
- This is a standalone persistence payload API; it is not yet included in the committed world-generation transaction or automatically written by Android storage. Storage-key/version integration remains a follow-up.
- No formatting, compilation, test, CI, APK, emulator, or device validation was run for this implementation batch.


### Entity snapshot integrity follow-up

- Added an FNV-1a 64-bit trailer checksum to the standalone entity payload. Decode verifies the checksum before reading entity records, then performs semantic validation.
- Regression cases now distinguish accidental payload corruption from structurally invalid entity records and recompute checksums when intentionally testing semantic corruption.
- The checksum is an integrity/error-detection mechanism, not a cryptographic authenticity guarantee.


## Committed creature-state integration — 2026-12-08

- Added a backward-compatible RSGS session envelope around the existing player save bytes and the independently versioned/checksummed entity payload.
- All three atomic gameplay snapshot builders now package player and creature state together. The existing world-generation transaction writes and verifies this combined payload before publishing the manifest, so the two gameplay states share one commit point.
- Both stable-key and content-key committed-session loaders unwrap and validate the bundle before applying player state; malformed entity data fails the load rather than silently dropping creatures. Older player-only payloads remain readable and initialize an empty entity manager from the world seed.
- Raised the manifest's bounded player-payload maximum from 4 KiB to 8 KiB. The manifest record layout/version is unchanged; existing v1/v2 manifests remain decodable.
- Added regression tests for bundle round-trip, legacy player-only compatibility, and checksum corruption. These tests have not yet been run.


## Post-integration validation attempt — 2026-12-08

- GitHub Actions run [48118582177](https://github.com/ReMahmoud98/Rustoria/actions/runs/48118582177) was started for the integration batch. Android JVM/storage transaction tests and instrumentation-source compilation passed.
- The Rust formatting gate failed before workspace checks, Clippy, and Rust tests could run. Formatting differences reported by rustfmt were applied across the affected workspace files.
- The ARMv7 native build also exposed a creature-simulation compile error: difficulty damage was read from a nonexistent direct method instead of Difficulty::capabilities().hostile_damage_permille. This call was corrected; a redundant steering initialization warning was removed.
- The run above checked commit caadee00b1461dcc5f0d0a772b8e7070e535669f, before the formatting and compile corrections. No workflow run or status checks were available for the final corrected HEAD, so final formatting, compilation, Clippy, Rust tests, and ARMv7/x86_64 builds remain unverified. No APK or physical-device validation was performed.


## Creature drops and touch combat — 2026-12-08

- Extended the existing stable-key item registry with bounded, validated creature drop definitions. Creature tables are keyed by stable namespaced creature keys and drop item definitions, min/max stack count, and chance per thousand.
- Added five base-game resource keys and atlas registrations: raw beef, leather, wool, mutton, and rotten flesh. The frozen first 18 presentation indices remain unchanged; additional items use the existing deterministic extension ordering.
- Registered cow, sheep, and zombie drop tables. Creature-drop data is now part of the base-game content fingerprint; the content schema version is 6.
- Added a damage API that returns the defeated creature snapshot before removal. Gameplay now deterministically rolls drops from the entity ID and stable item key.
- Damage and inventory updates are staged on clones and committed together. If the inventory cannot fit all rolled drops, the attack is rejected and both creature and inventory remain unchanged. This avoids losing drops but is a temporary policy until world item entities/pickups exist.
- Integrated creature targeting into the existing content-backed touch mine action: a targeted creature receives one attack per press; releasing the action rearms it. When no creature is targeted, the existing hold-to-mine block behavior remains unchanged.
- Added tests covering registry validation, base-game tables, content-backed touch combat, guaranteed beef collection, and full-inventory rollback. Tests have not yet been executed.


## Formatting correction and validation rerun — 2026-12-08

- The first CI run for the creature-drop batch failed at the formatting gate. The diff identified formatting in base-game registration, item-registry methods, gameplay touch/combat routing, entity-save validation, and existing session/session-bundle code.
- Applied the formatting changes from the CI diff. This is a source correction, not a successful formatting result; a new workflow run is required to confirm it.
- The first run's workspace check, Clippy, and Rust tests were skipped because formatting failed. Android JVM and native ABI jobs were still running when inspected. A complete rerun on the corrected HEAD is pending.


## CI findings and Clippy correction — 2026-12-08

- CI run [48121748218](https://github.com/ReMahmoud98/Rustoria/actions/runs/48121748218) passed both `cargo fmt --all -- --check` and `cargo check --workspace --all-targets`.
- Clippy then failed on an existing non-uniform hexadecimal literal grouping in `crates/world/src/terrain.rs`; corrected the grouping without changing the literal's numeric value.
- The same run reported a test-only `STABLE_INVENTORY_SLOTS` import as unused in the library target; moved that import into the test module.
- Rust tests were skipped because Clippy failed. A complete rerun is required before claiming success.


## Completed creature-drop validation — 2026-12-08

- Validation run [48123217698](https://github.com/ReMahmoud98/Rustoria/actions/runs/48123217698), for source commit `631535690fa0828959138ab7045626e94090930a`, completed successfully for all executed jobs.
- Passed: Rust formatting, workspace check, Clippy with warnings denied, and full workspace tests. The workspace test output included 49 content-registry tests, 95 world tests, and 108 gameplay tests, all passing.
- Passed: Android storage transaction JVM tests and instrumentation-source compilation.
- Passed: Android ARMv7 and x86_64 native ABI builds and JNI export verification.
- Android smoke APK packaging was skipped by workflow configuration; no APK or physical-device acceptance is claimed.
- The creature drop feature is integrated into the content-backed touch action and existing inventory. A lethal attack awards its registered drops; if the inventory cannot fit them all, the attack is rejected atomically. World-space dropped item entities and pickup physics remain the next gameplay milestone.


## World-space dropped items and pickup — 2026-12-09

- Connected the bounded Rust `DroppedItemManager` to `GameSession`; it now owns the live world stacks alongside player and creature state.
- Lethal creature attacks stage entity removal and all registered drops against cloned managers, then commit together. Full world-item capacity rejects the lethal hit without removing the creature or losing its drops; player inventory capacity is no longer a prerequisite for killing.
- Added fixed-step gravity, floor collision, horizontal damping, loaded-chunk boundary handling, and a five-minute simulation lifetime for world stacks.
- Added transactional pickup into the stable-key `ContentInventory`. A stack is collected as a unit; if inventory capacity is exhausted it remains in the world. The content-backed gameplay frame attempts pickup within a 1.5-block radius and reports the result through the existing JNI interaction status channel.
- Upgraded the combined session envelope to RSGS v2, storing player, creature, and dropped-item payloads in the same atomic manifest snapshot. RSGS v1 and legacy player-only payloads remain readable.
- Increased the bounded manifest player-payload limit from 8 KiB to 16 KiB; the manifest record layout and manifest version remain unchanged.
- Added regression coverage for v1 envelope compatibility, v2 bundle round-trip, committed-world restoration of dropped stacks, creature-drop rollback on capacity exhaustion, physics settling, successful pickup, and inventory-full pickup retention.
- The Rust renderer does not yet draw dropped-item stacks. The next renderer task is a bounded, stable-key render snapshot and draw path; no item-rendering integration is claimed.
- Validation workflow [48270519248](https://github.com/ReMahmoud98/Rustoria/actions/runs/48270519248) completed successfully on source commit `ee03ee8ee73f0a98e256d19511dfecc40aae0d81`. Passed: rustfmt, workspace check, Clippy with warnings denied, and all workspace tests (563 passed across non-empty targets: 49 content-registry, 95 world, 116 gameplay, 56 engine, and 247 renderer). Android storage transaction JVM tests and DocumentsProvider instrumentation-source compilation passed. Android ARMv7 and x86_64 native builds and JNI/ELF export verification passed. APK packaging was skipped by workflow configuration; no APK or physical-device acceptance is claimed.


## Inventory drag-to-move adapter — 2026-12-09

- Added an Android-native drag capture adapter for inventory cells. It sends source/destination slot indices to the existing Rust `move_inventory_stack` transaction; Java does not inspect stack contents or mutate inventory.
- Existing tap-to-swap and repeat-tap split-half operations remain Rust-owned. A failed drag move now produces basic user-visible feedback.
- Dragging into crafting cells and crafting-to-inventory targeting remain open.
- CI run [48271986465](https://github.com/ReMahmoud98/Rustoria/actions/runs/48271986465) passed on source commit `2ec37d382671e8600d990895921bfffd537dd83c`: rustfmt, workspace check, Clippy, all workspace tests, Android JVM storage tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF export verification. APK packaging and physical-device UI acceptance were skipped.


## Inventory-to-crafting drag completion — 2026-12-09

- Added `NativeTerrainSession::move_inventory_to_crafting_all`, which resolves the full stack count from Rust-owned inventory state before invoking the existing transactional transfer to the requested crafting cell.
- Added `nativeMoveInventoryToCraftingAll` and a synchronized `NativeTerrainBridge` method. Android sends only source and destination indices; it does not calculate counts or mutate inventory.
- Added drag-and-drop targets to the nine crafting cells. Existing tap-to-return and long-press first-free-cell behavior remain available. Crafting cells are destinations only in this increment.
- This completes inventory-to-inventory and inventory-to-crafting drag placement. Crafting-to-inventory targeting and partial-stack drag remain open.


## Dropped-item GLES renderer integration — 2026-12-09

- Continued from the live main head, which had advanced beyond the handoff SHA 55fd98d; no existing renderer, world-item, inventory, or JNI implementation was recreated or removed.
- The existing dropped-item manager remains authoritative in gameplay. The engine exposes a bounded immutable 24-byte/item snapshot (48 items maximum); the renderer decodes it, builds fixed-point cube geometry using the shared 10-byte packed vertex contract, culls against the active camera frustum, and groups draw ranges by chunk.
- The Android renderer reuses a bounded 17,280-byte dynamic VBO and direct staging buffers. Rust owns the item shader/program and GLES submission; the auxiliary allocation is charged to the shared GPU budget, and failed deletion remains charged until release is confirmed.
- Current item appearance still uses a deterministic placeholder color palette derived from presentation indices. Atlas-backed item textures and item animation/rotation are not complete.
- CI run 48279676515 failed only at the Rust formatting gate. Its Android ARMv7/x86_64 native ABI/JNI export and Android JVM jobs passed; the Rust workspace check, Clippy, and tests were skipped because formatting failed.
- Applied the exact rustfmt changes reported by that run in crates/renderer/src/dropped_items.rs and crates/renderer/src/gles.rs, committed directly to main as dc4aa49 and e7a9fbf. Follow-up CI run 48280127215 was in progress when this note was written; no success is claimed yet.
- APK packaging, emulator GLES execution, and physical-device acceptance remain unverified.


## Targeted crafting drag/drop — 2026-12-09

- Added `ContentInventory::insert_registered_at` for validated insertion into a caller-selected slot. It rejects incompatible destinations, invalid counts, and overflow before mutating; tool durability is initialized only for registered tools.
- Added `GameSession::move_crafting_to_inventory`, which preflights the destination on a cloned inventory and commits inventory plus crafting-grid changes together. A failed drop preserves both sides.
- Exposed the action through `NativeTerrainSession`, JNI (`nativeMoveCraftingToInventory`), and the thin Android `NativeTerrainBridge` wrapper. Android supplies only slot indices; Rust owns stack validation, capacity policy, mutation, and gameplay revision tracking.
- Added gameplay tests for successful targeted transfer and rejected occupied-destination rollback. These tests have been added but CI for this change has not yet completed; do not claim them passed until the workflow reports success.
- This is a bridge/API capability; existing Android inventory UI wiring to call it on a drag/drop gesture remains a separate integration task.


## Crafting-to-inventory UI wiring — 2026-12-09

- Connected the existing crafting-cell drag source to the new Rust-owned target-slot transfer. Drag payload labels distinguish inventory sources from crafting sources; the activity only forwards the source and destination indices.
- Inventory cells now accept either inventory-stack drags (existing behavior) or crafting-cell drags (new behavior). Crafting cells accept only inventory-origin drags, preserving the existing inventory-to-crafting flow.
- The GL owner thread invokes the renderer facade, which calls the JNI bridge and refreshes the Rust crafting snapshot after a successful transfer. Failed transfers leave the authoritative state unchanged and surface a short UI message.
- The first CI run for the feature found rustfmt-only differences; those were corrected. The follow-up run 48281844544 completed successfully. The UI-wiring run 48282082530 was still running at the time of this update; Android JVM and ARMv7/x86_64 ABI checks are not yet claimed passed for this last UI commit.


## CI result for crafting drag/drop — 2026-12-09

- CI run 48282082530 completed successfully for UI commit 8a9999736a8a1141f7adc15b97ee52c6b8b3b511: Rust tests passed, Android JVM unit tests passed, and ARMv7/x86_64 native ABI checks passed.
- The Android ARMv7 smoke APK job was skipped by the workflow configuration; this run does not prove APK packaging, emulator rendering, or physical-device behavior.
- The earlier rustfmt-only failure on run 48281637577 was corrected; the corrected code path subsequently passed run 48281844544, and the final UI wiring passed run 48282082530.

## Rust-owned inventory tap selection — 2026-12-09

- Moved the inventory panel's two-tap selection state machine into `crates/engine/src/ui_presentation.rs`.
- Rust now decides whether a tap selects a source slot, activates a swap, or requests the existing same-slot half-stack split operation.
- `NativeTerrainSession` owns the pending selection and exposes bounded tap/clear/read operations through JNI.
- Android forwards slot taps and reads the selected slot for highlighting; it no longer stores the authoritative selection or decides swap-versus-split behavior.
- Long-press-to-crafting and drag/drop continue to use their existing Rust mutation APIs.
- Regression tests cover selection, different-slot activation, same-slot activation, invalid slot handling, and explicit clearing.
- Validation of the complete change set is pending; no CI or device result is claimed here.

## Age-driven dropped-item presentation — 2026-12-09

- Extended the immutable dropped-item render record from 24 to 28 bytes with authoritative age_ticks (u32); the JNI snapshot and renderer decoder share the renderer's record-stride constant.
- Dropped-item cubes now rotate around Y and bob subtly using fixed-step simulation age. The effect is deterministic and pause-safe, and it is generated into the existing bounded packed vertex stream.
- Vertex count, packed vertex stride, VBO capacity, and GPU budget are unchanged. No Java animation clock or extra GPU resource was introduced.
- Renderer unit coverage verifies age decoding and that different ages produce changed geometry without changing the vertex budget.
- Atlas-backed item textures remain unfinished; the current placeholder palette is still used.
- CI run 48287243387 validated Android JVM tests, ARMv7 and x86_64 native builds, and JNI exports successfully. Its Rust job stopped at a rustfmt-only failure before workspace check, Clippy, or Rust tests. The formatting diff was corrected in subsequent commits; that corrected Rust job has not yet been observed passing. The workflow skipped APK packaging.

## Original procedural base-game atlas — 2026-12-09

- Replaced the oversized 64-column atlas coordinate layout with a fixed 16×16 tile grid in a 256×256 GLES2-friendly image; the 256-tile cap is explicit.
- Added deterministic RGBA8 atlas generation in `MaterialRegistry::build_rgba_atlas`. Built-in tiles use original Rust-generated pixel patterns keyed by the stable texture identifiers, including transparent cutout pixels for foliage and item sprites.
- The atlas builder consumes the existing sorted `MaterialRegistry` regions, so gameplay does not hard-code atlas coordinates and the same manifest order produces identical pixels on every platform.
- Bumped `BASE_GAME_CONTENT_VERSION` from 6 to 7 because atlas coordinates are included in the content fingerprint.
- This is a CPU-side original procedural atlas source and validation milestone. GLES texture allocation/upload, UV-bearing dropped-item vertices, shader sampling, terrain material UVs, and visual/device acceptance are not yet implemented. The procedural tiles are a bootstrap visual set, not a replacement for source PNGs and final art review.

- CI run 48288299032 on the atlas UV regression commit completed Rust formatting, workspace check, Clippy, and Rust tests successfully. Android JVM and ARMv7/x86_64 native ABI jobs were still running at the last inspection; APK packaging was skipped. A separate earlier Clippy failure exposed use of integer `isqrt` beyond the workspace's Rust 1.75 MSRV; replaced it with bounded integer arithmetic before the passing Rust run.


## Rust-owned block-face atlas lookup — 2026-12-09

- Added a `BaseGameContent::block_face_atlas_material` resolver that maps the stable `BlockRegistry` runtime ID and `BlockFace` to the canonical row-major atlas tile index.
- The resolved metadata carries cutout and emissive flags from the existing material definition; directional grass and log faces are resolved from the registry rather than duplicated renderer tables.
- Added tests for directional grass/log mapping, transparent leaves, air, and unknown block IDs. This is a CPU content-registry seam only: terrain chunk meshing, packed vertex UV/material data, terrain atlas sampling, and cutout rendering are still outstanding.


## Block-face atlas resolver validation — 2026-12-09

- Commit `33303b370a95992ce679d168cac1c57e8423e7ca` added the Rust-owned resolver from stable block IDs and face directions to atlas tile indices plus cutout/emissive flags.
- Commit `4f9da411e0f4bfaa2e752ef3e169e9acfaa7406c` corrected rustfmt output and exported the public resolver result type.
- CI run [48310951132](https://github.com/ReMahmoud98/Rustoria/actions/runs/48310951132) passed formatting, workspace check, Clippy, full Rust tests, Android JVM storage tests, DocumentsProvider instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks.
- APK packaging was skipped. This validates the metadata API and Android ABI only; it does not validate terrain atlas sampling or physical-device visuals.
- Remaining terrain-renderer work: consume face material metadata in greedy meshing, define the packed terrain UV/material contract, and connect the atlas to terrain GLES rendering with cutout handling.


## Greedy terrain mesh atlas metadata — 2026-12-09

- Renderer exposes material-aware greedy mesh builders, including a cancellable variant for worker shutdown. Face direction is resolved explicitly for all six block faces.
- Engine mesh workers use one lazily initialized immutable base-game registry to resolve directional atlas tile indices. Grass top/bottom/side textures are covered by regression tests.
- Atlas tile metadata is packed into the existing byte-9 slot, preserving the 10-byte JNI/GLES record and existing VBO/GPU budget. Unknown blocks use sentinel 255.
- This does not yet render terrain textures: GLES terrain shader sampling and alpha-cutout foliage pass remain the next renderer integration milestone.


- First CI attempt for terrain atlas metadata (48312969366) stopped at rustfmt-only differences. Formatting has been corrected in a follow-up commit; no compile/test pass is claimed from the failed attempt.

- CI run 48313172751 first reached Rust compilation and exposed seven missing fields in test fixtures after the packed vertex extension. These were fixture-only initializers and are now updated to use the untextured sentinel; validation is pending on the corrected head.

- CI run 48313419995 compiled the code and ran the Rust test suite; one renderer assertion incorrectly expected a 12-byte CPU vertex although the actual C-layout is 10 bytes. The expected size is corrected to 10, matching the preserved transfer stride. Corrected CI is pending.


## Terrain atlas metadata CI validation — 2026-12-09

- CI run [48313637984](https://github.com/ReMahmoud98/Rustoria/actions/runs/48313637984) on code commit deb53463e3fe0d3c1e1d77742edba4c93a22a32e passed Rust formatting, workspace check, Clippy, all Rust tests, Android JVM storage tests, DocumentsProvider instrumentation-source compilation, ARMv7 and x86_64 native builds, and JNI/ELF export verification.
- The preceding attempts caught and corrected formatting differences, missing test-fixture fields, and an incorrect test expectation about the packed vertex's C-layout size. Those failures were not counted as passing; the corrected run passed.
- Android ARMv7 smoke APK packaging was skipped. No emulator or physical-device GLES visual result is claimed.
- Terrain workers now propagate face-specific atlas tile IDs through byte 9 of the existing 10-byte record. The GLES terrain program still does not sample the atlas; UV generation, atlas binding, and cutout rendering remain outstanding.


## Terrain shader implementation in progress — 2026-12-09

- Added block-local repeating UV data without growing the packed 10-byte vertex record. UVs share existing color bytes for textured vertices; unregistered vertices retain RGB fallback.
- Greedy face extents are capped at 255 to avoid u8 UV overflow for 256-high chunk walls.
- Added Rust-owned terrain shader sources and GLES draw support for atlas tile attributes, shared atlas sampling, alpha discard, and target-outline fallback.
- JNI/Java signature updates and atlas creation before terrain submission remain outstanding; this is not yet a complete Android rendering path.


## Terrain atlas JNI/Android adapter wiring — 2026-12-09

- JNI and Java now forward the terrain UV attribute, atlas tile attribute, sampler uniform, and atlas texture handle to Rust-owned GLES drawing.
- The existing generated base-game atlas is created before terrain draw and shared with dropped-item rendering; its existing GPU auxiliary budget reservation is reused rather than duplicated.
- No new Java-side material table or renderer policy was added. Java only forwards GL handles and the current context lifecycle.
- Android shader compilation and visual/device acceptance are still pending; this commit is awaiting CI.

- CI run 48315664464 stopped at rustfmt-only differences in GLES attribute setup and the greedy UV regression test. These formatting changes are corrected in the follow-up commit; Android JVM checks passed, and native ABI verification was still running at the last inspection.

- Reserved atlas tile byte 255 for the untextured sentinel by capping registry capacity at 255 tiles; the GLES shader's sentinel test can no longer collide with a valid registered base-game tile.
- Follow-up after CI run 48315664464 fixes rustfmt differences in GLES attribute calls and greedy UV tests; the Android JVM and ARMv7/x86_64 ABI checks from that run passed, but its Rust job stopped at formatting.


## Terrain atlas shader + JNI integration CI validation — 2026-12-09

- Code commit b41bd8778a0825c2e7d1796406a7364a92a2ee2c adds terrain shader atlas sampling, per-face block-local UVs, shared atlas binding, alpha cutout, and JNI/Java draw wiring.
- Atlas tile 255 is reserved for untextured fallback; the content registry now caps valid entries at 255 (IDs 0–254).
- CI run [48316367042](https://github.com/ReMahmoud98/Rustoria/actions/runs/48316367042) passed formatting, workspace check, Clippy, Rust tests, Android JVM storage tests, DocumentsProvider source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks.
- The Android ARMv7 smoke APK job was skipped. CI did not compile/link an APK or execute the GLES shaders on an emulator or physical device. Visual correctness is not claimed.


## Follow-up implementation and CI evidence — 2026-12-09

The source audit above is a historical 2026-12-08 snapshot. Subsequent mainline work has advanced the renderer and gameplay substantially; in particular, terrain atlas UV/material data now flows through the unchanged 10-byte packed vertex contract, terrain and dropped-item programs share a Rust-generated atlas, and Rust owns shader/program setup and target-outline rendering policy. The detailed current ownership contract is recorded in `docs/RENDERER_OWNERSHIP.md`.

The 2026-12-09 gameplay batch also added bounded projectile simulation, deterministic structure planning/stamping, timed villager directives, session-owned boss encounter tracking, and automatic fixed-step encounter updates. These systems were previously deferred for validation. Follow-up CI run [48370262101](https://github.com/ReMahmoud98/Rustoria/actions/runs/48370262101) passed Rust formatting, workspace check, Clippy, Rust tests, Android JVM tests, DocumentsProvider instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks. APK packaging, emulator GLES execution, and physical-device acceptance remain outstanding.



## Inventory and crafting interaction follow-up — 2026-12-09

The engine native-session facade now owns two-way tap transfers between the built-in inventory and crafting grid. The source stack and transfer amount are resolved in Rust; Android does not select amounts or mutate inventory state. Selection is bounded, invalid slots are rejected, and failed transfers preserve selection. Android/JNI event wiring and selected-cell visuals remain pending. CI run [48371416632](https://github.com/ReMahmoud98/Rustoria/actions/runs/48371416632) passed Rust formatting, workspace check, Clippy, Rust tests, Android JVM storage tests, DocumentsProvider instrumentation-source compilation, ARMv7/x86_64 builds, and JNI/ELF export checks. APK packaging and physical-device execution were skipped.


## Android JNI crafting-cell tap bridge — 2026-12-09

The native crafting interaction is now reachable through two additional JNI methods: one forwards a tapped crafting slot into the existing Rust-owned two-way transfer policy, and one reads the selected crafting source slot for presentation. `NativeTerrainBridge.java` exposes synchronized owner-thread-guarded wrappers. The Android gameplay panel still needs to invoke these wrappers from its crafting-cell touch listeners and draw selected-cell feedback; this is bridge availability, not end-to-end UI completion. CI run 48372267678 was still in progress at documentation time, so no result is claimed.


## Gameplay crafting tap UI integration — 2026-12-09

The crafting grid's existing Android click handler now forwards taps to the Rust-owned two-way interaction instead of always returning the selected stack. The inventory and crafting panels refresh their contents after taps, and the crafting source-cell highlight is read back from Rust. The JNI export allowlist now requires both new symbols on ARMv7 and x86_64. This closes the UI/JNI source wiring gap; emulator and physical-device acceptance remain unverified. The complete UI + JNI + CI workflow change is awaiting a fresh validation run.


## Crafting tap bridge and gameplay UI CI result — 2026-12-09

CI run [48372520451](https://github.com/ReMahmoud98/Rustoria/actions/runs/48372520451) completed successfully: Rust fmt/check/Clippy/tests, Android JVM unit tests, ARMv7 and x86_64 native builds, and the expanded JNI/ELF export checks passed. The ARMv7 smoke APK job was skipped, so APK packaging and emulator/physical-device interaction remain unverified. The validated code/workflow head was `d996ad17b45bcfefe51ebd861fc83ccaef0d227b`; later commits in this sequence only update documentation.


## Villager agent persistence and session bundle v3 — 2026-12-09

Villager agents now have a bounded, checksummed save payload that preserves entity linkage, profession, routine destinations, relationship progression, interaction cooldown/count, active directive timer, and quest state. Restore validates the entire payload against the already-restored entity population before replacing the manager. The session envelope is now RSGS v3 and includes this payload; legacy player-only and v1/v2 bundles remain readable. Both committed session loading paths restore villager agents using the built-in village registry. CI run [48373702160](https://github.com/ReMahmoud98/Rustoria/actions/runs/48373702160) passed Rust fmt/check/Clippy/tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks. APK packaging and device acceptance remain unverified.


## Villager appearance assignment and adult marriage progression — 2026-12-09

Villager agents now receive a deterministic registry appearance by default, with an explicit appearance-registration path for future village generation. The social layer adds compliment/flirt interactions, blocks flirting for youth, and supports a marriage proposal/accept/cancel/divorce state machine for adult feminine villagers after the relationship reaches 80 points. The villager save payload is v2 and persists appearance and marriage state while retaining v1 decoding; the session envelope v3 continues to include the payload. CI run [48374960539](https://github.com/ReMahmoud98/Rustoria/actions/runs/48374960539) passed Rust fmt/check/Clippy/tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF exports. Android marriage UI, appearance-driven rendering, generated-village population assignment, APK packaging, and device acceptance remain pending.


## Android JNI villager interaction bridge — 2026-12-09

The native terrain session now exposes bounded villager interaction dispatch, packed appearance lookup, marriage-state lookup, and proposal/accept/cancel/divorce operations. JNI exports and synchronized Java wrappers forward those operations while retaining the owner-thread rule; invalid action IDs and invalid entity IDs are rejected. Native-session tests exercise the relationship progression and marriage state transitions. CI run [48376030863](https://github.com/ReMahmoud98/Rustoria/actions/runs/48376030863) passed Rust fmt/check/Clippy/tests, Android JVM tests, ARMv7/x86_64 builds, and JNI/ELF export validation. There is still no villager interaction UI, entity-targeting/list panel, or appearance-driven 3D model rendering; APK smoke was skipped.


## Villager presentation snapshot bridge — 2026-12-09

Added a bounded, checksummed RVSP v1 presentation contract for registered villagers. The 32-byte records carry entity identity and position, packed appearance variants, profession, marriage status, activity, and relationship points. GameSession snapshots source data from the authoritative entity and villager managers; NativeTerrainSession exposes it through JNI as a byte array and NativeTerrainBridge has a synchronized wrapper. A later integration adds a procedural CPU model builder, bounded world-space vertex batching, a solid-color GLES2 program, direct-buffer JNI upload, GPU budget reservation, and frame-loop drawing in GlesPreviewActivity. CI run [48380345408](https://github.com/ReMahmoud98/Rustoria/actions/runs/48380345408) passed Rust fmt/check/Clippy/tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF exports. Models remain static/procedural; generated-village population, textures, animations, and physical-device acceptance are pending; APK smoke was skipped.


## CPU villager model geometry — 2026-12-09

- [x] Added `rustoria-renderer::villager_models` with deterministic low-poly mesh generation from `VillagerAppearance`.
- [x] Generated head, nose, robe, arms, legs, hair silhouettes, style-specific clothing details, and accessory geometry; skin/outfit/accent palettes vary by appearance metadata.
- [x] Youth/adult/elder scale and masculine/feminine/neutral hair silhouettes are distinct without hard-coded gender color assumptions.
- [x] Mesh vertex/index counts are bounded; tests cover deterministic output, valid triangle indices, finite coordinates, and style/age variation.
- [ ] The CPU mesh is not yet uploaded or drawn by the GLES renderer. World transforms, GPU buffer ownership/budgeting, animation, texture/skin assets, and on-device rendering remain pending.
- **Validation:** CI run [48378013582](https://github.com/ReMahmoud98/Rustoria/actions/runs/48378013582) passed Rust fmt/check/Clippy/tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks. APK smoke was skipped.
- Validated code head: `22c65f0079411123cde548ebf4fd46c430de81fd`.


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


## Mainline continuation addendum — 2026-12-10

- Live mainline after the renderer/UI batch: `6c0a4c069315eddf1a6525edc375441996ac2dd4`.
- Rust owns shader-program source/interface descriptors, target-outline rendering policy, HUD theme/typography, item-browser presentation strings and layout metrics, and touch pointer limits.
- Android remains responsible for native view construction, dp conversion, MotionEvent collection, EGL lifecycle, and context-bound resource names; the inspected gameplay activity contains no direct GLES API calls.
- CI run [48507384919](https://github.com/ReMahmoud98/Rustoria/actions/runs/48507384919) passed all configured Rust, Android JVM, Android instrumentation-source compilation, ARMv7/x86_64 native build, and JNI/ELF checks.
- APK packaging, emulator GLES visuals, and physical-device acceptance were not run and remain open.


## Villager dialogue and quest bridge increment — 2026-12-10
- [x] Added a bounded Rust-owned dialogue row for a registered villager: entity, profession, activity, relationship points, interaction count, quest state, marriage state, and appearance.
- [x] Exposed the dialogue row through one JNI export and the existing NativeTerrainBridge API; duplicate JNI definitions were removed.
- [x] Exposed quest offer and quest completion through NativeTerrainSession, JNI, and the Java bridge. Successful mutations advance the gameplay revision so save snapshots can observe the updated state.
- [x] CI run [48515513057](https://github.com/ReMahmoud98/Rustoria/actions/runs/48515513057) passed formatting, workspace check, Clippy, Rust tests, Android JVM tests, DocumentsProvider source compilation, ARMv7/x86_64 native builds, and JNI/ELF export verification on commit `b18ef9a0c105756faa0326cc23e569d7a3974879`.
- [ ] Android dialogue panel/view wiring, in-world villager targeting/selection, visual acceptance, and APK packaging remain separate unfinished work.

## Registry-driven creature AI and natural spawn policy — 2026-12-10

- [x] Added an immutable EntityAiDefinition to the built-in EntityRegistry, with bounded validation for notice/flee/attack distances, attack cooldown, despawn radius, spawn distance, light range, and per-thousand spawn weight.
- [x] Registered one profile for every base-game creature archetype using its existing EntityClass and SpawnGroup; no external content loader or mod system was introduced.
- [x] EntityManager now consumes registry AI parameters for registered spawns and fixed-step chase/flee/attack/despawn behavior. Save restoration reapplies the current built-in registry definition after decoding stable entity state.
- [x] Added a registry-weighted natural-spawn entry point and a GameSession adapter. The existing legacy spawn API remains available for compatibility; call-site migration to the registry-aware path is still required.
- [ ] Per-species behavior trees, ranged attacks, target selection between player/villager/creatures, biome/time spawn tables, and physical-device acceptance remain follow-up work.
- [ ] Validate the accumulated projectile and AI batches together; no CI result is claimed before the new head completes all jobs.

## Registry-driven creature AI and natural spawn policy — 2026-12-10

- [x] Added immutable EntityAiDefinition records to EntityRegistry with bounded validation for notice/flee/attack distances, cooldowns, despawn range, spawn distance, light range, and spawn weight.
- [x] Every base-game creature archetype receives a profile from its existing EntityClass and SpawnGroup; no external content or mod loader was introduced.
- [x] EntityManager consumes registry profiles for registered spawns and fixed-step chase/flee/attack/despawn behavior. Entity restore reapplies current compiled-in definitions after decoding stable save data.
- [x] Added a registry-weighted natural-spawn entry point and GameSession adapter. The previous EntityKind-based spawn method remains for compatibility; generation call-site migration is still outstanding.
- [x] Bumped the base content fingerprint schema to 13 and included AI policy fields so saved-world content identity tracks gameplay policy changes.
- [ ] Per-species behavior trees, ranged attacks, target selection among players/villagers/creatures, biome/time spawn tables, and device acceptance remain follow-up work.
- [ ] Validate the accumulated projectile and AI batches together; no CI result is claimed before the new head completes all jobs.



## Projectile action and registry-driven creature AI validation — 2026-12-10

- Code commit dc3689164941e6c5ad532e75ffaaae247f3e5a6e includes the Rust-owned throwable HUD action, selected-item projectile firing, bounded atlas-backed projectile presentation records, registry-driven creature AI profiles, registered natural-spawn policy, and content fingerprint schema 13.
- CI run [48545508555](https://github.com/ReMahmoud98/Rustoria/actions/runs/48545508555) passed Rust formatting, workspace check, Clippy, Rust tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export verification.
- APK packaging was skipped; no emulator GLES execution or physical-device visual acceptance is claimed.
- Remaining gameplay work includes call-site migration to registry-aware natural spawning, species-specific AI/ranged attacks, projectile velocity-oriented geometry, collision/impact effects, audio, and cooldown tuning.


## Species movement and natural-spawn integration increment — 2026-12-10

- Creature movement now has distinct flight steering for bat, blaze, ghast, ender dragon, and wither, plus deterministic periodic hopping for rabbit, slime, and magma cube. The behavior remains bounded by the existing entity cap and fixed-step simulation.
- NativeTerrainSession exposes a stable-key natural-spawn entry point backed by the built-in EntityRegistry. It checks chunk residency and delegates eligibility, difficulty, distance, density, and weighted chance to gameplay Rust.
- The native bridge accepts a block-light sample from its caller because the current world runtime does not yet expose authoritative block-light sampling. Automatic chunk/biome/time spawn scheduling remains unfinished.
- Regression coverage was added for flying/hopping movement and rejection of unknown archetypes or unloaded chunks. Validation is pending on the combined batch head.


## Species movement and native spawn bridge validation — 2026-12-10

- Validated code head: `e3702e891aaffc183c646bb5c3c07e48a2e7c1fa`.
- CI run [48547868233](https://github.com/ReMahmoud98/Rustoria/actions/runs/48547868233) passed Rust formatting, workspace checks, Clippy, all Rust tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks.
- Android smoke APK packaging was skipped; no emulator GLES or physical-device acceptance is claimed.
- The native spawn bridge still awaits automatic chunk/biome/time scheduling and authoritative block-light sampling.


## Projectile impact knockback increment — 2026-12-10

- Gameplay projectile collision now applies registered damage and, when the target survives, a bounded horizontal knockback and vertical lift based on the incoming projectile direction. Arrow, snowball, and egg use distinct impulse strengths; vertical-only trajectories do not synthesize a horizontal impulse.
- Added regression coverage for arrow damage, knockback direction, lift, and impact reporting.
- CI validation is pending. This does not yet implement projectile velocity-oriented geometry, distinct projectile meshes, impact particles/audio, or ranged creature attack scheduling.


## Velocity-oriented projectile presentation — 2026-12-10

- [x] Extended the bounded engine-to-renderer item feed to carry yaw and pitch alongside position and age; the record is now 36 bytes and validates finite, bounded orientation values.
- [x] Native projectile snapshots derive yaw and pitch from authoritative projectile velocity. Ordinary dropped item stacks retain zero orientation and the existing idle bob/spin behavior.
- [x] Renderer geometry rotates the existing atlas-backed item mesh in three dimensions from the supplied orientation without changing packed vertex stride, vertex count, atlas UV layout, or GPU residency ownership.
- [x] Added renderer regression coverage proving yaw/pitch change geometry without adding vertices, and native bridge coverage verifying velocity-to-angle encoding.
- [ ] Distinct arrow shaft/head geometry, dedicated fireball/splash visuals, impact particles/audio, ranged creature attack scheduling, and emulator/device GLES acceptance remain open.
- [ ] CI validation for this increment is pending.


## Follow-up audit — 2026-12-10

The mainline continuation preserved the existing renderer/JNI ownership boundaries and added several gameplay/structure increments without introducing a mod loader. Entity simulation now has additional regression coverage, while the structure placement module has moved beyond a single generic shell: it contains eight keyed original templates, rotation-aware entry/ridge orientation, bounded edit writing, and preflight validation across all affected chunks.

Important limitation: the new structure templates are currently callable through the existing stamp_structure API, but they are not yet wired into the normal NativeTerrainSession generation pipeline. Automatic region scheduling, overlap arbitration with village plans, persistent structure-stamp ledgers, loot/encounter activation, and save migration remain open. Do not describe structures as automatically generated in-game until those integration steps and their tests pass.

The latest validation checkpoint passed Rust formatting, workspace checking, Clippy, and Rust tests, plus Android JVM storage tests and DocumentsProvider source compilation. ARMv7 native compilation passed; x86_64 compilation and JNI export verification were still in progress when recorded. APK packaging and physical-device validation have not been performed.


## Structure and village content follow-up (2026-12-10)

- The built-in adventure catalogue now contains 12 deterministic structure definitions. Four new bounded stamps were added: forest shrine, coastal lighthouse, frozen observatory, and jungle ruins. Each has a distinct silhouette/feature pass and is covered by the structure-stamping test suite.
- Village stamping now selects wall, roof, and path materials from the registered biome family (Plains, Desert, Savanna, Taiga, Snowy). The deterministic village layout, 128-block region bounds, building spacing, and per-chunk staging contracts remain in place.
- Validation on code commit 4af7a287b91539e2bb84325055d6715d21335439, CI run [48565085725](https://github.com/ReMahmoud98/Rustoria/actions/runs/48565085725): formatting, workspace check, Clippy, Rust tests, Android JVM storage tests, DocumentsProvider instrumentation source compilation, ARMv7/x86_64 native builds, and JNI/ELF verification passed. APK packaging and physical-device testing were not performed.
- Important boundary remains: these templates and village chunk-stamp functions are still not connected to normal live terrain generation. No claim is made that villages or structures now spawn automatically in ordinary play. Next engineering step is a bounded region-ownership/completion ledger and a safe owner-thread integration path that prevents duplicate stamps and overlap across chunk arrival order.


## Terrain v8 continuation batch — 2026-12-10

- Starting head inspected before edits: `92dcbbd836397bafb7b5a2089559215431f84c77`.
- Added stable built-in water block ID 18 and retained all earlier block identifiers.
- Registered the water block as non-solid/non-opaque and added a deterministic original atlas texture.
- Updated player and creature collision to treat water as pass-through; content mining can clear generated water without adding an invalid inventory item.
- Promoted the terrain algorithm to v8, retaining explicit v7 selection for the previous tree and ore policies.
- Added a deterministic sea plane at Y=20, water-filled low basins, sandy basin beds, and two-block shoreline sand transitions. Tree placement is suppressed on water/shore columns.
- Added tests for water presence, shore material, v7 no-water compatibility, and negative chunk-edge determinism.
- Consolidated CI and Android visual validation are pending. Do not claim this batch validated until the new mainline workflow completes.
- Known limitations intentionally left for later batches: alpha-blended water rendering, flowing fluid simulation, swimming/buoyancy, buckets, underwater fog/audio, and structure/village site rejection for flooded locations.

- CI run `48594645241` on final formatting/catalogue-corrected commit `b4a553ca7d78d836cb2350f21b84f18bc46684a8` completed successfully: Rust formatting, workspace, Clippy, Rust tests, Android JVM/storage tests, DocumentsProvider compilation, ARMv7/x86_64 native builds, and JNI/ELF verification all passed. The Android smoke APK job was skipped by workflow configuration.
- Follow-up integration: terrain v8 structure and village site planners now reject sampled waterline/shore regions; v7 sites retain legacy suitability.


## Water movement follow-up — 2026-12-10

- The frame-driven `gameplay::tick_player` path now uses `Block::is_solid` for collision, ensuring water is non-solid in the actual player controller (not only in the lower-level world/player implementation).
- Added bounded player-AABB water occupancy detection, swimming speed, buoyancy/gravity balance, vertical drag, and swim-up input response.
- Regression tests cover water pass-through, swim impulse, and downward velocity damping.
- This is a movement foundation only. Flow simulation, transparent/blended rendering, underwater view/audio, water items, and on-device visual acceptance remain open.


## Entity spawn policy consolidation — 2026-12-10

- The compatibility `try_spawn_registered_natural` entry point now delegates to `try_spawn_natural_registered`, eliminating its duplicated fixed light/distance/25%-roll logic. Registered archetypes use their own AI spawn distances, light interval, hostility/difficulty gates, and permille weight through one policy implementation.
- Added regression coverage for the compatibility call shape with a guaranteed registered spawn weight.
- This does not yet add an automatic chunk/biome/time/light scheduler; no claim of automatic natural spawning is made.


## Consolidated CI — 2026-12-10

- [x] Consolidated CI passed on `013f85f2dc1faea25da467519ba4e6bdce496231` (run 48598046362): formatting, workspace check, Clippy, Rust tests, Android JVM tests, and ARMv7/x86_64 native ABI builds. APK smoke packaging was skipped by workflow configuration.
The CI workflow skipped Android smoke APK packaging; therefore this result does not establish on-device rendering or gameplay acceptance.


## Mainline continuation audit — 2026-12-12

The current continuation baseline was re-read from `main` at `3db9bae88a2980b3d86a7f27a804738abee3c2c1`. The detailed live worklist is in `docs/EXECUTION_PLAN_2026-12-11.md`; this entry reconciles the 2026-12-08 audit with the current implementation rather than replacing the older historical evidence.

### Existing systems confirmed in the current tree

- Rust shader contracts and active GLES linking are already in place for terrain, dropped-item, and villager programs.
- Target-outline geometry and GLES depth/line-state policy are Rust-owned.
- HUD presentation, touch gesture tracking, overlay state, inventory selection, crafting actions, and 36-slot inventory persistence already have Rust owners and JNI integration.
- Inventory drag/drop is dispatched through one Rust transaction API and is wired to Android drag events.
- World persistence, async save tickets, terrain streaming, incremental lighting, entity/villager state, and projectile foundations are present; their remaining work is integration and acceptance, not greenfield recreation.

### Current validation limitation

Recent Actions runs reached the Rust formatting step but stopped on formatting differences in the separately maintained industry/energy files. One run also identified an engine public-export ordering issue, which was corrected in the latest mainline code. Android JVM tests and ARMv7/x86_64 native ABI/JNI checks have passed in recent runs, but the latest 36-slot/drag batch has not yet completed the full Rust format/check/Clippy/test gate. No complete green result is claimed here.

The CI workflow checks formatting for all Rust source files except `crates/industry/**` and `crates/engine/src/industry_runtime.rs`. Workspace compilation and workspace tests still include every crate. Clippy runs across all active packages except the protected `rustoria-industry` package, with `--no-deps` so that path dependencies do not re-enter Clippy's lint set; workspace check and tests still compile and exercise the excluded package. This is an explicit scope boundary, not a claim that the excluded files pass formatting or Clippy.

### Scope and next steps

- Do not modify the protected industry/energy source paths.
- Do not rebuild the renderer contracts, target outline, touch policy, HUD, 36-slot inventory, or drag transaction APIs.
- First verify the revised validation gate; then complete drag lifecycle and responsive HUD/pause presentation, connect the existing save worker to the world lifecycle, and continue the detailed batch order in the execution plan.
- APK packaging, emulator GLES execution, and physical-device acceptance remain unverified unless a later run explicitly records them.
