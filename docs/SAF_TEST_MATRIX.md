# Android SAF validation matrix

## Scope

This matrix is a preparation checklist, not evidence that a provider or device has passed. The 2026-12-07 CI run 47877318249 passed Rust tests, Android JVM unit tests, and ARMv7/x86_64 ABI checks, but it did not execute the Android DocumentsProvider instrumentation suite. Automated test-provider coverage and real DocumentsUI/provider behavior must be reported separately.

Target baseline: Android 14 on the Samsung Galaxy M13 4G (ARMv7). CI currently uses an Android 15 emulator. The emulator is useful for deterministic instrumentation but cannot replace the target-device/provider checks.

## Automated test-provider cases

| Area | Scenario | Expected result | Current state |
|---|---|---|---|
| URI access | Instrumentation grants read/write tree URI to target package | DocumentsProvider operations are reachable only with the grant | Test setup updated in 2dc07b2, hardened in 896d8c3, and extended to descendant URIs in 06012dc, moved ahead of provider control calls in 0d20464, routed control calls through the granted tree URI in 2a767d4, and reordered teardown before grant revocation in a43d8bf, and guarded teardown with an explicit grant-lifecycle flag in 8d190f3; not yet verified |
| Bootstrap | Root listing and create Rustoria/Worlds | Existing folders reused; no nested Rustoria/Rustoria | Implemented |
| Metadata | Write/read/replace world.rstw v1–v4 | Exact bytes round-trip | Implemented in Java size bounds; Rust performs exact version validation |
| Chunks | Write/read/list negative coordinates; accept legacy 64-high and current 256-high records | Coordinates and bytes remain exact | Implemented in Java size bounds; instrumentation now covers both record sizes but has not yet been executed |
| Atomic replacement | Temp create/write, old-to-backup rename, temp install | Old valid save remains recoverable on injected failure | Partial fault coverage implemented |
| Rollback | Install and rollback failure | Backup remains discoverable; next read attempts recovery | Implemented in test provider |
| Cleanup | Stale temp and backup cleanup failure | Target remains readable; backup is not treated as committed data | Implemented |
| Permission handling | Provider internally denies access | Adapter returns IOException and does not delete saved bytes | Injected denial only |
| Real permission revocation | Revoke the persisted URI grant from Android | Adapter reports actionable permission failure; existing files remain untouched | Not implemented |
| Provider identity | Rename changes document ID | Adapter follows returned URI or re-queries by name | Requires provider-matrix test |
| Resource bounds | Oversized file and over-limit chunk listing | Read/list fails before unbounded allocation | Limits implemented; provider-backed cases pending |
| Malformed listing | Duplicate names, duplicate coordinates, malformed/overflow coordinates | Fail closed; do not select an arbitrary item | Some checks implemented; instrumentation cases pending |

| Generation files | Write/read metadata and negative-coordinate chunk under a positive generation ID | Exact bytes round-trip under generation-scoped names | Instrumentation added; not run |
| Manifest commit | Replace world.manifest after staged files are verified | Manifest is the only committed-generation pointer | JNI diagnostic added; not run |
| Manifest rollback | Inject failed install and failed rollback, then read committed manifest | Previous manifest is restored from backup on next read | Instrumentation added; not run |
| Snapshot integrity | Read back staged metadata/chunks before publishing manifest | Corrupt or missing staged bytes prevent manifest publication | Rust unit coverage added; not run |
| Session lifecycle | Create/edit/save/close/reopen through JNI and SAF | Committed block data and metadata are restored | JNI diagnostic added; not run |

## Real provider/device matrix

Run only after the automated URI-grant fix is verified.

1. Android 14 / Samsung Galaxy M13 4G / internal shared-storage root selected.
2. Android 14 / Samsung Files or My Files picker, selecting the existing Rustoria folder.
3. Android 15 emulator / system DocumentsUI internal-storage provider.
4. Reboot with persisted grant retained; reopen the same world folder.
5. Revoke the grant in Android settings or by test instrumentation; verify graceful failure and re-selection.
6. Low free storage during temp write and during replacement.
7. Provider unavailable or process killed during save.
8. Repeated save/rename cycles, including provider document-ID changes.
9. Confirm visible paths are under Internal storage/Rustoria/Worlds and never Android/data or app-private storage.

For every run, record Android version, device/provider, selected tree scope, grant flags, operation, expected/actual result, and whether original bytes remained recoverable. Do not label the matrix passed from a smoke APK or from the in-memory test provider alone.

## CI blocker being addressed

Run 47123426863 built both Android ABIs and assembled the debug and instrumentation APKs, but SAF instrumentation failed because the target process lacked a URI grant for the test tree. Commit 2dc07b2 explicitly grants read/write access to the target package in setup and revokes it in teardown. No subsequent run has verified this change yet.
