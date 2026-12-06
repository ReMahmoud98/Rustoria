# Player + World Atomic Save Protocol

Status: design gate for Phase 1. This document specifies the source-level contract before changing the serialized manifest or storage traits. It is not an implementation claim.

## Existing protocol verified on 2026-12-06

- `WorldManifest` v1 authenticates metadata bytes and the ordered chunk inventory only.
- `GenerationWorldStorage` stages and reads generation metadata/chunks, then publishes a single manifest.
- `commit_snapshot` validates metadata and chunk payloads, stages them, reads them back, and only then calls `commit_manifest`.
- `load_committed_snapshot` reads the committed manifest once and loads the exact generation.
- `GameSession::save_player_state` / `load_player_state` encode player, numeric block inventory, tick and survival separately. They are not part of the generation transaction.
- Therefore the current committed generation is not a complete playable-session save.

## Required format evolution

1. Keep the v1 manifest decoder unchanged in behavior. A v1 manifest means **no player snapshot is attached**; it must never be interpreted as a digest of empty/default player bytes.
2. Introduce manifest v2 with an explicit player-snapshot presence flag and a 64-bit digest when present. Keep the version-specific header length explicit; reject unknown flags, truncated records, oversized player records and trailing bytes.
3. Add a bounded player payload to `WorldSnapshot`. The payload must be validated by the gameplay save decoder before staging. The world crate must not depend on gameplay; use a small storage-neutral validated byte record and let the gameplay/session integration perform semantic decoding.
4. Add generation-scoped player read/write operations to `GenerationWorldStorage`. Implementations must store immutable bytes under the same generation identifier as metadata/chunks.
5. During commit: validate every payload before writes; stage metadata, chunks and player bytes; read every staged payload back; compare exact bytes and calculate manifest digests; publish the one manifest only after all verification succeeds.
6. During load: pin one parsed manifest; read metadata, chunks and player from its generation only; verify all digests; return a typed distinction between legacy v1 (player absent) and v2 (player present). Missing/corrupt player data in a v2 manifest is a hard error, never a default spawn.
7. Keep prior generations. Do not garbage-collect staging or old generations until recovery policy and backend durability guarantees are implemented and tested.

## Compatibility and migration

- Existing v1 worlds remain readable as world-only snapshots.
- A caller may explicitly migrate a v1 world by supplying a deliberate initial player state and committing a new v2 generation. Migration must not mutate the old generation and must not run implicitly during read.
- Unknown content IDs must not be silently mapped to a different block. Numeric runtime block IDs in player save v2 are not stable identities; stable-key/palette migration remains a separate required sub-phase.
- Any player payload format upgrade must retain bounded decoding, exact length/version checks, checksum validation and non-mutating failure behavior.

## Storage adapter obligations

Every generation storage backend must guarantee:
- generation files are immutable once staged;
- read-after-write returns the exact staged bytes;
- manifest replacement is atomic and leaves the old manifest authoritative on failure;
- transactions are serialized per world;
- an error after a possibly completed manifest replacement is surfaced as an ambiguous durability result that callers can verify by rereading the manifest;
- no cleanup removes the last known-good committed generation.

The filesystem/test backend and Android SAF backend must both implement these guarantees. A SAF implementation must not assume rename semantics that the document provider does not guarantee.

## Required tests before marking Phase 1 complete

- v1 manifest round-trip and old-world load remain unchanged;
- v2 manifest round-trip with and without player snapshot;
- reject unknown versions/flags, malformed lengths, checksum mismatch and oversized player payload before allocation;
- successful player + world save/reload preserves all player, inventory and survival fields;
- fail each individual stage write and read-back; previous manifest remains authoritative;
- fail manifest publication; previous generation remains loadable;
- corrupt or remove player bytes after commit; v2 load fails explicitly;
- read pinned manifest while a newer generation is published; load never mixes generations;
- explicit v1-to-v2 migration preserves v1 bytes and produces a valid v2 generation;
- concurrent save attempts serialize and generation numbers remain strictly increasing.

## Implementation order

1. Extend manifest format and compatibility tests.
2. Extend generation storage contract and all implementations.
3. Extend snapshot build/commit/load paths.
4. Integrate `GameSession` save bytes at the gameplay/application boundary.
5. Run formatter, complete workspace tests, static checks and adapter-specific tests.
6. Update the master plan only after tests pass. Do not build an APK until the full source/CI/device gates are met.
