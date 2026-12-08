# Android world-save location policy

## Required user-visible location

Worlds, backups, and user-managed game files must live in the
device's **shared internal storage**, outside app-private data directories and
outside `Android/data`.

The intended layout is:

```text
Internal storage/Rustoria/
  Worlds/
  Backups/
```

## SAF implementation status

The Android prototype now includes a Storage Access Framework (SAF) folder
picker. The user selects the shared Internal storage root; Rustoria requests
persistable read/write permission and creates or reuses the `Rustoria`,
`Worlds` and `Backups` directories through
`DocumentsContract`. The selected tree URI is stored in app preferences and
the app checks that the permission still exists when its home screen opens.

The bootstrap rejects non-primary storage providers and paths resolving into
`Android/data`. It does not request broad all-files access and does not use
raw filesystem paths.

**Current implementation boundary:** the Java `WorldDocumentStorage` adapter locates per-world folders and supports legacy metadata/chunk operations plus generation-scoped metadata/chunk files and `world.manifest` through SAF. The Rust JNI adapter implements both legacy `WorldStorage` and generation `GenerationWorldStorage`; Rust `WorldSession` uses the manifest as the save commit point. Current 256-high v2 chunk files are 131,090 bytes; legacy 64-high v1 chunks of 32,786 bytes remain readable and are padded with air above Y=63. Reads and writes attempt to restore a `.bak` document when the previous process stopped before installing the staged file. A JNI-backed Rust storage adapter and generation-snapshot diagnostic entry point have been added. The home screen exposes an isolated diagnostic action that writes under `Worlds/jni_storage_check/` and exercises Rust save/load through the selected SAF tree. The user confirmed the isolated diagnostic passed on a physical ARMv7 phone. The JNI bridge now has a storage-backed native-session constructor: Rust opens a manifest-backed or legacy world, and creates a new in-memory session only when both committed manifest and legacy metadata are absent. A corrupt existing manifest/metadata returns an error instead of being overwritten. The production path now includes a SAF-backed world catalogue that lists valid world-folder IDs, an Android world picker for create/open, and a GLES activity that receives the selected tree URI and world ID. SAF folder resolution plus manifest-first Rust session construction run on a dedicated background executor rather than the GL thread; the resulting NativeTerrainBridge is handed to the renderer and remains the single authoritative session across EGL pause/resume. The renderer requests bounded snapshot saves every 60 seconds and on pause; WorldSaveWorker commits the immutable snapshot off-thread and posts completion back to the GL owner thread. The close path requests a final snapshot, retries up to three final save attempts, and defers native-session destruction until the accepted save ticket has completed. The renderer now routes a left-side pointer to movement and a simultaneous second pointer to Rust-persisted yaw/pitch; a separate jump control sends jump input into the fixed 60 Hz Rust simulation. The first-person camera derives from the authoritative Rust player pose, and terrain streaming follows the player's chunk coordinates. Initial physics is held until the spawn chunk mesh has been uploaded, preventing gravity from advancing in an empty world. Rust formatting/workspace/Clippy/tests, Android JVM unit tests, and ARMv7 + x86_64 native/JNI checks passed on commit `7e3e8f9` in run [48013028200](https://github.com/ReMahmoud98/Rustoria/actions/runs/48013028200); the follow-up cubic camera-scale fix passed in run [48013188815](https://github.com/ReMahmoud98/Rustoria/actions/runs/48013188815). The final-save retry patch passed Rust formatting/workspace/Clippy/tests, Android JVM tests, ARMv7 + x86_64 native builds, and JNI/ELF checks in run [48013320674](https://github.com/ReMahmoud98/Rustoria/actions/runs/48013320674) on commit `3a9d0d0`. APK packaging was skipped. Android DocumentsProvider instrumentation, actual provider behavior, and target ARMv7 gameplay/save/reopen testing remain pending. The Android gameplay surface now includes provisional touch movement/look, block interaction, hotbar, HUD, inventory/crafting and pause UI, plus a background gameplay save path. It remains a prototype: visual assets/lighting, polished UI, terrain-aware spawn-height resolution, full lifecycle recovery, and emulator/device acceptance are still incomplete. The provider-independent replacement coordinator has JVM fault-injection tests for staging failure, stale temporary/backup cleanup failure, original-to-backup rename failure, install failure/null result, rollback failure with later recovery, and idempotent backup recovery. Android instrumentation tests now register a test-only `DocumentsProvider` and exercise `WorldDocumentStorage` through the platform `ContentResolver`/`DocumentsContract` path, including metadata/chunk stream round-trips, replacement rename/delete, interrupted replacement recovery, and simulated permission revocation. A separate `WorldCatalogueInstrumentedTest` covers sorted valid world-folder enumeration, generated world-ID format/uniqueness, rejection of unsupported tree roots, and fail-closed permission revocation. The regular CI path compiles these instrumentation sources without assembling APKs; that compile-only gate passed with the expanded world-catalogue tests in run [48014847429](https://github.com/ReMahmoud98/Rustoria/actions/runs/48014847429), alongside Rust checks and ARMv7/x86_64 native/JNI validation. Executing `connectedDebugAndroidTest` remains an opt-in workflow that packages debug and test APKs and has not been run. These integration tests must pass on the CI emulator before this stage is considered closed; they do not replace testing against the device's actual DocumentsUI provider. Do not claim persistence is fully accepted until the Android provider instrumentation and real-device create/save/pause/close/reopen tests pass.

## Permission loss and data safety

If the persisted URI grant is revoked, Rustoria asks the user to select the
folder again. It must not delete or relocate existing files and must never
silently fall back to `Android/data`, app-private `/data/user/0`, or another
hidden directory.

## Next implementation steps

1. [x] Add Android `DocumentsProvider` instrumentation coverage for lookup, stream reads/writes, chunk listing, rename/rollback, recovery, generation files, and simulated permission revocation.
2. Run those tests on an Android emulator and then on the target device's actual DocumentsUI provider.
3. [x] Run the earlier isolated JNI/SAF save-load diagnostic on the target ARMv7 phone; the user confirmed that legacy round-trip passed.
4. [x] Add provider-independent transaction fault-injection tests for interrupted replacement and recoverable `.tmp` / `.bak` documents.\n5. Validate behavior against the target device's actual storage provider and URI permission revocation.
6. Run the new world catalogue → open/create → renderer → autosave/pause/close/reopen path through emulator DocumentsProvider instrumentation and a real ARMv7 device; verify files in shared Internal storage.


## Mainline integration correction — 2026-12-08

The SAF adapter is now connected to the active Rust gameplay snapshot path through `NativeTerrainBridge` and the bounded `WorldSaveWorker`; older paragraphs above describing this connection as not yet implemented are historical snapshots. The Android instrumentation sources include a generation-player round-trip test, but normal push CI only compiles instrumentation sources. The opt-in `workflow_dispatch` job must run `connectedDebugAndroidTest`, and physical-device provider behavior remains unverified.
