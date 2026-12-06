# Rustoria

Rustoria is an independent, clean-room voxel sandbox game for Android, built primarily in Rust. The product direction is a Minecraft-inspired block-building and survival experience with original code, original assets, and a Rust-native mod ecosystem. It is **not** a Minecraft launcher and does not target Minecraft Java, Forge, or compatibility with Minecraft mods.

## Current status

**Early engine prototype — not yet a playable game.** The repository contains Rust voxel-world primitives, versioned world/chunk persistence, chunk streaming and meshing foundations, Android SAF/JNI storage integration, and a GLES2 preview screen. The preview is an engine diagnostic, not gameplay.

The project has now started a dedicated Rust mod-system foundation:
- `rustoria-mod-api`: versioned lifecycle contract for Rust mods.
- `rustoria-mod-manifest`: validated package metadata and safe WASM path rules.
- `rustoria-mod-loader`: deterministic dependency ordering and lifecycle dispatch contracts.

These crates currently provide metadata validation and registry foundations only. The gameplay crate now contains first-pass player movement/collision, DDA block targeting, inventory/hotbar and a local interaction session; the content registry defines namespaced block identities. These are not yet connected to the Android UI/GLES gameplay loop, durable modded-content palette persistence, or a WASM execution runtime. The game is still not a complete playable release. New game functionality is required to be Rust-only; see `docs/RUST_ONLY_POLICY.md` for the staged retirement of legacy Java/Kotlin runtime code.

## Product direction

- Build an original voxel sandbox in Rust; do not copy Minecraft code, assets, branding, or proprietary data.
- Target familiar classic voxel visuals using original pixel-art textures and original models/audio.
- Use a lightweight, sandboxed WASM mod format for portable Rust-authored mods, subject to runtime and ARMv7 validation.
- Keep Android ARMv7 / `armeabi-v7a` a first-class target and budget memory carefully.
- Preserve worlds across upgrades and failed writes.
- Keep the diagnostic GLES preview clearly separate from the eventual gameplay screen.

## Workspace

- `crates/engine` — engine facade and runtime foundations.
- `crates/world` — blocks, chunks, terrain, streaming, and persistence.
- `crates/renderer` — CPU meshing and renderer boundary.
- `crates/mod-api` — Rustoria mod lifecycle/API contract.
- `crates/mod-manifest` — mod package metadata validation.
- `crates/mod-loader` — dependency graph and lifecycle coordinator.
- `crates/gameplay` — first-pass player controller, voxel raycast, inventory, hotbar, and single-player interactions.
- `crates/content-registry` — namespaced built-in/mod block IDs, block definitions, item definitions, and bounded recipe registry.
- `docs/ROADMAP.md` — canonical milestone checklist.
- `docs/RUSTORIA_GAME_ARCHITECTURE.md` — target architecture and technical boundaries.
- `docs/VISUAL_STYLE_AND_ASSET_PIPELINE.md` — original pixel-art direction and ARMv7 rendering constraints.
- `docs/GAMEPLAY_IMPLEMENTATION_BATCH.md` — implementation checklist and known risks.
- `docs/RUST_ONLY_POLICY.md` — mandatory Rust-only application architecture and Android migration order.
- `docs/GAMEPLAY_PARITY_SPEC.md` — target gameplay scope and clean-room visual/content rules.

## Build and test

Install Rust 1.75 or newer, then run:

```sh
cargo fmt --all -- --check
cargo test --workspace
cargo check --workspace
```

Android native builds and debug smoke packaging are handled by GitHub Actions. A successful CI build is not proof of playable gameplay or target-device performance.

## Legal and asset policy

Rustoria must remain an independent project. Create original textures, sounds, names, UI, and game content. Do not bundle Minecraft assets, source, or trademarks in a way that implies affiliation. No project license has been selected yet; until one is added, all rights are reserved by the respective copyright holder(s).
