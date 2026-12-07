# Rustoria gameplay parity target

## Product goal

Rustoria aims to deliver the broad gameplay experience people expect from a polished block-based survival sandbox: a first-person voxel world, exploration, mining, construction, crafting, progression, creatures, environmental cycles, and multiplayer over staged releases.

The target is a comparable *genre experience and feature breadth*, not a byte-for-byte or asset-for-asset reproduction of another game. Rustoria must remain an independent game with its own Rust implementation, identity, world format, and original content.

## Core gameplay pillars

1. **Voxel world** — deterministic procedural terrain, caves, varied regions/biomes, water and environmental features, streamed chunks, and persistent player-built worlds.
2. **First-person movement** — mouse/touch look, movement, jump, collision, swimming/falling states, block targeting, mining and placement.
3. **Building and tools** — block/item definitions, tool tiers, durability, placement rules, interactive blocks, storage and workstations.
4. **Inventory and crafting** — hotbar, inventory, recipes, crafting grid, stack limits, equipment and progression.
5. **Survival loop** — health, food/energy, damage sources, respawn and difficulty options, introduced only when their systems are complete.
6. **World life** — passive and hostile creature AI, spawning rules, drops, pathfinding and bounded entity simulation.
7. **World time and environment** — day/night cycle, lighting, weather and ambient effects with low-cost ARMv7 quality settings.
8. **Multiplayer** — authoritative server simulation, protocol versioning, validation, moderation and safe world synchronization; planned after stable single-player persistence.
9. **Built-in content depth** — a complete Rust-authored catalogue of blocks, items, recipes, tools, entities, biomes, structures, and progression, versioned with the game.

## Visual direction

- Use a readable, colorful, low-resolution voxel/pixel-art aesthetic with crisp block silhouettes and consistent 16x16 source textures as the initial asset standard.
- Keep the familiar first-person block-world presentation, hotbar/inventory patterns and clear block interaction feedback.
- Create original Rustoria textures, icons, UI, sounds, names, creatures, structures and environment designs. Never extract or bundle another game's proprietary assets, source code, logos, fonts, sounds or distinctive branded UI.
- Keep the renderer GLES2-capable and scale texture, lighting, view distance, particles and mesh budgets for 32-bit ARMv7 devices.

## Implementation rules

- All game behavior and application-owned logic is implemented in Rust.
- Android-specific entry points may forward lifecycle, document-picker and graphics-surface events, but must not become a parallel game implementation.
- Stable namespaced content keys are persisted; runtime numeric block IDs and atlas coordinates are rebuilt and must never be treated as durable identifiers.
- Every feature must be integrated into world persistence and bounded runtime scheduling before being advertised as playable.
- Feature milestones require automated tests and device acceptance evidence before release.

## Current status

The repository currently contains early Rust world, streaming, meshing, session, inventory, item/recipe metadata and block-material metadata foundations. It does not yet contain a complete playable survival game, finished texture assets, creature systems, multiplayer, or a release-ready game loop.
