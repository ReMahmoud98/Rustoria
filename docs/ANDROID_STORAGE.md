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

**Important boundary:** this milestone only establishes and remembers the
user-approved folder structure. World/chunk bytes are not yet read or written
through SAF, and the Rust `WorldStorage` trait is not yet bridged to Android.
The UI explicitly reports this. Do not claim world saving works until the
document read/write adapter, recovery behavior, and physical-device round-trip
test are complete.

## Permission loss and data safety

If the persisted URI grant is revoked, Rustoria asks the user to select the
folder again. It must not delete or relocate existing files and must never
silently fall back to `Android/data`, app-private `/data/user/0`, or another
hidden directory.

## Next implementation steps

1. Implement provider-aware document lookup, stream reads/writes, and chunk
   listing under the selected `Worlds/<world-id>/` folder.
2. Define a crash-safe replacement strategy compatible with SAF providers.
3. Bridge the Android adapter to the Rust `WorldStorage` contract without
   introducing Android APIs into the portable Rust world crate.
4. Test create/save/close/reopen/load on a real ARMv7 Android device and
   verify the files are visible in the shared Internal storage folder.
