# Deterministic terrain generation

Rustoria's first terrain generator lives in `crates/world/src/terrain.rs`.
It is a pure Rust, dependency-free heightmap generator intended as a small
baseline before more expensive terrain features are considered.

## Current behavior

- A caller supplies a 64-bit seed to `TerrainGenerator`.
- A configurable integer value-noise field creates smooth rolling surface
  heights from absolute world X/Z coordinates.
- The default surface is centered at Y=64 with amplitude 16 and a 24-block noise
  cell size.
- Each column contains grass at the surface, three dirt blocks below it, stone
  deeper down, and air above.
- Chunk generation is deterministic for a given seed and chunk position.
- The cancellable generation entry point checks a streaming job's cancellation
  token before work, between Z rows, and before returning; a cancelled partial
  chunk is discarded.
- Negative world coordinates use Euclidean division/remainder through the
  same absolute-coordinate sampling path as positive coordinates.
- The generator uses integer arithmetic and a small SplitMix64-style hash;
  it introduces no third-party crate dependency.

## Explicit boundaries

This is not a complete terrain system. It does not generate caves, ores,
biomes, trees, structures, water, lighting, or surface decorations. It does
not schedule background jobs, poll streaming cancellation tokens, save seed
metadata, or insert chunks into `World`; the caller owns those lifecycle steps.

The current chunk height is fixed at 256 blocks. Terrain configuration is
validated to keep the generated surface inside Y=1..255. Existing 64-high
chunk records remain readable through the v1-to-v2 chunk migration. The
generator is not yet benchmarked on ARMv7 hardware, so no performance claim is
made until measurements are collected on the target device.

## Reproducibility contract

For the same generator seed, configuration, and chunk position, generation
must produce the same block values. A future world format must persist both
the seed and a version for the terrain algorithm so later algorithm changes
do not silently alter existing worlds.
