package dev.rustoria.app;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;

import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;

import java.io.IOException;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;

/** Exercises world-catalogue enumeration and validation through a real DocumentsProvider. */
@RunWith(AndroidJUnit4.class)
public final class WorldCatalogueInstrumentedTest {
    private Context context;
    private Uri treeUri;
    private boolean treeGrantIssued;

    @Before
    public void setUp() throws Exception {
        context = InstrumentationRegistry.getInstrumentation().getContext();
        treeUri = DocumentsContract.buildTreeDocumentUri(
                TestDocumentsProvider.AUTHORITY, TestDocumentsProvider.ROOT_DOCUMENT_ID);
        Context target = InstrumentationRegistry.getInstrumentation().getTargetContext();
        context.grantUriPermission(
                target.getPackageName(),
                treeUri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION
                        | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                        | Intent.FLAG_GRANT_PREFIX_URI_PERMISSION);
        treeGrantIssued = true;
        TestDocumentsProvider.reset(context);
        StorageAccess.prepareRoot(context, treeUri);
    }

    @After
    public void tearDown() {
        if (context == null || !treeGrantIssued) return;
        try {
            TestDocumentsProvider.setDenyAccess(context, false);
        } finally {
            context.revokeUriPermission(
                    treeUri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION
                            | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                            | Intent.FLAG_GRANT_PREFIX_URI_PERMISSION);
            treeGrantIssued = false;
        }
    }

    @Test
    public void catalogueReturnsOnlyValidWorldDirectoriesInStableOrder() throws Exception {
        new WorldDocumentStorage(context, treeUri, "zeta_world");
        new WorldDocumentStorage(context, treeUri, "alpha_world");

        Uri root = DocumentsContract.buildDocumentUriUsingTree(
                treeUri, TestDocumentsProvider.ROOT_DOCUMENT_ID);
        Uri rustoria = findChildDirectory(root, "Rustoria");
        Uri worlds = findChildDirectory(rustoria, "Worlds");
        DocumentsContract.createDocument(
                context.getContentResolver(), worlds,
                DocumentsContract.Document.MIME_TYPE_DIR, "not a valid world ID!");
        DocumentsContract.createDocument(
                context.getContentResolver(), worlds,
                "application/octet-stream", "notes.txt");

        List<String> ids = WorldCatalogue.listWorldIds(context, treeUri);

        assertEquals(Arrays.asList("alpha_world", "zeta_world"), ids);
    }

    private Uri findChildDirectory(Uri parent, String name) throws Exception {
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(parent));
        String[] projection = {
                DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_MIME_TYPE
        };
        try (Cursor cursor = context.getContentResolver().query(
                children, projection, null, null, null)) {
            if (cursor == null) throw new IOException("Test provider returned no children.");
            int idColumn = cursor.getColumnIndexOrThrow(
                    DocumentsContract.Document.COLUMN_DOCUMENT_ID);
            int nameColumn = cursor.getColumnIndexOrThrow(
                    DocumentsContract.Document.COLUMN_DISPLAY_NAME);
            int mimeColumn = cursor.getColumnIndexOrThrow(
                    DocumentsContract.Document.COLUMN_MIME_TYPE);
            while (cursor.moveToNext()) {
                if (name.equals(cursor.getString(nameColumn))
                        && DocumentsContract.Document.MIME_TYPE_DIR.equals(
                                cursor.getString(mimeColumn))) {
                    return DocumentsContract.buildDocumentUriUsingTree(
                            treeUri, cursor.getString(idColumn));
                }
            }
        }
        throw new IOException("Missing test folder: " + name);
    }

    @Test
    public void generatedWorldIdsAreValidAndUniqueAcrossBatch() {
        Set<String> ids = new HashSet<>();
        for (int index = 0; index < 128; index++) {
            String id = WorldCatalogue.newWorldId();
            assertTrue(id.matches("[A-Za-z0-9_-]{1,48}"));
            assertTrue("Generated duplicate world ID: " + id, ids.add(id));
        }
        assertFalse(ids.isEmpty());
    }

    @Test
    public void catalogueRejectsNonPrimaryStorageTree() throws Exception {
        Uri unsupported = DocumentsContract.buildTreeDocumentUri(
                TestDocumentsProvider.AUTHORITY, "primary:Android/data");
        try {
            WorldCatalogue.listWorldIds(context, unsupported);
            fail("Expected unsupported storage tree to be rejected");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().contains("Internal storage"));
        }
    }

    @Test
    public void revokedProviderPermissionFailsClosed() throws Exception {
        new WorldDocumentStorage(context, treeUri, "preserved_world");
        TestDocumentsProvider.setDenyAccess(context, true);
        try {
            WorldCatalogue.listWorldIds(context, treeUri);
            fail("Expected revoked provider access to fail");
        } catch (IOException expected) {
            assertTrue(expected.getMessage().toLowerCase().contains("permission"));
        } finally {
            TestDocumentsProvider.setDenyAccess(context, false);
        }
        assertEquals(Arrays.asList("preserved_world"),
                WorldCatalogue.listWorldIds(context, treeUri));
    }
}
