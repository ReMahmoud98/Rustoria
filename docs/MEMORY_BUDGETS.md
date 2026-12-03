# Chunk memory accounting

The current chunk stores one `u16` block identifier per voxel.

- Dimensions: 16 × 64 × 16 blocks.
- Block count: 16,384.
- Block-vector payload: 32,768 bytes (32 KiB) per chunk.
- This estimate excludes the `Chunk` struct, vector header, allocator bookkeeping, future metadata, lighting, mesh buffers, and GPU copies.

`Chunk::allocated_block_bytes()` reports the actual vector capacity multiplied by the size of a block identifier. It is a payload measurement, not a complete process-RAM measurement.

At this stage Rustoria does not yet own a resident-chunk store or enforce a total byte budget. The next memory tasks are to account for CPU chunk payloads and mesh/GPU allocations separately, enforce a configurable budget, and evict only chunks that are saved and no longer referenced by rendering or physics.

## Streaming-window retention

Clean chunks outside the configured view radius plus preload margin are now eligible for eviction on every terrain tick, independent of memory pressure. Dirty chunks remain pinned until a successful save acknowledgement. This bounds stale resident-world growth during travel, but does not account for allocator overhead, GPU resources, or chunks held by future renderer/physics references; those ownership checks must be added before asynchronous rendering/physics integration.
