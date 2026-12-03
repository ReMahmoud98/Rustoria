

## Engine edit/save safety seam

`TerrainRuntime::set_block` now connects block edits to mesh invalidation and the streaming lifecycle. A changed chunk becomes `Dirty`, preventing memory-pressure eviction. The caller can acknowledge a specific revision through `mark_chunk_saved(position, revision)` only after the corresponding snapshot has been durably written. If a newer edit happened after that snapshot, the chunk remains dirty. This is an engine contract only: SAF persistence and the gameplay autosave scheduler still need to call it.
