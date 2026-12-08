package dev.rustoria.app;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import android.content.Context;
import android.content.Intent;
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
                TestDocumentsProvider.AUTHORITY, TestDocumentsProvider.ROOT_ID);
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

        List<String> ids = WorldCatalogue.listWorldIds(context, treeUri);

        assertEquals(Arrays.asList("alpha_world", "zeta_world"), ids);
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
