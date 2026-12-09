# Rustoria built-in content architecture

## Product decision

Rustoria is a self-contained game. External mods, executable packages, WASM modules, mod manifests, runtime mod permissions, and mod loaders are not part of the product roadmap. Gameplay behavior and the content catalogue are authored in Rust, compiled with the game, and versioned with the engine.

## Runtime ownership

- `rustoria-world` owns compact runtime block IDs and world/chunk state.
- `rustoria-content-registry` owns stable namespaced content keys, block definitions, materials, item definitions, recipes, and stable save codecs.
- `rustoria-gameplay` owns player interaction, inventory, crafting transactions, survival rules, and deterministic gameplay state.
- `rustoria-engine` composes the registries and gameplay systems into one authoritative session.
- Android code remains a platform adapter for lifecycle, document-picker/SAF, JNI ownership, and graphics-surface operations.

## Stable identity and saves

Runtime numeric IDs are compact implementation details. Persisted worlds and inventories must use stable `rustoria:` content keys. The range beginning at `LEGACY_EXTERNAL_BLOCK_ID_START` is reserved only for recognizing older external-content IDs during explicit migration. New runtime content registration rejects non-Rustoria namespaces and IDs in that legacy range. Unknown legacy keys must not be silently substituted or cause destructive rewrites.

## Adding new content

New blocks, items, recipes, entities, biomes, structures, sounds, and progression rules are added as Rust source in the appropriate crate. Each addition must include stable IDs, bounded data, validation, deterministic behavior where applicable, and save/reload tests. Texture and audio assets must be original or appropriately licensed; no third-party game assets are copied.

## Optional future customization

If user customization becomes necessary, consider schema-validated, non-executable data packs only. They may select from approved definitions and values; they cannot ship native code, WASM, scripts, or arbitrary host calls. This is not an active implementation requirement.

## Current implementation checkpoint

The active workspace excludes the former mod API, manifest, and loader crates. Their directories are retained outside the active workspace as historical source until a dedicated deletion and migration review. The content registry rejects external namespaces for new runtime block registration and contains the compiled-in base item/recipe catalogue. Each native game session constructs and owns the base block, material, and item registries. Native gameplay uses the content-key inventory for hotbar selection, mining, placement, renderer item snapshots, and RPLY v4 player persistence. GameSession also owns an ephemeral 3x3 crafting grid and runs bounded shapeless recipe transactions against the same inventory. The Android HUD displays compact base-item labels/counts and now exposes a Rust-backed 3×3 crafting panel with recipe preview/output and tap-based inventory transfer. Item textures, drag-and-drop, in-progress grid persistence, comprehensive content coverage, and polished UI remain unfinished and must not be represented as complete.


## Resource drops
The base ItemRegistry now owns deterministic block-to-item drop overrides. Ordinary blocks fall back to their registered placeable item, while coal ore and iron ore yield the distinct non-placeable resources `rustoria:raw_coal` and `rustoria:raw_iron`. These mappings and the built-in pickaxe tool statistics are included in base content fingerprint version 4; renderer presentation IDs remain transient and are not saved.

Wooden, stone, and iron pickaxe definitions and starter recipes now live in the Rust item registry, including mining-speed, harvest-level, and maximum-durability metadata. Actual per-instance wear, block hardness/mining progress, and durability persistence remain planned; durability must be introduced with an explicit compatible save-format migration rather than attached only to transient Android state.


## Creature, projectile, and dimension catalogues (2026-12-09)

- Added stable-key definitions for the initial Java-1.10.2-era roster: passive animals, neutral creatures, hostile monsters, bosses, villagers, and utility golems.
- Added bounded projectile definitions for arrows, snowballs, eggs, fireballs, potions, experience bottles, ender pearls, fishing bobbers, and wither skulls.
- Added explicit Overworld, Nether, and End dimension metadata, including coordinate scaling, ambient light, skylight, bed behavior, natural respawn, and ceiling rules.
- The base-game content fingerprint now includes all entity, projectile, and dimension properties and is version 8.
- This is a data/identity milestone only. The existing live simulation still runs its three current creature behaviors (cow, sheep, zombie); the remaining catalogue entries are not yet wired to AI, spawning, combat, drops, animation, or rendering. The dimensions are not yet connected to separate terrain generators, dimension-aware saves, portals, or travel.
- No Minecraft proprietary code, texture, sound, or model assets were imported. Visual assets remain an original/licensed pipeline requirement.
