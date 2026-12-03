# Chunk binary record format

Rustoria chunk data has a platform-independent binary codec. This is an
in-memory encode/decode contract only; it does not open, create, or write files.

## Version 1 record

All integer fields use little-endian byte order.

| Offset | Size | Field |
| --- | ---: | --- |
| 0 | 4 | Magic bytes: `RSTC` |
| 4 | 2 | Chunk format version (`1`) |
| 6 | 4 | Chunk X coordinate (`i32`) |
| 10 | 4 | Chunk Z coordinate (`i32`) |
| 14 | 4 | Block count (`u32`, exactly 16,384) |
| 18 | 32,768 | Block IDs, each an unsigned 16-bit value |

The header is 18 bytes and the complete uncompressed record is 32,786 bytes.
Block values are serialized in the same order as the chunk's in-memory block
vector. Unknown block IDs are retained as raw `u16` values so a newer content
registry does not destroy data when an older build reads a world.

## Validation

Decoding rejects truncated or extended records, incorrect magic, unsupported
format versions, and any block count other than the fixed chunk size. A
successfully decoded chunk starts clean (its current and saved revisions are
both zero). Encoding does not change the source chunk's revision.

## Deliberate boundaries

This format does not include compression, checksums, block palettes, per-block
metadata, region files, directory layout, or file I/O. Those need separate,
versioned designs. A future save worker must acknowledge the exact snapshot
revision it wrote so edits made during an asynchronous write remain dirty.

See `docs/ANDROID_STORAGE.md` for the required Android save-location policy.
