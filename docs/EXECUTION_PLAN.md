

## Engine edit/save safety seam

`TerrainRuntime::set_block` now connects block edits to mesh invalidation and the streaming lifecycle. A changed chunk becomes `Dirty`, preventing memory-pressure eviction. The caller can acknowledge a specific revision through `mark_chunk_saved(position, revision)` only after the corresponding snapshot has been durably written. If a newer edit happened after that snapshot, the chunk remains dirty. This is an engine contract only: SAF persistence and the gameplay autosave scheduler still need to call it.

## Runtime edit and save orchestration

`TerrainRuntime::set_block` now fails closed unless the chunk is tracked in an editable lifecycle state. This prevents changing world data without the streaming manager being able to protect it from eviction.

`TerrainRuntime::save_dirty_chunks` now invokes the existing revision-aware world persistence routine and reconciles each successfully saved chunk from `Dirty` to `Resident`. If a later file write fails, earlier successful writes remain acknowledged while the failed and unsaved chunks remain dirty. The call is synchronous and must run on a storage worker, not the render thread.

This is still an engine integration seam, not gameplay autosave: no live gameplay loop owns this runtime yet, JNI/SAF is not called by this method automatically, world metadata/player state are not included, and a real create-save-close-reopen test remains required on Android.
