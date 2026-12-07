# Rust-only implementation policy

## Non-negotiable language boundary

Rustoria is to be implemented in Rust. All application-owned behavior belongs in Rust:
- game rules, simulation, physics, collision, world/chunk management and persistence orchestration;
- gameplay state, inventory, items, crafting, entities and content registries;
- compiled-in content catalogues, gameplay rules, inventory, crafting, and progression;
- UI state, navigation, HUD, touch/keyboard/controller input mapping;
- rendering decisions, mesh generation, GPU resource ownership policy and frame scheduling;
- diagnostics, telemetry, configuration and migration logic.

Do not add new Java/Kotlin implementations of game rules, gameplay screens, renderer logic, inventory, world management, save scheduling, external package loading or input interpretation.

## Android platform boundary

Android still requires declarative packaging metadata (Gradle configuration, manifest, resources and signing configuration). Keep these as build/platform metadata, not a second application implementation.

Existing Java/Kotlin code is legacy integration. Replace it incrementally with Rust-owned components and a minimal Android entry point/native bridge. Where Android APIs require an Activity, document picker, lifecycle callback or GLES context, the platform layer may forward the OS event/handle; decisions and state transitions must remain in Rust. Do not delete a working platform adapter until its Rust replacement has equivalent behavior and a migration test.

## Architecture and migration order

1. Make Rust crates authoritative for gameplay and content (in progress).
2. Move HUD/menu models and touch mapping into Rust before connecting platform events.
3. Move world-session lifecycle, save orchestration and SAF coordination into Rust; keep only the minimum OS document-picker and URI operations at the Android boundary.
4. Move the production render loop, camera, mesh upload scheduling and GPU resource bookkeeping to Rust; platform callbacks only provide the GL context/surface lifecycle.
5. Replace Java/Kotlin application screens and navigation with Rust-owned UI/render state.
6. Reduce Android Java/Kotlin source to a minimal entry/OS adapter, then remove it only if the chosen NativeActivity/NDK path supports all required storage and lifecycle behavior.
7. Keep Gradle/manifest/build scripts as declarative packaging infrastructure; they are not gameplay code.

## Quality gates

- No new game feature may be implemented in Java/Kotlin.
- Rust crates must not duplicate state held authoritatively by the Android layer.
- All cross-language handles must have explicit ownership, thread rules, bounds and failure semantics.
- Preserve SAF user data and existing worlds during migration; no destructive rewrite or silent storage-path change.
- ARMv7 support and bounded memory remain mandatory.
- Do not claim the app is fully Rust-only until the legacy Java/Kotlin runtime path is actually removed or reduced to the documented OS entry-point adapter.
