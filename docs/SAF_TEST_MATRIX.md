# Android SAF validation matrix

## Scope

This matrix is a preparation checklist, not evidence that a provider or device has passed. Automated test-provider coverage and real DocumentsUI/provider behavior must be reported separately.

Target baseline: Android 14 on the Samsung Galaxy M13 4G (ARMv7). CI currently uses an Android 15 emulator. The emulator is useful for deterministic instrumentation but cannot replace the target-device/provider checks.

## Automated test-provider cases

| Area | Scenario | Expected result | Current state |
|---|---|---|---|
| URI access | Obtain a real tree grant through ACTION_OPEN_DOCUMENT_TREE, explicitly select the test provider root, then access it as the requesting app | DocumentsProvider operations succeed only after the system picker grants access; persisted grant can be released/revoked safely | Picker-driven harness implemented; source compiles, runtime execution pending |
| Bootstrap | Root listing and create Rustoria/Worlds | Existing folders reused; no nested Rustoria/Rustoria | Implemented |
| Metadata | Write/read/replace world.rstw | Exact bytes round-trip | Implemented |
| Chunks | Write/read/list negative coordinates | Coordinates and bytes remain exact | Implemented |
| Atomic replacement | Temp create/write, old-to-backup rename, temp install | Old valid save remains recoverable on injected failure | Partial fault coverage implemented |
| Rollback | Install and rollback failure | Backup remains discoverable; next read attempts recovery | Implemented in test provider |
| Cleanup | Stale temp and backup cleanup failure | Target remains readable; backup is not treated as committed data | Implemented |
| Permission handling | Provider internally denies access | Adapter returns IOException and does not delete saved bytes | Injected denial only |
| Real permission revocation | Release the persisted URI grant, verify access fails safely, then reselect through DocumentsUI | Adapter reports actionable permission failure; existing files remain untouched and re-selection restores access | Instrumentation case implemented; runtime execution pending |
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

## Previous CI blocker and current harness

Run 47123426863 exposed a URI-grant failure because the test harness did not obtain its tree permission through the system picker. That synthetic-grant approach has been removed. The androidTest-only provider now advertises the `DOCUMENTS_PROVIDER` action while retaining `MANAGE_DOCUMENTS`; the test launches Rustoria's real folder-selection flow, explicitly selects `Test internal storage`, and verifies that the saved tree URI authority belongs to the test provider. The latest source revision compiles in CI, but the picker interaction and persisted-grant behavior have not yet been executed on an emulator.


## Test-harness permission correction (2026-12-04)

The current test provider is a real `DocumentsProvider` protected by `android.permission.MANAGE_DOCUMENTS`. Android's framework enforces that both provider read and write permissions equal `MANAGE_DOCUMENTS` in `DocumentsProvider.attachInfo`; this permission is system-only. The former instrumentation setup synthesized a tree grant directly with `Context.grantUriPermission`, and the test provider lacked the `android.content.action.DOCUMENTS_PROVIDER` intent filter. Both issues have been corrected in the current source: the test manifest advertises the provider root, and the test drives Rustoria's actual `ACTION_OPEN_DOCUMENT_TREE` picker flow. It explicitly opens the roots list, selects `Test internal storage`, confirms `Use this folder`, and verifies the saved URI authority before continuing. The provider remains protected by `MANAGE_DOCUMENTS`; production SAF permissions were not weakened.

The harness uses the target app context that receives Rustoria's picker grant. Its revocation/reselection case releases the persisted grant and repeats the same UI flow. CI has passed Android JVM tests and compilation of the instrumentation Java sources on the current source head. This is still compile-only evidence: no emulator instrumentation or APK packaging has run in this checkpoint.


## Root-discovery regression follow-up (2026-12-04)

The first authorized emulator run built both APKs successfully but stopped before the SAF tests because the named test root was not visible in DocumentsUI. The test provider now marks its cache-backed root as local-only, and the androidTest manifest explicitly enables the provider. The harness performs a package-manager preflight to distinguish a missing provider registration or discovery intent from a picker UI/navigation failure. If the root is still absent, the assertion includes the live picker accessibility hierarchy to make the next failure actionable. These changes are not considered runtime-verified until the manual emulator workflow passes.
