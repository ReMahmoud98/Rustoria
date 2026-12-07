package dev.rustoria.app;

/**
 * Serialized Java owner for one Rust terrain session.
 * Call tick and drain events from the engine owner thread. GLES uploads and
 * GPU deletion must run on the thread that owns the current GLES context.
 */
public final class NativeTerrainBridge implements AutoCloseable {
    static final int MAX_PACKED_MESH_BYTES_PER_CHUNK = 1_500_000;
    private long handle;
    private Thread ownerThread;
    private final java.nio.ByteBuffer gameplayState = java.nio.ByteBuffer
            .allocateDirect(67 * Float.BYTES).order(java.nio.ByteOrder.nativeOrder());

    static {
        System.loadLibrary("rustoria_engine");
    }

    public NativeTerrainBridge(long seed) {
        handle = nativeCreate(seed);
        if (handle == 0L) throw new IllegalStateException("Could not create native terrain session");
    }

    /** Opens the last committed stable world, or creates a new session if none exists. */
    public NativeTerrainBridge(long seed, WorldDocumentStorage storage) {
        if (storage == null) throw new IllegalArgumentException("storage must not be null");
        handle = nativeCreateOrLoad(seed, storage);
        if (handle == 0L) throw new IllegalStateException("Could not open or create native world session");
    }

    /** Commits this session's world and player state as one immutable SAF generation.
     * Returns the committed generation number, or zero when the save is rejected.
     */
    public synchronized long save(WorldDocumentStorage storage) {
        requireOwnerThread();
        if (storage == null) return 0L;
        return nativeSave(requireHandle(), storage);
    }

    /** Advances bounded terrain streaming and returns Rust's mesh-upload allowance. */
    public synchronized int tick(int centerChunkX, int centerChunkZ,
            long frameIntervalNanos, long targetFrameNanos) {
        requireOwnerThread();
        return nativeTick(requireHandle(), centerChunkX, centerChunkZ,
                frameIntervalNanos, targetFrameNanos);
    }

    /** Copies packed XYZ/RGB bytes into a cleared, writable direct buffer; returns byte count or zero. */
    public synchronized int nextMeshUploadInto(int[] positionOut, java.nio.ByteBuffer output) {
        requireOwnerThread();
        checkPosition(positionOut);
        if (output == null || !output.isDirect() || output.isReadOnly()
                || output.position() != 0
                || output.limit() < MAX_PACKED_MESH_BYTES_PER_CHUNK
                || output.capacity() < MAX_PACKED_MESH_BYTES_PER_CHUNK) {
            throw new IllegalArgumentException("output must be cleared, writable, and direct with at least "
                    + MAX_PACKED_MESH_BYTES_PER_CHUNK + " bytes remaining");
        }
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

    /** [samples, average, p50, p95, worst microseconds, estimated FPS × 1000, p99]. */
    public synchronized int[] frameMetrics() {
        requireOwnerThread();
        return nativeFrameMetrics(requireHandle());
    }

    /** [chunk, mesh, particle, worker-estimate, total bytes, loaded chunks, meshes]. */
    public synchronized int[] memoryStats() {
        requireOwnerThread();
        return nativeMemoryStats(requireHandle());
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
        if (handle != 0L) {
            long closing = handle;
            handle = 0L;
            nativeDestroy(closing);
        }
    }

    /** Advances Rust-owned gameplay and fills the reusable player/target state buffer.
     * Buffer float offsets: position 0..2, yaw 3, pitch 4, tick 5, target 6..9,
     * interaction 10, HUD flags 11, selected hotbar 12, then 27
     * [stable presentation item index, stack count] pairs at offsets 13..66.
     * Presentation indices are transient renderer IDs; saves retain stable item keys.
     * Call only on the session owner thread.
     */
    public synchronized java.nio.ByteBuffer gameplayFrame(
            float moveX, float moveY, float lookDx, float lookDy,
            boolean jump, boolean mine, boolean place, boolean pausePressed,
            boolean inventoryPressed, boolean resumePressed, int hotbarSlot,
            float deltaSeconds) {
        requireOwnerThread();
        int result = nativeGameplayFrame(requireHandle(), moveX, moveY, lookDx, lookDy,
                jump, mine, place, pausePressed, inventoryPressed, resumePressed,
                hotbarSlot, deltaSeconds, gameplayState);
        return result == 1 ? gameplayState : null;
    }

    /** Returns nine grid [item index, count] pairs and one recipe-output pair. */
    public synchronized int[] craftingState() {
        requireOwnerThread();
        int[] state = nativeCraftingState(requireHandle());
        return state != null && state.length == 20 ? state : new int[20];
    }

    /** Moves an inventory stack into the temporary 3x3 crafting grid. */
    public synchronized boolean moveInventoryToCrafting(int inventorySlot, int gridSlot, int amount) {
        requireOwnerThread();
        return nativeMoveInventoryToCrafting(requireHandle(), inventorySlot, gridSlot, amount) == 1;
    }

    public synchronized boolean returnCraftingSlot(int gridSlot) {
        requireOwnerThread();
        return nativeReturnCraftingSlot(requireHandle(), gridSlot) == 1;
    }

    public synchronized boolean returnAllCrafting() {
        requireOwnerThread();
        return nativeReturnAllCrafting(requireHandle()) == 1;
    }

    /** Executes one exact matching shapeless recipe; false means no commit occurred. */
    public synchronized boolean craftOne() {
        requireOwnerThread();
        return nativeCraftOne(requireHandle()) == 1;
    }

    /** Returns the number of items moved, or zero when no move was possible. */
    public synchronized int moveInventoryStack(int from, int to) {
        requireOwnerThread();
        return nativeMoveInventoryStack(requireHandle(), from, to);
    }

    public synchronized boolean splitInventoryStack(int from, int to, int amount) {
        requireOwnerThread();
        return nativeSplitInventoryStack(requireHandle(), from, to, amount) == 1;
    }

    public synchronized boolean swapInventorySlots(int first, int second) {
        requireOwnerThread();
        return nativeSwapInventorySlots(requireHandle(), first, second) == 1;
    }

    private static native long nativeCreate(long seed);
    private static native long nativeCreateOrLoad(long seed, WorldDocumentStorage storage);
    private static native long nativeSave(long handle, WorldDocumentStorage storage);
    private static native void nativeDestroy(long handle);
    private static native int nativeTick(long handle, int centerX, int centerZ,
            long frameIntervalNanos, long targetFrameNanos);
    private static native int nativeGameplayFrame(long handle, float moveX, float moveY,
            float lookDx, float lookDy, boolean jump, boolean mine, boolean place,
            boolean pausePressed, boolean inventoryPressed, boolean resumePressed,
            int hotbarSlot, float deltaSeconds, java.nio.ByteBuffer stateOutput);
    private static native int[] nativeCraftingState(long handle);
    private static native int nativeMoveInventoryToCrafting(long handle, int inventorySlot, int gridSlot, int amount);
    private static native int nativeReturnCraftingSlot(long handle, int gridSlot);
    private static native int nativeReturnAllCrafting(long handle);
    private static native int nativeCraftOne(long handle);
    private static native int nativeMoveInventoryStack(long handle, int from, int to);
    private static native int nativeSplitInventoryStack(long handle, int from, int to, int amount);
    private static native int nativeSwapInventorySlots(long handle, int first, int second);
    private static native int nativeNextMeshUploadInto(long handle, int[] positionOut, java.nio.ByteBuffer output);
    private static native boolean nativeAcknowledgeMeshUpload(long handle, int x, int z);
    private static native boolean nativeReleaseMeshUpload(long handle, int x, int z);
    private static native int nativeNextGpuRemoval(long handle, int[] positionOut);
    private static native boolean nativeAcknowledgeGpuRemoval(long handle, int x, int z);
    private static native int[] nativeMemoryStats(long handle);
    private static native int[] nativeFrameMetrics(long handle);
    private static native boolean nativeRecordFrameInterval(long handle, long intervalNanos);
}
