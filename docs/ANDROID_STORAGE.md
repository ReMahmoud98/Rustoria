# Android world-save location policy

## Required user-visible location

Worlds, backups, exported mods, and user-managed game files must live in the
device's **shared internal storage**, outside app-private data directories and
outside `Android/data`.

The intended layout is:

```text
Internal storage/Rustoria/
  Worlds/
  Mods/
  Backups/
```

## SAF implementation status

The Android prototype now includes a Storage Access Framework (SAF) folder
picker. The user selects the shared Internal storage root; Rustoria requests
persistable read/write permission and creates or reuses the `Rustoria`,
`Worlds`, `Mods`, and `Backups` directories through
`DocumentsContract`. The selected tree URI is stored in app preferences and
the app checks that the permission still exists when its home screen opens.

The bootstrap rejects non-primary storage providers and paths resolving into
`Android/data`. It does not request broad all-files access and does not use
raw filesystem paths.

**Current implementation boundary:** the Java `WorldDocumentStorage` adapter now locates per-world folders and supports metadata/chunk reads, writes, and chunk listing through SAF. Writes stage a temporary document and use backup/rename replacement with rollback on install failure. Reads and writes attempt to restore a `.bak` document when the previous process stopped before installing the staged file. A JNI-backed Rust `WorldStorage` adapter and native save/load diagnostic entry point have been added. The home screen exposes an isolated diagnostic action that writes under `Worlds/jni_storage_check/` and exercises Rust save/load through the selected SAF tree. The user confirmed the isolated diagnostic passed on a physical ARMv7 phone. This diagnostic is not the gameplay world's lifecycle. The provider-independent replacement coordinator now has JVM fault-injection tests for staging failure, stale temporary/backup cleanup failure, original-to-backup rename failure, install failure/null result, rollback failure with later recovery, and idempotent backup recovery. These tests verify transaction ordering against a fake document provider; they do not yet exercise Android's real `DocumentsContract`, provider stream behavior, or URI permission revocation. The UI must continue to state that gameplay world saving is not connected. Do not claim gameplay world saving works until the adapter is connected to world creation/load/autosave and close/reopen tests pass.

## Permission loss and data safety

If the persisted URI grant is revoked, Rustoria asks the user to select the
folder again. It must not delete or relocate existing files and must never
silently fall back to `Android/data`, app-private `/data/user/0`, or another
hidden directory.

## Next implementation steps

1. Review and test provider-aware document lookup, stream reads/writes, chunk listing, and rename/rollback behavior on Android DocumentsProviders.
2. [x] Run the on-screen diagnostic on the target ARMv7 phone; the user confirmed the JNI/SAF save-load round trip passed.
3. [x] Add provider-independent transaction fault-injection tests for interrupted replacement and recoverable `.tmp` / `.bak` documents.\n4. Add Android DocumentsProvider integration tests for real query/create/open/sync/rename/delete behavior and revoked URI permissions.
5. Wire the verified adapter into the gameplay world lifecycle, then test create/save/close/reopen/load on a real ARMv7 Android device and verify files in shared Internal storage.
