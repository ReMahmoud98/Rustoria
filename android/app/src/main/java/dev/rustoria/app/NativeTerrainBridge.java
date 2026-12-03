package dev.rustoria.app;

/**
 * Serialized Java owner for one Rust terrain session.
 * Call tick and drain events from the engine owner thread. GLES uploads and
 * GPU deletion must run on the thread that owns the current GLES context.
 */
public final class NativeTerrainBridge implements AutoCloseable {
    private long handle;
    private Thread ownerThread;

    static {
        System.loadLibrary("rustoria_engine");
    }

    public NativeTerrainBridge(long seed) {
        handle = nativeCreate(seed);
        if (handle == 0L) throw new IllegalStateException("Could not create native terrain session");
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
        if (output == null || !output.isDirect() || output.capacity() < 1_500_000)
            throw new IllegalArgumentException("output must be a direct buffer of at least 1,500,000 bytes");
        return nativeNextMeshUploadInto(requireHandle(), positionOut, output);
    }

    /** Returns packed XYZ/RGB mesh bytes, or null; positionOut receives chunk X/Z. */
    public synchronized byte[] nextMeshUpload(int[] positionOut) {
        requireOwnerThread();
        checkPosition(positionOut);
        return nativeNextMeshUpload(requireHandle(), positionOut);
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

    /** Peeks at one pending GPU-buffer removal notification. */
    public synchronized boolean nextGpuRemoval(int[] positionOut) {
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

    private static native long nativeCreate(long seed);
    private static native void nativeDestroy(long handle);
    private static native int nativeTick(long handle, int centerX, int centerZ,
            long frameIntervalNanos, long targetFrameNanos);
    private static native byte[] nativeNextMeshUpload(long handle, int[] positionOut);
    private static native int nativeNextMeshUploadInto(long handle, int[] positionOut, java.nio.ByteBuffer output);
    private static native boolean nativeAcknowledgeMeshUpload(long handle, int x, int z);
    private static native boolean nativeReleaseMeshUpload(long handle, int x, int z);
    private static native boolean nativeNextGpuRemoval(long handle, int[] positionOut);
    private static native boolean nativeAcknowledgeGpuRemoval(long handle, int x, int z);
    private static native int[] nativeMemoryStats(long handle);
    private static native int[] nativeFrameMetrics(long handle);
    private static native boolean nativeRecordFrameInterval(long handle, long intervalNanos);
}
