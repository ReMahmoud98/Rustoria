# Rust-only implementation policy

Status: binding project-wide engineering rule
Effective date: 2026-12-08

## Non-negotiable rule

All application behavior, game behavior, engine systems, runtime policy, and developer tooling that can reasonably be implemented in Rust MUST be implemented in Rust. Do not add new Java, Kotlin, JavaScript, Python, C/C++, or other-language application logic.

Rust is the sole implementation language for:
- the game engine, gameplay, world simulation, entities, AI, physics, collision, inventory, crafting, and built-in content;
- rendering policy, shader source ownership, mesh generation, GPU resource policy, and draw submission;
- UI layout, HUD, menus, input mapping, touch interpretation, and game-facing presentation state;
- audio policy, resource management, asset pipelines, serialization, world saves, and runtime services;
- launcher/runtime orchestration, configuration interpretation, diagnostics, and project-owned build/development tools where technically feasible;
- automated tests and test fixtures for project-owned logic.

Systems that were previously described as "mods" are first-party built-in game systems. Rustoria is a standalone voxel sandbox game, not a Minecraft launcher and not a mod loader.

## Platform boundary: minimal exceptions only

Android and the Android packaging ecosystem impose platform contracts that are not Rust application logic. The following may remain only where the platform requires them:
- AndroidManifest.xml and Android resource/deployment descriptors;
- Gradle wrapper/build configuration required to package and sign an Android application;
- the thinnest possible Android lifecycle, permission, surface/context, and OS document-provider adapter when no supported Rust API can own that contract.

These files must contain declarations or forwarding glue only. They must not contain game rules, rendering policy, UI/game state, world logic, persistence policy, or business logic. Do not describe these platform metadata formats as a second game implementation language.

Prefer Rust-native Android entry points and Rust crates for platform integration when compatible with the supported Android versions and graphics APIs. Any remaining Java/Kotlin adapter must be documented with the exact Android API contract that forces it to exist, and must be kept minimal and replaceable.

## Migration requirements

1. Do not rewrite working Rust systems or duplicate their behavior in another language.
2. For each existing non-Rust source file, classify it as (a) mandatory platform boundary, or (b) migratable application logic.
3. Migrate category (b) to Rust incrementally, with tests and compatibility checks, then remove the obsolete implementation.
4. Keep category (a) as the smallest possible adapter. Move decisions and state ownership into Rust.
5. Do not add a new non-Rust dependency or source file without documenting why Rust cannot satisfy the relevant platform contract.
6. Keep JNI/FFI interfaces narrow, typed, versioned where appropriate, and covered by ABI/symbol checks.
7. Preserve Android storage permissions, document-provider behavior, lifecycle correctness, GL-context thread affinity, world compatibility, and low-memory-device constraints during migration.
8. A task is not complete merely because the Rust code compiles: update the migration checklist and validate the affected Android ABIs and integration tests.

## Current inventory (2026-12-08)

The current repository inventory contains 56 Rust source files and 12 Java source files (119 tracked files total), plus Android manifests/resources and Gradle Kotlin build scripts. The two provider-independent atomic replacement Java files have been migrated to Rust and deleted. The Java files include app entry points, storage/document-provider adapters, a GLES activity, JNI declarations, and Android tests. They must be reviewed individually and classified before deciding which can be deleted or replaced.

Initial classification:
- Clearly migratable: game-facing screen/activity orchestration, HUD/presentation policy, world catalogue policy, save scheduling/policy, rendering policy and resource lifecycle, and testable application logic.
- Likely platform-boundary candidates pending API-by-API review: Android lifecycle callbacks, runtime permission requests, SAF/document-provider calls, Android Surface/EGL/GLES context ownership, and framework-required manifest/resource/build declarations.
- No Java file is to be deleted until its behavior has a tested Rust replacement and Android integration is verified.

## Required next work

1. Audit all remaining 12 Java files and the Android manifest/resources/build scripts. Record each class, each public/native method, each Android API used, and its migration classification.
2. Design a Rust-owned Android application/runtime entry point. Evaluate NativeActivity or a Rust Android app crate against the project's minimum Android API, GLES2 requirements, lifecycle, and storage requirements.
3. Move app navigation, world selection/catalogue logic, save orchestration, HUD, input interpretation, and rendering policy to Rust. Leave only mandatory OS callbacks and data transfer in platform glue.
4. Move GLES shader/program/buffer ownership and draw policy to Rust while respecting the current GL context thread. Keep the platform adapter limited to invoking GLES calls if the selected Rust bindings cannot own context creation.
5. Replace Java-only tests for migrated logic with Rust unit/integration tests; retain Android instrumentation only for OS integration that cannot be tested outside Android.
6. Re-run formatting, Clippy, workspace tests, Android JVM/instrumentation checks, ARMv7 and x86_64 ABI checks, and device smoke tests.

## Definition of done

Rust owns all game and application behavior. Any non-Rust files are strictly required platform declarations or minimal OS adapters, have documented reasons, and contain no duplicated game/application policy. The project has no mod loader and no externally installed gameplay mods.


## Mainline migration checkpoint — Rust world ID validation (2026-12-08)

- [x] Added `crates/engine/src/world_catalogue.rs` with the canonical 1–48 byte ASCII identifier rule and boundary/security regression tests.
- [x] Exposed the validator through `NativeTerrainBridge.nativeIsValidWorldId`; the Android SAF adapter now delegates identifier acceptance to Rust instead of maintaining a Java regular expression.
- [x] Added ARMv7 and x86_64 JNI symbol checks for the new export.
- [ ] Continue migrating catalogue ordering and world-ID creation policy after selecting a Rust-owned entropy source; retain SAF cursor/URI traversal as Android platform glue.
- Validation is pending the push-triggered CI run; no APK or device test is claimed.


## Java source audit — first-pass responsibility map (2026-12-08)

| Java source | Current responsibility | Migration classification |
|---|---|---|
| `MainActivity.java` | Home/drawer views, Android activity lifecycle, SAF folder picker and persisted URI grants; section state already delegates to Rust | Keep lifecycle, picker and URI-grant calls as platform glue; continue moving screen/navigation policy and presentation data to Rust |
| `GlesPreviewActivity.java` | Android surface/activity lifecycle, touch event collection, HUD/inventory/pause views, GLES resource creation/uploads/draw calls, frame callbacks | Mixed file; retain Activity/Surface/GL-thread boundary only, migrate touch interpretation, HUD policy, GPU resource policy and rendering decisions to Rust |
| `NativeTerrainBridge.java` | JNI declarations and Java-side native-session ownership/argument validation | Keep as a minimal JNI boundary; move any policy/state that can live in Rust, avoiding duplicate Java state |
| `StorageAccess.java` | SAF tree URI inspection and directory creation | Platform adapter; keep Android DocumentsContract operations here, move any reusable naming/validation policy to Rust |
| `WorldCatalogue.java` | SAF folder enumeration plus world-ID filtering, sorting and ID creation | Mixed; ID validation now delegates to Rust; move remaining catalogue policy to Rust, retain Cursor/Uri traversal in Java |
| `WorldDocumentStorage.java` | SAF document reads/writes, URI traversal and primitive document operations | Platform adapter; Rust owns validation, generation cleanup and atomic replacement/recovery policy |
| `AtomicDocumentReplacement.java` | Deleted after migration to `crates/world/src/atomic_replace.rs` | Rust owns replacement, recovery, validation ordering and rollback; Java exposes only primitive SAF operations |
| `WorldSaveWorker.java` | Bounded background executor and save completion callback dispatch | Mixed; Android/JNI thread attachment and callback dispatch are boundary concerns, while queue/backpressure/save scheduling policy should move to Rust |
| `WorldPickerActivity.java` | Activity lifecycle, world-list views, async catalogue request and launching a world | Mixed; keep Android UI launch/lifecycle boundary only, move list state and orchestration policy to Rust |
| `TestDocumentsProvider.java` | Debug-only Android DocumentsProvider implementation for SAF integration tests | Test-only platform implementation; retain while SAF integration tests depend on Android framework APIs |
| `WorldCatalogueInstrumentedTest.java` | End-to-end SAF catalogue/provider tests | Android instrumentation boundary; retain for platform integration coverage |
| `WorldDocumentStorageInstrumentedTest.java` | End-to-end SAF storage/provider and system-picker tests | Android instrumentation boundary; retain for platform integration coverage |
| `WorldDocumentStorageLimitsTest.java` | JVM test for decoding Rust-packed size bounds | Narrow JNI-boundary test; keep free of application policy |
| `AtomicDocumentReplacementTest.java` | Deleted after migration | Rust unit tests now cover staging, replacement, recovery, rollback and provider-failure states |

This is a responsibility-level audit, not permission to delete files. Each mixed file must be split incrementally, with Rust behavior wired into the running app and tests passing before the old Java policy is removed.


## Mainline audit follow-up — 2026-12-08

- [x] World ID generation moved from Java UUID logic to `crates/engine/src/world_catalogue.rs`; Android calls the Rust JNI generator and validator.
- [x] Android SAF world-directory construction now delegates world-ID validation to Rust.
- [x] Move logical storage filename validation, generation range checks, file-size bounds, and atomic replacement/recovery decisions into Rust.
- [ ] Move UI state/layout policy and GLES resource/draw policy out of `GlesPreviewActivity.java`; leave only Android API calls and lifecycle/input/surface forwarding.
- [ ] Keep debug DocumentsProvider and Android instrumentation Java only where Android framework test APIs require them.
- The complete current responsibility map and known gaps are recorded in `docs/MAINLINE_AUDIT_2026-12-08.md`.


## World catalogue migration — 2026-12-08

- [x] Rust now filters invalid world directory names, sorts valid IDs, rejects duplicate IDs, and caps provider listings at 4,096 entries.
- [x] Android SAF enumeration passes bounded directory names through the Rust catalogue JNI policy; Java no longer owns catalogue sorting or world-ID validation.
- [x] World-picker refresh work now uses a bounded one-entry queue.


## SAF logical file policy migration — 2026-12-08

- [x] Added a Rust-owned logical filename validator and file-size bounds in `crates/world/src/storage_policy.rs`.
- [x] Android SAF read/write paths now ask Rust whether a logical file name is supported and what byte bounds apply; Java no longer owns generation filename regexes or duplicated payload ceilings.
- [ ] Move legacy chunk directory filename parsing and listing limits into Rust; keep only Cursor/Uri enumeration in Java.


- [x] Legacy chunk filename parsing, coordinate validation/sorting, duplicate detection, and the 1,024-entry cap are now Rust-owned; Android SAF only enumerates documents and forwards bounded candidate names.


## Generation cleanup policy — 2026-12-08

- [x] Rust decides which generation files are obsolete, validates the committed generation, bounds provider listings, and protects the current plus previous generation.
- [x] Android SAF only enumerates candidate documents and executes Rust-approved deletions after the manifest commit point.
- [x] Migrate the atomic replacement state machine into Rust; Java now exposes only SAF lookup, validation, write, rename and delete primitives.
