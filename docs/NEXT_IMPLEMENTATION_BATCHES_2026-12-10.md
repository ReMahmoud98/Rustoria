# Rustoria — next implementation batches (2026-12-10)

## Verified starting point

- Work only on `main`.
- Starting HEAD inspected for this plan: `d71651ac9c5dc52cc59059d7a18010bbd9cd5145`.
- The user-provided checkpoint `55fd98da46bdfaa9994a4127e55a937d65ac4107` is an ancestor, not the current branch head. Do not reset or revert to it.
- Latest push CI inspected: run [48565439616](https://github.com/ReMahmoud98/Rustoria/actions/runs/48565439616), commit `d71651ac9c5dc52cc59059d7a18010bbd9cd5145`, conclusion **success**.
- That run passed Rust formatting/check/Clippy/tests, Android JVM tests, ARMv7 and x86_64 native ABI builds, and JNI/ELF export checks. APK packaging was skipped. Emulator execution and physical-device acceptance were not performed.
- This document is a work plan, not an implementation or release-acceptance claim.

## Existing systems to preserve

- Rust workspace crates: `world`, `gameplay`, `content-registry`, `renderer`, and `engine`.
- Rust-owned GPU residency/budget, reservations, retirement, LRU eviction, draw planning, frustum culling, packed vertex format, camera math, shaders, target-outline geometry/policy, and GLES program-interface contracts.
- Rust-owned HUD labels/theme/layout metrics, inventory/crafting presentation state, item-browser presentation contracts, touch gesture policy, villager panel presentation, and native gameplay state.
- Generation-based world/player persistence, stable content keys, save revisions, bounded world streaming, and Android SAF/JNI adapters.
- Built-in structure catalogue (12 definitions) and village catalogue (5 biome families), deterministic planners, chunk-aware village stamping, village-region progress/population persistence, and the active-region village scheduler.
- Built-in entity, villager, projectile, combat, and AI systems already present in the current mainline. Extend their existing registries/managers; do not introduce parallel managers for the same responsibility.
- No ModLoader, external mod API, plugin host, mod manifests, or downloadable mod installation.

## Execution rules for every implementation batch

1. Re-read `main` HEAD and relevant source/docs before editing.
2. Inspect the exact implementation and tests before adding code; reuse existing types and codecs.
3. Keep all changes on `main`; never create or switch branches.
4. Do not change stable content keys, persisted record layouts, or terrain algorithm behavior without an explicit compatibility/migration plan.
5. Prefer bounded, deterministic, retry-safe operations. Do not force-load chunks or bypass CPU/GPU/memory budgets.
6. Add focused regression tests with each behavior change. Run the consolidated test matrix after a coherent large batch, not after every tiny edit.
7. Push coherent commits to `main`. After the batch, inspect the exact commit's CI run and job conclusions.
8. Record skipped tests explicitly. CI cross-compilation is not physical-device acceptance.

## Batch A — complete structure generation integration

### A1. Region ownership and placement
- Define one authoritative structure-region record using the existing 128×128 region coordinate contract.
- Derive structure environment/site suitability from the saved terrain generator and absolute world coordinates; avoid caller-supplied guesses.
- Add deterministic structure-vs-village reservation/precedence so the same region cannot receive overlapping settlements and structures.
- Preserve negative-coordinate Euclidean region/chunk behavior and generation-order independence.

### A2. Chunk-scoped stamping
- Replace the current all-required-chunks structure stamp path with a bounded per-chunk edit plan, reusing the existing authored template catalogue and writer.
- Preflight the complete edit batch for the target chunk before applying any edits.
- Stamp only already-resident chunks; never force-load the rest of a structure footprint.
- Track a per-region chunk-completion bitset (or equivalent bounded continuation record), with idempotent retries and explicit obstruction/rejection states.
- Ensure player edits are not silently overwritten on retry; define and test the conflict policy before enabling automatic stamping.

### A3. Persistence and scheduler
- Add a versioned, bounded structure-generation ledger to the existing authoritative world/session save path.
- Preserve backward compatibility for existing world/player/entity/villager/projectile save formats.
- Schedule a small fixed number of structure chunk stamps per simulation/frame budget, and resume incomplete regions after save/reload.
- Advance gameplay/save revisions only after successful committed world mutations.
- Add tests for duplicate suppression, partial region completion, retry after missing chunk, obstruction, negative coordinates, chunk-order independence, save/restore, and region overlap.

### A4. Content quality after safe runtime integration
- Upgrade the generic shell into distinct authored pieces/interiors for the 12 registered structures.
- Add deterministic biome/site scoring, landmarks, farms, loot/container records, and encounter activation only after their persistence and ownership contracts exist.
- Expand registered block/material definitions through stable namespaced keys; do not invent a parallel registry.

## Batch B — complete world generation and resource lifecycle

- Audit the current terrain algorithm and tests before changing generation.
- Add missing ore veins and biome-aware vegetation using deterministic coordinate hashing and chunk-boundary-safe placement.
- Preserve all prior terrain algorithm versions; bump the current algorithm version only for intentional generation changes and retain old-version behavior.
- Add generation cancellation, chunk-boundary, negative-coordinate, and seed determinism tests.
- Connect bounded natural spawning to resident chunks, biome/time/difficulty policy, and authoritative light samples; use the existing native spawn bridge and EntityRegistry.
- Add retry-safe chunk lifecycle tests covering stale worker results, unload/reload, save carry-forward, and world-session replacement.

## Batch C — creature, combat, and simulation completeness

- Finish the archetype audit against registered health, movement, perception, target, attack, damage, drops, and despawn definitions.
- Complete projectile input/action wiring, inventory consumption, collision, damage, save semantics, and renderer records through the existing projectile manager.
- Finish creeper blast effects, aquatic movement, Enderman teleport/block behavior, wolf taming/defense, boss phases, hostile-vs-hostile target policy, and entity lifecycle boundaries in separate bounded increments.
- Add passive animal food/breeding/product/drop systems and objective-backed villager quests/social progression.
- Keep fixed-step simulation deterministic and capped; test save/restore and chunk transitions.

## Batch D — materials, lighting, and renderer completion

- Audit current atlas/material data and packed 10-byte vertex/GPU residency contracts first.
- Implement block-face material selection, atlas upload/validation, cutout foliage, transparent geometry ordering, water surfaces, and material variants without changing the established packed layout unless a migration is justified.
- Add bounded sky/block light data, propagation, chunk-edge invalidation, and persistence/versioning.
- Add renderer tests for atlas bounds, transparent sorting, context loss/re-upload, retired resource deletion retry, and draw-budget behavior.
- Run GLES shader compilation/render-output checks on emulator/device separately; host tests cannot prove visual correctness.
- Keep GLES context-bound calls on Android only where required; shader, material, draw, and resource policy remain Rust-owned.

## Batch E — HUD, controls, and Android product flow

- Treat Rust-owned HUD/theme/touch policy and existing JNI contracts as completed foundations; do not recreate them.
- Audit the remaining Java code and migrate only remaining game decisions/state transitions into existing Rust UI/session modules.
- Keep Java limited to Activity/view lifecycle, SAF/ContentResolver operations, MotionEvent collection, EGL/GLES context-bound calls, and thin JNI forwarding.
- Complete launcher flow: first-run, create/list/rename/delete/open, resume last world, loading/progress/cancel, permission reselection, error/recovery, pause/resume, and save-on-exit.
- Add end-to-end tests for create → play → edit → save → exit → reopen, plus process interruption and SAF permission revocation.
- Add localization/accessibility/scaling foundations and audio lifecycle integration after core session ownership is stable.

## Batch F — final integration and constrained-device acceptance

- Consolidated checks: `cargo fmt --all -- --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Android JVM tests, instrumentation-source compilation, ARMv7 and x86_64 native builds, JNI/ELF export checks.
- Opt-in APK packaging and connected emulator instrumentation, including SAF fault/revocation and GLES lifecycle tests.
- Physical ARMv7 acceptance: install/launch, JNI load, GLES context loss/resume, touch, inventory/crafting, villager/creature interactions, save/reopen, memory/PSS, frame-time percentiles, thermal behavior, and long-session stability.
- Record device model, Android version, ABI, exact build SHA, measurements, failures, and skipped checks.

## Immediate next implementation target

Continue Batch B — terrain algorithm v6 and biome expansion. Preserve exact v1–v5 generation selection for saved worlds. After the biome batch, proceed to biome-specific vegetation/block families, ore progression, and water/shore generation. Batch A structure runtime integration is implemented and has a successful consolidated CI checkpoint below.


## Implementation progress — structure staging foundation

- [x] Added terrain-derived structure site selection using the saved terrain generator, nine deterministic height samples, slope rejection, and existing Plains/Forest/Desert environment mappings.
- [x] Added deterministic structure footprint-to-chunk enumeration with negative-coordinate support and a strict 25-chunk upper bound.
- [x] Added deterministic region precedence so a region selected for a village is reserved and cannot also receive a structure plan.
- [x] Extracted the existing authored template writer into one shared allocation-bounded edit-plan builder. Full-world stamping and per-chunk staging now consume the same edit map; no scratch World or duplicate template implementation is created.
- [x] Added chunk-scoped edit extraction. It returns only the requested chunk's authored edits, including air cells needed for obstruction preflight, and does not load or mutate the caller's world.
- [x] Added transactional resident-chunk stamping with full preflight, obstruction rejection above the foundation, rollback on edit failure, and retry-safe unchanged-block handling.
- [x] Added regression tests for deterministic terrain planning, extreme region rejection, negative chunk coordinates, stable chunk ownership, duplicate coordinate prevention, and invalid plan bounds.
- [ ] Runtime generation is deliberately not enabled by this increment. A persistent, versioned structure-region completion/ownership ledger, overlap arbitration with village regions, player-edit conflict policy, and bounded resident-chunk scheduler must land before normal play automatically stamps structures.
- [ ] CI for the final implementation head is pending. Earlier runs exposed and corrected formatting and Clippy findings; those failed runs are not validation of the final head.


## Implementation progress — persistent runtime integration

- [x] Expanded the bounded structure ledger to 512 region records; the serialized ledger remains capped and checksummed.
- [x] Added session bundle V5 with a separate structure-ledger payload. V1–V4 readers remain supported; older saves restore an empty structure ledger.
- [x] Connected ledger restore/save to both stable-key and content-key GameSession load/snapshot paths.
- [x] Added GameSession APIs for pending chunk stamps, transactional chunk application, completion queries, and rejected-region persistence.
- [x] Connected NativeTerrainSession to terrain-derived structure plans with village-region precedence.
- [x] Added resident-chunk-only scheduling, capped at two chunk stamps per gameplay frame. Missing chunks remain pending; no neighboring chunks are force-loaded.
- [x] Added obstruction preflight for foundation, walls, roof, windows, doorways, and interior clearance. Player-built blocks are preserved; a blocked region is rejected and recorded.
- [x] Consolidated CI passed on main commit `7b2c6493b6484491cd5fd7ef4ce3a0d9a6e37ad5`: formatting, workspace check, Clippy, 685 Rust tests, Android JVM tests, ARMv7/x86_64 native ABI builds, and JNI/ELF checks all passed.
- [ ] APK packaging was skipped by workflow policy. Emulator GLES execution and physical-device acceptance remain separate gates.


## Batch B audit — current terrain generator

The current generator is already terrain algorithm v5; do not rebuild these systems:
- Integer deterministic heightmap noise and saved algorithm-version selection.
- Three current biome families: Plains, Forest, Desert.
- V4 bedrock, caves, coal/iron ore clusters, and biome-aware surface layers.
- V5 jittered biome centers, larger cave networks, broader ore veins, and variable oak-tree height/density.
- Chunk cancellation and absolute-coordinate generation that is independent of chunk load order.

Verified next gaps to address in Batch B:
- Expand the biome catalogue and climate/site parameters without changing v1–v5 generation results.
- Add biome-specific vegetation variants and non-oak tree families through stable built-in block definitions.
- Expand ore/material progression beyond the current coal/iron terrain deposits.
- Add water bodies, shore transitions, and deterministic feature ownership across chunk boundaries.
- Add generation tests for new features at negative coordinates, chunk boundaries, cancellation, and old-version save compatibility.


## Batch B implementation — terrain algorithm v6 biome expansion

- [x] Promoted the current terrain algorithm to v6 while retaining an explicit v5 compatibility constant.
- [x] Added deterministic Savanna and Taiga biome families using the existing jittered 96-block biome-region ownership, including negative world coordinates.
- [x] Preserved the exact v5 biome hash mapping and retained v5 cave-network, ore-vein, variable tree-height, and canopy-bound behavior for saved v5 worlds.
- [x] Added biome-specific built-in tree density policies: Forest dense, Taiga medium, Plains sparse, Savanna very sparse, Desert none. Existing oak block IDs and save formats are unchanged.
- [x] Mapped Savanna/Taiga to existing built-in structure and village palettes so new enum variants remain supported by current world-generation planning.
- [x] Extended world metadata validation and round-trip coverage to terrain versions 4, 5, and 6 without changing the metadata record layout.
- [x] Added deterministic distribution and legacy-v5 policy regression tests.
- [x] CI run [48577158848](https://github.com/ReMahmoud98/Rustoria/actions/runs/48577158848) passed on code commit `edc6f67c6f3f5d3ee5d074df480eb539d726860b`: formatting, workspace check, Clippy, 687 Rust tests, Android JVM tests, ARMv7/x86_64 native ABI builds, and JNI/ELF checks.
- [ ] APK packaging was skipped by workflow policy. Android emulator/device validation has not been performed.
- [ ] Ore/material progression, snow/ice and biome-specific ground materials, water bodies, and shore transitions remain later Batch B increments; tree families are now integrated in terrain v7 below.


## Batch B implementation — biome-specific tree families

- [x] Added stable persisted block IDs for spruce log/leaves and acacia log/leaves without changing the original oak, terrain, or ore IDs.
- [x] Registered the four blocks in the built-in block registry and the renderer-facing material catalogue, with separate directional log textures and cutout leaf materials.
- [x] Added four matching stable-key content items and four legacy world item definitions; block-to-item resolution now supports all new tree blocks.
- [x] Added explicit block drops for both logs and leaf families, plus spruce/acacia log-to-planks recipes.
- [x] Bumped the base-game content fingerprint schema version to 14; the frozen 18-entry HUD presentation mapping remains unchanged.
- [x] Terrain v7 generates taller conical spruce trees in Taiga and wider branching acacia trees in Savanna; terrain v6 remains oak-only for compatibility. Oak geometry and all v1–v5 generation paths remain unchanged.
- [x] Added tests for stable IDs, inventory item mappings, atlas face/cutout resolution, deterministic species selection, and generated Taiga/Savanna trunks.
- [x] Consolidated CI run [48583408749](https://github.com/ReMahmoud98/Rustoria/actions/runs/48583408749) passed for the final v7 code head: formatting, workspace check, Clippy, 691 Rust tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks. Atlas pixels remain generated by the existing Rust asset pipeline; no external game textures were copied.
- [ ] Next: deterministic water bodies and shore transitions; the ore family increment is recorded below.


## Batch B implementation — terrain algorithm v7 ore progression

- [x] Promoted the latest terrain algorithm to v7 and retained an explicit v6 compatibility constant.
- [x] Kept the v6 Savanna/Taiga biome classification unchanged; terrain v6 continues to generate oak trees, while v7 introduces spruce/acacia tree geometry.
- [x] Added stable copper and gold block IDs, built-in registry entries, atlas materials, content items, and legacy inventory mappings.
- [x] Added copper/gold raw-resource drops and tiered mining requirements: copper uses stone-tier tools; gold uses iron-tier tools.
- [x] Added deterministic copper veins at mid-depth and rarer gold veins at lower depths, with v5 coal/iron deposits retained as fallback.
- [x] Bumped the base-game content fingerprint version to 15 and kept the original 18 HUD presentation IDs stable; new content receives deterministic appended presentation indices.
- [x] Extended world metadata version acceptance and round-trip coverage through terrain v7.
- [x] Added tests for ore block registration, raw-resource drops, mining tiers, and chunk-generated copper/gold deposits.
- [x] CI run [48583408749](https://github.com/ReMahmoud98/Rustoria/actions/runs/48583408749) passed on code commit `d771645c5bcb6bcfb4f7a92e72f9032126d7648e`: formatting, workspace check, Clippy, 691 Rust tests, Android JVM, ARMv7/x86_64 native builds, and JNI/ELF checks.
- [ ] APK packaging was skipped; no emulator or physical-device rendering test has been performed.
- [ ] Next: deterministic water bodies, shore transitions, and feature ownership across chunk boundaries.
