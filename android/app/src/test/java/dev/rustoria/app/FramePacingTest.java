package dev.rustoria.app;

import static org.junit.Assert.assertEquals;

import org.junit.Test;

public final class FramePacingTest {
    private static final long SIXTY_HZ_NANOS = 16_666_667L;

    @Test
    public void normalFrameUsesDisplayCadence() {
        assertEquals(SIXTY_HZ_NANOS,
                FramePacing.estimateFrameInterval(1, SIXTY_HZ_NANOS, SIXTY_HZ_NANOS));
    }

    @Test
    public void coalescedCallbackPreservesLongUiThreadStall() {
        assertEquals(200_000_000L,
                FramePacing.estimateFrameInterval(1, SIXTY_HZ_NANOS, 200_000_000L));
    }

    @Test
    public void delayedGlThreadAccountsForEveryElapsedVsync() {
        assertEquals(SIXTY_HZ_NANOS * 8,
                FramePacing.estimateFrameInterval(8, SIXTY_HZ_NANOS, SIXTY_HZ_NANOS));
    }

    @Test
    public void elapsedFrameEstimateIsCapped() {
        assertEquals(250_000_000L,
                FramePacing.estimateFrameInterval(Long.MAX_VALUE, SIXTY_HZ_NANOS, 0));
    }

    @Test
    public void invalidTargetsDoNotProduceAnEstimate() {
        assertEquals(0L, FramePacing.estimateFrameInterval(1, 0, 20_000_000L));
        assertEquals(0L, FramePacing.estimateFrameInterval(1, 100_000_001L, 20_000_000L));
        assertEquals(0L, FramePacing.estimateFrameInterval(0, SIXTY_HZ_NANOS, 20_000_000L));
    }
}
