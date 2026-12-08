# World metadata format

Rustoria stores world identity and persistent gameplay state in a bounded,
versioned record implemented in `crates/world/src/metadata.rs`.

## Current format

The current world metadata format is version 4 and the current terrain
algorithm marker is version 3. The fixed header retains the original 19-byte
layout:

| Offset | Size | Meaning |
|---:|---:|---|
| 0 | 4 | Magic bytes: `RSTW` |
| 4 | 2 | World format version (`4`) |
| 6 | 2 | Terrain algorithm version (`3`) |
| 8 | 8 | World seed |
| 16 | 1 | Terrain base height |
| 17 | 1 | Terrain amplitude |
| 18 | 1 | Terrain noise cell size |

The current record appends versioned world rules, player state (including
first-person yaw/pitch), and the bounded player inventory. Its total length is
defined by `WORLD_METADATA_SIZE`, not by the legacy 19-byte header alone.

The current terrain generator creates 256-block-high chunks with a default
surface profile centered at Y=64. Existing metadata with terrain algorithm
versions 1 and 2 remains readable; new metadata is written with version 3.

## Compatibility and validation

The decoder supports world metadata versions 1 through 4 and validates the
exact record size associated with each version. Missing player/rule fields
are migrated to safe defaults in memory. Reading a save does not rewrite it;
the next successful save writes the current format.

Unknown magic bytes, unsupported world or terrain versions, malformed lengths,
invalid terrain settings, and corrupt gameplay subrecords are rejected.

## Scope

This record stores world seed/configuration and player/gameplay state. Chunk
voxel data is stored in the separately versioned RSTC format. See
`docs/CHUNK_SERIALIZATION.md` for v1 64-high compatibility and current v2
256-high chunk records.
