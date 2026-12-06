# Rustoria product pivot: standalone Rust voxel game

This document supersedes the earlier Minecraft Java / Forge launcher migration plan.

## Confirmed product target

Rustoria is an original voxel sandbox game written primarily in Rust, with a Rust-authored mod ecosystem. It is not a Minecraft launcher. The project will not bundle or run Minecraft Java 1.10.2, Forge, or Minecraft mods. The visual target is classic block-based sandbox presentation using original assets and clean-room implementation.

## Compatibility and legal boundary

- Rustoria's game engine, simulation, content registry, renderer and mod host are Rust-first.
- Mods target Rustoria's versioned WASM host API, compiled from Rust source. They are not Forge mods.
- Minecraft source, assets, textures, sounds, branding and proprietary data must not be copied into this repository.
- All game textures, sounds, UI, names and content must be original or appropriately licensed.
- A Rust WASM mod runtime must be validated on Android ARMv7 before it is selected as a shipping dependency.

## Current repository status

The repository has a voxel world/terrain foundation, CPU chunk meshing, Android SAF/JNI storage diagnostics, and a GLES2 preview shell. It is not yet a playable game.

New crates have been introduced:
- `rustoria-mod-api`: initial versioned lifecycle contract.
- `rustoria-mod-manifest`: metadata model and validation rules.
- `rustoria-mod-loader`: dependency ordering and lifecycle dispatch contract.

These are foundations only. TOML parsing, WASM execution, game hooks, content registration, asset loading, gameplay, and an integrated mod manager remain unimplemented.

## Required sequence

Follow `docs/RUSTORIA_GAME_ARCHITECTURE.md` and the canonical `docs/ROADMAP.md`. The immediate gates are:
1. Complete the product/documentation pivot.
2. Build a real single-player loop: player, camera, collision, raycast, mining and block placement.
3. Connect gameplay world sessions to durable SAF persistence.
4. Replace the diagnostic-only preview with a real GLES2 terrain renderer.
5. Prove one Rust-authored WASM mod can register and use one custom block on ARMv7.
6. Expand the mod API, SDK and manager only after the proof succeeds.

Do not advertise Minecraft compatibility or playable gameplay until it actually exists and passes device tests.
