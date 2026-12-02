# Rustoria roadmap

## Phase 0 — repository and build foundation

- [x] Create a Rust Cargo workspace.
- [x] Add portable world and renderer boundary crates.
- [x] Add initial unit tests for chunk indexing and negative coordinates.
- [x] Add CI checks for the workspace on stable Rust.
- [ ] Keep CI warning-free as the engine grows.

## Phase 1 — Android and ARMv7 feasibility

- [ ] Confirm NDK, SDK, minimum Android API, and Rust target versions.
- [ ] Build a minimal native Rust library for `armv7-linux-androideabi`.
- [ ] Add Android app packaging and lifecycle integration.
- [ ] Verify launch, pause/resume, touch input, and clean shutdown on target hardware.

## Phase 2 — first rendered scene

- [ ] Benchmark candidate graphics backends on ARMv7.
- [ ] Render a clear frame, then a single textured cube.
- [ ] Add camera matrices and touch-controlled camera movement.
- [ ] Measure frame time, memory, and thermal behavior.

## Phase 3 — streamed playable voxel slice

- [x] Add a budgeted chunk-request planner with visible and prefetch priorities.
- [ ] Add asynchronous chunk generation with a strict per-frame work budget.
- [ ] Add chunk mesh generation and camera-frustum visibility.
- [ ] Add deterministic terrain generation with a world seed.
- [ ] Add player movement and block collision.
- [ ] Add block interaction and a basic hotbar.

## Phase 4 — survival systems

- [ ] Add inventory, crafting, tools, items, entities, and world persistence.
- [ ] Add audio and settings.
- [ ] Profile and optimize for low-memory ARMv7 devices.

## Phase 5 — extensions

- [ ] Specify a versioned Rustoria Mod API.
- [ ] Define data-only content packs and a safe extension boundary.
- [ ] Decide whether mods use WebAssembly or trusted native plugins.
- [ ] Document compatibility guarantees and security limitations.

## Streaming and performance principles

- Keep the world divided into independent chunks; never require loading the whole world.
- Prioritize chunks around the player and prepare only a small configurable ring ahead.
- Apply explicit limits to resident chunks and concurrent generation jobs.
- Unload or evict distant chunks while preserving modified chunks through persistence.
- Use camera-frustum culling at render time; distance-based chunk selection alone is not visibility testing.
- Treat mod-provided content as data consumed by the same bounded world pipeline.

## Compatibility scope

Rustoria is a clean-room implementation inspired by selected gameplay and technical ideas from the Minecraft 1.10.2 era. It is not a port of Minecraft source code and does not promise compatibility with Minecraft Java, Forge, or Java JAR mods.
