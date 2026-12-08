package dev.rustoria.app;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.fail;

import java.io.IOException;

import org.junit.Test;

/** JVM-only guards for unpacking the Rust-owned SAF file-size contract. */
public final class WorldDocumentStorageLimitsTest {
    @Test
    public void decodesPlayerSnapshotBoundsFromTheRustPackedValue() throws Exception {
        long bounds = (1L << 32) | 4_096L;
        assertEquals(1, WorldDocumentStorage.minimumFileBytesFromPackedBounds(bounds));
        assertEquals(4_096, WorldDocumentStorage.maximumFileBytesFromPackedBounds(bounds));
    }

    @Test
    public void decodesChunkBoundsWithoutLosingTheUnsignedMaximum() throws Exception {
        long bounds = (32_786L << 32) | (2L * 1024L * 1024L);
        assertEquals(32_786, WorldDocumentStorage.minimumFileBytesFromPackedBounds(bounds));
        assertEquals(2 * 1024 * 1024,
                WorldDocumentStorage.maximumFileBytesFromPackedBounds(bounds));
    }

    @Test
    public void rejectsTheZeroSentinelForUnsupportedNames() throws Exception {
        try {
            WorldDocumentStorage.minimumFileBytesFromPackedBounds(0L);
            fail("Expected unsupported logical name to be rejected");
        } catch (IOException expected) {
            // Rust uses zero to indicate an unsupported logical name.
        }
        try {
            WorldDocumentStorage.maximumFileBytesFromPackedBounds(0L);
            fail("Expected unsupported logical name to be rejected");
        } catch (IOException expected) {
            // Rust uses zero to indicate an unsupported logical name.
        }
    }
}
