# Rustoria ordered execution plan

This is the active task sequence for the project. Work moves top-to-bottom within
a phase. A task is marked **Done** only after code, automated checks, and any
required target-device verification are complete. Documentation alone never
counts as implementation.

## Non-negotiable project constraints

- Independent Rust-first project; do not modify Starling or NovaCraft.
- ARMv7 / `armeabi-v7a` is the minimum Android target.
- User worlds and managed files belong under the user's selected
  `Internal storage/Rustoria/` shared-storage folder.
- Never silently use `Android/data` or app-private `/data/user/0` for world
  saves.
- Android 10+ storage access must use SAF and retain the user's granted folder
  permission.
- No Minecraft proprietary code/assets, Java runtime, Forge, or Java JAR mods.
- Reuse third-party code only after license and compatibility review.

## Current milestone snapshot

| Area | Status | Evidence / remaining boundary |
| --- | --- | --- |
| Rust workspace and CI | Done | Workspace, fmt, check, Clippy, and tests pass |
| Chunk/world core | Done (baseline) | Coordinate handling, revisions, edits, streaming, terrain |
| Versioned metadata and chunk codecs | Done (baseline) | Strict in-memory binary codecs |
| Save/load orchestration | Done (baseline) | Metadata/chunk save, dirty chunk saves, world load |
| Desktop filesystem adapter | Done (baseline) | Atomic temp-file replacement and filesystem tests |
| Android shared-storage integration | Not started | SAF picker, persisted URI grants, SAF adapter, device test |
| Whole-world crash recovery | Not started | Multi-file journal/manifest and recovery tests |
| ARMv7 Android build | Not started | NDK target and packaged 32-bit library proof |
| Renderer and playable game | Not started | No selected backend, first frame, or gameplay loop yet |

Latest persistence code verification: commit `3a7fcb2`, CI run `47060651632`,
passed formatting, workspace checks, Clippy, and tests (63 world tests). The
subsequent commits only update planning and README documentation. Any later
code commit must receive its own green CI run before being marked verified.

## Ordered phases and acceptance gates

| Order | Phase | Tasks | Exit criteria | Status |
| ---: | --- | --- | --- | --- |
| 0 | Build foundation | Pin toolchain; document Rust MSRV; dependency/license audit; contribution rules; versioning policy | Reproducible CI, license inventory, documented build commands | In progress |
| 1 | ARMv7 feasibility | Install/configure Android NDK target; build minimal `armv7-linux-androideabi` library; verify ELF ABI and APK packaging | Installable 32-bit test APK loads the native library on a real ARMv7 device | Not started |
| 2 | Android storage | SAF folder picker; create/select `Rustoria/Worlds`; persist URI grant; implement Android `WorldStorage`; handle revoked permissions | Real device creates, saves, closes, and reloads a world in shared internal storage; no `Android/data` fallback | Not started |
| 3 | Persistence safety | World manifest/journal; recover interrupted saves; player state format; autosave scheduler; format migrations | Fault-injection tests recover the last complete world after interrupted writes; player state round-trips | In progress |
| 4 | Renderer proof | Compare GLES 2/3; test shader/compiler support; select backend only after ARMv7 smoke test; clear screen and triangle | Stable first frame on target phone; pause/resume and context recreation tested | Not started |
| 5 | Voxel rendering | Face visibility rules; chunk meshing; mesh invalidation queue; upload budget; batching; frustum culling | Correct visible terrain, bounded frame work, measured draw calls and frame time | Not started |
| 6 | Streaming and memory | Worker pool; generation dispatch/commit; frame-time budgets; resident tracking; total memory budget; eviction; save-before-evict | Stress tests show bounded queues/memory and no dirty-data loss while moving | In progress |
| 7 | Terrain | ARMv7 generation benchmarks; caves; biomes; structures; deterministic reload tests | Terrain features deterministic and within measured CPU/memory budgets | In progress |
| 8 | Player and gameplay | Player state; camera; movement; collision; gravity; targeting; block interaction; hotbar | A player can enter, move through, edit, save, and reload a world | Not started |
| 9 | Modding | Data-driven content first; manifest; namespaced IDs; dependency/load-order validation; sandbox limits; compatibility version | Sample content mod loads safely with clear conflict/error reporting | Not started |
| 10 | UI, audio, accessibility | Main menu; world list/create; settings; touch controls; audio; Arabic/English; RTL | Complete navigable interface tested on target display and touch input | Not started |
| 11 | Quality and release | ARMv7 profiling; long-session/thermal tests; crash diagnostics; APK size/startup; compatibility matrix; release signing | Release checklist passes on physical target device and known limitations are published | Not started |

## Detailed next actions

The immediate next sequence is deliberately narrow and follows the phase dependencies:

1. Keep CI green after every code change (the current persistence implementation
   has passed; documentation-only updates also run the same CI workflow).
2. Configure the Android NDK Rust target and build a minimal ARMv7 shared library.
3. Add the smallest Android application shell needed to package and load that
   library, then verify it on the target phone.
4. Implement the SAF folder picker, persisted URI grant, and Android
   `WorldStorage` adapter using the already-tested logical file contract.
5. Add a world manifest/journal and fault-injection recovery tests before claiming
   whole-world crash safety.
6. Add player-state serialization when the player model exists, then add autosave
   scheduling after save/load/recovery semantics are stable.
7. Begin renderer backend selection only after the ARMv7 native-library and
   Android lifecycle gates pass.

## Change-control rules

- One focused implementation milestone per change set.
- Read the current `main` state before editing; never work from stale file contents.
- Run CI after every code change and fix failures before proceeding.
- Update this plan and `docs/ROADMAP.md` in the same milestone.
- Do not mark Android, ARMv7, performance, renderer, or gameplay tasks complete
  based on desktop CI alone.
- Record benchmark hardware, ABI, Android version, settings, and raw measurements.
- If a task is blocked, write the blocker and its dependency here instead of
  silently skipping it.
