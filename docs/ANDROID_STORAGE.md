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

**Current implementation boundary:** the Java `WorldDocumentStorage` adapter now locates per-world folders and supports metadata/chunk reads, writes, and chunk listing through SAF. Writes stage a temporary document and attempt a backup/rename replacement. A JNI-backed Rust `WorldStorage` adapter and native save/load diagnostic entry point have now been added. The diagnostic is not yet invoked by the app's real world lifecycle, and there is no complete world lifecycle or physical-device test. The UI must continue to state that world saving is not connected. Do not claim world saving works until the JNI bridge, provider compatibility, recovery behavior, and physical-device round-trip test are complete.

## Permission loss and data safety

If the persisted URI grant is revoked, Rustoria asks the user to select the
folder again. It must not delete or relocate existing files and must never
silently fall back to `Android/data`, app-private `/data/user/0`, or another
hidden directory.

## Next implementation steps

1. Review and test provider-aware document lookup, stream reads/writes, chunk listing, and rename/rollback behavior on Android DocumentsProviders.
2. Bridge the Java adapter to the Rust `WorldStorage` contract through a narrow JNI boundary without introducing Android APIs into the portable Rust world crate.
3. Add fault-injection coverage for interrupted replacement and recoverable `.tmp` / `.bak` documents.
4. Test create/save/close/reopen/load on a real ARMv7 Android device and verify the files are visible in the shared Internal storage folder.
