# World streaming design

Rustoria uses a chunked world so memory use is proportional to the active area, not the total world size.

## Request stages

1. **Visible area:** request chunks within the configured view radius around the player's current chunk.
2. **Prefetch ring:** request a smaller outer ring at lower priority so nearby terrain can be ready before the player reaches it.
3. **Generation queue:** process only a bounded number of generation jobs concurrently. A later scheduler should also enforce a per-frame/time budget.
4. **Meshing and upload:** build meshes away from the render-critical path where possible, then upload within a small GPU work budget.
5. **Eviction:** when the resident-chunk budget is reached, evict distant chunks that are not needed. Save modified chunk data before releasing it.
6. **Visibility:** the renderer performs camera-frustum culling. Occlusion culling is a later optimization and must be benchmarked on target devices.

## Current implementation

`crates/world/src/streaming.rs` currently implements only deterministic request planning:
- circular range selection around the player's chunk;
- visible requests before lower-priority prefetch requests;
- deterministic distance and coordinate ordering;
- a hard maximum request count;
- a hard scan-radius safety bound.

It does not yet load files, generate terrain, unload chunks, or render them. Those systems will be added separately and tested against Android ARMv7 constraints.

## Initial conservative defaults

- View radius: 6 chunks.
- Prefetch margin: 2 chunks.
- Resident request budget: 256 chunks.
- Concurrent generation jobs: 2.

These are starting values, not performance guarantees. Device profiles and in-game settings should tune them after measurements on real hardware.


## Stateful streaming manager

The world crate now exposes `ChunkStreamingManager`. It reconciles planned requests, removes obsolete requests that have not started, deduplicates positions, and tracks these lifecycle states:

- `Requested`: queued and waiting for a generation slot.
- `Generating`: handed to the caller as a generation job.
- `Ready`: generation completed; data is ready for later integration.
- `Resident`: currently retained by the world.
- `Dirty`: modified and must be saved before eviction.
- `EvictPending`: approved for removal after external renderer/physics users release it.

The manager enforces a global in-flight generation limit of `max_generation_jobs` across repeated dispatch calls, and caps tracked/queued entries at `max_loaded_chunks`. Repeated refreshes do not duplicate requests.

This is scheduling metadata, not a worker pool: callers must perform generation and call the lifecycle methods when work completes. Disk persistence, actual cancellation of running jobs, memory-byte accounting, renderer/physics coordination, and automatic eviction policy are not implemented yet.


### Cooperative cancellation of obsolete generation jobs

A dispatched generation job now carries a cancellation token backed by an atomic flag. When the player moves and a running job is no longer desired, the manager marks it `CancelPending` and signals the token. The worker should check `GenerationJob::is_cancelled()` during generation and stop at a safe point. The manager keeps that job counted against the concurrency limit until the caller acknowledges completion with `finish_cancelled_generation`.

This is a cancellation contract, not a worker pool: the terrain generator does not exist yet, so no generation algorithm currently polls the token. A worker that ignores the token will continue occupying its slot until it reports completion.


### Revisioned chunk block edits

Each chunk now increments a content revision only when a block value actually changes. Callers can capture the revision associated with a save snapshot and acknowledge that exact revision later. If another edit happens while the snapshot is being written, acknowledging the older revision leaves the chunk dirty. World-coordinate get/set helpers also verify that the requested X/Z belongs to the chunk, including negative coordinates.

This is in-memory dirty tracking only. There is no disk serializer, asynchronous save worker, or crash-safe persistence yet.
