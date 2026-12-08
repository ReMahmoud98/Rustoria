package dev.rustoria.app;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.fail;

import java.io.IOException;

import org.junit.Test;

/** JVM-only guards for Android SAF file-size policy shared with Rust codecs. */
public final class WorldDocumentStorageLimitsTest {
    @Test
    public void playerGenerationFilesHaveTheSameBoundOnWriteAndRead() throws Exception {
        String player = "g17_player.rply";
        assertEquals(1, WorldDocumentStorage.minimumFileBytes(player));
        assertEquals(4_096, WorldDocumentStorage.maximumFileBytes(player));
    }

    @Test
    public void generationMetadataAndChunkLimitsMatchTheAndroidStorageContract()
            throws Exception {
        assertEquals(19, WorldDocumentStorage.minimumFileBytes("g17_world.rstw"));
        assertEquals(512, WorldDocumentStorage.maximumFileBytes("g17_world.rstw"));
        assertEquals(18 + 16 * 256 * 16 * 2,
                WorldDocumentStorage.minimumFileBytes("g17_chunk_-8_5.rstc"));
        assertEquals(2 * 1024 * 1024,
                WorldDocumentStorage.maximumFileBytes("g17_chunk_-8_5.rstc"));
    }

    @Test
    public void unsupportedNamesAreRejectedByBothBounds() throws Exception {
        for (boolean maximum : new boolean[] {false, true}) {
            try {
                if (maximum) {
                    WorldDocumentStorage.maximumFileBytes("../world");
                } else {
                    WorldDocumentStorage.minimumFileBytes("../world");
                }
                fail("Expected unsupported logical name to be rejected");
            } catch (IOException expected) {
                // Expected: names cannot escape the SAF world directory.
            }
        }
    }
}
