

## Latest CPU memory-budget implementation

- [x] Account for reserved chunk block payloads, CPU mesh payloads, and particle storage capacity.
- [x] Apply a configurable memory payload budget (64 KiB–512 MiB).
- [x] Under pressure, evict the farthest clean non-center chunks first and enqueue neighboring mesh rebuilds.
- [x] Keep dirty chunks protected from eviction until persistence confirms they are saved.
- [ ] Include allocator/container overhead and actual GPU allocations in memory telemetry.
- [ ] Connect budget controls to persisted Android settings and verify SAF save-before-evict behavior in gameplay.

Memory figures are payload-capacity estimates, not total process RSS. The current terrain prototype has no live gameplay persistence loop, so dirty chunks are deliberately not evicted.
