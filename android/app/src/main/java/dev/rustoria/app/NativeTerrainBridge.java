package dev.rustoria.app;

import java.util.HashSet;

/**
 * Serialized Java owner for one Rust terrain session.
 * Call tick and drain events from the engine owner thread. GLES uploads and
 * GPU deletion must run on the thread that owns the current GLES context.
 */
public final class NativeTerrainBridge implements AutoCloseable {
    private long handle;
    private final HashSet<Long> activeSaveTickets = new HashSet<>();
    private final java.nio.ByteBuffer gameplayState = allocateGameplayState();

    static {
        System.loadLibrary("rustoria_engine");
    }

    private static final int[] GPU_LIMITS = nativeGpuLimits();
    private static final int[] DROPPED_ITEM_LIMITS = nativeDroppedItemRenderLimits();
    private static final int[] VILLAGER_MODEL_LIMITS = nativeVillagerModelRenderLimits();
    static final int VILLAGER_MODEL_MAX_INSTANCES = requireVillagerModelLimit(0);
    static final int VILLAGER_MODEL_MAX_VERTICES = requireVillagerModelLimit(1);
    static final int VILLAGER_MODEL_VERTEX_STRIDE = requireVillagerModelLimit(2);
    static final int VILLAGER_MODEL_VERTEX_BYTES = requireVillagerModelLimit(3);
    static final int DROPPED_ITEM_MAX_RECORDS = requireDroppedItemLimit(0);
    static final int DROPPED_ITEM_RECORD_BYTES = requireDroppedItemLimit(1);
    static final int DROPPED_ITEM_VERTICES_PER_STACK = requireDroppedItemLimit(2);
    static final int DROPPED_ITEM_MAX_VERTICES = DROPPED_ITEM_MAX_RECORDS * DROPPED_ITEM_VERTICES_PER_STACK;
    static final int DROPPED_ITEM_VERTEX_BYTES = DROPPED_ITEM_MAX_VERTICES * requireDroppedItemLimit(3);
    static final int DROPPED_ITEM_RANGE_BYTES = DROPPED_ITEM_MAX_RECORDS * requireDroppedItemLimit(4);
    static final int DROPPED_ITEM_MAX_RANGES = DROPPED_ITEM_MAX_RECORDS;
    static final int ITEM_ATLAS_BYTES = 256 * 256 * 4;

    static final int MAX_GPU_MESH_BYTES = requireGpuLimit(0);
    static final int MAX_GPU_RESIDENT_CHUNKS = requireGpuLimit(1);
    static final int MAX_RETIRED_GPU_BUFFERS = requireGpuLimit(2);
    static final int MAX_PACKED_MESH_BYTES_PER_CHUNK = requireGpuLimit(3);
    static final int GLES_DRAW_RECORD_BYTES = requireGpuLimit(4);
    static final int PACKED_VERTEX_STRIDE = requireGpuLimit(5);
    static final int PACKED_POSITION_COMPONENTS = requireGpuLimit(6);
    static final int PACKED_POSITION_OFFSET = requireGpuLimit(7);
    static final int PACKED_COLOR_COMPONENTS = requireGpuLimit(8);
    static final int PACKED_COLOR_OFFSET = requireGpuLimit(9);
    static final int TARGET_OUTLINE_BYTES = requireGpuLimit(10);

    private static final int[] GAMEPLAY_UI_LIMITS = nativeGameplayUiLimits();
    static final int HOTBAR_SLOTS = requireGameplayUiLimit(0);
    static final int INVENTORY_SLOTS = requireGameplayUiLimit(1);
    static final int CRAFTING_GRID_SLOTS = requireGameplayUiLimit(2);
    static final int CRAFTING_GRID_COLUMNS = requireGameplayUiLimit(3);
    static final int MAX_TOUCH_POINTERS = requireGameplayUiLimit(4);

    private static final int[] HUD_LAYOUT = nativeHudLayoutMetrics();
    static final int HUD_ACTION_SIZE_DP = requireHudLayoutMetric(0);
    static final int HUD_JUMP_MARGIN_DP = requireHudLayoutMetric(1);
    static final int HUD_MINE_RIGHT_MARGIN_DP = requireHudLayoutMetric(2);
    static final int HUD_PLACE_RIGHT_MARGIN_DP = requireHudLayoutMetric(3);
    static final int HUD_BAG_RIGHT_MARGIN_DP = requireHudLayoutMetric(4);
    static final int HUD_PAUSE_RIGHT_MARGIN_DP = requireHudLayoutMetric(5);
    static final int HUD_RESUME_RIGHT_MARGIN_DP = requireHudLayoutMetric(6);
    static final int HUD_ACTION_TOP_MARGIN_DP = requireHudLayoutMetric(7);
    static final int HUD_HOTBAR_HEIGHT_DP = requireHudLayoutMetric(8);
    static final int HUD_HOTBAR_BOTTOM_MARGIN_DP = requireHudLayoutMetric(9);
    static final int HUD_HOTBAR_CELL_WIDTH_DP = requireHudLayoutMetric(10);
    static final int HUD_HOTBAR_CELL_HEIGHT_DP = requireHudLayoutMetric(11);
    static final int HUD_INVENTORY_PANEL_WIDTH_DP = requireHudLayoutMetric(12);
    static final int HUD_INVENTORY_PANEL_HEIGHT_DP = requireHudLayoutMetric(13);
    static final int HUD_PAUSE_PANEL_WIDTH_DP = requireHudLayoutMetric(14);
    static final int HUD_PAUSE_PANEL_HEIGHT_DP = requireHudLayoutMetric(15);
    static final int HUD_CROSSHAIR_SIZE_DP = requireHudLayoutMetric(16);
    static final int HUD_CRAFTING_CELL_WIDTH_DP = requireHudLayoutMetric(17);
    static final int HUD_CRAFTING_CELL_HEIGHT_DP = requireHudLayoutMetric(18);
    static final int HUD_CRAFTING_ROW_HEIGHT_DP = requireHudLayoutMetric(19);
    static final int HUD_CRAFTING_ACTION_ROW_HEIGHT_DP = requireHudLayoutMetric(20);
    static final int HUD_CRAFTING_ACTION_WIDTH_DP = requireHudLayoutMetric(21);
    static final int HUD_CRAFTING_ACTION_HEIGHT_DP = requireHudLayoutMetric(22);
    static final int HUD_RETURN_ACTION_GAP_DP = requireHudLayoutMetric(23);
    static final int HUD_INVENTORY_ROW_HEIGHT_DP = requireHudLayoutMetric(24);
    static final int HUD_INVENTORY_CELL_WIDTH_DP = requireHudLayoutMetric(25);
    static final int HUD_INVENTORY_CELL_HEIGHT_DP = requireHudLayoutMetric(26);
    static final int HUD_INVENTORY_HEADING_HEIGHT_DP = requireHudLayoutMetric(27);
    static final int HUD_CRAFTING_HEADING_HEIGHT_DP = requireHudLayoutMetric(28);
    static final int HUD_HOTBAR_CELL_GAP_DP = requireHudLayoutMetric(29);
    static final int HUD_CRAFTING_CELL_GAP_DP = requireHudLayoutMetric(30);
    static final int HUD_INVENTORY_CELL_GAP_DP = requireHudLayoutMetric(31);
    static final int HUD_ITEM_BROWSER_HEIGHT_DP = requireHudLayoutMetric(32);
    static final int HUD_ITEM_BROWSER_OUTER_MARGIN_DP = requireHudLayoutMetric(33);
    static final int HUD_ITEM_BROWSER_PADDING_DP = requireHudLayoutMetric(34);
    static final int HUD_ITEM_BROWSER_SEARCH_HEIGHT_DP = requireHudLayoutMetric(35);
    static final int HUD_ITEM_BROWSER_TAB_HEIGHT_DP = requireHudLayoutMetric(36);
    static final int HUD_ITEM_BROWSER_SEARCH_BUTTON_PADDING_X_DP = requireHudLayoutMetric(37);
    static final int HUD_ITEM_BROWSER_SEARCH_BUTTON_PADDING_Y_DP = requireHudLayoutMetric(38);
    static final int HUD_ITEM_BROWSER_RESULT_PADDING_DP = requireHudLayoutMetric(39);
    static final int HUD_ITEM_BROWSER_OPEN_LEFT_MARGIN_DP = requireHudLayoutMetric(40);
    static final int HUD_ITEM_BROWSER_OPEN_TOP_MARGIN_DP = requireHudLayoutMetric(41);
    static final int HUD_INVENTORY_DRAG_SLOP_DP = requireHudLayoutMetric(42);

    private static final int[] HUD_STYLE = nativeHudStyleMetrics();
    static final int HUD_COLOR_BACKGROUND = requireHudStyleMetric(0);
    static final int HUD_COLOR_PRIMARY_TEXT = requireHudStyleMetric(1);
    static final int HUD_COLOR_HEADING_TEXT = requireHudStyleMetric(2);
    static final int HUD_COLOR_TELEMETRY_TEXT = requireHudStyleMetric(3);
    static final int HUD_COLOR_CONTROL_FILL = requireHudStyleMetric(4);
    static final int HUD_COLOR_BORDER = requireHudStyleMetric(5);
    static final int HUD_COLOR_INVENTORY_SELECTED_FILL = requireHudStyleMetric(6);
    static final int HUD_COLOR_INVENTORY_SELECTED_BORDER = requireHudStyleMetric(7);
    static final int HUD_COLOR_SELECTED_FILL = requireHudStyleMetric(8);
    static final int HUD_COLOR_SELECTED_BORDER = requireHudStyleMetric(9);
    static final int HUD_COLOR_PANEL_FILL = requireHudStyleMetric(10);
    static final int HUD_COLOR_ACTION_ACCENT = requireHudStyleMetric(11);
    static final int HUD_COLOR_INPUT_HINT = requireHudStyleMetric(12);
    static final int HUD_COLOR_CATEGORY_TEXT = requireHudStyleMetric(13);
    static final int HUD_COLOR_STATUS_TEXT = requireHudStyleMetric(14);
    static final int HUD_COLOR_ITEM_TEXT = requireHudStyleMetric(15);
    static final int HUD_COLOR_CROSSHAIR = requireHudStyleMetric(16);
    static final int HUD_TEXT_SMALL_SP = requireHudStyleMetric(17);
    static final int HUD_TEXT_BODY_SP = requireHudStyleMetric(18);
    static final int HUD_TEXT_BUTTON_SP = requireHudStyleMetric(19);
    static final int HUD_TEXT_SECTION_SP = requireHudStyleMetric(20);
    static final int HUD_TEXT_TITLE_SP = requireHudStyleMetric(21);
    static final int HUD_TEXT_PAUSE_SP = requireHudStyleMetric(22);
    static final int HUD_TEXT_CROSSHAIR_SP = requireHudStyleMetric(23);

    static final int[] HUD_ACTION_DESCRIPTORS = requireHudActionDescriptors();
    static final String[] HUD_ACTION_LABELS = requireHudLabels(nativeHudActionLabels(), 7);
    static final String[] HUD_STATIC_LABELS = requireHudLabels(nativeHudStaticLabels(), 50);

    private static int[] requireHudActionDescriptors() {
        int[] descriptors = nativeHudActionDescriptors();
        if (descriptors == null || descriptors.length != 35) {
            throw new IllegalStateException("Rust HUD action descriptors are unavailable");
        }
        for (int index = 0; index < 7; index++) {
            int offset = index * 5;
            if (descriptors[offset] != index || (descriptors[offset + 1] != 0
                    && descriptors[offset + 1] != 1)) {
                throw new IllegalStateException("Rust HUD action descriptor is invalid");
            }
        }
        return descriptors;
    }

    private static String[] requireHudLabels(String[] labels, int expectedLength) {
        if (labels == null || labels.length != expectedLength) {
            throw new IllegalStateException("Rust HUD labels are unavailable");
        }
        for (String label : labels) {
            if (label == null || label.isEmpty()) {
                throw new IllegalStateException("Rust HUD label is invalid");
            }
        }
        return labels;
    }

    private static int requireHudLayoutMetric(int index) {
        if (HUD_LAYOUT == null || HUD_LAYOUT.length != 43 || HUD_LAYOUT[index] <= 0) {
            throw new IllegalStateException("Rust HUD layout metrics are unavailable");
        }
        return HUD_LAYOUT[index];
    }

    private static java.nio.ByteBuffer allocateGameplayState() {
        return java.nio.ByteBuffer
                .allocateDirect((14 + 3 * INVENTORY_SLOTS) * Float.BYTES)
                .order(java.nio.ByteOrder.nativeOrder());
    }

    private static int requireHudStyleMetric(int index) {
        if (HUD_STYLE == null || HUD_STYLE.length != 24 || HUD_STYLE[index] == 0) {
            throw new IllegalStateException("Rust HUD style metrics are unavailable");
        }
        return HUD_STYLE[index];
    }

    private static int requireGameplayUiLimit(int index) {
        if (GAMEPLAY_UI_LIMITS == null || GAMEPLAY_UI_LIMITS.length != 5
                || GAMEPLAY_UI_LIMITS[index] <= 0) {
            throw new IllegalStateException("Rust gameplay UI limits are unavailable");
        }
        return GAMEPLAY_UI_LIMITS[index];
    }

    private static int requireDroppedItemLimit(int index) {
        if (DROPPED_ITEM_LIMITS == null || DROPPED_ITEM_LIMITS.length != 5
                || DROPPED_ITEM_LIMITS[index] <= 0) {
            throw new IllegalStateException("Rust dropped-item render limits are unavailable");
        }
        return DROPPED_ITEM_LIMITS[index];
    }

    private static int requireVillagerModelLimit(int index) {
        if (VILLAGER_MODEL_LIMITS == null || VILLAGER_MODEL_LIMITS.length != 4
                || VILLAGER_MODEL_LIMITS[index] <= 0) {
            throw new IllegalStateException("Rust villager model limits are unavailable");
        }
        return VILLAGER_MODEL_LIMITS[index];
    }

    private static int requireGpuLimit(int index) {
        if (GPU_LIMITS == null || GPU_LIMITS.length != 11 || GPU_LIMITS[index] < 0) {
            throw new IllegalStateException("Rust GPU residency limits are unavailable");
        }
        return GPU_LIMITS[index];
    }

    synchronized float[] mapTouchEvent(int action, int actionPointerId, int viewWidthPx,
            float density, java.nio.ByteBuffer pointerBuffer, int pointerCount) {
        if (pointerBuffer == null || !pointerBuffer.isDirect() || pointerBuffer.isReadOnly()
                || pointerBuffer.position() != 0 || pointerCount < 0 || pointerCount > MAX_TOUCH_POINTERS
                || pointerBuffer.limit() < pointerCount * 12) {
            throw new IllegalArgumentException("invalid raw touch pointer buffer");
        }
        return nativeTouchEvent(requireHandle(), action, actionPointerId,
                viewWidthPx, density, pointerBuffer, pointerCount);
    }

    synchronized void cancelTouchGesture() {
        requireOwnerThread();
        if (handle != 0L) nativeCancelTouchGesture(handle);
    }

    synchronized void resetTransientUiState() {
        requireOwnerThread();
        if (handle != 0L) nativeResetTransientUiState(handle);
    }

    /** Updates the reusable view-projection array using Rust camera math. */

    static boolean updateCameraMatrix(float[] pose, int width, int height, float[] output) {
        if (pose == null || pose.length < 5 || output == null || output.length < 16) {
            throw new IllegalArgumentException("invalid camera matrix buffers");
        }
        return nativeCameraMatrix(pose, width, height, output);
    }

    static int[] hudMetadata(int[] state) {
        if (state == null || state.length < 2 * INVENTORY_SLOTS + 2) {
            throw new IllegalArgumentException("invalid HUD metadata state");
        }
        int[] metadata = nativeHudMetadata(state);
        if (metadata == null || metadata.length != 5) {
            throw new IllegalStateException("Rust HUD metadata is unavailable");
        }
        return metadata;
    }

    static boolean craftingOutputAvailable(int[] state) {
        if (state == null || state.length < 2 * CRAFTING_GRID_SLOTS + 2) {
            throw new IllegalArgumentException("invalid crafting state");
        }
        return nativeCraftingOutputAvailable(state);
    }

    static String[] formatHudLabels(int[] state) {
        if (state == null || state.length < 2 * INVENTORY_SLOTS + 2) {
            throw new IllegalArgumentException("invalid HUD presentation state");
        }
        String[] labels = nativeFormatHudLabels(state);
        if (labels == null || labels.length != HOTBAR_SLOTS + INVENTORY_SLOTS) {
            throw new IllegalStateException("Rust HUD label formatting failed");
        }
        return labels;
    }

    static String[] formatCraftingLabels(int[] state) {
        if (state == null || state.length < 2 * CRAFTING_GRID_SLOTS + 2) {
            throw new IllegalArgumentException("invalid crafting presentation state");
        }
        String[] labels = nativeFormatCraftingLabels(state);
        if (labels == null || labels.length != CRAFTING_GRID_SLOTS + 1) {
            throw new IllegalStateException("Rust crafting label formatting failed");
        }
        return labels;
    }

    /** Creates the solid-color villager model GLES2 program on the current GL thread. */
    static int[] createVillagerModelProgram() {
        int[] program = nativeCreateVillagerModelProgram();
        if (program == null || program.length != 4 || program[0] <= 0
                || program[1] < 0 || program[2] < 0 || program[3] < 0) {
            throw new IllegalStateException("Could not create villager model GLES program");
        }
        return program;
    }

    static int drawVillagerModels(int program, int position, int color, int matrixLocation,
            float[] matrix, int vertexBuffer, int vertexCount) {
        return nativeDrawVillagerModels(program, position, color, matrixLocation,
                matrix, vertexBuffer, vertexCount);
    }

    /** Creates the fixed-point dropped-item GLES2 program on the current GL thread. */
    static int[] createDroppedItemProgram() {
        int[] program = nativeCreateDroppedItemProgram();
        if (program == null || program.length != 6 || program[0] <= 0
                || program[1] < 0 || program[2] < 0 || program[3] < 0
                || program[4] < 0 || program[5] < 0) {
            throw new IllegalStateException("Could not create dropped-item GLES program");
        }
        return program;
    }

    static boolean buildItemAtlas(java.nio.ByteBuffer pixels) {
        if (pixels == null || !pixels.isDirect() || pixels.isReadOnly()
                || pixels.capacity() < ITEM_ATLAS_BYTES) return false;
        return nativeBuildItemAtlas(pixels);
    }

    static int createItemAtlasTexture(java.nio.ByteBuffer pixels) {
        if (pixels == null || !pixels.isDirect() || pixels.capacity() < ITEM_ATLAS_BYTES) return 0;
        return nativeCreateItemAtlasTexture(pixels);
    }

    static boolean deleteItemAtlasTexture(int texture) {
        return texture > 0 && nativeDeleteItemAtlasTexture(texture);
    }

    static int drawDroppedItems(int program, int position, int uv, int matrixLocation,
            int chunkOffset, int samplerLocation, int atlasTexture, float[] matrix,
            int vertexBuffer, int vertexCount, java.nio.ByteBuffer ranges, int rangeCount) {
        return nativeDrawDroppedItems(program, position, uv, matrixLocation, chunkOffset,
                samplerLocation, atlasTexture, matrix, vertexBuffer, vertexCount, ranges, rangeCount);
    }

    static int[] createTerrainProgram() {
        int[] program = nativeCreateTerrainProgram();
        if (program == null || program.length != 8
                || program[0] <= 0 || program[1] < 0 || program[2] < 0
                || program[3] < 0 || program[4] < 0 || program[5] < 0
                || program[6] < 0 || program[7] < 0) {
            throw new IllegalStateException("Rust renderer could not create the terrain program");
        }
        return program;
    }

    /** Deletes a Rust-created program on the current GL thread. */
    static void deleteTerrainProgram(int program) {
        if (program > 0) nativeDeleteTerrainProgram(program);
    }

    /** Creates a dynamic GLES array buffer; data may be null for empty storage. */
    static int[] createArrayBuffer(int size, java.nio.ByteBuffer data) {
        if (size <= 0 || (data != null && (!data.isDirect() || data.isReadOnly()
                || data.position() != 0 || data.limit() < size))) {
            throw new IllegalArgumentException("invalid GLES buffer allocation");
        }
        int[] result = nativeCreateArrayBuffer(size, data);
        if (result == null || result.length != 2 || result[0] < 0) {
            throw new IllegalStateException("Rust renderer could not allocate a GLES buffer");
        }
        return result;
    }

    static boolean updateArrayBufferSubData(int buffer, java.nio.ByteBuffer data, int size) {
        if (buffer <= 0 || data == null || !data.isDirect() || data.isReadOnly()
                || data.position() != 0 || data.limit() < size) return false;
        return nativeUpdateArrayBufferSubData(buffer, data, size);
    }

    static boolean deleteArrayBuffer(int buffer) {
        return buffer > 0 && nativeDeleteArrayBuffer(buffer);
    }

    static boolean deleteArrayBuffers(int[] buffers) {
        return buffers == null || buffers.length == 0 || nativeDeleteArrayBuffers(buffers);
    }

    static boolean clearGlErrors() {
        return nativeClearGlErrors();
    }

    /** Builds the visible GLES draw commands using Rust-owned renderer policy. */
    static boolean buildDrawCommands(float[] matrix, java.nio.ByteBuffer candidates,
            java.nio.ByteBuffer output, int count, int[] statsOut) {
        if (matrix == null || matrix.length < 16 || count < 0
                || count > MAX_GPU_RESIDENT_CHUNKS || statsOut == null || statsOut.length < 2) {
            throw new IllegalArgumentException("invalid draw-list arguments");
        }
        int required = count * GLES_DRAW_RECORD_BYTES;
        if (candidates == null || !candidates.isDirect() || candidates.isReadOnly()
                || candidates.position() != 0 || candidates.limit() < required
                || output == null || !output.isDirect() || output.isReadOnly()
                || output.position() != 0 || output.limit() < required
                || output.capacity() < required) {
            throw new IllegalArgumentException("draw-list buffers must be writable direct buffers");
        }
        return nativeBuildDrawCommands(matrix, candidates, output, count, statsOut) == 1;
    }

    static void initializeGlesContext() {
        nativeInitializeGlesContext();
    }

    static boolean resizeGlesViewport(int width, int height) {
        return width > 0 && height > 0 && nativeResizeGlesViewport(width, height);
    }

    static void clearGlesFrame() {
        nativeClearGlesFrame();
    }

    /** Executes the Rust-planned terrain and target-outline draw list on the GLES thread. */
    static int drawTerrain(int program, int positionLocation, int colorLocation,
            int uvLocation, int atlasTileLocation, int matrixLocation, int chunkOffsetLocation,
            int atlasLocation, int atlasTexture, float[] matrix,
            java.nio.ByteBuffer commands, int count, int outlineBuffer,
            boolean outlineEnabled, int blockX, int blockY, int blockZ) {
        if (atlasTexture <= 0 || matrix == null || matrix.length < 16 || count < 0
                || count > MAX_GPU_RESIDENT_CHUNKS || commands == null
                || !commands.isDirect() || commands.isReadOnly()
                || commands.position() != 0 || commands.limit() < count * GLES_DRAW_RECORD_BYTES) {
            return -1;
        }
        return nativeDrawTerrain(program, positionLocation, colorLocation, uvLocation,
                atlasTileLocation, matrixLocation, chunkOffsetLocation, atlasLocation,
                atlasTexture, matrix, commands, count, outlineBuffer, outlineEnabled,
                blockX, blockY, blockZ);
    }

    /** Delegates frame timing policy to the Rust engine. */
    static long estimateFrameInterval(long elapsedVsyncs, long targetIntervalNanos,
            long observedVsyncGapNanos) {
        return nativeEstimateFrameInterval(
                elapsedVsyncs, targetIntervalNanos, observedVsyncGapNanos);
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

    /** Opens a stable-key built-in world, or creates a new Rust gameplay session. */
    public NativeTerrainBridge(long seed, WorldDocumentStorage storage) {
        if (storage == null) throw new IllegalArgumentException("storage must not be null");
        handle = nativeCreateOrLoad(seed, storage);
        if (handle == 0L) {
            throw new IllegalStateException("Could not open or create the built-in Rust world session");
        }
    }

    /** Advances bounded terrain streaming and returns Rust's mesh-upload allowance. */
    public synchronized int tick(int centerChunkX, int centerChunkZ,
            long frameIntervalNanos, long targetFrameNanos, long nowNanos) {
        requireOwnerThread();
        return nativeTick(requireHandle(), centerChunkX, centerChunkZ,
                frameIntervalNanos, targetFrameNanos, nowNanos);
    }

    /** Copies packed XYZ/RGB bytes into a reusable direct buffer; returns byte count or zero. */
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

    public synchronized boolean canReserveGpuUpload(int x, int z, int bytes) {
        requireOwnerThread();
        return nativeCanReserveGpuUpload(requireHandle(), x, z, bytes);
    }

    /** Charges a fixed renderer-owned buffer against Rust's shared GPU byte budget. */
    public synchronized boolean reserveGpuAuxiliaryBytes(int bytes) {
        requireOwnerThread();
        return nativeReserveGpuAuxiliaryBytes(requireHandle(), bytes);
    }

    /** Releases a fixed renderer allocation after its GLES buffer is deleted. */
    public synchronized boolean releaseGpuAuxiliaryBytes(int bytes) {
        requireOwnerThread();
        return nativeReleaseGpuAuxiliaryBytes(requireHandle(), bytes);
    }

    public synchronized boolean reserveGpuUpload(int x, int z, int bytes) {
        requireOwnerThread();
        return nativeReserveGpuUpload(requireHandle(), x, z, bytes);
    }

    public synchronized boolean cancelGpuUpload(int x, int z, boolean stagedBufferDeleted) {
        requireOwnerThread();
        return nativeCancelGpuUpload(requireHandle(), x, z, stagedBufferDeleted);
    }

    public synchronized boolean releaseGpuBuffer(int x, int z, boolean bufferDeleted) {
        requireOwnerThread();
        return nativeReleaseGpuBuffer(requireHandle(), x, z, bufferDeleted);
    }

    public synchronized boolean releaseRetiredGpuBytes(int bytes) {
        requireOwnerThread();
        return nativeReleaseRetiredGpuBytes(requireHandle(), bytes);
    }

    public synchronized int oldestGpuChunk(int protectedX, int protectedZ, int[] positionOut) {
        requireOwnerThread();
        checkPosition(positionOut);
        return nativeOldestGpuChunk(
                requireHandle(), protectedX, protectedZ, positionOut);
    }

    public synchronized boolean markGpuChunkUsed(int x, int z, long frame) {
        requireOwnerThread();
        return nativeMarkGpuChunkUsed(requireHandle(), x, z, frame);
    }

    /** [active bytes, reserved bytes, retired bytes, residents, pending, retired count]. */
    public synchronized int[] gpuMemoryStats() {
        requireOwnerThread();
        return nativeGpuMemoryStats(requireHandle());
    }

    /** Call after all handles from the previous EGL context have been discarded. */
    public synchronized void resetGpuContext() {
        requireOwnerThread();
        nativeResetGpuContext(requireHandle());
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
    /**
     * Returns Rust-owned dropped-item render records. Each little-endian
     * 28-byte little-endian record contains id(u64), presentation index(u16), count(u16),
     * world position (x/y/z f32), and age ticks (u32). The returned array is bounded to 48 items.
     */
    public synchronized byte[] droppedItemRenderSnapshot() {
        requireOwnerThread();
        byte[] snapshot = nativeDroppedItemRenderSnapshot(requireHandle());
        if (snapshot == null || snapshot.length % DROPPED_ITEM_RECORD_BYTES != 0
                || snapshot.length > DROPPED_ITEM_MAX_RECORDS * DROPPED_ITEM_RECORD_BYTES) {
            throw new IllegalStateException("Rust dropped-item render snapshot is invalid");
        }
        return snapshot;
    }

    /** Builds bounded item geometry and chunk ranges into reusable direct buffers. */
    public synchronized int[] buildDroppedItemRenderBatch(float[] matrix,
            java.nio.ByteBuffer vertices, java.nio.ByteBuffer ranges) {
        requireOwnerThread();
        if (matrix == null || matrix.length < 16 || vertices == null || ranges == null
                || !vertices.isDirect() || vertices.isReadOnly() || vertices.position() != 0
                || vertices.capacity() < DROPPED_ITEM_VERTEX_BYTES
                || !ranges.isDirect() || ranges.isReadOnly() || ranges.position() != 0
                || ranges.capacity() < DROPPED_ITEM_RANGE_BYTES) {
            throw new IllegalArgumentException("invalid dropped-item render buffers");
        }
        int[] result = nativeBuildDroppedItemRenderBatch(requireHandle(), matrix, vertices, ranges);
        if (result == null || result.length != 5 || result[0] < 0 || result[1] < 0
                || result[0] > DROPPED_ITEM_MAX_VERTICES || result[1] > DROPPED_ITEM_MAX_RANGES) {
            throw new IllegalStateException("Rust dropped-item mesh build failed");
        }
        return result;
    }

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

    /** Advances built-in Rust gameplay and fills the reusable 95-float state buffer. */
    public synchronized boolean setHudActionState(int actionId, boolean pressed) {
        requireOwnerThread();
        return nativeSetHudActionState(requireHandle(), actionId, pressed);
    }

    public synchronized java.nio.ByteBuffer gameplayFrame(
            float moveX, float moveY, float lookDx, float lookDy,
            boolean jumpTap, int hotbarSlot, float deltaSeconds) {
        requireOwnerThread();
        int result = nativeGameplayFrame(requireHandle(), moveX, moveY, lookDx, lookDy,
                jumpTap, hotbarSlot, deltaSeconds, gameplayState);
        return result == 1 ? gameplayState : null;
    }

    public synchronized boolean setItemBrowserOpen(boolean open) {
        requireOwnerThread();
        return nativeSetItemBrowserOpen(requireHandle(), open);
    }

    public synchronized boolean itemBrowserIsOpen() {
        requireOwnerThread();
        return nativeItemBrowserIsOpen(requireHandle());
    }

    public synchronized boolean setVillagerPanelOpen(boolean open) {
        requireOwnerThread();
        return nativeSetVillagerPanelOpen(requireHandle(), open);
    }

    public synchronized boolean villagerPanelIsOpen() {
        requireOwnerThread();
        return nativeVillagerPanelIsOpen(requireHandle());
    }

    /** Reads a bounded built-in item-browser page; Rust owns search and category policy. */
    /** Reads bounded recipe detail rows for a stable built-in item key. */
    public synchronized String[] itemBrowserRecipes(String itemKey, int direction) {
        requireOwnerThread();
        String[] rows = nativeItemBrowserRecipes(requireHandle(), itemKey == null ? "" : itemKey,
                direction);
        return rows == null ? new String[0] : rows;
    }

    public synchronized String[] itemBrowserPage(String query, int category, int navigation, int pageSize) {
        requireOwnerThread();
        String[] rows = nativeItemBrowserPage(requireHandle(), query == null ? "" : query,
                category, navigation, pageSize);
        return rows == null ? new String[0] : rows;
    }

    public synchronized int[] craftingState() {
        requireOwnerThread();
        int[] state = nativeCraftingState(requireHandle());
        return state != null && state.length == 20 ? state : new int[20];
    }

    public synchronized boolean moveInventoryToCrafting(int inventorySlot, int gridSlot, int amount) {
        requireOwnerThread();
        return nativeMoveInventoryToCrafting(requireHandle(), inventorySlot, gridSlot, amount) == 1;
    }

    public synchronized boolean moveInventoryToCraftingAll(int inventorySlot, int gridSlot) {
        requireOwnerThread();
        return nativeMoveInventoryToCraftingAll(requireHandle(), inventorySlot, gridSlot) == 1;
    }

    public synchronized boolean moveInventoryToFirstCraftingSlot(int inventorySlot) {
        requireOwnerThread();
        return nativeMoveInventoryToFirstCraftingSlot(requireHandle(), inventorySlot) == 1;
    }

    public synchronized boolean splitInventoryStackToFirstEmptySlot(int sourceSlot) {
        requireOwnerThread();
        return nativeSplitInventoryStackToFirstEmptySlot(requireHandle(), sourceSlot) == 1;
    }

    /** Forwards one inventory tap; Rust owns selection, swap, and split intent. */
    public synchronized int tapInventorySlot(int slot) {
        requireOwnerThread();
        return nativeTapInventorySlot(requireHandle(), slot);
    }

    public synchronized void clearInventorySelection() {
        requireOwnerThread();
        nativeClearInventorySelection(requireHandle());
    }

    public synchronized int inventorySelectionSlot() {
        requireOwnerThread();
        return nativeInventorySelectionSlot(requireHandle());
    }

    /** Forwards one crafting-cell tap; Rust owns source selection and stack transfer. */
    public synchronized boolean tapCraftingSlot(int gridSlot) {
        requireOwnerThread();
        return nativeTapCraftingSlot(requireHandle(), gridSlot) == 1;
    }

    /** Returns the selected crafting source cell, or -1 when none is selected. */
    public synchronized int craftingSelectionSlot() {
        requireOwnerThread();
        return nativeCraftingSelectionSlot(requireHandle());
    }

    public synchronized boolean interactVillager(long entityId, int actionId, boolean tradeAvailable) {
        requireOwnerThread();
        return nativeInteractVillager(requireHandle(), entityId, actionId, tradeAvailable ? 1 : 0) == 1;
    }

    /** Resolves the closest registered villager from Rust's authoritative player position. */
    public synchronized long nearestVillager(float maxDistance) {
        requireOwnerThread();
        return nativeNearestVillager(requireHandle(), maxDistance);
    }

    public synchronized boolean offerVillagerQuest(long entityId) {
        requireOwnerThread();
        return entityId > 0 && nativeOfferVillagerQuest(requireHandle(), entityId) == 1;
    }

    public synchronized boolean completeVillagerQuest(long entityId) {
        requireOwnerThread();
        return entityId > 0 && nativeCompleteVillagerQuest(requireHandle(), entityId) == 1;
    }

    /** Returns Rust-owned profession, activity, relationship, quest and marriage data. */
    public synchronized String villagerInteractionRow(long entityId) {
        requireOwnerThread();
        if (entityId <= 0) return null;
        return nativeVillagerInteractionRow(requireHandle(), entityId);
    }

    /** Builds world-space villager vertices into a reusable direct buffer. */
    public synchronized int[] buildVillagerModelRenderBatch(java.nio.ByteBuffer vertices) {
        requireOwnerThread();
        if (vertices == null || !vertices.isDirect() || vertices.isReadOnly()
                || vertices.position() != 0 || vertices.capacity() < VILLAGER_MODEL_VERTEX_BYTES) {
            throw new IllegalArgumentException("invalid villager model vertex buffer");
        }
        int[] result = nativeBuildVillagerModelRenderBatch(requireHandle(), vertices);
        if (result == null || result.length != 1 || result[0] < 0
                || result[0] > VILLAGER_MODEL_MAX_VERTICES) {
            throw new IllegalStateException("Rust villager model batch build failed");
        }
        return result;
    }

    /** Bounded checksummed records for registered villager presentation. */
    public synchronized byte[] villagerRenderSnapshot() {
        requireOwnerThread();
        return nativeVillagerRenderSnapshot(requireHandle());
    }

    /** Packed style/gender/age/face/outfit/accent/accessory bytes, or -1 if unavailable. */
    public synchronized long villagerAppearance(long entityId) {
        requireOwnerThread();
        return nativeVillagerAppearance(requireHandle(), entityId);
    }

    /** 0=single, 1=proposal pending, 2=married to player, -1=unknown villager. */
    public synchronized int villagerMarriageStatus(long entityId) {
        requireOwnerThread();
        return nativeVillagerMarriageStatus(requireHandle(), entityId);
    }

    public synchronized boolean proposeVillagerMarriage(long entityId) {
        requireOwnerThread();
        return nativeProposeVillagerMarriage(requireHandle(), entityId) == 1;
    }

    public synchronized boolean acceptVillagerMarriage(long entityId) {
        requireOwnerThread();
        return nativeAcceptVillagerMarriage(requireHandle(), entityId) == 1;
    }

    public synchronized boolean cancelVillagerMarriage(long entityId) {
        requireOwnerThread();
        return nativeCancelVillagerMarriage(requireHandle(), entityId) == 1;
    }

    public synchronized boolean divorceVillagerFromPlayer(long entityId) {
        requireOwnerThread();
        return nativeDivorceVillagerFromPlayer(requireHandle(), entityId) == 1;
    }

    public synchronized boolean returnCraftingSlot(int gridSlot) {
        requireOwnerThread();
        return nativeReturnCraftingSlot(requireHandle(), gridSlot) == 1;
    }

    public synchronized boolean moveCraftingToInventory(int gridSlot, int inventorySlot) {
        requireOwnerThread();
        return nativeMoveCraftingToInventory(requireHandle(), gridSlot, inventorySlot) == 1;
    }

    public synchronized boolean returnAllCrafting() {
        requireOwnerThread();
        return nativeReturnAllCrafting(requireHandle()) == 1;
    }

    public synchronized boolean craftOne() {
        requireOwnerThread();
        return nativeCraftOne(requireHandle()) == 1;
    }

    public synchronized int moveInventoryStack(int from, int to) {
        requireOwnerThread();
        return nativeMoveInventoryStack(requireHandle(), from, to);
    }

    /** Applies one Rust-validated drag: kind 0=inventory, kind 1=crafting. */
    public synchronized boolean applyInventoryDrag(
            int sourceKind, int sourceSlot, int destinationKind, int destinationSlot) {
        requireOwnerThread();
        return nativeApplyInventoryDrag(
                requireHandle(), sourceKind, sourceSlot, destinationKind, destinationSlot) == 1;
    }

    public synchronized boolean splitInventoryStack(int from, int to, int amount) {
        requireOwnerThread();
        return nativeSplitInventoryStack(requireHandle(), from, to, amount) == 1;
    }

    public synchronized boolean swapInventorySlots(int first, int second) {
        requireOwnerThread();
        return nativeSwapInventorySlots(requireHandle(), first, second) == 1;
    }

    /** Captures immutable world, chunk, and player bytes on the engine owner thread. */
    public synchronized long prepareGameplaySave() {
        requireOwnerThread();
        long ticket = nativePrepareGameplaySave(requireHandle());
        if (ticket == 0L || !activeSaveTickets.add(ticket)) {
            throw new IllegalStateException("Could not prepare a unique gameplay save ticket");
        }
        return ticket;
    }

    /** Called only by the bounded background SAF writer, never by the GL thread. */
    static boolean commitGameplaySaveSnapshot(long ticket, WorldDocumentStorage storage) {
        return ticket != 0L && storage != null
                && nativeCommitGameplaySaveSnapshot(ticket, storage) > 0L;
    }

    /** Completes the immutable gameplay save on the same owner thread that advances frames.
     * Returns 0 on failure, 1 on success, or 2 when gameplay advanced and another save is needed.
     */
    public synchronized int completeGameplaySave(long ticket, boolean succeeded) {
        requireOwnerThread();
        if (!activeSaveTickets.remove(ticket)) return 0;
        return nativeCompleteGameplaySave(requireHandle(), ticket, succeeded);
    }

    private static void checkPosition(int[] positionOut) {
        if (positionOut == null || positionOut.length < 2)
            throw new IllegalArgumentException("positionOut must contain chunk X and Z");
    }

    private void requireOwnerThread() {
        // This bridge owns no EGL objects. Java synchronized methods and the Rust
        // session mutex serialize JNI access, so save completion may run on a worker.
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

    private static native int[] nativeGpuLimits();
    private static native int[] nativeDroppedItemRenderLimits();
    private static native int[] nativeGameplayUiLimits();
    private static native int[] nativeHudLayoutMetrics();
    private static native int[] nativeHudStyleMetrics();
    private static native int[] nativeHudActionDescriptors();
    private static native String[] nativeHudActionLabels();
    private static native String[] nativeHudStaticLabels();
    private static native float[] nativeTouchEvent(long handle, int action, int actionPointerId,
            int viewWidthPx, float density, java.nio.ByteBuffer pointerBuffer, int pointerCount);
    private static native void nativeCancelTouchGesture(long handle);
    private static native void nativeResetTransientUiState(long handle);
    private static native boolean nativeCanReserveGpuUpload(long handle, int x, int z, int bytes);
    private static native boolean nativeReserveGpuAuxiliaryBytes(long handle, int bytes);
    private static native boolean nativeReleaseGpuAuxiliaryBytes(long handle, int bytes);
    private static native boolean nativeReserveGpuUpload(long handle, int x, int z, int bytes);
    private static native boolean nativeCancelGpuUpload(long handle, int x, int z, boolean stagedBufferDeleted);
    private static native boolean nativeReleaseGpuBuffer(long handle, int x, int z, boolean bufferDeleted);
    private static native boolean nativeReleaseRetiredGpuBytes(long handle, int bytes);
    private static native int nativeOldestGpuChunk(long handle, int protectedX, int protectedZ, int[] positionOut);
    private static native boolean nativeMarkGpuChunkUsed(long handle, int x, int z, long frame);
    private static native int[] nativeGpuMemoryStats(long handle);
    private static native void nativeResetGpuContext(long handle);
    private static native long nativeCreate(long seed);
    private static native int[] nativeHudMetadata(int[] state);
    private static native boolean nativeCraftingOutputAvailable(int[] state);
    private static native String[] nativeFormatHudLabels(int[] state);
    private static native String[] nativeFormatCraftingLabels(int[] state);
    private static native int[] nativeCreateTerrainProgram();
    private static native int[] nativeCreateDroppedItemProgram();
    private static native boolean nativeBuildItemAtlas(java.nio.ByteBuffer pixels);
    private static native int nativeCreateItemAtlasTexture(java.nio.ByteBuffer pixels);
    private static native boolean nativeDeleteItemAtlasTexture(int texture);
    private static native int[] nativeBuildDroppedItemRenderBatch(long handle, float[] matrix,
            java.nio.ByteBuffer vertices, java.nio.ByteBuffer ranges);
    private static native int nativeDrawDroppedItems(int program, int positionLocation,
            int uvLocation, int matrixLocation, int chunkOffsetLocation, int samplerLocation,
            int atlasTexture, float[] matrix, int vertexBuffer, int vertexCount,
            java.nio.ByteBuffer ranges, int rangeCount);
    private static native void nativeDeleteTerrainProgram(int program);
    private static native void nativeInitializeGlesContext();
    private static native boolean nativeResizeGlesViewport(int width, int height);
    private static native void nativeClearGlesFrame();
    private static native int nativeDrawTerrain(int program, int positionLocation, int colorLocation,
            int uvLocation, int atlasTileLocation, int matrixLocation, int chunkOffsetLocation,
            int atlasLocation, int atlasTexture, float[] matrix, java.nio.ByteBuffer commands,
            int count, int outlineBuffer, boolean outlineEnabled, int blockX, int blockY, int blockZ);
    private static native int[] nativeCreateArrayBuffer(int size, java.nio.ByteBuffer data);
    private static native boolean nativeUpdateArrayBufferSubData(
            int buffer, java.nio.ByteBuffer data, int size);
    private static native boolean nativeDeleteArrayBuffer(int buffer);
    private static native boolean nativeDeleteArrayBuffers(int[] buffers);
    private static native boolean nativeClearGlErrors();
    static native String nativeNewWorldId();
    static native int nativeMaxWorldCatalogueEntries();
    static native String[] nativeSortWorldIds(String[] worldIds);
    static native long nativeWorldFileBounds(String logicalName);
    static native int nativeMaxLegacyChunkListingEntries();
    static native int[] nativeLegacyChunkCoordinates(String[] fileNames);
    static native int nativeMaxGenerationCleanupFiles();
    static native String[] nativeObsoleteGenerationFiles(String[] fileNames, byte[] committedManifest);
    static native String nativeAtomicReplace(WorldDocumentStorage storage, String logicalName, byte[] bytes);
    static native String nativeRecoverDocument(WorldDocumentStorage storage, String logicalName);
    static native boolean nativeIsValidWorldId(String worldId);
    private static native boolean nativeCameraMatrix(float[] pose, int width, int height, float[] output);
    private static native int nativeBuildDrawCommands(float[] matrix,
            java.nio.ByteBuffer candidates, java.nio.ByteBuffer output, int count, int[] statsOut);
    private static native long nativeEstimateFrameInterval(long elapsedVsyncs,
            long targetIntervalNanos, long observedVsyncGapNanos);
    private static native long nativeCreateOrLoad(long seed, WorldDocumentStorage storage);
    private static native boolean nativeSetHudActionState(long handle, int actionId, boolean pressed);
    private static native int nativeGameplayFrame(long handle, float moveX, float moveY,
            float lookDx, float lookDy, boolean jumpTap, int hotbarSlot,
            float deltaSeconds, java.nio.ByteBuffer stateOutput);
    private static native int[] nativeCraftingState(long handle);
    private static native boolean nativeSetItemBrowserOpen(long handle, boolean open);
    private static native boolean nativeItemBrowserIsOpen(long handle);
    private static native boolean nativeSetVillagerPanelOpen(long handle, boolean open);
    private static native boolean nativeVillagerPanelIsOpen(long handle);
    private static native String[] nativeItemBrowserPage(long handle, String query, int category, int navigation, int pageSize);
    private static native String[] nativeItemBrowserRecipes(long handle, String itemKey, int direction);
    private static native int nativeMoveInventoryToCrafting(long handle, int inventorySlot, int gridSlot, int amount);
    private static native int nativeMoveInventoryToCraftingAll(long handle, int inventorySlot, int gridSlot);
    private static native int nativeMoveInventoryToFirstCraftingSlot(long handle, int inventorySlot);
    private static native int nativeSplitInventoryStackToFirstEmptySlot(long handle, int sourceSlot);
    private static native int nativeTapInventorySlot(long handle, int slot);
    private static native void nativeClearInventorySelection(long handle);
    private static native int nativeInventorySelectionSlot(long handle);
    private static native int nativeTapCraftingSlot(long handle, int gridSlot);
    private static native int nativeCraftingSelectionSlot(long handle);
    private static native int nativeInteractVillager(long handle, long entityId, int actionId, int tradeAvailable);
    private static native long nativeNearestVillager(long handle, float maxDistance);
    private static native String nativeVillagerInteractionRow(long handle, long entityId);
    private static native int nativeOfferVillagerQuest(long handle, long entityId);
    private static native int nativeCompleteVillagerQuest(long handle, long entityId);
    private static native int[] nativeVillagerModelRenderLimits();
    private static native int[] nativeBuildVillagerModelRenderBatch(long handle, java.nio.ByteBuffer vertices);
    private static native int[] nativeCreateVillagerModelProgram();
    private static native int nativeDrawVillagerModels(int program, int position, int color,
            int matrixLocation, float[] matrix, int vertexBuffer, int vertexCount);
    private static native byte[] nativeVillagerRenderSnapshot(long handle);
    private static native long nativeVillagerAppearance(long handle, long entityId);
    private static native int nativeVillagerMarriageStatus(long handle, long entityId);
    private static native int nativeProposeVillagerMarriage(long handle, long entityId);
    private static native int nativeAcceptVillagerMarriage(long handle, long entityId);
    private static native int nativeCancelVillagerMarriage(long handle, long entityId);
    private static native int nativeDivorceVillagerFromPlayer(long handle, long entityId);
    private static native int nativeReturnCraftingSlot(long handle, int gridSlot);
    private static native int nativeMoveCraftingToInventory(long handle, int gridSlot, int inventorySlot);
    private static native int nativeReturnAllCrafting(long handle);
    private static native int nativeCraftOne(long handle);
    private static native int nativeMoveInventoryStack(long handle, int from, int to);
    private static native int nativeApplyInventoryDrag(long handle, int sourceKind, int sourceSlot,
            int destinationKind, int destinationSlot);
    private static native int nativeSplitInventoryStack(long handle, int from, int to, int amount);
    private static native int nativeSwapInventorySlots(long handle, int first, int second);
    private static native long nativePrepareGameplaySave(long handle);
    private static native long nativeCommitGameplaySaveSnapshot(long ticket, WorldDocumentStorage storage);
    private static native int nativeCompleteGameplaySave(long handle, long ticket, boolean succeeded);

    private static native long nativeCreateFromStorage(WorldDocumentStorage storage, long seed);
    private static native void nativeDestroy(long handle);
    private static native boolean nativeSetPlayerViewRotation(long handle, float yawDegrees, float pitchDegrees);
    private static native float[] nativePlayerPose(long handle);
    private static native byte[] nativeDroppedItemRenderSnapshot(long handle);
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
            long frameIntervalNanos, long targetFrameNanos, long nowNanos);
    private static native int nativeNextMeshUploadInto(long handle, int[] positionOut, java.nio.ByteBuffer output);
    private static native boolean nativeAcknowledgeMeshUpload(long handle, int x, int z);
    private static native boolean nativeReleaseMeshUpload(long handle, int x, int z);
    private static native int nativeNextGpuRemoval(long handle, int[] positionOut);
    private static native boolean nativeAcknowledgeGpuRemoval(long handle, int x, int z);
    private static native int[] nativeMemoryStats(long handle);
    private static native int[] nativeFrameMetrics(long handle);
    private static native boolean nativeRecordFrameInterval(long handle, long intervalNanos);
}
