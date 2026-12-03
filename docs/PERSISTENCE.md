# World persistence and storage adapters

## Logical file layout

A storage backend is bound to one world directory and exposes logical file keys.
The desktop filesystem adapter maps them to:

```text
Worlds/<world-name>/
  world.rstw
  chunks/
    chunk_<x>_<z>.rstc
```

The Android implementation must map the same logical keys beneath the world
folder selected by the user in shared internal storage. The Rust world crate
does not construct Android paths, access app-private storage, or assume direct
filesystem access.

## Backend contract

`WorldStorage` exposes three operations:

- `read(WorldFile)` returns the complete file or `None` when it does not exist.
- `write_atomic(WorldFile, bytes)` replaces one logical file atomically.
- `list_chunks()` returns chunk coordinates available in the world folder.

The backend is responsible for preserving the previous complete file when an
atomic write fails. A SAF backend must use a temporary document and a provider-
compatible replacement/recovery strategy. It must not silently fall back to
`Android/data` or app-private storage.

## Save/load behavior

- `save_metadata` writes the versioned seed and terrain settings.
- `save_chunk` snapshots one chunk, writes its encoded bytes, then acknowledges
  the exact snapshot revision only after a successful write.
- `save_dirty_chunks` writes only chunks whose revisions are dirty.
- `save_world` writes metadata and all currently loaded chunks.
- `load_world` validates metadata, enumerates chunk coordinates, validates
  each chunk record, and reconstructs a clean in-memory world.
- Missing metadata/chunks, malformed records, storage errors, duplicate chunk
  coordinates, and path-to-record coordinate mismatches are returned as errors.

A failed chunk write does not mark that chunk saved. The filesystem adapter
writes to a unique temporary file, flushes it, syncs it, renames it over the
destination, and syncs the containing directory on Unix.

## Current guarantees and remaining work

The generic orchestration and a desktop/test filesystem adapter are implemented.
The filesystem adapter is not compiled for Android. Its root is supplied by the
caller; it does not select a default save location.

Per-file atomic replacement is implemented for the desktop adapter. A sequence
of multiple chunk writes is not a whole-world transaction: a crash between
writes can leave a mixture of old and new valid chunk snapshots. A journal or
generation manifest is still needed for whole-world crash recovery.

The persisted folder permission and world-folder picker are implemented, and a Java SAF document adapter now supports per-world metadata/chunk reads, writes, and listing. A JNI-backed Rust `WorldStorage` implementation and native round-trip diagnostic have been added. The home screen exposes the isolated diagnostic under `Worlds/jni_storage_check/`; gameplay world creation/autosave does not invoke it yet. The isolated JNI/SAF round-trip passed on the user's physical ARMv7 phone. Gameplay lifecycle wiring, whole-world recovery, player-state persistence, autosave scheduling, and create/save/close/reopen testing remain outstanding. Autosave scheduling, player-state persistence, whole-world transaction/recovery, provider fault-injection, and real Android device testing remain outstanding. See `docs/ANDROID_STORAGE.md` for the required shared internal-storage policy.

## Manifest codec groundwork

A versioned RSTM manifest codec now exists as additive groundwork. It records a non-zero generation, metadata digest, sorted chunk coordinates, and per-chunk digests, with a bounded entry count and record digest. It is not yet read or written by WorldStorage, and the Android adapter still uses legacy fixed chunk names. A real transaction still requires generation-scoped staging, validation, a single atomic manifest commit point, retention of the previous generation, startup recovery, and delayed garbage collection. See docs/WORLD_MANIFEST.md.
