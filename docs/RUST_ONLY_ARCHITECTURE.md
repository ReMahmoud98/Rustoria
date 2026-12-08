# Rust-only game architecture and migration plan

## Binding product rule

Rustoria's game implementation is written in **Rust only**. Do not add gameplay, game-state, game-presentation, rendering, input interpretation, content, simulation, or performance-policy logic in Java, Kotlin, C, or C++. Do not add an external ModLoader, plug-in runtime, or downloadable mod system.

Non-Rust code is permitted only as Android platform integration and build configuration. The Android adapter may:
- create and manage the Android Activity / Surface / EGL lifecycle;
- request Android permissions and invoke the system Storage Access Framework picker;
- receive Android touch/key/lifecycle callbacks and forward normalized events to Rust;
- hold the JNI boundary and enforce platform thread/handle ownership;
- perform only the platform-specific work that cannot be moved into the Rust engine.

The long-term renderer boundary is: Android owns the native surface and context lifecycle; Rust owns the renderer, shader sources, matrix/frustum math, GPU resource policy, uploads, and draw commands while executing on the current GLES context thread.

## Current source audit on `main`

This is an audit of the current tree, not a claim that migration is complete.

| File | Current responsibility | Target |
| --- | --- | --- |
| `GlesPreviewActivity.java` | Android lifecycle and Choreographer callbacks, but still handles in-game touch controls, hotbar/inventory/pause Views, HUD presentation, view/projection matrices, GLES shader setup, VBO uploads/deletion, and draw calls. Frame-pacing estimation and frustum visibility now live in Rust (`crates/engine/src/frame_pacing.rs`, `crates/renderer/src/frustum.rs`) and are called through JNI | Reduce to Android surface/lifecycle and raw input/timing forwarding. Move game UI, matrices, GLES resource policy, uploads, and drawing into Rust |
| `MainActivity.java` | Android Activity shell and SAF selection/status; it still constructs home, drawer, and section Views. Current-section and drawer visibility state are now Rust-owned in `crates/engine/src/app_shell.rs` through JNI | Keep Android bootstrap and SAF operations; move game-facing menu content and View presentation to Rust |
| `TerrainFrustum.java` | Removed; equivalent plane extraction and sphere visibility are implemented and tested in `crates/renderer/src/frustum.rs` | Keep the Rust implementation and prevent a Java duplicate |
| `FramePacing.java` | Removed; frame interval estimation and coalesced-vsync handling are implemented and tested in `crates/engine/src/frame_pacing.rs` | Keep the Rust implementation; Android only forwards Choreographer timestamps |
| `HudItemLabels.java` | Removed; frozen base-game labels now live beside presentation IDs in `crates/content-registry/src/items.rs` and are exposed through JNI | Keep labels and content presentation identities in Rust |
| `NativeTerrainBridge.java` | JNI declarations, session handle checks, and owner-thread guards | Keep as a thin Android/JNI adapter; no game rules or presentation policy |
| `StorageAccess.java`, `WorldDocumentStorage.java`, `AtomicDocumentReplacement.java`, `WorldSaveWorker.java` | SAF permissions, Android document I/O, and platform worker integration | May remain platform adapters; portable validation, save policy, and world state stay in Rust |
| `WorldPickerActivity.java`, `WorldCatalogue.java` | Android world-picker/catalogue integration | Keep only the SAF/document-provider bridge in Android; move game-facing world list state and presentation to Rust |

The current Android Java layer is therefore **not yet a thin platform adapter**: the GLES activity still contains substantial game UI and rendering implementation. This must be migrated in stages rather than described as already Rust-only.

## Completed Rust migrations

- [x] Camera view/projection transforms moved from Android Matrix calls into `crates/renderer/src/camera.rs`; JNI writes into the reusable matrix array, while Android supplies only the current gameplay pose and viewport dimensions.

- [x] Frame interval estimation moved from `FramePacing.java` to `crates/engine/src/frame_pacing.rs`; Rust tests cover normal cadence, coalesced callbacks, elapsed vsyncs, saturation, and invalid input.
- [x] Frustum plane extraction and sphere visibility moved from `TerrainFrustum.java` to `crates/renderer/src/frustum.rs`; a single JNI batch processes all visible-region candidates using reusable direct buffers.
- [x] Frozen HUD item labels moved from `HudItemLabels.java` to `crates/content-registry/src/items.rs`; Rust tests pin the labels to the stable one-based item IDs.
- [x] JNI exports for these Rust-owned features are included in the Android ABI symbol verification.

## Ordered migration gates

1. **Rust presentation contract (partially implemented)**
   - [x] Rust-owned gameplay HUD state, overlay transitions, and normalized touch-frame mapping in `crates/gameplay`.
   - [x] Rust-owned app-shell section and drawer state in `crates/engine/src/app_shell.rs`, connected through JNI.
   - [ ] Move menu content, world-list presentation, and Android View construction into Rust.
   - Keep gameplay actions authoritative in `crates/gameplay`; keep content labels and item identities authoritative in `crates/content-registry`.
   - Avoid duplicating inventory, crafting, selected-slot, pause, or player state in Java.

2. **Pure algorithms (source migration complete; device validation pending)**
   - [x] Frame-pacing estimation and coalesced-vsync handling are implemented in Rust with unit tests.
   - [x] Frustum plane extraction and sphere visibility are implemented in Rust with unit tests.
   - [x] The corresponding Java algorithm implementations and Java-only tests have been removed.

3. **Rust GLES renderer**
   - [x] Move projection/view transforms and frustum culling into Rust.
   - [ ] Move shader sources/compilation, mesh upload/replacement, VBO retirement/eviction, target outlines, and draw submission into Rust.
   - Keep all GLES calls on the Android-owned current GL context thread.
   - Preserve bounded GPU payload accounting, upload acknowledgements, retry behavior, and safe context-loss handling.
   - Java may create/pause/resume the surface and call a small Rust frame entry point; it must not own draw policy or GPU resources.

4. **Rust in-game interface**
   - Replace Android View-based hotbar, inventory/crafting panel, pause panel, crosshair, and HUD with Rust-rendered interface elements.
   - Java forwards raw platform touch/key events; Rust interprets them and produces game actions.
   - Keep accessibility/platform integration narrowly scoped and do not reintroduce game rules in Java.

5. **Rust menu flow**
   - Move home/game menu, world list presentation, settings, and in-game navigation state into Rust.
   - Retain Android's system document picker and permission grant APIs behind the platform adapter.

6. **Architecture enforcement**
   - Add CI checks that flag new gameplay/rendering logic in Android Java sources and verify JNI declarations have matching Rust exports.
   - Keep all work directly on `main`; do not create feature branches.
   - Do not package an APK until source gates are complete and the user explicitly authorizes it.

## Acceptance criteria

The Rust-only game rule is complete only when game simulation, content, UI state/presentation, rendering policy, shader and draw logic, input interpretation, and performance policy live in Rust. Android Java remains only for Android APIs and the minimal surface/SAF/JNI adapter. Rust host tests, Clippy, ARMv7 and x86_64 native ABI/JNI checks must pass; real-device rendering, input, lifecycle, save/reload, and performance still require separate acceptance evidence.


## Renderer migration update — 2026-12-08

- [x] Terrain vertex and fragment shader source strings now live in `crates/renderer/src/shaders.rs`, are tested in Rust, and are retrieved by Android through a checked JNI function.
- [ ] GLES shader compilation/linking, program lifetime, GPU buffers, upload/replacement/retirement, target-outline buffers, and draw submission still live in `GlesPreviewActivity.java`. These operations must move behind Rust renderer APIs and execute on the Android-owned current GL context thread.
- The migration is incremental: Android remains the owner of the EGL/GLES context, while Rust becomes the owner of shader and draw policy and invokes the platform GLES operations through a narrow context-bound adapter. The source-only shader move does not complete the Rust-only renderer gate.


## Binding language policy — 2026-12-08

Rust is the only implementation language for all game and application behavior. No new Java/Kotlin/JS/Python/C/C++ logic may be added. Android manifests/resources and required packaging configuration may remain declarative; any unavoidable OS adapter must be minimal, documented, and contain no game/application policy. See `docs/RUST_ONLY_IMPLEMENTATION_POLICY.md` for the full rule and migration gate. Existing Java sources are migration targets until individually classified as mandatory Android API glue.


## Rust-owned target-outline geometry — 2026-12-08

- Added a renderer-owned target outline builder that validates the 0–255 world Y range, handles negative block coordinates with Euclidean chunk math, and emits the existing 24-vertex / 10-byte-stride packed GLES format.
- Android now forwards the targeted block coordinates and uploads the returned direct-buffer payload; Java no longer owns block-corner/edge geometry, world-to-chunk conversion, or outline vertex packing.
- The Android GLES context thread still performs buffer upload and draw calls, as required by the platform. This is a focused migration step, not completion of the GLES renderer migration.
- Rust unit tests cover packed layout/color, negative coordinates, the Y=256 upper outline boundary, and invalid target heights.


## Rust-owned GLES array-buffer operations — 2026-12-08

- [x] Added direct GLESv2 FFI for array-buffer generation/allocation, packed data upload, outline subdata update, deletion, and bounded stale-error draining.
- [x] Android passes bounded direct buffers and opaque buffer names through JNI; Rust executes the context-bound buffer operations and reports allocation/deletion success.
- [x] Removed Java calls to `glGenBuffers`, `glBufferData`, `glBufferSubData`, `glDeleteBuffers`, and `glGetError`. Java still binds buffers and configures vertex attributes while drawing; these are the next renderer migration targets.
- [x] CI run [48094434934](https://github.com/ReMahmoud98/Rustoria/actions/runs/48094434934) passed Rust formatting, workspace check, Clippy, Rust tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF export checks.
- [ ] Execute on-device GLES buffer allocation/upload/deletion and EGL context-loss tests. No APK packaging or device execution occurred in this run.


## Complete GLES API ownership boundary — 2026-12-08

- [x] Moved terrain shader/program creation and destruction into Rust.
- [x] Moved GPU buffer creation, allocation, upload, subdata update, and deletion into Rust.
- [x] Moved per-frame draw execution, vertex attribute binding, terrain submission, and target-outline rendering into Rust.
- [x] Moved the remaining renderer clear-color/depth-test initialization, viewport updates, and color/depth clear calls into Rust.
- Java now owns Android surface/EGL lifecycle and forwards surface dimensions/frame events; `GlesPreviewActivity.java` no longer references `GLES20`.
- CI run [48097278533](https://github.com/ReMahmoud98/Rustoria/actions/runs/48097278533) passed formatting, workspace checks, Clippy, Rust tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks. APK packaging and device execution remain pending.


## Rust-owned multi-pointer touch gesture mapping — 2026-12-08

- [x] Added a bounded Rust `TouchGestureTracker` for movement-zone ownership, look-pointer ownership, joystick axis normalization/clamping, tap-to-jump detection, and cancel/reset behavior.
- [x] Android now forwards raw pointer IDs and pixel coordinates in a reusable direct buffer. It no longer chooses movement/look pointers or computes joystick/look deltas.
- [x] NativeTerrainSession owns tracker state and applies the same Rust gesture policy to each event. Gameplay still receives normalized move/look/jump values through the existing Rust gameplay frame.
- [x] Converted movement-zone tap jump to a one-frame pulse so it cannot remain held and retrigger after landing.
- [x] Added regression tests for clamping, tap jump, dual-pointer movement/look, and cancel reset.
- [x] CI run [48099299475](https://github.com/ReMahmoud98/Rustoria/actions/runs/48099299475) passed formatting, workspace checks, Clippy, Rust tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks.
- [ ] Validate multi-touch behavior and one-shot jump on a physical Android device. Emulator/device input execution was not part of this CI run.


## Rust-owned HUD and inventory presentation policy — 2026-12-08

- [x] Added Rust-owned HUD layout metrics, stable action descriptors, action labels, and static overlay labels.
- [x] Added Rust formatting for hotbar, inventory, crafting-grid, and crafting-output stack labels; removed the per-item Java label JNI path.
- [x] Moved selected-hotbar clamping, pause/inventory/crosshair/hotbar visibility decoding, and crafting-output availability into Rust.
- [x] Moved held and one-shot HUD action state into the native session. Java forwards stable action IDs and pressed/released events.
- [x] Moved inventory tap-select/tap-swap, repeat-tap half-stack splitting, and long-press inventory-to-crafting placement into Rust transactional operations.
- [x] CI run [48103243773](https://github.com/ReMahmoud98/Rustoria/actions/runs/48103243773) passed formatting, workspace checks, Clippy, Rust tests, Android JVM tests, instrumentation-source compilation, ARMv7/x86_64 native builds, and JNI/ELF checks.
- [ ] Implement explicit drag/drop gestures and visual failure feedback for full inventories.
- [ ] Run physical-device HUD, inventory, crafting, and multi-touch acceptance. CI does not execute the UI on a device.
