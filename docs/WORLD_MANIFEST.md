# World manifest format (RSTM v1)

## Purpose and status

The file `world.manifest` is a deterministic inventory for a committed world snapshot. The portable Rust codec lives in `crates/world/src/manifest.rs`.

The codec is implemented, but it is **not yet connected to save/load orchestration or Android SAF**. It does not by itself make a multi-file save transactional. A future coordinator must stage all files for a new generation, verify them, and only then atomically publish the manifest. Until that coordinator and recovery policy exist, the current guarantee remains per-file atomic replacement only.

## Binary layout

All integers are little-endian. The file has a 28-byte header, zero or more 16-byte chunk entries, and an 8-byte trailer.

| Offset | Size | Field |
|---:|---:|---|
| 0 | 4 | ASCII magic RSTM |
| 4 | 2 | Manifest version (1) |
| 6 | 2 | Flags (must be zero in v1) |
| 8 | 8 | Non-zero save generation |
| 16 | 8 | FNV-1a 64-bit digest of the exact world.rstw bytes |
| 24 | 4 | Chunk entry count, maximum 65,536 |
| 28 | 16 × count | Sorted chunk entries |
| end − 8 | 8 | FNV-1a 64-bit digest of every preceding manifest byte |

Each chunk entry contains:

- x: signed 32-bit chunk coordinate.
- z: signed 32-bit chunk coordinate.
- digest: FNV-1a 64-bit digest of the exact encoded .rstc bytes.

Entries must be strictly sorted by (x, z). Duplicate coordinates, unknown versions/flags, invalid lengths, zero generations, oversized inventories, and digest mismatches are rejected.

## Integrity and compatibility

FNV-1a is used only to detect accidental corruption and mismatched file contents. It is not cryptographically secure and must not be treated as an authenticity or anti-tampering mechanism.

The existing RSTW metadata and RSTC chunk formats remain unchanged. The manifest is an additive sidecar format; worlds without a manifest remain legacy worlds until a migration policy is implemented. A reader must not silently rewrite a legacy world merely because the sidecar is absent.

## Required transaction protocol before gameplay use

1. Select the next generation without modifying the currently committed manifest.
2. Write every chunk snapshot for that generation to generation-scoped staging names; retain the currently committed generation.
3. Write and sync the metadata snapshot and manifest for the staged generation.
4. Re-read and validate the staged metadata, chunk digests, and manifest digest.
5. Atomically replace the manifest as the single commit point.
6. Only after the commit point is durable may old-generation files be garbage-collected.
7. On startup, trust only the last valid committed manifest; incomplete unreferenced staging files are cleanup candidates, never authoritative data.
8. If the newest manifest is corrupt, preserve it and all referenced files for recovery; do not silently create an empty world or overwrite it.

The current SAF adapter only supports the legacy logical names. Generation-scoped naming, manifest read/write, provider-specific sync guarantees, migration, recovery UI, and fault injection at every transaction boundary remain future work.


## Generation commit API groundwork

The Rust world crate now also exposes `GenerationWorldStorage`, `WorldSnapshot`, `commit_snapshot`, and `load_committed_snapshot` from `crates/world/src/transaction.rs`.

The coordinator requires a backend to keep files immutable and generation-scoped, and to implement `commit_manifest` as an atomic replacement. It validates metadata and chunk payloads before staging, writes metadata and all chunks under the new generation, reads them back byte-for-byte, builds the manifest from the verified bytes, and publishes that manifest last. Loading follows only the committed manifest and verifies metadata and every chunk before returning them. It never deletes older generations.

This API accepts a **complete snapshot**, not a dirty-chunk delta. That is intentional for this first safe protocol: carrying unchanged chunks forward requires a backend-level immutable-generation copy/link operation or a verified reference model. Do not adapt it to overwrite legacy fixed chunk names. A failed staging operation may leave orphaned generation files; they are harmless because no committed manifest references them. Cleanup must be a separate operation that first proves a generation is not current and is not needed for recovery.

The protocol is still an abstraction only. The Android SAF adapter does not implement `GenerationWorldStorage`, so this API is not yet used by the application. Provider-specific atomic manifest replacement and sync durability still require instrumentation and device validation.
