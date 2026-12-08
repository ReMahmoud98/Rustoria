# Rustoria game architecture

## Product definition

Rustoria is an original, clean-room voxel sandbox game implemented primarily in Rust. It is inspired by the broad block-building and survival genre, but it is not Minecraft, contains no Minecraft code or assets, and does not promise compatibility with Minecraft Java or Forge.

**All game content and gameplay behavior are built into Rustoria and compiled from Rust source.** External mods, WASM modules, native plug-ins, script loaders, mod manifests, and mod-management UI are not product features.

## Runtime layers

1. **Android platform shell** — lifecycle, permissions, SAF document access, JNI entry points, and graphics surface ownership. Keep this layer thin; it must not own gameplay rules.
2. **Portable Rust engine** — fixed-step simulation, world state, chunk streaming, collision, ray casting, save scheduling, and deterministic seeds.
3. **World model** — compact runtime block IDs, chunks, terrain generation, structures, lighting inputs, and versioned world persistence.
4. **Built-in content registry** — stable namespaced keys for blocks, materials, items, recipes, entities, biomes, sounds, and structures. Content definitions are Rust source compiled with the game.
5. **Gameplay systems** — player control, interaction, inventory, crafting, mining, tools, survival, AI, and progression.
6. **Renderer** — CPU-side visibility/meshing and a platform graphics backend. The renderer consumes engine snapshots and never owns authoritative world state.
7. **Storage** — versioned world format, atomic generation commits, recovery, and user-selected SAF storage.

## Content identity and versioning

- Runtime numeric IDs are compact session-level implementation details; persisted data uses stable rustoria: content keys.
- The active registry rejects non-Rustoria namespaces for new built-in block registration.
- The old external-content numeric ID range exists only to migrate explicitly mapped legacy saves. It cannot be used to register new runtime content.
- Content registration order must not change persisted identity or deterministic world behavior.
- Add a versioned content-catalogue fingerprint before expanding save schemas with new item or block families.
- Missing or unknown content must fail closed. Never silently replace a missing item/block or destructively rewrite the only saved copy.

## Adding content

Add new blocks, items, recipes, entities, biomes, structures, sounds, and progression rules in the appropriate Rust crate. Each addition needs a stable key, bounded properties, deterministic behavior where applicable, validation, and save/reload tests. Texture/audio assets must be original or appropriately licensed.

If a future product need justifies customization, consider schema-validated non-executable data only. Such data may select approved values but cannot ship native code, WASM, scripts, or arbitrary host calls. This is not an active milestone.

## Thread ownership

- Simulation thread: authoritative game state and gameplay systems.
- Worker pool: bounded terrain generation and CPU meshing jobs.
- Render thread: graphics context, GPU buffers, and draw submission.
- Android UI thread: lifecycle and platform UI only; never run world generation or blocking world I/O here.

All cross-thread queues must be bounded. GPU objects are created and destroyed on the owning render thread. Rendering consumes immutable or revision-pinned snapshots.

## Implementation order

1. Persistence, recovery, and stable world identity.
2. Portable engine baseline: deterministic blocks, chunks, world tick, raycast, and edits.
3. Built-in base catalogue: materials, items, recipes, inventory, and crafting.
4. Integrated gameplay screen, input, HUD, and renderer.
5. Survival progression, tools, entities, biomes, structures, and environmental systems.
6. Audio, effects, multiplayer, and ARMv7 optimization after stable single-player behavior.

A milestone is complete only when automated checks pass and acceptance evidence is recorded. A cube preview is not a playable game, and a catalogue definition is not a gameplay feature until the engine and UI actually use it.
