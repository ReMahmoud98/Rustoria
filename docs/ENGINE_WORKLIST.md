# Rustoria engineering worklist

This is the source-of-truth checklist for the next implementation passes. Work proceeds in small, reviewable changes; each item is checked only after the code has been inspected and the relevant validation has been completed. A checked item does not imply that an Android device build or performance target has been verified.

## Working rules

- [ ] Read the current `main` revision and the complete target files before every edit.
- [ ] Keep Rust responsible for portable simulation, scheduling, resource accounting, and state transitions.
- [ ] Keep Android/Java limited to platform lifecycle, SAF/permissions, JNI ownership, and GLES context-bound calls.
- [ ] Preserve bounded queues, bounded worker counts, checked arithmetic, cancellation safety, and dirty-world save protection.
- [ ] Avoid startup allocations that are not needed immediately; reuse buffers on hot paths.
- [ ] Do not manually start Android APK packaging, Gradle device builds, or device tests until explicitly authorized. Push CI may run host formatting/check/Clippy/unit tests; the Android APK job is manual-only.
- [ ] Never report a build, test, device result, FPS gain, or memory measurement that was not actually observed.

## Execution order and gates

| Order | Work package | Exit gate | Status |
| --- | --- | --- | --- |
| 00 | Checkpoint and source-of-truth review | Confirm branch, HEAD, changed files, and active blockers | Complete at `33813d70f6dfc038381a445243fa85973f1bc03e` |
| 01 | Rust formatting and compile repair | `cargo fmt --check` and host workspace checks pass | PASS — CI `47348824136` |
| 02 | World persistence and SAF | Transaction error contract, recovery, bounds, and fault tests reviewed | Source/JVM fault coverage PASS; picker instrumentation compiles in CI `47348765199`; emulator/device execution pending |
| 03 | JNI and native ownership | Signatures, imports, lifetimes, and failure propagation reviewed | Source audit and all active JNI export checks PASS on ARMv7/x86_64 in CI `47348765199`; device stress pending |
| 04 | GPU and renderer lifecycle | Upload, replacement, eviction, deletion, and context-loss invariants reviewed | Source audit PASS; real GLES driver/context-loss tests pending |
| 05 | Workers, streaming, and chunks | Queue bounds, cancellation, stale results, and shutdown invariants reviewed | Source audit and host regression tests PASS; device stress pending |
| 06 | ARMv7 compatibility | ARMv7 native compile, JNI exports, and ABI checks pass | ARMv7/x86_64 compile, ELF, and JNI checks PASS in CI `47348765199`; physical-device runtime pending |
| 07 | Performance measurement | Repeatable target-device memory and frame-time measurements recorded | BLOCKED until diagnostic APK is installed on target device |
| 08 | Final validation | Focused tests, CI, SAF/GLES checks, and documentation reconciled | CI PASS in `47348765199` and `47348824136`; manual emulator integration job and target-device validation pending |
| 09 | Build readiness | Written readiness report; diagnostic/release gates separated | Diagnostic APK workflow READY but NOT TRIGGERED; release APK blocked by device/performance gates |

**Gate rule:** source/CI gates 01–05 must pass before the diagnostic APK is started. The diagnostic APK is then required to close hardware-only SAF/JNI/GLES/worker/performance gates 02–07. A release/final APK is not ready until phases 01–08 pass and the user separately authorizes that build. Never mark a device-only gate complete from source inspection or compilation alone.

## Phase A — renderer and GPU resource correctness

- [x] Audit every GLES allocation, upload, replacement, eviction, and deletion path.
- [x] Verify failed `glGenBuffers` / `glBufferData` calls cannot leak handles or corrupt byte accounting.
- [x] Verify replacing an existing VBO preserves a valid retry path after upload failure.
- [x] Verify GPU-cap eviction and Rust residency notifications cannot lose a CPU mesh or double-count bytes.
- [x] Verify deferred GPU removals are drained only on the active GLES context thread.
- [x] Verify pause/resume, EGL context recreation, and renderer shutdown invalidate or release resources safely (source audit; runtime remains pending).
- [x] Add focused regression coverage for upload acknowledgement, retry, stale revisions, and residency release; Rust regression tests passed in CI run `47306293751`.
- [x] Reconcile the documented GPU cap with actual tracked VBO payload and clearly document excluded driver allocations.

## Phase B — JNI and memory-transfer boundary

- [x] Audit JNI signatures, imports, null checks, direct-buffer capacity checks, and pointer lifetimes.
- [x] Verify the Java direct-buffer address remains valid for the synchronous native write while the session lock protects the source mesh.
- [x] Verify Java direct buffers are allocated lazily and reused, with no accidental per-frame heap allocation.
- [x] Search all application source call sites for the legacy byte-array mesh API; only its own Java/JNI declarations existed, so both unused allocating entry points were removed.
- [x] Verify JNI failures leave meshes eligible for a later retry and never acknowledge an incomplete upload.
- [x] Keep per-chunk payload limits consistent across Rust, JNI, Java, and documentation; the shared 1,500,000-byte cap passed CI.

## Phase C — frame pacing and render-thread workload

- [x] Separate bounded simulation ticks, mesh upload work, and draw work.
- [x] Audit worst-case loops and map scans executed on the GLES thread.
- [x] Keep upload/removal budgets bounded and adapt them conservatively to frame pacing and memory pressure.
- [x] Avoid blocking waits, storage access, generation, or mesh building on the GLES thread.
- [x] Validate frame interval metrics, rolling-window edge cases, and units before exposing diagnostics.
- [x] Distinguish display cadence estimates from actual GPU execution timing.

## Phase D — Rust world/runtime correctness

- [x] Audit generation cancellation, stale completion rejection, queue saturation, and worker shutdown.
- [x] Audit mesh snapshot revisions, topology invalidation, duplicate suppression, and stale-result rejection.
- [x] Audit chunk eviction against streaming radius, memory pressure, and dirty-save protection.
- [x] Audit all memory accounting for capacity versus length, overflow, worker payloads, and omitted allocator overhead (payload estimates only; allocator/map overhead is explicitly excluded).
- [x] Add deterministic tests for boundary coordinates, cancellation races, queue saturation, and eviction invariants; host workspace tests passed in CI run `47306293751`.
- [ ] Keep all resource limits configurable only through validated and clamped settings.

## Phase E — persistence and platform boundary

- [x] Audit snapshot/manifest consistency and transaction recovery paths.
- [x] Audit save-queue coalescing, priority, cancellation, and stale completion tokens.
- [x] Ensure dirty chunks remain resident until a successful durable-save acknowledgement.
- [x] Keep Android SAF document/URI operations in the Android adapter; move only portable validation/orchestration into Rust.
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
- Source review of `WorldDocumentStorage` confirms a process-wide reentrant lock across storage instances, transaction-wide locking through JNI begin/end hooks, a 1,024-entry legacy chunk-list cap with duplicate-coordinate rejection, and format-specific bounded reads/writes. `AtomicDocumentReplacement` stages and syncs a temporary document, preserves the previous document as `.bak` during install, attempts rollback, and has fault-injection tests for staging, rename, install, cleanup, null results, and recovery.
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
- Android `AtomicDocumentReplacementTest` covers staging, install, rollback, stale temporary/backup cleanup, recovery, and successful replacement. The JUnit suite passed in CI run `47306293751`; actual provider semantics remain unverified.
- Added source-only boundary/failure regression cases for oversized listings/files, malformed writes, snapshot chunk limits, manifest generation range, and save-queue capacity. Phase E remains open pending execution and Android SAF fault-injection/device verification.

## Phase F source preparation notes (not validated)

- CI's ARMv7 and x86_64 ELF inspection checks every declared NativeTerrainBridge JNI export, not only the smoke-test symbol. The check passed in run `47306293751`; APK assembly and device validation remain separate gates.
- The release profile remains thin-LTO/one-codegen-unit with aborting panics and stripped symbols; the ARMv7 linker target is API 24 and the Android app minSdk is 24.
- ARMv7/x86_64 native ABI builds and JNI export checks passed in run `47306293751`. No APK assembly, emulator run, target-device profiling, FPS/memory measurement, or power/thermal test has been performed.

## Current checkpoint

- [x] Reusable bounded direct-buffer mesh transfer is present; Rust packs directly into the Java-owned direct buffer under the session lock with no intermediate full-size Rust upload buffer, and the 1,500,000-byte limit is shared across Rust, JNI, and Java.
- [x] GPU preview residency is limited to the 15 nearest chunks under a 24 MiB VBO budget, with one full replacement slot, transactional deletion, and bounded retired-handle retries.
- [x] Worker shutdown is cooperative for generation and greedy-mesh work; worker results are backpressured, and mesh-queue overflow triggers a batched authoritative rescan instead of dropping work.
- [x] Streaming, particle, mesh-queue, save-queue, snapshot, manifest, filesystem, JNI, and SAF input/allocation limits have explicit bounds; SAF snapshot writes are serialized across storage instances.
- [ ] Phases A–E have passed the focused host/Android JVM/native CI gates where applicable; they remain open for real Android SAF/GLES failure scenarios and device lifecycle validation.
- [ ] Phase F profiling on target ARMv7 hardware has not started.
- [x] CI run `47302496924` passed the host, Android JVM, ARMv7/x86_64 native compile, and ELF/JNI export checks; APK packaging remained skipped.
- [x] CI run `47306293751` also passed formatting, workspace check, Clippy, all Rust tests, Android JVM unit tests, ARMv7/x86_64 native builds, and ELF/JNI export verification after direct-buffer packing changes. APK packaging remained skipped.
- [ ] No real DocumentsProvider integration, GLES instrumentation, target-device profiling, FPS/RAM measurement, or thermal test has been performed.


## Phase F follow-up: EGL lifecycle source audit (2026-12-04)

- Re-reviewed the complete `GlesPreviewActivity` lifecycle and renderer path, `NativeTerrainBridge`, JNI session creation/destruction, and `NativeTerrainSession` GPU residency/removal semantics.
- Confirmed against the Android `GLSurfaceView` implementation that queued GL-thread events are drained before the paused-state EGL teardown. Therefore the current `queueEvent(renderer::pauseSession)` followed by `surface.onPause()` ordering releases the native session and GL-owned resources while the context is still current; no ordering change was warranted.
- Confirmed that context recreation invokes `onSurfaceCreated` and invalidates old-context GL names; the renderer closes the prior native session, resets stale GPU handles/accounting without trying to delete names from the lost context, then creates a new session and shader program.
- Rechecked direct-buffer upload retry behavior, acknowledgement ordering, GPU removal acknowledgement, replacement-buffer accounting, and retired-buffer backpressure. No additional source defect was established, so no speculative renderer changes were made.
- Remaining validation gap: the current automated push CI has no EGL/GLES instrumentation job. The manual Android job packages APKs and runs the SAF instrumentation suite; it is intentionally not dispatched during this source-repair phase. Context-loss/wake-resume, shader/link failure handling, real device GLES behavior, and target ARMv7 frame/memory/thermal measurements remain unverified.
- CI run `47308069601` for current `main` commit `53373d32a7988cb0071b0524553cf29efd8456f1` passed formatting, workspace check, Clippy, all Rust tests, Android JVM tests, ARMv7 and x86_64 native builds, and ELF/JNI export checks. The Android APK job was skipped; no APK was built.


## SAF instrumentation fixture correction (2026-12-04)

- Corrected the `WorldDocumentStorageInstrumentedTest` payload fixtures to obey the production storage bounds: metadata is 19 bytes, chunk records are 32,786 bytes, and the minimum manifest fixture is 36 bytes.
- Production validation limits were not relaxed.
- PR CI run `47319267838` passed Rust formatting, workspace check, Clippy, all Rust tests, Android JVM unit tests, ARMv7 and x86_64 native builds, and ELF/JNI export verification.
- APK packaging and Android instrumentation were skipped; this change is not yet certified by the DocumentsProvider instrumentation suite or a real device/provider.


## SAF read/list hardening and instrumentation compile gate (2026-12-04)

- Added an explicit CI compile task for `:android:app:compileDebugAndroidTestJavaWithJavac` alongside the Android JVM unit tests. This validates instrumentation Java source compilation without assembling APKs or starting an emulator.
- SAF chunk listing now rejects a provider row with a null display name using a clear `IOException`, rather than allowing a null matcher input to escape as a `NullPointerException`.
- SAF reads now enforce the format-specific minimum as well as the existing maximum, so truncated metadata, chunk, and manifest documents are rejected at the storage boundary.
- Added test-provider fault injection and instrumentation regression cases for null chunk display names and truncated metadata reads.
- CI run `47321313758` passed Rust tests, Android JVM tests plus SAF instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks; APK job was skipped.
- CI run `47321917399` passed the same gates after the malformed-listing and truncated-read changes. APK job was skipped.
- These are compile- and source-validated changes; the instrumentation tests have not been executed on an emulator or physical device. Real DocumentsProvider rename/sync durability, process-death recovery, and OEM-provider behavior remain open.
## SAF ambiguous recovery-pair hardening (2026-12-04)

- Reviewed `AtomicDocumentReplacement` recovery and replacement ordering, including the case where both `<name>` and `<name>.bak` are present after an interrupted or provider-mediated rename.
- The previous implementation treated any existing target as authoritative and deleted the backup before installing the next staged file. That could destroy the only intact prior copy if a DocumentsProvider exposed a partial target after a non-atomic rename/copy operation.
- Replacement now fails closed when both target and backup exist: it does not create a new temporary document, delete either existing document, or overwrite either copy. Backup-only recovery remains supported.
- Added JVM and SAF instrumentation regression coverage for preserving both documents and refusing a subsequent write. A separate provider cleanup-failure case confirms the published target remains readable while its backup is retained.
- The test provider currently models rename as an atomic metadata rename; it does not reproduce OEM copy/delete rename behavior, partial-copy interruption, or process death. Therefore this is conservative data-preservation hardening, not proof of provider-level crash consistency.
- CI run `47323082466` passed Rust tests, Android JVM unit tests (including SAF instrumentation-source compilation), and ARMv7/x86_64 native ABI/JNI checks after the new regression coverage; APK packaging remained skipped. Device/emulator instrumentation and real DocumentsProvider durability checks remain outstanding.
## SAF recovery and JNI direct-buffer boundary audit (2026-12-04)

- Atomic SAF replacement now refuses to overwrite a state containing both a target and `.bak` file. The prior version could delete the backup solely because the target existed, without proving that the target was complete.
- Backup-only recovery remains supported. A target-plus-backup pair is deliberately preserved and blocks another write until a future validation/recovery mechanism can distinguish the committed file safely; this may require user-visible repair rather than automatic cleanup.
- Reviewed persisted SAF grant acquisition, read/write grant verification, tree URI reuse, directory bootstrap, document lookup, sync-before-rename, and error conversion. No additional source change was justified in those paths during this pass.
- JNI direct mesh transfer now rejects read-only direct ByteBuffers and requires position zero plus a limit/capacity covering the complete 1,500,000-byte native write window. The renderer already clears its reusable direct buffer before each transfer.
- Reviewed Java thread-affinity/synchronized lifecycle, opaque native-session ownership, JNI array bounds, direct-buffer capacity checks, pending-exception clearing around SAF transaction unlock, and worker-owned data boundaries. No further confirmed ownership defect was established in this source pass.
- CI runs `47323082466`, `47323275819`, `47323321039`, and `47323599975` passed their applicable Rust, Android JVM/instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks. APK packaging remained skipped.
- Follow-up remains required for a provider that simulates copy/delete rename interruption, process death while staging/installing, real device SAF grant revocation, and on-device JNI/GLES lifecycle. Source inspection and compile gates do not replace those tests.
## SAF row validation and frame-pacing feedback hardening (2026-12-04)

- SAF document lookup and bootstrap now reject matching provider rows whose document ID is null or empty, returning a clear IOException before attempting to build a document URI.
- Added test-provider fault injection for missing document IDs and regression coverage for both StorageAccess bootstrap and WorldDocumentStorage lookup.
- Frame pacing now preserves a long Choreographer timestamp gap when UI callbacks are coalesced, instead of treating a single resumed callback as only one normal refresh interval. The display target cadence remains separately tracked so a temporary stall does not redefine the display refresh rate.
- Extracted the bounded interval estimator into a pure Java helper and added JVM tests for normal cadence, coalesced UI-thread stalls, GL-thread delays, saturation, and invalid target intervals.
- CI runs `47324133086`, `47324152495`, `47324177851`, and `47324199934` passed their applicable Rust, Android JVM/instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks. CI runs `47324507431`, `47324522560`, and `47324543788` also passed after the frame-pacing and malformed-document-ID changes; APK packaging remained skipped.
- The source-level SAF instrumentation tests still have not been executed on a device or emulator. Real OEM provider rename behavior, process-death recovery, and target-device frame pacing remain unverified.
## SAF staging-race guard and GPU/worker source audit (2026-12-04)

- Atomic replacement now re-queries the target and backup after the temporary document has been written and synced. If a backup appears during staging, the temporary file is removed best-effort and the existing target/backup pair is preserved; a backup-only race is also rejected rather than overwritten.
- Added a deterministic JVM regression in which a recovery backup appears during staging. The test verifies the old target and newly appeared backup remain untouched and the temporary document is cleaned.
- CI run `47325193395` passed Rust tests, Android JVM unit tests, SAF instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks after the post-staging recheck. APK packaging remained skipped.
- Re-reviewed the bounded mesh queue/full-rescan behavior, revision and epoch checks, worker input ownership, result backpressure, cancellation checks, worker shutdown, GPU upload acknowledgement ordering, VBO replacement/retirement accounting, and frame-budget feedback. No additional confirmed GPU/worker ownership defect was found in this source pass.
- Known design boundary: the 1,500,000-byte packed mesh transfer cap intentionally rejects pathological high-face-count meshes that exceed the shared CPU/JNI/GPU budget; there is no sub-chunk fallback yet. The memory figures remain estimates, not process RSS or driver measurements.
- ARMv7 throughput, real frame pacing, allocation pressure, GLES driver behavior, and thermal impact still require measurements on the target device. Host/native CI success does not establish device performance.
## On-device profiling preparation (2026-12-04)

- Added a once-per-second diagnostic overlay to the GLES preview using the existing native frame and memory statistics APIs. It reports rolling average/worst frame interval, estimated FPS, tracked CPU payload, worker payload estimate, loaded chunks, and CPU mesh count.
- The overlay explicitly labels memory as a tracked payload estimate and excludes runtime scratch, the Java direct transfer buffer, and GPU/driver memory; it must not be interpreted as process RSS/PSS or total device RAM.
- CI run `47325837881` passed Rust tests, Android JVM unit tests, SAF instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks with the profiling overlay. APK packaging remained skipped.
- CI run `47326059922` passed the final profiling-documentation checkpoint with Rust tests, Android JVM unit tests, SAF instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks. APK packaging remained skipped.
- CI run `47326359043` passed the final worklist update with Rust tests, Android JVM unit tests, SAF instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks. APK packaging remained skipped.
- This prepares diagnostics for later device profiling but does not provide actual ARMv7 FPS, latency, memory, thermal, or power measurements. Those measurements remain pending a built test artifact and execution on the target device.
## Partial-copy SAF provider failure regression (2026-12-04)

- Extended the test DocumentsProvider with a fault mode that creates a truncated `.bak` copy and then fails the original-to-backup rename before deleting the original document.
- Added an instrumentation regression that confirms the complete original remains readable, the partial backup is retained, the staged temporary file is cleaned, and a subsequent write refuses to discard either side of the ambiguous pair.
- CI run `47326837451` passed Rust tests, Android JVM unit tests, SAF instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks with the partial-copy provider simulation. APK packaging remained skipped.
- CI run `47327039416` passed the final partial-copy regression documentation checkpoint with Rust tests, Android JVM unit tests, SAF instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks. APK packaging remained skipped.
- CI run `47327247603` passed the final worklist checkpoint with Rust tests, Android JVM unit tests, SAF instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks. APK packaging remained skipped.
- CI run `47327453135` passed the final documentation checkpoint with Rust tests, Android JVM unit tests, SAF instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks. APK packaging remained skipped.
- This deterministic provider simulation improves failure-path coverage but is not a substitute for running against real OEM DocumentsProviders or killing the process during an actual provider copy operation.

## Ordered completion plan and release gates (2026-12-04)

Execution rule: work strictly from top to bottom. Do not start APK packaging, merge the PR, or mark the project release-ready until every source/CI gate is green and every device-dependent gate is either executed with recorded evidence or explicitly documented as blocked by unavailable hardware. Never replace a failed check with an assumption.

### 0. Baseline and change control
- [x] Confirm the working branch and PR head; keep PR #1 open as Draft and unmerged.
- [x] Confirm the latest CI baseline: Rust tests, Android JVM tests, SAF instrumentation-source compilation, ARMv7/x86_64 native ABI/JNI checks pass; APK packaging is skipped.
- [x] At the start of the latest work session, re-read the current PR head, worklist, changed files, and latest CI; checkpoint before this documentation update: `8e7d684ba295d8dcb4dd7abb7cd5da80df1b28d3`.

### 1. SAF persistence and recovery correctness
- [x] Re-audit `AtomicDocumentReplacement` state transitions: target only, temp only, backup only, target+backup, temp+target, and temp+backup combinations.
- [x] Verify recovery never treats mere target existence as proof of valid content and never destroys the only known-good copy (format-size checks are not a checksum or semantic integrity proof).
- [x] Add/adjust deterministic JVM and instrumentation tests for truncated target, truncated backup, partial provider copy, rename returning false, rename throwing, delete failure, sync failure, and recovery retry.
- [x] Verify temporary cleanup is best-effort and cannot mask the primary failure or delete recovery evidence.
- [x] Verify provider rows, document IDs, MIME types, sizes, and read bounds are validated consistently.
- [x] Run JVM tests and compile SAF instrumentation sources; inspect every failure and rerun after fixes (latest pass: CI `47349348253`).
- [ ] Run instrumentation on at least one Android device/emulator using a real SAF provider; record provider identity, Android version, test results, and limitations.
- [ ] Exercise process-death/restart recovery and document provider-specific rename/copy semantics. If unavailable, keep this gate explicitly BLOCKED rather than passed.

### 2. Android permissions and storage lifecycle
- [x] Audit persisted URI grants, read/write permission checks, revoked grants, provider disappearance, and re-selection flows at source level; runtime provider-disappearance testing remains pending.
- [x] Audit concurrent access and document replacement while listing/reading/writing; verify no stale document IDs are trusted.
- [ ] Test low-storage, read-only provider, unavailable volume, and provider timeout/error paths.
- [x] Verify error messages preserve actionable causes without exposing sensitive paths or silently falling back to unsafe storage.

### 3. JNI boundary and memory ownership
- [ ] Trace every Java-to-native entry point and native-to-Java callback; verify nullability, integer overflow, array/direct-buffer bounds, alignment, and lifetime.
- [ ] Verify direct-buffer ownership and that no pointer survives beyond the owning Java/native allocation.
- [ ] Audit global/local JNI references, exception propagation, thread attachment/detachment, and shutdown ordering.
- [ ] Run native unit tests, sanitizers where supported, ABI builds, ELF checks, and JNI export checks for ARMv7 and x86_64.
- [ ] Add regression tests for malformed sizes, repeated init/shutdown, cancellation, and concurrent session teardown.

### 4. GPU, GLES, mesh upload, and renderer lifecycle
- [ ] Trace renderer creation, context loss/recreation, surface resize, pause/resume, and destruction.
- [ ] Verify GL calls occur on the correct context/thread and stale GL handles are never reused after context loss.
- [ ] Audit mesh upload limits, partial uploads, buffer replacement/retirement, and CPU/GPU accounting; retain safe failure behavior for over-limit meshes.
- [ ] Test shader/program failure, allocation failure, upload failure, and renderer recovery paths.
- [ ] Validate behavior on a real GLES device; source review and host CI alone do not close this gate.

### 5. Workers, streaming, and frame scheduling
- [ ] Audit worker queue bounds, backpressure, cancellation, stale revision/epoch rejection, and shutdown while work is in flight.
- [ ] Verify every accepted job reaches exactly one terminal outcome and every owned buffer/result is released exactly once.
- [ ] Stress rapid world changes, camera movement, repeated pause/resume, queue saturation, and worker shutdown.
- [ ] Verify frame-budget adaptation cannot starve chunk loading or cause unbounded backlog.
- [ ] Record reproducible stress-test inputs, duration, queue high-water marks, dropped/stale work, and failures.

### 6. ARMv7 device performance and stability
- [ ] Build a diagnostic test artifact only after source/CI gates 1–5 are closed; keep release packaging disabled until then.
- [ ] On the target ARMv7 device, capture baseline and candidate frame-time distributions (average, p50, p95, worst), FPS, chunk load/generation latency, and startup time.
- [ ] Measure process memory (PSS/RSS where available), tracked native/worker payload, allocation pressure, and GPU memory caveats separately.
- [ ] Measure thermal/battery behavior over a repeatable sustained workload; do not infer it from host benchmarks.
- [ ] Repeat each workload enough times to distinguish regressions from run-to-run noise; preserve logs and device/build metadata.
- [ ] Fix regressions and rerun the same workload; no performance claim without recorded measurements.

### 7. Final verification and release readiness
- [ ] Re-run the complete Rust, Android JVM, SAF instrumentation compile, ARMv7/x86_64 native, ELF, and JNI CI gates on the final commit.
- [ ] Review the full diff for accidental scope changes, unsafe fallback behavior, missing tests, stale documentation, and debug-only code leakage.
- [ ] Confirm user data compatibility and upgrade behavior; verify no migration or update path deletes existing worlds/data.
- [ ] Update this worklist and PR description with exact commit SHA, CI run IDs, device evidence, unresolved risks, and blocked items.
- [ ] Only after all required gates pass, ask for/perform the separately authorized APK build; verify APK ABI/package/signature and installation/update behavior.
- [ ] Keep PR #1 Draft and unmerged until the user explicitly authorizes the merge.

## SAF recovery read-path and format-bound validation (2026-12-04)

- Fixed a confirmed read-path gap: recovery previously returned immediately when the target existed, even if a .bak also existed. Reads now fail closed for target-plus-backup pairs instead of trusting the target's mere presence.
- Backup-only recovery now validates the backup against the file's format-specific size bounds before renaming it, then re-queries the provider to confirm the target exists and the backup disappeared. Copy-style rename that leaves both documents is rejected without deleting either.
- Replacement now validates an existing target's format-specific size bounds before creating a temporary document or moving the target. A truncated target or backup remains in place and blocks replacement/recovery.
- Added JVM regressions for ambiguous pairs, copy-style recovery, truncated targets, and truncated backups. Added SAF instrumentation cases for partial-copy recovery, copy-style restore, backup cleanup failure, truncated target replacement, and truncated backup recovery.
- CI run 47330332152 passed Rust tests, Android JVM tests, SAF instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks. Android instrumentation execution and APK packaging remained skipped.
- Validation is limited to format-specific size bounds; it is not a checksum or full semantic validation of a save file. Real OEM DocumentsProvider behavior and process-death recovery remain unverified.

## SAF permission lifecycle and failure-path coverage (2026-12-04)

- Reviewed persisted tree grants, selection cancellation, missing/revoked access, read/write mode checks, provider exceptions, and folder reselection.
- Updated folder replacement so the new tree is prepared and its preference is synchronously committed before the previous tree grant is released. If setup fails, only permission modes newly added by that selection are released; previously held modes and the previous configured folder are preserved.
- Added SAF instrumentation-source cases for revoking and reselecting a tree grant, read-only provider behavior, and a file-descriptor sync failure. These sources compile in CI but have not been run on an Android device.
- CI run 47331774833 passed Rust tests, Android JVM tests, SAF instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks at PR head 103645438d23cfc739f30d35b2e41e8225b2ff2f. APK packaging remained skipped.
- Provider disappearance, actual OEM grant revocation/reselection, low-storage behavior, and process-death recovery still require device/provider execution.

## JNI and native ownership source audit (2026-12-04)

- Re-read NativeTerrainBridge, native session ownership, JNI direct-buffer transfer, GPU-removal delivery/acknowledgement, and both SAF transaction adapters.
- Confirmed Java validates writable direct-buffer state/capacity before the synchronous native call; Rust bounds the native slice to the shared 1,500,000-byte cap, and the Java buffer remains strongly referenced for the duration of that call.
- Confirmed JNI session access is serialized by the Java owner-thread/synchronized bridge and Rust mutex; GPU-removal notifications are only consumed after Java confirms GLES deletion.
- No additional confirmed source-level ownership defect was established in this pass. Native teardown, GLES context lifecycle, and concurrent device stress remain unverified on hardware.

## GPU and GLES renderer lifecycle source audit (2026-12-04)

- Re-read the GLES renderer's surface creation/destruction, pause/resume, shader/program setup, frame scheduling, mesh upload, LRU eviction, retired-buffer retry, and GPU-removal acknowledgement paths.
- Confirmed replacement uploads stage a separate VBO and retain the previous live buffer until the new upload and Rust acknowledgement succeed. Failed GL deletions retain their handles and payload charge for retry; uploads pause while retired deletions remain outstanding.
- Confirmed GPU-removal notifications are acknowledged only after the GL-thread deletion succeeds, and the renderer clears stale GL handles when a new EGL context is created.
- No additional confirmed source-level lifecycle or ownership defect was established in this pass. Actual GLES driver failures, context loss, pause/resume stress, and device-side memory accounting remain unverified.

## Worker scheduling and backpressure source audit (2026-12-04)

- Re-read generation and mesh worker pools, cancellation tokens, result-channel backpressure, mesh revision/epoch validation, queue saturation recovery, full-rescan behavior, and save-queue single-writer semantics.
- Confirmed runtime mesh submission requeues the current and remaining positions when the worker queue is full; stale worker results are rejected by both submitted epoch and target/neighbor revisions.
- Confirmed generation jobs retain their slot while cancellation is pending and release it only when the worker result is acknowledged. Runtime teardown signals active generation cancellation before joining workers; mesh workers use a shared shutdown flag and bounded face-slice cancellation.
- Found and fixed a zero-capacity edge case in MeshBuildQueue: capacity zero made full-rescan refill permanently unable to progress. Queue capacity now clamps to at least one, with a regression test.
- CI run 47332859633 passed Rust tests (including the zero-capacity regression), Android JVM tests, SAF instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks. APK packaging remained skipped.
- Actual rapid camera/world-change stress, worker shutdown under device load, thermal behavior, and long-duration queue pressure remain device-level gates.

## Frame-time diagnostic percentiles (2026-12-04)

- Extended the bounded rolling frame window with nearest-rank p50 and p95 in addition to average, worst interval, and estimated FPS.
- Percentile calculation uses a fixed 240-element stack buffer and sorting of the current bounded window; it does not allocate a new heap buffer during telemetry reads.
- Expanded the JNI frame metrics array and GLES overlay to report average/p50/p95/worst frame intervals. These remain display-frame pacing measurements, not GPU timer measurements.
- CI run 47333393555 passed Rust tests, Android JVM tests, SAF instrumentation-source compilation, and ARMv7/x86_64 native ABI/JNI checks. APK packaging remained skipped.
- No ARMv7 runtime performance figures are claimed: target-device frame-time, PSS/RSS, thermal, battery, chunk generation, and world-load measurements remain pending.

### Current gate status
- Latest PR head: `9dd9f034813aebba34fc357cd4ab98b78f65eb71` on `fix/saf-instrumentation-format-bounds`; PR #1 remains open, Draft, and unmerged.
- CI run `47339300017` passed: Rust formatting/check/Clippy/tests; Android JVM unit tests and SAF instrumentation-source compilation; ARMv7 and x86_64 native builds; ELF/JNI export verification. The APK job was skipped because this was a pull-request event.
- JNI export coverage was expanded in this commit to check all three active `MainActivity` native methods (`nativeSmoke`, `nativeStorageRoundTrip`, `nativeGenerationStorageRoundTrip`) against Java declarations and both ARMv7/x86_64 libraries, in addition to the `NativeTerrainBridge` methods.
- SAF transaction/recovery source and JVM fault-injection coverage: PASS in CI. SAF instrumentation has not yet run on the Android emulator or a physical device.
- JNI/GLES/worker lifecycle source audits: PASS at source level; repeated teardown, real GLES driver/context-loss, queue saturation under device load, and physical-device concurrency tests remain pending.
- ARMv7 native compilation and ELF/JNI ABI checks: PASS. Target-device startup, rendering, frame-time, memory/PSS, thermal, and battery measurements: NOT RUN.
- A manual-only `workflow_dispatch` job named `Android ARMv7 smoke APK` already exists. It builds ARMv7 and x86_64 libraries, stages them into `jniLibs`, runs JVM tests, assembles debug and instrumentation APKs, runs SAF instrumentation on an API 35 x86_64 emulator, verifies package ID/ABIs/debug signature, and uploads the APK artifacts for 14 days.
- That manual job has NOT been triggered. No APK has been packaged, no emulator instrumentation has run, and no physical-device test has been performed. Trigger only after the user explicitly says to start the diagnostic build.
- Diagnostic APK is the next validation instrument, not a release claim. Rustoria remains a prototype shell/engine preview, not a finished playable game.


## Session checkpoint — SAF transaction and permission source audit (2026-12-04)

- Re-read the current PR head, all 16 changed-file paths, the full ordered worklist, and the latest CI jobs before continuing.
- Re-audited `AtomicDocumentReplacement` and its JVM regressions across normal replacement, failed staging/install/rollback, target-plus-backup ambiguity, truncated target/backup, backup-only recovery, copy-style recovery, backup appearance during staging, stale-temp cleanup failure, and backup cleanup failure.
- Re-audited `WorldDocumentStorage` provider lookup and read bounds: duplicate matching rows, null/empty document IDs, null display names, wrong MIME type, bounded streaming reads, and format-specific minimum/maximum byte limits fail closed. Existing saves and ambiguous recovery evidence are not silently overwritten.
- Re-audited SAF grant selection in `MainActivity`: both read/write flags are required; the new grant and directory setup are completed before the stored URI changes; the old grant is released only after the new selection is committed; failed setup releases only newly added grant modes. Missing/revoked grants are reported without deleting existing files.
- No new confirmed source-level data-loss defect was established in this pass, so no speculative code change was made.
- Latest observed CI run `47333895616` passed all four applicable jobs: Rust checks, ARMv7/x86_64 native ABI + ELF/JNI checks, Android JVM tests plus SAF instrumentation-source compilation. The APK job was skipped.
- This remains source/host validation only. The SAF instrumentation suite has not been executed against a physical Android device or OEM DocumentsProvider; provider-specific rename semantics, actual process-death recovery, low-storage behavior, and revoked-grant lifecycle remain open device/provider gates.
- Phase 1 is therefore still open. Continue with Android storage lifecycle edge cases, then JNI/GLES/workers; do not build an APK until source/CI gates are closed and explicit build authorization is received.


## Session checkpoint — storage lifecycle and JNI boundary audit (2026-12-04)

- Confirmed CI run `47335222068` completed successfully on commit `8e7d684ba295d8dcb4dd7abb7cd5da80df1b28d3`. The first Android JVM/instrumentation compile attempt failed only because Maven Central returned HTTP 429 for uncached dependencies; retrying the failed job succeeded. Rust and ARMv7/x86_64 ABI/ELF/JNI jobs were green on the original attempt. APK packaging remained skipped.
- Continued the SAF permission lifecycle source audit: persisted read/write grant checks, revoked-grant reporting, re-selection, and new-grant-before-old-grant-release ordering were reviewed. Existing instrumentation source covers simulated provider denial/reselection and read-only/sync failures, but not a real OEM provider or low-storage volume.
- Re-checked process-wide SAF transaction locking: ordinary reads/writes/listing acquire the shared reentrant lock; Rust snapshot transactions hold it from begin through end on the same synchronous JNI-calling thread. The JNI adapters clear pending Java exceptions before calling the unlock method and report unlock failure instead of hiding a potentially stranded lock.
- Re-audited the NativeTerrainBridge Java API and Rust JNI exports: direct-buffer capacity and output-array length checks, bounded mesh slice, synchronous buffer lifetime, session mutex serialization, frame/memory array lengths, JNI array conversion, and owner-thread close constraints. No new confirmed Java/native lifetime or bounds defect was established in this source pass.
- JNI teardown and owner-thread behavior still require runtime stress on device; source inspection does not establish concurrent native-destroy safety outside the serialized Java API contract. No global JNI references or retained direct-buffer pointers were found in the reviewed bridge path.
- Current status: SAF source-level review and JNI source audit advanced; Android real-provider/process-death tests, low-storage/provider disappearance, JNI repeated init/close and concurrent teardown, GLES driver/context-loss tests, worker stress, and ARMv7 performance/thermal measurements remain open or hardware-blocked. No APK was built and PR #1 remains Draft/unmerged.


## Session checkpoint — SAF resume lifecycle and JNI/GLES continuation (2026-12-04)

- Re-read the current PR head, changed-file list, ordered worklist, and CI before editing. The preceding head `12ad726657e35e01bc1cb9445522601e05682ff4` had a successful CI run `47337124685`.
- Closed a small confirmed Android lifecycle gap in `MainActivity`: persisted SAF permission status was refreshed during initial activity creation and folder selection, but not when returning to the foreground after a permission had been revoked in Settings or by the provider. Added a resume-time grant check that reports missing/revoked read-write access while leaving a valid selection's current status untouched; this avoids overwriting a more useful folder-picker/setup failure message from `onActivityResult`.
- CI run `47337648226` passed on commit `a3006cec8d6a61a8ca56a5597ba35c2558cebf82`: Rust formatting/check/Clippy/tests, Android JVM tests, SAF instrumentation-source compilation, ARMv7/x86_64 native builds, and ELF/JNI export checks. APK packaging was skipped.
- Continued JNI review across the exported NativeTerrainBridge methods: every ordinary session operation validates a nonzero handle, takes the session mutex, and is serialized by synchronized Java methods plus the first-owner-thread check. The direct-buffer API validates writable/direct/capacity/position/limit in Java and capacity/address/array length in JNI; upload acknowledgement remains separate from payload transfer and occurs only after GLES success.
- Continued worker review: mesh task and result channels are bounded, queue-full submission is nonblocking, workers do not own World/GLES/JNI state, and shutdown closes channels/signals cancellation before joining. Generation and mesh result application remains world-owner-thread work with revision/epoch validation. No new confirmed source-level lifetime, queue, or stale-result defect was found in this pass.
- Current PR head is now `a3006cec8d6a61a8ca56a5597ba35c2558cebf82`, open and Draft. Device-only gates remain open: real SAF provider behavior and process-death recovery, grant revocation/reselection on Android, low-storage/provider disappearance, repeated JNI init/close and concurrent teardown, GLES driver/context-loss/pause-resume stress, worker saturation under device load, and ARMv7 performance/thermal measurements. No APK was built and no merge was performed.


## Session checkpoint — diagnostic APK readiness preparation (2026-12-04)

- Re-read the current PR head, changed-file list, engineering worklist, Android Gradle configuration, manifest, native library packaging paths, and the complete manual APK workflow before changing CI.
- Confirmed the manual-only `workflow_dispatch` job already performs the intended diagnostic pipeline: ARMv7 and x86_64 Rust shared-library builds; JNI/ELF checks; staging into Android `jniLibs`; Android JVM tests; debug and instrumentation APK assembly; SAF instrumentation on an API 35 x86_64 emulator; APK package/ABI/debug-signature verification; and artifact upload with 14-day retention.
- Found a coverage gap in CI preflight: `NativeTerrainBridge` JNI exports were checked on both ABIs, but the three active `MainActivity` JNI exports were not all verified on both ABIs. Expanded both the regular native-check job and the manual APK preflight to verify `nativeSmoke`, `nativeStorageRoundTrip`, and `nativeGenerationStorageRoundTrip` against Java declarations and both native libraries.
- CI run `47339300017` passed on this commit: Rust format/check/Clippy/tests, Android JVM tests plus SAF instrumentation-source compilation, ARMv7/x86_64 native builds, and ELF/JNI checks. The APK job was skipped as expected for a pull-request event.
- Current PR head: `9dd9f034813aebba34fc357cd4ab98b78f65eb71`. No APK build or emulator instrumentation was started. PR #1 remains Draft and unmerged.
- Remaining work that cannot be truthfully completed without the diagnostic APK/target hardware: SAF emulator and physical-provider execution, physical-device JNI/GLES/worker lifecycle stress, process-death/provider-disappearance/low-storage checks on a real provider, and ARMv7 performance/thermal measurements.
- The first diagnostic APK build is therefore prepared, with source/CI preflight green. Await explicit user authorization before triggering the manual workflow; keep release readiness blocked until the diagnostic results are reviewed.


## Session checkpoint — SAF instrumentation grant diagnosis (2026-12-04)

- Retrieved the full log for failed Android smoke run `47342535009` (job `145073795582`). The emulator reported `SecurityException: UID 10148 does not have permission` for the test DocumentsProvider tree URI; all 24 instrumentation tests were blocked at provider access, so this run did not validate the SAF storage behaviors themselves.
- Important scope note: that workflow checked out merge commit `17d7bf8e2b10696d5442a38f1538c2bc04aee934`, whose PR side was the earlier `dc4891dc` grant change. It did not include the later change that grants the tree URI to both instrumentation and target package identities.
- The current PR head includes the dual-package grant change, but no workflow run associated with that head was returned during this checkpoint. Therefore the new grant change remains unverified; do not treat the old failure as proof that the newer change fails, or as proof that it succeeds.
- Reviewed the current test APK manifest and test setup. The provider is declared only in `src/androidTest/AndroidManifest.xml`, exported with `grantUriPermissions=true` and protected by `MANAGE_DOCUMENTS`; the test setup currently grants read/write/prefix access to the instrumentation package and, when distinct, the target package before calling provider controls.
- No production SAF permission policy was weakened and no speculative source change was made. Next step: obtain a CI run on the current PR head and inspect its instrumentation result before making another permission change. APK packaging remains unauthorized; PR #1 remains Draft and unmerged.


## CI guardrail correction — diagnostic APK authorization (2026-12-04)

- Re-read `.github/workflows/ci.yml` and found its Android smoke job condition included both `workflow_dispatch` and `pull_request`. This contradicted the documented manual-only authorization gate and caused PR updates to assemble debug APKs and start emulator instrumentation automatically.
- Corrected the job condition to `github.event_name == 'workflow_dispatch'` only. Ordinary PR CI remains limited to Rust checks, Android JVM tests/SAF source compilation, and ARMv7/x86_64 native ABI/JNI checks; diagnostic APK packaging/emulator execution now requires an explicit manual dispatch.
- An already-running PR workflow from the previous head may finish under its original workflow definition; this change prevents subsequent PR runs from starting that APK job. No manual workflow dispatch was initiated.


## SAF instrumentation root-cause refinement (2026-12-04)

- Latest ordinary PR CI on `56ad9bf6` passed all non-packaging jobs: Rust format/check/Clippy/tests, Android JVM storage tests plus instrumentation source compilation, and ARMv7/x86_64 native ABI/JNI checks. The diagnostic APK job was skipped under the corrected manual-only gate.
- Reviewed the complete SAF test provider, its manifest, test setup, and Android framework implementation. `DocumentsProvider.attachInfo` requires both read and write permissions to be `android.permission.MANAGE_DOCUMENTS`; Android documents this as system-only and directs applications through `ACTION_OPEN_DOCUMENT` / `ACTION_OPEN_DOCUMENT_TREE` so the system can issue the narrow URI grant.
- The current test setup tries to manufacture that grant directly with `Context.grantUriPermission`, and the test provider is missing the `android.content.action.DOCUMENTS_PROVIDER` intent filter. Although it implements `queryRoots()`, DocumentsUI cannot discover it as a picker root without that filter. This is the likely structural flaw behind the persistent URI-grant failures; the prior dual-package grant was not a valid substitute for the system picker flow.
- Updated `docs/SAF_TEST_MATRIX.md` to mark the direct-grant setup invalid and specify the correct test-only approach: expose the test provider as a DocumentsProvider root, select it via the system tree picker, persist the returned grant in the requesting test package, and exercise storage with that same package context. Keep production `MANAGE_DOCUMENTS` protection intact.
- Next source task: implement that picker-based instrumentation harness and update the grant-revocation case to use persisted-grant lifecycle. Then run ordinary PR CI (which compiles instrumentation source but does not package an APK). The picker flow still requires the separately authorized diagnostic run for runtime proof; no manual dispatch, APK build, merge, or device-performance claim was made.


## Picker-based SAF harness implementation checkpoint (2026-12-04)

- Replaced the synthetic `Context.grantUriPermission` setup with instrumentation that launches Rustoria's actual `MainActivity`, taps its **Choose storage folder** action, completes the Android `ACTION_OPEN_DOCUMENT_TREE` picker for the test provider root, and reads the persisted URI from Rustoria's own preferences. The test uses the target app context that received the picker grant.
- Added the `DOCUMENTS_PROVIDER` intent filter to the androidTest-only provider while retaining its required `MANAGE_DOCUMENTS` protection. Added AndroidX UI Automator and test-core dependencies to drive the real picker. The revocation/reselection case now releases the persisted grant and repeats the app's picker flow instead of synthesizing a replacement grant.
- A first compile run failed because one revocation-test call still referenced the old helper name. Fixed that stale reference. The subsequent run on current PR head `f752d5ddf954bdbe63eb3ebaf38009967509b6f5` passed: Rust formatting/check/Clippy/tests; Android JVM tests and `compileDebugAndroidTestJavaWithJavac`; ARMv7 and x86_64 Rust builds; ELF/JNI export checks. The Android smoke APK job was skipped as required for a pull-request event.
- The successful Android CI step ran only `testDebugUnitTest` and `compileDebugAndroidTestJavaWithJavac`; it did not assemble an APK or execute instrumentation on an emulator. Thus picker UI automation, actual persisted URI grants, SAF read/write behavior, and revocation recovery remain runtime-unverified.
- Next gate: obtain explicit authorization before manually dispatching the diagnostic APK/emulator workflow. After runtime SAF results are reviewed, continue with the remaining provider failure/recovery matrix and device-specific checks. PR #1 remains Draft and unmerged.


## Session checkpoint — explicit SAF root selection and latest CI (2026-12-04)

- Latest CI run `47348089921` completed successfully on source head `1ab70b318ad0c37e8320dea05bcca4c34b027864`: Rust format/check/Clippy/tests, Android JVM storage tests plus `compileDebugAndroidTestJavaWithJavac`, and ARMv7/x86_64 native builds with ELF/JNI export checks all passed. The APK/emulator job was skipped as intended for a pull-request event.
- Re-reviewed the SAF picker helper and found a test determinism gap: it accepted a visible `Use this folder` action before proving that the named test provider root had been selected. The later URI-authority assertion would catch a wrong selection, but only after the picker had already accepted the default root.
- Tightened the helper to open the DocumentsUI roots list, explicitly select `Test internal storage`, and only then confirm `Use this folder`. Missing root or confirmation controls now fail with a specific assertion. The URI authority assertion remains as a second independent guard.
- Updated `docs/SAF_TEST_MATRIX.md` to remove stale claims that direct grants are still in use and to distinguish implemented/compiled picker and revocation tests from runtime-verified behavior.
- This source change is awaiting its own CI result. No APK was packaged, no emulator was started, and no merge was performed. The real picker/grant path, OEM DocumentsProvider behavior, process-death recovery, low-storage handling, JNI/GLES lifecycle stress, and ARMv7 performance/thermal measurements remain unverified.


## Session checkpoint — GPU/JNI/worker audit and CI confirmation (2026-12-04)

- Reviewed the full GLES upload/replace/evict/deferred-delete paths, including failed buffer allocation/upload/deletion, staged replacement rollback, fixed retirement-table bounds, payload-byte accounting, and context-bound cleanup. No new confirmed source defect was found. The 24 MiB cap applies to tracked VBO payload, with a full replacement slot reserved; driver allocation overhead is not measured.
- Reviewed JNI session ownership and the direct-buffer boundary: Java serializes operations/close on one owner thread; native calls validate handles, array lengths, direct-buffer address/capacity, and packed payload bounds; Rust holds the session mutex during the synchronous write; Java acknowledges only after successful GLES upload. Runtime teardown races still require device stress.
- Reviewed frame pacing and GLES-thread workload: terrain ticks are throttled separately from display-paced draws; upload/removal work is budgeted; visible GPU chunks and deletion notifications are bounded; CPU generation/meshing and storage are kept off the GLES thread. Telemetry is explicitly display-interval estimation, not GPU timer data.
- Reviewed generation and mesh worker lifecycle: fixed worker/queue capacities, nonblocking submission, cooperative generation cancellation, shutdown joins, immutable mesh snapshots, target/neighbor revision validation, epoch checks, and dirty-chunk eviction protection. Memory telemetry uses saturating arithmetic and conservative worker payload estimates while excluding allocator/map and driver overhead.
- Tightened the SAF picker helper to select the named test root before accepting the folder. Source commit `a5581d1` passed all applicable jobs in CI run `47348765199`; latest documentation/source head `33813d7` passed all applicable jobs in CI run `47348824136`. Both runs passed Rust checks, Android JVM tests plus SAF instrumentation-source compilation, ARMv7/x86_64 native builds and ELF/JNI checks. The manual APK/emulator job was skipped in both runs by design.
- No new source-level defect was confirmed in the GPU/JNI/worker pass, so no speculative runtime changes were made. Remaining blockers are runtime-only: picker/grant execution on emulator, OEM provider and process-death behavior, actual GLES context-loss/deletion behavior, device worker stress, and target ARMv7 memory/frame/thermal measurements.
- Current PR head: `33813d70f6dfc038381a445243fa85973f1bc03e`. PR #1 remains Draft and unmerged. No APK packaging, emulator execution, or physical-device test has been started.


## Session checkpoint — persistence and SAF transaction audit (2026-12-04)

- Re-audited `AtomicDocumentReplacement` transitions for target-only, temp-only, backup-only, target-plus-backup, temp-plus-target, and temp-plus-backup states. Ambiguous target/backup pairs remain fail-closed; backup-only recovery validates format-size bounds before promotion; temporary cleanup remains best-effort and does not replace the primary error.
- Reviewed provider operations in `WorldDocumentStorage`: shared reentrant transaction lock covers reads, writes, listings, folder creation, and the full JNI snapshot transaction; provider rows require usable names/IDs and correct MIME type for selected documents; reads and writes enforce format-specific minimum/maximum sizes; chunk listings and manifest input are bounded. Rename/delete/provider exceptions are surfaced as actionable IO failures.
- Rechecked Rust snapshot commit semantics: generation files are staged and read back before the manifest commit point; old generations are retained; failed manifest commits do not acknowledge dirty chunk revisions. `WorldSession::close` stays open/retryable after failed saves. Save queue coalesces per-world work, upgrades priority, preserves one in-flight writer, rejects stale completions, and avoids tight-loop retry after failure.
- Confirmed JVM and instrumentation source coverage for truncated targets/backups, partial-copy rename behavior, staging create/write/sync failures, install/rollback failures, backup cleanup failure, missing/revoked permissions, read-only provider, manifest recovery, and re-selection. The instrumentation suite is compiled but still not executed on an emulator.
- Latest CI run `47349348253` passed on checkpoint head `f9cf9a710a3a0bc5d6eb2f0ebfb3432aff740b2f`: Rust formatting/check/Clippy/tests; Android JVM tests and SAF instrumentation-source compilation; ARMv7/x86_64 native builds and ELF/JNI export checks. APK packaging remained skipped.
- Format-size validation does not prove checksums or semantic integrity. Real provider copy/delete behavior, process-death recovery, low-storage and provider-timeout behavior, and Android URI-grant execution remain device/provider gates; do not mark these passed from source tests.


## Session checkpoint — gameplay regression repairs and source CI (2026-12-06)

- Resumed from the current PR head and inspected the latest failed CI run. The reported Clippy failure was limited to two complex snapshot-loader return signatures; introduced the private `LoadedSnapshot` alias without changing the loader contract.
- The next full workspace test run exposed four gameplay regressions. Corrected the block-placement test fixture to provide a backing face after mining, so placement is tested against a real target. Tightened voxel AABB maximum-face checks so exact face contact is not treated as overlap, and corrected collision assertions to verify bounded movement up to (but not through) walls/streaming boundaries rather than incorrectly requiring zero movement.
- Latest source commit: `dfcf915ec1b1045408957963e9c985734a61b903`. CI run `47675407926` passed Rust formatting, workspace check, Clippy, all workspace tests, Android JVM storage tests, SAF instrumentation-source compilation, ARMv7 and x86_64 native builds, and ELF/JNI export checks. The APK job was skipped as intended for a pull-request event.
- No APK was packaged, no emulator/device instrumentation was executed, and no performance or GLES runtime result is claimed. The manual diagnostic APK workflow remains a separate gate; physical ARMv7 SAF-provider, EGL/context-loss, JNI lifecycle, worker stress, and performance/thermal checks remain outstanding.


## Phase G — authoritative gameplay world integration (active)

- [x] Record the single-authoritative-world decision and migration acceptance gates in `docs/AUTHORITATIVE_WORLD_OWNERSHIP.md`.
- [x] Add `GameplayWorldAccess` as a scoped, simulation-thread contract. The engine implementation routes edits through `TerrainRuntime::set_block`, preserving lifecycle checks, dirty tracking and mesh invalidation.
- [x] Add `GameSession` entry points for ticking, ray targeting, mining, placing and atomic snapshot construction against an explicitly supplied world.
- [x] Add `GameplayController::frame_with_world` so a frame can read and edit the supplied runtime-owned world rather than the legacy embedded session copy.
- [x] Remove the duplicate live world from the production native path: `NativeTerrainSession` now creates `GameSession::new_without_world`, and a regression test asserts no embedded world exists.
- [ ] Remove the optional legacy world and old world-owning `GameSession` methods after isolated tests and migration callers move to explicit world access.
- [x] Integrate the controller and terrain runtime into one native simulation owner. The Android renderer calls this owner through JNI; a runtime-backed test verifies collision uses streamed chunks.
- [x] Add runtime-backed collision, mining and placement tests through `NativeTerrainSession`, asserting the edited blocks and inventory changes are visible in the runtime world.
- [ ] Extend runtime-backed tests to cover rejected edits, boundary-neighbor remesh scheduling and dirty-save eviction protection.
- [x] Build stable-key player/world snapshots from the same runtime world used by rendering; tests verify runtime block edits and player data are included without persisting transient mod IDs.
- [x] Add a generation-store commit path for the authoritative runtime snapshot; capture chunk revisions before commit and acknowledge them only after the manifest commit succeeds.
- [x] Restore committed stable chunks and player state into a fresh `TerrainRuntime`; tests verify the world block, player transform, resident lifecycle and worldless session after reopen.
- [x] Add explicit legacy numeric-ID mappings for old world chunks and player inventories; missing, duplicate and unknown mappings fail closed.
- [ ] Wire stable save/load to the Android SAF adapter through a background worker; verify real provider close/reopen without blocking the render thread.
- [x] Run formatting, workspace check, Clippy, all Rust tests and Android ARMv7/x86_64 native CI. CI run `47773431958` passed all these gates, including Android Java compilation and JNI/ELF export verification. The APK job was skipped intentionally.
- [ ] Physical ARMv7 device validation, real Android SAF provider close/reopen, GPU/EGL lifecycle stress and performance/thermal measurements remain separate gates.

**Current caveat:** the native production path uses a worldless `GameSession`; `TerrainRuntime` is the single live world owner. Stable-key generation commit and restore are covered by Rust tests, including legacy numeric-ID mapping. The optional legacy embedded-world API remains for compatibility and must be removed after its callers migrate. Android SAF save/load is not yet wired to a background worker, and the renderer remains a flat-color prototype without hand/tool or full inventory/pause panels. No physical ARMv7 device test has been performed.

- [x] Make `NativeTerrainSession` own the Rust gameplay controller beside its `TerrainRuntime`; its gameplay frame uses the runtime as the supplied world authority.
- [x] Add an allocation-free JNI gameplay-frame entry point and owner-thread Java wrapper. The diagnostic GLES preview now forwards accumulated touch-look deltas from the UI thread to Rust on the GL/session thread.
- [x] Add a basic touch movement pad, jump/mine/place buttons, inventory/pause/resume controls, and forward their state to Rust on the GL/session owner thread.
- [x] Replace the diagnostic terrain orbit with a first-person camera driven by Rust player position/yaw/pitch through one reusable direct ByteBuffer; update the terrain streaming center from the player's chunk.
- [x] Draw a targeted-block wireframe outline from Rust raycast hit coordinates using a reusable bounded GLES VBO.
- [x] Add a nine-slot hotbar UI with Rust-driven selection and item counts, transported through the reusable direct buffer.
- [ ] Render the player hand/tool and finish the full inventory/pause HUD panels; the current interface is still a gameplay prototype.


**Validated source checkpoint:** `6082c5b8808e6284b76f9c1d65b6127321faaa2e` — CI run `47773431958` succeeded for Rust formatting/check/Clippy/tests, Android JVM tests and Java compilation, ARMv7 and x86_64 native builds, and JNI/ELF export checks. No APK was built and no physical device test was performed.


**Latest save-commit checkpoint:** `40cf330695be94b594bd8d3fa55397337f308b8c` — CI run `47774188666` passed Rust formatting, workspace check, Clippy, all Rust tests (including generation commit/reopen and dirty-revision acknowledgement), Android Java/JVM compilation, ARMv7/x86_64 native builds and JNI/ELF export checks. APK packaging remained skipped.


**Worldless native-session checkpoint:** `284d0ff5f9ef9b621916b83945dce7c53e9f4820` — CI run `47775049815` passed Rust format/check/Clippy/tests, Android JVM and app Java compilation, ARMv7/x86_64 native builds, and JNI/ELF exports. The native session test verifies that production `GameSession` has no embedded world. APK packaging was skipped.


**Latest integrated gameplay/world checkpoint:** CI run `47779282727` passed Rust formatting, workspace check, Clippy and all tests, including worldless native sessions, stable-key chunk/player save/restore, legacy numeric-ID migration, hotbar reporting, biome/ore/tree generation and runtime world restoration. Android JVM/Java compilation, ARMv7/x86_64 native builds and JNI/ELF checks also passed. APK packaging was skipped.


## CI failure triage and source corrections (2026-12-07)

The first CI run on commit `52a0a4343fcb7b5826b3fd366942d8f74ce583b9` was `47783850542`. It exposed three independent source failures:

- Android Java compilation: the static `TerrainRenderer` referenced the outer Activity's `storageUnavailable` field. The state is now passed explicitly into the renderer constructor and stored there.
- Rust compilation: `commit_current_world` called the snapshot builder without its required `WorldMetadata` argument and called a removed revision-acknowledgement method. It now supplies the session-pinned metadata and uses `TerrainRuntime::mark_chunk_saved`, which validates the saved revision before clearing dirty state.
- Rust formatting: applied the exact rustfmt changes reported by the failed CI log across the affected engine/world source files, including the new import grouping.

Corrections were committed on the existing Draft PR branch. No APK packaging, emulator run, device test, or manual validation was started. These source corrections are not marked validated until a subsequent CI run provides observed results.


## Mod capability-permission foundation (2026-12-07)

Implemented on the active Draft PR branch:

- Added a stable, bounded `ModCapabilities` bitset to `rustoria-mod-api`. Unknown permission bits are rejected; the default set is empty/deny-all.
- Upgraded the binary mod manifest writer to format v2 with an explicit requested-capabilities field.
- Kept a compatibility reader for format v1. Legacy manifests decode with no requested permissions, so the migration cannot silently grant new host access.
- Added loader APIs to inspect requested permissions and resolve explicit grants. A caller cannot grant a capability the package did not request; an unknown package is rejected.
- Added source-level unit cases for bit validation, v1 compatibility, v2 round-trip, deny-by-default, and grant-subset enforcement.

This is a permission-contract milestone only. No WASM runtime is linked and no mod code is executed. Runtime host-call enforcement, user-facing permission prompts, package signature verification, archive extraction, fuel metering, and Android ARMv7 runtime validation remain open. The batch is intentionally queued for the next planned validation pass; no tests were run during this implementation batch.


## WASM import permission enforcement (2026-12-07)

Extended the mod permission batch so the declared manifest request is checked against each imported Rustoria host function before a package is admitted or its module binary is revalidated. `get_tick`, `log`, `random_u32`, and content registration imports map to explicit capability bits; missing capability requests fail closed. Added a dedicated game-state-read capability. This remains static import validation only: it does not meter instructions, enforce grants at runtime, or execute WASM. Source tests were added but intentionally deferred to the next batch validation.


## Batch validation checkpoint — mod permissions (2026-12-07)

CI run `47788558461` executed after the first permission implementation batch:

- `cargo fmt --check` failed only on formatting in the three new/modified mod API, manifest, and loader files. Those exact rustfmt changes were applied, and the follow-up test fixture was corrected to contain the actual WASM magic/version bytes rather than escaped backslash characters.
- Android JVM storage/SAF unit tests passed in that run.
- Android ARMv7 and x86_64 native ABI/ELF/JNI checks passed in that run.
- Workspace check, Clippy, and Rust tests were skipped because the formatting step failed first.
- APK packaging was skipped as required.

The formatting and fixture corrections are now committed after that run. No subsequent CI run is currently associated with the latest HEAD, so Rust compilation and unit-test status for the permission batch remain unverified. The next planned validation should run formatting, workspace check, Clippy, and tests together; no APK/device test is authorized by this checkpoint.


## Product direction decision — built-in Rust content only (2026-12-07)

- [x] Retire external mod loading and WASM execution from the Rustoria product scope.
- [x] Remove mod API, manifest, and loader crates from the active Cargo workspace; keep their source directories excluded as historical reference until a separate deletion review.
- [x] Restrict runtime block registration to the `rustoria:` namespace and explicit stable built-in IDs. The old external ID range is retained only to recognize legacy save data during migration.
- [x] Add a compiled-in base item catalogue and starter crafting recipes in `rustoria-content-registry`.
- [x] Wire the built-in catalogue into native session construction and validate every item texture key against the material atlas.
- [x] Add the first Rust-owned tool family: wooden, stone, and iron pickaxes with deterministic recipes and registered mining/durability metadata.
- [ ] Expand tool families, integrate instance wear and held-mining progress, then continue with entities, biomes, structures, and progression.
- [ ] Unify the current numeric gameplay inventory with the stable content-key item registry and persist both without losing existing worlds.
- [x] Add a deterministic, versioned fingerprint over built-in blocks, textures, materials, items, and recipes.
- [x] Embed the fingerprint in a backward-compatible v2 world-metadata record while retaining v1 decoding.
- [x] Expose legacy/unknown versus matching/mismatching fingerprint status; do not reject a world solely because its fingerprint differs.
- [x] Bind newly committed snapshots to the current built-in fingerprint only when no fingerprint is already stored; preserve an existing mismatch for explicit compatibility handling.
- [ ] Preserve legacy world/player saves; unknown legacy external-content keys must fail closed and must never be silently replaced.

**Validation status:** source edits are committed but not yet compiled or tested. No APK, emulator, or device test was started. The next validation checkpoint is after the catalogue is wired into engine startup and the active workspace references have been audited.


## CI checkpoint — built-in catalogue integration (2026-12-07)

- [x] Run 1406 / commit f0aec416: Rust formatting, workspace check, Clippy with warnings denied, and the full workspace test suite passed.
- [x] Android JVM storage transaction tests and SAF instrumentation compilation passed.
- [x] Android ARMv7 and x86_64 native engine builds passed; native ELF/JNI export verification passed.
- [x] Android smoke APK remained skipped. No APK was packaged and no physical-device test was started.
- [x] Corrected the refresh-rate hysteresis test to respect its eight-stable-frame ramp-up and corrected the metadata test to use an actually unsupported terrain algorithm version.

**Current gate:** source/CI checkpoint is green. Gameplay remains an early engine prototype; built-in content still needs inventory unification, catalogue fingerprinting, broader recipes/tools/entities/biomes, and integration into the actual Android gameplay renderer/UI.


## CI checkpoint — catalogue fingerprint batch (2026-12-07)

- [x] Run 1410 / commit 739b678a: formatting, workspace check, Clippy, and the full Rust workspace test suite passed.
- [x] Android JVM storage transaction tests and SAF instrumentation compilation passed.
- [x] Android ARMv7 and x86_64 native builds plus ELF/JNI export verification passed.
- [x] Android smoke APK remained skipped; no APK was packaged and no device test was started.
- [x] The built-in catalogue fingerprint is deterministic across registration order and changes when registered content changes.

**Remaining save-compatibility work:** embed the fingerprint/version in world metadata, define mismatch and migration policy, then unify numeric gameplay inventory with the stable content-key item registry before expanding persisted item families.


## CI checkpoint — world content fingerprint persistence (2026-12-07)

- [x] World metadata v1 remains readable and retains its original 19-byte encoding when no content fingerprint is present.
- [x] World metadata v2 stores the built-in content schema version and 64-bit fingerprint in a bounded 29-byte record.
- [x] Stable snapshot creation adds the current fingerprint to legacy/unbound metadata, while preserving any already-recorded fingerprint.
- [x] Native sessions expose an optional compatibility result: legacy/unbound is unknown, matching is true, and mismatch is false. A mismatch does not prevent loading.
- [x] Run 1418 / commit 68084417: Rust formatting, workspace check, Clippy, and full Rust tests passed.
- [x] Android JVM storage transaction tests and SAF instrumentation-source compilation passed.
- [x] Android ARMv7 and x86_64 native builds plus ELF/JNI export checks passed.
- [x] APK packaging remained skipped; no APK or device test was started.

**Next implementation batch:** unify the numeric gameplay inventory with the stable ContentKey item catalogue. The current StableBlockInventory persists block keys, while ItemRegistry and ContentInventory are still a separate item-and-recipe layer; do not describe them as unified until the bridge and save migration are implemented and tested.


## CI checkpoint — stable item inventory foundation (2026-12-07)

- [x] Added explicit optional block bindings to compiled-in item definitions; each block has at most one canonical placeable item.
- [x] Added a stable-key inventory snapshot with selected-hotbar state, registry validation, and registered-stack insertion.
- [x] Added strict adapters between the legacy block-only runtime slots and stable item keys. Unknown blocks fail closed, and non-block items cannot be coerced into blocks.
- [x] Added the bounded, checksummed RITM stable item-inventory codec. It resolves item keys against the active ItemRegistry and enforces each item's registered stack limit.
- [x] Bumped the built-in content schema/fingerprint version to 2 so block-item binding changes are represented in save compatibility checks.
- [x] Run 1433 / commit c4b407bf: rustfmt, workspace check, Clippy with warnings denied, and full Rust workspace tests passed.
- [x] Android JVM storage/SAF checks passed; Android ARMv7 and x86_64 native ABI and ELF/JNI checks passed.
- [x] APK packaging remained skipped.

**Important remaining integration:** GameSession still uses the legacy numeric block inventory and PlayerSave v3 still writes StableBlockInventory. The new stable item inventory codec is implemented and validated but is not yet the authoritative gameplay/save path. Next: introduce the content-aware player-save format and migrate session operations to ContentInventory without breaking v2/v3 saves.


## CI checkpoint — content-aware player save format (2026-12-07)

- [x] Added RPLY v4 ContentPlayerSave with the stable RITM item-inventory payload, preserving player motion, tick, survival state, and selected hotbar.
- [x] V4 decoding validates the outer checksum and declared lengths, validates the stable item inventory against the active ItemRegistry, and reuses the established v2 player/survival validator.
- [x] Added a strict v2/v3 block-inventory conversion helper for v4 migration. It succeeds only for blocks with explicit built-in item bindings; unsupported legacy content fails without substitution.
- [x] Added round-trip tests containing both placeable blocks and non-block items, plus unknown-key, checksum, and legacy conversion tests.
- [x] Run 1440 / commit 8b1d8a63: rustfmt, workspace check, Clippy with warnings denied, and all Rust workspace tests passed.
- [x] Android JVM storage/SAF tests passed; ARMv7 and x86_64 native ABI/ELF/JNI checks passed; APK packaging remained skipped.

**Remaining integration gate:** GameSession still owns the block-only Inventory, so the new RPLY v4 format is currently a validated save API, not yet the session's automatic save/load format. Next: move session inventory operations to ContentInventory, wire v4 save/load through NativeTerrainSession, and keep v2/v3 loading as explicit backward-compatibility paths.


## Session-to-v4 migration bridge (2026-12-07)

- [x] Add an explicit `GameSession::migrate_block_inventory_to_content_save` boundary that converts the current legacy block inventory into the RPLY v4 `ContentPlayerSave` model using caller-supplied block and item registries.
- [x] Add regression coverage for v4 encode/decode of a registered placeable item, preservation of player/tick/survival/hotbar state, and non-mutating conversion semantics.
- [x] Add a fail-closed regression for an occupied legacy block with no registered item binding; the live session inventory remains unchanged.
- [ ] Do not switch NativeTerrainSession's committed save format yet: the live GameSession inventory is still block-only and the committed loader still handles v2/v3 only. The next integration step must add a v4-aware committed load path that can restore all registered item types without coercing non-block items into blocks, while retaining v2/v3 migration.
- [ ] Run formatting, workspace check, Clippy, and full Rust tests after this implementation batch. Android JVM/native ABI CI remains required after Rust integration; APK packaging and device testing remain deferred.

**Current status:** source bridge committed as `6f611d45e24fe61ffb6ae5cffdd9d2253e7da77d`. This is a tested-in-source candidate pending CI; no test result is claimed yet. RPLY v4 is still not the automatic NativeTerrainSession save/load format.


## Content inventory migration utilities (2026-12-07)

- [x] Added a version-aware decode_content_player_save path for RPLY v2, v3, and v4. V2 numeric external block IDs require explicit mappings; v3 stable block IDs require registered placeable-item bindings; v4 preserves non-block items directly.
- [x] Added regression coverage for explicit v2 migration, rejection of unmapped legacy IDs, v3 stable-block migration, and v4 non-block item preservation.
- [x] Added selected-stack access and safe one-item consumption to ContentInventory, including empty-slot and final-item removal behavior.
- [x] Run 1447 / commit 2bebb4c: Rust format/check/Clippy/full workspace tests passed for the version-aware migration decoder. APK packaging remained skipped.
- [x] Run 1449 / commit ef50b54: Rust format/check/Clippy/full workspace tests passed; Android JVM storage/SAF tests passed; ARMv7 and x86_64 native builds and ELF/JNI checks passed. APK packaging remained skipped.
- [ ] Integrate ContentInventory as the authoritative live GameSession inventory; migrate mining, placement, hotbar, HUD and save/load paths to it.
- [ ] Wire the v4-aware committed load path into NativeTerrainSession and Android SAF world open/save. Preserve v2/v3 migration without coercing non-block items into blocks.
- [ ] Keep renderer inventory transport compatible while adding stable item identity/texture presentation; the current HUD still reports legacy block IDs/counts.
- [ ] APK, emulator instrumentation execution, physical ARMv7 gameplay, and performance/thermal validation remain separate gates.

**Current status:** the migration utility and inventory stack primitives are CI-validated, but RPLY v4 is not yet the authoritative live gameplay inventory/save path. Do not mark the inventory integration complete until the native session and HUD consume the same ContentInventory.


## Content inventory presentation bridge (2026-12-07)

- [x] Added deterministic one-based renderer indices for registered item keys. Index zero is reserved for empty slots; indices are derived from sorted registry keys and are not persisted.
- [x] Added reverse lookup from renderer index to the active item definition.
- [x] Added a validated 27-slot presentation snapshot containing item index and count; unknown items and invalid stack counts fail closed.
- [x] Added tests for deterministic indices across independently constructed catalogues, reverse lookup, empty slots, and unknown-item rejection.
- [x] Run 1452 / commit 824c691: Rust formatting, workspace check, Clippy, full Rust tests, Android JVM storage/SAF tests, ARMv7/x86_64 native builds, and ELF/JNI export checks passed. APK packaging remained skipped.
- [ ] Next: carry the content-item index/count snapshot through GameSession and GameplayController, then extend the JNI frame payload and Android HUD to render item identity/texture without falling back to numeric block IDs.
- [ ] After HUD transport is ready, make ContentInventory authoritative for mining, placing, hotbar selection, crafting, and RPLY v4 save/load in NativeTerrainSession.

**Current status:** renderer identity data is now available as a validated Rust-side snapshot, but the live frame/JNI/HUD still uses the legacy block-ID payload. The v4 inventory migration and renderer bridge are foundations, not yet a completed end-to-end inventory integration.


## Native gameplay HUD item-identity transport (2026-12-07)

- [x] Extended GameFrameReport with a renderer-facing 27-slot stable item-index/count snapshot and an explicit validity flag.
- [x] Added a content-aware frame wrapper that derives the snapshot through the built-in block/item registries without mutating the live legacy inventory; unmapped content remains invalid rather than receiving a guessed key.
- [x] Routed NativeTerrainSession gameplay frames through the content-aware wrapper.
- [x] Updated the JNI gameplay-frame payload to transport stable item presentation indices plus counts instead of raw numeric block IDs. The payload remains 67 floats and retains its existing selected-hotbar and count offsets, so the Android HUD count reader remains compatible.
- [x] Run 1456 / commit 0b6d6e2: Rust formatting, workspace check, Clippy, full Rust tests, ARMv7/x86_64 native builds, and ELF/JNI export checks passed.
- [ ] Android JVM storage/SAF job was blocked by Maven Central HTTP 429 rate limiting while downloading Kotlin/Guava dependencies. This is an external dependency-fetch failure, not a Rust or JNI compile failure; rerun when the repository endpoint is available.
- [ ] The current content-aware frame still derives item identities from the legacy block-only inventory. Next: move ContentInventory into GameSession as the authoritative live inventory and route mining, placement, selection, crafting, HUD and RPLY v4 persistence through it.
- [ ] Update the Java HUD to display item texture identity, not just counts; keep Android limited to input/rendering and platform storage.

**Current status:** stable item identities now cross the Rust gameplay-frame/JNI boundary, but non-block items are not yet live gameplay inventory. RPLY v4 is still not the automatic native-session save format. No APK was packaged and no device test was run.

## ContentInventory gameplay prerequisites (2026-12-07)

- [x] Add exact-key removal to ContentInventory so a reserved mined drop can be rolled back if the authoritative world edit fails.
- [x] Add selected-item-to-block resolution through the active registries; non-block items fail explicitly and are never coerced into runtime block IDs.
- [x] Add regression tests for rollback isolation, final-stack removal, missing-item rejection, placeable-item resolution, and non-block rejection.
- [ ] Next integration batch: make ContentInventory the authoritative inventory owned by GameSession; move mining/placement/hotbar/HUD to it and route RPLY v4 save/load through NativeTerrainSession.
- [ ] Run Rust format/check/Clippy/tests and Android JVM/native ABI checks after the session integration batch. APK packaging and device tests remain deferred.

Status: these APIs are integration prerequisites only. The live native gameplay session still uses the legacy block inventory until the next batch wires the content inventory end-to-end.

## Authoritative content inventory integration (2026-12-07)

- [x] `GameSession` now owns an optional `ContentInventory`; newly created native sessions initialize it and legacy loaded sessions migrate their block inventory on activation through registered block-item bindings.
- [x] Native gameplay frames now select hotbar slots from `ContentInventory`, mine blocks into stable item keys, place only items with registered block bindings, and publish renderer item-index/count snapshots from the live inventory.
- [x] Mining reserves capacity on a cloned content inventory before editing the world; failed or unchanged world edits do not mutate the live inventory.
- [x] Placement preflights item-to-block resolution and consumption on a clone before editing the world; non-block items are rejected without being consumed.
- [x] Added RPLY v4 player-state save/load APIs and a committed-generation loader that accepts v4 directly and migrates v2/v3 through the explicit registry/mapping path.
- [x] Native world snapshot commits now persist the authoritative content inventory as RPLY v4; native world loading restores it into the session.
- [x] Added regression coverage for live content mining and non-block item preservation through RPLY v4 save/load.
- [ ] Next integration batch: expose crafting-grid state and recipe execution through `GameSession`, then connect the Android HUD to stable item presentation metadata/textures rather than legacy block slots.
- [x] Add an end-to-end native committed-generation regression that verifies a non-block item is saved in RPLY v4 and restored after reopening the world.

Status: the native gameplay path now uses ContentInventory for hotbar, mining, placement, JNI item snapshots, and RPLY v4 persistence. The legacy `Inventory` type remains only for compatibility APIs and older isolated gameplay paths; Android texture rendering still needs the next UI integration pass.

## Inventory interaction primitives (2026-12-07)

- [x] Add validated slot swapping, partial/full stack movement, exact stack splitting, and arbitrary-slot consumption to `ContentInventory`.
- [x] Operations reject invalid indices, incompatible destination items, over-capacity moves, and invalid amounts without partial mutation.
- [x] Add regression tests for stack movement, splitting, consumption, invalid slots, and incompatible item stacks.
- [ ] Next: connect these primitives to a Rust-owned inventory/crafting UI state model and persist any in-progress crafting grid only after the save schema explicitly supports it.

## HUD item identity presentation (2026-12-07)

- [x] Freeze one-based base-game item presentation indices independently of BTreeMap registration order; reverse lookup uses the same frozen table and appends non-base items deterministically.
- [x] Update the Android HUD JNI decoder to read both item identity and stack count from the existing 67-float payload.
- [x] Display short base-game item labels in hotbar/inventory cells instead of counts without item identity.
- [ ] Replace the temporary Android label switch with a generated/versioned presentation table or texture metadata transport before expanding the base catalogue; the current renderer still uses text labels, not item sprites.
- [ ] Connect the 3x3 crafting grid and inventory transfer actions to Android touch UI; the Rust session API and transactional recipe execution are implemented but not yet exposed as player-facing controls.

- [x] Extract the starter HUD identity labels into a small Android presentation helper and add JVM unit coverage for all frozen base-game IDs plus unknown/empty IDs.

## Native crafting and inventory bridge (2026-12-07)

- [x] Expose crafting-grid insertion/return, return-all, one-recipe crafting, inventory stack movement/splitting, and slot swapping through `NativeTerrainSession`.
- [x] Add owner-thread Java bridge methods backed by dedicated JNI exports for those bounded Rust operations.
- [x] Extend both native ABI workflow symbol allowlists so ARMv7 and x86_64 checks verify the new JNI exports and matching Java declarations.
- [x] Add a native-session regression covering the bridge operations against the session-owned base catalogue.
- [x] Add a 3×3 Android crafting panel with Rust-backed recipe preview/output, tap-to-transfer full stacks into the first empty cell, per-cell return, and return-all. All native calls run on the GL/session owner thread.
- [ ] Add drag-and-drop/partial-stack gestures, item textures, and save-schema support for an in-progress grid before considering crafting polished or fully persistent.


Native crafting preview state: the owner-thread JNI bridge returns nine authoritative crafting-grid item/count pairs plus the matching recipe output pair. Android must render this snapshot rather than infer recipe validity from UI-side state.


## Resource and mining progression
- [x] Add stable block-drop overrides to the Rust item registry and route native content mining through them.
- [x] Add raw coal/raw iron items, fingerprint coverage, and HUD labels.
- [ ] Apply harvest-level requirements to block drops and integrate per-instance durability into the stable inventory/save schema.
- [ ] Add block hardness and hold-to-mine progress with bounded fixed-step updates.
- [ ] Add furnace/smelting gameplay and resource-processing recipes.
