# World persistence and storage adapters

## Logical file layout

A storage backend is bound to one world directory and exposes logical file keys.
The desktop filesystem adapter maps legacy files to:

```text
Worlds/<world-name>/
  world.rstw
  chunks/
    chunk_<x>_<z>.rstc
```

The generation-manifest path uses immutable generation-scoped files:

```text
Worlds/<world-name>/
  g<generation>_world.rstw
  g<generation>_chunk_<x>_<z>.rstc
  world.manifest
```

Android maps the same logical names beneath the user's selected shared
internal-storage tree. Rust does not construct Android paths or use app-private
storage.

## Backend contracts

- `WorldStorage` reads/writes legacy logical files and lists legacy chunk
  coordinates.
- `GenerationWorldStorage` reads and writes immutable generation files and
  atomically publishes the committed manifest.
- Android's `WorldDocumentStorage` implements the SAF operations; the Rust
  JNI adapter implements both traits and keeps world/session decisions in Rust.

## Save/load behavior

- `WorldSession::open` trusts a valid manifest when present. If absent, it
  imports the legacy per-file world. A present but invalid manifest is a hard
  error and never falls back to legacy files.
- `WorldSession::save` captures a complete bounded snapshot, stages
  generation-scoped metadata/chunks, reads them back and verifies their
  digests, then publishes the manifest as the commit point.
- The previous committed generation is retained. Orphaned staging files are
  not authoritative and must not be deleted until a separate safe garbage
  collector exists.
- Player state, view orientation, inventory, world rules, and loaded chunks
  are persisted together in the metadata/snapshot formats.
- Legacy 64-high chunk records remain readable and migrate to the current
  256-high codec when they are next saved.

## Current guarantees and remaining work

The Rust filesystem adapter, manifest transaction coordinator, Rust session
open/save logic, JNI-backed Android storage adapter, and Java SAF
generation-scoped operations are implemented. The native save queue captures
immutable snapshots and acknowledges only matching completed tickets. The
Java `WorldSaveWorker` provides a bounded background commit worker.

The Android app has not yet connected the production world catalogue,
create/open/resume flow, native session lifetime, pause/close completion
marshalling, and background save worker into a playable gameplay activity.
The SAF emulator/provider matrix and real target-device failure/recovery tests
remain acceptance work. The existing home-screen SAF diagnostics are not a
substitute for gameplay lifecycle integration.

Per-file legacy atomic replacement remains for compatibility; do not delete
that path or rewrite old saves in place during open.
