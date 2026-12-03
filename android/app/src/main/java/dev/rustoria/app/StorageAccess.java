package dev.rustoria.app;

import android.content.ContentResolver;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;

import java.io.IOException;
import java.util.Locale;

/**
 * SAF-only bootstrap for Rustoria's user-visible shared-storage directory.
 *
 * The user selects the shared internal-storage root. Rustoria then creates
 * Rustoria/{Worlds,Mods,Backups} beneath that root. No filesystem paths,
 * Android/data, or app-private save directories are used.
 */
final class StorageAccess {
    private static final String MIME_DIRECTORY = DocumentsContract.Document.MIME_TYPE_DIR;
    private static final String ROOT_NAME = "Rustoria";

    private StorageAccess() { }

    static void prepareRoot(Context context, Uri treeUri) throws IOException {
        String treeId = DocumentsContract.getTreeDocumentId(treeUri);
        String normalized = treeId.toLowerCase(Locale.ROOT);

        if (!normalized.startsWith("primary:")) {
            throw new IOException("Please select the device's shared Internal storage, not an SD card or another provider.");
        }
        if (normalized.contains("/android/data") || normalized.endsWith(":android")) {
            throw new IOException("Android/data is not a valid Rustoria storage location. Select the Internal storage root.");
        }

        Uri rootDocument = DocumentsContract.buildDocumentUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(treeUri));
        Uri rustoria = findOrCreateDirectory(context.getContentResolver(), treeUri, rootDocument, ROOT_NAME);

        findOrCreateDirectory(context.getContentResolver(), treeUri, rustoria, "Worlds");
        findOrCreateDirectory(context.getContentResolver(), treeUri, rustoria, "Mods");
        findOrCreateDirectory(context.getContentResolver(), treeUri, rustoria, "Backups");
    }

    private static Uri findOrCreateDirectory(
            ContentResolver resolver, Uri treeUri, Uri parent, String name) throws IOException {
        Uri childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(parent));
        String[] projection = {
                DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_MIME_TYPE
        };

        try (Cursor cursor = resolver.query(childrenUri, projection, null, null, null)) {
            if (cursor == null) throw new IOException("The selected storage provider did not return a folder listing.");
            int idColumn = cursor.getColumnIndexOrThrow(DocumentsContract.Document.COLUMN_DOCUMENT_ID);
            int nameColumn = cursor.getColumnIndexOrThrow(DocumentsContract.Document.COLUMN_DISPLAY_NAME);
            int mimeColumn = cursor.getColumnIndexOrThrow(DocumentsContract.Document.COLUMN_MIME_TYPE);

            while (cursor.moveToNext()) {
                if (name.equals(cursor.getString(nameColumn))
                        && MIME_DIRECTORY.equals(cursor.getString(mimeColumn))) {
                    return DocumentsContract.buildDocumentUriUsingTree(treeUri, cursor.getString(idColumn));
                }
            }
        } catch (SecurityException error) {
            throw new IOException("Rustoria no longer has permission to access this folder.", error);
        }

        try {
            Uri created = DocumentsContract.createDocument(
                    resolver, parent, MIME_DIRECTORY, name);
            if (created == null) throw new IOException("The storage provider could not create the " + name + " folder.");
            return created;
        } catch (SecurityException error) {
            throw new IOException("Permission was denied while creating " + name + ".", error);
        }
    }
}
