# Rustoria gameplay implementation batch

This checklist tracks implementation work before the next dedicated validation pass. Do not mark a feature complete merely because its data model exists.

## Implemented source foundations in current batch

- [x] Add gameplay workspace crate.
- [x] Add player state, eye position, look vector and bounded fixed-step movement.
- [x] Add basic voxel AABB collision and grounded jump behavior.
- [x] Add grid DDA block raycast with hit face / placement cell.
- [x] Add fixed-size 27-slot inventory and 9-slot hotbar.
- [x] Add initial single-player session wrapper.
- [x] Add mine/place interaction path and player-overlap placement rejection.
- [x] Add namespaced block content registry with reserved mod ID range.
- [x] Add original pixel-art visual direction and GLES2/ARMv7 asset pipeline specification.
- [x] Add Rust mod API, package metadata and dependency/lifecycle foundations.

## Remaining implementation batch

- [ ] Refactor player collision to swept-axis resolution with robust floor/ceiling and unloaded-chunk boundaries.
- [ ] Add block-selection outline data and interaction cooldown / reach configuration.
- [ ] Add block face material/texture IDs and generated atlas UV metadata.
- [ ] Add item definitions and recipes to the content registry.
- [ ] Add world session save/load integration with existing transactional persistence.
- [ ] Add world seed and player state serialization with versioning.
- [ ] Add WASM runtime adapter behind a feature boundary; choose engine only after ARMv7 build/memory/license review.
- [ ] Add mod capability declarations and bounded host API.
- [ ] Add in-game menu/HUD screen model and touch input mapping.
- [ ] Replace diagnostic-only GLES activity with the actual gameplay renderer and input loop.
- [ ] Add original starter textures and asset manifest.
- [ ] Add mod sample that registers a custom block and verifies save/reopen identity.

## Known design risks to resolve

- Current world chunk persistence stores compact numeric block IDs. Modded content must be mapped through stable namespaced keys and a versioned palette; do not persist transient mod IDs as permanent identities.
- The current player collision is a first-pass discrete AABB controller and needs swept collision before high-speed movement or mobile frame hitches are safe.
- The current block registry is in-memory and not yet wired to chunk serialization or renderer materials.
- The mod loader currently validates metadata and dependency ordering only; it does not execute WASM.
