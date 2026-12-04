package dev.rustoria.app;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.fail;

import java.io.IOException;
import java.util.HashMap;
import java.util.Map;

import org.junit.Test;

public final class AtomicDocumentReplacementTest {
    private static final String TARGET = "world.rstw";
    private static final byte[] OLD_DATA = new byte[] {1, 2, 3};
    private static final byte[] NEW_DATA = new byte[] {4, 5, 6};

    private static final class Document {
        final String name;
        final byte[] bytes;

        Document(String name, byte[] bytes) {
            this.name = name;
            this.bytes = bytes.clone();
        }
    }

    private static final class FakeOperations
            implements AtomicDocumentReplacement.Operations<Document> {
        final Map<String, Document> documents = new HashMap<>();
        boolean failInstall;
        boolean failRollback;
        boolean failStage;
        boolean failMoveCurrent;
        boolean failTempDelete;
        boolean failBackupDelete;
        boolean returnNullInstall;
        boolean createBackupDuringStage;
        boolean copyBackupOnRecovery;

        @Override
        public Document find(String name) {
            return documents.get(name);
        }

        @Override
        public void validate(Document document, String name) throws IOException {
            if (document.bytes.length != 3) {
                throw new IOException("injected invalid document contents");
            }
        }

        @Override
        public Document createAndWrite(String name, byte[] bytes) throws IOException {
            if (failStage) throw new IOException("injected stage failure");
            Document document = new Document(name, bytes);
            documents.put(name, document);
            if (createBackupDuringStage) {
                documents.put(TARGET + ".bak",
                        new Document(TARGET + ".bak", new byte[] {7, 7, 7}));
            }
            return document;
        }

        @Override
        public Document rename(Document document, String newName) throws IOException {
            if ((TARGET + ".bak").equals(newName) && document.name.equals(TARGET) && failMoveCurrent) {
                throw new IOException("injected original-to-backup failure");
            }
            if (TARGET.equals(newName) && document.name.endsWith(".tmp") && returnNullInstall) {
                return null;
            }
            if (TARGET.equals(newName) && document.name.endsWith(".tmp") && failInstall) {
                throw new IOException("injected install failure");
            }
            if (TARGET.equals(newName) && document.name.endsWith(".bak") && failRollback) {
                throw new IOException("injected rollback failure");
            }
            if (TARGET.equals(newName) && document.name.endsWith(".bak")
                    && copyBackupOnRecovery) {
                Document copied = new Document(newName, document.bytes);
                documents.put(newName, copied);
                return copied;
            }
            documents.remove(document.name);
            Document renamed = new Document(newName, document.bytes);
            documents.put(newName, renamed);
            return renamed;
        }

        @Override
        public void delete(Document document) throws IOException {
            if (document.name.endsWith(".tmp") && failTempDelete) {
                throw new IOException("injected stale-temp cleanup failure");
            }
            if (document.name.endsWith(".bak") && failBackupDelete) {
                throw new IOException("injected stale-backup cleanup failure");
            }
            documents.remove(document.name);
        }

        @Override
        public void deleteQuietly(Document document) {
            if (document != null) documents.remove(document.name);
        }
    }

    @Test
    public void successfulReplacementPublishesNewDocumentAndRemovesBackup() throws Exception {
        FakeOperations ops = new FakeOperations();
        ops.documents.put(TARGET, new Document(TARGET, OLD_DATA));

        new AtomicDocumentReplacement<>(ops).replace(TARGET, NEW_DATA);

        assertArrayEquals(NEW_DATA, ops.documents.get(TARGET).bytes);
        assertFalse(ops.documents.containsKey(TARGET + ".bak"));
        assertFalse(ops.documents.containsKey(TARGET + ".tmp"));
    }

    @Test
    public void failedInstallRollsBackToPreviousCompleteFile() throws Exception {
        FakeOperations ops = new FakeOperations();
        ops.documents.put(TARGET, new Document(TARGET, OLD_DATA));
        ops.failInstall = true;

        try {
            new AtomicDocumentReplacement<>(ops).replace(TARGET, NEW_DATA);
            fail("Expected install failure");
        } catch (IOException expected) {
            assertEquals("injected install failure", expected.getMessage());
        }

        assertArrayEquals(OLD_DATA, ops.documents.get(TARGET).bytes);
        assertNull(ops.documents.get(TARGET + ".bak"));
        assertNull(ops.documents.get(TARGET + ".tmp"));
    }

    @Test
    public void failedRollbackKeepsBackupRecoverable() throws Exception {
        FakeOperations ops = new FakeOperations();
        ops.documents.put(TARGET, new Document(TARGET, OLD_DATA));
        ops.failInstall = true;
        ops.failRollback = true;

        try {
            new AtomicDocumentReplacement<>(ops).replace(TARGET, NEW_DATA);
            fail("Expected install and rollback failure");
        } catch (IOException expected) {
            assertNotNull(expected.getCause());
        }

        assertNotNull(ops.documents.get(TARGET + ".bak"));
        assertNotNull(ops.documents.get(TARGET + ".tmp"));
        ops.documents.remove(TARGET + ".tmp");
        ops.failInstall = false;
        ops.failRollback = false;
        new AtomicDocumentReplacement<>(ops).recover(TARGET);
        assertArrayEquals(OLD_DATA, ops.documents.get(TARGET).bytes);
        assertFalse(ops.documents.containsKey(TARGET + ".bak"));
    }

    @Test
    public void stagingFailureLeavesOriginalUntouched() throws Exception {
        FakeOperations ops = new FakeOperations();
        ops.documents.put(TARGET, new Document(TARGET, OLD_DATA));
        ops.failStage = true;

        try {
            new AtomicDocumentReplacement<>(ops).replace(TARGET, NEW_DATA);
            fail("Expected staging failure");
        } catch (IOException expected) {
            assertEquals("injected stage failure", expected.getMessage());
        }

        assertArrayEquals(OLD_DATA, ops.documents.get(TARGET).bytes);
    }

    @Test
    public void recoveryRejectsTargetAndBackupPairWithoutChangingEither() throws Exception {
        FakeOperations ops = new FakeOperations();
        byte[] targetBytes = new byte[] {9, 9, 9};
        byte[] backupBytes = OLD_DATA.clone();
        ops.documents.put(TARGET, new Document(TARGET, targetBytes));
        ops.documents.put(TARGET + ".bak", new Document(TARGET + ".bak", backupBytes));

        try {
            new AtomicDocumentReplacement<>(ops).recover(TARGET);
            fail("Expected ambiguous target/backup recovery to be rejected");
        } catch (IOException expected) {
            assertEquals("Both the save file and its recovery backup exist; "
                    + "refusing to replace either until the pair can be verified safely.",
                    expected.getMessage());
        }

        assertArrayEquals(targetBytes, ops.documents.get(TARGET).bytes);
        assertArrayEquals(backupBytes, ops.documents.get(TARGET + ".bak").bytes);
    }

    @Test
    public void recoveryRejectsProviderCopyThatLeavesBackupBehind() throws Exception {
        FakeOperations ops = new FakeOperations();
        ops.documents.put(TARGET + ".bak", new Document(TARGET + ".bak", OLD_DATA));
        ops.copyBackupOnRecovery = true;

        try {
            new AtomicDocumentReplacement<>(ops).recover(TARGET);
            fail("Expected copy-style recovery leaving backup to be rejected");
        } catch (IOException expected) {
            assertEquals("Both the save file and its recovery backup exist; "
                    + "refusing to replace either until the pair can be verified safely.",
                    expected.getMessage());
        }

        assertArrayEquals(OLD_DATA, ops.documents.get(TARGET).bytes);
        assertArrayEquals(OLD_DATA, ops.documents.get(TARGET + ".bak").bytes);
    }

    @Test
    public void replacementRejectsTruncatedTargetBeforeStaging() throws Exception {
        FakeOperations ops = new FakeOperations();
        byte[] truncated = new byte[] {1};
        ops.documents.put(TARGET, new Document(TARGET, truncated));

        try {
            new AtomicDocumentReplacement<>(ops).replace(TARGET, NEW_DATA);
            fail("Expected invalid existing target to be rejected");
        } catch (IOException expected) {
            assertEquals("injected invalid document contents", expected.getMessage());
        }

        assertArrayEquals(truncated, ops.documents.get(TARGET).bytes);
        assertFalse(ops.documents.containsKey(TARGET + ".tmp"));
    }

    @Test
    public void recoveryRejectsTruncatedBackupWithoutRenamingIt() throws Exception {
        FakeOperations ops = new FakeOperations();
        byte[] truncated = new byte[] {1};
        ops.documents.put(TARGET + ".bak",
                new Document(TARGET + ".bak", truncated));

        try {
            new AtomicDocumentReplacement<>(ops).recover(TARGET);
            fail("Expected truncated backup to be rejected");
        } catch (IOException expected) {
            assertEquals("injected invalid document contents", expected.getMessage());
        }

        assertNull(ops.documents.get(TARGET));
        assertArrayEquals(truncated, ops.documents.get(TARGET + ".bak").bytes);
    }

    @Test
    public void recoveryRestoresBackupAndIsIdempotent() throws Exception {
        FakeOperations ops = new FakeOperations();
        ops.documents.put(TARGET + ".bak", new Document(TARGET + ".bak", OLD_DATA));
        AtomicDocumentReplacement<Document> replacement = new AtomicDocumentReplacement<>(ops);

        replacement.recover(TARGET);
        replacement.recover(TARGET);

        assertArrayEquals(OLD_DATA, ops.documents.get(TARGET).bytes);
        assertFalse(ops.documents.containsKey(TARGET + ".bak"));
    }
    @Test
    public void failureToMoveOriginalKeepsOriginalAndCleansStage() throws Exception {
        FakeOperations ops = new FakeOperations();
        ops.documents.put(TARGET, new Document(TARGET, OLD_DATA));
        ops.failMoveCurrent = true;

        try {
            new AtomicDocumentReplacement<>(ops).replace(TARGET, NEW_DATA);
            fail("Expected original-to-backup failure");
        } catch (IOException expected) {
            assertEquals("injected original-to-backup failure", expected.getMessage());
        }

        assertArrayEquals(OLD_DATA, ops.documents.get(TARGET).bytes);
        assertFalse(ops.documents.containsKey(TARGET + ".tmp"));
    }

    @Test
    public void staleTemporaryCleanupFailureDoesNotTouchOriginal() throws Exception {
        FakeOperations ops = new FakeOperations();
        ops.documents.put(TARGET, new Document(TARGET, OLD_DATA));
        ops.documents.put(TARGET + ".tmp", new Document(TARGET + ".tmp", new byte[] {9}));
        ops.failTempDelete = true;

        try {
            new AtomicDocumentReplacement<>(ops).replace(TARGET, NEW_DATA);
            fail("Expected stale-temp cleanup failure");
        } catch (IOException expected) {
            assertEquals("injected stale-temp cleanup failure", expected.getMessage());
        }

        assertArrayEquals(OLD_DATA, ops.documents.get(TARGET).bytes);
        assertNotNull(ops.documents.get(TARGET + ".tmp"));
    }

    @Test
    public void ambiguousTargetAndBackupArePreservedWithoutStartingReplacement()
            throws Exception {
        FakeOperations ops = new FakeOperations();
        ops.documents.put(TARGET, new Document(TARGET, OLD_DATA));
        ops.documents.put(TARGET + ".bak",
                new Document(TARGET + ".bak", new byte[] {8}));

        try {
            new AtomicDocumentReplacement<>(ops).replace(TARGET, NEW_DATA);
            fail("Expected ambiguous target/backup pair to be rejected");
        } catch (IOException expected) {
            assertEquals("Both the save file and its recovery backup exist; "
                    + "refusing to replace either until the pair can be verified safely.",
                    expected.getMessage());
        }

        assertArrayEquals(OLD_DATA, ops.documents.get(TARGET).bytes);
        assertArrayEquals(new byte[] {8}, ops.documents.get(TARGET + ".bak").bytes);
        assertFalse(ops.documents.containsKey(TARGET + ".tmp"));
    }

    @Test
    public void backupAppearingDuringStagingIsPreservedAndAbortsReplacement()
            throws Exception {
        FakeOperations ops = new FakeOperations();
        ops.documents.put(TARGET, new Document(TARGET, OLD_DATA));
        ops.createBackupDuringStage = true;

        try {
            new AtomicDocumentReplacement<>(ops).replace(TARGET, NEW_DATA);
            fail("Expected recovery backup appearing during staging to abort");
        } catch (IOException expected) {
            assertEquals("Both the save file and its recovery backup exist; "
                    + "refusing to replace either until the pair can be verified safely.",
                    expected.getMessage());
        }

        assertArrayEquals(OLD_DATA, ops.documents.get(TARGET).bytes);
        assertArrayEquals(new byte[] {7, 7, 7}, ops.documents.get(TARGET + ".bak").bytes);
        assertFalse(ops.documents.containsKey(TARGET + ".tmp"));
    }

    @Test
    public void backupCleanupFailureReportsCommittedButAmbiguousSave() throws Exception {
        FakeOperations ops = new FakeOperations();
        ops.documents.put(TARGET, new Document(TARGET, OLD_DATA));
        ops.failBackupDelete = true;

        try {
            new AtomicDocumentReplacement<>(ops).replace(TARGET, NEW_DATA);
            fail("Expected backup cleanup failure to be reported");
        } catch (IOException expected) {
            assertEquals("The new save was installed, but the provider could not "
                    + "confirm removal of the previous backup. Reads will refuse to choose "
                    + "between the target and backup until storage is checked.",
                    expected.getMessage());
            assertNotNull(expected.getCause());
        }

        assertArrayEquals(NEW_DATA, ops.documents.get(TARGET).bytes);
        assertArrayEquals(OLD_DATA, ops.documents.get(TARGET + ".bak").bytes);
    }

    @Test
    public void nullInstallResultRollsBackOriginal() throws Exception {
        FakeOperations ops = new FakeOperations();
        ops.documents.put(TARGET, new Document(TARGET, OLD_DATA));
        ops.returnNullInstall = true;

        try {
            new AtomicDocumentReplacement<>(ops).replace(TARGET, NEW_DATA);
            fail("Expected null install result to fail");
        } catch (IOException expected) {
            assertEquals("Storage provider could not finalize the new save.", expected.getMessage());
        }

        assertArrayEquals(OLD_DATA, ops.documents.get(TARGET).bytes);
        assertFalse(ops.documents.containsKey(TARGET + ".bak"));
        assertFalse(ops.documents.containsKey(TARGET + ".tmp"));
    }

}
