# Chunk and runtime memory accounting

The current chunk stores one `u16` block identifier per voxel.

- Dimensions: 16 × 256 × 16 blocks.
- Block count: 65,536.
- Block-vector payload: 131,072 bytes (128 KiB) per chunk.
- Legacy v1 chunks remain 16 × 64 × 16 and are padded with air on decode.
- `Chunk::allocated_block_bytes()` reports the actual block-vector capacity multiplied by the size of a block identifier. This excludes the `Chunk` struct, vector header, allocator bookkeeping, and future metadata/lighting.

## Current CPU payload accounting

`TerrainRuntime::memory_stats()` tracks:

- Loaded chunk block-vector capacities.
- Installed CPU mesh vertex/index capacities.
- Particle-system payload capacity.
- A conservative estimate for in-flight generation and meshing work:
  - one 128 KiB chunk allowance per generation job;
  - up to five 128 KiB chunk snapshots per mesh job (target plus four horizontal neighbors).

The worker estimate intentionally overcounts missing/shared neighbor snapshots. It helps avoid ignoring bounded worker memory, but it is not a process-RAM measurement and does not include allocator/map overhead, JVM objects, temporary JNI byte arrays, thread stacks, or all completed-result overhead.

The default runtime CPU payload budget is 64 MiB. The current complete-snapshot loader is capped at 512 chunks; at 128 KiB each, a fully populated snapshot can consume 64 MiB in block payload alone before meshes, worker snapshots, allocator overhead, or Android/JVM memory. The current full-snapshot open path is therefore a bounded prototype, not an infinite-world paging design. Before large-world release, add disk-backed chunk-on-demand loading and generation carry-forward so unloaded clean chunks remain in the committed manifest without staying resident in RAM. Performance settings clamp the configured budget to 64 KiB–512 MiB. Runtime trimming evicts derived CPU meshes and streaming-tracking state for clean chunks outside the active view radius; it does not free authoritative block vectors from `WorldSession`. It can reduce view distance down to two chunks and report that the budget is still exceeded; dirty chunks remain protected until their save acknowledgement. Actual block-payload reclamation requires the planned manifest-backed chunk paging/carry-forward system. The frame scheduler starts reducing background generation and GPU uploads when tracked CPU payloads reach 80% of the configured budget.

## GPU memory

The current GLES preview uses a 10-byte aligned packed vertex (three 16-bit coordinates, RGB, and one padding byte) and tracks chunk-mesh VBO payload bytes and caps them at 24 MiB, using least-recently-used eviction on the GLES context thread. Rust is notified when a renderer buffer is evicted so the CPU mesh can be uploaded again later.

This 24 MiB value accounts only for submitted mesh payload bytes. It excludes driver allocation overhead, shader/program resources, depth buffers, swapchain surfaces, and other GPU allocations. The preview is not yet the production world renderer.

## Streaming-window retention

Clean chunks outside the configured view radius plus preload margin are eligible for eviction on every terrain tick, independent of memory pressure. Dirty chunks remain pinned until a successful save acknowledgement. GPU removal notifications are drained on the GLES context thread before new mesh uploads to prevent stale deletion of a replacement buffer.

## Remaining measurement work

- Replace conservative worker estimates with exact owned-capacity reporting.
- Account for temporary JNI arrays and Java direct buffers without double-counting.
- Add supported GPU timing/memory telemetry where the driver exposes it.
- Measure process PSS/RSS, native heap, GPU memory, thermal state, and frame-time percentiles on the target ARMv7 device.
- Tune the initial 64 MiB CPU and 24 MiB preview GPU limits from sustained measurements rather than assuming they are optimal.


## Native frame pacing telemetry

The Rust session keeps a rolling window of up to 60 valid GL draw-to-draw frame intervals; the renderer records each frame rather than sampling only at the slower terrain tick. The JNI/Java diagnostic accessor returns four integers: sample count, average interval in microseconds, worst interval in microseconds, and estimated FPS scaled by 1,000. The estimate is derived from frame cadence; it is not a GPU execution timer and must not be presented as one. Invalid intervals outside 4–250 ms are ignored. The rolling maximum is updated in constant time on the normal sample path and rescanned only when the previous maximum expires.


## JNI-to-GLES mesh transfer

The renderer owns one reusable 1,500,000-byte direct ByteBuffer, matching the Rust per-chunk packed-mesh ceiling. JNI copies the session's reusable Rust scratch slice directly into that buffer while the session lock is held, then Java submits the same buffer to GLES. This removes the per-mesh Java byte-array allocation and the intermediate ByteBuffer.put(byte[]) copy. The buffer is renderer-local, not GPU memory. Position and GL buffer scratch arrays are also reused on the GLES thread.


## Terrain preview visibility

The GLES terrain preview now extracts the six clip-space frustum planes once per rendered frame and tests a conservative bounding sphere for each resident GPU region before issuing its draw call. The test uses reusable plane storage and performs no per-region allocation. Visible/culled region counts, draw-call count, uploaded bytes per frame, and current VBO payload bytes are maintained by the preview renderer and exposed through renderer-local diagnostic accessors. This is CPU-side visibility culling; it does not imply GPU timer-query support or a measured FPS improvement. Automated unit tests cover inside/outside and clip-plane intersection cases.


## Preflight mesh-worker reservation

Before dispatching generation work, the runtime limits new jobs by the remaining estimated chunk-payload budget. Before capturing a mesh job, it checks whether the projected CPU payload fits the configured budget. The reservation includes up to five cloned chunk snapshots and an additional conservative 8 MiB mesh-result allowance while the bounded result slots are not yet fully reserved. If the reservation would exceed the budget, pending mesh positions are returned to the bounded queue without cloning their chunk data; they are retried on a later tick. This remains an estimate of engine-owned payloads, not a process-RAM guarantee.
