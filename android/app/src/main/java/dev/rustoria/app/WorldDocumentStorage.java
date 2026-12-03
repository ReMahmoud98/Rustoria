package dev.rustoria.app;

import android.content.ContentResolver;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;

import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * SAF-backed storage for one Rustoria world.
 *
 * Layout:
 * Internal storage/Rustoria/Worlds/<worldId>/
 *   world.rstw
 *   chunk_<x>_<z>.rstc
 *
 * Writes stage and sync a temporary document before swapping it into place.
 * Providers that cannot rename documents fail safely rather than silently
 * falling back to app-private storage.
 */
final class WorldDocumentStorage {
    private static final String DIR_MIME = DocumentsContract.Document.MIME_TYPE_DIR;
    private static final String FILE_MIME = "application/octet-stream";
    // Defensive ceiling: a corrupt or hostile document must not exhaust the phone's heap.
    private static final int MAX_WORLD_FILE_BYTES = 16 * 1024 * 1024;
    // Keep provider listings and the JNI coordinate array bounded on low-memory devices.
    private static final int MAX_WORLD_CHUNKS = 65_536;
    private static final Pattern CHUNK_NAME =
            Pattern.compile("chunk_(-?\\d+)_(-?\\d+)\\.rstc");

    private final ContentResolver resolver;
    private final Uri treeUri;
    private final Uri worldDirectory;

    WorldDocumentStorage(Context context, Uri selectedTree, String worldId)
            throws IOException {
        if (worldId == null || !worldId.matches("[A-Za-z0-9_-]{1,48}")) {
            throw new IOException("World ID must contain 1-48 letters, numbers, '_' or '-'.");
        }
        resolver = context.getContentResolver();
        treeUri = selectedTree;

        String treeId = DocumentsContract.getTreeDocumentId(treeUri);
        Uri rustoria;
        if ("primary:".equalsIgnoreCase(treeId)) {
            Uri root = DocumentsContract.buildDocumentUriUsingTree(treeUri, treeId);
            rustoria = findOrCreateDirectory(root, "Rustoria");
        } else if ("primary:rustoria".equalsIgnoreCase(treeId)) {
            rustoria = DocumentsContract.buildDocumentUriUsingTree(treeUri, treeId);
        } else {
            throw new IOException("Select Internal storage or its Rustoria folder.");
        }
        Uri worlds = findOrCreateDirectory(rustoria, "Worlds");
        worldDirectory = findOrCreateDirectory(worlds, worldId);
    }

    synchronized byte[] readMetadata() throws IOException {
        return readNamed("world.rstw");
    }

    synchronized byte[] readChunk(int x, int z) throws IOException {
        return readNamed(chunkName(x, z));
    }

    synchronized void writeMetadata(byte[] bytes) throws IOException {
        writeAtomic("world.rstw", bytes);
    }

    synchronized void writeChunk(int x, int z, byte[] bytes) throws IOException {
        writeAtomic(chunkName(x, z), bytes);
    }

    synchronized byte[] readFile(String name) throws IOException {
        validateLogicalName(name);
        return readNamed(name);
    }

    synchronized void writeFile(String name, byte[] bytes) throws IOException {
        validateLogicalName(name);
        writeAtomic(name, bytes);
    }

    synchronized int[] listChunkCoordinates() throws IOException {
        List<int[]> chunks = listChunks();
        int[] coordinates = new int[chunks.size() * 2];
        for (int i = 0; i < chunks.size(); i++) {
            coordinates[i * 2] = chunks.get(i)[0];
            coordinates[i * 2 + 1] = chunks.get(i)[1];
        }
        return coordinates;
    }

    private static void validateLogicalName(String name) throws IOException {
        if ("world.rstw".equals(name)) return;
        if (name != null && CHUNK_NAME.matcher(name).matches()) return;
        throw new IOException("Unsupported world storage file name.");
    }

    synchronized List<int[]> listChunks() throws IOException {
        List<int[]> result = new ArrayList<>();
        Set<Long> seenCoordinates = new HashSet<>();
        Uri children = childrenUri(worldDirectory);
        String[] projection = {
                DocumentsContract.Document.COLUMN_DISPLAY_NAME
        };
        try (Cursor cursor = resolver.query(children, projection, null, null, null)) {
            if (cursor == null) throw new IOException("Storage provider returned no world listing.");
            int nameColumn = cursor.getColumnIndexOrThrow(
                    DocumentsContract.Document.COLUMN_DISPLAY_NAME);
            while (cursor.moveToNext()) {
                Matcher matcher = CHUNK_NAME.matcher(cursor.getString(nameColumn));
                if (matcher.matches()) {
                    final int x;
                    final int z;
                    try {
                        x = Integer.parseInt(matcher.group(1));
                        z = Integer.parseInt(matcher.group(2));
                    } catch (NumberFormatException error) {
                        throw new IOException("Chunk filename contains coordinates outside the supported range: "
                                + cursor.getString(nameColumn), error);
                    }
                    long key = ((long) x << 32) ^ (z & 0xffff_ffffL);
                    if (!seenCoordinates.add(key)) {
                        throw new IOException("Duplicate chunk coordinates found in world storage: "
                                + x + ", " + z);
                    }
                    if (result.size() >= MAX_WORLD_CHUNKS) {
                        throw new IOException("World contains more than the supported "
                                + MAX_WORLD_CHUNKS + " chunk files.");
                    }
                    result.add(new int[] {x, z});
                }
            }
        } catch (SecurityException error) {
            throw new IOException("Permission to list this world was revoked.", error);
        }
        return result;
    }

    private byte[] readNamed(String name) throws IOException {
        recoverBackup(name);
        Uri file = findFile(name);
        if (file == null) return null;
        try (java.io.InputStream input = resolver.openInputStream(file)) {
            if (input == null) throw new FileNotFoundException("Could not open " + name);
            java.io.ByteArrayOutputStream output = new java.io.ByteArrayOutputStream();
            byte[] buffer = new byte[8192];
            int count;
            while ((count = input.read(buffer)) != -1) {
                if (output.size() > MAX_WORLD_FILE_BYTES - count) {
                    throw new IOException("World file exceeds the 16 MiB safety limit: " + name);
                }
                output.write(buffer, 0, count);
            }
            return output.toByteArray();
        } catch (SecurityException error) {
            throw new IOException("Permission to read " + name + " was revoked.", error);
        }
    }

    /**
     * Recover the last complete file if a previous process stopped after
     * moving the original document to its backup but before installing temp.
     */
    private void recoverBackup(String name) throws IOException {
        Uri current = findFile(name);
        if (current != null) return;
        Uri backup = findFile(name + ".bak");
        if (backup == null) return;
        Uri restored = renameDocument(backup, name);
        if (restored == null) {
            throw new IOException("The previous save is recoverable as " + name
                    + ".bak, but the provider could not restore it.");
        }
    }

    private void writeAtomic(String name, byte[] bytes) throws IOException {
        if (bytes == null) throw new IOException("Cannot write null file data.");
        if (bytes.length > MAX_WORLD_FILE_BYTES) {
            throw new IOException("World file exceeds the 16 MiB safety limit: " + name);
        }
        recoverBackup(name);
        String temporaryName = name + ".tmp";
        String backupName = name + ".bak";
        Uri temporary = findFile(temporaryName);
        if (temporary != null) deleteDocument(temporary);
        temporary = DocumentsContract.createDocument(
                resolver, worldDirectory, FILE_MIME, temporaryName);
        if (temporary == null) throw new IOException("Could not create temporary save file.");

        boolean staged = false;
        try {
            try (android.os.ParcelFileDescriptor descriptor =
                         resolver.openFileDescriptor(temporary, "w")) {
                if (descriptor == null) throw new IOException("Could not open temporary save file.");
                try (java.io.FileOutputStream output =
                             new java.io.FileOutputStream(descriptor.getFileDescriptor())) {
                    output.write(bytes);
                    output.flush();
                    output.getFD().sync();
                }
            }
            staged = true;
        } catch (SecurityException error) {
            deleteDocumentQuietly(temporary);
            throw new IOException("Permission to write the save file was denied.", error);
        } catch (IOException error) {
            deleteDocumentQuietly(temporary);
            throw error;
        }
        if (!staged) throw new IOException("Temporary save file was not completed.");

        Uri current = findFile(name);
        Uri backup = findFile(backupName);
        if (backup != null) deleteDocument(backup);

        boolean oldMoved = false;
        if (current != null) {
            Uri moved = renameDocument(current, backupName);
            if (moved == null) {
                deleteDocumentQuietly(temporary);
                throw new IOException("Storage provider cannot safely stage the previous save.");
            }
            backup = moved;
            oldMoved = true;
        }

        Uri installed;
        try {
            installed = renameDocument(temporary, name);
        } catch (IOException installError) {
            rollbackPreviousSave(backup, name, backupName, oldMoved, installError);
            deleteDocumentQuietly(temporary);
            throw installError;
        }
        if (installed == null) {
            IOException installError =
                    new IOException("Storage provider could not finalize the new save.");
            rollbackPreviousSave(backup, name, backupName, oldMoved, installError);
            deleteDocumentQuietly(temporary);
            throw installError;
        }

        if (oldMoved) deleteDocumentQuietly(backup);
    }

    private void rollbackPreviousSave(
            Uri backup, String originalName, String backupName,
            boolean oldMoved, IOException installError)
            throws IOException {
        if (!oldMoved) return;
        try {
            Uri restored = renameDocument(backup, originalName);
            if (restored == null) {
                throw new IOException("The previous save remains recoverable as " + backupName + ".");
            }
        } catch (IOException rollbackError) {
            installError.addSuppressed(rollbackError);
            throw new IOException("Save replacement failed. The previous file remains at "
                    + backupName + " if the provider did not complete rollback.", installError);
        }
    }

    private Uri findOrCreateDirectory(Uri parent, String name) throws IOException {
        Uri found = findChild(parent, name, true);
        if (found != null) return found;
        try {
            Uri created = DocumentsContract.createDocument(
                    resolver, parent, DIR_MIME, name);
            if (created == null) throw new IOException("Could not create folder " + name + ".");
            return created;
        } catch (SecurityException error) {
            throw new IOException("Permission denied while creating folder " + name + ".", error);
        }
    }

    private Uri findFile(String name) throws IOException {
        return findChild(worldDirectory, name, false);
    }

    private Uri findChild(Uri parent, String name, boolean directory) throws IOException {
        Uri children = childrenUri(parent);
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
                boolean isDirectory = DIR_MIME.equals(cursor.getString(mimeColumn));
                if (directory != isDirectory) {
                    throw new IOException("A storage item named " + name
                            + " exists but has the wrong type.");
                }
                if (match != null) {
                    throw new IOException("Storage provider returned duplicate items named "
                            + name + "; refusing an ambiguous world file.");
                }
                match = DocumentsContract.buildDocumentUriUsingTree(
                        treeUri, cursor.getString(idColumn));
            }
            return match;
        } catch (SecurityException error) {
            throw new IOException("Permission to access the world folder was revoked.", error);
        }
        return null;
    }

    private Uri childrenUri(Uri parent) {
        return DocumentsContract.buildChildDocumentsUriUsingTree(
                treeUri, DocumentsContract.getDocumentId(parent));
    }

    private Uri renameDocument(Uri document, String newName) throws IOException {
        try {
            return DocumentsContract.renameDocument(resolver, document, newName);
        } catch (SecurityException | UnsupportedOperationException | IllegalArgumentException error) {
            throw new IOException("Storage provider cannot safely rename the save file to "
                    + newName + ".", error);
        }
    }

    private void deleteDocument(Uri document) throws IOException {
        try {
            if (!DocumentsContract.deleteDocument(resolver, document)) {
                throw new IOException("Storage provider could not remove an obsolete temporary file.");
            }
        } catch (SecurityException error) {
            throw new IOException("Permission denied while cleaning up a save file.", error);
        }
    }

    private void deleteDocumentQuietly(Uri document) {
        if (document == null) return;
        try {
            DocumentsContract.deleteDocument(resolver, document);
        } catch (Exception ignored) {
            // A leftover .tmp/.bak file is recoverable and must not hide the primary error.
        }
    }

    private static String chunkName(int x, int z) {
        return "chunk_" + x + "_" + z + ".rstc";
    }
}
