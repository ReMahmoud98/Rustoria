# Continuous World and Mobile Performance Plan

## Product decision

Rustoria will present a continuous, seamless voxel world with Minecraft-like block interaction. The player must not see region boundaries or loading screens during ordinary movement. Internally, the engine will retain bounded spatial regions (the existing chunk storage/streaming unit initially) because finite working sets are required for CPU, RAM, storage, and GPU safety.

Do not replace the current region system with one world-sized allocation or one world-sized GPU mesh. "Continuous" is a gameplay and presentation property, not a requirement to keep the entire world resident.

## Current baseline observations

- The world crate stores fixed 16x16x64 block regions in a simple uncompressed vector.
- Terrain generation is deterministic integer value-noise heightmap generation with grass/dirt/stone layers; it does not yet generate caves, ores, biomes, or structures.
- Streaming requests are bounded and prioritize visible regions over prefetch regions.
- Generation and meshing run in bounded worker pools; mesh jobs own snapshots of the center region and horizontal neighbors.
- The renderer already has greedy meshing and packed vertex formats.
- Runtime CPU payload accounting estimates chunk, mesh, particle, and some worker memory, but explicitly excludes allocator/container overhead, Java direct buffers, GPU allocations, and driver overhead. It must not be presented as total device memory.
- Frame budgeting uses observed frame intervals and CPU-side memory pressure; there is no GPU timer-query feedback or measured device thermal model yet.
- The current GLES preview is not a complete playable world. Do not treat this plan as evidence of playable gameplay or measured performance.

## Non-negotiable performance rules

1. All world, generation, mesh, save, and upload queues remain bounded.
2. No terrain generation, mesh construction, disk I/O, or large buffer allocation on the UI/render thread.
3. Never load the whole world into RAM or combine the whole world into one mesh.
4. Preserve dirty world data: memory pressure may evict only clean, safely persisted regions.
5. Keep ARMv7 / armeabi-v7a as a first-class constrained target.
6. Prefer integer/fixed-point terrain sampling and compact data layouts in hot paths.
7. Do not increase worker counts or queue capacities without measuring their peak memory and frame-time impact.
8. Do not claim FPS, RAM, thermal, or GPU improvements until repeatable device measurements exist.

## Target architecture

### Seamless world facade

Introduce a world-space API based on absolute block coordinates and player position. It maps coordinates to internal storage regions without exposing region boundaries to gameplay systems. Movement, collision, ray casting, block edits, and save/load use world coordinates. Region lifecycle remains an implementation detail.

### Terrain generation

Build deterministic, layered terrain from inexpensive integer/fixed-point noise:
- low-frequency continental shape for broad elevation;
- medium-frequency hills and valleys;
- small high-frequency detail only near the player;
- biome blending based on continuous weights rather than abrupt biome borders;
- deterministic surface material selection;
- caves/ores/structures as separate bounded generation passes, not all computed in the first terrain pass.

Keep the initial generator voxel-based. Do not switch the whole terrain to marching cubes or per-vertex smooth geometry: that changes block semantics and adds CPU/GPU cost. If a later visual smoothing experiment is justified, isolate it as an optional distant-terrain representation.

### Streaming and level of detail

Use distance bands:
- near: full editable block data and full-resolution greedy mesh;
- middle: retain collision/gameplay data only where required and use reduced-detail terrain representation where safe;
- far: compact height/biome summaries or low-detail terrain proxy, not full block volumes.

Prioritize by visibility, distance, and predicted player movement. Keep a small prefetch margin, cancel obsolete jobs, and avoid evict/reload oscillation. Region transitions must overlap safely so no visible holes appear.

### CPU and RAM

- Profile bytes per resident region, mesh, worker snapshot, pending result, and scratch buffer separately.
- Replace coarse worker-memory estimates with accounting tied to actual capacities and bounded job ownership.
- Add an explicit peak in-flight mesh snapshot/result budget; reject or defer submissions before exceeding it.
- Evaluate compact block storage (e.g. a byte-sized block ID if the type model permits) and palette/section compression only after format compatibility and migration are designed.
- Reuse scratch buffers and avoid cloning five full regions for every mesh job where a smaller boundary snapshot can be proven correct.
- Apply memory-pressure trimming with hysteresis and preserve dirty regions.

### GPU and renderer

- Keep greedy meshing for near editable terrain.
- Add frustum culling before submitting draw calls.
- Batch compatible region meshes to reduce state changes without creating a world-sized mesh.
- Use conservative distance-based detail and optional fog to hide distant LOD transitions.
- Bound upload bytes and upload count per frame; never upload all newly completed meshes in one frame.
- Track CPU mesh bytes, Java transfer-buffer bytes, GPU buffer bytes, and estimated driver overhead as separate metrics.
- Avoid expensive real-time shadows, ambient occlusion, and post-processing on the low-end profile by default. Add them only behind capability/performance tiers.

### Adaptive quality

The engine should have device profiles, not one aggressive default:
- Low: short view distance, one generation worker, one mesh worker, small queues, low particles, no costly effects.
- Balanced: modest distance and bounded background work.
- High: enabled only when sustained frame-time and memory headroom justify it.

Adapt background work gradually. On frame misses or memory pressure, reduce generation, meshing, prefetch, and upload work first; preserve input responsiveness and the current visible scene.

## Ordered implementation batches

### Batch A — Audit and instrumentation (first) — in progress
- [x] Map the primary allocation/queue paths in generation, meshing, runtime, JNI, Java transfer, and GLES rendering.
- [x] Add allocation-free frustum sphere culling to the GLES terrain preview, with a conservative region bound and JVM unit tests.
- [ ] Map remaining less-visible allocation paths and expose useful counters for diagnostics.
- [x] Identify the preview draw path, GL resource lifetime, culling point, and upload limits.
- [ ] Add complete counters for resident region bytes, CPU mesh bytes, worker snapshots/results, transfer buffers, GPU buffers, draw calls, and upload bytes.
- [x] Track visible and culled GPU region counts, draw calls, uploaded bytes, and current VBO payload bytes in the preview renderer.
- Note: this culling is limited to the existing GLES preview. The production/playable world renderer does not exist yet, so its visibility pipeline remains future work.
- Establish baseline frame-time percentiles and memory measurements on the target ARMv7 device when available.
- Do not change worker counts or claim performance gains in this batch.

### Batch B — Bounded memory and scheduling — in progress
- [x] Preflight generation dispatch against remaining chunk-payload budget.
- [x] Preflight mesh snapshot/result reservation against the CPU payload budget before cloning worker inputs; defer and requeue work when the reservation does not fit.
- [x] Make generation and mesh worker submission respect estimated byte reservations as well as job-count limits.
- Reduce redundant region cloning where safe.
- Add hysteresis to memory trimming and prevent repeated load/evict churn.
- Verify cancellation, stale result rejection, and dirty-data protection.

### Batch C — Continuous world-space API
- Add world-coordinate queries and edits above the existing region store.
- Add player-centered streaming updates and predictive prefetch.
- Keep storage coordinates and save format backward-compatible.
- Add seam tests for negative coordinates, region boundaries, edits, and neighbor arrival/removal.

### Batch D — Terrain quality
- Introduce multi-scale deterministic terrain sampling and biome blending.
- Keep generation incremental and cancellable.
- Add deterministic golden tests across positive and negative world coordinates.
- Add caves and structures as separately budgeted passes after the surface pipeline is stable.

### Batch E — Renderer efficiency
- Add frustum culling and visibility prioritization to the eventual production world renderer (the current preview implementation is not a substitute).
- Add distance-tiered terrain representation and bounded mesh uploads.
- Measure draw calls, vertex/index counts, GPU buffer bytes, and frame-time percentiles.
- Ensure LOD transitions do not create holes or visible seams.

### Batch F — Device validation
- Run the full automated suite once the implementation batch is complete, as requested.
- Then validate on ARMv7 device: sustained movement, region transitions, edits, save/reopen, low-memory pressure, pause/resume, and long-session stability.
- Record FPS/frame-time percentiles, peak PSS/RSS where available, GPU buffer estimates, temperature/throttling observations, and crash/ANR results.
- Do not publish a release APK until all relevant acceptance gates pass.

## Acceptance criteria

- The world appears continuous while the player crosses internal region boundaries.
- No world-sized RAM allocation or world-sized GPU mesh exists.
- All queues and in-flight payloads have hard byte and item limits.
- Dirty/uncommitted world edits are never silently evicted.
- Terrain is deterministic for the same seed and world coordinates.
- Frame-time spikes from generation, meshing, or upload are bounded and observable.
- Low profile remains stable on ARMv7 during sustained movement.
- Performance claims are supported by repeatable target-device measurements.
