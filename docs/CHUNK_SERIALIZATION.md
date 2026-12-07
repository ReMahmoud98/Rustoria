# Chunk binary record format

Rustoria chunk data has a platform-independent binary codec. All integer fields
use little-endian byte order. The current runtime uses 16 × 256 × 16 voxel
chunks, matching the 256-block vertical range of the initial Minecraft 1.10.2-era
gameplay target.

## Version 2 record (current)

| Offset | Size | Field |
| --- | ---: | --- |
| 0 | 4 | Magic bytes: `RSTC` |
| 4 | 2 | Chunk format version (`2`) |
| 6 | 4 | Chunk X coordinate (`i32`) |
| 10 | 4 | Chunk Z coordinate (`i32`) |
| 14 | 4 | Block count (`u32`, exactly 65,536) |
| 18 | 131,072 | Block IDs, each an unsigned 16-bit value |

The header is 18 bytes and the complete uncompressed record is 131,090 bytes.
Block values are serialized in the same order as the chunk's in-memory block
vector. Unknown block IDs are retained as raw `u16` values so a newer content
registry does not destroy data when an older build reads a world.

## Version 1 compatibility

Version 1 stored 16 × 64 × 16 = 16,384 block IDs in a 32,786-byte record.
The decoder continues to accept v1 records, copies their original 64 vertical
layers unchanged, and initializes Y=64..255 to air. Any subsequent save writes
the expanded v2 record. The source save is not rewritten merely by opening it.

## Validation

Decoding rejects truncated or extended records, incorrect magic, unsupported
format versions, and block counts that do not match the selected version.
A successfully decoded chunk starts clean (its current and saved revisions
are both zero). Encoding does not change the source chunk's revision.

## Deliberate boundaries

This format does not include compression, checksums, block palettes, per-block
metadata, region files, lighting, or file I/O. Those need separate, versioned
designs. A save worker must acknowledge the exact snapshot revision it wrote
so edits made during an asynchronous write remain dirty.

See `docs/ANDROID_STORAGE.md` for the required Android save-location policy.
