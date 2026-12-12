# Rustoria renderer ownership contract

Last reviewed: 2026-12-12

## Ownership boundary

Rust is authoritative for renderer policy and data:

- `crates/renderer/src/shaders.rs`: terrain shader source and shader-kind lookup.
- `crates/renderer/src/camera.rs`: view/projection matrix construction.
- `crates/renderer/src/frustum.rs`: frustum extraction and sphere visibility.
- `crates/renderer/src/target_outline.rs`: target outline geometry and packed vertices.
- `crates/renderer/src/mesh_format.rs`: shared packed vertex stride and field offsets.
- `crates/renderer/src/draw.rs`: bounded visible draw-command generation.
- `crates/renderer/src/gpu_memory.rs`: GPU allocation budget, reservations, LRU eviction, retirement, and memory statistics.
- `crates/renderer/src/gles.rs`: context-bound program/buffer operations, vertex attribute setup, draw submission, and target-outline rendering.
- `crates/engine/src/native_session.rs`: upload/revision acknowledgement, removal queue, and renderer session integration.

Android Java is a thin GLES/context adapter. It owns the EGL/GL thread, receives platform lifecycle callbacks, holds opaque GLES buffer/program names, allocates reusable direct buffers, and invokes GLES APIs. It must not reintroduce an independent GPU budget, LRU policy, packed vertex layout, or visibility decision.

## GPU invariants

- Maximum charged GPU mesh memory: 24 MiB.
- Maximum active resident chunk buffers: 15, leaving a full-size replacement slot.
- Maximum retired GL handles tracked by the adapter: 96.
- A staged upload reserves the full new allocation while the old active buffer remains valid.
- A successful Rust upload commit moves a replaced allocation into the retired ledger atomically.
- Failed GLES deletion keeps the allocation charged and blocks new uploads until a successful retry releases it.
- LRU selection is performed by Rust. Java supplies only the protected chunk coordinates and then performs the selected GLES deletion.
- EGL context loss resets GPU handles, reservations, retirement, and uploaded-revision acknowledgements. CPU-side terrain meshes remain available for re-upload.

## Draw-command contract

Each input/output record is four native-endian signed 32-bit integers:

1. chunk X
2. chunk Z
3. opaque GLES array-buffer name
4. vertex count

The record stride is 16 bytes and the batch is capped by the Rust resident-chunk limit. Rust validates the buffer name and vertex count, applies the camera frustum, and writes only visible commands. Rust then binds each buffer, configures the packed vertex attributes, updates uniforms, and submits terrain/outline draw calls through `draw_terrain_commands`; Java forwards the bounded command buffer and opaque GLES names.

## Packed terrain/outline vertex contract

- Stride: 10 bytes.
- Position: three native-endian unsigned 16-bit coordinates, offset 0.
- Color: three unsigned bytes (RGB), offset 6.
- Atlas tile index: one byte at offset 9 (255 is the untextured/target-outline sentinel).
- The same Rust-owned layout is used for terrain meshes and target outlines and is exposed to Java through the Rust GPU-limit/config JNI call.

## Validation boundary

Push CI run [48091054471](https://github.com/ReMahmoud98/Rustoria/actions/runs/48091054471) passed Rust format/check/Clippy/tests, Android JVM tests, Android instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks.

That run did not package an APK, execute emulator instrumentation, or validate a physical device. Those remain explicit release gates.


## Rust-owned GLES buffer operations

- `crates/renderer/src/gles.rs` now owns GLES array-buffer generation/allocation, direct-buffer data upload, target-outline subdata update, buffer deletion, and bounded GL error draining.
- JNI validates direct-buffer capacity and limits deletion batches to the maximum possible active, retired, and outline handles.
- Java no longer invokes `glGenBuffers`, `glBufferData`, `glBufferSubData`, `glDeleteBuffers`, or `glGetError`. Rust also owns per-frame buffer binding, vertex attribute capture, terrain draw execution, and target-outline draw submission through `draw_terrain_commands`.
- CI run [48094434934](https://github.com/ReMahmoud98/Rustoria/actions/runs/48094434934) passed formatting, workspace check, Clippy, Rust tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks. APK packaging and actual GLES device execution were skipped.


## Rust-owned terrain draw execution

- `crates/renderer/src/gles.rs::draw_terrain_commands` owns program binding, uniforms, vertex attribute setup, chunk draw submission, and target-outline updates/draws.
- Android supplies the current GLES context, opaque GL names, Rust-planned draw commands, camera matrix, and optional target coordinates; it no longer owns per-frame draw policy or vertex attribute layout.
- Device GLES lifecycle and visual acceptance remain unverified until opt-in emulator/device tests are executed.


## Rust-owned terrain shader interface contract

- `crates/renderer/src/shaders.rs` is the single source for the built-in terrain attribute/uniform names, fixed attribute locations, shader sources, and target-outline line-width policy.
- `crates/renderer/src/gles.rs` consumes those constants when linking the program and submitting outline geometry; it no longer duplicates shader interface string literals or the outline width.
- The shader contract test checks that the GLSL source exposes the exact Rust-owned symbols and that attribute locations and outline width remain valid.


## Rust-owned touch sensitivity

- Android now forwards raw look deltas without applying a platform-side sensitivity multiplier.
- `crates/gameplay/src/controls.rs::TouchSettings` owns the default sensitivity and invalid-value fallback; the effective default is preserved from the former Android multiplier × Rust sensitivity combination.
- Gesture recognition/pointer ownership and density-based touch geometry remain Android adapter responsibilities; movement clamping, look scaling, input gating, and mine/place intent remain Rust gameplay policy.


## Rust-owned GLES frame setup

- `initialize_context` owns the terrain renderer's clear color and depth-test enable policy.
- `resize_viewport` validates positive surface dimensions and calls GLES viewport setup.
- `clear_frame` owns color/depth buffer clearing.
- Android retains GLSurfaceView/EGL lifecycle and forwards surface callbacks to these Rust entry points.

## Rust-owned touch gesture geometry

- `crates/gameplay/src/controls.rs::TouchGesturePolicy` owns the movement-zone ratio, movement radius in dp, and tap-to-jump movement threshold.
- Android retrieves the compact policy once per Activity and performs only pointer capture and dp-to-pixel conversion. Look deltas are forwarded raw; sensitivity is applied by Rust `TouchSettings`.


## Rust-owned HUD visibility state

- `HudState` now updates crosshair and hotbar visibility whenever inventory/pause overlays open or close.
- `presentation_flags()` exports a stable bitfield for pause, inventory, crosshair, and hotbar state. The gameplay JNI snapshot carries this bitfield; Android applies the flags to native views without recomputing overlay visibility policy.
- Android continues to construct and render platform-native views; gameplay overlay state and visibility decisions remain Rust-owned.


## Complete GLES API ownership boundary

- Java no longer references `GLES20`. Rust owns shader/program lifecycle, buffer lifecycle, draw submission, vertex attribute setup, outline rendering, clear/depth initialization, viewport updates, and frame clearing.
- Android retains EGL/GLSurfaceView context and surface lifecycle responsibilities and forwards lifecycle/frame information through JNI.
- CI run [48097278533](https://github.com/ReMahmoud98/Rustoria/actions/runs/48097278533) passed all configured host Rust, Android JVM/instrumentation-source, ARMv7/x86_64 native, and JNI/ELF checks. It did not package an APK or execute GLES on a device.


## Rust-owned gameplay UI dimensions

- Rust supplies the canonical hotbar slot count, inventory slot count, crafting grid slot count, and crafting grid column count through `nativeGameplayUiLimits`.
- Android sizes and iterates the corresponding native views from those values rather than duplicating the gameplay/content dimensions in Java.
- The values originate from `rustoria-gameplay` inventory constants and `rustoria-content-registry` crafting constants; Android remains responsible for native view construction and dp-based visual sizing.


## Rust-owned HUD layout metrics

- `crates/gameplay/src/controls.rs::HUD_LAYOUT_METRICS` is the canonical dp policy for the built-in action controls, jump margin, hotbar dimensions/position, inventory and pause panel dimensions, and crosshair size.
- `nativeHudLayoutMetrics` exposes the ordered metric contract through JNI. `NativeTerrainBridge` validates its shape and positive values before Android constructs views.
- `GlesPreviewActivity` still creates native Android views and converts dp to physical pixels, but no longer owns these gameplay HUD layout values. Android-specific typography, colors, padding, and view composition remain platform presentation details.


## Rust-owned HUD actions, labels, and detailed layout

- `crates/engine/src/ui_presentation.rs` now owns the ordered HUD action descriptors (action ID, platform-neutral anchor ID, and dp margins), action labels, and static panel/banner labels.
- `nativeHudActionDescriptors`, `nativeHudActionLabels`, and `nativeHudStaticLabels` expose these contracts. The Android bridge validates descriptor count/order and label arrays before view creation.
- `crates/gameplay/src/controls.rs::HUD_LAYOUT_METRICS` now also defines crafting cell/row/action sizes, inventory row/cell sizes, heading heights, and cell gaps. Android retains only density conversion, native view construction, event forwarding, and visual styling.
- The dedicated jump view has been consolidated into the descriptor-driven action-control builder. Action touches request a frame so tap/hold input is not left waiting under render-when-dirty mode.


## Rust-owned gameplay HUD action state

- `HudActionState` in `crates/gameplay/src/controls.rs` owns the stable action-ID mapping and held/one-shot state for jump, mine, place, pause, inventory, and resume.
- Android sends action press/release events through `nativeSetHudActionState`; the native session latches them and consumes them in the next authoritative Rust gameplay frame.
- Java no longer mirrors held or one-shot gameplay action booleans. The touch gesture jump pulse remains a separate transient input from the Rust touch mapper.
- Surface/touch cancellation resets both pointer ownership and latched HUD actions to prevent stuck inputs.


## Rust-owned inventory-to-crafting placement

- Selecting an inventory cell now calls `nativeMoveInventoryToFirstCraftingSlot` with only the source slot.
- Rust reads the authoritative stack count, finds the first available crafting cell, and performs the existing transactional inventory/grid move. Android no longer reads item counts from its HUD snapshot or selects a destination crafting slot.
- The existing explicit slot/amount API remains available for future drag-and-drop and split-stack interactions; the tap-to-craft-grid path uses the safer Rust first-fit operation.


## Inventory slot interaction adapter

- The inventory panel now supports tap-to-select followed by tap-to-swap, and long-press to move the selected stack into the first available crafting cell.
- Android owns only transient view selection/highlight and pointer gesture dispatch. Slot swapping, source stack counts, first-fit crafting placement, and transactional inventory/grid mutation execute through the Rust native session.


- Inventory panel gesture set: tap once to select, tap a different slot to swap, tap the selected slot again to split half into the first empty visible slot, and long-press a slot to move its full stack into crafting. Rust owns all slot/count/target selection and transactional mutations; Android owns only the temporary selection highlight and gesture dispatch.


## Rust-owned HUD presentation policy

- `crates/engine/src/ui_presentation.rs` owns HUD/inventory/crafting stack-label formatting, selected-hotbar clamping, overlay visibility metadata, and crafting-output availability.
- `crates/gameplay/src/controls.rs` owns HUD layout metrics, stable action descriptors/labels, and held/one-shot HUD action state.
- Android builds native views from Rust-provided metrics/descriptors and applies Rust-formatted labels/metadata. It does not choose item labels, decode gameplay visibility flags, or maintain gameplay action booleans.
- Inventory tap-select/swap, repeat-tap split-half, and long-press crafting placement are forwarded to Rust transactional session methods.
- CI run [48103243773](https://github.com/ReMahmoud98/Rustoria/actions/runs/48103243773) passed all configured host Rust, Android JVM/instrumentation-source, ARMv7/x86_64 native, and JNI/ELF checks. Physical-device UI validation remains pending.

## Deterministic terrain generation v5

- `crates/world/src/terrain.rs` now versions the expanded underground cave system separately from the v4 generator.
- Terrain v5 uses seed- and absolute-coordinate-derived chambers with a larger, vertically flattened profile so cave rooms overlap into more connected underground spaces.
- Terrain v4 remains selectable for saved worlds and keeps its prior cave shape; versions 1–3 retain their historical terrain/tree path.
- Biome classification and modern tree generation remain active for both v4 and v5. Generation remains integer-only and independent of chunk load order.
- Added a regression test for deterministic v5 output and increased underground cave-air coverage relative to v4. Validation is intentionally deferred; no test or CI result is claimed for this change.

## Terrain v5 ore veins and save compatibility

- Terrain v5 now generates larger, deterministic coal/iron deposits from absolute-coordinate 6x5x6 cells, with iron concentrated deeper and coal above the deep band.
- Terrain v4 retains its original small-deposit distribution; legacy terrain versions remain pinned to their historical generation rules.
- World metadata decoding now explicitly accepts terrain algorithm versions 1–5, including the newly preserved v4 compatibility version. The world metadata format itself is unchanged.
- Added a metadata round-trip regression test for both terrain v4 and v5. Validation remains deferred; no test result is claimed.

## Terrain v5 tree variation

- Modern tree placement now derives trunk height (4–6 blocks) from the deterministic candidate hash in terrain v5, with canopy layers following the selected height.
- Terrain v4 retains its fixed four-block trunk, original canopy layers, and original upper-world placement cutoff.
- The existing biome density policy remains in force: forests are denser, plains are sparse, and deserts do not spawn oak trees.
- Added a focused regression test for the v4 fixed-height contract and all three v5 height variants. Validation remains deferred.

## Terrain v5 biome region shaping

- Terrain v5 selects biome regions using seed-derived, jittered cell centers and nearest-center ownership, replacing the square 96×96 biome boundaries used by v4 with more natural irregular regions.
- Biome identity remains deterministic from the selected cell hash. Forest/plains/desert proportions and the existing tree-density policy are retained.
- Terrain v4 keeps its original direct grid-cell biome assignment; saved v4 worlds do not inherit the v5 region reshaping.
- Added regression coverage across positive and negative coordinates and for the v4 selection contract. Validation remains deferred.

## Rust-owned mining harvest rules — 2026-12-08

- Stable content mining now consults the Rust item registry before reserving a drop or editing the authoritative world.
- Stone and coal ore require a pickaxe; iron ore requires at least stone-pickaxe harvest level. Dirt, grass, logs, leaves, and sand retain hand-harvest behavior.
- Bedrock cannot be mined, including with the highest registered pickaxe. Failed harvest checks leave both world and inventory unchanged.
- Added regression coverage for tier checks, transactional failure, and bedrock protection. Validation remains deferred; no test or CI result is claimed.
- Bedrock protection is enforced in all gameplay mining entry points, including compatibility sessions and externally owned worlds, not only the stable-key inventory path.

## Mining progress and tool durability — 2026-12-08

- The stable-content gameplay frame now accumulates mining progress while the mine control remains held. Progress is reset when the control is released, the target block changes, or world input is unavailable.
- Block hardness is owned by Rust gameplay data; mining speed comes from the selected registered tool. The frame report exposes normalized mining progress and per-slot tool durability for presentation.
- Successful mining damages the selected registered tool transactionally with the world edit and drop insertion. A tool is removed when its durability reaches zero; failed mining does not consume durability.
- Content player saves are now RPLY v5 and persist tool durability in the stable RITM inventory payload. RPLY v4 / RITM v1 remains readable and initializes existing tools at full durability.
- Regression coverage was added for mining progress, tool wear/breakage, and durability save round-trips. Validation remains deferred; no test or CI result is claimed.
- The JNI gameplay-frame buffer carries normalized mining progress and all 27 durability values to Android; the HUD now appends live durability and progress percentages to the corresponding item labels.
- Durable tools are kept out of the temporary crafting grid because that grid intentionally stores recipe item/count pairs only; rejecting this transfer prevents accidental durability loss.


## World dropped-item rendering boundary — 2026-12-09

- The authoritative world-item owner is Rust gameplay: `GameSession::dropped_items()` exposes bounded stable IDs, content keys, counts, positions, and velocities.
- Item identity must remain a stable content key until the renderer resolves the registered presentation index. Do not introduce transient Java-side item IDs or duplicate inventory ownership.
- Physics, collision, expiry, pickup eligibility, and inventory transfer are Rust-owned. The renderer must consume snapshots only and must not mutate item simulation state.
- The current implementation does not yet submit dropped-item instances to the renderer or JNI frame buffer. The next rendering increment should add a bounded packed snapshot with an explicit count, then derive instance transforms/atlas indices from Rust-authored content metadata.


## Gameplay render data boundary — 2026-12-09

- World dropped-item simulation remains authoritative in `GameSession`; the renderer must consume a read-only bounded snapshot and never access mutable gameplay managers.
- The current renderer still has no world-item draw submission. The next graphics increment must define the packed item instance/vertex contract, cull against the same camera/frustum policy, and keep temporary upload memory bounded and accounted for.
- Inventory-to-crafting drag is a UI adapter only. Crafting source counts and grid mutations are resolved in `NativeTerrainSession`/`GameSession`; Android forwards slot indices and renders the resulting Rust HUD snapshot.


## Dropped-item render feed — 2026-12-09

- `NativeTerrainSession::dropped_item_render_snapshot` captures only immutable stack data from the authoritative gameplay session; the renderer receives no mutable gameplay manager or world reference.
- The JNI/Java boundary exposes a bounded little-endian stream of 28-byte records: stable stack ID (u64), registry presentation index (u16), stack count (u16), world position (three f32 values), and age ticks (u32). The maximum is 48 records / 1,344 bytes.
- Presentation indices are resolved through the existing deterministic `ItemRegistry::presentation_index`; unknown keys are omitted instead of receiving an unstable fallback identity.
- This is a CPU-side ownership/data contract only. It does not claim dropped-item geometry, GPU upload, frustum culling, or GLES draw submission is complete. Those remain the next renderer integration steps.
- Implementation commits: `ffe6850` adds the owner-thread snapshot; `bba1580` adds JNI serialization; `194c1ed` adds the Java bridge; `8d55937` adds byte-layout regression coverage.


## Dropped-item GLES submission — 2026-12-09

- Rust converts the bounded 28-byte gameplay feed into fixed-point item cube geometry (1/256 block precision) using the existing 10-byte packed vertex contract. Instances are grouped into chunk-local draw ranges and culled against the active MVP frustum before upload.
- The Android adapter reuses one direct CPU staging buffer and one bounded dynamic VBO (17,280 bytes maximum); Rust supplies range records and the dedicated GLES2 item shader/draw routine. The draw path shares the terrain camera matrix and chunk-offset transform without changing terrain geometry or shader semantics.
- The dedicated VBO is reserved and charged through GpuMemoryBudget as an auxiliary allocation. Its bytes appear in the existing active GPU byte statistic and are included when later terrain uploads preflight budget.
- The renderer still uses a deterministic placeholder color palette derived from the stable presentation index. Atlas-backed item textures, item animation/rotation, and a richer item material path remain future work; this increment establishes visible geometry submission, not final item art.


## Dropped-item GLES renderer contract — 2026-12-09

- The gameplay snapshot is immutable and bounded to 48 records of 28 bytes each. The renderer validates records and builds fixed-point cube vertices without taking mutable gameplay ownership.
- Each item contributes 36 vertices in the existing 10-byte packed vertex format. Geometry is culled against the active MVP frustum and grouped into chunk-local ranges.
- The Android adapter reuses a bounded 17,280-byte dynamic VBO and direct staging buffers. The allocation is charged through GpuMemoryBudget::reserve_auxiliary; it participates in total GPU residency accounting.
- Rust owns the dedicated dropped-item shader source, program link contract, buffer upload, range submission, and draw calls. Android supplies context-bound opaque GLES names and forwards bounded data.
- The current shader uses a placeholder vertex-color palette keyed by stable presentation index. The content registry already defines item texture keys, but atlas pixel upload, UV-bearing item geometry, and textured item materials are not yet integrated. Do not claim atlas-backed rendering until the full texture upload and draw path is connected.
- Failed VBO deletion keeps the auxiliary allocation charged until a successful release acknowledgement. The renderer must not release budget merely because deletion was requested.
- CI run 48279676515 failed at rustfmt only; Android JVM and ARMv7/x86_64 native ABI/JNI checks passed. Rust check/Clippy/tests were skipped. Formatting corrections were pushed as dc4aa49 and e7a9fbf; follow-up CI 48280127215 was pending at this checkpoint.
- APK packaging, emulator GLES execution, and physical-device visual acceptance remain unverified.

## Dropped-item age-driven presentation — 2026-12-09

- The bounded dropped-item render record now includes the authoritative simulation age (u32 ticks), increasing the record stride from 24 to 28 bytes. The native snapshot and renderer decoder share the same Rust constant.
- The renderer uses that age to rotate each item cube around its vertical axis and apply a subtle sinusoidal bob. The animation is deterministic, pause-safe, and synchronized to fixed-step gameplay age rather than wall-clock time.
- Animation is applied while building the existing packed 10-byte vertex stream. It does not add vertices, GPU buffers, texture resources, per-frame Java state, or additional GPU memory.
- Physics, age advancement, collision, pickup, and persistence remain gameplay-owned. Rendering consumes only immutable snapshot data.
- Atlas-backed textures remain a separate milestone; the placeholder palette is unchanged.

## Procedural base-game atlas source — 2026-12-09

- `MaterialRegistry` now builds a deterministic 256×256 RGBA8 atlas from its sorted stable texture keys. The layout is 16 columns of 16×16 tiles and capped at 256 tiles to stay within a conservative GLES2 baseline.
- Built-in Rustoria textures receive original deterministic pixel patterns; leaves and sprite-like item tiles include transparent pixels. No third-party art is copied.
- The atlas is currently a CPU-side content source only. No GLES texture object, texture upload, UV vertex contract, or textured dropped-item draw path is claimed by this change.
- The content fingerprint schema version is 7 because atlas region coordinates changed. Any future atlas-layout change must continue to update the schema version.
- The generated tiles are a bootstrap visual set; final shipped assets still require source-art files, review, and license/attribution metadata where applicable.


## Item presentation to atlas lookup — 2026-12-09

- `BaseGameContent::item_atlas_region` maps a frozen one-based HUD presentation index to the registered item's stable texture key and then to its `AtlasRegion`. This keeps presentation IDs out of save data and avoids duplicating item-to-texture tables in the renderer.
- Regression coverage checks every frozen base-game presentation index and rejects empty/out-of-range indices. This is a CPU-side lookup seam only; dropped-item geometry and GLES still use the existing placeholder-color path until UV packing and texture lifecycle are integrated.


## Terrain atlas tile metadata transfer — 2026-12-09

- Greedy mesh workers resolve each emitted face through one process-wide immutable `BaseGameContent` registry, shared by all workers through `OnceLock`.
- CPU terrain vertices carry a one-byte atlas tile index. Packed JNI/GLES records retain the existing 10-byte stride: XYZ u16 at bytes 0–5, RGB at 6–8, atlas tile at byte 9; tile 255 is the untextured sentinel.
- Android buffer/VBO capacity and GPU memory budget do not grow. This is metadata propagation only; terrain shader atlas sampling and cutout rendering are not yet connected.


## Validated terrain atlas tile metadata path — 2026-12-09

- Rust mesh workers use a process-wide immutable built-in content registry to resolve six-direction face atlas tiles. The atlas tile ID is included in byte 9 of the unchanged 10-byte packed terrain record.
- The CPU vertex remains 10 bytes in C layout, and the GLES transfer/VBO stride remains 10 bytes. The byte-9 alias previously called padding is now the atlas tile index; outline callers that use the legacy zero value remain compatible.
- CI run 48313637984 passed Rust formatting, workspace check, Clippy, Rust tests, Android JVM tests, DocumentsProvider source compilation, Android ARMv7/x86_64 native builds, and JNI/ELF checks.
- This is metadata propagation only. Terrain shader atlas sampling, face UV coordinates, alpha-cutout foliage rendering, APK packaging, and device visuals are not yet validated.


## Terrain atlas shader and vertex payload contract — 2026-12-09

- For atlas-backed terrain vertices, bytes 6–7 are block-local U/V coordinates, byte 8 is full brightness, and byte 9 is the atlas tile index. For untextured vertices, bytes 6–8 remain fallback RGB and byte 9 is 255.
- Greedy face extents are capped at 255 so both UV coordinates fit in u8; a 256-block side is emitted as multiple quads.
- Terrain GLES samples a repeating 16×16 atlas tile and discards transparent texels. Target outline forces atlas tile 255 to preserve its RGB line color.
- JNI/Java draw wiring and atlas creation before terrain submission are still pending.


## Terrain atlas JNI and Android adapter wiring — 2026-12-09

- The terrain GLES program now returns eight validated handles/locations: program, position, color/fallback, UV, atlas tile, MVP, chunk offset, and sampler.
- JNI forwards those values plus the shared atlas texture to the Rust GLES draw routine. Java remains a thin handle/buffer/context adapter.
- The existing base-game atlas texture is allocated once and reused by both terrain and dropped-item programs. Its 256 KiB allocation remains reserved once in the shared GPU budget and is recreated after EGL context loss.
- Atlas creation is attempted before terrain draw submission. If it cannot be allocated, terrain drawing is skipped for that frame instead of sampling an unbound texture.

- Atlas registry capacity is capped at 255 entries so valid tile IDs remain 0–254 and packed tile byte 255 remains an unambiguous untextured sentinel.


## Terrain atlas shader path — CI validated, visuals pending — 2026-12-09

- Rust greedy meshing writes face-specific atlas tile IDs into byte 9 and block-local U/V coordinates into bytes 6–7 for textured faces. Byte 8 carries full brightness. Untextured vertices keep fallback RGB and tile sentinel 255.
- Greedy rectangles are limited to 255 blocks per axis so u8 UV values cannot overflow; 256-block chunk walls split into multiple quads.
- Rust owns the terrain shader source, shader/program interface, attribute locations, atlas sampling policy, and alpha discard. Java only passes context-bound GL handles and direct buffers.
- Terrain and dropped items share the same generated 256×256 atlas texture and one existing 256 KiB GPU auxiliary reservation. Atlas upload happens before terrain drawing and is recreated after EGL context loss.
- The target outline disables the atlas-tile array and sets tile 255 so it continues to render using its existing RGB color.
- CI run 48316367042 passed Rust and Android JVM tests plus ARMv7/x86_64 native builds and JNI export verification. APK packaging and device-side shader execution were skipped; no visual/device acceptance is claimed.


## Atlas-backed terrain shader and outline contract — 2026-12-09

- The existing 10-byte packed record is retained: bytes 0–5 are position, bytes 6–7 carry block-local repeating UV for textured vertices (or fallback R/G), byte 8 carries brightness (or fallback B), and byte 9 carries the atlas tile index. Tile 255 remains untextured.
- Rust owns terrain and dropped-item shader sources, stable attribute/uniform names and locations, program compilation/linking, atlas sampler binding, transparent-texel discard, and outline line-width/depth-function policy.
- Terrain and dropped-item rendering share the generated 256×256 atlas texture and its single GPU-budget reservation. The outline disables the atlas-tile attribute and uses sentinel 255 so its RGB line color is preserved.
- The Android adapter supplies context-bound GL names and the active EGL context only; it does not select shader policy, vertex layout, texture sampling behavior, or target-outline rendering rules.
- CI run [48370262101](https://github.com/ReMahmoud98/Rustoria/actions/runs/48370262101) passed the configured Rust, Android JVM, instrumentation-source, ARMv7/x86_64, and JNI/ELF checks. APK packaging and actual GLES visual/device validation were skipped.


## Built-in item browser ownership — 2026-12-10

- The compiled `BaseGameContent::item_browser` is the single read-only index over the existing Rust `ItemRegistry` and recipes. No external content loader or mod system is involved.
- Rust owns case-insensitive stable-key search, category filtering, result counts, page-size bounds, item/texture identity, stack limits, and recipe input/output associations.
- `NativeTerrainSession::item_browser_page_rows` emits bounded read-only rows; JNI forwards the query and category/page parameters. Android only collects search input and renders the returned rows.
- The built-in panel supports All/Blocks/Tools/Items and bounded paging. Rich recipe detail presentation, localized names/icons, and physical-device acceptance remain outstanding.
- CI run [48497264904](https://github.com/ReMahmoud98/Rustoria/actions/runs/48497264904) passed Rust, Android JVM, ARMv7/x86_64 native, and JNI/ELF checks. APK packaging and device-side validation were skipped.


## Recipe detail browser ownership — 2026-12-10

- Rust remains the source of truth for item and recipe definitions. Recipe-detail queries resolve the selected stable `ContentKey` through the existing immutable `ItemBrowser` links and `ItemRegistry` records.
- The native session serializes bounded read-only recipe rows containing recipe key, output item/count, and ingredient item/count pairs. The result is capped at 32 recipes per direction.
- JNI and the synchronized Java adapter forward only the selected stable item key and direction. Android expands the returned data into text; it does not calculate recipe relationships or duplicate the catalogue.
- CI run [48498245474](https://github.com/ReMahmoud98/Rustoria/actions/runs/48498245474) passed Rust checks/tests, Android JVM tests, ARMv7/x86_64 native builds, and JNI/ELF export checks. APK packaging and on-device UI acceptance were skipped.


## Village streaming and population ownership — 2026-12-10

- The existing deterministic village planner consumes the saved TerrainGenerator seed/config/version through the terrain-aware planning API. It samples a bounded 3x3 surface grid, rejects excessive height spread, and maps the current coarse terrain biomes to registered village families (Plains→Plains, Forest→Taiga, Desert→Desert).
- Gameplay owns the per-chunk edit feed and transactional chunk stamp. The streaming owner requests one ChunkPosition at a time; no renderer or Java code constructs village blocks, and neighboring chunks do not need to be resident for a chunk stamp.
- Chunk stamping is retry-safe for matching planned blocks and rolls back edits from a failed edit batch. It does not yet persist per-chunk completion or schedule itself from TerrainRuntime.
- VillagerManager owns a bounded deterministic ledger of up to 32 regions. Each RVIL v3 record stores region coordinates, a 64-bit stamped-chunk mask, and a population-spawned flag; v1/v2 payloads remain readable with an empty ledger.
- GameSession::stamp_village_chunk_in_world reserves the region, stamps one resident chunk transactionally, and records the corresponding bit only after success. Population activation is gated on all 64 chunk bits and records its completion only after the entire population spawns successfully. Repeated activation is rejected after save/restore.
- The ledger now represents both per-chunk terrain-stamp progress and population activation. Automatic region scheduling from TerrainRuntime, biome-specific building materials, and visual/device acceptance remain separate integration work.


## Automatic village generation scheduler — 2026-12-10

- NativeTerrainSession derives the current 128x128 region from the Rust-owned player position and computes the deterministic plan from the world's saved seed, terrain configuration, and terrain algorithm version.
- Each gameplay frame scans the bounded 64-chunk region plan, selects only already-resident chunks, and stamps at most two chunks. It does not force-load chunks or exceed the existing streaming residency budget.
- Chunk completion is recorded through GameSession only after TerrainRuntime accepts the transactional block edits. The existing RVIL v3 ledger preserves partial progress across save/restore.
- Population activation is attempted only after all 64 chunk bits are complete; the villager population is spawned atomically and its activation flag is persisted with villager state.
- The scheduler currently follows only the player's current region. It recomputes a deterministic plan when the player enters a different region; progress in previously visited regions remains in the save ledger and resumes when revisited.
- Site obstruction or invalid-plan errors stop the current region attempt rather than repeatedly editing conflicting player-built blocks. Persistent rejected-region state and background processing of multiple abandoned regions are future work.


## HUD presentation ownership — 2026-12-10
- Rust owns HUD action IDs/labels, panel state flags, inventory/crafting presentation labels, layout dimensions, theme palette, typography sizes, and touch gesture policy/limits.
- Android creates native views, translates dp to pixels, receives MotionEvent/DragEvent callbacks, and forwards bounded values through JNI. It must not introduce parallel gameplay layout, theme, typography, or gesture-policy constants.
- The HUD theme contract is `crates/engine/src/ui_presentation.rs::HUD_STYLE_METRICS`; Android consumes it through `nativeHudStyleMetrics`.
- This boundary does not claim that Android view construction has moved into Rust; platform-native view creation remains Android-owned.


## Target-outline policy ownership — 2026-12-10
- Rust owns target-outline RGB, atlas sentinel, line width, depth comparison policy, and post-draw depth restoration policy in `crates/renderer/src/target_outline.rs`.
- Outline vertices write atlas sentinel 255 into the shared packed 10-byte vertex record; this agrees with the terrain fragment shader's untextured branch and does not depend solely on a disabled vertex attribute's constant value.
- GLES remains a context-bound execution adapter. It maps the Rust depth-policy enum to GLES constants and executes the planned line draw; it does not select visual or depth policy.


## Built-in shader program contract ownership — 2026-12-10
- Rust shader module defines one immutable interface contract per terrain, dropped-item, and villager program: vertex/fragment source, required attributes, fixed attribute locations, and required uniforms.
- A Rust validator rejects missing shader symbols, duplicate attribute names/locations, and duplicate/missing uniforms before GLES compilation.
- The context-bound GLES adapter consumes these descriptors for shader source selection and attribute binding. It does not maintain separate per-program attribute-location policy.
- This is a program-interface and link-policy milestone; it does not claim shader variants, hot reload, compiler diagnostics UI, or device visual validation.


## Item-browser native-view policy — 2026-12-10
- Rust owns item-browser panel dimensions, outer margins, padding, search-row height, category-tab height, result-row padding, launcher placement, and the launcher/title/close/search-hint strings.
- Android retains view construction, text input collection, dp-to-pixel conversion, scrolling, and drawing. It must consume the exported Rust layout/label contracts rather than introducing duplicate product UI policy.

- The Rust static-label contract also owns item-browser search action, category names, and previous/next paging labels. Java only lays out the controls and forwards category/page selections.


## Villager dialogue and quest bridge increment — 2026-12-10
- [x] Added a bounded Rust-owned dialogue row for a registered villager: entity, profession, activity, relationship points, interaction count, quest state, marriage state, and appearance.
- [x] Exposed the dialogue row through one JNI export and the existing NativeTerrainBridge API; duplicate JNI definitions were removed.
- [x] Exposed quest offer and quest completion through NativeTerrainSession, JNI, and the Java bridge. Successful mutations advance the gameplay revision so save snapshots can observe the updated state.
- [x] CI run [48515513057](https://github.com/ReMahmoud98/Rustoria/actions/runs/48515513057) passed formatting, workspace check, Clippy, Rust tests, Android JVM tests, DocumentsProvider source compilation, ARMv7/x86_64 native builds, and JNI/ELF export verification on commit `b18ef9a0c105756faa0326cc23e569d7a3974879`.
- [ ] Android dialogue panel/view wiring, in-world villager targeting/selection, visual acceptance, and APK packaging remain separate unfinished work.


## Villager panel presentation ownership — 2026-12-10
- Rust owns profession/activity labels, quest-state and marriage-state labels, villager panel action labels, and the built-in delivery objective copy.
- The native session produces the bounded villager display row using Rust-owned labels. Android validates the record shape and creates/updates native TextViews; it no longer maintains duplicate profession/activity mapping switches or hard-coded quest objective/action labels.
- JNI HUD static labels now contain 37 validated entries. Android must consume the Rust-provided count and must not add parallel label definitions.


## Villager panel copy contract — 2026-12-10
- The 37-entry Rust HUD static-label array includes villager action labels, the delivery objective, panel prompts, and quest/interaction error feedback.
- The native session returns the villager profession/activity/quest/marriage labels as part of the bounded `VILLAGER` record. Java parses the display fields but does not map numeric enum values to duplicate labels.


## Projectile simulation and persistence ownership — 2026-12-10
- Gameplay owns the bounded projectile manager and its checksummed RPRJ v1 snapshot codec. Snapshots preserve stable projectile archetype keys and transient simulation state; restore resolves physical/combat definitions from the built-in EntityRegistry rather than trusting save-file properties.
- The RPRJ v1 payload is carried by the RSGS v4 session bundle and included by every atomic snapshot builder, including the externally owned native-world content path. The session loader resolves saved archetypes through the built-in EntityRegistry; v1-v3 and player-only legacy payloads remain readable.
- GameSession owns ProjectileManager and advances it on fixed simulation steps in both embedded-world and externally-owned-world paths. GameplayController delegates projectile operations to GameSession.
- Renderer and Android remain consumers/adapters only; neither should own projectile physics, damage, archetype identity, or save policy. `GameSession::fire_selected_projectile` accepts a typed request and stages the selected-item decrement and projectile spawn together on cloned state, then commits both only when both succeed. The regression test covers selection mismatch, success, and invalid-archetype rollback. `NativeTerrainSession::projectile_render_snapshots` exposes immutable session snapshots and has a native-session regression test. Built-in arrow/snowball/egg inventory items now have original atlas pixel art and explicit item-to-projectile mappings. The base content fingerprint schema version is 12. `GameSession` rejects mismatched ammunition/archetype pairs. Player-input wiring, JNI serialization, bounded renderer records, and the GLES draw pass remain pending.


## Projectile render-feed status — 2026-12-10

- The native session now merges arrow, snowball, and egg projectile snapshots into the existing bounded dropped-item record feed. Rust gameplay remains authoritative for projectile identity, simulation, position, ammunition consumption, and persistence.
- Android continues to consume the existing dropped-item render batch and shared atlas; no second Java-owned projectile simulation or renderer was introduced.
- The current adapter deliberately reuses the small item-cube geometry. Velocity-oriented arrow geometry, archetype-specific meshes, impact effects/audio, APK packaging, and on-device GLES acceptance remain open.
- CI run [48545508555](https://github.com/ReMahmoud98/Rustoria/actions/runs/48545508555) passed the configured Rust, Android JVM, ARMv7/x86_64 native, and JNI/ELF checks. APK packaging was skipped.

## Contract-driven built-in GLES program linking — 2026-12-11

- [x] The active GLES-thread linker now consumes the existing Rust `ShaderProgramContract` for terrain, dropped-item, and villager programs.
- [x] Attribute names and fixed locations are bound from the contract and checked against the linked program's resolved locations; every declared required uniform is resolved from the same contract and must remain active.
- [x] The existing JNI result-array layouts and Java call sites are preserved; no Android shader/program policy or duplicate per-program symbol list was introduced.
- [ ] Run formatting, workspace checks, Clippy, Rust tests, Android JVM/native ABI and JNI/ELF checks after the broader implementation batch. This code change has not yet been tested.
- [ ] Actual GLES shader compilation/linking and visual output still require the opt-in emulator/device gate.

## Target-outline GLES state restoration — 2026-12-11

- The outline draw still consumes the existing Rust-built packed 24-vertex geometry and its established untextured atlas sentinel.
- Rust now snapshots the active GLES depth comparison and line width before the outline pass, applies the Rust-owned LessOrEqual outline policy, and restores the exact prior values after the draw even when the draw reports a GLES error.
- The outline upload/draw remains on the current EGL owner thread. The existing terrain draw cleanup disables the attribute arrays and unbinds the array buffer after the optional outline pass.
- Invalid target coordinates continue to produce no outline; no Android-side outline geometry or rendering policy was added.
- The GLES change has not yet been validated by a device/emulator draw.

## Built-in item-browser navigation ownership — 2026-12-11

- Rust ItemBrowserState now owns the normalized search query (96-character cap), category, page size (1–64), page offset, previous/next navigation, and last-page clamping.
- JNI receives category changes and navigation intent rather than an Android-owned offset. The native session resolves the current page and emits the same stable META|total|offset|page_size and item-row records.
- Android retains only the EditText as a platform text-input control and renders the rows returned by Rust. It no longer stores duplicate category, page-offset, or result-count state.
- Recipe search, registry filtering, and item identity remain in the existing Rust content registry; this change does not add a plugin/mod content path.
- The new navigation policy tests are committed but have not yet been run in CI.
- Item-browser overlay visibility is now part of Rust ItemBrowserState. Android open/close controls forward state changes through JNI and render the value read back from the native session; Java does not own a parallel visibility flag.
- A Rust unit test covers the closed-by-default and open/close transitions.


## Shader and target-outline contract hardening — 2026-12-12

- Shader contract validation now requires actual GLSL `attribute` and `uniform` declarations, rather than accepting a symbol that merely appears as a varying or another identifier.
- Regression coverage rejects attribute/uniform references that are not declared with the required GLSL qualifier.
- Target-outline geometry regression coverage now checks both endpoints of all twelve edges against the eight block corners, including negative world coordinates.
- Source changes are committed on `main`; automated validation remains pending. The current aggregate CI run stopped at formatting in the separately maintained industrial machine catalogue, which is explicitly outside this renderer workstream.
- This source audit does not claim shader compilation on a device, EGL lifecycle acceptance, or physical-device visual validation.


## GLES program deletion acknowledgement — 2026-12-12

- The shared Rust program-deletion entry point now drains bounded stale GLES errors before deletion and reports success only when the deletion call leaves a clean GLES error state.
- The same entry point is used for terrain, dropped-item, and villager programs; JNI and Java signatures remain unchanged.
- This is source-level error reporting only. Context-bound deletion and actual EGL/device behavior still require Android GLES execution.


## Renderer formatting follow-up — 2026-12-12

- Rustfmt corrections for the new shader-contract and outline-edge tests were committed in `4b9c4134cc2207cc301938e5dd59d141d0fd9d19` and `18ef540403c513d6ce666077f6406ded8104b17d` (with the outline assertion formatting in `43f92300bfca66fd3ee973461901a4d556bb39fa`).
- The preceding CI attempt reported formatting differences in these renderer tests as well as the excluded `crates/industry/src/machines.rs`. The renderer formatting differences have been corrected; the industrial file remains untouched.
- No successful test or CI result is claimed for these renderer changes yet.
