# Android world-save location policy

## Required user-visible location

Worlds, backups, exported mods, and user-managed game files must live in the
device's **shared internal storage**, outside the app-private data directories
and outside `Android/data`.

The intended default folder name is:

```text
Internal storage/Rustoria/
  Worlds/
  Mods/
  Backups/
```

On many Android devices, the shared-storage path is represented as
`/storage/emulated/0/Rustoria/`. This is a logical target location, not a
promise that the app can freely open that path on every Android release.

## Android 10+ scoped-storage handling

The Android layer must use the Storage Access Framework (SAF) directory
selection flow where required, let the user select or create the `Rustoria`
folder in shared internal storage, and persist the granted URI permission.
Rustoria must then perform reads and writes through the selected document-tree
URI rather than assuming unrestricted filesystem access.

The app must not silently redirect worlds into `Android/data`, app-private
`/data/user/0/... `, or another hidden app-specific directory when access is
unavailable. If the folder permission is missing or revoked, show a clear
reconnect/select-folder action and preserve existing world data.

## Separation of responsibilities

The Rust world crate owns portable metadata and chunk byte codecs only. It
must not hardcode Android paths or depend on Android storage APIs. The Android
integration layer will own SAF permission handling and expose a storage
interface to the game. Desktop and test environments may provide their own
storage adapters without changing the world format.

## Current implementation status

The Rust world crate now has a backend-neutral `WorldStorage` contract,
revision-aware save/load orchestration, and a desktop/test filesystem adapter.
The desktop adapter is deliberately excluded from Android builds.

The Android SAF adapter is still not implemented. The remaining Android work
includes the shared-folder picker, persisted URI grants, mapping logical world
files through document-tree operations, provider-compatible atomic replacement,
and real device verification. The Rust save orchestration is ready to consume
that adapter, but this does not yet mean the Android app writes world data.
