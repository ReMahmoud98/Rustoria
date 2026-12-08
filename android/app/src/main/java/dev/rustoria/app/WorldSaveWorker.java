package dev.rustoria.app;

import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;

/**
 * One bounded SAF writer shared by active world sessions.
 *
 * Capture and completion stay on each NativeTerrainBridge owner thread. Only
 * the immutable native snapshot commit runs here, with a fresh JNI environment
 * on this worker thread. Completion callbacks also run here; callers must
 * marshal bridge.completeSave(ticket, result) back to its owner thread.
 */
final class WorldSaveWorker implements AutoCloseable {
    interface Completion {
        void onComplete(long ticket, boolean succeeded);
    }

    private final ThreadPoolExecutor executor = new ThreadPoolExecutor(
            1,
            1,
            0L,
            TimeUnit.MILLISECONDS,
            new ArrayBlockingQueue<>(1),
            runnable -> {
                Thread thread = new Thread(runnable, "Rustoria-SAF-Writer");
                thread.setDaemon(true);
                return thread;
            },
            new ThreadPoolExecutor.AbortPolicy());

    /**
     * Enqueues one immutable snapshot. A false return means the bounded worker
     * is full or shutting down; the caller must complete the ticket as failed
     * on the bridge owner thread so it remains retryable.
     */
    boolean submit(
            long ticket,
            WorldDocumentStorage storage,
            Completion completion) {
        if (ticket == 0L || storage == null || completion == null) return false;
        try {
            executor.execute(() -> {
                boolean succeeded = false;
                try {
                    succeeded = NativeTerrainBridge.commitSaveSnapshot(ticket, storage) == 0;
                } catch (RuntimeException | LinkageError ignored) {
                    // Keep the previous manifest authoritative; owner-thread
                    // completion will leave the session dirty for a later retry.
                }
                completion.onComplete(ticket, succeeded);
            });
            return true;
        } catch (RejectedExecutionException rejected) {
            return false;
        }
    }

    /** Enqueues an immutable built-in gameplay snapshot for background SAF commit. */
    boolean submitGameplay(
            long ticket,
            WorldDocumentStorage storage,
            Completion completion) {
        if (ticket <= 0L || storage == null || completion == null) return false;
        try {
            executor.execute(() -> {
                boolean succeeded = false;
                try {
                    succeeded = NativeTerrainBridge.commitGameplaySaveSnapshot(ticket, storage);
                } catch (RuntimeException | LinkageError ignored) {
                    // The previous manifest remains authoritative; owner-thread completion
                    // frees the ticket without acknowledging any chunk revisions.
                }
                completion.onComplete(ticket, succeeded);
            });
            return true;
        } catch (RejectedExecutionException rejected) {
            return false;
        }
    }

    /** Stops accepting work but lets any active atomic save finish normally. */
    @Override
    public void close() {
        executor.shutdown();
    }

    /**
     * Waits for all accepted writes after close(). A timeout does not interrupt
     * a provider operation; the caller must not destroy a session with a live
     * ticket until its completion has been delivered on the owner thread.
     */
    boolean awaitTermination(long timeout, TimeUnit unit) throws InterruptedException {
        return executor.awaitTermination(timeout, unit);
    }
}
