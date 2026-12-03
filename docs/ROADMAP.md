

## Engine edit/save safety seam

- [x] Route block edits through `TerrainRuntime::set_block` so the changed chunk and loaded boundary neighbors are queued for remeshing.
- [x] Mark edited chunks dirty in the streaming lifecycle so memory eviction refuses them.
- [x] Accept a saved-revision acknowledgement only after the storage caller reports a successful durable write; newer edits remain dirty.
- [ ] Connect this acknowledgement to the SAF persistence adapter and implement the gameplay autosave queue before enabling eviction in a playable world.

The engine API does not write files itself. Callers must only acknowledge the exact revision that was successfully persisted.
