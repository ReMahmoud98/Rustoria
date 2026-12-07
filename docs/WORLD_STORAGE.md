# In-memory world storage

The `World` type owns explicitly loaded `Chunk` values in a hash map keyed by
their chunk coordinates. It is intentionally separate from the streaming
manager: the manager schedules work, while `World` stores completed chunk data.

## Coordinate behavior

- Horizontal world coordinates are converted with Euclidean division and
  remainder, so negative positions map consistently.
- Chunks span Y=0..255. A block read returns `None` when its chunk is not loaded
  or its Y coordinate is outside that vertical range.
- A block edit returns a typed error for a missing chunk or invalid Y value.
- Edits never create or generate chunks implicitly.
- Edits that do not change the block value are reported as unchanged and do
  not increment the chunk revision.
- `World::set_block_with_impact` returns a mesh-invalidation hint for the edited
  chunk and any already-loaded horizontal neighbor whose shared edge changed visibility (air versus
  non-air). Replacing one opaque block material with another does not invalidate
  neighboring meshes. Corner edits can identify two neighbors; unloaded
  neighbors are omitted and must build their first mesh against current world
  data when loaded.

## Memory accounting

`World::allocated_block_bytes` sums the capacities of the loaded chunks'
block vectors. It excludes hash-map allocation, chunk structs, allocator
metadata, future mesh buffers, and GPU memory. It is a payload estimate, not a
complete process-memory measurement.

## Deliberate limitations

This is an in-memory storage layer only. It does not generate terrain, persist
chunks, persist chunks, or evict chunks. The block-edit API now reports the
loaded horizontal chunk meshes affected by an edge edit, but it does not build
meshes, queue renderer work, or upload GPU data. Those systems must be connected
explicitly in later milestones.
