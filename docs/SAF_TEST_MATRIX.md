# Android SAF validation matrix

## Scope

This matrix is a preparation checklist, not evidence that a provider or device has passed. Automated test-provider coverage and real DocumentsUI/provider behavior must be reported separately.

Target baseline: Android 14 on the Samsung Galaxy M13 4G (ARMv7). CI currently uses an Android 15 emulator. The emulator is useful for deterministic instrumentation but cannot replace the target-device/provider checks.

## Automated test-provider cases

| Area | Scenario | Expected result | Current state |
|---|---|---|---|
| URI access | Obtain a real tree grant through ACTION_OPEN_DOCUMENT_TREE, then access the provider as the requesting app | DocumentsProvider operations succeed only after the system picker grants access; persisted grant can be released/revoked safely | Current direct grant setup is invalid as a picker simulation; system-picker instrumentation still required |
| Bootstrap | Root listing and create Rustoria/Worlds | Existing folders reused; no nested Rustoria/Rustoria | Implemented |
| Metadata | Write/read/replace world.rstw | Exact bytes round-trip | Implemented |
| Chunks | Write/read/list negative coordinates | Coordinates and bytes remain exact | Implemented |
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


## Test-harness permission correction (2026-12-04)

The current test provider is a real `DocumentsProvider` protected by `android.permission.MANAGE_DOCUMENTS`. Android's framework enforces that both provider read and write permissions equal `MANAGE_DOCUMENTS` in `DocumentsProvider.attachInfo`; this permission is system-only. The current instrumentation setup attempts to synthesize a tree grant directly from the test process with `Context.grantUriPermission`, rather than obtaining the grant from the system DocumentsUI picker. The test provider also has `queryRoots()` implemented but its test manifest does not register the `android.content.action.DOCUMENTS_PROVIDER` intent filter, so DocumentsUI cannot discover it as a selectable root.

Do not weaken the production SAF permission model or remove `MANAGE_DOCUMENTS` from the test provider. Replace the synthetic grant setup with a test-only picker flow: register the provider as a DocumentsProvider root, launch `ACTION_OPEN_DOCUMENT_TREE` with the test root as the initial URI, select/confirm the folder through DocumentsUI, persist the returned read/write grant in the requesting test package, and run storage operations using that same package context. The existing grant/revoke test must use the real persisted-grant lifecycle instead of manually calling `grantUriPermission` from the test process.

This is a source-level diagnosis only. No emulator instrumentation or APK packaging was run during this checkpoint; the picker flow remains unverified until the separately authorized diagnostic workflow is run.
