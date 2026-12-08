# Rustoria

Rustoria is an independent, clean-room voxel sandbox game for Android, built primarily in Rust. It targets the broad block-building and survival genre with original code, original content, and an ARMv7-first engineering budget. It is a standalone game, not a Minecraft launcher or compatibility layer.

## Current status

**Early playable gameplay prototype — not release-ready.** The Rust workspace now includes deterministic voxel terrain, chunk streaming and meshing, player movement and collision, DDA block targeting, block breaking/placement, built-in item and recipe registries, inventory/crafting/survival foundations, and generation-based world/player persistence. Android includes a SAF-backed world catalogue, JNI gameplay entry points, a GLES2 renderer, touch controls, a first HUD/hotbar/inventory/pause interface, target-block outline, and background world-save commits.

The prototype is not feature-complete and has not yet passed target-device acceptance. Current known limits include a 27-slot active content inventory (legacy overflow slots remain preserved in world metadata), a 96-resident-chunk runtime restore budget (larger-world disk paging is not implemented), limited built-in content, no LAN multiplayer, and incomplete Android lifecycle/GLES fault testing. CI success is not a substitute for measuring real gameplay, frame-time percentiles, memory/PSS, and save/reload reliability on ARMv7 hardware.

## Product rules

- Rust is the only implementation language for the game: world data, generation, simulation, gameplay rules, content, inventory/crafting, save policy, game UI, input interpretation, renderer, and GPU policy belong in Rust.
- Non-Rust code is permitted only for Android platform integration and build configuration. The current Java GLES activity still contains game UI and rendering code; this is a known migration gap, not a completed Rust-only architecture.
- Follow `docs/RUST_ONLY_ARCHITECTURE.md` for the audited Java boundary and ordered migration gates.
- All gameplay and content are built into Rustoria. There is no external ModLoader, mod API, mod manifest runtime, plug-in host, or downloadable mod installation.
- Do not bundle Minecraft/Forge code, proprietary assets, names, logos, or branding. Use original or properly licensed code and assets.
- Preserve user worlds across upgrades, permission failures, interrupted writes, and recovery.
- Keep ARMv7 / `armeabi-v7a` a first-class target and bound memory, queues, and worker counts.

## Workspace

- `crates/world` — block/chunk primitives, terrain, metadata, manifests, and persistence.
- `crates/renderer` — CPU mesh generation and renderer-facing data.
- `crates/gameplay` — player simulation, targeting, inventory, crafting, survival, and session save state.
- `crates/content-registry` — stable built-in block/item identities, materials, recipes, and inventory encoding.
- `crates/engine` — runtime scheduling, streaming, native session ownership, JNI, and Android storage bridge.
- `android/app` — SAF, world catalogue, JNI bridge, GLES2 rendering, and the early gameplay interface.
- `docs/MAINLINE_AUDIT_2026-12-08.md` — current integration audit, validation state, and known constraints.
- `docs/ENGINE_WORKLIST.md` — main-only engineering worklist and acceptance gates.
- `docs/RUST_ONLY_ARCHITECTURE.md` — binding Rust-only game rule, current Android-language audit, and migration plan.
- `docs/ROADMAP.md` — longer-term milestone checklist.

## Build and test

Install a stable Rust toolchain, then run:

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

GitHub Actions validates Rust, Android JVM/instrumentation sources, and native Android ABIs. APK packaging remains a separate gate and is not part of the current integration checks unless explicitly enabled. A successful source/CI check does not prove device stability or performance.

## License

No project license has been selected yet. Until one is added, all rights are reserved by the respective copyright holder(s).
