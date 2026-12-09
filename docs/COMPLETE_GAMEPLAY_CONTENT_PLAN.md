# Rustoria complete gameplay content plan

## Product target

Rustoria is a standalone voxel sandbox game, not a launcher. The long-term goal is a complete, playable survival/creative sandbox with familiar categories of gameplay systems: blocks, items, tools, recipes, inventory, containers, game modes, creatures, world generation, and polished interfaces.

This is a feature-parity direction, not a promise to reproduce Minecraft's proprietary code, art, sounds, names, UI artwork, or other protected assets. Initial parity target: Minecraft Java 1.10.2-era survival/creative conventions, including a 256-block vertical world. Rustoria must use original implementations and original or properly licensed assets. Features traditionally delivered by mods are built-in permanent game systems, not installable extensions. Content definitions should be data-driven so the game can grow without hard-coding UI behavior.

## Implemented foundation in this batch

> Historical implementation notes below are retained as a change record. The current source of truth is the latest section for each system and `docs/MASTER_EXECUTION_CHECKLIST.md`; later batches have integrated several foundations that were initially described as standalone.

- Stable `ItemId(u16)` identifiers.
- A small initial registry for the block types that already exist in the world model: air, stone, dirt, and grass.
- Explicit display keys/names, stack limits, and optional block mappings.
- Validated `ItemStack` construction, empty-stack representation, remaining capacity, and safe merge checks.
- Stable numeric identifiers for Survival, Creative, Adventure, and Spectator, plus baseline capability flags and checked decoding of persisted mode values.
- Stable difficulty identifiers for Peaceful, Easy, Normal, and Hard, with baseline gameplay capability values.
- Versioned per-world rules encoding for game mode, difficulty, Hardcore flag, and Hardcore death-lock state.
- Hardcore creation rules enforce Survival + Hard; after player death, normal progression/respawn/world editing are locked and the effective mode becomes Spectator. The world data is retained and is not deleted.
- Unit tests added for registry uniqueness, block mapping, stack bounds, stack merging, and mode capability/ID rules.

This section records the initial registry milestone, not the current implementation state. The current source now includes the fixed inventory, starter recipes/food, session-owned player state and world rules, metadata v4 persistence, block interaction foundations, player movement, respawn policy, and the Rust JNI view/movement bridge. The complete content set, Android gameplay UI/input integration, creature systems, and production world lifecycle remain incomplete.

## System architecture target

### Content registry
- All built-in blocks, items, entities, recipes, world-generation features, and gameplay systems ship as part of Rustoria. No modloader, plugin runtime, external mod packs, or mod profiles are planned.
- Stable IDs must never be silently reassigned after save files are released.
- Definitions include localization key, icon/texture asset key, category, maximum stack size, and behavior hooks/data.
- Block items refer to block definitions; items that are not blocks remain valid inventory objects.
- Validate all cross-references at load time and reject invalid content safely.

### Inventory and containers
- Fixed-size player inventory and hotbar slots with bounded storage.
- Stack split, merge, transfer, pickup, drop, and container interaction are engine operations.
- UI renders inventory state and sends intents; it must not own a second copy of game rules.
- Persist item IDs and counts with an explicit inventory format version.

### Recipes and crafting
- Data-driven shaped and shapeless recipes.
- Ingredient matching is deterministic and independent of screen layout.
- Validate missing item IDs, impossible counts, empty outputs, and duplicate recipe identifiers.
- Crafting UI previews only recipes that the engine confirms can be crafted.

### Difficulty and Hardcore
- Peaceful: no hostile creature spawning, no hunger, and zero hostile-creature damage. Environmental damage remains a separate gameplay rule and is not globally disabled.
- Easy, Normal, Hard: hostile-creature damage scales to 0.75x, 1.0x, and 1.5x respectively; hunger and hostile spawning are enabled.
- Difficulty multipliers are engine data only until creature attacks and player damage are implemented.
- Easy, Normal, Hard: increasing incoming-damage multipliers (0.75x, 1.0x, 1.5x) and hostile creature/hunger systems enabled.
- Hardcore is a world-creation rule, not a fifth game mode: Survival + Hard are mandatory.
- On death, Hardcore progression is locked and the effective view mode becomes Spectator. Keep the world files intact; do not silently delete or overwrite the world.
- Persist and validate the Hardcore lock in the versioned world-rules record. The player-death event and durable world-save integration remain future work.

### Game modes
- Survival: resource collection, crafting progression, health/hunger and normal world interaction.
- Creative: controlled flight, block placement/removal, and a searchable bounded item catalogue.
- Adventure: interaction constrained by world-defined permissions and item/tool rules.
- Spectator: read-only world observation with a dedicated movement policy.
- Mode permissions are enforced in the engine, not only by hiding UI buttons.

### Presentation and assets
- Create an original Rustoria visual identity and icon family.
- Use original or licensed textures, icons, fonts, and audio, with license and attribution records.
- Keep UI assets compact and atlas-friendly for the ARMv7 memory budget.
- Support touch controls and readable scaling on small phone displays.

## Delivery order

1. Complete the world session and playable renderer.
2. Add player controller, collision, block targeting, and block edits.
3. Expand stable block/item definitions and persistence compatibility.
4. Implement inventory and hotbar engine logic.
5. Implement recipe matching, crafting, and container logic.
6. Implement game-mode capability enforcement and save/load.
7. Add creatures, survival progression, and additional world content.
8. Build original UI, icons, textures, and audio around working engine systems.
9. Validate the full gameplay/save/reopen loop and sustained ARMv7 performance.

## Quality gates

- No UI control may claim an action the engine does not implement.
- No content ID may change meaning once persisted in user worlds.
- All registries and inventories must have explicit size and memory bounds.
- All item, recipe, and mode rules require automated tests.
- No performance claims without repeatable device measurements.
- Do not build a release APK until core gameplay, save integrity, and device acceptance gates pass.


## Implemented gameplay data foundations (not yet session-integrated)

- Added a fixed-size player state record for position, velocity, health, hunger, saturation, and selected hotbar slot. Values are validated and the record has an explicit version.
- Added a fixed 36-slot player inventory; slots 0–8 are the hotbar. Insert, partial remainder, take, swap, and fixed-size versioned serialization are implemented without dynamic allocation.
- Player damage now uses world difficulty rules: hostile damage is scaled, environmental damage is independent, and Creative/Spectator invulnerability is enforced in the model.
- A lethal Hardcore damage event updates the world-rules life state and locks progression without deleting world data.
- These models are not yet owned by WorldSession, included in committed generation snapshots, wired to Android input/UI, or saved through Android storage. Existing world save formats have not been changed.


## Block interaction foundation

- WorldSession now supports inventory-backed block placement and breaking for registered block items.
- Survival consumes one matching item on a successful placement and receives one registered drop on a successful break.
- Creative placement does not consume an item and Creative breaking does not create a drop.
- Adventure and Spectator permissions are rejected by world rules before edits.
- A full inventory prevents breaking a block, leaving both the world and inventory unchanged.
- Current coverage is intentionally limited to the registered stone, dirt, and grass block items. Camera targeting, touch input, item pickup/drop entities, and persistence of player/inventory/rules remain unimplemented.


## Player profile persistence and legacy migration

- WorldSession now owns the player's state, fixed inventory, and world rules.
- The current version-4 world metadata record serializes terrain identity, world rules, player state (including yaw/pitch), and inventory together. The generation manifest digest therefore commits this gameplay data atomically with chunk data.
- World metadata versions 1–3 remain readable. Loading older worlds supplies safe defaults for fields they did not store, and the next successful save writes v4.
- Hardcore configuration cannot be toggled after world creation through the session API. A recorded Hardcore death lock cannot be cleared, and a dead Hardcore player cannot be revived through the player-state update API.
- Save/reopen and legacy migration regression tests have been added but are not yet run. Android SAF process-death/migration tests remain outstanding.


## Player movement foundation

- WorldSession now advances the session-owned player using normalized strafe/forward input, jump, gravity, and terminal velocity.
- Collision uses a bounded player AABB and sub-stepped axis movement against loaded non-air blocks.
- Missing chunks are treated as solid boundaries until the streaming/runtime integration supplies them, avoiding falls through ungenerated terrain.
- Movement updates position/velocity in the same version-2 world metadata record and marks the session dirty for saving.
- Android touch input, camera look, terrain prefetch/streaming integration, hunger/exhaustion, and entity collision remain future work.


## Inventory session API

- WorldSession exposes item insertion with remainder reporting, bounded slot extraction, slot swaps between hotbar and main inventory, and selected-hotbar updates.
- Inventory mutations mark the save generation dirty and are rejected after a Hardcore death lock.
- These APIs are ready for future pickup/drop entities and Android inventory UI; those integrations are not yet present.


## Initial crafting implementation

- Added stable Oak Log, Oak Planks, and Stick item IDs without changing the existing block IDs.
- Added fixed recipes for 1 Oak Log → 4 Oak Planks and 2 Oak Planks → 4 Sticks.
- Crafting consumes ingredients across inventory slots and inserts the full output atomically. Missing ingredients or insufficient output space leave the original inventory unchanged.
- WorldSession owns recipe execution, marks the world snapshot dirty after successful crafting, and rejects crafting after a Hardcore death lock.
- These are starter shapeless recipes only. Recipe discovery, shaped grids, crafting stations, the full material/tool/food catalog, and the player-facing crafting UI remain unimplemented.


## Hunger, exhaustion, and food foundation

- Player-state format v3 stores bounded exhaustion plus first-person yaw/pitch; world metadata format v4 persists it.
- Player-state v1/v2 and world metadata v1/v2/v3 records remain readable and migrate missing fields to safe defaults on the next save.
- Survival/Adventure movement accumulates small deterministic exhaustion; saturation is consumed before hunger. Peaceful disables movement hunger costs, and Creative/Spectator do not accumulate them.
- Added Apple and Bread food definitions and session-owned eating from inventory. Eating restores hunger/saturation and consumes exactly one item only when the player can benefit.
- Timed starvation damage, natural health regeneration, passive food acquisition, and player-facing hunger/food UI remain future work.


## First world vegetation

- Added deterministic sparse oak tree candidates based on absolute world coordinates and the world seed.
- Chunk generation scans a two-block halo so canopies remain consistent when trunks are near chunk borders.
- Oak trunks and leaves are registered blocks with mesh colors and matching inventory items; breaking them produces their corresponding drops.
- Oak leaves now have a deterministic 1-in-16 apple bonus drop while retaining their leaf item drop. Tree generation remains sparse and simple; other species, leaf decay, saplings, biome rules, wheat crops/bread acquisition, and larger structures remain future work.


- The terrain algorithm marker is now v3 for the 256-block vertical world. Existing algorithm versions 1 and 2 remain readable; the next metadata save upgrades the marker while preserving already-saved chunk contents. Chunk codec v1 (64-high) remains readable and migrates to v2 (256-high) with the upper 192 layers initialized to air. Newly generated chunks use the current generator.


## Player block targeting

- Added a bounded 3D DDA ray traversal over loaded world voxels. The ray normalizes its direction, respects a maximum distance, and stops at unloaded chunks instead of selecting through missing data.
- WorldSession casts from the player's eye position with a five-block reach and uses the hit's adjacent air voxel for placement.
- Targeted block breaking and placement use the same inventory, game-mode, Hardcore, and dirty-save paths as the direct session APIs.
- Android camera yaw/pitch, touch-look controls, crosshair feedback, and input wiring remain pending.


- Block placement now checks the player's AABB and rejects placements that would intersect the player, without consuming the selected stack.


## Respawn policy foundation

- WorldSession allows a dead player to respawn in non-Hardcore worlds at a validated finite position, resetting health, hunger, saturation, velocity, and exhaustion.
- Respawn preserves inventory for now; item-drop entities and world spawn-point selection are still pending.
- Hardcore death-lock rejects respawn and continues to preserve the world data for spectator viewing.


## Persisted first-person view orientation

- Player state v3 stores yaw and pitch as bounded millidegree integers; yaw is normalized and pitch is clamped to a safe first-person range.
- Player movement now applies the persisted yaw so forward/strafe movement follows the player's view direction.
- World metadata v4 embeds the new player record. Metadata v1, v2, and v3 remain readable and receive zero-angle defaults when migrated by the next successful save.
- This is a Rust gameplay-state foundation; Android touch-look input, camera matrix wiring, and the session/JNI input bridge remain pending.

- Player state exposes a normalized world-space view direction derived from persisted yaw/pitch, with a documented yaw/pitch convention for camera aiming and block targeting.


## Village and villager catalogue milestone

- Added a deterministic village content catalogue for Plains, Desert, Savanna, Taiga, and Snowy settlements, including building-set, road-set, landmark, population bounds, and farm/gathering-point metadata.
- Added 13 villager professions with workstation identity, five trade-tier capacity, and declared social/gameplay interaction affordances (talk, trade, gift, follow/stay, work, help, quests, rumors, celebrations, and emotes).
- Added 14 original appearance presets with independently bounded face, outfit, accent-palette, and accessory variant selectors to support varied villager presentation.
- Added a deterministic `VillagerInteractionState` gameplay model for talk, gifts, follow/stay, work, trade availability checks, quest offers/acceptance/completion, bounded relationship points, and cooldowns. This is now owned by `BaseGameContent` and included in the content fingerprint (version 9).
- Procedural village placement, actual trade inventory/emerald economy, persistent villager schedules/relationships in world saves, interaction UI, and final 3D models/animations remain follow-up integration work; no claim of finished live village gameplay is made.
