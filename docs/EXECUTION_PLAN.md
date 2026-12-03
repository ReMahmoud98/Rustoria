

## Latest CPU memory-budget implementation

`TerrainRuntime` now exposes `TerrainMemoryStats` and a configurable payload budget. Accounting includes chunk block-vector capacity, CPU mesh vertex/index capacity, and particle vector capacity; it explicitly excludes allocator/container overhead and GPU copies. When over budget, the runtime evicts the farthest clean non-center chunk in `Ready`/`Resident` state, removes its CPU mesh, and schedules loaded neighbors for remeshing. Dirty chunks are protected. This is a safe prototype policy, not yet integrated with persistent gameplay saves or the Android settings UI. Verify save-before-evict integration before enabling it in the live game.
