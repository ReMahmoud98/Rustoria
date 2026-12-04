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
 * The user may select either the shared internal-storage root or the
 * already-created Rustoria directory itself. In both cases the resulting
 * layout is Internal storage/Rustoria/{Worlds,Mods,Backups}. No filesystem
 * paths, Android/data, or app-private save directories are used.
 */
final class StorageAccess {
    private static final String MIME_DIRECTORY = DocumentsContract.Document.MIME_TYPE_DIR;
    private static final String ROOT_NAME = "Rustoria";

    private StorageAccess() { }

    static void prepareRoot(Context context, Uri treeUri) throws IOException {
        String treeId = DocumentsContract.getTreeDocumentId(treeUri);
        String normalized = treeId.toLowerCase(Locale.ROOT);

        final Uri rustoria;
        if ("primary:".equals(normalized)) {
            // User selected the shared internal-storage root.
            Uri rootDocument = DocumentsContract.buildDocumentUriUsingTree(
                    treeUri, treeId);
            rustoria = findOrCreateDirectory(
                    context.getContentResolver(), treeUri, rootDocument, ROOT_NAME);
        } else if ("primary:rustoria".equals(normalized)) {
            // User selected the Rustoria directory that may have been created
            // by an earlier attempt. Do not create Rustoria/Rustoria.
            rustoria = DocumentsContract.buildDocumentUriUsingTree(treeUri, treeId);
        } else {
            throw new IOException("Select either Internal storage or the Rustoria folder inside it. Do not select an SD card or another folder.");
        }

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

            Uri match = null;
            while (cursor.moveToNext()) {
                String displayName = cursor.getString(nameColumn);
                if (displayName == null) {
                    throw new IOException("Storage provider returned an entry without a display name.");
                }
                if (!name.equals(displayName)) continue;
                String documentId = cursor.getString(idColumn);
                if (documentId == null || documentId.isEmpty()) {
                    throw new IOException("Storage provider returned " + name
                            + " without a valid document ID.");
                }
                if (!MIME_DIRECTORY.equals(cursor.getString(mimeColumn))) {
                    throw new IOException("A storage item named " + name
                            + " exists but is not a folder.");
                }
                if (match != null) {
                    throw new IOException("Storage provider returned duplicate folders named "
                            + name + "; refusing an ambiguous storage layout.");
                }
                match = DocumentsContract.buildDocumentUriUsingTree(treeUri, documentId);
            }
            if (match != null) return match;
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
