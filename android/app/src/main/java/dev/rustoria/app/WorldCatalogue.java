package dev.rustoria.app;

import android.content.ContentResolver;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** SAF-backed index of user-visible Rustoria world folders. */
final class WorldCatalogue {
    private static final String DIRECTORY_MIME = DocumentsContract.Document.MIME_TYPE_DIR;

    private WorldCatalogue() { }

    static List<String> listWorldIds(Context context, Uri selectedTree) throws IOException {
        String treeId = DocumentsContract.getTreeDocumentId(selectedTree);
        final Uri rustoria;
        if ("primary:".equalsIgnoreCase(treeId)) {
            Uri root = DocumentsContract.buildDocumentUriUsingTree(selectedTree, treeId);
            rustoria = findUniqueDirectory(context.getContentResolver(), selectedTree, root, "Rustoria");
        } else if ("primary:rustoria".equalsIgnoreCase(treeId)) {
            rustoria = DocumentsContract.buildDocumentUriUsingTree(selectedTree, treeId);
        } else {
            throw new IOException("Select shared Internal storage or its Rustoria folder.");
        }
        if (rustoria == null) throw new IOException("Rustoria storage folder is not initialized.");
        Uri worlds = findUniqueDirectory(context.getContentResolver(), selectedTree, rustoria, "Worlds");
        if (worlds == null) throw new IOException("Worlds folder is not initialized.");

        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(
                selectedTree, DocumentsContract.getDocumentId(worlds));
        String[] projection = {
                DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_MIME_TYPE
        };
        ArrayList<String> ids = new ArrayList<>();
        int maximumEntries = NativeTerrainBridge.nativeMaxWorldCatalogueEntries();
        if (maximumEntries <= 0) throw new IOException("Rust world catalogue limit is unavailable.");
        int directoryCount = 0;
        try (Cursor cursor = context.getContentResolver().query(
                children, projection, null, null, null)) {
            if (cursor == null) throw new IOException("Storage provider returned no world listing.");
            int nameColumn = cursor.getColumnIndexOrThrow(
                    DocumentsContract.Document.COLUMN_DISPLAY_NAME);
            int mimeColumn = cursor.getColumnIndexOrThrow(
                    DocumentsContract.Document.COLUMN_MIME_TYPE);
            while (cursor.moveToNext()) {
                String name = cursor.getString(nameColumn);
                if (DIRECTORY_MIME.equals(cursor.getString(mimeColumn))) {
                    directoryCount++;
                    if (directoryCount > maximumEntries) {
                        throw new IOException("World catalogue exceeds the supported folder limit.");
                    }
                    if (name != null) ids.add(name);
                }
            }
        } catch (SecurityException error) {
            throw new IOException("Permission to list saved worlds was revoked.", error);
        }
        String[] sorted = NativeTerrainBridge.nativeSortWorldIds(ids.toArray(new String[0]));
        if (sorted == null) {
            throw new IOException("World catalogue contains duplicate IDs or could not be validated.");
        }
        return Arrays.asList(sorted);
    }

    static String newWorldId() {
        String id = NativeTerrainBridge.nativeNewWorldId();
        if (id == null || !NativeTerrainBridge.nativeIsValidWorldId(id)) {
            throw new IllegalStateException("Rust could not generate a valid world ID.");
        }
        return id;
    }

    private static Uri findUniqueDirectory(
            ContentResolver resolver, Uri tree, Uri parent, String name) throws IOException {
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(
                tree, DocumentsContract.getDocumentId(parent));
        String[] projection = {
                DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_MIME_TYPE
        };
        try (Cursor cursor = resolver.query(children, projection, null, null, null)) {
            if (cursor == null) throw new IOException("Storage provider returned no folder listing.");
            int idColumn = cursor.getColumnIndexOrThrow(
                    DocumentsContract.Document.COLUMN_DOCUMENT_ID);
            int nameColumn = cursor.getColumnIndexOrThrow(
                    DocumentsContract.Document.COLUMN_DISPLAY_NAME);
            int mimeColumn = cursor.getColumnIndexOrThrow(
                    DocumentsContract.Document.COLUMN_MIME_TYPE);
            Uri match = null;
            while (cursor.moveToNext()) {
                if (!name.equals(cursor.getString(nameColumn))) continue;
                if (!DIRECTORY_MIME.equals(cursor.getString(mimeColumn))) {
                    throw new IOException("Storage item " + name + " is not a folder.");
                }
                if (match != null) throw new IOException("Duplicate " + name + " folders are ambiguous.");
                match = DocumentsContract.buildDocumentUriUsingTree(tree, cursor.getString(idColumn));
            }
            return match;
        } catch (SecurityException error) {
            throw new IOException("Permission to inspect Rustoria storage was revoked.", error);
        }
    }
}
