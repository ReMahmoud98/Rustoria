package dev.rustoria.app;

import java.util.HashSet;

/**
 * Serialized Java owner for one Rust terrain session.
 * Call tick and drain events from the engine owner thread. GLES uploads and
 * GPU deletion must run on the thread that owns the current GLES context.
 */
public final class NativeTerrainBridge implements AutoCloseable {
    static final int MAX_PACKED_MESH_BYTES_PER_CHUNK = 1_500_000;
    private long handle;
    private Thread ownerThread;
    private final HashSet<Long> activeSaveTickets = new HashSet<>();

    static {
        System.loadLibrary("rustoria_engine");
    }

    public NativeTerrainBridge(long seed) {
        handle = nativeCreate(seed);
        if (handle == 0L) throw new IllegalStateException("Could not create native terrain session");
    }

    /**
     * Opens the selected world through Android SAF. Existing committed saves
     * are loaded by Rust; an empty world folder starts a new unsaved session.
     * Invalid existing saves fail instead of being replaced.
     */
    public NativeTerrainBridge(WorldDocumentStorage storage, long seed) {
        if (storage == null) throw new IllegalArgumentException("storage must not be null");
        handle = nativeCreateFromStorage(storage, seed);
        if (handle == 0L) {
            throw new IllegalStateException(
                    "Could not open or initialize the Rust world session. Existing saves were not replaced.");
        }
    }

    /** Advances bounded terrain streaming and returns Rust's mesh-upload allowance. */
    public synchronized int tick(int centerChunkX, int centerChunkZ,
            long frameIntervalNanos, long targetFrameNanos) {
        requireOwnerThread();
        return nativeTick(requireHandle(), centerChunkX, centerChunkZ,
                frameIntervalNanos, targetFrameNanos);
    }

    /** Copies packed XYZ/RGB bytes into a reusable direct buffer; returns byte count or zero. */
    public synchronized int nextMeshUploadInto(int[] positionOut, java.nio.ByteBuffer output) {
        requireOwnerThread();
        checkPosition(positionOut);
        if (output == null || !output.isDirect() || output.capacity() < MAX_PACKED_MESH_BYTES_PER_CHUNK)
            throw new IllegalArgumentException("output must be a direct buffer of at least " + MAX_PACKED_MESH_BYTES_PER_CHUNK + " bytes");
        return nativeNextMeshUploadInto(requireHandle(), positionOut, output);
    }

    /** Call only after the GLES upload has succeeded. */
    public synchronized boolean acknowledgeMeshUpload(int chunkX, int chunkZ) {
        requireOwnerThread();
        return nativeAcknowledgeMeshUpload(requireHandle(), chunkX, chunkZ);
    }

    /** Call when the renderer evicts a GPU buffer to free memory. */
    public synchronized boolean releaseMeshUpload(int chunkX, int chunkZ) {
        requireOwnerThread();
        return nativeReleaseMeshUpload(requireHandle(), chunkX, chunkZ);
    }

    /** Returns 1 when a removal was copied, 0 when empty, or -1 on delivery failure. */
    public synchronized int nextGpuRemoval(int[] positionOut) {
        requireOwnerThread();
        checkPosition(positionOut);
        return nativeNextGpuRemoval(requireHandle(), positionOut);
    }

    /** Acknowledges a GPU removal only after GLES deletion succeeds. */
    public synchronized boolean acknowledgeGpuRemoval(int chunkX, int chunkZ) {
        requireOwnerThread();
        return nativeAcknowledgeGpuRemoval(requireHandle(), chunkX, chunkZ);
    }

    /** Records a single observed GL draw-to-draw interval in nanoseconds. */
    public synchronized boolean recordFrameInterval(long intervalNanos) {
        requireOwnerThread();
        return nativeRecordFrameInterval(requireHandle(), intervalNanos);
    }

    /** [samples, average microseconds, worst microseconds, estimated FPS × 1000]. */
    public synchronized int[] frameMetrics() {
        requireOwnerThread();
        return nativeFrameMetrics(requireHandle());
    }

    /** [chunk, mesh, particle, worker-estimate, total bytes, loaded chunks, meshes]. */
    public synchronized int[] memoryStats() {
        requireOwnerThread();
        return nativeMemoryStats(requireHandle());
    }

    /** Updates the persisted first-person view angles on the Rust owner thread. */
    public synchronized boolean setPlayerViewRotation(float yawDegrees, float pitchDegrees) {
        requireOwnerThread();
        return nativeSetPlayerViewRotation(requireHandle(), yawDegrees, pitchDegrees);
    }

    /** Returns [x, y, z, yawDegrees, pitchDegrees] from the authoritative Rust session. */
    public synchronized float[] playerPose() {
        requireOwnerThread();
        float[] pose = nativePlayerPose(requireHandle());
        if (pose == null || pose.length != 5) {
            throw new IllegalStateException("Could not read the Rust player pose");
        }
        return pose;
    }

    /** Returns the normalized world-space look direction used for block targeting. */
    public synchronized float[] playerViewDirection() {
        requireOwnerThread();
        float[] direction = nativePlayerViewDirection(requireHandle());
        if (direction == null || direction.length != 3) {
            throw new IllegalStateException("Could not read the Rust player view direction");
        }
        return direction;
    }

    /** Advances bounded Rust player physics; delta is clamped by the engine. */
    public synchronized boolean stepPlayerMovement(
            float strafe, float forward, boolean jump, float deltaSeconds) {
        requireOwnerThread();
        return nativeStepPlayerMovement(requireHandle(), strafe, forward, jump, deltaSeconds);
    }

    /** Returns the targeted block position [x, y, z], or null when the crosshair hits no block. */
    public synchronized int[] targetedBlockPosition() {
        requireOwnerThread();
        int[] position = nativeTargetedBlockPosition(requireHandle());
        if (position != null && position.length != 3) {
            throw new IllegalStateException("Could not read the Rust targeted block position");
        }
        return position;
    }

    /** Breaks the crosshair-targeted block using Rust game rules and inventory. */
    public synchronized boolean breakTargetedBlock() {
        requireOwnerThread();
        return nativeBreakTargetedBlock(requireHandle());
    }

    /** Places the selected hotbar item against the targeted face using Rust rules. */
    public synchronized boolean placeSelectedBlock() {
        requireOwnerThread();
        return nativePlaceSelectedBlock(requireHandle());
    }

    /** Selects a persistent hotbar slot; Rust validates the slot range. */
    public synchronized boolean selectHotbarSlot(int slot) {
        requireOwnerThread();
        return nativeSelectHotbarSlot(requireHandle(), slot);
    }

    /** Consumes food from the selected hotbar slot under Rust hunger rules. */
    public synchronized boolean consumeSelectedFood() {
        requireOwnerThread();
        return nativeConsumeSelectedFood(requireHandle());
    }

    /**
     * Captures an immutable world snapshot on the engine owner thread.
     * Reasons: 0 autosave, 1 pause, 2 close. Returns zero when already clean
     * or when a coalesced request is waiting for the current writer.
     */
    public synchronized long prepareSave(int reason) {
        requireOwnerThread();
        long ticket = nativePrepareSave(requireHandle(), reason);
        if (ticket == -1L) {
            throw new IllegalStateException("Could not prepare world save snapshot");
        }
        if (ticket > 0L && !activeSaveTickets.add(ticket)) {
            throw new IllegalStateException("Native save ticket was unexpectedly reused");
        }
        return ticket;
    }

    /** Called by the single background storage executor, never by the GL thread. */
    static int commitSaveSnapshot(long ticket, WorldDocumentStorage storage) {
        if (ticket <= 0L || storage == null) return -1;
        return nativeCommitSaveSnapshot(ticket, storage);
    }

    /**
     * Completes a worker result on the same owner thread that calls tick().
     * A failed commit leaves the session dirty and retryable.
     */
    public synchronized boolean completeSave(long ticket, boolean succeeded) {
        requireOwnerThread();
        if (!activeSaveTickets.remove(ticket)) return false;
        return nativeCompleteSave(requireHandle(), ticket, succeeded);
    }

    private static void checkPosition(int[] positionOut) {
        if (positionOut == null || positionOut.length < 2)
            throw new IllegalArgumentException("positionOut must contain chunk X and Z");
    }

    private void requireOwnerThread() {
        Thread current = Thread.currentThread();
        if (ownerThread == null) {
            ownerThread = current;
        } else if (ownerThread != current) {
            throw new IllegalStateException("Terrain session calls must stay on its first engine thread");
        }
    }

    private long requireHandle() {
        if (handle == 0L) throw new IllegalStateException("Native terrain session is closed");
        return handle;
    }

    @Override
    public synchronized void close() {
        requireOwnerThread();
        if (!activeSaveTickets.isEmpty()) {
            throw new IllegalStateException("World storage must finish before closing the native session");
        }
        if (handle != 0L) {
            long closing = handle;
            handle = 0L;
            nativeDestroy(closing);
        }
    }

    private static native long nativeCreate(long seed);
    private static native long nativeCreateFromStorage(WorldDocumentStorage storage, long seed);
    private static native void nativeDestroy(long handle);
    private static native boolean nativeSetPlayerViewRotation(long handle, float yawDegrees, float pitchDegrees);
    private static native float[] nativePlayerPose(long handle);
    private static native float[] nativePlayerViewDirection(long handle);
    private static native boolean nativeStepPlayerMovement(long handle, float strafe, float forward,
            boolean jump, float deltaSeconds);
    private static native int[] nativeTargetedBlockPosition(long handle);
    private static native boolean nativeBreakTargetedBlock(long handle);
    private static native boolean nativePlaceSelectedBlock(long handle);
    private static native boolean nativeSelectHotbarSlot(long handle, int slot);
    private static native boolean nativeConsumeSelectedFood(long handle);
    private static native long nativePrepareSave(long handle, int reason);
    private static native int nativeCommitSaveSnapshot(long ticket, WorldDocumentStorage storage);
    private static native boolean nativeCompleteSave(long handle, long ticket, boolean succeeded);
    private static native int nativeTick(long handle, int centerX, int centerZ,
            long frameIntervalNanos, long targetFrameNanos);
    private static native int nativeNextMeshUploadInto(long handle, int[] positionOut, java.nio.ByteBuffer output);
    private static native boolean nativeAcknowledgeMeshUpload(long handle, int x, int z);
    private static native boolean nativeReleaseMeshUpload(long handle, int x, int z);
    private static native int nativeNextGpuRemoval(long handle, int[] positionOut);
    private static native boolean nativeAcknowledgeGpuRemoval(long handle, int x, int z);
    private static native int[] nativeMemoryStats(long handle);
    private static native int[] nativeFrameMetrics(long handle);
    private static native boolean nativeRecordFrameInterval(long handle, long intervalNanos);
}
