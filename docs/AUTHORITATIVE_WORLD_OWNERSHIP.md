# Authoritative world ownership decision

## Status

Accepted design decision for the next gameplay/terrain integration batch. This document does not claim that the integration is implemented.

## Problem confirmed in source

The current runtime has two independent world owners:

- `TerrainRuntime` owns the streamed `World` used by generation, chunk lifecycle, mesh snapshots, mesh invalidation, eviction and dirty-save protection.
- `GameSession` owns a separate `World` used by player collision, ray casting, mining, placement and atomic world/player snapshots.

Both types are internally consistent in isolation, but constructing them independently creates two truths. A player can interact with a block in the gameplay copy while the terrain renderer still displays the runtime copy. Copying chunks between them every frame is not an acceptable fix: it adds memory and CPU cost, complicates revisions and dirty-save guarantees, and can lose edits during streaming or save races.

## Decision

The streamed world owned by `TerrainRuntime` must become the one authoritative live world for an active game.

The gameplay session will own player- and player-inventory state, simulation clock, survival state and tick counters. World-dependent gameplay operations will receive a scoped world access supplied by the engine/gameplay coordinator rather than silently consulting a second stored world.

The engine coordinator will serialize world access on the simulation owner thread. It will route block edits through `TerrainRuntime::set_block` (or an equivalent validated edit API), so every successful edit participates in chunk lifecycle protection, dirty tracking and mesh invalidation. Read-only operations such as collision and ray casting will use the same runtime world.

## Required migration sequence

1. **Extract world-independent session state.** Separate player/inventory/survival/tick state from the current `GameSession.world`. Preserve the existing public save format and validation rules.
2. **Introduce scoped world-aware session operations.** Provide tick/collision, target selection, mining and placement operations that take the authoritative world as an explicit argument. Avoid storing references or raw pointers across frames.
3. **Route edits through the runtime.** Mining and placement must preflight inventory/player-overlap rules, then commit through the runtime edit API. Inventory changes must remain transactional if the runtime rejects the edit.
4. **Unify persistence.** Build one atomic world+player snapshot from the runtime's authoritative world and the session's player payload. Never save the stale gameplay copy.
5. **Integrate the frame coordinator.** The Rust gameplay frame coordinator receives both the session state and the terrain runtime on one owner thread. It must not hold a world borrow across worker polling, JNI calls, rendering or storage operations.
6. **Retire the duplicate-world API.** Migrate tests and callers, then remove or deprecate constructors/accessors that imply two independently mutable live worlds.

## Acceptance tests

- A generated runtime chunk is immediately visible to gameplay collision and ray casting without copying the chunk.
- Mining through gameplay changes the exact block read by `TerrainRuntime::world()`.
- Placement through gameplay changes the exact block read by the runtime and schedules the changed chunk plus affected loaded neighbors for remeshing.
- A rejected runtime edit leaves inventory and world unchanged.
- A successful edit marks the chunk dirty and prevents eviction until the existing durable-save acknowledgement path completes.
- Player/world save uses the same runtime world that was rendered; close/reopen restores both the edited block and player/inventory state from one committed generation.
- Negative chunk coordinates and chunk-boundary edits retain the existing topology invalidation behavior.
- No per-frame chunk cloning or full-world copying is introduced.

## Constraints

- Keep the simulation and world rules in Rust.
- Keep Android Java limited to lifecycle, input event forwarding, SAF and GLES context-bound work.
- Preserve bounded worker queues, revision checks, dirty-chunk eviction protection and atomic generation commits.
- Do not add unsafe shared ownership or an unbounded `Arc<Mutex<World>>` access pattern to avoid designing the owner thread.
- Do not start APK packaging as part of this refactor. Host tests and the existing ARMv7/x86_64 native CI gates come first; device validation is a separate, explicitly authorized step.

## Current implementation status

The first integration slice is now implemented:

- `GameplayWorldAccess` provides scoped reads and owner-routed edits; `TerrainRuntime` implements it through its validated edit API.
- `GameSession` exposes external-world tick, raycast, mine, place and snapshot methods.
- `GameplayController::frame_with_world` runs a frame against the supplied world owner.
- `NativeTerrainSession` owns both the controller and `TerrainRuntime`; its frame path passes the runtime as the authoritative world.
- Android JNI forwards touch state to that Rust owner and returns player/target state through a reusable direct buffer. The GLES prototype uses the Rust player transform for its camera and draws the raycast target outline.
- Runtime-backed tests cover streamed-world collision, mining, placement and snapshot construction from the same runtime world.

The native production path no longer allocates a second world: `NativeTerrainSession` constructs `GameSession::new_without_world`, and an integration test asserts that the session has no embedded world. `GameSession` retains an optional legacy world only for isolated tests and migration callers; the remaining cleanup is to migrate those callers and remove the compatibility field and old world-owning methods. The native session now commits the authoritative stable-key snapshot through the generic generation-store protocol, captures chunk revisions before staging, and acknowledges dirty revisions only after the manifest commit succeeds. It can also load the committed generation into a fresh `TerrainRuntime`, restore the player state, and leave `GameSession` worldless. Tests reopen the committed world/player payload and verify runtime residency. Legacy numeric mod IDs require explicit mappings; missing/duplicate/unknown mappings fail closed. The Android SAF adapter is not yet wired to this gameplay save/load path through a background worker, so real provider close/reopen and non-blocking save behavior remain outstanding. Rejected edits, neighbor remesh scheduling and dirty-save eviction protection still need dedicated runtime-backed tests. The GLES renderer remains a flat-color prototype with minimal UI, and no physical ARMv7 device test has been performed.
