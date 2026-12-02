# In-memory world storage

The `World` type owns explicitly loaded `Chunk` values in a hash map keyed by
their chunk coordinates. It is intentionally separate from the streaming
manager: the manager schedules work, while `World` stores completed chunk data.

## Coordinate behavior

- Horizontal world coordinates are converted with Euclidean division and
  remainder, so negative positions map consistently.
- A block read returns `None` when its chunk is not loaded or its Y coordinate
  is outside the chunk's vertical range.
- A block edit returns a typed error for a missing chunk or invalid Y value.
- Edits never create or generate chunks implicitly.
- Edits that do not change the block value are reported as unchanged and do
  not increment the chunk revision.

## Memory accounting

`World::allocated_block_bytes` sums the capacities of the loaded chunks'
block vectors. It excludes hash-map allocation, chunk structs, allocator
metadata, future mesh buffers, and GPU memory. It is a payload estimate, not a
complete process-memory measurement.

## Deliberate limitations

This is an in-memory storage layer only. It does not generate terrain, persist
chunks, evict chunks, track neighbor relationships, or invalidate renderer
meshes. Those systems must be connected explicitly in later milestones.
