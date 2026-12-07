

## Manifest-pinned session loading

Added `load_snapshot_for_manifest` so callers that have already selected and parsed a committed manifest can load exactly that generation without rereading the mutable manifest pointer. `WorldSession::load` now uses this path, removing a small selection/load race where two manifest reads could otherwise refer to different generations. A regression test was added for loading the earlier pinned generation after a newer generation is committed. The test has not been run.

## Bounded save scheduler core

Added `WorldSaveQueue` in the portable world crate. It enforces one active writer, bounded pending capacity, per-world request coalescing, priority upgrades, one follow-up request while a world is being saved, explicit full-queue reporting, and stale-ticket protection. Failed saves are surfaced without immediate retry loops so the application layer can retain dirty state and apply a deliberate retry/backoff policy.

This is not yet a worker or gameplay integration: it performs no I/O and creates no threads. The next step is an Android/application-owned worker that exclusively owns the session and SAF storage adapter, with lifecycle-aware shutdown and retry behavior. No tests or builds have been run for this change.

## Engine edit/save safety seam

`TerrainRuntime::set_block` now connects block edits to mesh invalidation and the streaming lifecycle. A changed chunk becomes `Dirty`, preventing memory-pressure eviction. The caller can acknowledge a specific revision through `mark_chunk_saved(position, revision)` only after the corresponding snapshot has been durably written. If a newer edit happened after that snapshot, the chunk remains dirty. This is an engine contract only: SAF persistence and the gameplay autosave scheduler still need to call it.

## Runtime edit and save orchestration

`TerrainRuntime::set_block` now fails closed unless the chunk is tracked in an editable lifecycle state. This prevents changing world data without the streaming manager being able to protect it from eviction.

`TerrainRuntime::save_dirty_chunks` now invokes the existing revision-aware world persistence routine and reconciles each successfully saved chunk from `Dirty` to `Resident`. If a later file write fails, earlier successful writes remain acknowledged while the failed and unsaved chunks remain dirty. The call is synchronous and must run on a storage worker, not the render thread.

This is still an engine integration seam, not gameplay autosave: no live gameplay loop owns this runtime yet, JNI/SAF is not called by this method automatically, world metadata/player state are not included, and a real create-save-close-reopen test remains required on Android.


## Master execution order and acceptance gates

The canonical task board is `docs/ROADMAP.md`. The ordered sequence below is mandatory; do not start dependent gameplay features before their persistence/runtime foundations are accepted.

1. **SAF reliability:** provider behavior, stale temp/backup recovery, permission revocation, and fault injection.
2. **World recovery format:** manifest/generation ID, journal or equivalent crash recovery, migration and backup policy.
3. **Owned world session:** create/load/tick/edit/save/close/dispose with explicit ownership and stale-handle protection.
4. **SAF/JNI integration:** connect real world-session persistence, not the isolated diagnostic round-trip.
5. **Save scheduling:** bounded single-writer worker, revision-aware acknowledgements, autosave and lifecycle handling.
6. **World catalogue:** create, list, resume, open, close, recover and reopen worlds.
7. **Runtime workers:** bounded generation/meshing workers, cancellation, revision validation, completion queues.
8. **Gameplay renderer:** session-driven chunk rendering, incremental GPU upload and lifecycle-safe GLES resources.
9. **Player interaction:** camera, movement, collision, raycast and block edits.
10. **Functional settings:** only expose options connected to real behavior and verified persistence.
11. **Target-device validation:** sustained ARMv7 gameplay, storage fault tests, repeatable frame-time/memory benchmarks.
12. **Built-in content/audio/release:** expand native Rustoria gameplay systems and original/licensed assets only after the playable core and save-integrity gates pass. No modloader, plugin runtime, or external mod installation.

## Current verified baseline

- CI run `47104316487` passed Rust formatting, workspace check, Clippy, all Rust tests, ARMv7 native compilation, JNI/ELF verification, debug APK assembly and signature verification.
- This CI run is a smoke-build result; it does not prove gameplay, GPU rendering, SAF gameplay persistence, or target-device performance.
- The SAF diagnostic has previously passed on the user's ARMv7 phone, but it is isolated under `Worlds/jni_storage_check` and is not the live world lifecycle.
- The next engineering milestone is SAF fault-injection coverage and a world-session design review before introducing JNI session handles.

## Implementation rules

- Keep the master roadmap in sync with code changes.
- Never mark a milestone complete based on compilation alone.
- Test partial failure and recovery paths for every persistence feature.
- Do not run file I/O, terrain generation, or mesh construction on the render/UI thread.
- Keep ARMv7 memory and transfer sizes bounded.
- Preserve existing user data; never silently migrate or delete it.
- Do not build or publish a release APK until the release acceptance gate is met.

## World manifest codec groundwork

A portable RSTM v1 codec now defines a bounded, deterministic world inventory with a generation number, metadata digest, sorted chunk coordinates, per-chunk digests, and a digest over the manifest record. It rejects malformed lengths, unsupported flags/versions, zero generations, oversized inventories, duplicate/unsorted entries, and corrupted records. This is only a format foundation: it is not yet connected to WorldStorage, JNI, SAF, or save/load orchestration. Generation-scoped file names and the manifest commit/recovery protocol remain required before claiming whole-world crash consistency. See docs/WORLD_MANIFEST.md.

## Latest CI diagnosis and pending verification

CI run 47123426863 completed with Rust formatting/check/Clippy/unit tests successful, ARMv7 and x86_64 native builds successful, JNI/ELF checks successful, and Android debug/instrumentation APK assembly successful. The Android SAF instrumentation step failed because the target app process did not hold a URI grant for the test DocumentsProvider tree. Commit 2dc07b2 adds a test-only read/write URI grant to the target package; follow-up commit 896d8c3 makes teardown safe after setup failures and clarifies that the denial case is injected rather than a real Android grant revocation. Commits 06012dc and 0d20464 add tree-prefix grant scope and ensure the grant is in place before provider control calls. Commits 2a767d4 and a43d8bf route provider-control calls through the granted tree URI and reset provider state before revoking that grant; 8d190f3 tracks whether setup actually issued the grant so teardown does not make an unauthorized provider call after partial setup failure. These changes have not yet been verified by a subsequent CI run. Do not mark SAF instrumentation accepted until that run passes.


## Generation snapshot transaction implementation batch

Added `GenerationWorldStorage` and `WorldSnapshot` with a complete-snapshot commit protocol. The coordinator validates metadata/chunk encodings before staging, requires increasing generation IDs that fit Android signed-long naming, writes generation-scoped files, reads staged bytes back for exact verification, and publishes the manifest last. The loader follows only the committed manifest and verifies all referenced content. Old generations are not deleted.

Added the Java SAF names `g<generation>_world.rstw`, `g<generation>_chunk_<x>_<z>.rstc`, and `world.manifest`; added a Rust JNI adapter and a separate generation round-trip diagnostic invoked after the legacy storage diagnostic. Android instrumentation now covers generation file round-trip, invalid generation IDs, and rollback of a failed manifest replacement.

**Important limits:** this remains a complete-snapshot diagnostic path. Gameplay still uses the legacy fixed-name `WorldStorage` path; no `WorldSession` owns save/load yet, no dirty-delta generation carry-forward exists, and old-generation cleanup is intentionally absent. No build or test was run for this batch. Next work is to validate CI, then design safe immutable-generation reuse/retention and connect the transaction API to an owned session without allowing a failed save to acknowledge dirty chunks.


## Owned world-session core

Added `WorldSession` with create/load/edit/insert/remove/save/close semantics over `GenerationWorldStorage`. A session tracks both chunk revisions and structural changes (including clean chunk insertion/removal), commits complete snapshots, acknowledges revisions only after manifest publication, and remains open/retryable when save or close fails. Loading reconstructs the in-memory world only from the committed manifest's verified generation. The Android JNI storage diagnostic now exercises create-or-reopen → edit → close/save → reopen → verify against the SAF adapter.

The session is synchronous and is not yet owned by an Android gameplay Activity or worker scheduler. Autosave, background/foreground lifecycle integration, player state, and bounded save queues remain outstanding. These changes have not been built or tested.


## ARMv7 eager-load memory guard

The disk manifest remains capable of describing up to 65,536 chunk entries, but the current full-snapshot writer/loader and `WorldSession` are now capped at 512 resident chunks. Oversized committed manifests are rejected before allocating chunk payloads. This is a conservative stopgap for the 32-bit target; the next scalable step is windowed loading tied to chunk streaming, not increasing the cap.

## Streaming-window cleanup

The terrain runtime now evicts clean chunks that leave the configured view-plus-preload radius even when the memory budget has not been exceeded. This prevents old resident chunks from permanently consuming the manager's tracked-chunk capacity after player movement. Dirty chunks remain protected and are not removed until their save acknowledgement clears the dirty state. The tick report includes both out-of-range and memory-pressure evictions.

Regression tests were added for normal movement cleanup and dirty-chunk retention. They have not been run. Generation and meshing are still synchronous in this runtime; this change does not claim worker-thread streaming or measured FPS gains.


## Generation worker completion ownership

The chunk lifecycle manager now accepts worker completion, failure, and cancellation acknowledgement only when the supplied `GenerationJob` carries the exact active cancellation token for that chunk position. A stale result cannot mark a replacement request ready or remove it after a failure. The synchronous terrain runtime uses these token-aware methods. If a worker returns a result after cancellation was requested, the runtime discards the obsolete chunk and releases the cancelled slot rather than leaking capacity.

Regression coverage was added for stale workers, forged cancellation tokens, and late successful results after cancellation. No tests or builds have been run. The next step is still to implement the bounded worker executor and completion handoff; these changes establish the ownership contract but do not create background threads.


A follow-up hardening pass also handles the case where cancellation races with a non-cancellation generation error: the runtime acknowledges the cancelled job and releases its slot instead of leaving the manager permanently counting it as active.



### Revision-safe background mesh jobs
- Added an owned mesh input that snapshots the target chunk and its four horizontal neighbors, so CPU meshing can move to a bounded worker without borrowing the live world.
- Each result carries target/neighbor presence and content revisions; the world-owning thread must reject stale results before installing or uploading the mesh.
- This is an execution seam only: the current terrain tick remains synchronous, and no worker pool or render-thread handoff is wired yet.
- Regression coverage was added for target edits and neighbor appearance/removal. Tests and builds have intentionally not been run.


### Bounded mesh worker pool
- Added a fixed-size CPU mesh worker pool with conservative worker and queue caps, non-blocking submission, and non-blocking completion draining.
- Input and result channels are bounded. Workers receive owned chunk snapshots and never touch the live world or GPU state.
- Shutdown closes the result receiver before joining workers so a worker blocked publishing a result can exit cleanly.
- Integration into TerrainRuntime is still pending: callers must validate each result's revision stamps before installing it, and retain/requeue inputs rejected by a full queue.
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
- Replaced the preview's six-float-per-vertex JNI payload with a packed six-byte vertex (unsigned normalized XYZ + RGB) generated in Rust.
- GLES2 now consumes the packed byte layout directly with normalized `GL_UNSIGNED_BYTE` attributes; Java no longer expands each vertex into a direct float buffer.
- The transfer/storage footprint for this vertex format is one quarter of the former six-float representation (6 bytes rather than 24 bytes per vertex), before considering allocator overhead.
- Added a strict 1.5 MB preview payload cap and Rust-side checks for packed coordinate ranges and deterministic output.
- Configured the Rust release profile for optimized Android hot paths and lower runtime/debug footprint: opt-level 3, thin LTO, one codegen unit, panic abort, symbol stripping, and no incremental release artifacts.
- This change covers the existing GLES preview path; the production chunk renderer still needs a native session/GPU upload interface before it can use the same zero-expansion path.
- No tests or builds were run as part of this change. Actual frame-time and memory impact still require device measurement.


### Reusable Rust mesh-upload bridge
- Added `TerrainRuntime::mesh_positions_into` to expose a stable, sorted list of ready chunk positions into a caller-owned reusable vector.
- Added `TerrainRuntime::copy_mesh_vertices_packed` to expand a validated indexed CPU mesh into a caller-owned six-byte-per-vertex triangle stream (XYZ + RGB), ready for GLES2 `glDrawArrays` without Java-side float conversion or index expansion.
- The API clears stale output on missing/invalid meshes, checks index access, enforces a 1.5 MB per-chunk output cap, and reuses caller capacity between uploads.
- This is an engine-side production-renderer bridge only. It does not yet create a native session, call JNI, upload GPU buffers, or prove frame-time improvements.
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
- The JNI/Java bridge and actual GPU upload/delete calls are still not connected.


## JNI terrain-session bridge

Added Android-facing NativeTerrainBridge and JNI entry points over NativeTerrainSession. Java owns one opaque handle, serializes method calls, enforces a single engine-owner thread, and destroys the native allocation once from close(). JNI exposes bounded tick counters, reusable packed mesh transfer, explicit acknowledgement only after successful GLES upload, queued GPU-removal notifications, and CPU payload statistics. The Rust session retains its packed upload scratch capacity to avoid a fresh native Vec allocation for each mesh transfer.

This is an API bridge only: the production renderer does not yet create or tick the session, upload returned meshes, acknowledge successful uploads, or drain GPU-removal notifications. GLES calls must be performed by the caller on the thread owning the active context. Native block editing and persistent world-session wiring remain pending. No build, tests, or CI were run for this batch.


## Incremental GLES terrain preview integration

The GLES preview now owns a live NativeTerrainBridge on the GL thread instead of requesting one static 3×3 mesh before rendering. It advances bounded terrain streaming at roughly 30 Hz, uploads at most two changed chunk meshes per update into per-chunk GLES2 vertex buffers, and acknowledges each mesh only after a successful GLES buffer upload. It also drains GPU-removal notifications on the GL context thread and reuses a direct upload ByteBuffer as mesh sizes grow. The preview closes the native session on pause and recreates it when drawing resumes.

This does not yet make the renderer a complete playable world: the preview still uses a fixed center, has no player/camera movement, block editing, world-session loading, or persistence acknowledgements. No build, tests, or CI were run for this batch.


### Renderer GPU residency controls

- [x] Process queued GPU removals before same-tick mesh uploads to avoid deleting a newly recreated buffer at a reused chunk coordinate.
- [x] Bound preview mesh VBO payload residency to 24 MiB with least-recently-used eviction.
- [x] Notify the Rust session when a renderer buffer is evicted so its unchanged CPU mesh becomes eligible for a later upload.
- [x] Bound stale GLES error draining.
- [x] Drain the full bounded set of up to 96 pending chunk removals before uploads, avoiding stale-delete races after large streaming-window shifts.
- [x] Make the 30 Hz terrain tick JNI call return only the adaptive mesh-upload allowance, eliminating the unused eight-element Java array allocation.
- [ ] Validate JNI signatures and Java/Rust integration with an Android build when explicitly authorized.
- [ ] Measure actual GPU/process memory and adjust the preview budget on ARMv7 hardware.


### Adaptive frame pacing and CPU/GPU/RAM work coordination

- [x] Replace the fixed 33 ms preview frame pump with display-vsync callbacks.
- [x] Keep terrain streaming independently bounded while allowing redraws between terrain updates.
- [x] Add a Rust frame-budget controller with hysteresis for generation, CPU meshing, and mesh-upload work.
- [x] Feed the worst elapsed-vsync interval between terrain ticks, current display refresh interval, and worker-inclusive CPU-payload memory pressure into the Rust scheduler.
- [x] Reduce background work on repeated slow-frame intervals or CPU-payload memory pressure; ramp up only after sustained stability.
- [ ] Add GPU-time telemetry where supported; current frame intervals are pacing signals, not GPU execution measurements.
- [ ] Replace conservative worker-snapshot estimates with measured capacities; account for temporary JNI buffers, allocator overhead, and GPU-driver allocations in the complete memory budget.
- [ ] Benchmark sustained frame pacing, thermal behavior, CPU load, and memory on target ARMv7 hardware before tuning defaults.
- [ ] Connect the scheduler to the actual player/world renderer rather than the terrain preview.
