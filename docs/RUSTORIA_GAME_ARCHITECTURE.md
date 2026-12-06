# Rustoria standalone voxel game architecture

## Product decision

Rustoria is an original voxel sandbox game implemented primarily in Rust. It is inspired by the broad genre of block-building sandbox games, but it is not Minecraft, does not contain Minecraft code or assets, and does not promise compatibility with Minecraft Java or Forge mods.

The target visual direction is familiar classic voxel presentation: first-person camera, cubic terrain, small pixel-art textures, block placement/mining, hotbar/inventory, caves, vegetation, water, sky and day/night lighting. All shipped art, audio, names and UI assets must be original or properly licensed.

## Runtime layers

1. **Android application shell** — lifecycle, permissions, SAF tree selection, touch input, orientation and app diagnostics.
2. **Game application** — menu, world catalogue, settings, HUD, inventory and pause flow.
3. **Portable Rust engine** — fixed-step simulation, entity/component model, world state, chunk streaming, collision, ray casting, save scheduling and deterministic seeds.
4. **Renderer** — GLES2-compatible baseline for ARMv7, chunk mesh upload, texture atlas, frustum culling, fog and conservative lighting. Optional higher-quality paths must be capability-gated.
5. **Content registry** — stable namespaced IDs for blocks, items, entities, recipes, biomes and sounds. Numeric runtime IDs are generated from stable names and are never persisted as the sole identity.
6. **Rustoria Mod Runtime** — sandboxed WASM modules, versioned host API, declared capabilities, fuel/instruction budgets, bounded memory, deterministic lifecycle and dependency graph.
7. **Storage** — versioned world format, atomic generation commits, recovery and user-selected SAF storage. Mods receive scoped data access, not arbitrary filesystem access.

## Mod package format (target)

A package is a directory or archive containing:
- `mod.toml`: ID, display name, semantic version, game/API compatibility, module path, dependencies and requested capabilities.
- `mod.wasm`: compiled Rust module targeting the selected WASM ABI.
- optional original assets under a bounded `assets/` tree.

The loader must reject path traversal, duplicate IDs, missing dependencies, cycles, unsupported API versions, excessive package sizes and undeclared capabilities. Package signatures and trusted-source policy are required before public mod distribution.

The initial Rust crates currently implement only manifest validation, a deterministic dependency graph, and a lifecycle contract. They do not yet parse TOML, execute WASM, load assets, register content, or call into gameplay.

## WASM runtime decision gate

Evaluate Wasmi and other small embeddable runtimes against:
- Android ARMv7 support and reproducible builds.
- License compatibility and maintenance status.
- Peak memory and code size.
- Fuel metering / execution limits and memory limits.
- Host function support without unsafe cross-thread access.
- Stable ABI for Rust-authored mods.

Do not select a runtime based on desktop benchmarks alone. Keep the host API runtime-independent until an ARMv7 proof of concept passes. Native `.so` mod loading is not the default because arbitrary native code is not sandboxed and can crash or compromise the app.

## Thread ownership

- Android UI thread: platform UI only.
- Render thread: GLES context and GPU resources only.
- Simulation thread: authoritative game state and mod callbacks.
- Worker pool: chunk generation, meshing preparation, asset decode and bounded background jobs.
- Storage worker: serialized world commits and recovery.

All cross-thread queues must be bounded. GPU objects are created and destroyed on the owning render thread. Mod callbacks that mutate game state are scheduled onto the simulation thread.

## Visual baseline

- Original 16x16 pixel-art texture atlas as a starting point.
- Opaque terrain meshing first; transparent blocks and water use separate passes.
- Greedy meshing and neighbor-aware face culling.
- Chunk visibility and upload budgets per frame.
- GLES2 fallback with conservative texture and vertex formats.
- Touch controls: left movement pad, right look area, jump, crouch/action and hotbar.
- Vanilla-like simplicity is a visual reference only; do not copy Minecraft textures, UI sprites, sounds, mobs, or distinctive assets.

## Ordered implementation gates

1. **Repository/product pivot** — update docs and remove claims that this is a Minecraft launcher.
2. **Portable engine baseline** — deterministic block registry, chunk model, world tick, raycast and block edits.
3. **Playable local loop** — player controller, collision, camera, mining/placing, HUD and hotbar.
4. **World persistence** — create/list/open/save/close/reopen through SAF; crash recovery and backups.
5. **GLES2 gameplay renderer** — terrain atlas, chunk upload, fog, sky, lighting and device profiling.
6. **Content systems** — items, recipes, entities, biomes, audio and world generation.
7. **Mod runtime proof** — one WASM mod on ARMv7 registers one custom block through a bounded host API.
8. **Mod SDK and manager** — package build templates, install/enable/disable, dependencies, permissions and logs.
9. **Multiplayer** — protocol/versioning and server authority after single-player stability.
10. **Device acceptance** — sustained play, memory pressure, thermal behavior, storage fault injection and repeatable performance measurements on the target phone.

## Acceptance rules

A milestone is complete only when tests pass and its acceptance evidence is recorded. A cube preview is not a playable game. A manifest registry is not a mod loader runtime. A WASM module that starts is not a game-integrated mod until it can safely register and use a real gameplay feature.
