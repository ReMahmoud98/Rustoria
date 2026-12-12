package dev.rustoria.app;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.os.Bundle;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.CancellationSignal;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract;
import android.provider.DocumentsProvider;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Test-only DocumentsProvider. It exercises the Android DocumentsContract
 * call path while keeping all generated documents inside the test app cache.
 */
public final class TestDocumentsProvider extends DocumentsProvider {
    static final String AUTHORITY = "dev.rustoria.app.test.documents";
    // Unique root ID so DocumentsUI can distinguish this fixture from the
    // device's real internal-storage root.
    static final String ROOT_ID = "rustoria-test-root";
    // Rustoria's SAF policy only accepts the platform internal-storage tree
    // ("primary:") or its Rustoria folder, so the fixture must expose that
    // document ID for the selected tree.
    static final String ROOT_DOCUMENT_ID = "primary:";

    private static final String ROOT_MIME = DocumentsContract.Document.MIME_TYPE_DIR;
    private static final AtomicInteger NEXT_ID = new AtomicInteger(1);
    private static final AtomicInteger RESET_GENERATION = new AtomicInteger(0);
    private static final Map<String, Node> NODES = new HashMap<>();
    private static volatile boolean denyAccess;
    private static volatile boolean readOnly;
    private static volatile boolean failInstall;
    private static volatile boolean failRollback;
    private static volatile boolean failCreate;
    private static volatile boolean failWrite;
    private static volatile boolean failSync;
    private static ParcelFileDescriptor pendingPipeReadEnd;
    private static volatile boolean failBackupMove;
    private static volatile boolean partialBackupMove;
    private static volatile boolean copyBackupRecovery;
    private static volatile boolean failBackupDelete;
    private static volatile boolean nullInstall;
    private static volatile boolean nullChunkDisplayName;
    private static volatile boolean nullDocumentId;
    private static volatile boolean truncateMetadataOnRead;

    private static final class Node {
        final String id;
        final String parentId;
        String name;
        final String mimeType;
        final File file;
        final List<String> children = new ArrayList<>();

        Node(String id, String parentId, String name, String mimeType, File file) {
            this.id = id;
            this.parentId = parentId;
            this.name = name;
            this.mimeType = mimeType;
            this.file = file;
        }
    }

    @Override
    public boolean onCreate() {
        resetState(getContext());
        return true;
    }

    static void reset(Context context) {
        callControl(context, "test-reset", null);
    }

    private static synchronized void resetState(Context context) {
        NODES.clear();
        NEXT_ID.set(1);
        denyAccess = false;
        readOnly = false;
        failInstall = false;
        failRollback = false;
        failCreate = false;
        failWrite = false;
        failSync = false;
        if (pendingPipeReadEnd != null) {
            try { pendingPipeReadEnd.close(); } catch (IOException ignored) { }
            pendingPipeReadEnd = null;
        }
        failBackupMove = false;
        partialBackupMove = false;
        copyBackupRecovery = false;
        failBackupDelete = false;
        nullInstall = false;
        nullChunkDisplayName = false;
        nullDocumentId = false;
        truncateMetadataOnRead = false;
        File rootDir = new File(context.getCacheDir(),
                "documents-provider-" + RESET_GENERATION.incrementAndGet());
        if (!rootDir.mkdirs() && !rootDir.isDirectory()) {
            throw new IllegalStateException("Could not create isolated test provider root.");
        }
        NODES.put(ROOT_DOCUMENT_ID,
                new Node(ROOT_DOCUMENT_ID, null, "Internal storage", ROOT_MIME, rootDir));
    }

    static void setDenyAccess(Context context, boolean value) {
        Bundle extras = new Bundle();
        extras.putBoolean("value", value);
        callControl(context, "test-deny-access", extras);
    }

    static void setFailInstall(Context context, boolean value) {
        Bundle extras = new Bundle();
        extras.putBoolean("value", value);
        callControl(context, "test-fail-install", extras);
    }

    static void setFailRollback(Context context, boolean value) {
        Bundle extras = new Bundle();
        extras.putBoolean("value", value);
        callControl(context, "test-fail-rollback", extras);
    }

    static void setTruncateMetadataOnRead(Context context, boolean value) {
        Bundle extras = new Bundle();
        extras.putBoolean("value", value);
        callControl(context, "test-truncate-metadata-read", extras);
    }

    static void setNullChunkDisplayName(Context context, boolean value) {
        Bundle extras = new Bundle();
        extras.putBoolean("value", value);
        callControl(context, "test-null-chunk-name", extras);
    }

    static void setNullDocumentId(Context context, boolean value) {
        Bundle extras = new Bundle();
        extras.putBoolean("value", value);
        callControl(context, "test-null-document-id", extras);
    }

    static void setFailure(Context context, String method, boolean value) {
        Bundle extras = new Bundle();
        extras.putBoolean("value", value);
        callControl(context, method, extras);
    }

    private static void callControl(Context context, String method, Bundle extras) {
        Uri treeUri = DocumentsContract.buildTreeDocumentUri(AUTHORITY, ROOT_DOCUMENT_ID);
        Bundle result = context.getContentResolver().call(treeUri, method, null, extras);
        if (result == null) throw new IllegalStateException("Test DocumentsProvider control call failed: " + method);
    }

    @Override
    public Bundle call(String method, String arg, Bundle extras) {
        if ("test-reset".equals(method)) {
            resetState(getContext());
            return Bundle.EMPTY;
        }
        if ("test-deny-access".equals(method)) {
            denyAccess = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        if ("test-read-only".equals(method)) {
            readOnly = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        if ("test-fail-install".equals(method)) {
            failInstall = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        if ("test-fail-rollback".equals(method)) {
            failRollback = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        if ("test-fail-create".equals(method)) {
            failCreate = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        if ("test-fail-write".equals(method)) {
            failWrite = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        if ("test-fail-sync".equals(method)) {
            failSync = extras != null && extras.getBoolean("value");
            if (!failSync && pendingPipeReadEnd != null) {
                try { pendingPipeReadEnd.close(); } catch (IOException ignored) { }
                pendingPipeReadEnd = null;
            }
            return Bundle.EMPTY;
        }
        if ("test-fail-backup-move".equals(method)) {
            failBackupMove = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        if ("test-partial-backup-move".equals(method)) {
            partialBackupMove = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        if ("test-copy-backup-recovery".equals(method)) {
            copyBackupRecovery = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        if ("test-fail-backup-delete".equals(method)) {
            failBackupDelete = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        if ("test-null-install".equals(method)) {
            nullInstall = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        if ("test-null-chunk-name".equals(method)) {
            nullChunkDisplayName = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        if ("test-null-document-id".equals(method)) {
            nullDocumentId = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        if ("test-truncate-metadata-read".equals(method)) {
            truncateMetadataOnRead = extras != null && extras.getBoolean("value");
            return Bundle.EMPTY;
        }
        return super.call(method, arg, extras);
    }

    private static void checkAccess() {
        if (denyAccess) throw new SecurityException("Injected revoked document permission");
    }

    @Override
    public Cursor queryRoots(String[] projection) {
        checkAccess();
        String[] columns = projection == null ? new String[] {
                DocumentsContract.Root.COLUMN_ROOT_ID,
                DocumentsContract.Root.COLUMN_DOCUMENT_ID,
                DocumentsContract.Root.COLUMN_TITLE,
                DocumentsContract.Root.COLUMN_FLAGS,
                DocumentsContract.Root.COLUMN_MIME_TYPES
        } : projection;
        MatrixCursor cursor = new MatrixCursor(columns);
        MatrixCursor.RowBuilder row = cursor.newRow();
        for (String column : columns) {
            if (DocumentsContract.Root.COLUMN_ROOT_ID.equals(column)) row.add(ROOT_ID);
            else if (DocumentsContract.Root.COLUMN_DOCUMENT_ID.equals(column)) {
                row.add(ROOT_DOCUMENT_ID);
            }
            else if (DocumentsContract.Root.COLUMN_TITLE.equals(column)) row.add("Test internal storage");
            else if (DocumentsContract.Root.COLUMN_FLAGS.equals(column)) row.add(
                    DocumentsContract.Root.FLAG_SUPPORTS_CREATE
                            | DocumentsContract.Root.FLAG_LOCAL_ONLY);
            else if (DocumentsContract.Root.COLUMN_MIME_TYPES.equals(column)) row.add("*/*");
            else row.add(null);
        }
        return cursor;
    }

    @Override
    public Cursor queryDocument(String documentId, String[] projection)
            throws FileNotFoundException {
        checkAccess();
        synchronized (NODES) {
            Node node = requireNode(documentId);
            return documentCursor(node, projection);
        }
    }

    @Override
    public Cursor queryChildDocuments(
            String parentDocumentId, String[] projection, String sortOrder)
            throws FileNotFoundException {
        checkAccess();
        synchronized (NODES) {
            Node parent = requireNode(parentDocumentId);
            String[] columns = documentColumns(projection);
            MatrixCursor cursor = new MatrixCursor(columns);
            for (String childId : new ArrayList<>(parent.children)) {
                Node child = NODES.get(childId);
                if (child != null) addDocumentRow(cursor, columns, child);
            }
            return cursor;
        }
    }

    @Override
    public ParcelFileDescriptor openDocument(
            String documentId, String mode, CancellationSignal signal)
            throws FileNotFoundException {
        checkAccess();
        synchronized (NODES) {
            Node node = requireNode(documentId);
            if (ROOT_MIME.equals(node.mimeType)) {
                throw new FileNotFoundException("Cannot open a directory.");
            }
            if ("r".equals(mode) && truncateMetadataOnRead
                    && ("world.rstw".equals(node.name) || "world.rstw.bak".equals(node.name))) {
                try (java.io.FileOutputStream output = new java.io.FileOutputStream(node.file, false)) {
                    output.write(new byte[] {1, 2, 3});
                } catch (IOException error) {
                    throw new FileNotFoundException("Could not inject truncated metadata: " + error.getMessage());
                }
            }
            if (!"r".equals(mode) && failWrite && node.name.endsWith(".tmp")) {
                throw new FileNotFoundException("Injected temporary-document write failure.");
            }
            if (!"r".equals(mode) && failSync && node.name.endsWith(".tmp")) {
                try {
                    ParcelFileDescriptor[] pipe = ParcelFileDescriptor.createPipe();
                    pendingPipeReadEnd = pipe[0];
                    return pipe[1];
                } catch (IOException error) {
                    throw new FileNotFoundException("Could not create sync-failure pipe: "
                            + error.getMessage());
                }
            }
            int flags = "r".equals(mode)
                    ? ParcelFileDescriptor.MODE_READ_ONLY
                    : ParcelFileDescriptor.MODE_WRITE_ONLY
                            | ParcelFileDescriptor.MODE_CREATE
                            | ParcelFileDescriptor.MODE_TRUNCATE;
            return ParcelFileDescriptor.open(node.file, flags);
        }
    }

    @Override
    public String createDocument(
            String parentDocumentId, String mimeType, String displayName)
            throws FileNotFoundException {
        checkAccess();
        synchronized (NODES) {
            if (readOnly) throw new FileNotFoundException("Injected read-only storage provider.");
            Node parent = requireNode(parentDocumentId);
            if (!ROOT_MIME.equals(parent.mimeType)) {
                throw new FileNotFoundException("Parent is not a directory.");
            }
            for (String childId : parent.children) {
                Node child = NODES.get(childId);
                if (child != null && displayName.equals(child.name)) {
                    throw new FileNotFoundException("Duplicate document name.");
                }
            }
            if (failCreate && displayName.endsWith(".tmp")) {
                throw new FileNotFoundException("Injected temporary-document creation failure.");
            }
            String id = "doc-" + NEXT_ID.getAndIncrement();
            boolean directory = ROOT_MIME.equals(mimeType);
            File file = directory ? new File(parent.file, id) : new File(parent.file, id + ".bin");
            if (directory ? !(file.isDirectory() || file.mkdirs()) : !createFile(file)) {
                throw new FileNotFoundException("Could not create backing test document.");
            }
            Node node = new Node(id, parentDocumentId, displayName, mimeType, file);
            NODES.put(id, node);
            parent.children.add(id);
            return id;
        }
    }

    @Override
    public String renameDocument(String documentId, String displayName)
            throws FileNotFoundException {
        checkAccess();
        synchronized (NODES) {
            Node node = requireNode(documentId);
            if (copyBackupRecovery && !displayName.endsWith(".bak")
                    && node.name.endsWith(".bak")) {
                Node parent = requireNode(node.parentId);
                String id = "doc-" + NEXT_ID.getAndIncrement();
                File copy = new File(parent.file, id + ".bin");
                try (java.io.FileInputStream input = new java.io.FileInputStream(node.file);
                     java.io.FileOutputStream output = new java.io.FileOutputStream(copy)) {
                    byte[] buffer = new byte[8192];
                    int count;
                    while ((count = input.read(buffer)) != -1) output.write(buffer, 0, count);
                } catch (IOException error) {
                    throw new FileNotFoundException("Could not inject backup recovery copy: "
                            + error.getMessage());
                }
                Node recovered = new Node(id, node.parentId, displayName, node.mimeType, copy);
                NODES.put(id, recovered);
                parent.children.add(id);
                return id;
            }
            if (partialBackupMove && displayName.endsWith(".bak")
                    && !node.name.endsWith(".bak")) {
                Node parent = requireNode(node.parentId);
                String id = "doc-" + NEXT_ID.getAndIncrement();
                File copy = new File(parent.file, id + ".bin");
                try (java.io.FileInputStream input = new java.io.FileInputStream(node.file);
                     java.io.FileOutputStream output = new java.io.FileOutputStream(copy)) {
                    byte[] prefix = new byte[3];
                    int count = input.read(prefix);
                    if (count > 0) output.write(prefix, 0, count);
                } catch (IOException error) {
                    throw new FileNotFoundException("Could not inject partial backup copy: "
                            + error.getMessage());
                }
                Node backup = new Node(id, node.parentId, displayName, node.mimeType, copy);
                NODES.put(id, backup);
                parent.children.add(id);
                throw new FileNotFoundException("Injected partial copy-before-delete backup rename.");
            }
            if (failBackupMove && displayName.endsWith(".bak")
                    && !node.name.endsWith(".bak")) {
                throw new FileNotFoundException("Injected original-to-backup rename failure.");
            }
            if (nullInstall && !displayName.endsWith(".tmp") && node.name.endsWith(".tmp")) {
                return null;
            }
            if (failInstall && !displayName.endsWith(".tmp") && node.name.endsWith(".tmp")) {
                throw new FileNotFoundException("Injected staged-document install failure.");
            }
            if (failRollback && !displayName.endsWith(".bak") && node.name.endsWith(".bak")) {
                throw new FileNotFoundException("Injected backup rollback failure.");
            }
            Node parent = requireNode(node.parentId);
            for (String childId : parent.children) {
                Node child = NODES.get(childId);
                if (child != null && child != node && displayName.equals(child.name)) {
                    throw new FileNotFoundException("Rename target already exists.");
                }
            }
            node.name = displayName;
            return node.id;
        }
    }

    @Override
    public void deleteDocument(String documentId) throws FileNotFoundException {
        checkAccess();
        synchronized (NODES) {
            Node node = requireNode(documentId);
            if (failBackupDelete && node.name.endsWith(".bak")) {
                throw new FileNotFoundException("Injected backup cleanup failure.");
            }
            for (String childId : new ArrayList<>(node.children)) {
                deleteDocument(childId);
            }
            Node parent = node.parentId == null ? null : NODES.get(node.parentId);
            if (parent != null) parent.children.remove(node.id);
            NODES.remove(node.id);
            deleteRecursively(node.file);
        }
    }

    @Override
    public boolean isChildDocument(String parentDocumentId, String documentId) {
        synchronized (NODES) {
            Node node = NODES.get(documentId);
            while (node != null && node.parentId != null) {
                if (parentDocumentId.equals(node.parentId)) return true;
                node = NODES.get(node.parentId);
            }
            return false;
        }
    }

    private static Cursor documentCursor(Node node, String[] projection) {
        String[] columns = documentColumns(projection);
        MatrixCursor cursor = new MatrixCursor(columns);
        addDocumentRow(cursor, columns, node);
        return cursor;
    }

    private static String[] documentColumns(String[] projection) {
        return projection == null ? new String[] {
                DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_MIME_TYPE,
                DocumentsContract.Document.COLUMN_FLAGS,
                DocumentsContract.Document.COLUMN_SIZE,
                DocumentsContract.Document.COLUMN_LAST_MODIFIED
        } : projection;
    }

    private static void addDocumentRow(MatrixCursor cursor, String[] columns, Node node) {
        MatrixCursor.RowBuilder row = cursor.newRow();
        for (String column : columns) {
            if (DocumentsContract.Document.COLUMN_DOCUMENT_ID.equals(column)) {
                row.add(nullDocumentId ? null : node.id);
            }
            else if (DocumentsContract.Document.COLUMN_DISPLAY_NAME.equals(column)) {
                row.add(nullChunkDisplayName && node.name.startsWith("chunk_") ? null : node.name);
            }
            else if (DocumentsContract.Document.COLUMN_MIME_TYPE.equals(column)) row.add(node.mimeType);
            else if (DocumentsContract.Document.COLUMN_FLAGS.equals(column)) row.add(0);
            else if (DocumentsContract.Document.COLUMN_SIZE.equals(column)) {
                row.add(node.file.isFile() ? node.file.length() : null);
            } else if (DocumentsContract.Document.COLUMN_LAST_MODIFIED.equals(column)) {
                row.add(node.file.lastModified());
            } else row.add(null);
        }
    }

    private static Node requireNode(String id) throws FileNotFoundException {
        Node node = NODES.get(id);
        if (node == null) throw new FileNotFoundException("Unknown test document: " + id);
        return node;
    }

    private static boolean createFile(File file) throws FileNotFoundException {
        try {
            File parent = file.getParentFile();
            if (parent != null && !parent.isDirectory()
                    && !parent.mkdirs() && !parent.isDirectory()) {
                throw new IOException("Backing document parent is not a directory: " + parent);
            }
            // A provider may retry a create after an interrupted DocumentsContract call.
            // Treat an already-created regular file as the same successful document creation.
            return file.isFile() || file.createNewFile();
        } catch (IOException error) {
            FileNotFoundException failure =
                    new FileNotFoundException("Could not create backing test document: "
                            + error.getMessage());
            failure.initCause(error);
            throw failure;
        }
    }

    private static void deleteRecursively(File file) {
        if (file == null || !file.exists()) return;
        File[] children = file.listFiles();
        if (children != null) {
            for (File child : children) deleteRecursively(child);
        }
        file.delete();
    }
}
