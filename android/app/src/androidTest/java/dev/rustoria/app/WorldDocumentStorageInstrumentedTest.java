package dev.rustoria.app;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ProviderInfo;
import android.database.Cursor;
import android.net.Uri;
import android.os.SystemClock;
import android.provider.DocumentsContract;

import androidx.test.core.app.ActivityScenario;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;
import androidx.test.uiautomator.By;
import androidx.test.uiautomator.UiDevice;
import androidx.test.uiautomator.UiObject2;
import androidx.test.uiautomator.Until;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.util.HashSet;
import java.util.Set;

import org.junit.After;
import org.junit.AfterClass;
import org.junit.Before;
import org.junit.BeforeClass;
import org.junit.Test;
import org.junit.runner.RunWith;

/** Exercises WorldDocumentStorage through a real Android ContentResolver and DocumentsProvider. */
@RunWith(AndroidJUnit4.class)
public final class WorldDocumentStorageInstrumentedTest {
    private static Context context;
    private static Uri treeUri;
    private WorldDocumentStorage storage;

    /**
     * DocumentsUI cold start, the drawer animation and the SAF write can each take tens of
     * seconds on an emulator running without hardware acceleration, so every individual step
     * gets a generous budget while {@link #PICKER_TOTAL_BUDGET_MS} caps the whole interaction.
     */
    private static final long PICKER_STEP_TIMEOUT_MS = 60_000L;
    private static final long PICKER_TOTAL_BUDGET_MS = 180_000L;
    private static final long DRAWER_SWIPE_SETTLE_MS = 10_000L;
    private static final String TEST_ROOT_LABEL = "Test internal storage";

    @BeforeClass
    public static void acquireTreeGrantThroughSystemPicker() throws Exception {
        context = InstrumentationRegistry.getInstrumentation().getTargetContext();
        assertTestProviderIsInstalledAndDiscoverable();
        treeUri = selectTreeThroughMainActivity();
        assertNotNull("DocumentsUI did not return a tree URI", treeUri);
        assertTrue("System picker did not persist read/write access", hasPersistedReadWriteGrant());
    }

    @Before
    public void setUp() throws Exception {
        // Use the instrumentation package that received the system-issued picker grant.
        TestDocumentsProvider.reset(context);
        storage = new WorldDocumentStorage(context, treeUri, "instrumented_world");
    }

    @After
    public void tearDown() {
        if (context != null && treeUri != null) TestDocumentsProvider.reset(context);
    }

    @AfterClass
    public static void releaseTreeGrant() {
        if (context == null || treeUri == null) return;
        try {
            context.getContentResolver().releasePersistableUriPermission(
                    treeUri, Intent.FLAG_GRANT_READ_URI_PERMISSION
                            | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        } catch (RuntimeException ignored) {
            // The revocation test may already have released the persisted grant.
        }
    }

    private static boolean hasPersistedReadWriteGrant() {
        if (context == null || treeUri == null) return false;
        for (android.content.UriPermission permission
                : context.getContentResolver().getPersistedUriPermissions()) {
            if (treeUri.equals(permission.getUri())
                    && permission.isReadPermission() && permission.isWritePermission()) return true;
        }
        return false;
    }

    private static void assertTestProviderIsInstalledAndDiscoverable() {
        PackageManager packageManager = context.getPackageManager();
        ProviderInfo provider = packageManager.resolveContentProvider(
                TestDocumentsProvider.AUTHORITY, PackageManager.GET_META_DATA);
        if (provider == null) {
            throw new AssertionError("The test DocumentsProvider is not registered in the installed "
                    + "androidTest APK (authority=" + TestDocumentsProvider.AUTHORITY + ")");
        }
        if (!context.getPackageName().equals(provider.packageName)) {
            throw new AssertionError("The SAF fixture must be installed in the target app package; "
                    + "provider package=" + provider.packageName
                    + ", target package=" + context.getPackageName());
        }
        if (!provider.exported
                || !"android.permission.MANAGE_DOCUMENTS".equals(provider.readPermission)
                || !"android.permission.MANAGE_DOCUMENTS".equals(provider.writePermission)) {
            throw new AssertionError("The test DocumentsProvider manifest is invalid: exported="
                    + provider.exported + ", readPermission=" + provider.readPermission
                    + ", writePermission=" + provider.writePermission);
        }
        Intent providerIntent = new Intent(DocumentsContract.PROVIDER_INTERFACE);
        boolean discoverable = false;
        for (android.content.pm.ResolveInfo info
                : packageManager.queryIntentContentProviders(providerIntent, 0)) {
            if (info.providerInfo != null
                    && TestDocumentsProvider.AUTHORITY.equals(info.providerInfo.authority)) {
                discoverable = true;
                break;
            }
        }
        if (!discoverable) {
            throw new AssertionError("The test DocumentsProvider is installed but is missing the "
                    + DocumentsContract.PROVIDER_INTERFACE + " discovery intent filter");
        }
    }

    private static String currentWindowHierarchy(UiDevice device) {
        ByteArrayOutputStream output = new ByteArrayOutputStream();
        try {
            device.dumpWindowHierarchy(output);
        } catch (IOException error) {
            byte[] message = ("Unable to dump picker hierarchy: " + error).getBytes(
                    java.nio.charset.StandardCharsets.UTF_8);
            output.write(message, 0, message.length);
        }
        return new String(output.toByteArray(), java.nio.charset.StandardCharsets.UTF_8);
    }

    /** Remaining time before the whole picker interaction must have finished. */
    private static long remainingPickerBudget(long startedAt) {
        long remaining = PICKER_TOTAL_BUDGET_MS - (SystemClock.uptimeMillis() - startedAt);
        if (remaining <= 0) {
            throw new AssertionError("The system picker interaction exceeded its "
                    + PICKER_TOTAL_BUDGET_MS + " ms budget");
        }
        return remaining;
    }

    private static UiObject2 waitForUi(
            UiDevice device,
            androidx.test.uiautomator.BySelector selector,
            long timeoutMs,
            long startedAt) {
        long timeout = Math.min(timeoutMs, remainingPickerBudget(startedAt));
        return device.wait(Until.findObject(selector), timeout);
    }

    /**
     * Reveals the SAF test root in DocumentsUI's navigation drawer. DocumentsUI on the API 35
     * emulator hides the toolbar navigation affordance from UiAutomator, so the drawer is opened
     * with an edge swipe; several gesture lengths and a generous settle time are tried because a
     * slow emulator can drop the first swipe or still be inflating the drawer list.
     */
    private static UiObject2 revealTestRootInDrawer(UiDevice device, long startedAt) {
        int displayWidth = device.getDisplayWidth();
        int displayHeight = device.getDisplayHeight();
        int midY = displayHeight / 2;
        int targetX = Math.max(2, displayWidth * 4 / 5);
        int[] swipeDurations = {35, 25, 60, 45};

        UiObject2 root = waitForUi(device, By.text(TEST_ROOT_LABEL), 3_000L, startedAt);
        for (int attempt = 0; attempt < swipeDurations.length && root == null; attempt++) {
            device.swipe(1, midY, targetX, midY, swipeDurations[attempt]);
            root = waitForUi(
                    device, By.text(TEST_ROOT_LABEL), DRAWER_SWIPE_SETTLE_MS, startedAt);
        }
        if (root == null) {
            root = waitForUi(
                    device, By.textContains(TEST_ROOT_LABEL), DRAWER_SWIPE_SETTLE_MS, startedAt);
        }
        return root;
    }

    /** Tracks which picker step is running so a failure can name the stage it reached. */
    private static final class PickerStage {
        private String name = "launching MainActivity";

        void enter(String name) {
            this.name = name;
        }

        @Override
        public String toString() {
            return name;
        }
    }

    private static AssertionError pickerFailure(
            String message, PickerStage stage, UiDevice device) {
        return new AssertionError(message + "\nPicker stage: " + stage
                + "\nCurrent picker hierarchy:\n" + currentWindowHierarchy(device));
    }

    /**
     * Finds the folder-access confirmation's positive button. DocumentsUI renders a Material
     * dialog whose action label can also appear inside the dialog's body text, and clicking a
     * plain text view is a silent no-op, so only clickable nodes are matched: first by label, then
     * by the platform dialog button id.
     */
    private static UiObject2 waitForAllowButton(UiDevice device, long startedAt) {
        UiObject2 allow = waitForUi(device, By.text("Allow").clickable(true), 15_000L, startedAt);
        if (allow == null) {
            allow = waitForUi(
                    device, By.textContains("Allow").clickable(true), 10_000L, startedAt);
        }
        if (allow == null) {
            allow = waitForUi(
                    device, By.res("android:id/button1").clickable(true), 5_000L, startedAt);
        }
        return allow;
    }

    private static Uri selectTreeThroughMainActivity() throws Exception {
        UiDevice device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
        long startedAt = SystemClock.uptimeMillis();
        PickerStage stage = new PickerStage();
        try (ActivityScenario<MainActivity> ignored = ActivityScenario.launch(MainActivity.class)) {
            stage.enter("opening the Rustoria navigation drawer");
            UiObject2 menu = waitForUi(device, By.text("☰").clickable(true),
                    PICKER_STEP_TIMEOUT_MS, startedAt);
            if (menu == null) {
                throw pickerFailure("Rustoria did not show its navigation menu", stage, device);
            }
            menu.click();

            stage.enter("opening the Storage section");
            UiObject2 storageSection = waitForUi(device, By.text("Storage").clickable(true),
                    PICKER_STEP_TIMEOUT_MS, startedAt);
            if (storageSection == null) {
                throw pickerFailure("Rustoria did not show the Storage navigation item", stage, device);
            }
            storageSection.click();

            stage.enter("waiting for the storage-folder action");
            UiObject2 chooseFolder = waitForUi(
                    device, By.text("Choose storage folder"), PICKER_STEP_TIMEOUT_MS, startedAt);
            if (chooseFolder == null) {
                throw pickerFailure(
                        "Rustoria did not show its storage-folder action", stage, device);
            }
            chooseFolder.click();

            stage.enter("opening the DocumentsUI navigation drawer");
            UiObject2 root = revealTestRootInDrawer(device, startedAt);
            if (root == null) {
                throw pickerFailure("DocumentsUI did not list the SAF test provider root after "
                        + "opening the navigation drawer with an edge swipe", stage, device);
            }

            stage.enter("selecting the SAF test provider root");
            root.click();

            stage.enter("confirming Use this folder");
            UiObject2 useFolder = waitForUi(
                    device, By.text("Use this folder"), PICKER_STEP_TIMEOUT_MS, startedAt);
            if (useFolder == null) {
                throw pickerFailure("DocumentsUI did not expose Use this folder after selecting "
                        + "the SAF test root", stage, device);
            }
            useFolder.click();

            stage.enter("confirming the folder-access dialog");
            UiObject2 allow = waitForAllowButton(device, startedAt);
            if (allow != null) allow.click();

            stage.enter("waiting for Rustoria to persist the selection");
            UiObject2 connected = waitForUi(
                    device,
                    By.textContains("Connected: shared Internal storage"),
                    PICKER_STEP_TIMEOUT_MS,
                    startedAt);
            if (connected == null) {
                throw pickerFailure(
                        "Rustoria did not finish persisting the selected storage folder",
                        stage,
                        device);
            }

            stage.enter("verifying the saved tree URI");
            String savedUri = context.getSharedPreferences("rustoria_storage", Context.MODE_PRIVATE)
                    .getString("tree_uri", null);
            if (savedUri == null) {
                throw pickerFailure("Rustoria did not save the selected tree URI", stage, device);
            }
            Uri selectedTree = Uri.parse(savedUri);
            if (!TestDocumentsProvider.AUTHORITY.equals(selectedTree.getAuthority())) {
                throw pickerFailure("The picker selected a different provider instead of the "
                        + "SAF test root: " + selectedTree.getAuthority(), stage, device);
            }
            // DocumentsUI persists the selected root's document ID as the tree ID,
            // and production accepts only "primary:" or "primary:rustoria".
            stage.enter("verifying the tree document ID");
            String selectedDocumentId = DocumentsContract.getTreeDocumentId(selectedTree);
            if (!TestDocumentsProvider.ROOT_DOCUMENT_ID.equals(selectedDocumentId)) {
                throw pickerFailure("The picker returned tree document ID "
                        + selectedDocumentId + " instead of the fixture root document ID",
                        stage, device);
            }
            return selectedTree;
        }
    }

    @Test
    public void metadataAndChunksRoundTripThroughDocumentsContract() throws Exception {
        byte[] firstMetadata = metadataBytes(1);
        byte[] secondMetadata = metadataBytes(2);
        byte[] chunk = chunkBytes(11);

        storage.writeMetadata(firstMetadata);
        assertArrayEquals(firstMetadata, storage.readMetadata());

        storage.writeMetadata(secondMetadata);
        assertArrayEquals(secondMetadata, storage.readMetadata());

        storage.writeChunk(-12, 34, chunk);
        assertArrayEquals(chunk, storage.readChunk(-12, 34));

        int[] coordinates = storage.listChunkCoordinates();
        assertEquals(2, coordinates.length);
        assertEquals(-12, coordinates[0]);
        assertEquals(34, coordinates[1]);

        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw"));
        assertTrue(names.contains("chunk_-12_34.rstc"));
        assertFalse(names.contains("world.rstw.tmp"));
        assertFalse(names.contains("world.rstw.bak"));
    }

    @Test
    public void metadataLookupRejectsProviderRowsWithoutDocumentIds() throws Exception {
        storage.writeMetadata(metadataBytes(27));
        TestDocumentsProvider.setNullDocumentId(context, true);
        try {
            StorageAccess.prepareRoot(context, treeUri);
            fail("Expected malformed bootstrap document ID to be rejected");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("without a valid document ID"));
        }
        try {
            storage.readMetadata();
            fail("Expected malformed provider document ID to be rejected");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("without a valid document ID"));
        } finally {
            TestDocumentsProvider.setNullDocumentId(context, false);
        }
        assertArrayEquals(metadataBytes(27), storage.readMetadata());
    }

    @Test
    public void metadataReadRejectsTruncatedProviderDocument() throws Exception {
        storage.writeMetadata(metadataBytes(29));
        TestDocumentsProvider.setTruncateMetadataOnRead(context, true);
        try {
            storage.readMetadata();
            fail("Expected truncated metadata document to be rejected");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("truncated"));
        } finally {
            TestDocumentsProvider.setTruncateMetadataOnRead(context, false);
        }
    }

    @Test
    public void replacementDoesNotOverwriteTruncatedExistingTarget() throws Exception {
        storage.writeMetadata(metadataBytes(33));
        TestDocumentsProvider.setTruncateMetadataOnRead(context, true);
        try {
            storage.writeMetadata(metadataBytes(36));
            fail("Expected truncated existing target to block replacement");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("truncated"));
        } finally {
            TestDocumentsProvider.setTruncateMetadataOnRead(context, false);
        }

        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw"));
        assertFalse(names.contains("world.rstw.tmp"));
        assertFalse(names.contains("world.rstw.bak"));
    }

    @Test
    public void recoveryDoesNotPromoteTruncatedBackup() throws Exception {
        storage.writeMetadata(metadataBytes(39));
        Uri target = findWorldChild("world.rstw");
        assertNotNull(DocumentsContract.renameDocument(
                context.getContentResolver(), target, "world.rstw.bak"));

        TestDocumentsProvider.setTruncateMetadataOnRead(context, true);
        try {
            storage.readMetadata();
            fail("Expected truncated backup to be rejected before recovery");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("truncated"));
        } finally {
            TestDocumentsProvider.setTruncateMetadataOnRead(context, false);
        }

        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw.bak"));
        assertFalse(names.contains("world.rstw"));
    }

    @Test
    public void chunkListingRejectsProviderRowsWithoutDisplayNames() throws Exception {
        storage.writeChunk(3, -7, chunkBytes(17));
        TestDocumentsProvider.setNullChunkDisplayName(context, true);
        try {
            storage.listChunkCoordinates();
            fail("Expected malformed provider row to be rejected");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("without a display name"));
        } finally {
            TestDocumentsProvider.setNullChunkDisplayName(context, false);
        }
    }

    @Test
    public void generationScopedFilesAndManifestRoundTripThroughSaf() throws Exception {
        byte[] metadata = metadataBytes(1);
        byte[] chunk = chunkBytes(2);
        byte[] manifest = manifestBytes(11);

        storage.writeGenerationMetadata(12L, metadata);
        storage.writeGenerationChunk(12L, -4, 8, chunk);
        assertArrayEquals(metadata, storage.readGenerationMetadata(12L));
        assertArrayEquals(chunk, storage.readGenerationChunk(12L, -4, 8));

        storage.commitManifest(manifest);
        assertArrayEquals(manifest, storage.readCommittedManifest());

        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("g12_world.rstw"));
        assertTrue(names.contains("g12_chunk_-4_8.rstc"));
        assertTrue(names.contains("world.manifest"));
    }

    @Test
    public void generationCleanupPreservesCommittedAndPreviousGeneration() throws Exception {
        storage.writeGenerationMetadata(1L, metadataBytes(41));
        storage.writeGenerationMetadata(2L, metadataBytes(42));
        storage.writeGenerationMetadata(3L, metadataBytes(43));
        storage.writeGenerationMetadata(4L, metadataBytes(44));
        storage.commitManifest(committedManifestBytes(3L));

        int removed = storage.cleanupObsoleteGenerationFiles();

        assertEquals(2, removed);
        Set<String> names = listWorldDocumentNames();
        assertFalse(names.contains("g1_world.rstw"));
        assertTrue(names.contains("g2_world.rstw"));
        assertTrue(names.contains("g3_world.rstw"));
        assertFalse(names.contains("g4_world.rstw"));
    }

    @Test
    public void failedManifestReplacementRecoversPreviousCommittedManifest() throws Exception {
        byte[] previous = manifestBytes(3);
        byte[] attempted = manifestBytes(9);
        storage.commitManifest(previous);

        TestDocumentsProvider.setFailInstall(context, true);
        TestDocumentsProvider.setFailRollback(context, true);
        try {
            storage.commitManifest(attempted);
            fail("Expected manifest commit replacement to fail");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("replacement"));
        }

        TestDocumentsProvider.setFailInstall(context, false);
        TestDocumentsProvider.setFailRollback(context, false);
        assertArrayEquals(previous, storage.readCommittedManifest());
    }

    @Test
    public void generationScopedStorageRejectsNonPositiveGeneration() throws Exception {
        try {
            storage.writeGenerationMetadata(0L, new byte[] {1});
            fail("Expected generation zero to be rejected");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("positive"));
        }
    }

    @Test
    public void failedInstallAndRollbackRecoverPreviousBytesOnNextRead() throws Exception {
        byte[] previous = metadataBytes(21);
        storage.writeMetadata(previous);

        TestDocumentsProvider.setFailInstall(context, true);
        TestDocumentsProvider.setFailRollback(context, true);
        try {
            storage.writeMetadata(metadataBytes(31));
            fail("Expected injected provider rename failure");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("Save replacement failed"));
        }

        Set<String> interruptedNames = listWorldDocumentNames();
        assertTrue(interruptedNames.contains("world.rstw.bak"));
        assertTrue(interruptedNames.contains("world.rstw.tmp"));
        assertFalse(interruptedNames.contains("world.rstw"));

        TestDocumentsProvider.setFailInstall(context, false);
        TestDocumentsProvider.setFailRollback(context, false);
        assertArrayEquals(previous, storage.readMetadata());

        Set<String> recoveredNames = listWorldDocumentNames();
        assertTrue(recoveredNames.contains("world.rstw"));
        assertFalse(recoveredNames.contains("world.rstw.bak"));
    }

    @Test
    public void readOnlyProviderPreservesExistingSave() throws Exception {
        byte[] previous = metadataBytes(181);
        storage.writeMetadata(previous);
        TestDocumentsProvider.setFailure(context, "test-read-only", true);
        try {
            storage.writeMetadata(metadataBytes(184));
            fail("Expected read-only provider to reject replacement");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("read-only")
                    || expected.getMessage().contains("Could not create"));
        } finally {
            TestDocumentsProvider.setFailure(context, "test-read-only", false);
        }
        assertArrayEquals(previous, storage.readMetadata());
        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw"));
        assertFalse(names.contains("world.rstw.tmp"));
    }

    @Test
    public void stagingCreationFailurePreservesPreviousDocument() throws Exception {
        byte[] previous = metadataBytes(71);
        storage.writeMetadata(previous);
        TestDocumentsProvider.setFailure(context, "test-fail-create", true);
        try {
            storage.writeMetadata(metadataBytes(74));
            fail("Expected temporary document creation failure");
        } catch (IOException expected) {
            assertArrayEquals(previous, storage.readMetadata());
        }
    }

    @Test
    public void stagingWriteFailurePreservesPreviousDocument() throws Exception {
        byte[] previous = metadataBytes(81);
        storage.writeMetadata(previous);
        TestDocumentsProvider.setFailure(context, "test-fail-write", true);
        try {
            storage.writeMetadata(metadataBytes(84));
            fail("Expected temporary document write failure");
        } catch (IOException expected) {
            assertArrayEquals(previous, storage.readMetadata());
        }
    }

    @Test
    public void stagingSyncFailurePreservesPreviousDocument() throws Exception {
        byte[] previous = metadataBytes(191);
        storage.writeMetadata(previous);
        TestDocumentsProvider.setFailure(context, "test-fail-sync", true);
        try {
            storage.writeMetadata(metadataBytes(194));
            fail("Expected temporary-document sync failure");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().toLowerCase().contains("sync"));
        } finally {
            TestDocumentsProvider.setFailure(context, "test-fail-sync", false);
        }

        assertArrayEquals(previous, storage.readMetadata());
        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw"));
        assertFalse(names.contains("world.rstw.tmp"));
        assertFalse(names.contains("world.rstw.bak"));
    }

    @Test
    public void partialCopyBeforeBackupRenameFailurePreservesOriginalAndBackup()
            throws Exception {
        byte[] previous = metadataBytes(131);
        storage.writeMetadata(previous);
        TestDocumentsProvider.setFailure(context, "test-partial-backup-move", true);
        try {
            storage.writeMetadata(metadataBytes(134));
            fail("Expected injected partial backup-copy failure");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("rename")
                    || expected.getMessage().contains("copy"));
        } finally {
            TestDocumentsProvider.setFailure(context, "test-partial-backup-move", false);
        }

        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw"));
        assertTrue(names.contains("world.rstw.bak"));
        assertFalse(names.contains("world.rstw.tmp"));
        assertAmbiguousRecoveryPairRejected();

        try {
            storage.writeMetadata(metadataBytes(137));
            fail("Expected ambiguous target/backup pair to be preserved");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("Both the save file and its recovery backup exist"));
        }
        assertAmbiguousRecoveryPairRejected();
    }

    private void assertAmbiguousRecoveryPairRejected() throws Exception {
        try {
            storage.readMetadata();
            fail("Expected reads to reject an ambiguous target/backup pair");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains(
                    "Both the save file and its recovery backup exist"));
        }
    }

    @Test
    public void failureMovingOriginalToBackupPreservesPreviousDocument() throws Exception {
        byte[] previous = metadataBytes(91);
        storage.writeMetadata(previous);
        TestDocumentsProvider.setFailure(context, "test-fail-backup-move", true);
        try {
            storage.writeMetadata(metadataBytes(94));
            fail("Expected original-to-backup rename failure");
        } catch (IOException expected) {
            assertArrayEquals(previous, storage.readMetadata());
        }
        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw"));
        assertFalse(names.contains("world.rstw.bak"));
        assertFalse(names.contains("world.rstw.tmp"));
    }

    @Test
    public void nullInstallResultRollsBackPreviousDocument() throws Exception {
        byte[] previous = metadataBytes(111);
        storage.writeMetadata(previous);
        TestDocumentsProvider.setFailure(context, "test-null-install", true);

        try {
            storage.writeMetadata(metadataBytes(114));
            fail("Expected null finalization result to fail the replacement");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("finalize")
                    || expected.getMessage().contains("replacement"));
        }

        TestDocumentsProvider.setFailure(context, "test-null-install", false);
        assertArrayEquals(previous, storage.readMetadata());
        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw"));
        assertFalse(names.contains("world.rstw.bak"));
    }

    @Test
    public void backupCleanupFailureMakesTargetAndBackupUnreadableUntilVerified()
            throws Exception {
        byte[] previous = metadataBytes(101);
        byte[] replacement = metadataBytes(104);
        storage.writeMetadata(previous);
        TestDocumentsProvider.setFailure(context, "test-fail-backup-delete", true);

        try {
            storage.writeMetadata(replacement);
            fail("Expected failed backup cleanup to be reported after installation");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("could not confirm removal"));
        }

        // The new target was installed, but the previous backup remains;
        // reads fail closed because provider rename may be copy/delete.
        assertAmbiguousRecoveryPairRejected();
        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw"));
        assertTrue(names.contains("world.rstw.bak"));
    }

    @Test
    public void ambiguousTargetAndBackupArePreservedOnSubsequentWrite() throws Exception {
        byte[] previous = metadataBytes(121);
        byte[] committed = metadataBytes(124);
        storage.writeMetadata(previous);
        TestDocumentsProvider.setFailure(context, "test-fail-backup-delete", true);
        storage.writeMetadata(committed);
        TestDocumentsProvider.setFailure(context, "test-fail-backup-delete", false);

        try {
            storage.writeMetadata(metadataBytes(127));
            fail("Expected ambiguous target/backup pair to be rejected");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("Both the save file and its recovery backup exist"));
        }

        assertArrayEquals(committed, storage.readMetadata());
        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw"));
        assertTrue(names.contains("world.rstw.bak"));
        assertFalse(names.contains("world.rstw.tmp"));
    }

    @Test
    public void generationPlayerSnapshotRoundTripsAndEnforcesSizeBound() throws Exception {
        byte[] player = filledBytes(183, 73);
        storage.writeGenerationPlayer(17L, player);
        assertArrayEquals(player, storage.readGenerationPlayer(17L));
        assertTrue(listWorldDocumentNames().contains("g17_player.rply"));

        byte[] oversized = filledBytes(4_097, 11);
        try {
            storage.writeGenerationPlayer(18L, oversized);
            fail("Expected oversized player snapshot to be rejected");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("size bounds"));
        }
        assertTrue("Rejected payload must not create a generation file",
                !listWorldDocumentNames().contains("g18_player.rply"));
    }

    @Test
    public void generationChunkSupportsStableCodecBoundsWithoutUnboundedFiles() throws Exception {
        byte[] stableChunk = filledBytes(40_000, 29);
        storage.writeGenerationChunk(19L, -8, 5, stableChunk);
        assertArrayEquals(stableChunk, storage.readGenerationChunk(19L, -8, 5));

        byte[] oversized = filledBytes(2 * 1024 * 1024 + 1, 31);
        try {
            storage.writeGenerationChunk(20L, -8, 5, oversized);
            fail("Expected chunk payload above the stable codec limit to be rejected");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("size bounds"));
        }
        assertFalse("Rejected chunk must not create a generation file",
                listWorldDocumentNames().contains("g20_chunk_-8_5.rstc"));
    }

    @Test
    public void providerAccessDenialReturnsAnIoErrorWithoutDeletingData() throws Exception {
        byte[] saved = metadataBytes(41);
        storage.writeMetadata(saved);
        TestDocumentsProvider.setDenyAccess(context, true);

        try {
            storage.readMetadata();
            fail("Expected revoked SAF access to fail");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("Permission")
                    || expected.getMessage().contains("permission"));
        } finally {
            TestDocumentsProvider.setDenyAccess(context, false);
        }

        assertArrayEquals(saved, storage.readMetadata());
    }

    @Test
    public void revokedTreeGrantFailsSafelyAndWorksAfterReselection() throws Exception {
        byte[] saved = metadataBytes(171);
        storage.writeMetadata(saved);
        int persistedFlags = Intent.FLAG_GRANT_READ_URI_PERMISSION
                | Intent.FLAG_GRANT_WRITE_URI_PERMISSION;
        context.getContentResolver().releasePersistableUriPermission(treeUri, persistedFlags);
        try {
            storage.readMetadata();
            fail("Expected released tree permission to block storage access");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().toLowerCase().contains("permission"));
        } finally {
            // Re-select through DocumentsUI so Android, not the test process, issues the grant.
            treeUri = selectTreeThroughMainActivity();
            storage = new WorldDocumentStorage(context, treeUri, "instrumented_world");
        }

        assertTrue("Re-selection did not restore the persisted tree grant", hasPersistedReadWriteGrant());
        assertArrayEquals(saved, storage.readMetadata());
    }

    @Test
    public void backupWithoutTargetIsRecoveredThroughDocumentsContract() throws Exception {
        byte[] saved = metadataBytes(51);
        storage.writeMetadata(saved);

        Uri target = findWorldChild("world.rstw");
        Uri backup = DocumentsContract.renameDocument(
                context.getContentResolver(), target, "world.rstw.bak");
        assertNotNull(backup);

        assertArrayEquals(saved, storage.readMetadata());
        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw"));
        assertFalse(names.contains("world.rstw.bak"));

        // Recovery must remain safe when repeated.
        assertArrayEquals(saved, storage.readMetadata());
    }

    @Test
    public void backupRecoveryRejectsCopyProviderThatLeavesBackupBehind() throws Exception {
        byte[] saved = metadataBytes(151);
        storage.writeMetadata(saved);
        Uri target = findWorldChild("world.rstw");
        assertNotNull(DocumentsContract.renameDocument(
                context.getContentResolver(), target, "world.rstw.bak"));
        TestDocumentsProvider.setFailure(context, "test-copy-backup-recovery", true);

        assertAmbiguousRecoveryPairRejected();
        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw"));
        assertTrue(names.contains("world.rstw.bak"));
        TestDocumentsProvider.setFailure(context, "test-copy-backup-recovery", false);
    }

    @Test
    public void staleTemporaryDocumentIsRemovedBeforeNextAtomicWrite() throws Exception {
        Uri worldDirectory = findWorldDirectory();
        Uri parent = DocumentsContract.buildDocumentUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(worldDirectory));
        Uri stale = DocumentsContract.createDocument(
                context.getContentResolver(), parent,
                "application/octet-stream", "world.rstw.tmp");
        assertNotNull(stale);

        storage.writeMetadata(metadataBytes(61));

        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw"));
        assertFalse(names.contains("world.rstw.tmp"));
        assertArrayEquals(metadataBytes(61), storage.readMetadata());
    }

    private Uri findWorldChild(String expectedName) throws Exception {
        Uri worldDirectory = findWorldDirectory();
        Uri worldChildren = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(worldDirectory));
        return findChild(worldChildren, expectedName);
    }

    private Uri findWorldDirectory() throws Exception {
        Uri rootChildren = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getTreeDocumentId(treeUri));
        Uri rustoria = findChild(rootChildren, "Rustoria");
        Uri worldsChildren = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(rustoria));
        Uri worldsDirectory = findChild(worldsChildren, "Worlds");
        Uri worldDirectoryChildren = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(worldsDirectory));
        return findChild(worldDirectoryChildren, "instrumented_world");
    }

    private Set<String> listWorldDocumentNames() throws Exception {
        Uri rootChildren = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getTreeDocumentId(treeUri));
        Uri rustoria = findChild(rootChildren, "Rustoria");
        Uri worldsChildren = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(rustoria));
        Uri worldsDirectory = findChild(worldsChildren, "Worlds");
        Uri worldDirectoryChildren = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(worldsDirectory));
        Uri worldDirectory = findChild(worldDirectoryChildren, "instrumented_world");
        Uri worldChildren = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(worldDirectory));

        Set<String> names = new HashSet<>();
        try (Cursor cursor = context.getContentResolver().query(
                worldChildren,
                new String[] {DocumentsContract.Document.COLUMN_DISPLAY_NAME},
                null, null, null)) {
            assertNotNull(cursor);
            int nameColumn = cursor.getColumnIndexOrThrow(
                    DocumentsContract.Document.COLUMN_DISPLAY_NAME);
            while (cursor.moveToNext()) names.add(cursor.getString(nameColumn));
        }
        return names;
    }


    private static byte[] filledBytes(int length, int seed) {
        byte[] bytes = new byte[length];
        for (int index = 0; index < bytes.length; index++) {
            bytes[index] = (byte) (seed + index);
        }
        return bytes;
    }

    private static byte[] metadataBytes(int seed) {
        return filledBytes(19, seed);
    }

    private static byte[] chunkBytes(int seed) {
        return filledBytes(18 + 16 * 64 * 16 * 2, seed);
    }

    private static byte[] manifestBytes(int seed) {
        return filledBytes(28 + 8, seed);
    }

    private static byte[] committedManifestBytes(long generation) {
        java.nio.ByteBuffer manifest = java.nio.ByteBuffer.allocate(36)
                .order(java.nio.ByteOrder.LITTLE_ENDIAN);
        manifest.put(new byte[] {'R', 'S', 'T', 'M'});
        manifest.putShort((short) 1);
        manifest.putShort((short) 0);
        manifest.putLong(generation);
        manifest.putLong(0L);
        manifest.putInt(0);
        long digest = 0xcbf29ce484222325L;
        for (int index = 0; index < 28; index++) {
            digest ^= manifest.array()[index] & 0xffL;
            digest *= 0x100000001b3L;
        }
        manifest.putLong(digest);
        return manifest.array();
    }

    private Uri findChild(Uri childrenUri, String expectedName) throws Exception {
        try (Cursor cursor = context.getContentResolver().query(
                childrenUri,
                new String[] {
                        DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                        DocumentsContract.Document.COLUMN_DISPLAY_NAME
                },
                null, null, null)) {
            assertNotNull(cursor);
            int idColumn = cursor.getColumnIndexOrThrow(
                    DocumentsContract.Document.COLUMN_DOCUMENT_ID);
            int nameColumn = cursor.getColumnIndexOrThrow(
                    DocumentsContract.Document.COLUMN_DISPLAY_NAME);
            while (cursor.moveToNext()) {
                if (expectedName.equals(cursor.getString(nameColumn))) {
                    return DocumentsContract.buildDocumentUriUsingTree(
                            treeUri, cursor.getString(idColumn));
                }
            }
        }
        throw new IOException("Missing test document " + expectedName);
    }
}
