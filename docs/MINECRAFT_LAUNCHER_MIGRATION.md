# Rustoria product direction: standalone Rust voxel game

This file is retained as a historical pointer from the earlier launcher idea. It is not an active implementation plan.

## Confirmed product target

Rustoria is an original voxel sandbox game implemented primarily in Rust. It is inspired by the broad block-building and survival genre, but it is not Minecraft, a Minecraft launcher, or a compatibility layer. The project does not bundle or run Minecraft Java, Forge, or third-party Minecraft content.

## No external mod system

- No ModLoader, mod API, WASM plug-in host, mod manifests, downloadable mods, or mod-management UI.
- All blocks, items, recipes, tools, world rules, survival systems, and gameplay features are built into Rustoria's Rust codebase.
- Android Java is limited to platform integration, lifecycle, SAF, and JNI/GLES boundaries.
- Do not import the retired `crates/mod-api`, `crates/mod-loader`, or `crates/mod-manifest` implementations from historical branches.

## Clean-room and asset boundary

- Do not copy Minecraft source code, proprietary assets, textures, sounds, fonts, names, logos, or branded UI.
- Use original or appropriately licensed art, audio, fonts, UI, and game content.
- Classic voxel readability is a genre reference only, not a request to reproduce protected assets or branding.

## Current implementation status

The repository now contains Rust world/terrain systems, a bounded player simulation, raycasting and block interactions, built-in content and inventory/crafting foundations, survival state, generation-based world/player persistence through Android SAF, JNI gameplay entry points, and a GLES2 preview with a first gameplay HUD.

This is still an early prototype. CI and source-level checks do not prove stable device gameplay, long-session reliability, target-device performance, or complete Minecraft-like feature parity. APK packaging and device release validation remain separate gates.

## Next engineering gates

1. Keep all implementation and fixes on `main`.
2. Complete Rust workspace formatting, tests, Clippy, and ARMv7 native/JNI validation.
3. Finish integrating the gameplay session with world restore, save recovery, and Android lifecycle.
4. Audit GLES resource lifetime, frame pacing, chunk streaming, memory budgets, and touch/UI behavior.
5. Run repeatable performance and save/reload tests on the target ARMv7 device.
6. Expand built-in game content and gameplay only after the persistence and runtime gates are reliable.

No Minecraft compatibility, Forge support, or external mod support is planned or advertised.
