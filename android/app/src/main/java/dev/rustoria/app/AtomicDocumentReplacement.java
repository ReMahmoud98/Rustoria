package dev.rustoria.app;

import java.io.IOException;

/**
 * Provider-independent transaction coordinator for replacing one SAF document.
 *
 * The operations adapter owns document lookup, durable staging and provider-specific
 * rename/delete calls. This class owns ordering and rollback guarantees.
 */
final class AtomicDocumentReplacement<T> {
    interface Operations<T> {
        T find(String name) throws IOException;
        void validate(T document, String name) throws IOException;
        T createAndWrite(String name, byte[] bytes) throws IOException;
        T rename(T document, String newName) throws IOException;
        void delete(T document) throws IOException;
        void deleteQuietly(T document);
    }

    private final Operations<T> operations;

    AtomicDocumentReplacement(Operations<T> operations) {
        this.operations = operations;
    }

    void recover(String name) throws IOException {
        T current = operations.find(name);
        T backup = operations.find(name + ".bak");
        // A target may be a partial copy left by a provider whose rename is
        // implemented as copy/delete. Do not read it or overwrite either side
        // until a separate validation/recovery procedure can identify the
        // complete document.
        if (current != null && backup != null) {
            throw ambiguousRecoveryPair();
        }
        if (current != null || backup == null) return;
        // Validate the only available recovery copy before changing its name.
        // A truncated backup must remain available for manual recovery rather
        // than being promoted to the primary document.
        operations.validate(backup, name);
        if (operations.rename(backup, name) == null) {
            throw new IOException("The previous save is recoverable as " + name
                    + ".bak, but the provider could not restore it.");
        }
        // Some providers implement rename as copy/delete. Confirm that the
        // backup actually disappeared before allowing the caller to read the
        // restored target; a successful return alone is not sufficient.
        T restored = operations.find(name);
        T remainingBackup = operations.find(name + ".bak");
        if (restored != null && remainingBackup != null) {
            throw ambiguousRecoveryPair();
        }
        if (restored == null) {
            throw new IOException("The previous save remains recoverable as " + name
                    + ".bak, but the provider did not publish the restored file.");
        }
    }

    void replace(String name, byte[] bytes) throws IOException {
        if (bytes == null) throw new IOException("Cannot write null file data.");
        recover(name);

        String temporaryName = name + ".tmp";
        String backupName = name + ".bak";
        T current = operations.find(name);
        T backup = operations.find(backupName);
        // A target and backup together are ambiguous: SAF providers may implement
        // rename as copy/delete, so the target could be a partially copied document.
        // Never discard the only known previous copy merely because the target exists.
        if (current != null && backup != null) {
            throw ambiguousRecoveryPair();
        }
        // Never overwrite an existing target whose contents fail the format
        // bounds check. Validation happens before staging or moving anything.
        if (current != null) operations.validate(current, name);
        T temporary = operations.find(temporaryName);
        if (temporary != null) operations.delete(temporary);

        temporary = operations.createAndWrite(temporaryName, bytes);
        if (temporary == null) throw new IOException("Could not create temporary save file.");

        // Re-query after staging as another app/provider actor may have changed
        // the directory while the temporary document was being written.
        try {
            current = operations.find(name);
            backup = operations.find(backupName);
            if (current != null && backup != null) {
                throw ambiguousRecoveryPair();
            }
            if (backup != null) {
                throw new IOException("A recovery backup appeared while staging; "
                        + "refusing to overwrite it.");
            }
        } catch (IOException error) {
            operations.deleteQuietly(temporary);
            throw error;
        }

        boolean oldMoved = false;
        if (current != null) {
            try {
                T moved = operations.rename(current, backupName);
                if (moved == null) {
                    operations.deleteQuietly(temporary);
                    throw new IOException("Storage provider cannot safely stage the previous save.");
                }
                backup = moved;
                oldMoved = true;
            } catch (IOException error) {
                operations.deleteQuietly(temporary);
                throw error;
            }
        }

        T installed;
        try {
            installed = operations.rename(temporary, name);
        } catch (IOException installError) {
            rollback(name, backupName, backup, oldMoved, installError);
            operations.deleteQuietly(temporary);
            throw installError;
        }
        if (installed == null) {
            IOException installError =
                    new IOException("Storage provider could not finalize the new save.");
            rollback(name, backupName, backup, oldMoved, installError);
            operations.deleteQuietly(temporary);
            throw installError;
        }

        if (oldMoved) {
            try {
                operations.delete(backup);
            } catch (IOException cleanupError) {
                throw new IOException("The new save was installed, but the provider could not "
                        + "confirm removal of the previous backup. Reads will refuse to choose "
                        + "between the target and backup until storage is checked.", cleanupError);
            }
        }
    }

    private static IOException ambiguousRecoveryPair() {
        return new IOException("Both the save file and its recovery backup exist; "
                + "refusing to replace either until the pair can be verified safely.");
    }

    private void rollback(
            String name, String backupName, T backup,
            boolean oldMoved, IOException installError) throws IOException {
        if (!oldMoved) return;
        try {
            T restored = operations.rename(backup, name);
            if (restored == null) {
                throw new IOException("The previous save remains recoverable as "
                        + backupName + ".");
            }
        } catch (IOException rollbackError) {
            installError.addSuppressed(rollbackError);
            throw new IOException("Save replacement failed. The previous file remains at "
                    + backupName + " if the provider did not complete rollback.", installError);
        }
    }
}
