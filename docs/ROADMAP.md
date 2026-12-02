# Rustoria roadmap

## Phase 0 — repository and build foundation

- [x] Create a Rust Cargo workspace.
- [x] Add portable world and renderer boundary crates.
- [x] Add initial unit tests for chunk indexing and negative coordinates.
- [ ] Run CI on stable Rust and keep the workspace warning-free.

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

## Phase 3 — playable voxel slice

- [ ] Add chunk mesh generation and frustum visibility.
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

## Compatibility scope

Rustoria is a clean-room implementation inspired by selected gameplay and technical ideas from the Minecraft 1.10.2 era. It is not a port of Minecraft source code and does not promise compatibility with Minecraft Java, Forge, or Java JAR mods.
