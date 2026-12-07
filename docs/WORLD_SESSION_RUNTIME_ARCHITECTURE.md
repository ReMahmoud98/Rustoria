# Authoritative World Session and Terrain Runtime Architecture

## Status

Implementation status updated on 2026-12-07. The single-world runtime integration, Rust-core manifest-first open/legacy import, and unified Android SAF adapter implementing both storage traits are implemented and covered by CI. The adapter is not yet connected to the native world-list open/save lifecycle, and off-render-thread generation saves remain outstanding.

`WorldSession` is the sole gameplay and persistence owner. `TerrainRuntime` now owns exactly one `WorldSession` and no independent `World`; its streaming, generation, meshing, and render caches operate against that session. `NativeTerrainSession` owns the runtime and exposes the same session through `world_session()` / `world_session_mut()`. This owner chain keeps one mutable world on the existing native owner thread without introducing a third copy.

No save format is removed or rewritten by this design.

## Current ownership and data flow

```text
Android MainActivity
  └─ GlesPreviewActivity (current preview entry point)
       └─ NativeTerrainBridge (Java owner-thread wrapper)
            └─ JNI NativeTerrainSession
                 └─ TerrainRuntime
                      ├─ WorldSession (the only authoritative session)
                      │    ├─ World (the only authoritative chunk map)
                      │    ├─ WorldMetadata (seed, terrain version, rules, player state, inventory)
                      │    └─ generation-manifest snapshot save/load
                      ├─ ChunkStreamingManager
                      ├─ generation worker pool
                      ├─ mesh queue / mesh worker pool
                      ├─ CPU meshes and revisions
                      └─ GPU upload/removal acknowledgement state

Generation snapshot storage path
  WorldSession::save / WorldSession::load
    └─ GenerationWorldStorage
         └─ JNI generation SAF adapter
              └─ WorldDocumentStorage.java
                   └─ Android DocumentsContract / selected tree

Legacy compatibility path
  TerrainRuntime::save_dirty_chunks
    └─ WorldSession::save_dirty_chunks_legacy
         └─ WorldStorage
              └─ JNI legacy SAF adapter
                   └─ WorldDocumentStorage.java
```

The duplicate `World` ownership has been removed from the engine runtime: generation inserts through `WorldSession`, gameplay edits are applied through `WorldSession`, and mesh snapshots read that same session. `TerrainRuntime::from_session` and `NativeTerrainSession::from_session` allow an already-opened saved session to be attached without copying its `World`. The current GLES activity still creates a seeded preview session when the EGL surface is created and closes it on pause; the Android world-list/open flow and SAF-backed gameplay session loading are not yet connected.

## Ownership decision

1. `WorldSession` is the sole authority for world blocks, loaded chunk data, metadata, player state, inventory, game rules, and the committed save generation.
2. `TerrainRuntime` owns one `WorldSession` plus transient/runtime concerns: streaming lifecycle, generation and meshing workers, mesh revisions/epochs, CPU mesh cache, particles, performance budgets, and renderer-facing queues. It must not own another `World`.
3. `NativeTerrainSession` owns exactly one `TerrainRuntime`, which owns exactly one `WorldSession`. It exposes that same session through a single-threaded API to JNI. No layer may construct a second `World` for the same native session.
4. Generation completion inserts a chunk into `WorldSession` (through an API that also returns topology/mesh invalidation information). Meshing reads immutable chunk/neighbor snapshots from that same session.
5. Player edits go through `WorldSession`; the returned edit impact is passed to `TerrainRuntime` to schedule remeshing. There is no separate render-world mutation path.
6. Meshes and GPU buffers are disposable derived data. They are never authoritative save data and can be rebuilt from the session's chunk data.

A practical API shape for the integration is:

Implemented API shape:

- `TerrainRuntime::new(seed, config, mesh_budget)` creates one new `WorldSession` using validated default metadata.
- `TerrainRuntime::from_session(session, config, mesh_budget)` attaches an existing loaded session without cloning its `World`.
- `TerrainRuntime::set_block(...)` delegates edits to `WorldSession::edit_block_with_impact(...)` and queues the returned changed/neighbor positions.
- Generation completion calls `WorldSession::insert_chunk_with_impact(...)`; mesh workers capture immutable snapshots from `WorldSession::world()`.
- `NativeTerrainSession::from_session(session)` wraps a loaded session, and `world_session_mut()` exposes gameplay operations on that same owner-thread session.

The exact struct nesting is `NativeTerrainSession { runtime: TerrainRuntime }` and `TerrainRuntime { session: WorldSession, ... }`. The ownership invariant remains one `WorldSession` and one underlying `World` per native world.

## Chunk residency and streaming safety

The current snapshot API writes a complete snapshot, and `WorldSession` loads all chunks eagerly with a 512-chunk resident cap. The terrain runtime's tracked view window is smaller (96 chunks by default). Runtime eviction now removes only transient CPU mesh state and streaming bookkeeping; authoritative chunks remain in the session.

After unification, ordinary view-distance eviction must **not** call `WorldSession::remove_chunk`: doing so would remove edited data from the next complete snapshot. Until a bounded disk-backed chunk paging format is implemented:

- Keep authoritative chunk data resident in `WorldSession` up to the existing `MAX_SNAPSHOT_CHUNKS = 512` safety cap.
- Evict CPU meshes, GPU buffers, and streaming bookkeeping independently from authoritative chunk data.
- When a previously visited coordinate returns to view, reuse its existing session chunk and rebuild its mesh; do not regenerate over player edits.
- Generate and insert a new chunk only when that coordinate is absent from the session.
- If the resident cap is reached, stop scheduling new generation and report a bounded, recoverable capacity condition. Do not silently delete old chunks.
- Reserve explicit chunk deletion for a future world-edit operation with defined persistence semantics, not ordinary streaming.

This is a deliberate first playable-world bound, not the final infinite-world solution. Disk-backed paging and manifest delta/reference support require a separate design and ARMv7 memory measurements.

## Persistence formats and migration policy

Two existing formats must remain supported:

### Legacy per-file format

- Fixed logical names: `world.rstw` and `chunk_<x>_<z>.rstc`.
- `WorldStorage` supports per-file atomic replacement and legacy load/save orchestration.
- It is useful for compatibility and existing diagnostics, but a sequence of file writes is not a whole-world transaction.

### Generation-manifest format

- Immutable files: `g<generation>_world.rstw` and `g<generation>_chunk_<x>_<z>.rstc`.
- `world.manifest` is the single committed-generation pointer.
- `GenerationWorldStorage` stages and verifies a complete snapshot, then publishes the manifest last.
- Previous generations are intentionally retained; no garbage collector is authorized by this design.

### Required open/migration behavior

The Rust core now exposes `WorldSession::open`, which implements the rules below. It requires one storage adapter type to implement both `GenerationWorldStorage` and `WorldStorage` with the same error type. The generation transaction hook encloses manifest inspection and either load path; the adapter must use one world-scoped lock shared by both storage formats. The current Android JNI code still has separate adapter structs, so it must be consolidated or wrapped before the app can call this API.

1. Check whether a committed `world.manifest` exists.
2. If it exists, load only the referenced generation and validate the manifest, metadata, every chunk digest, and every decoded coordinate.
3. If a manifest exists but is corrupt, incomplete, or references invalid data, return a recovery error. **Never fall back to legacy files** in this case; doing so could silently open an older or unrelated world.
4. Only when the manifest is genuinely absent may the loader attempt the legacy `WorldStorage` path.
5. A successfully imported legacy world starts with committed generation zero and is marked as needing a generation snapshot. `WorldSession::open` now enforces this; the first successful save commits generation one.
6. The legacy files are retained unchanged after migration. Do not rename, overwrite, or delete them during import or the first generation commit.
7. Once a valid manifest exists, it is authoritative. Keep legacy diagnostic support available, but do not mix legacy per-file writes into normal gameplay saves.
8. Do not add old-generation or legacy-file garbage collection until a separate recovery-aware retention policy and tests exist.

Rust tests now cover manifest precedence, legacy import followed by generation-one commit, unchanged legacy files after import, and refusal to fall back when a present manifest is corrupt.

The Android Java adapter already exposes both legacy and generation-scoped document operations. `JniWorldStorage` now implements both `WorldStorage` and `GenerationWorldStorage`; both transaction hooks use the same Java `beginWorldTransaction` / `endWorldTransaction` lock. `WorldSession::open` holds the generation transaction across manifest inspection and legacy import, calling the unlocked legacy loader to avoid nested-lock deadlocks. The native world-list open/save lifecycle and background save worker are still not wired to this adapter.

## Save threading and revision acknowledgement

`WorldSession::save` currently performs snapshot creation and storage I/O synchronously. This must not be called on the GLES render thread.

The Android integration must reuse the existing `WorldSaveQueue` in `crates/world/src/save_queue.rs` for bounded single-writer scheduling, per-world coalescing, Pause/Close priority upgrades, and stale-ticket rejection. That queue is scheduling-only; it does not perform I/O or spawn threads. Add the application-owned worker and immutable snapshot/completion messages around it rather than creating a competing queue.

1. On the native owner/simulation thread, capture an immutable complete snapshot, generation number, and the exact chunk revisions represented by it.
2. Submit that immutable save job to a bounded storage worker. The worker performs SAF staging, read-back verification, and manifest commit; it does not mutate the live session.
3. Return a completion result to the native owner thread.
4. Only after successful manifest commit, acknowledge the captured revisions and advance the committed generation. If a chunk changed while the save was in flight, the newer revision remains dirty.
5. Permit at most one manifest commit in flight per world. Coalesce redundant save requests rather than allowing unbounded queued full snapshots.
6. Complete the matching `WorldSaveQueue` ticket only after the worker has stopped using the session/storage handle. On failure, preserve the previous committed manifest and keep the session dirty/retryable. Surface the failure to the UI; do not mark the world clean.
7. Pause/close must request a final save and wait for its completion away from the render thread before releasing the session. A timeout or failure must leave recoverable data and a clear error state.

The existing synchronous `WorldSession::save` remains useful for deterministic Rust tests and non-Android callers. The asynchronous coordinator should reuse the same commit protocol rather than inventing a second format.

### Implemented immutable capture/acknowledgement boundary

- `WorldSession::prepare_save_snapshot` captures an owned `WorldSaveSnapshot` on the session owner thread. It contains the next generation, immutable metadata/chunk bytes, the exact chunk revisions represented by those bytes, and a session mutation revision.
- The snapshot owns its bytes and contains no references to the live session, so it is suitable for transfer to a background storage worker. The worker must not receive or mutate `WorldSession`.
- `commit_snapshot` remains the only generation commit protocol: stage generation files, read them back, validate them, and publish the manifest last.
- After the worker reports a successful manifest commit, `WorldSession::acknowledge_saved_snapshot` accepts only the next expected generation, acknowledges the captured chunk revisions, and compares the session mutation revision. If gameplay changed any state after capture, the session remains dirty and must be queued for another generation.
- Duplicate/out-of-order completion is rejected. Failed storage commits do not call acknowledgement and therefore cannot clear dirty state.
- The synchronous `WorldSession::save` now uses this same capture/commit/acknowledgement path, preserving existing behavior and test coverage.
- `NativeTerrainSession` now reuses the existing `WorldSaveQueue` for one active world: requests coalesce, Pause/Close upgrades take priority, and a successful completion queues a follow-up Autosave if gameplay changed after capture.
- `NativeSaveTicket` carries the queue ticket and immutable snapshot. JNI capture and completion run on the native owner thread; `nativeCommitSaveSnapshot` runs separately on the storage worker and receives that worker thread's own `JNIEnv`. No `JNIEnv` is moved between threads.
- The unified `JniWorldStorage` adapter performs the existing stage/read-back/manifest transaction on the worker thread. Java's `WorldSaveWorker` uses one bounded writer thread and a one-entry pending queue. Its completion callback runs on the worker thread and must be marshalled back to the native owner thread before calling `NativeTerrainBridge.completeSave`.
- `NativeTerrainBridge.close` refuses to destroy a session while tracked save tickets remain active, preventing the renderer from releasing the native session during a storage commit.
- The worker/ticket path is now implemented and CI-compiled, but it is not yet wired into the Android world-list/create/open or pause/close UI. The current GLES preview still creates an ephemeral seeded session; there is no normal gameplay autosave, save-error UI, or world selection yet.

## Android and JNI boundary

- Keep Java responsible for Android lifecycle, SAF permission checks, document operations, and dispatching storage work off the GL thread.
- Keep world/session decisions, generation, simulation, chunk validation, and save-generation rules in Rust.
- Do not retain a JNI local reference beyond its call. If a long-lived native session needs access to a Java storage object, use an explicitly managed global reference with deterministic release, or pass a storage request through a Java executor.
- The current `NativeTerrainBridge(long seed)` and native `nativeCreate(seed)` create an ephemeral terrain session without a world ID or SAF storage. A later gameplay bridge must have explicit create/open/save/close semantics and a stable validated world ID.
- The current GLES preview's surface recreation and pause handling are preview lifecycle only. They must not be mistaken for durable gameplay lifecycle.
- Current Android configuration is minSdk 24, compile/target SDK 35, with `armeabi-v7a` and `x86_64` ABI filters.

## Required Phase 1 implementation order

1. Add WorldSession insertion/removal APIs that report chunk-topology impacts while preserving dirty-state rules.
2. Refactor TerrainRuntime to consume `&WorldSession` / `&mut WorldSession` for chunk reads, generation insertion, edits, mesh snapshots, and memory accounting; remove its owned `World` only after all call sites are migrated in the same coherent change.
3. Update NativeTerrainSession to own the single WorldSession and pass it to TerrainRuntime. Keep renderer upload/removal state unchanged.
4. Add legacy-open import only when no manifest exists; add explicit corrupt-manifest/no-fallback behavior.
5. Reuse the existing generation snapshot commit protocol for all normal gameplay saves; keep legacy per-file diagnostics and compatibility readers.
6. Add the bounded async save coordinator and JNI/Java executor bridge before wiring pause/close autosave.
7. Integrate world identity and saved-world open/create into the Android gameplay flow only after Rust round-trip tests pass.

## Required tests before Phase 1 can close

- Generated chunk is inserted into the same WorldSession that gameplay edits and saves.
- A block edit changes the next mesh input and the persisted snapshot for the same coordinate.
- Re-entering a streamed-out coordinate reuses edited chunk data rather than regenerating over it.
- Ordinary stream eviction never removes authoritative chunks or loses them from a complete snapshot.
- The 512-chunk cap rejects additional generation without corrupting the current session.
- Create → generate → edit → save → close → reopen restores blocks, player state, inventory, selected hotbar slot, rules, and generation.
- Legacy-only world opens without rewriting legacy files; first save creates generation one and leaves legacy files intact.
- A valid manifest always wins over legacy files.
- A corrupt or incomplete manifest fails safely and never falls back to legacy files or creates an empty world.
- Failures at every staging/read-back/manifest-commit boundary leave the previous committed generation loadable.
- A stale save completion acknowledges only the exact captured revisions; newer edits remain dirty.
- Storage I/O and SAF calls do not run on the GLES render thread.
- Android instrumentation verifies real DocumentsContract behavior, permission loss, rename/rollback, and manifest commit recovery.

## Explicit non-goals for this phase

- No infinite-world disk paging or manifest delta format.
- No deletion/garbage collection of legacy files or old generations.
- No replacement of the existing terrain generator, worker pools, greedy mesher, frame pacing, or renderer upload protocol.
- No APK packaging before the complete implementation batch and validation gate.
- No claim that the current GLES preview is a playable game.
