package dev.rustoria.app;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;

import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;

import java.io.IOException;
import java.util.HashSet;
import java.util.Set;

import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;

/** Exercises WorldDocumentStorage through a real Android ContentResolver and DocumentsProvider. */
@RunWith(AndroidJUnit4.class)
public final class WorldDocumentStorageInstrumentedTest {
    private Context context;
    private Uri treeUri;
    private WorldDocumentStorage storage;

    @Before
    public void setUp() throws Exception {
        context = InstrumentationRegistry.getInstrumentation().getTargetContext();
        TestDocumentsProvider.reset(context);
        treeUri = DocumentsContract.buildTreeDocumentUri(
                TestDocumentsProvider.AUTHORITY, TestDocumentsProvider.ROOT_ID);
        storage = new WorldDocumentStorage(context, treeUri, "instrumented_world");
    }

    @After
    public void tearDown() {
        TestDocumentsProvider.setDenyAccess(context, false);
        TestDocumentsProvider.setFailInstall(context, false);
        TestDocumentsProvider.setFailRollback(context, false);
    }

    @Test
    public void metadataAndChunksRoundTripThroughDocumentsContract() throws Exception {
        byte[] firstMetadata = new byte[] {1, 3, 5, 7};
        byte[] secondMetadata = new byte[] {2, 4, 6, 8, 10};
        byte[] chunk = new byte[] {11, 12, 13, 14};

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
    public void failedInstallAndRollbackRecoverPreviousBytesOnNextRead() throws Exception {
        byte[] previous = new byte[] {21, 22, 23};
        storage.writeMetadata(previous);

        TestDocumentsProvider.setFailInstall(context, true);
        TestDocumentsProvider.setFailRollback(context, true);
        try {
            storage.writeMetadata(new byte[] {31, 32, 33});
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
    public void revokedProviderPermissionReturnsAnIoErrorWithoutDeletingData() throws Exception {
        byte[] saved = new byte[] {41, 42, 43};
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
    public void backupWithoutTargetIsRecoveredThroughDocumentsContract() throws Exception {
        byte[] saved = new byte[] {51, 52, 53};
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
    public void staleTemporaryDocumentIsRemovedBeforeNextAtomicWrite() throws Exception {
        Uri worldDirectory = findWorldDirectory();
        Uri parent = DocumentsContract.buildDocumentUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(worldDirectory));
        Uri stale = DocumentsContract.createDocument(
                context.getContentResolver(), parent,
                "application/octet-stream", "world.rstw.tmp");
        assertNotNull(stale);

        storage.writeMetadata(new byte[] {61, 62, 63});

        Set<String> names = listWorldDocumentNames();
        assertTrue(names.contains("world.rstw"));
        assertFalse(names.contains("world.rstw.tmp"));
        assertArrayEquals(new byte[] {61, 62, 63}, storage.readMetadata());
    }

    private Uri findWorldChild(String expectedName) throws Exception {
        Uri worldDirectory = findWorldDirectory();
        Uri worldChildren = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(worldDirectory));
        return findChild(worldChildren, expectedName);
    }

    private Uri findWorldDirectory() throws Exception {
        Uri rootChildren = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, TestDocumentsProvider.ROOT_ID);
        Uri rustoria = findChild(rootChildren, "Rustoria");
        Uri worldsChildren = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(rustoria));
        Uri worldsDirectory = findChild(worldsChildren, "Worlds");
        Uri worldDirectoryChildren = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(worldsDirectory));
        return findChild(worldDirectoryChildren, "instrumented_world");
    }

    private Set<String> listWorldDocumentNames() throws Exception {
        // Resolve the world directory by walking the provider's visible tree.
        Uri rootChildren = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, TestDocumentsProvider.ROOT_ID);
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
