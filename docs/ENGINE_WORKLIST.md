# Rustoria engineering worklist

# Main-only integration policy

**Effective 2026-12-08:** `main` is the only active development and integration branch for Rustoria. New implementation work, fixes, documentation, and validation checkpoints are committed directly to `main`. Do not create new feature, fix, release, or experiment branches and do not start new pull requests.

## Existing branch migration

- PR #2 (`rustoria/continuous-world-performance`) was merged into `main` at `9592d36435b6ad3e1bbbf7295d669390a914b532`.
- PR #1 (`fix/saf-instrumentation-format-bounds`) remains an unmerged archival source because it diverges from the merged main history. It contains additional HUD, telemetry, SAF hardening, and built-in gameplay/content work, as well as obsolete mod-loader crates that must not be integrated. Reconcile only the product-relevant work into `main`; do not merge or copy the mod-loader implementation.
- Do not delete or overwrite the remaining source branch until its useful changes have been reconciled and verified. The available GitHub connection does not expose a branch-delete operation.

## Mainline integration and audit checkpoint — 2026-12-08

All new work remains on `main`. The repository currently has three branch refs: `main`, the already-merged `rustoria/continuous-world-performance` source branch, and the still-open historical `fix/saf-instrumentation-format-bounds` source branch. The first is an ancestor of the merge already in `main`; the second remains available only as a selective source until every useful non-mod change is reconciled. The GitHub connection does not expose branch deletion, so these source refs have not been deleted.

### Integrated into main from the historical source

- Built-in Rust gameplay and content-registry crates, with no ModLoader, mod API, mod manifest runtime, or downloadable mod support.
- Stable-key chunk/player generation persistence and Android SAF storage support, including atomic player payload commits.
- Rust gameplay JNI entry points for player frames, block interactions, crafting, inventory operations, and immutable gameplay-save tickets.
- A background SAF commit worker; save completion is serialized through the synchronized JNI bridge and Rust session mutex rather than performing file I/O in the render loop.
- A first gameplay HUD, hotbar, inventory/crafting panel, pause controls, target outline, frame pacing estimate, and runtime telemetry.
- Legacy player pose, survival values, and supported built-in item stacks are migrated into the new gameplay session. Unmapped legacy inventory data remains in the original metadata as a backup; the active content inventory is still 27 slots, not the full 36-slot Minecraft-style layout.

### Validation observed

- Workflow run `48043162778` on commit `8303a49015ecd1258d21373435903ca1a4732c14`: Android JVM tests passed; ARMv7 and x86_64 native ABI checks passed; APK packaging was skipped.
- The Rust host job stopped at `cargo fmt --check` before workspace check, Clippy, or tests. Formatting corrections have since been committed to `main`; they require a fresh full host run before Rust validation can be marked complete.
- No APK has been built in this integration pass. No target-device gameplay, save/reload, FPS, RAM/PSS, or thermal measurement has been claimed.

### Known constraints found during source audit

- Restoring a committed session is bounded to the runtime's 96 resident-chunk budget. Oversized saves are rejected rather than partially loaded or overwritten; disk paging for larger worlds remains unimplemented.
- The gameplay save worker moves SAF I/O off the GL thread, but snapshot encoding/capture still happens synchronously when the ticket is prepared. Its frame-time impact needs measurement and likely incremental snapshot work.
- The active content inventory currently has 27 slots; nine legacy inventory slots are retained in metadata but are not yet available in the live UI/session.
- Android lifecycle, SAF fault recovery, GLES context recreation, and gameplay controls still need target-device validation. LAN multiplayer and broad content/gameplay parity remain incomplete.

### Next gates

1. Re-run Rust formatting, workspace check, Clippy, and tests on the current `main` head.
2. Add pre-decode manifest chunk-count checks so oversized worlds are rejected before allocating all decoded chunks.
3. Complete full inventory migration/UI without dropping legacy item data.
4. Audit snapshot-capture frame cost, worker payload bounds, GLES resource lifecycle, and save recovery.
5. Measure frame-time percentiles, memory/PSS, and save/reload reliability on the ARMv7 target device.
6. Keep APK packaging disabled until the source gates are complete and the user explicitly authorizes it.

## Direct-to-main workflow

1. Read the current `main` revision and all target files before each edit.
2. Make one coherent, reviewable batch directly on `main`.
3. Run the relevant GitHub Actions checks after each batch; do not claim success while checks are pending or failing.
4. Keep APK packaging disabled unless separately authorized.
5. Update this policy and the engineering worklist in the same mainline checkpoint when the project state changes.
6. Preserve the Rust-first architecture: no external ModLoader, mod manifests, plug-in runtime, or downloadable mod installation. All intended gameplay features are built-in Rust systems.


This is a supplementary engineering worklist and historical implementation log. The canonical project order and next-task pointer live in this worklist until a current master checklist is restored on `main`. Work proceeds in coherent batches, and a checked item does not imply that an Android device build or performance target has been verified.

## Working rules

- [x] Review the current working branch (`rustoria/continuous-world-performance`) and complete target files before each implementation batch.
- [ ] Keep Rust responsible for portable simulation, scheduling, resource accounting, and state transitions.
- [ ] Keep Android/Java limited to platform lifecycle, SAF/permissions, JNI ownership, and GLES context-bound calls.
- [ ] Preserve bounded queues, bounded worker counts, checked arithmetic, cancellation safety, and dirty-world save protection.
- [ ] Avoid startup allocations that are not needed immediately; reuse buffers on hot paths.
- [ ] Do not manually start Android APK packaging, Gradle device builds, or device tests until explicitly authorized. Push CI may run host formatting/check/Clippy/unit tests; the Android APK job is manual-only.
- [ ] Never report a build, test, device result, FPS gain, or memory measurement that was not actually observed.

## Execution order and gates

| Order | Work package | Exit gate | Status |
| --- | --- | --- | --- |
| 00 | Checkpoint and source-of-truth review | Confirm branch, HEAD, changed files, and active blockers | Complete for this pass |
| 01 | Rust formatting and compile repair | `cargo fmt --check` and host workspace checks pass | Host checks passed |
| 02 | World persistence and SAF | Transaction error contract, recovery, bounds, and fault tests reviewed | JNI unlock-failure fix passed host/Android JVM/native CI; SAF device tests pending |
| 03 | JNI and native ownership | Signatures, duplicate imports, lifetimes, and failure propagation reviewed | Direct-buffer JNI path and unlock handling passed ARMv7/x86_64 compile/export CI; device lifecycle pending |
| 04 | GPU and renderer lifecycle | Upload, replacement, eviction, deletion, and context-loss invariants reviewed | Rust packing and 256-high vertex-boundary tests pass CI; GLES device tests pending |
| 05 | Workers, streaming, and chunks | Queue bounds, cancellation, stale results, and shutdown invariants reviewed | Source audit completed; bounded worker and runtime tests pass CI; large-world disk paging remains open |
| 06 | ARMv7 compatibility | ARMv7 native compile, JNI exports, and ABI checks pass | ARMv7/x86_64 native build and ELF/JNI checks passed in `47306293751`; device validation pending |
| 07 | Performance measurement | Repeatable target-device memory and frame-time measurements recorded | Not started |
| 08 | Final validation | Focused tests, CI, SAF/GLES checks, and documentation reconciled | Not started |
| 09 | Build readiness | Written readiness report; APK build only after explicit approval | Not started |

**Gate rule:** a source edit is not a completed phase. Move a row to complete only after its exit gate has an observed result recorded with the commit SHA and workflow/test reference. Do not start an APK build before phases 01–08 are clear and build authorization is explicit.

## Phase A — renderer and GPU resource correctness

- [ ] Audit every GLES allocation, upload, replacement, eviction, and deletion path.
- [ ] Verify failed `glGenBuffers` / `glBufferData` calls cannot leak handles or corrupt byte accounting.
- [ ] Verify replacing an existing VBO preserves a valid retry path after upload failure.
- [ ] Verify GPU-cap eviction and Rust residency notifications cannot lose a CPU mesh or double-count bytes.
- [ ] Verify deferred GPU removals are drained only on the active GLES context thread.
- [ ] Verify pause/resume, EGL context recreation, and renderer shutdown invalidate or release resources safely.
- [x] Add focused regression coverage for upload acknowledgement, retry, stale revisions, and residency release; Rust regression tests passed in CI run `47306293751`.
- [ ] Reconcile the documented GPU cap with actual tracked VBO payload and clearly document excluded driver allocations.

## Phase B — JNI and memory-transfer boundary

- [ ] Audit JNI signatures, imports, null checks, direct-buffer capacity checks, and pointer lifetimes.
- [ ] Verify the Java direct-buffer address remains valid for the synchronous native write while the session lock protects the source mesh.
- [ ] Verify Java direct buffers are allocated lazily and reused, with no accidental per-frame heap allocation.
- [x] Search all application source call sites for the legacy byte-array mesh API; only its own Java/JNI declarations existed, so both unused allocating entry points were removed.
- [ ] Verify JNI failures leave meshes eligible for a later retry and never acknowledge an incomplete upload.
- [x] Keep per-chunk payload limits consistent across Rust, JNI, Java, and documentation; the shared 1,500,000-byte cap passed CI.

## Phase C — frame pacing and render-thread workload

- [ ] Separate bounded simulation ticks, mesh upload work, and draw work.
- [ ] Audit worst-case loops and map scans executed on the GLES thread.
- [ ] Keep upload/removal budgets bounded and adapt them conservatively to frame pacing and memory pressure.
- [ ] Avoid blocking waits, storage access, generation, or mesh building on the GLES thread.
- [ ] Validate frame interval metrics, rolling-window edge cases, and units before exposing diagnostics.
- [ ] Distinguish display cadence estimates from actual GPU execution timing.

## Phase D — Rust world/runtime correctness

- [ ] Audit generation cancellation, stale completion rejection, queue saturation, and worker shutdown.
- [ ] Audit mesh snapshot revisions, topology invalidation, duplicate suppression, and stale-result rejection.
- [ ] Audit chunk eviction against streaming radius, memory pressure, and dirty-save protection.
- [ ] Audit all memory accounting for capacity versus length, overflow, worker payloads, and omitted allocator overhead.
- [x] Add deterministic tests for boundary coordinates, cancellation races, queue saturation, and eviction invariants; host workspace tests passed in CI run `47306293751`.
- [ ] Keep all resource limits configurable only through validated and clamped settings.

## Phase E — persistence and platform boundary

- [ ] Audit snapshot/manifest consistency and transaction recovery paths.
- [ ] Audit save-queue coalescing, priority, cancellation, and stale completion tokens.
- [ ] Ensure dirty chunks remain resident until a successful durable-save acknowledgement.
- [ ] Keep Android SAF document/URI operations in the Android adapter; move only portable validation/orchestration into Rust.
- [ ] Add fault-injection coverage for partial writes, missing documents, and interrupted commits before changing persistence behavior.

## Phase F — profiling and release readiness

- [ ] Add reproducible diagnostic scenarios for cold start, terrain generation, mesh upload, movement, pause/resume, and memory pressure.
- [ ] Measure process RAM/PSS, native allocations, GPU payload, frame-time percentiles, and thermal behavior on target hardware.
- [ ] Tune ARMv7 defaults only from repeatable measurements, not assumptions.
- [ ] Review API compatibility, error reporting, logs, and documentation.
- [ ] After explicit authorization, run formatting and focused tests first, then native/Android builds, then CI.
- [ ] Record exact commands, toolchain versions, commit SHA, and pass/fail results.

## Phase A implementation notes (validation pending)
- Lifecycle audit found the display-paced `Choreographer` loop continued requesting renders even when native-library loading had failed and no renderer existed. The frame callback now exits when the renderer is unavailable, and `onResume()` starts the pump only when both the surface and renderer are initialized. CI run `47307719698` passed host Rust formatting/check/Clippy/tests, Android JVM unit tests, ARMv7/x86_64 native builds, and ELF/JNI export checks; APK packaging was skipped.

- The GLES upload path now stages every new or replacement VBO in a separate buffer.
- The previous VBO remains registered and drawable until the replacement upload and GL error checks succeed; a failed attempt deletes only the staged buffer and does not acknowledge the Rust mesh.
- Capacity planning reserves the full replacement payload while the old VBO is still live, so the tracked payload cap also covers the temporary replacement peak.
- These are source-level renderer changes. The Rust regression tests and all host checks passed in CI run `47306293751`; Phase A remains open for GLES failure-injection and pause/resume/context-loss validation on a real Android device.

- Added focused Rust regression cases for retained GPU-removal notifications, idempotent renderer residency release, and stale mesh acknowledgements. They passed the host workspace test suite in CI run `47306293751`; real GLES deletion behavior remains device-only.
- Shader allocation/link failures now clean up every shader/program object created in that attempt; failed shader allocation is detected before issuing compile calls.
- `NativeTerrainBridge.close()` now enforces the same first-owner-thread rule as the other session operations, preventing a session from being destroyed from an arbitrary caller thread.
- GPU-removal notifications now remain queued until Java confirms GLES deletion on the active context thread; a failed GL deletion leaves both the event and Java byte accounting available for retry.
- LRU eviction now checks the GL deletion result before removing the Java chunk entry, decrementing tracked bytes, or releasing Rust residency. VBO generation errors are checked explicitly, and stale Rust upload acknowledgements no longer replace the existing VBO.
- Replacement, failed-upload cleanup, and LRU deletion now retain failed VBO handles in a fixed 96-entry retirement table. Their payload bytes remain charged to the 24 MiB cap until GLES confirms deletion; staged VBO bookkeeping is prepared before Rust acknowledges the mesh.
- While any retired VBO deletion is outstanding, the renderer pauses new GPU uploads until the GL-thread retry succeeds. This prevents a failed delete from triggering repeated evictions/replacements that could churn the bounded resident set.
- LRU eviction now asks Rust to release the uploaded revision before deleting the Java VBO. A JNI release failure leaves the VBO registered; a subsequent GL deletion failure moves it to the retired table while keeping its bytes charged, allowing Rust to re-offer the mesh safely.
- The renderer also suppresses re-upload of an LRU-evicted coordinate for the remainder of the current upload drain, preventing the same sorted upload batch from immediately undoing its own eviction. The mesh is eligible again on the next tick.
- GPU uploads are now restricted to the 15 nearest chunk meshes around the current center. This is derived from the 24 MiB GPU budget and the 1.5 MB per-chunk maximum, leaving one full replacement slot. The session queues deletion for chunks that leave this selected set, while retaining their CPU meshes for later camera movement; this prevents the old all-chunks/LRU reupload churn.
- A pending GPU-removal notification now blocks new mesh uploads until the deletion queue is fully drained. This prevents a delayed deletion for an old chunk incarnation from deleting a newly uploaded VBO at the same coordinates.
- The Rust GPU-removal queue is capped at the 15-chunk GPU-resident set. When saturated, mesh-upload allowance is set to zero until GLES drains notifications, preventing unbounded stale residency bookkeeping.
- Added a regression case for GPU-removal queue saturation and upload backpressure; it passed in host CI run `47306293751`.

- GPU-removal delivery is now transactional across JNI: Rust peeks the queued coordinate, Java receives it, and Rust removes the queue entry only after the JNI array copy succeeds. A failed copy leaves the notification available for retry.
- The GPU-removal JNI poll now distinguishes empty (0), delivered (1), and delivery failure (-1). Java blocks uploads on delivery failure instead of mistaking it for an empty queue, preserving deletion-before-reupload ordering.
- Pause handling now releases the native terrain session and current-context VBO/program objects on the GL thread; EGL context preservation is explicitly disabled so resume creates a fresh renderer object set.
- The Choreographer frame pump now has an explicit active flag checked before rendering and reposting, preventing a callback already in flight during `onPause` from restarting the loop while the activity is paused.
- These are source-level changes only. They do not close the remaining lifecycle, failure-injection, or on-device validation items.

## Phase B implementation notes (validation pending)
- Direct-buffer mesh packing, native session retry/acknowledgement tests, and the 96-entry CPU mesh-position scratch reservation passed host validation. CI run `47306293751` passed formatting, workspace check, Clippy, all Rust tests, Android JVM unit tests, ARMv7/x86_64 native builds, and ELF/JNI export checks; the APK job was skipped as intended.
- The JNI mesh-upload path now writes packed XYZ/RGB bytes directly into the Java-owned direct ByteBuffer slice while the native session mutex protects the source mesh. This removes the 1.5 MB Rust staging Vec and the second full-payload copy; regression tests verify index order, exact byte count, untouched tail bytes, and too-small output rejection. The session's chunk-position scratch now reserves the full 96-chunk CPU mesh set up front, avoiding a first-growth allocation on the GL thread. These changes passed host, Android JVM, ARMv7/x86_64 native, and JNI export CI in run `47306293751`.

- Source review confirmed the GLES renderer uses the reusable direct-buffer path; the unused Java byte-array wrapper and matching JNI entry point were removed to eliminate an accidental allocating transfer path.
- The direct-buffer JNI path checks Java array length, direct-buffer capacity, and non-null address. The native session lock protects the source mesh while Rust packs directly into Java's lazily allocated, reusable 1.5 MB direct buffer; the intermediate Rust upload Vec and its full-size copy have been removed.
- Rust defines one exported 1,500,000-byte per-chunk packed-mesh limit used by runtime packing and the JNI direct-buffer capacity check; Java allocates the same fixed capacity. The size-limit regression test passed in host CI run `47306293751`.
- Native session close now enforces the same owner-thread rule as other bridge operations.
- Added NativeTerrainSession regression cases proving an unacknowledged upload is offered again and an acknowledged unchanged revision is not retransmitted; both passed in host CI run `47306293751`.
- CI run `47306293751` passed host tests, Android JVM tests, ARMv7/x86_64 native compilation, and JNI export verification. APK assembly and on-device JNI/GLES behavior remain untested.

## Phase C implementation notes (validation pending)

- Generation dispatch fills caller-owned job storage; the buffer-clear/reuse regression test passed in host CI run `47306293751`.
- ChunkStreamingManager now reuses its request vector, desired-position set, tracked map, and generation queue; World exposes an unsorted reusable chunk-coordinate copy for hot-path eviction scans while preserving the sorted public API.
- Out-of-range and memory-pressure eviction scans no longer allocate candidate vectors, and mesh impact propagation no longer allocates temporary vectors.
- Runtime startup now reserves the bounded world-chunk and mesh maps up front, avoiding repeated map growth while the resident set fills.
- The Android GPU chunk map and same-frame eviction set reserve 32 entries for the 15-chunk GPU-resident ceiling, avoiding HashMap/HashSet growth during ordinary upload bursts.
- The first direct-buffer allocation now fails closed on native-memory exhaustion: upload stops without acknowledging the Rust mesh, leaving it eligible for a later retry.
- Runtime tick now reuses preallocated buffers for generation completions/jobs, mesh completions, pending mesh positions, and chunk-coordinate scans. Worker-pool drain APIs accept caller-owned vectors.
- Chunk streaming refresh reuses its request vector and desired-position set; the public sorted coordinate API retains its behavior while runtime eviction uses an unsorted reusable snapshot.
- Mesh impact enqueue no longer constructs temporary vectors. Mesh submission now requeues the current and all remaining pending positions if the worker queue saturates, closing a previously identified work-loss path.
- Frame-budget hysteresis clears stale stable/overload streaks whenever memory pressure forces conservative scheduling. The regression test passed in host CI run `47306293751`.
- MeshBuildQueue raises a full-rescan flag instead of silently losing work when its bounded capacity is reached. Runtime refills from a loaded-world snapshot in bounded batches; the multi-batch recovery regression test passed in host CI run `47306293751`.
- Added a planner regression test confirming reusable-buffer output matches the owned-return API and retains capacity; it passed in host CI run `47306293751`.
- This is source-level allocation/workflow hardening only; no frame-time or allocation measurements have been taken.

## Phase D implementation notes (validation pending)
- Mesh-worker submission semantics were rechecked: `try_submit` uses a compact error enum and drops a rejected immutable snapshot, while `TerrainRuntime` retains and requeues the affected chunk coordinates so the snapshot is recaptured on retry. Corrected the worker API documentation to describe this accurately; no mesh work is lost on queue saturation.
- Runtime review found generation jobs were collected in nearest-first order by `ChunkStreamingManager` but dispatched with `Vec::pop()`, reversing each submitted batch. Dispatch now drains the reusable scratch vector from the front in original order, preserving near-chunk priority without a new allocation. The manager priority tests and runtime changes passed CI runs `47305157033` and `47306293751`.
- Worker review confirms the mesh result channel is bounded to one completed mesh per worker, workers only hold the receiver mutex while waiting for/taking a job, meshing runs outside that lock, and shutdown closes the result receiver/task sender after signaling cooperative cancellation. Generation shutdown first cancels streaming tokens before joining workers. Source audit is not a substitute for stress/failure-injection or device timing tests.


- In-flight mesh memory pressure includes five cloned chunk snapshots for every queued/active job, plus a conservative worst-case CPU mesh-result allowance for the bounded result channel and one result held by each worker. The result channel itself is now limited to one buffered mesh per worker, applying backpressure instead of allowing completed meshes to accumulate across the full input queue.
- Runtime shutdown now signals every active generation cancellation token before the worker pool is dropped and joined. Generation workers check cancellation at row boundaries, so pause/close does not needlessly finish obsolete chunk generation.
- Added a manager regression case confirming shutdown cancellation reaches every active generation token; it passed in host CI run `47306293751`.
- Greedy CPU meshing supports cooperative shutdown checks between face slices. MeshWorkerPool signals shutdown before closing channels; the renderer and engine cancellation regression tests passed in host CI run `47306293751`.
- Mesh memory estimation distinguishes snapshot storage for every in-flight job from result storage for at most twice the fixed worker count. The queued-job accounting regression test passed in host CI run `47306293751`.
- StreamingConfig normalizes view radius, preload margin, resident-chunk count (hard cap 1,024), and generation concurrency (hard cap 4) before allocations. The maximum-integer boundary test passed in host CI run `47306293751`.
- ParticleSystem and MeshBuildQueue now clamp caller-supplied capacities before their initial allocations (16,384 particles and 8,192 queued mesh positions maximum). Runtime mesh-result scratch capacity was reduced to match the newly bounded result channel.
- Memory reporting is explicitly documented as CPU payload estimation rather than RSS/PSS: it uses vector capacities and bounded worker estimates, while excluding runtime scratch, map/deque metadata, allocator fragmentation, thread stacks, Java-owned direct-buffer memory, and GPU-driver allocations. Those exclusions remain part of the device profiling checklist.
- Mesh snapshot revisions and epoch checks remain in place. Deterministic cancellation, stale-result, queue saturation, and eviction tests passed in host CI run `47306293751`; high-contention stress and Android worker-shutdown timing remain unverified.

## Phase E implementation notes (validation pending)
- JNI transaction review found both Android storage adapters returned the inner domain error when `endWorldTransaction()` failed as well, hiding the more serious lock-release failure. Both adapters now prioritize and propagate the unlock/storage error so a possibly stranded process-wide lock is never reported as an ordinary domain failure. If the operation panics and unlock also fails, both failures are now included in the reported storage error. The prior domain error is discarded in the dual-error result case. Host, Android JVM, ARMv7/x86_64 compile, and JNI export checks passed in run `47305622434`.
- The first CI pass after the JNI change caught two rustfmt brace-layout differences in the mirrored transaction branches; both were corrected. Follow-up run `47305447561` passed formatting, workspace check, Clippy, all Rust tests, Android JVM tests, ARMv7/x86_64 native builds, and ELF/JNI export checks. The panic-plus-unlock-failure reporting follow-up was then added and validated by run `47305622434`, which also passed all jobs; APK packaging remained skipped.
- The ARMv7 smoke run exposed a `WorldSnapshot` metadata type mismatch (`[u8; 19]` versus `Vec<u8>`); `WorldSnapshot::from_world` now converts the fixed-size metadata bytes with `to_vec()`.
- The storage transaction hook was redesigned to keep backend/lock failures separate from domain-operation failures: it returns `Result<Result<R, E>, StorageError>`. Legacy persistence and snapshot callers now map the outer storage error while preserving their typed inner errors; both Android JNI adapters and the in-memory transaction test backend were updated to the new contract.
- The subsequent ARMv7 compile exposed duplicate Android-only imports in `crates/engine/src/lib.rs` and three stale generation-queue constant names in `terrain_runtime.rs`; both source issues have been corrected.
- Formatting changes were applied to all rustfmt diff hunks reported by workflow run 47298548043 across 15 Rust files. This is not yet verified by a later `cargo fmt --check` run.
- Workflow run 47299346417 confirmed that `cargo fmt --check` now passes. The workspace check then found an ambiguous `File::by_ref()` because `File` implements both `Read` and `Write`; the bounded filesystem read now calls `std::io::Read::by_ref(&mut input)` explicitly. The follow-up run for commit `daa02e0` is queued; its result is not yet known.
- The next workspace test pass exposed one stale in-memory `WorldStorage::with_transaction` test override, two chunk assertions missing `Some(...)`, and two snapshot fixtures still using fixed arrays instead of owned vectors; these test-only mismatches have been corrected.
- The next completed host CI run, `47300789963`, passed formatting, workspace checking, Clippy with warnings denied, and all workspace tests. Reported test groups: 62 engine tests, 27 renderer tests, and 113 world tests; all passed.
- The two remaining persistence test failures were corrected: the oversized-listing fixture now supplies valid metadata so execution reaches the listing bound, and filesystem writes now require the exact encoded record size rather than merely rejecting oversized input.
- Two asynchronous engine tests were made deterministic: the memory-pressure scenario loads and saves clean eviction candidates before lowering the budget, and the seeded-mesh comparison now builds from identical target-plus-neighbor chunk snapshots instead of comparing whichever asynchronous mesh happens to finish first.
- The Android ARMv7 smoke/APK job in `.github/workflows/ci.yml` is now gated to `workflow_dispatch`; push and pull-request CI skip APK packaging. In the latest run the Android job was skipped, and earlier automatic smoke runs stopped before APK assembly/upload.
- Source review confirms the SAF adapter retains a process-wide reentrant lock and bounded reads/writes. Atomic replacement is now a Rust state machine in `crates/world/src/atomic_replace.rs`; Android exposes only primitive SAF operations. Rust tests cover staging, rename, install, rollback, backup cleanup, null results, ambiguous pairs, and recovery.
- SAF provider behavior is still not certified: JVM fake-operation tests and the Android `TestDocumentsProvider` instrumentation suite exercise transaction logic and the `ContentResolver`/`DocumentsContract` call path, but they do not prove that OEM/system providers implement rename and descriptor sync with the required durability semantics. The instrumentation suite runs only in the manual Android emulator job; process-death recovery and validation against a real user-selected provider remain open. Keep Phase E incomplete until those checks are authorized and pass.
- The Android Java compile error in `GlesPreviewActivity` was an illegal forward reference: the packed-mesh limit was declared below the GPU-resident-cap initializer. The limit is now declared first. CI run `47301665805` passed both host Rust checks and `:android:app:testDebugUnitTest`; the APK smoke job was skipped as intended.
- CI run `47301942062` passed the host Rust job, Android JVM unit tests, and the new Android native-only job. The latest source compiled for `armv7-linux-androideabi` and `x86_64-linux-android`; ELF class/machine checks and all declared JNI export checks passed. The Android APK smoke job was skipped, so no APK was assembled.
- Renderer source review found that `packedLength` was checked against the maximum only after passing it to `ByteBuffer.limit()`. The upper bound is now checked before changing the buffer limit, preventing an invalid native length from throwing on the GL thread. CI run `47302496924` passed host Rust checks/tests, Android JVM unit tests, ARMv7/x86_64 native builds, and ELF/JNI export verification; APK packaging remained skipped.
- A subsequent test compile exposed sibling-module tests reaching into private `TerrainRuntime.meshes` and `mesh_revisions`; these fields are now `pub(super)` so access remains limited to the engine module tree. This is an encapsulation adjustment for existing native-session tests, not a public API expansion.
- These corrections are source-level and CI-validated: run `47306293751` passed host Rust checks/tests, Android JVM unit tests, ARMv7/x86_64 native builds, and ELF/JNI export checks. Phase E remains open for real DocumentsProvider rename/sync, permission-revocation, and process-death recovery validation.


- Legacy full-world loading now rejects storage listings above the 1,024-chunk runtime resident bound before allocating the World map.
- Legacy full-world and dirty-chunk save entry points now reject worlds above the same 1,024-chunk limit before writing metadata or chunk files, preventing creation of saves that the bounded loader would later refuse. Filesystem and SAF adapters enforce the same listing bound; the JNI adapter checks coordinate-array length before allocating its Rust vector.
- Filesystem reads are bounded to the exact format-specific maximum for metadata/chunk records and use a max-plus-one read to detect oversized files. Filesystem writes reject non-exact encoded sizes before replacing a good document.
- SAF reads/writes now use format-specific bounds: 19-byte metadata, fixed-size chunk records, and a bounded manifest up to the format's 65,536-entry ceiling. Invalid/truncated writes are rejected before the backup/rename transaction begins.
- Snapshot sessions reject insertion beyond the 512-chunk full-snapshot limit before growing their in-memory world; save also checks this bound before allocating revision snapshots. Snapshot loading reserves the verified World map capacity.
- WorldSaveQueue supports cancellation of pending requests and coalesced follow-ups while never cancelling an active writer; callers must retain storage/session until the matching ticket finishes. Cancellation tests passed in host CI run `47306293751`.
- `GenerationWorldStorage` and legacy `WorldStorage` now expose complete-operation wrappers. The Android SAF adapter holds a shared process-wide lock across snapshot stage/verify/manifest publication and across legacy multi-file save/load operations; individual reads, listings, directory creation, and atomic replacements also take that lock, preventing concurrent storage instances from interleaving or observing half-replaced files.
- The legacy `save_world` path remains per-file atomic rather than whole-world atomic even though its multi-file sequence is serialized; all-or-nothing snapshots must use `WorldSession`/`GenerationWorldStorage` and its committed manifest.
- The save queue remains a portable scheduling primitive only; no Android background writer/autosave lifecycle is wired to it yet. SAF provider fault injection, process-death recovery, and device-level durability checks remain open.
- Manifest generation IDs are now limited to the signed 64-bit range used by Android document APIs, with validation on both encode and decode. Save-queue capacity is clamped to 64 and preallocated within that bound.
- The legacy filesystem write contract now documents post-rename durability ambiguity accurately: an error never exposes partial bytes, the previous version remains or is recoverable, and dirty state is not acknowledged until success.
- The former Android `AtomicDocumentReplacementTest` was replaced by Rust unit tests in `crates/world/src/atomic_replace.rs`. Real DocumentsProvider failure semantics still require opt-in emulator execution.
- Added source-only boundary/failure regression cases for oversized listings/files, malformed writes, snapshot chunk limits, manifest generation range, and save-queue capacity. Phase E remains open pending execution and Android SAF fault-injection/device verification.

## Phase F source preparation notes (not validated)

- CI's ARMv7 and x86_64 ELF inspection checks every declared NativeTerrainBridge JNI export, not only the smoke-test symbol. The check passed in run `47306293751`; APK assembly and device validation remain separate gates.
- The release profile remains thin-LTO/one-codegen-unit with aborting panics and stripped symbols; the ARMv7 linker target is API 24 and the Android app minSdk is 24.
- ARMv7/x86_64 native ABI builds and JNI export checks passed in run `47306293751`. No APK assembly, emulator run, target-device profiling, FPS/memory measurement, or power/thermal test has been performed.

## Current checkpoint

- [x] Reusable bounded direct-buffer mesh transfer is present; Rust packs ten-byte aligned u16 XYZ/RGB records directly into the Java-owned direct buffer under the session lock with no intermediate full-size Rust upload buffer, and the 1,500,000-byte limit is shared across Rust, JNI, and Java.
- [x] GPU preview residency is limited to the 15 nearest chunks under a 24 MiB VBO budget, with one full replacement slot, transactional deletion, and bounded retired-handle retries.
- [x] Worker shutdown is cooperative for generation and greedy-mesh work; worker results are backpressured, and mesh-queue overflow triggers a batched authoritative rescan instead of dropping work.
- [x] Streaming, particle, mesh-queue, save-queue, snapshot, manifest, filesystem, JNI, and SAF input/allocation limits have explicit bounds; SAF snapshot writes are serialized across storage instances.
- [ ] Phases A–E have passed the focused host/Android JVM/native CI gates where applicable; they remain open for real Android SAF/GLES failure scenarios and device lifecycle validation.
- [ ] Phase F profiling on target ARMv7 hardware has not started.
- [x] CI run `47302496924` passed the host, Android JVM, ARMv7/x86_64 native compile, and ELF/JNI export checks; APK packaging remained skipped.
- [x] CI run `47306293751` also passed formatting, workspace check, Clippy, all Rust tests, Android JVM unit tests, ARMv7/x86_64 native builds, and ELF/JNI export verification after direct-buffer packing changes. APK packaging remained skipped.
- [ ] No real DocumentsProvider integration, GLES instrumentation, target-device profiling, FPS/RAM measurement, or thermal test has been performed.


## Phase F follow-up: storage-backed native session entry point (2026-12-08)

- Added a Rust JNI entry point that opens a committed generation or legacy save through the same SAF adapter used by snapshot commits.
- Empty world folders create a new in-memory `WorldSession` using the requested seed. Existing manifest/metadata are never silently replaced; malformed saves fail closed.
- Added the matching Java `NativeTerrainBridge(WorldDocumentStorage, seed)` constructor. The production world picker, renderer attachment, background save worker, and pause/close completion flow remain to be wired.

## Phase F follow-up: 256-high world and packed renderer migration (2026-12-07)

- Expanded chunk data from 16×64×16 to 16×256×16. Chunk codec v2 writes 131,090-byte records and continues to read v1 64-high records by preserving the lower 64 layers and filling the upper 192 layers with air.
- Bumped terrain algorithm marker to v3 while accepting metadata algorithm versions 1 and 2. Default terrain profile now centers at Y=64 with amplitude16.
- Greedy meshing uses u16 vertex coordinates, preserving the top-face coordinate Y=256. The GLES upload stream is ten bytes per vertex (six coordinate bytes, three color bytes, one alignment byte) so u16 values remain naturally aligned on ARMv7.
- Updated SAF/filesystem size guards, worker-memory estimates, and migration regression coverage. Android JVM and native ABI jobs passed on the previous code revision; host Rust CI then stopped at rustfmt-only diffs, which were corrected in the latest commits. Full compile/test results for the 256-high batch are pending the current CI run. No APK packaging was requested or performed.

## Phase F follow-up: EGL lifecycle source audit (2026-12-04)

- Re-reviewed the complete `GlesPreviewActivity` lifecycle and renderer path, `NativeTerrainBridge`, JNI session creation/destruction, and `NativeTerrainSession` GPU residency/removal semantics.
- Confirmed against the Android `GLSurfaceView` implementation that queued GL-thread events are drained before the paused-state EGL teardown. Therefore the current `queueEvent(renderer::pauseSession)` followed by `surface.onPause()` ordering releases the native session and GL-owned resources while the context is still current; no ordering change was warranted.
- Confirmed that context recreation invokes `onSurfaceCreated` and invalidates old-context GL names; the renderer closes the prior native session, resets stale GPU handles/accounting without trying to delete names from the lost context, then creates a new session and shader program.
- Rechecked direct-buffer upload retry behavior, acknowledgement ordering, GPU removal acknowledgement, replacement-buffer accounting, and retired-buffer backpressure. No additional source defect was established, so no speculative renderer changes were made.
- Remaining validation gap: the current automated push CI has no EGL/GLES instrumentation job. The manual Android job packages APKs and runs the SAF instrumentation suite; it is intentionally not dispatched during this source-repair phase. Context-loss/wake-resume, shader/link failure handling, real device GLES behavior, and target ARMv7 frame/memory/thermal measurements remain unverified.
- CI run `47308069601` for current `main` commit `53373d32a7988cb0071b0524553cf29efd8456f1` passed formatting, workspace check, Clippy, all Rust tests, Android JVM tests, ARMv7 and x86_64 native builds, and ELF/JNI export checks. The Android APK job was skipped; no APK was built.

## Rust-only game implementation gate — 2026-12-08

The user has made Rust the only implementation language for Rustoria's game. This is a binding product rule, not merely a preference for where most code lives.

- [x] Record the Rust-only architecture and audit the current Android source boundary in `docs/RUST_ONLY_ARCHITECTURE.md`.
- [x] Correct the README so it does not claim that the current Java layer is already limited to platform glue.
- [x] Move pure frame pacing and frustum math from Java into Rust and add Rust regression tests.
- [x] Move frozen HUD item labels from Java into the Rust content registry and expose them through JNI.
- [x] Move camera/projection matrix math from Android Matrix calls into the Rust renderer and expose it through JNI.
- [ ] Move GLES shader, matrix, culling, GPU-resource, upload, and draw implementation from `GlesPreviewActivity.java` into Rust while preserving Android GL-thread/context ownership.
- [ ] Replace Android View-based in-game HUD, hotbar, inventory/crafting, pause, and touch interpretation with Rust-owned presentation and input handling.
- [ ] Move game-facing menu and world-list presentation into Rust; retain only Android SAF picker/permission APIs in the platform adapter.
- [ ] Add CI architecture guards against new gameplay/rendering logic in Java/Kotlin/C/C++.

**Current status:** Rust owns the world, simulation, content, gameplay rules, save policy, frame pacing, frustum math, and frozen base-game HUD labels, but the migration is not complete. `GlesPreviewActivity.java` still contains in-game View-based UI, GLES shader setup, GPU resource management, uploads, and draw calls; `MainActivity.java` still builds home/drawer screens. Do not mark the Rust-only gate complete until those remaining game-facing responsibilities have moved to Rust and the Android Java layer is reduced to the platform adapter described in the architecture document.

Allowed non-Rust code is limited to Android lifecycle/surface integration, SAF and permission APIs, JNI boundary/ownership, raw platform input delivery, and build configuration. No external ModLoader or plug-in runtime is permitted.


## Mainline renderer migration checkpoint — Rust-owned shader sources (2026-12-08)

- Added `crates/renderer/src/shaders.rs` for the built-in terrain vertex and fragment shaders, with a stable checked lookup and a source-contract regression test.
- Added a JNI getter returning the Rust-owned shader source. Android no longer embeds game shader strings in `GlesPreviewActivity.java`; it requests them from Rust before GLES compilation.
- CI now verifies the shader-source JNI export for both ARMv7 and x86_64 native libraries.
- Commits: `3bb7d1b`, `2f5a294`, `ebdab4c`, `1dade43`, `773e2d6`, `0a03cd6`.
- CI/device validation is pending. This change moves shader source ownership only; GLES object creation, upload, resource retirement, and draw calls remain in Java and are the next renderer migration scope.


## Binding Rust-only policy — 2026-12-08

All feasible game and application behavior must be implemented in Rust. No new non-Rust application logic is permitted. Android manifests/resources and strictly required platform adapters are the only potential non-Rust boundary, with no game policy or state ownership. The 12 remaining Java sources are an explicit audit/migration scope; do not delete them before tested replacements exist. Full policy and migration order: `docs/RUST_ONLY_IMPLEMENTATION_POLICY.md`.


## Mainline catalogue policy migration — 2026-12-08

- Added a Rust-owned world identifier validator in `crates/engine/src/world_catalogue.rs` and regression tests for the exact supported identifier contract.
- Routed the Android catalogue filter through `NativeTerrainBridge.nativeIsValidWorldId`; Java no longer defines its own identifier regular expression.
- Added CI checks for the JNI export on ARMv7 and x86_64.
- Remaining catalogue work: move stable ordering and ID creation policy into Rust when a suitable Rust-owned entropy source is available. Keep Android SAF queries, cursors, and document URIs in the platform adapter.
- CI validation is pending; do not mark the full catalogue migration complete.


## Mainline full-source audit and defect fixes — 2026-12-08

- Fixed Android generation-player file-size validation; added JVM tests for player, metadata, chunk and invalid-name bounds.
- Fixed async save follow-up detection for inventory/crafting changes that occur while simulation is paused; added a Rust regression test.
- Unified stable chunk (2 MiB) and aggregate snapshot (32 MiB) caps across content-registry, world transaction validation and Android SAF.
- Moved world ID generation and validation policy into Rust and exposed the generator/validator through JNI.
- Added preflight rejection for legacy Android worlds exceeding the mobile runtime's 96-chunk budget before loading them into memory.
- Next: safe generation GC, Rust atomic-replacement state machine, Rust storage filename policy, and the Rust-owned UI/GLES boundary.
- CI push checks do not package an APK or execute connected instrumentation; those remain opt-in, followed by physical ARMv7 validation.
- Full audit: `docs/MAINLINE_AUDIT_2026-12-08.md`.


## Rust-owned world catalogue integration — 2026-12-08

- Rust owns world ID generation/validation, filtering, deterministic sorting, duplicate rejection, and the 4,096-entry catalogue cap.
- Android SAF code only enumerates directory documents and forwards the bounded list through JNI.
- Added ABI symbol guards for the new catalogue functions; latest CI has Rust tests and Android JVM tests passing, with ABI/source compilation still running at the time of this note.


## Rust-owned SAF logical file policy — 2026-12-08

- Rust now validates supported world logical filenames and owns min/max byte bounds for manifests, metadata, legacy/generation chunks, and generation player payloads.
- Android SAF read/write paths call the Rust JNI policy; Java only unpacks the returned bounds before performing stream I/O.
- Remaining Java storage policy: legacy chunk filename parsing/coordinate extraction and listing cap.


- Rust owns legacy chunk filename parsing, coordinate validation, deterministic sorting, duplicate detection, and the 1,024-entry cap; JNI guards cover ARMv7 and x86_64.


## Generation garbage collection — 2026-12-08

- Rust owns cleanup planning and retains the committed generation plus its immediate predecessor.
- Cleanup is invoked only after manifest publication; SAF deletion failures are best-effort and do not invalidate a successful save.
- Provider enumeration is bounded at 8,192 candidate names; malformed names are ignored and duplicate candidate names fail closed.

- Cleanup reads the committed manifest under the same SAF transaction lock and derives the current generation from its validated bytes; generation snapshot readers are serialized against deletion.


## Atomic document replacement — 2026-12-08

- `crates/world/src/atomic_replace.rs` owns replace/recover/rollback ordering and has fault-injection unit tests.
- `WorldDocumentStorage.java` is now a primitive SAF adapter; Rust carries opaque URI handles returned by lookup/create/rename, avoiding Java-side transaction decisions and URI re-discovery.
- CI run `48079282217` passed Rust tests/Clippy, Android JVM tests, instrumentation-source compilation, and both Android native ABI/JNI checks. Emulator provider execution remains pending.
