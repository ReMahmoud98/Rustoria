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
