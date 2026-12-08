# Atomic World + Player Save Protocol — Design Record

Status: implementation contract; not yet implemented or validated.

## Goal

A committed Rustoria world generation is one indivisible logical snapshot containing world metadata, every chunk listed by the manifest, one bounded player/session snapshot, and a stable content-schema identity used to interpret namespaced block and item keys.

The manifest is the only commit pointer. A loader must never combine files from different generations.

## Compatibility

- Keep decoding manifest version 1 exactly as it is today.
- Version 1 contains metadata and chunk digests only. It is a legacy world format, not a complete player-session snapshot.
- Add a version 2 decoder/encoder as a separate format path. Do not reinterpret v1 reserved bytes or change v1 sizes.
- Legacy v1 worlds require an explicit migration operation. Migration reads and verifies the complete v1 generation, obtains a caller-supplied migration policy for player spawn/inventory and content-ID mapping, stages v2, verifies it, and publishes the v2 manifest last.
- Never mutate or delete the v1 generation during migration. A failed migration must leave v1 loadable.

## Version 2 manifest layout

All integers are little-endian. Keep the existing four-byte magic RSTM.

| Field | Size | Meaning |
|---|---:|---|
| magic | 4 | RSTM |
| version | 2 | 2 |
| flags | 2 | Must be zero |
| generation | 8 | Nonzero, at most i64::MAX |
| metadata digest | 8 | FNV-1a-64 of exact metadata bytes |
| player digest | 8 | FNV-1a-64 of exact player snapshot bytes |
| content schema digest | 8 | FNV-1a-64 of canonical schema identity bytes |
| chunk count | 4 | Bounded by MAX_MANIFEST_CHUNKS |
| chunk entries | 16 each | x:i32, z:i32, digest:u64, sorted by (x,z), no duplicates |
| record digest | 8 | FNV-1a-64 of every preceding manifest byte |

The v2 header is 44 bytes; each chunk entry remains 16 bytes; trailer remains 8 bytes. The decoder must use checked arithmetic and validate exact total length before allocating the entry vector. FNV is accidental-corruption detection, not cryptographic authentication.

## Generation storage contract

Extend the generation-scoped storage abstraction with required methods to write/read player bytes for a generation. Do not add default no-op implementations. Add a required operation for canonical content-schema identity bytes, or include those bytes in the player/session payload with a separately authenticated manifest digest; choose one representation consistently and test it.

Storage requirements:
1. with_transaction serializes the entire stage/verify/publish operation for one world.
2. Generation files are immutable after publication.
3. commit_manifest atomically replaces the sole committed manifest. If it reports failure, the prior manifest must remain authoritative and readable.
4. Backends unable to guarantee those semantics must not advertise the v2 atomic-save capability.

## Commit algorithm

1. Reject invalid generation IDs, oversized player bytes, invalid metadata, invalid chunks, duplicate coordinates, and invalid content-schema identity before any write.
2. Read and parse the current manifest; require a strictly increasing generation.
3. Stage metadata, player snapshot, content-schema identity, and all chunks under the new generation.
4. Read back every staged file and compare exact bytes; independently decode/validate metadata, player snapshot, and chunks.
5. Construct v2 manifest digests from the verified read-back bytes.
6. Atomically publish the v2 manifest as the final operation.
7. Never delete the old generation in this commit path. Orphan cleanup is a separate bounded maintenance operation and may delete only generations proven not to be referenced by the committed manifest or an active reader.

## Load algorithm

1. Read the committed manifest once and pin its parsed representation.
2. Dispatch v1 to the legacy-world reader and return an explicit LegacyNeedsMigration/legacy result; do not fabricate player data.
3. For v2, read metadata, player, schema identity, and chunks only from the pinned generation.
4. Validate every digest before decoding.
5. Decode player state and resolve all stable content keys against the loaded registry. Unknown keys must be retained as recoverable opaque content or surfaced as a structured missing-content result; never remap by numeric position.
6. Any missing file, digest mismatch, invalid payload, or incompatible schema returns a typed error. No default player fallback and no mixed-generation recovery.

## Player and content payload requirements

- Define a new player save version with bounded length and explicit schema version.
- Replace durable Block(u16) inventory identity with namespaced ContentKey values. Runtime numeric IDs are assigned only after registry resolution.
- Preserve position, velocity/orientation, selected hotbar, all inventory slots, tick/survival state, and future session flags in a deterministic encoding.
- Validate finite/bounded movement state, slot count, stack count, key length/format, and aggregate payload size before allocation.
- Canonical content-schema identity must be deterministic: sorted namespaced keys plus stable definition/version fingerprints. It must not depend on hash-map iteration or runtime numeric IDs.

## Required tests before integration is called complete

- v1 byte-for-byte decode compatibility and rejection of malformed v1.
- v2 empty-world and multi-chunk round trips, including negative coordinates.
- v2 player and schema digest validation.
- truncated/extended/oversized manifest and player payload rejection before unbounded allocation.
- duplicate/unsorted chunk rejection and generation overflow handling.
- interrupted metadata/player/schema/chunk staging leaves old manifest authoritative.
- read-back corruption for each payload type prevents manifest publication.
- manifest publication failure leaves previous generation loadable.
- missing/corrupt player never silently defaults.
- loader pins one manifest and never mixes generations.
- explicit v1-to-v2 migration preserves v1 and is retry-safe.
- unknown content keys survive as recoverable data without numeric-ID reassignment.

## Current implementation status

The repository now implements v2 generation manifests that authenticate metadata, stable-key chunk payloads, and a player snapshot in one committed generation. The active gameplay path builds a stable-key world/player snapshot in Rust, stages and reads back each generation file through the Android SAF adapter, then publishes the manifest as the final commit point. Player payloads use the content-aware RPLY v4 format; legacy v1 manifests without a separate player snapshot have an explicit compatibility path. The Android save worker commits immutable snapshots off the GL thread and reports completion to the native owner. The protocol is implemented, but not yet fully release-validated: safe orphan-generation garbage collection, opaque recovery for missing content keys, provider/device matrix testing, and process-death fault testing remain open.
