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
import java.util.List;

/**
 * SAF-backed storage for one Rustoria world.
 *
 * Layout:
 * Internal storage/Rustoria/Worlds/<worldId>/
 *   world.rstw / chunk_<x>_<z>.rstc (legacy compatibility)
 *   g<generation>_world.rstw / g<generation>_chunk_<x>_<z>.rstc
 *   world.manifest (committed generation pointer)
 *
  * Generation files are immutable by convention. The committed manifest selects the active
  * generation; post-commit cleanup is planned by Rust and retains the active and previous
  * generations. Writes stage and sync a temporary document before swapping it into place.
 * Providers that cannot rename documents fail safely rather than silently
 * falling back to app-private storage.
 */
final class WorldDocumentStorage {
    // Shared across instances to serialize SAF reads/replacements; the native
    // begin/end hooks hold it across an entire snapshot stage/verify/commit.
    private static final java.util.concurrent.locks.ReentrantLock WORLD_TRANSACTION_LOCK =
            new java.util.concurrent.locks.ReentrantLock();
    private static final String DIR_MIME = DocumentsContract.Document.MIME_TYPE_DIR;
    private static final String FILE_MIME = "application/octet-stream";

    private final ContentResolver resolver;
    private final Uri treeUri;
    private final Uri worldDirectory;
    private final AtomicDocumentReplacement<Uri> replacement;

    WorldDocumentStorage(Context context, Uri selectedTree, String worldId)
            throws IOException {
        if (worldId == null || !NativeTerrainBridge.nativeIsValidWorldId(worldId)) {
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
        replacement = new AtomicDocumentReplacement<>(new AtomicDocumentReplacement.Operations<Uri>() {
            @Override
            public Uri find(String name) throws IOException {
                return findFile(name);
            }

            @Override
            public void validate(Uri document, String name) throws IOException {
                readDocumentBytes(document, name);
            }

            @Override
            public Uri createAndWrite(String name, byte[] bytes) throws IOException {
                Uri document = DocumentsContract.createDocument(
                        resolver, worldDirectory, FILE_MIME, name);
                if (document == null) {
                    throw new IOException("Could not create temporary save file.");
                }
                try (android.os.ParcelFileDescriptor descriptor =
                             resolver.openFileDescriptor(document, "w")) {
                    if (descriptor == null) {
                        throw new IOException("Could not open temporary save file.");
                    }
                    try (java.io.FileOutputStream output =
                                 new java.io.FileOutputStream(descriptor.getFileDescriptor())) {
                        output.write(bytes);
                        output.flush();
                        output.getFD().sync();
                    }
                } catch (SecurityException error) {
                    deleteDocumentQuietly(document);
                    throw new IOException("Permission to write the save file was denied.", error);
                } catch (IOException error) {
                    deleteDocumentQuietly(document);
                    throw error;
                }
                return document;
            }

            @Override
            public Uri rename(Uri document, String newName) throws IOException {
                return renameDocument(document, newName);
            }

            @Override
            public void delete(Uri document) throws IOException {
                deleteDocument(document);
            }

            @Override
            public void deleteQuietly(Uri document) {
                deleteDocumentQuietly(document);
            }
        });
    }

    byte[] readMetadata() throws IOException {
        return readNamed("world.rstw");
    }

    byte[] readChunk(int x, int z) throws IOException {
        return readNamed(chunkName(x, z));
    }

    void writeMetadata(byte[] bytes) throws IOException {
        writeAtomic("world.rstw", bytes);
    }

    void writeChunk(int x, int z, byte[] bytes) throws IOException {
        writeAtomic(chunkName(x, z), bytes);
    }

    // Immutable generation-scoped files used by the Rust snapshot transaction API.
    // The committed manifest remains the sole authority for selecting a generation.
    byte[] readGenerationMetadata(long generation) throws IOException {
        return readNamed(generationMetadataName(generation));
    }

    void writeGenerationMetadata(long generation, byte[] bytes) throws IOException {
        writeAtomic(generationMetadataName(generation), bytes);
    }

    byte[] readGenerationChunk(long generation, int x, int z) throws IOException {
        return readNamed(generationChunkName(generation, x, z));
    }

    void writeGenerationChunk(long generation, int x, int z, byte[] bytes)
            throws IOException {
        writeAtomic(generationChunkName(generation, x, z), bytes);
    }

    byte[] readGenerationPlayer(long generation) throws IOException {
        return readNamed(generationPlayerName(generation));
    }

    void writeGenerationPlayer(long generation, byte[] bytes) throws IOException {
        writeAtomic(generationPlayerName(generation), bytes);
    }

    byte[] readCommittedManifest() throws IOException {
        return readNamed("world.manifest");
    }

    void commitManifest(byte[] bytes) throws IOException {
        if (bytes == null || bytes.length == 0) {
            throw new IOException("A committed world manifest cannot be empty.");
        }
        writeAtomic("world.manifest", bytes);
    }

    /** Begins one process-wide snapshot writer transaction. */
    void beginWorldTransaction() {
        WORLD_TRANSACTION_LOCK.lock();
    }

    /** Ends the snapshot writer transaction on the same JNI-calling thread. */
    void endWorldTransaction() {
        if (!WORLD_TRANSACTION_LOCK.isHeldByCurrentThread()) {
            throw new IllegalStateException("World transaction lock is not held by this thread.");
        }
        WORLD_TRANSACTION_LOCK.unlock();
    }

    byte[] readFile(String name) throws IOException {
        validateLogicalName(name);
        return readNamed(name);
    }

    void writeFile(String name, byte[] bytes) throws IOException {
        validateLogicalName(name);
        writeAtomic(name, bytes);
    }

    int[] listChunkCoordinates() throws IOException {
        List<int[]> chunks = listChunks();
        int[] coordinates = new int[chunks.size() * 2];
        for (int i = 0; i < chunks.size(); i++) {
            coordinates[i * 2] = chunks.get(i)[0];
            coordinates[i * 2 + 1] = chunks.get(i)[1];
        }
        return coordinates;
    }

    private static void validateLogicalName(String name) throws IOException {
        worldFileBounds(name);
    }

    private static String generationPlayerName(long generation) throws IOException {
        validateGeneration(generation);
        return "g" + generation + "_player.rply";
    }

    private static String generationMetadataName(long generation) throws IOException {
        validateGeneration(generation);
        return "g" + generation + "_world.rstw";
    }

    private static String generationChunkName(long generation, int x, int z) throws IOException {
        validateGeneration(generation);
        return "g" + generation + "_chunk_" + x + "_" + z + ".rstc";
    }

    private static void validateGeneration(long generation) throws IOException {
        if (NativeTerrainBridge.nativeWorldFileBounds(
                "g" + generation + "_world.rstw") == 0L) {
            throw new IOException("World save generation is outside the supported range.");
        }
    }

    List<int[]> listChunks() throws IOException {
        WORLD_TRANSACTION_LOCK.lock();
        try {
            ArrayList<String> names = new ArrayList<>();
            int maximumEntries = NativeTerrainBridge.nativeMaxLegacyChunkListingEntries();
            if (maximumEntries <= 0) {
                throw new IOException("Rust legacy chunk listing limit is unavailable.");
            }
            Uri children = childrenUri(worldDirectory);
            String[] projection = {
                    DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                    DocumentsContract.Document.COLUMN_MIME_TYPE
            };
            try (Cursor cursor = resolver.query(children, projection, null, null, null)) {
                if (cursor == null) throw new IOException("Storage provider returned no world listing.");
                int nameColumn = cursor.getColumnIndexOrThrow(
                        DocumentsContract.Document.COLUMN_DISPLAY_NAME);
                int mimeColumn = cursor.getColumnIndexOrThrow(
                        DocumentsContract.Document.COLUMN_MIME_TYPE);
                while (cursor.moveToNext()) {
                    String displayName = cursor.getString(nameColumn);
                    if (displayName == null) {
                        throw new IOException("Storage provider returned a child without a display name.");
                    }
                    if (DIR_MIME.equals(cursor.getString(mimeColumn))
                            || !displayName.startsWith("chunk_")) {
                        continue;
                    }
                    if (names.size() >= maximumEntries) {
                        throw new IOException("World contains more than the supported legacy chunk files.");
                    }
                    names.add(displayName);
                }
            } catch (SecurityException error) {
                throw new IOException("Permission to list this world was revoked.", error);
            }
            int[] coordinates = NativeTerrainBridge.nativeLegacyChunkCoordinates(
                    names.toArray(new String[0]));
            if (coordinates == null || coordinates.length % 2 != 0) {
                throw new IOException("Legacy chunk filenames are duplicated or invalid.");
            }
            List<int[]> result = new ArrayList<>(coordinates.length / 2);
            for (int index = 0; index < coordinates.length; index += 2) {
                result.add(new int[] {coordinates[index], coordinates[index + 1]});
            }
            return result;
        } finally {
            WORLD_TRANSACTION_LOCK.unlock();
        }
    }

    /**
     * Best-effort post-commit cleanup. Rust decides which immutable generations are obsolete;
     * this adapter only enumerates and deletes the corresponding SAF documents.
     *
     * @return number of removed files, or -1 when cleanup could not be completed
     */
    int cleanupObsoleteGenerationFiles(long committedGeneration) {
        WORLD_TRANSACTION_LOCK.lock();
        try {
            if (committedGeneration <= 0
                    || NativeTerrainBridge.nativeWorldFileBounds(
                            "g" + committedGeneration + "_world.rstw") == 0L) {
                return -1;
            }
            int maximumEntries = NativeTerrainBridge.nativeMaxGenerationCleanupFiles();
            if (maximumEntries <= 0) return -1;

            ArrayList<String> names = new ArrayList<>();
            String[] projection = {
                    DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                    DocumentsContract.Document.COLUMN_MIME_TYPE
            };
            try (Cursor cursor = resolver.query(
                    childrenUri(worldDirectory), projection, null, null, null)) {
                if (cursor == null) return -1;
                int nameColumn = cursor.getColumnIndexOrThrow(
                        DocumentsContract.Document.COLUMN_DISPLAY_NAME);
                int mimeColumn = cursor.getColumnIndexOrThrow(
                        DocumentsContract.Document.COLUMN_MIME_TYPE);
                while (cursor.moveToNext()) {
                    String name = cursor.getString(nameColumn);
                    if (name == null) return -1;
                    if (DIR_MIME.equals(cursor.getString(mimeColumn))
                            || !name.startsWith("g")) {
                        continue;
                    }
                    if (names.size() >= maximumEntries) return -1;
                    names.add(name);
                }
            }

            String[] obsolete = NativeTerrainBridge.nativeObsoleteGenerationFiles(
                    names.toArray(new String[0]), committedGeneration);
            if (obsolete == null) return -1;
            int deleted = 0;
            for (String name : obsolete) {
                if (name == null || worldFileBounds(name) == 0L) return -1;
                Uri document = findFile(name);
                if (document != null) {
                    deleteDocument(document);
                    deleted++;
                }
            }
            return deleted;
        } catch (IOException | SecurityException error) {
            return -1;
        } finally {
            WORLD_TRANSACTION_LOCK.unlock();
        }
    }

    private byte[] readNamed(String name) throws IOException {
        WORLD_TRANSACTION_LOCK.lock();
        try {
            recoverBackup(name);
            Uri file = findFile(name);
            if (file == null) return null;
            return readDocumentBytes(file, name);
        } finally {
            WORLD_TRANSACTION_LOCK.unlock();
        }
    }

    private byte[] readDocumentBytes(Uri file, String name) throws IOException {
        try (java.io.InputStream input = resolver.openInputStream(file)) {
            if (input == null) throw new FileNotFoundException("Could not open " + name);
            int minimum = minimumFileBytes(name);
            int maximum = maximumFileBytes(name);
            java.io.ByteArrayOutputStream output =
                    new java.io.ByteArrayOutputStream(Math.min(maximum, 8192));
            byte[] buffer = new byte[8192];
            int count;
            while ((count = input.read(buffer)) != -1) {
                if (count > maximum - output.size()) {
                    throw new IOException("World file exceeds its format-specific size limit: " + name);
                }
                output.write(buffer, 0, count);
            }
            if (output.size() < minimum) {
                throw new IOException("World file is truncated below its format-specific minimum: " + name);
            }
            return output.toByteArray();
        } catch (SecurityException error) {
            throw new IOException("Permission to read " + name + " was revoked.", error);
        }
    }

    private void recoverBackup(String name) throws IOException {
        replacement.recover(name);
    }

    private void writeAtomic(String name, byte[] bytes) throws IOException {
        WORLD_TRANSACTION_LOCK.lock();
        try {
            if (bytes == null) throw new IOException("Cannot write null world file data.");
            int minimum = minimumFileBytes(name);
            int maximum = maximumFileBytes(name);
            if (bytes.length < minimum || bytes.length > maximum) {
                throw new IOException("World file does not match its format-specific size bounds: " + name);
            }
            replacement.replace(name, bytes);
        
        } finally {
            WORLD_TRANSACTION_LOCK.unlock();
        }
    }

    private static long worldFileBounds(String name) throws IOException {
        long bounds = NativeTerrainBridge.nativeWorldFileBounds(name);
        if (bounds == 0L) throw new IOException("Unsupported world storage file name.");
        return bounds;
    }

    static int minimumFileBytes(String name) throws IOException {
        return minimumFileBytesFromPackedBounds(worldFileBounds(name));
    }

    static int maximumFileBytes(String name) throws IOException {
        return maximumFileBytesFromPackedBounds(worldFileBounds(name));
    }

    static int minimumFileBytesFromPackedBounds(long bounds) throws IOException {
        if (bounds == 0L) throw new IOException("Unsupported world storage file name.");
        return (int) (bounds >>> 32);
    }

    static int maximumFileBytesFromPackedBounds(long bounds) throws IOException {
        if (bounds == 0L) throw new IOException("Unsupported world storage file name.");
        return (int) (bounds & 0xffff_ffffL);
    }

    private Uri findOrCreateDirectory(Uri parent, String name) throws IOException {
        WORLD_TRANSACTION_LOCK.lock();
        try {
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
        
        } finally {
            WORLD_TRANSACTION_LOCK.unlock();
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
                boolean isDirectory = DIR_MIME.equals(cursor.getString(mimeColumn));
                if (directory != isDirectory) {
                    throw new IOException("A storage item named " + name
                            + " exists but has the wrong type.");
                }
                if (match != null) {
                    throw new IOException("Storage provider returned duplicate items named "
                            + name + "; refusing an ambiguous world file.");
                }
                match = DocumentsContract.buildDocumentUriUsingTree(treeUri, documentId);
            }
            return match;
        } catch (SecurityException error) {
            throw new IOException("Permission to access the world folder was revoked.", error);
        }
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
