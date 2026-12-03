# World metadata format

The world crate defines a small, versioned metadata record in
`crates/world/src/metadata.rs`. It is a serialization contract, not a file
storage implementation.

## Binary layout

All multi-byte integers are little-endian. The record is exactly 19 bytes.

| Offset | Size | Meaning |
|---:|---:|---|
| 0 | 4 | Magic bytes: `RSTW` |
| 4 | 2 | World format version |
| 6 | 2 | Terrain algorithm version |
| 8 | 8 | World seed |
| 16 | 1 | Terrain base height |
| 17 | 1 | Terrain amplitude |
| 18 | 1 | Terrain noise cell size |

The initial supported world format and terrain algorithm versions are both 1.

The encoder/decoder and validation tests passed GitHub Actions run
`47058153358` together with formatting, workspace checks, and Clippy.

## Validation

Decoding rejects incorrect lengths, unknown magic bytes, unsupported format
versions, unsupported terrain algorithm versions, and invalid terrain
settings. It does not silently reinterpret unknown data.

## Scope and next steps

This record can be encoded and decoded without heap allocation or third-party
dependencies. It does not read or write files, save chunks, store player state,
or provide crash-safe atomic replacement. A future persistence layer must
write metadata atomically and retain compatibility fixtures for each released
format version.

When the terrain algorithm changes incompatibly, increment
`TERRAIN_ALGORITHM_VERSION` and provide an explicit migration or compatibility
path rather than silently changing old worlds.
