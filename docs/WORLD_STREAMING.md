# World streaming and chunk lifecycle

Rustoria currently uses 16×256×16 chunks and a bounded horizontal streaming
window. The Rust world crate plans deterministic chunk requests; the engine
runtime owns the actual generation, mesh scheduling, lifecycle transitions,
and renderer-facing queues.

## Current pipeline

1. **Request planning:** `ChunkStreamingManager` prioritizes visible chunks
   around the player/camera center, then a bounded preload margin.
2. **Generation:** `TerrainRuntime` dispatches cancellation-aware jobs to a
   fixed two-worker pool with bounded queues. Workers generate owned chunks;
   only the owner thread inserts accepted results into the authoritative
   `WorldSession`.
3. **Meshing:** the runtime captures the target chunk and horizontal neighbors
   as immutable snapshots. A bounded two-worker pool builds greedy CPU meshes.
   Target and neighbor revisions are checked before a result is installed.
4. **GPU handoff:** `NativeTerrainSession` exposes changed mesh revisions and
   packed vertices. Android uploads/deletes VBOs only on the GLES context
   thread and acknowledges successful uploads back to Rust.
5. **Transient eviction:** chunks outside the active view/preload window can
   lose derived CPU mesh state and streaming bookkeeping. Dirty chunks remain
   protected until their save acknowledgement.

## Chunk lifecycle

- `Requested`: the manager wants the chunk but has not dispatched generation.
- `Generating`: a worker owns the matching generation job/token.
- `CancelPending`: the request left the desired window but its worker has not
  acknowledged cancellation.
- `Ready`: generation completed and the chunk is available to the runtime.
- `Resident`: the chunk is retained in the active tracked window.
- `Dirty`: the authoritative chunk changed and cannot be transiently evicted
  until the matching saved revision is acknowledged.
- `EvictPending`: transient mesh/manager state is being retired.

The manager enforces a bounded tracked window (96 chunks in the native mobile
session by default), two generation workers, two mesh workers, and bounded
queues. Frame pacing and memory-pressure feedback reduce new background work
when the device is overloaded.

## Persistence and memory boundary

The authoritative block data remains in `WorldSession`. Ordinary view-distance
eviction deliberately does not remove it because the current save format writes
a complete snapshot and must not silently omit edited chunks. The full-snapshot
open/save path is currently capped at 512 chunks. At 128 KiB per chunk, a full
snapshot can occupy 64 MiB of block payload alone.

Therefore current eviction frees derived meshes and tracking state, not the
authoritative chunk vectors. The runtime may lower view distance and report
budget pressure, but it cannot reclaim the block payload until manifest-backed
chunk paging and generation carry-forward are implemented. This is a known
prototype limit, not an infinite-world implementation.

## Remaining work

- Connect the Rust player position/view direction to camera-driven streaming;
  the current GLES activity still uses a preview center.
- Connect manifest-first world open/create/resume to SAF and restore saved
  chunks around the active player.
- Implement disk-backed chunk paging with manifest carry-forward so clean
  chunks can leave RAM without disappearing from the committed world.
- Coordinate collision and block interaction with asynchronously loaded chunks
  rather than treating every unloaded chunk as a permanent solid wall.
- Measure generation, meshing, memory, and frame-time behavior on ARMv7.
