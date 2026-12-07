package dev.rustoria.app;

/** Pure frame-interval estimation shared by the GL renderer and JVM tests. */
final class FramePacing {
    private static final long MIN_TARGET_INTERVAL_NANOS = 4_000_000L;
    private static final long MAX_TARGET_INTERVAL_NANOS = 100_000_000L;
    private static final long MAX_FRAME_INTERVAL_NANOS = 250_000_000L;

    private FramePacing() { }

    /**
     * Estimates the elapsed frame interval without losing a long Choreographer
     * timestamp gap when callbacks are coalesced after a UI-thread stall.
     */
    static long estimateFrameInterval(
            long elapsedVsyncs, long targetIntervalNanos, long observedVsyncGapNanos) {
        if (elapsedVsyncs <= 0
                || targetIntervalNanos < MIN_TARGET_INTERVAL_NANOS
                || targetIntervalNanos > MAX_TARGET_INTERVAL_NANOS) {
            return 0L;
        }
        long maximumIntervals = MAX_FRAME_INTERVAL_NANOS / targetIntervalNanos;
        long elapsedVsyncInterval = elapsedVsyncs >= maximumIntervals
                ? MAX_FRAME_INTERVAL_NANOS
                : targetIntervalNanos * elapsedVsyncs;
        long observedGap = Math.max(0L,
                Math.min(observedVsyncGapNanos, MAX_FRAME_INTERVAL_NANOS));
        return Math.max(elapsedVsyncInterval, observedGap);
    }
}
