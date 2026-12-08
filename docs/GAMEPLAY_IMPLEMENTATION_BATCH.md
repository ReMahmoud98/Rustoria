# Rustoria gameplay implementation batch

This checklist tracks implementation work before the next dedicated validation pass. Do not mark a feature complete merely because its data model exists.

## Implemented source foundations in current batch

- [x] Correct Rust crate-level documentation/attribute ordering so module declarations follow crate attributes.
- [x] Make inventory insertion transactional: insufficient capacity no longer leaves partially inserted stacks.
- [x] Bound collision movement into small axis steps to reduce tunneling during frame hitches; unloaded chunks are treated as solid boundaries.
- [x] Reject non-finite/out-of-range ray origins before voxel coordinate conversion.

- [x] Add gameplay workspace crate.
- [x] Add player state, eye position, look vector and bounded fixed-step movement.
- [x] Add basic voxel AABB collision and grounded jump behavior.
- [x] Add grid DDA block raycast with hit face / placement cell.
- [x] Add fixed-size 27-slot inventory and 9-slot hotbar.
- [x] Add initial single-player session wrapper.
- [x] Add mine/place interaction path and player-overlap placement rejection.
- [x] Add namespaced block content registry with reserved built-in ID range.
- [x] Add original pixel-art visual direction and GLES2/ARMv7 asset pipeline specification.
- [x] Retire external mod API, package metadata, and dependency/lifecycle runtime from the active workspace.

## Remaining implementation batch

- [x] Harden player collision with bounded movement substeps and solid unloaded-chunk/world-height boundaries (swept continuous collision remains a later optimization).
- [ ] Add block-selection outline data and interaction cooldown / reach configuration.
- [ ] Add block face material/texture IDs and generated atlas UV metadata.
- [x] Add initial Rust item definitions and bounded deterministic recipe registry; session-level crafting uses the authoritative content inventory; Android now has tap-to-transfer crafting controls, recipe preview/output interaction, and in-progress grid persistence remains outstanding.
- [ ] Add world session save/load integration with existing transactional persistence; extend the generation manifest transaction to stage, verify and publish player state atomically with metadata/chunks.
- [x] Add versioned player, inventory, survival-state serialization with validation and checksum (not yet included in the world generation transaction).
- [ ] Keep all game behavior in compiled-in Rust systems; no WASM runtime is planned.
- [ ] Add bounded, versioned Rust interfaces between built-in gameplay systems.
- [ ] Complete the in-game menu/HUD screen model and touch input mapping; the current inventory/crafting panel is functional but still visually provisional.
- [ ] Replace diagnostic-only GLES activity with the actual gameplay renderer and input loop.
- [ ] Add original starter textures and asset manifest.
- [ ] Add built-in content registration tests that verify stable IDs and save/reopen identity.

## Known design risks to resolve

- Android currently still contains legacy Java/Kotlin integration. New game features must be Rust-only; migrate platform/UI/render/storage orchestration incrementally under `docs/RUST_ONLY_POLICY.md` without breaking SAF or Android lifecycle behavior.

- Current world chunk persistence stores compact numeric block IDs. All persisted content must use stable namespaced keys and a versioned palette; never persist transient runtime IDs as permanent identities.
- Player collision now subdivides each bounded tick into small axis-resolved steps and treats unloaded chunks/world-height edges as solid. Continuous swept-AABB collision and device stress validation remain outstanding.
- The current block registry is in-memory and not yet wired to chunk serialization or renderer materials.
- The former mod loader is excluded from the active workspace and is not used by the game.


### Base material and crafting foundations

- Added six-face block material definitions, transparency/emissive metadata, and deterministic sorted 16x16 atlas-region coordinates with a fixed 1024x1024 logical atlas.
- Added an original Rustoria base material key set for stone, dirt, grass, bedrock, sand, logs and leaves. Pixel image files and GPU sampling are not included yet.
- Added deterministic shapeless recipe matching for a bounded 3x3 crafting grid. It requires exact aggregated item keys/counts and rejects unknown or zero-count stacks.
- Added a clean-room gameplay parity specification describing the target block-survival sandbox breadth and original asset requirements.
- Important: stable namespaced content keys are authoritative; numeric block IDs and atlas coordinates are runtime mappings only.
- Tests have been authored but intentionally not run. No APK or CI build was started.


### Crafting and player persistence batch

- Added ContentInventory, a bounded 27-slot content-key inventory with all-or-nothing insertion and deterministic stack merging.
- Added ItemRegistry::craft_shapeless: exact 3x3 shapeless recipe match, cloned output-inventory preflight, then commit ingredient consumption and output insertion together. Failed output capacity leaves both grid and inventory unchanged.
- Added rustoria-gameplay::save::PlayerSave, a fixed-size version-2 binary snapshot for player transform/velocity/orientation/ground state, hotbar selection, all 27 block stacks, session tick, health, food, saturation, exhaustion and survival timers. It validates magic, version, exact length, finite/bounded player values, inventory consistency and FNV-1a checksum.
- Added GameSession::save_player_state and load_player_state; malformed input is rejected before mutating session state.
- World chunks are still persisted by the separate transactional world subsystem. Player data is not yet part of the same atomic world generation/manifest; that is the next persistence integration task.
- Regression tests were added for successful craft, failed craft rollback, player/survival save round-trip and malformed-save non-mutation. They have intentionally not been run; no CI or APK build was started.


### Authoritative-world integration foundation

- Added `GameplayWorldAccess`, a scoped contract that exposes reads from the authoritative world and routes edits through its owner. `TerrainRuntime` implements it by calling `TerrainRuntime::set_block`, retaining chunk lifecycle checks, dirty tracking and remesh invalidation.
- Added explicit external-world operations to `GameSession` for fixed-step ticking, ray targeting, mining, placement and atomic world/player snapshot construction.
- Added `GameplayController::frame_with_world` and a regression test proving mining changes the supplied authoritative world rather than the session's legacy embedded copy.
- This is an integration foundation only. The duplicate `GameSession.world` remains for compatibility, and Android has not yet been wired to the new frame entry point. See `docs/AUTHORITATIVE_WORLD_OWNERSHIP.md` for the required migration and acceptance tests.


### First-person input and targeting integration

- Added an allocation-free JNI gameplay-frame result path using one reusable Java direct ByteBuffer. Rust writes player position/orientation, tick, raycast target, interaction result and HUD flags into a fixed 12-float record.
- The GLES preview now drives its first-person camera from the Rust player transform and recenters terrain streaming from the player's current chunk.
- Added mobile touch controls for movement, jump, mining, placing, inventory, pause and resume. Touch state is consumed on the GL/session owner thread and cleared when the activity pauses.
- Added a bounded reusable outline VBO to draw the current Rust raycast target as a wireframe block highlight.
- These changes are source-integrated, not device-validated. The GLES surface is still a minimal flat-color renderer; textures/material atlas, hand/tool model, polished inventory/pause panels, real device interaction and physical ARMv7 performance tests remain outstanding.


### Runtime-backed validation checkpoint

- `NativeTerrainSession` now exposes `build_gameplay_save_snapshot`, which builds the player/world snapshot from `TerrainRuntime::world()`, not the legacy session copy.
- The native-session integration test loads a streamed chunk, verifies player gravity/collision against that chunk, mines and places through the runtime edit path, and decodes the resulting snapshot to verify the edited block and player save are both present.
- CI checkpoint `47773431958` passed Rust formatting, workspace check, Clippy, all Rust tests, Android JVM tests and Java compilation, ARMv7/x86_64 native builds, and JNI/ELF export verification. APK packaging was skipped; physical-device behavior is not yet verified.


### Generation commit and revision acknowledgement

- Added `NativeTerrainSession::commit_gameplay_save_snapshot` over `GenerationWorldStorage`.
- The method captures each chunk's live revision before the transaction, commits and verifies the complete generation, then acknowledges only those captured revisions. A newer edit remains dirty because the acknowledgement cannot advance beyond the captured revision.
- An in-memory generation-store test commits, reloads metadata/chunks/player bytes, verifies the edited runtime block, and confirms the saved chunk is no longer dirty.
- Android SAF already implements the generation storage contract, but the gameplay save entry point is not yet connected to a background Android save worker. Do not invoke the synchronous commit method on the render thread.

- Validation checkpoint `47774188666` passed the complete Rust and Android no-APK CI gates, including the generation commit/reopen test and JNI export checks.

### Production world de-duplication

- `GameSession` now supports a worldless production constructor, `new_without_world`. The native session uses it, so it no longer allocates a second gameplay `World`; all live reads and edits flow through `TerrainRuntime`.
- The optional embedded world remains only for legacy isolated tests and migration APIs. It will be removed after those callers migrate to explicit world access.

- Worldless production-session validation checkpoint `47775049815` passed all Rust, Android Java/JVM, ARMv7/x86_64 and JNI/ELF checks; APK packaging was skipped.


### Stable-key restore, legacy migration and hotbar

- World chunks and player inventories are persisted by namespaced content keys rather than transient external IDs. Legacy v2 numeric IDs are migrated only with explicit mappings; missing, duplicate and unknown mappings are rejected.
- `NativeTerrainSession::load_committed_stable` restores metadata, stable chunks and player state into a fresh `TerrainRuntime`. It moves the loaded world out of the temporary loader session so the production `GameSession` remains worldless.
- The generation commit/reopen regression test verifies the restored block, player transform, resident chunk lifecycle and worldless gameplay ownership.
- The Rust frame report now carries all nine hotbar slots and selected slot; JNI transports the fixed-size state buffer, and Android displays slot selection and counts. Touch targets use density-independent dimensions.
- Deterministic terrain generation now includes plains, forest and desert biomes, ore placement and tree canopies. Host tests cover deterministic generation and source bounds; device performance/visual appearance remains unverified.
- Android SAF save/load still needs a background worker and a real provider round-trip. The hotbar is not a full inventory screen.

- Full no-APK CI checkpoint `47779282727` passed Rust format/check/Clippy/tests, Android JVM and Java compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks. The APK job remained skipped.

### Authoritative inventory and crafting-session integration (2026-12-07)

- [x] Make the stable-key `ContentInventory` the active native `GameSession` inventory for hotbar selection, mining drops, block placement, renderer item snapshots, and RPLY v4 persistence.
- [x] Add bounded inventory swap/move/split/consume operations and expose session-level operations without exposing mutable slot storage.
- [x] Add a session-owned 3x3 crafting grid with exact item transfer from inventory, recipe preview, atomic shapeless crafting, single-cell return, and all-grid return.
- [x] Keep crafting output and inventory updates transactional: failed recipe matching or insufficient output capacity preserves both the grid and inventory.
- [x] Add gameplay regression coverage for recipe execution, failed-craft rollback, recipe preview, grid return, and inventory transfer operations.
- [ ] The crafting grid is currently session-local and intentionally clears on reload; only completed crafting outputs are part of the RPLY v4 player inventory. Persisting an in-progress grid requires a versioned save-schema change.
- [x] Android now displays item identities/counts and exposes a 3×3 crafting panel: tap an inventory stack to move it to the first empty grid cell, tap a grid cell to return it, tap the recipe output to craft, or use RETURN to empty the grid. Calls are queued to the GL/session owner thread and previews come from Rust's authoritative snapshot.
- [ ] Actual item icon/texture rendering, drag-and-drop, and persistence of an in-progress crafting grid remain outstanding.
- [ ] Add committed-generation v2/v3 migration fixtures, then run the consolidated Rust/Android JVM/ARMv7/x86_64 verification batch. APK packaging and device testing remain deferred.

Status: Rust gameplay owns crafting transactions and the authoritative item inventory; basic Android tap controls and recipe preview/output are now connected. Do not describe the overall crafting experience as polished or complete until drag-and-drop, item textures, and grid persistence are implemented.


Native crafting preview state: the owner-thread JNI bridge returns nine authoritative crafting-grid item/count pairs plus the matching recipe output pair. Android must render this snapshot rather than infer recipe validity from UI-side state.


### Resource drop rules and ore materials (2026-12-07)
- [x] Add deterministic stable-key block-to-item mining drop overrides to ItemRegistry, with ordinary placeable-block fallback behavior.
- [x] Register raw coal and raw iron as distinct non-placeable resource items; coal ore and iron ore now resolve to those resources when mined.
- [x] Include sorted mining-drop rules in the base-game content fingerprint and increment the catalogue version to 3.
- [x] Add Rust regression coverage for ore drop resolution and the full content-inventory mining path; add Android HUD labels for the new resource identities.
- [x] Add Rust-owned pickaxe definitions for wooden, stone, and iron tiers, including max durability, mining speed, harvest level, and non-stackable item rules; register matching starter recipes and original atlas texture keys.
- [ ] Integrate per-instance durability into the stable inventory/save schema, then apply tool speed/harvest-level rules to block hardness and held-mining progress. Do not add durability to inventory stacks without a backward-compatible save migration.
- [ ] Add smelting/furnace processing and additional resource recipes after the tool/mining interaction model is established.


## Mainline integration correction — 2026-12-08

The earlier checklist above is a historical batch snapshot. The active mainline now has a Rust-owned gameplay-frame path connected to the Android GLES prototype, including touch movement/look, jump, block targeting/mining/placement, hotbar, provisional HUD/inventory/crafting and pause state. The Rust session builds stable-key world/player generation snapshots, and Android commits them through the bounded background SAF save worker. The latest audit also fixed the paused-inventory save follow-up race and the SAF player-file size limit. Remaining work includes saving an in-progress crafting grid (if product design requires it), completing the 36-slot inventory UI, safe generation garbage collection, material/texture rendering, Rust UI/GLES policy migration, and emulator/physical-device validation. See `docs/MAINLINE_AUDIT_2026-12-08.md`.
