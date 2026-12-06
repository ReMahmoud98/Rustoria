# Rustoria visual style and asset pipeline

## Visual target

Rustoria aims for the readable, low-resolution visual language of classic voxel sandbox games: cubic silhouettes, nearest-neighbor pixel textures, clear material colors, a calm sky gradient, distant fog, simple vegetation, and a compact first-person HUD. This is a genre/style target, not a reproduction of Minecraft's protected art, UI, sounds, names, or branding.

## Original asset rules

- Every texture must be drawn for Rustoria or used under a compatible documented license.
- Initial terrain texture tile: 16×16 RGBA pixels, nearest-neighbor sampling, no mipmaps in the first GLES2 baseline.
- Atlas layout and tile IDs are generated from a manifest; never hard-code atlas coordinates in gameplay code.
- Block faces may have distinct top/side/bottom textures.
- Transparent and cutout materials are rendered in separate queues from opaque terrain.
- Keep a source file (PNG or lossless equivalent) and attribution/license metadata for every shipped asset.
- UI icons and fonts must be original or properly licensed; no copied Minecraft inventory slots, hotbar, crosshair, or fonts.

## First asset set

1. Grass top, grass side, dirt, stone, sand, gravel.
2. Log side/end, planks, leaves, water surface.
3. Coal-like and metal ores with original visual designs.
4. Sky gradient, cloud texture, simple sun/moon sprites.
5. Original hotbar, selection frame, crosshair, inventory panel and touch controls.

## Renderer order

1. GLES2 opaque chunk pass using atlas UVs and nearest filtering.
2. Back-face culling and greedy mesh faces; preserve face material IDs.
3. Distance fog and sky background.
4. Cutout foliage pass.
5. Transparent water pass with depth-write disabled and sorted chunk surfaces where feasible.
6. Simple directional shading/AO approximation only after stable frame time on ARMv7.

## ARMv7 performance constraints

- Keep texture atlas dimensions within a conservative GLES2-compatible limit; start at 256×256 and measure.
- Avoid per-block draw calls. Batch by chunk and material pass.
- Reuse CPU staging buffers and cap mesh uploads per frame.
- Avoid expensive real-time shadow maps on the initial target.
- Expose render distance, particles, and lighting quality as settings.
- Measure memory and frame pacing on the actual target device; desktop performance is not acceptance evidence.

## Acceptance

A visual milestone is accepted only when a playable world shows at least grass, dirt, stone, sky, first-person camera, block selection outline, hotbar, and working block placement/mining, with original assets and stable rendering on ARMv7.
