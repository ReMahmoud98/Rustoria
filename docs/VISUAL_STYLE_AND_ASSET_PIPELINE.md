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

## Procedural bootstrap atlas (2026-12-09)

- The Rust content registry now emits a deterministic 256×256 RGBA8 bootstrap atlas from the stable texture manifest. Tiles are 16×16 with nearest-neighbor intent; transparent pixels are generated for foliage and sprite-like items.
- These procedural patterns are original Rustoria source and allow the renderer pipeline to be developed without borrowing third-party artwork. They are not yet the final approved art set.
- The final asset pipeline must still retain editable/source pixel assets and provenance metadata. Once reviewed art replaces a procedural tile, preserve the stable texture key and manifest slot so save/content identity is not coupled to file names.
- GLES2 upload, UV attributes, atlas sampling, and device visual acceptance are still pending.


## Atlas UV sampling coordinates — 2026-12-09

`AtlasRegion::uv_corners` exposes normalized texel-center coordinates in consistent quad order, inset by half a texel from the region edges. This is a sampling contract for future GLES atlas consumers; it does not itself upload a texture or change the current placeholder-color renderer.


### Dropped-item cube readability — 2026-12-09

Dropped-item cubes now use fixed per-face brightness factors over the existing presentation palette. This gives the six cube faces a consistent low-poly depth cue while preserving the 10-byte vertex layout and bounded geometry allocation. It is not dynamic lighting and does not replace atlas-backed item textures.


## Refined original pixel-art material pass — 2026-12-09

- Reworked the built-in 16×16 material generator around clustered pixel groups and material-specific motifs rather than independent per-pixel noise.
- Stone and bedrock use restrained masonry variation; dirt and grass use separate earthy/vegetation palettes; sand uses soft ripple bands; logs use longitudinal grain and end rings; ores use distinct mineral clusters; foliage keeps transparent canopy gaps.
- Item sprites now use clearer silhouettes and small highlight/shadow groups for tools, food, leather, wool, and creature resources.
- All patterns are deterministic from stable texture keys and remain original Rustoria artwork. This is a bootstrap art-quality pass, not copied Minecraft textures and not a claim of final artist-reviewed assets.
- Added palette, contrast, cutout-alpha, and sprite-silhouette regression coverage. Nearest-neighbor sampling remains the intended first GLES2 baseline.
