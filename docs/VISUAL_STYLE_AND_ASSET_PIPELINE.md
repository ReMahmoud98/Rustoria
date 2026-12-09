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
- The dropped-item GLES2 path now uploads and samples this atlas using face-oriented UVs. Terrain chunk UV/material integration and device visual acceptance remain pending.


## Atlas UV sampling coordinates — 2026-12-09

`AtlasRegion::uv_corners` exposes normalized texel-center coordinates in consistent quad order, inset by half a texel from region edges. The dropped-item path now consumes these UVs in its packed vertex stream and samples the GLES2 atlas texture; terrain chunk mesh consumption remains pending.


### Dropped-item cube readability — 2026-12-09

The initial fixed face-brightness palette pass was an interim measure and has been superseded by atlas-backed item textures. Each cube face now maps its own in-face axes to the correct tile UV orientation while preserving the 10-byte vertex stride.


## Refined original pixel-art material pass — 2026-12-09

- Reworked the built-in 16×16 material generator around clustered pixel groups and material-specific motifs rather than independent per-pixel noise.
- Stone and bedrock use restrained masonry variation; dirt and grass use separate earthy/vegetation palettes; sand uses soft ripple bands; logs use longitudinal grain and end rings; ores use distinct mineral clusters; foliage keeps transparent canopy gaps.
- Item sprites now use clearer silhouettes and small highlight/shadow groups for tools, food, leather, wool, and creature resources.
- All patterns are deterministic from stable texture keys and remain original Rustoria artwork. This is a bootstrap art-quality pass, not copied Minecraft textures and not a claim of final artist-reviewed assets.
- Added palette, contrast, cutout-alpha, and sprite-silhouette regression coverage. Nearest-neighbor sampling remains the intended first GLES2 baseline.


## Dropped-item atlas integration — 2026-12-09

- The Android JNI bridge fills a 256×256 RGBA8 direct buffer from the Rust BaseGameContent registry; the Rust GLES layer uploads it with nearest-neighbor filtering and clamp-to-edge wrapping.
- The dropped-item program now uses a UV attribute and sampler2D fragment shader with alpha cutout. Item presentation indices resolve through the same stable registry mapping used by the CPU content catalogue.
- Position remains three native-endian u16 values and UV occupies two normalized u16 values, preserving the 10-byte vertex stride and existing bounded VBO allocation.
- Atlas texture memory (262,144 bytes) and the item VBO remain charged to the shared GPU budget. The texture is recreated on EGL context creation and deleted during orderly release.
- This milestone covers dropped items only. Terrain chunk atlas sampling and Android visual/device validation remain separate acceptance gates.
