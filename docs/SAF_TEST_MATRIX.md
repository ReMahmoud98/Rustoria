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


## Fixture identity and fault-injection correction (2026-12-04)

The unique root ID introduced for DocumentsUI visibility was also being returned
as the root's document ID. The system picker stores that document ID as the tree
ID, and `WorldDocumentStorage`/`StorageAccess` only accept the platform
internal-storage tree (`primary:`) or `primary:rustoria`, so every instrumentation
case failed during folder selection before reaching its assertions. The fixture
now keeps `rustoria-test-root` as the display root ID while exposing `primary:`
as the root document ID, so the selected tree matches the production SAF policy
without loosening it.

Provider fault injection was also hard-coded to the legacy `world.rstw` name, so
injected install/rollback/backup failures never fired for `world.manifest`
replacement. The injection points now key off the staged temporary (`*.tmp`) and
recovery backup (`*.bak`) naming rules, which the production replacement
coordinator uses for every logical world file.

Source compiles with `:android:app:testDebugUnitTest`,
`:android:app:compileDebugAndroidTestJavaWithJavac` and `:android:app:assembleDebug`.
Instrumentation execution remains unverified: this checkpoint had no emulator or KVM available.


## Critical review of the fixture identity fix (2026-12-04)

### Why the root/document split is the correct fix

`DocumentsContract.Root.COLUMN_ROOT_ID` only identifies a root in `queryRoots`
(the drawer entry). The tree URI returned by `ACTION_OPEN_DOCUMENT_TREE` is built
from the root's `COLUMN_DOCUMENT_ID`, and `DocumentsContract.getTreeDocumentId()`
returns exactly that value. Production accepts only `primary:` or
`primary:rustoria`, so a unique `rustoria-test-root` document ID can never pass
validation, while a fixture that exposes `primary:` as the document ID and keeps
`rustoria-test-root` as the root ID satisfies both constraints. Reverting either
half reintroduces the picker failure (document ID) or hides the fixture (root ID).

Framework behavior was checked against AOSP `android15-release`:

- `DocumentsProvider.attachInfo` throws unless exported, `grantUriPermissions`,
  and read/write permission all equal `MANAGE_DOCUMENTS`.
- `<provider android:permission>` populates both `readPermission` and
  `writePermission`, so the androidTest manifest is valid and the harness's
  `ProviderInfo` assertion is accurate.
- `ContentResolver.call(Uri, …)` reduces to the authority, and AMS
  `checkContentProviderPermission` admits a caller that holds any grant for that
  authority (`UriGrantsManagerService.checkAuthorityGrants`). The fixture's
  `ContentResolver.call` control channel therefore works without the test app
  holding `MANAGE_DOCUMENTS` — but only while the persisted picker grant exists.
  `@BeforeClass` acquires the grant before any control call; keep that order.

The harness now also asserts the picker's tree document ID, not just the
authority, and derives its root child listing from the granted tree URI instead
of the fixture constant. A picker that returns a different provider or a nested
tree fails with an explicit message.

### Remaining gap

Production validates the tree document ID but not the provider authority, which
is exactly what lets a test authority stand in for external storage. Instrumented
runs therefore do not prove that a third-party provider mimicking `primary:` is
rejected. Adding an authority check is a production policy change and is not done
here.


## Instrumentation runbook (emulator or phone)

These tests drive the real system picker with UiAutomator, so the device must be
unlocked, animations disabled, and able to display the DocumentsUI roots drawer.
The SAF cases do not need a native engine: `MainActivity` catches `LinkageError`
when `librustoria_engine.so` is absent, so a debug APK without `jniLibs` is enough.

### Emulator, API 35 x86_64 (preferred)

Requires JDK 17, `platforms;android-35`, `build-tools;35.0.0`, `platform-tools`,
the `emulator` package, and an API 35 x86_64 system image. KVM makes this fast;
without `/dev/kvm` the emulator must run with `-accel off` (slow, sometimes
flaky).

```bash
export JAVA_HOME="$HOME/tools/jdk-17.0.21.1+2"
export PATH="$JAVA_HOME/bin:$HOME/tools/gradle-8.9/bin:$PATH"
export ANDROID_HOME="$HOME/android-sdk"
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$ANDROID_HOME/cmdline-tools/latest/bin:$PATH"
printf 'sdk.dir=%s\n' "$ANDROID_HOME" > local.properties

sdkmanager "emulator" "system-images;android-35;google_apis;x86_64"
avdmanager create avd -n saf-api35 \
  -k "system-images;android-35;google_apis;x86_64" -d pixel_2 --force
emulator -avd saf-api35 -no-snapshot -no-boot-anim -gpu swiftshader_indirect &
# Add -accel off when /dev/kvm is unavailable.

adb wait-for-device
until [ "$(adb shell getprop sys.boot_completed | tr -d '\r')" = "1" ]; do sleep 2; done
adb shell settings put global window_animation_scale 0
adb shell settings put global transition_animation_scale 0
adb shell settings put global animator_duration_scale 0
adb shell svc power stayon true
adb shell input keyevent 82

gradle --no-daemon :android:app:connectedDebugAndroidTest
```

Results land in `android/app/build/reports/androidTests/connected/` and
`android/app/build/outputs/androidTest-results/connected/`. To rerun one class:

```bash
adb shell am instrument -w \
  -e class dev.rustoria.app.WorldDocumentStorageInstrumentedTest \
  dev.rustoria.app.test/androidx.test.runner.AndroidJUnitRunner
```

### Physical phone (Android 14 target baseline)

The phone must allow USB debugging, and the system Files picker must be the
provider chooser. Install both APKs and run the same Gradle task:

```bash
adb devices
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
adb install -r android/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
gradle --no-daemon :android:app:connectedDebugAndroidTest
```

Expected picker interactions: the drawer must show `Test internal storage`, the
confirmation button must read `Use this folder`, and an `Allow` dialog may appear.
The drawer is opened with an edge swipe because the API 35 toolbar navigation
control is not exposed to UiAutomator; an OEM picker may need a different
gesture. On failure the assertion prints the live window hierarchy — record it
together with Android version, provider, and selected tree. Clear stale app state
between failing runs with `adb shell pm clear dev.rustoria.app` (this also drops
the persisted tree grant).

### CI without KVM

The manual `android-armv7` workflow (`workflow_dispatch`) already assembles the
multi-ABI debug APK and runs `connectedDebugAndroidTest` on API 35 x86_64 with
`ANDROID_I_WANT_MY_TCG=yes` when KVM is unavailable. Use it as the reference run
when no local KVM device is available; treat TCG results as evidence only after
the log shows the full picker flow, not just a green job.
