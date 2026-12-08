package dev.rustoria.app;

import android.app.Activity;
import android.content.Context;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.opengl.GLES20;
import android.opengl.GLSurfaceView;
import android.opengl.Matrix;
import android.os.Bundle;
import android.view.Choreographer;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.Locale;

import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

/** OpenGL ES 2.0 preview of deterministic Rust-generated voxel terrain. */
public final class GlesPreviewActivity extends Activity {
    private GLSurfaceView surface;
    private TerrainRenderer renderer;
    private TextView telemetry;
    private TextView[] hotbarViews;
    private TextView[] inventoryViews;
    private TextView[] craftingViews;
    private TextView craftingOutput;
    private LinearLayout hotbarContainer;
    private LinearLayout inventoryPanel;
    private TextView pausePanel;
    private TextView crosshair;
    private boolean framePumpActive;
    private float lastX;
    private float lastY;
    private float movementOriginX;
    private float movementOriginY;
    private boolean movementTouch;
    private boolean movementMoved;
    private int movementPointerId = -1;
    private int lookPointerId = -1;
    private final Choreographer.FrameCallback framePump = new Choreographer.FrameCallback() {
        @Override public void doFrame(long frameTimeNanos) {
            if (!framePumpActive || surface == null || renderer == null) return;
            if (renderer != null) renderer.onVsync(frameTimeNanos);
            surface.requestRender();
            if (framePumpActive) Choreographer.getInstance().postFrameCallback(this);
        }
    };

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        surface = new GLSurfaceView(this);
        surface.setEGLContextClientVersion(2);
        // Force a fresh GL object set after resume; pauseSession releases the
        // old set while its context is still current on the GL thread.
        surface.setPreserveEGLContextOnPause(false);
        try {
            System.loadLibrary("rustoria_engine");
        } catch (LinkageError error) {
            TextView unavailable = new TextView(this);
            unavailable.setText("Rust terrain engine unavailable: " + error.getMessage());
            unavailable.setTextColor(0xFFEFF5FA);
            unavailable.setGravity(Gravity.CENTER);
            setContentView(unavailable);
            return;
        }
        Uri treeUri = getIntent().getData();
        String worldId = getIntent().getStringExtra("world_id");
        if (treeUri == null || worldId == null || !worldId.matches("[A-Za-z0-9_-]{1,48}")) {
            TextView unavailable = new TextView(this);
            unavailable.setText("Open a world from the Rustoria world catalogue.");
            unavailable.setTextColor(0xFFEFF5FA);
            unavailable.setGravity(Gravity.CENTER);
            setContentView(unavailable);
            return;
        }
        long seed = getIntent().getLongExtra("world_seed", System.nanoTime());
        renderer = new TerrainRenderer(getApplicationContext(), treeUri, worldId, seed,
                this::publishTelemetry, this::publishHudState, this::publishCraftingState);
        renderer.setSurface(surface);
        surface.setRenderer(renderer);
        surface.setRenderMode(GLSurfaceView.RENDERMODE_WHEN_DIRTY);
        surface.setOnTouchListener((view, event) -> {
            int action = event.getActionMasked();
            int actionIndex = event.getActionIndex();
            if (action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_POINTER_DOWN) {
                int pointerId = event.getPointerId(actionIndex);
                float x = event.getX(actionIndex);
                float y = event.getY(actionIndex);
                if (x < view.getWidth() * 0.42f && movementPointerId == -1) {
                    movementPointerId = pointerId;
                    movementTouch = true;
                    movementMoved = false;
                    movementOriginX = x;
                    movementOriginY = y;
                    renderer.setMoveInput(0f, 0f);
                } else if (lookPointerId == -1) {
                    lookPointerId = pointerId;
                    lastX = x;
                    lastY = y;
                }
                return true;
            }
            if (action == MotionEvent.ACTION_MOVE) {
                float radius = 72f * getResources().getDisplayMetrics().density;
                for (int index = 0; index < event.getPointerCount(); index++) {
                    int pointerId = event.getPointerId(index);
                    float x = event.getX(index);
                    float y = event.getY(index);
                    if (pointerId == movementPointerId) {
                        float moveX = x - movementOriginX;
                        float moveY = y - movementOriginY;
                        movementMoved |= Math.abs(moveX) + Math.abs(moveY) > radius * 0.18f;
                        renderer.setMoveInput(clamp(moveX / radius), clamp(-moveY / radius));
                    } else if (pointerId == lookPointerId) {
                        float dx = x - lastX;
                        float dy = y - lastY;
                        lastX = x;
                        lastY = y;
                        renderer.rotate(dx * 0.28f, dy * 0.28f);
                    }
                }
                surface.requestRender();
                return true;
            }
            if (action == MotionEvent.ACTION_POINTER_UP || action == MotionEvent.ACTION_UP) {
                int pointerId = event.getPointerId(actionIndex);
                if (pointerId == movementPointerId) {
                    if (!movementMoved) renderer.requestJump();
                    movementPointerId = -1;
                    movementTouch = false;
                    renderer.setMoveInput(0f, 0f);
                }
                if (pointerId == lookPointerId) lookPointerId = -1;
                surface.requestRender();
                return true;
            }
            if (action == MotionEvent.ACTION_CANCEL) {
                movementPointerId = -1;
                lookPointerId = -1;
                movementTouch = false;
                movementMoved = false;
                renderer.setMoveInput(0f, 0f);
                surface.requestRender();
                return true;
            }
            return true;
        });

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(0xFF0A0F18);
        root.addView(surface, new FrameLayout.LayoutParams(-1, -1));

        TextView label = new TextView(this);
        label.setText("RUSTORIA · RUST PLAYER SESSION · GLES2\nLeft finger: move · second finger: look · JUMP button");
        label.setTextColor(0xFFEFF5FA);
        label.setTextSize(14);
        label.setGravity(Gravity.CENTER);
        label.setPadding(20, 14, 20, 14);
        FrameLayout.LayoutParams labelParams = new FrameLayout.LayoutParams(
                -1, -2, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        root.addView(label, labelParams);

        TextView jump = new TextView(this);
        jump.setText("JUMP");
        jump.setTextColor(0xFFEFF5FA);
        jump.setTextSize(14);
        jump.setGravity(Gravity.CENTER);
        jump.setBackgroundColor(0xAA193737);
        jump.setPadding(22, 16, 22, 16);
        jump.setOnTouchListener((button, event) -> {
            int action = event.getActionMasked();
            if (action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_MOVE) {
                renderer.setActionState(0, true);
                surface.requestRender();
            } else if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
                renderer.setActionState(0, false);
                surface.requestRender();
            }
            return true;
        });
        FrameLayout.LayoutParams jumpParams = new FrameLayout.LayoutParams(
                -2, -2, Gravity.BOTTOM | Gravity.RIGHT);
        int margin = Math.round(20 * getResources().getDisplayMetrics().density);
        jumpParams.setMargins(margin, margin, margin, margin);
        root.addView(jump, jumpParams);
        telemetry = new TextView(this);
        telemetry.setText("Waiting for Rust gameplay telemetry…");
        telemetry.setTextColor(0xFFE0E8F0);
        telemetry.setTextSize(11);
        telemetry.setPadding(12, 8, 12, 8);
        FrameLayout.LayoutParams telemetryParams = new FrameLayout.LayoutParams(
                -1, -2, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        telemetryParams.setMargins(dp(12), 0, dp(12), dp(164));
        root.addView(telemetry, telemetryParams);

        addActionControl(root, renderer, "MINE", 1, Gravity.BOTTOM | Gravity.RIGHT, 100, 20, 0);
        addActionControl(root, renderer, "PLACE", 2, Gravity.BOTTOM | Gravity.RIGHT, 180, 20, 0);
        addActionControl(root, renderer, "BAG", 4, Gravity.TOP | Gravity.RIGHT, 20, 0, 82);
        addActionControl(root, renderer, "PAUSE", 3, Gravity.TOP | Gravity.RIGHT, 100, 0, 82);
        addActionControl(root, renderer, "PLAY", 5, Gravity.TOP | Gravity.RIGHT, 180, 0, 82);
        hotbarContainer = addHotbarControls(root, renderer);
        addInventoryPanel(root);
        addPausePanel(root);
        addCrosshair(root);
        setContentView(root);
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private GradientDrawable controlBackground() {
        GradientDrawable background = new GradientDrawable();
        background.setColor(0xAA182435);
        background.setCornerRadius(dp(28));
        background.setStroke(dp(2), 0xFF71859A);
        return background;
    }

    private void addActionControl(FrameLayout root, TerrainRenderer target, String label,
            int action, int gravity, int rightMargin, int bottomMargin, int topMargin) {
        TextView control = new TextView(this);
        control.setText(label);
        control.setTextColor(0xFFF3F7FC);
        control.setTextSize(11);
        control.setGravity(Gravity.CENTER);
        control.setBackground(controlBackground());
        FrameLayout.LayoutParams params =
                new FrameLayout.LayoutParams(dp(68), dp(68), gravity);
        params.setMargins(0, dp(topMargin), dp(rightMargin), dp(bottomMargin));
        root.addView(control, params);
        control.setOnTouchListener((view, event) -> {
            int type = event.getActionMasked();
            if (type == MotionEvent.ACTION_DOWN) {
                target.setActionState(action, true);
            } else if (type == MotionEvent.ACTION_MOVE && action <= 2) {
                target.setActionState(action, true);
            } else if (type == MotionEvent.ACTION_UP || type == MotionEvent.ACTION_CANCEL) {
                target.setActionState(action, false);
            }
            return true;
        });
    }

    private GradientDrawable selectedControlBackground() {
        GradientDrawable background = new GradientDrawable();
        background.setColor(0xDD315F83);
        background.setCornerRadius(dp(10));
        background.setStroke(dp(3), 0xFFF4F8FC);
        return background;
    }

    private LinearLayout addHotbarControls(FrameLayout root, TerrainRenderer target) {
        LinearLayout hotbar = new LinearLayout(this);
        hotbar.setOrientation(LinearLayout.HORIZONTAL);
        hotbar.setGravity(Gravity.CENTER);
        FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(
                -2, dp(48), Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        params.setMargins(0, 0, 0, dp(112));
        root.addView(hotbar, params);
        TextView[] cells = new TextView[9];
        hotbarViews = cells;
        for (int slot = 0; slot < cells.length; slot++) {
            final int selectedSlot = slot;
            TextView cell = new TextView(this);
            cell.setText(Integer.toString(slot + 1));
            cell.setTextColor(0xFFF3F7FC);
            cell.setTextSize(12);
            cell.setGravity(Gravity.CENTER);
            cell.setBackground(slot == 0 ? selectedControlBackground() : controlBackground());
            LinearLayout.LayoutParams cellParams =
                    new LinearLayout.LayoutParams(dp(34), dp(44));
            cellParams.setMargins(dp(1), 0, dp(1), 0);
            hotbar.addView(cell, cellParams);
            cell.setOnClickListener(view -> {
                target.selectHotbar(selectedSlot);
                for (int index = 0; index < cells.length; index++) {
                    cells[index].setBackground(index == selectedSlot
                            ? selectedControlBackground() : controlBackground());
                }
            });
            cells[slot] = cell;
        }
        return hotbar;
    }

    private GradientDrawable panelBackground() {
        GradientDrawable background = new GradientDrawable();
        background.setColor(0xEE0A1422);
        background.setCornerRadius(dp(16));
        background.setStroke(dp(2), 0xFF71859A);
        return background;
    }

    private void addInventoryPanel(FrameLayout root) {
        inventoryPanel = new LinearLayout(this);
        inventoryPanel.setOrientation(LinearLayout.VERTICAL);
        inventoryPanel.setGravity(Gravity.CENTER);
        inventoryPanel.setPadding(dp(8), dp(8), dp(8), dp(8));
        inventoryPanel.setBackground(panelBackground());
        FrameLayout.LayoutParams panelParams = new FrameLayout.LayoutParams(
                dp(324), dp(390), Gravity.CENTER);
        root.addView(inventoryPanel, panelParams);

        TextView heading = new TextView(this);
        heading.setText("INVENTORY");
        heading.setTextColor(0xFFF3F7FC);
        heading.setTextSize(14);
        heading.setGravity(Gravity.CENTER);
        inventoryPanel.addView(heading, new LinearLayout.LayoutParams(-1, dp(28)));

        TextView craftingHeading = new TextView(this);
        craftingHeading.setText("CRAFTING · 3 × 3");
        craftingHeading.setTextColor(0xFFF3F7FC);
        craftingHeading.setTextSize(12);
        craftingHeading.setGravity(Gravity.CENTER);
        inventoryPanel.addView(craftingHeading, new LinearLayout.LayoutParams(-1, dp(24)));

        craftingViews = new TextView[9];
        for (int rowIndex = 0; rowIndex < 3; rowIndex++) {
            LinearLayout row = new LinearLayout(this);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.setGravity(Gravity.CENTER);
            inventoryPanel.addView(row, new LinearLayout.LayoutParams(-1, dp(36)));
            for (int column = 0; column < 3; column++) {
                int gridSlot = rowIndex * 3 + column;
                TextView cell = new TextView(this);
                cell.setText("·");
                cell.setTextColor(0xFFF3F7FC);
                cell.setTextSize(10);
                cell.setGravity(Gravity.CENTER);
                cell.setBackground(controlBackground());
                LinearLayout.LayoutParams cellParams =
                        new LinearLayout.LayoutParams(dp(38), dp(32));
                cellParams.setMargins(dp(2), 0, dp(2), 0);
                row.addView(cell, cellParams);
                craftingViews[gridSlot] = cell;
                cell.setOnClickListener(view -> surface.queueEvent(() -> {
                    if (renderer != null) renderer.returnCraftingSlot(gridSlot);
                }));
            }
        }

        LinearLayout craftingActions = new LinearLayout(this);
        craftingActions.setOrientation(LinearLayout.HORIZONTAL);
        craftingActions.setGravity(Gravity.CENTER);
        inventoryPanel.addView(craftingActions,
                new LinearLayout.LayoutParams(-1, dp(38)));
        craftingOutput = new TextView(this);
        craftingOutput.setText("OUTPUT");
        craftingOutput.setTextColor(0xFFF3F7FC);
        craftingOutput.setTextSize(10);
        craftingOutput.setGravity(Gravity.CENTER);
        craftingOutput.setBackground(selectedControlBackground());
        craftingActions.addView(craftingOutput,
                new LinearLayout.LayoutParams(dp(76), dp(34)));
        craftingOutput.setOnClickListener(view ->
                surface.queueEvent(() -> {
                    if (renderer != null) renderer.craftOne();
                }));
        TextView returnAll = new TextView(this);
        returnAll.setText("RETURN");
        returnAll.setTextColor(0xFFF3F7FC);
        returnAll.setTextSize(10);
        returnAll.setGravity(Gravity.CENTER);
        returnAll.setBackground(controlBackground());
        LinearLayout.LayoutParams returnParams =
                new LinearLayout.LayoutParams(dp(76), dp(34));
        returnParams.setMargins(dp(8), 0, 0, 0);
        craftingActions.addView(returnAll, returnParams);
        returnAll.setOnClickListener(view ->
                surface.queueEvent(() -> {
                    if (renderer != null) renderer.returnAllCrafting();
                }));

        inventoryViews = new TextView[27];
        for (int rowIndex = 0; rowIndex < 3; rowIndex++) {
            LinearLayout row = new LinearLayout(this);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.setGravity(Gravity.CENTER);
            LinearLayout.LayoutParams rowParams =
                    new LinearLayout.LayoutParams(-1, dp(48));
            inventoryPanel.addView(row, rowParams);
            for (int column = 0; column < 9; column++) {
                int slot = rowIndex * 9 + column;
                TextView cell = new TextView(this);
                cell.setText(Integer.toString(slot + 1));
                cell.setTextColor(0xFFF3F7FC);
                cell.setTextSize(10);
                cell.setGravity(Gravity.CENTER);
                cell.setBackground(slot < 9
                        ? selectedControlBackground() : controlBackground());
                LinearLayout.LayoutParams cellParams =
                        new LinearLayout.LayoutParams(dp(32), dp(42));
                cellParams.setMargins(dp(1), 0, dp(1), 0);
                row.addView(cell, cellParams);
                inventoryViews[slot] = cell;
                cell.setOnClickListener(view ->
                        surface.queueEvent(() -> {
                            if (renderer != null) renderer.moveInventoryIntoCrafting(slot);
                        }));
            }
        }
        inventoryPanel.setVisibility(View.GONE);
    }

    private void addPausePanel(FrameLayout root) {
        pausePanel = new TextView(this);
        pausePanel.setText("PAUSED\nTap PLAY to resume");
        pausePanel.setTextColor(0xFFF3F7FC);
        pausePanel.setTextSize(16);
        pausePanel.setGravity(Gravity.CENTER);
        pausePanel.setBackground(panelBackground());
        FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(
                dp(260), dp(96), Gravity.CENTER);
        root.addView(pausePanel, params);
        pausePanel.setVisibility(View.GONE);
    }

    private void addCrosshair(FrameLayout root) {
        crosshair = new TextView(this);
        crosshair.setText("+");
        crosshair.setTextColor(0xF2FFFFFF);
        crosshair.setTextSize(24);
        crosshair.setGravity(Gravity.CENTER);
        FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(
                dp(32), dp(32), Gravity.CENTER);
        root.addView(crosshair, params);
    }

    private void publishHudState(int[] state) {
        if (hotbarViews == null || inventoryViews == null || state == null) return;
        int selected = state[0];
        int flags = state[55];
        boolean paused = (flags & 1) != 0;
        boolean inventoryOpen = (flags & 2) != 0;
        runOnUiThread(() -> {
            for (int slot = 0; slot < 9; slot++) {
                int itemIndex = state[1 + slot * 2];
                int count = state[2 + slot * 2];
                String label = NativeTerrainBridge.itemLabel(itemIndex);
                hotbarViews[slot].setText(count > 0
                        ? label + "\n" + count
                        : Integer.toString(slot + 1));
                hotbarViews[slot].setBackground(slot == selected
                        ? selectedControlBackground() : controlBackground());
            }
            for (int slot = 0; slot < 27; slot++) {
                int itemIndex = state[1 + slot * 2];
                int count = state[2 + slot * 2];
                String label = NativeTerrainBridge.itemLabel(itemIndex);
                inventoryViews[slot].setText(count > 0
                        ? label + "\n" + count
                        : Integer.toString(slot + 1));
                inventoryViews[slot].setBackground(slot < 9 && slot == selected
                        ? selectedControlBackground() : controlBackground());
            }
            hotbarContainer.setVisibility(inventoryOpen || paused ? View.GONE : View.VISIBLE);
            inventoryPanel.setVisibility(inventoryOpen ? View.VISIBLE : View.GONE);
            pausePanel.setVisibility(paused ? View.VISIBLE : View.GONE);
            crosshair.setVisibility(inventoryOpen || paused ? View.GONE : View.VISIBLE);
        });
    }

    private void publishCraftingState(int[] state) {
        if (craftingViews == null || craftingOutput == null || state == null || state.length < 20) return;
        runOnUiThread(() -> {
            for (int slot = 0; slot < 9; slot++) {
                int item = state[slot * 2];
                int count = state[slot * 2 + 1];
                craftingViews[slot].setText(count > 0
                        ? NativeTerrainBridge.itemLabel(item) + "\n" + count : "·");
            }
            int outputItem = state[18];
            int outputCount = state[19];
            craftingOutput.setText(outputCount > 0
                    ? NativeTerrainBridge.itemLabel(outputItem) + "\n" + outputCount : "OUTPUT");
            craftingOutput.setAlpha(outputCount > 0 ? 1f : 0.55f);
        });
    }

    private void publishTelemetry(String value) {
        runOnUiThread(() -> {
            if (telemetry != null) telemetry.setText(value);
        });
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (surface != null && renderer != null) {
            surface.onResume();
            framePumpActive = true;
            Choreographer.getInstance().removeFrameCallback(framePump);
            Choreographer.getInstance().postFrameCallback(framePump);
        }
    }

    @Override
    protected void onDestroy() {
        // Renderer shutdown is queued before GLSurfaceView is paused in
        // onPause(). Queueing work here is too late: its GL thread may already
        // be asleep and never deliver the final save-ticket completion.
        super.onDestroy();
    }

    @Override
    protected void onPause() {
        framePumpActive = false;
        Choreographer.getInstance().removeFrameCallback(framePump);
        if (surface != null) {
            if (renderer != null) {
                boolean closeRenderer = isFinishing() || isChangingConfigurations();
                surface.queueEvent(() -> {
                    if (closeRenderer) renderer.release();
                    else renderer.pauseSession();
                });
            }
            surface.onPause();
        }
        super.onPause();
    }

    private static float clamp(float value) {
        return Math.max(-1f, Math.min(1f, value));
    }

    private static final class TerrainRenderer implements GLSurfaceView.Renderer {
        private final Context appContext;
        private final Uri treeUri;
        private final String worldId;
        private final long worldSeed;
        private final java.util.function.Consumer<String> telemetrySink;
        private final java.util.function.Consumer<int[]> hudSink;
        private final java.util.function.Consumer<int[]> craftingSink;
        private final ExecutorService sessionOpener = Executors.newSingleThreadExecutor(runnable -> {
            Thread thread = new Thread(runnable, "Rustoria-World-Open");
            thread.setDaemon(true);
            return thread;
        });
        private volatile NativeTerrainBridge pendingTerrain;
        private volatile boolean openStarted;
        private volatile boolean disposed;
        private volatile WorldDocumentStorage activeStorage;
        private GLSurfaceView ownerSurface;
        private final WorldSaveWorker saveWorker = new WorldSaveWorker();
        private volatile boolean saveInFlight;
        private volatile int finalSaveAttempts;
        private long lastAutosaveNanos;

        TerrainRenderer(Context context, Uri treeUri, String worldId, long worldSeed,
                java.util.function.Consumer<String> telemetrySink,
                java.util.function.Consumer<int[]> hudSink,
                java.util.function.Consumer<int[]> craftingSink) {
            this.appContext = context.getApplicationContext();
            this.treeUri = treeUri;
            this.worldId = worldId;
            this.worldSeed = worldSeed;
            this.telemetrySink = telemetrySink;
            this.hudSink = hudSink;
            this.craftingSink = craftingSink;
        }

        void setSurface(GLSurfaceView surface) {
            ownerSurface = surface;
        }

        private void openSessionAsync() {
            if (openStarted || disposed) return;
            openStarted = true;
            sessionOpener.execute(() -> {
                NativeTerrainBridge opened = null;
                try {
                    // SAF enumeration and manifest/chunk reads stay off the GL thread.
                    WorldDocumentStorage storage =
                            new WorldDocumentStorage(appContext, treeUri, worldId);
                    activeStorage = storage;
                    opened = new NativeTerrainBridge(worldSeed, storage);
                    if (disposed) {
                        opened.close();
                        return;
                    }
                    pendingTerrain = opened;
                } catch (Exception | LinkageError failure) {
                    if (opened != null) {
                        try { opened.close(); } catch (RuntimeException ignored) { }
                    }
                    android.util.Log.e("Rustoria", "Could not open world " + worldId, failure);
                }
            });
        }

        private static final String VERTEX =
                "attribute vec3 aPosition;\n" +
                "attribute vec3 aColor;\n" +
                "uniform mat4 uMvp;\n" +
                "uniform vec2 uChunkOffset;\n" +
                "varying vec3 vColor;\n" +
                "void main(){ vec3 p=vec3((aPosition.x/16.0+uChunkOffset.x)*0.28," +
                "aPosition.y*0.0175-1.12," +
                "(aPosition.z/16.0+uChunkOffset.y)*0.28); " +
                "gl_Position=uMvp*vec4(p,1.0); vColor=aColor; }";
        private static final String FRAGMENT =
                "precision mediump float;\n" +
                "varying vec3 vColor;\n" +
                "void main(){ gl_FragColor=vec4(vColor,1.0); }";

        private static final int MAX_PACKED_MESH_BYTES =
                NativeTerrainBridge.MAX_PACKED_MESH_BYTES_PER_CHUNK;
        private static final int MAX_GPU_MESH_BYTES = 24 * 1024 * 1024;
        private static final int MAX_GPU_RESIDENT_CHUNKS =
                MAX_GPU_MESH_BYTES / MAX_PACKED_MESH_BYTES - 1;
        private static final int MAX_RETIRED_GPU_BUFFERS = 96;
        private final java.util.HashMap<Long, GpuChunk> chunks = new java.util.HashMap<>(32);
        private final java.util.HashSet<Long> evictedThisFrame = new java.util.HashSet<>(32);
        // Fixed storage keeps failed GL deletions bounded without allocating on retry.
        private final int[] retiredBufferIds = new int[MAX_RETIRED_GPU_BUFFERS];
        private final int[] retiredBufferBytes = new int[MAX_RETIRED_GPU_BUFFERS];
        private int retiredBufferCount;
        private int gpuMeshBytes;
        private long frameNumber;
        private final float[] projection = new float[16];
        private final float[] view = new float[16];
        private final float[] model = new float[16];
        private final float[] viewModel = new float[16];
        private final float[] mvp = new float[16];
        // Fixed direct buffers batch all visibility tests in Rust without per-frame allocation.
        private final GpuChunk[] frameChunkScratch =
                new GpuChunk[NativeTerrainBridge.MAX_FRUSTUM_SPHERES];
        private final ByteBuffer frustumSphereBuffer = ByteBuffer.allocateDirect(
                NativeTerrainBridge.MAX_FRUSTUM_SPHERES * 4 * Float.BYTES)
                .order(ByteOrder.nativeOrder());
        private final ByteBuffer visibilityMaskBuffer = ByteBuffer.allocateDirect(
                NativeTerrainBridge.MAX_FRUSTUM_SPHERES).order(ByteOrder.nativeOrder());
        private int visibleGpuChunks;
        private int culledGpuChunks;
        private int drawCallsThisFrame;
        private long uploadedBytesThisFrame;
        // One bounded reusable transfer buffer avoids a new JNI byte[] and a second copy per mesh.
        private ByteBuffer uploadBuffer;
        private final int[] positionScratch = new int[2];
        private static final int OUTLINE_VERTEX_COUNT = 24;
        private static final int OUTLINE_BUFFER_BYTES = OUTLINE_VERTEX_COUNT * 10;
        private static final int[][] BLOCK_CORNERS = {
                {0, 0, 0}, {1, 0, 0}, {1, 1, 0}, {0, 1, 0},
                {0, 0, 1}, {1, 0, 1}, {1, 1, 1}, {0, 1, 1}
        };
        private static final int[] BLOCK_EDGES = {
                0, 1, 1, 2, 2, 3, 3, 0,
                4, 5, 5, 6, 6, 7, 7, 4,
                0, 4, 1, 5, 2, 6, 3, 7
        };
        private final ByteBuffer outlineVertices = ByteBuffer.allocateDirect(OUTLINE_BUFFER_BYTES)
                .order(ByteOrder.nativeOrder());
        private int outlineBufferId;
        private final int[] glBufferScratch = new int[1];
        private NativeTerrainBridge terrain;
        private int program;
        private int positionLocation;
        private int colorLocation;
        private int matrixLocation;
        private int chunkOffsetLocation;
        private volatile float angleX;
        private volatile float angleY;
        private volatile float moveStrafe;
        private volatile float moveForward;
        private volatile boolean jumpRequested;
        private volatile boolean viewRotationDirty;
        private final float[] playerPose = new float[5];
        private boolean hasPlayerPose;
        private boolean spawnTerrainReady;
        private long simulationAccumulatorNanos;
        private long lastSimulationNanos;
        private long lastTickNanos;
        private long lastFrameNanos;
        private long frameIntervalNanos = 16_666_667L;
        private long maxFrameIntervalSinceTick = 16_666_667L;
        private long lastVsyncFrameTimeNanos;
        private volatile long vsyncSequence;
        private volatile long latestVsyncIntervalNanos = 16_666_667L;
        private long consumedVsyncSequence;
        private volatile long latestObservedVsyncGapNanos = 16_666_667L;
        private final AtomicInteger pendingLookDxMilli = new AtomicInteger();
        private final AtomicInteger pendingLookDyMilli = new AtomicInteger();
        private final AtomicInteger movementXMilli = new AtomicInteger();
        private final AtomicInteger movementYMilli = new AtomicInteger();
        private final AtomicInteger pendingHotbarSlot = new AtomicInteger(-1);
        private final AtomicBoolean jumpHeld = new AtomicBoolean();
        private final AtomicBoolean mineHeld = new AtomicBoolean();
        private final AtomicBoolean placeHeld = new AtomicBoolean();
        private final AtomicBoolean pausePressed = new AtomicBoolean();
        private final AtomicBoolean inventoryPressed = new AtomicBoolean();
        private final AtomicBoolean resumePressed = new AtomicBoolean();
        private int[] latestHudState = new int[56];
        private float playerWorldX = 8.5f;
        private float playerWorldZ = 8.5f;
        private long lastHotbarUiUpdateNanos;
        private long lastTelemetryNanos;

        void onVsync(long frameTimeNanos) {
            if (lastVsyncFrameTimeNanos != 0L) {
                long interval = frameTimeNanos - lastVsyncFrameTimeNanos;
                if (interval >= 4_000_000L) {
                    latestObservedVsyncGapNanos = Math.min(interval, 250_000_000L);
                }
                if (interval >= 4_000_000L && interval <= 100_000_000L) {
                    latestVsyncIntervalNanos = interval;
                }
            }
            lastVsyncFrameTimeNanos = frameTimeNanos;
            vsyncSequence++;
        }

        int visibleGpuChunkCount() { return visibleGpuChunks; }

        int culledGpuChunkCount() { return culledGpuChunks; }

        int drawCallsThisFrame() { return drawCallsThisFrame; }

        long uploadedBytesThisFrame() { return uploadedBytesThisFrame; }

        int gpuMeshBytes() { return gpuMeshBytes; }

        void rotate(float dx, float dy) {
            pendingLookDxMilli.addAndGet(Math.round(dx * 1000f));
            pendingLookDyMilli.addAndGet(Math.round(dy * 1000f));
        }

        void setMoveInput(float strafe, float forward) {
            movementXMilli.set(Math.round(clamp(strafe) * 1000f));
            movementYMilli.set(Math.round(clamp(forward) * 1000f));
        }

        void requestJump() {
            jumpHeld.set(true);
        }

        void setActionState(int action, boolean pressed) {
            switch (action) {
                case 0: jumpHeld.set(pressed); break;
                case 1: mineHeld.set(pressed); break;
                case 2: placeHeld.set(pressed); break;
                case 3: if (pressed) pausePressed.set(true); break;
                case 4: if (pressed) inventoryPressed.set(true); break;
                case 5: if (pressed) resumePressed.set(true); break;
                default: break;
            }
        }

        void selectHotbar(int slot) {
            if (slot >= 0 && slot < 9) pendingHotbarSlot.set(slot);
        }

        void moveInventoryIntoCrafting(int inventorySlot) {
            if (terrain == null || inventorySlot < 0 || inventorySlot >= 27) return;
            int count = latestHudState[2 + inventorySlot * 2];
            if (count <= 0) return;
            int[] state = terrain.craftingState();
            for (int gridSlot = 0; gridSlot < 9; gridSlot++) {
                if (state[gridSlot * 2 + 1] == 0) {
                    if (terrain.moveInventoryToCrafting(inventorySlot, gridSlot, count)) {
                        craftingSink.accept(terrain.craftingState());
                    }
                    return;
                }
            }
        }

        void returnCraftingSlot(int gridSlot) {
            if (terrain != null && terrain.returnCraftingSlot(gridSlot)) {
                craftingSink.accept(terrain.craftingState());
            }
        }

        void returnAllCrafting() {
            if (terrain != null && terrain.returnAllCrafting()) {
                craftingSink.accept(terrain.craftingState());
            }
        }

        void craftOne() {
            if (terrain != null && terrain.craftOne()) {
                craftingSink.accept(terrain.craftingState());
            }
        }

        void clearInput() {
            setMoveInput(0f, 0f);
            pendingLookDxMilli.set(0);
            pendingLookDyMilli.set(0);
            jumpHeld.set(false);
            mineHeld.set(false);
            placeHeld.set(false);
            pausePressed.set(false);
            inventoryPressed.set(false);
            resumePressed.set(false);
            pendingHotbarSlot.set(-1);
        }

        /** Runs on the GL thread before GLSurfaceView pauses its context. */
        void pauseSession() {
            // Do not carry held controls or wall-clock time across backgrounding.
            clearInput();
            jumpRequested = false;
            simulationAccumulatorNanos = 0L;
            lastSimulationNanos = 0L;
            requestSave(1);
            // Keep the authoritative Rust world session alive across EGL loss.
            // Release native upload ownership before discarding context objects.
            if (terrain != null) {
                for (GpuChunk chunk : chunks.values()) {
                    terrain.releaseMeshUpload(chunk.x, chunk.z);
                }
            }
            releaseGpuResources();
        }

        private void requestSave(int reason) {
            if (terrain == null || activeStorage == null || saveInFlight) return;
            final long ticket;
            try {
                ticket = terrain.prepareGameplaySave();
            } catch (RuntimeException failure) {
                android.util.Log.e("Rustoria", "Could not capture world save snapshot", failure);
                // A final snapshot that cannot be captured cannot be retried by
                // the worker. Preserve the last committed manifest and release
                // the native session rather than leaking it after Activity close.
                if (disposed && reason == 2) finishClose();
                return;
            }
            if (ticket == 0L) {
                if (disposed && reason == 2) finishClose();
                return;
            }
            if (reason == 2) finalSaveAttempts++;
            saveInFlight = true;
            boolean accepted = saveWorker.submitGameplay(ticket, activeStorage, (completedTicket, succeeded) -> {
                int result = 0;
                if (terrain != null) {
                    try {
                        result = terrain.completeGameplaySave(completedTicket, succeeded);
                    } catch (RuntimeException failure) {
                        android.util.Log.e("Rustoria", "Could not complete world save", failure);
                    }
                }
                final int completionResult = result;
                Runnable finish = () -> {
                    boolean completed = completionResult > 0;
                    boolean followUpSave = completionResult == 2;
                    saveInFlight = false;
                    if (disposed) {
                        if (finalSaveAttempts < 3) requestSave(2);
                        else finishClose();
                    } else if (succeeded && completed && followUpSave) {
                        requestSave(0);
                    }
                };
                GLSurfaceView surface = ownerSurface;
                if (surface != null) {
                    try {
                        surface.queueEvent(finish);
                    } catch (RuntimeException failure) {
                        saveInFlight = false;
                        if (disposed) finishClose();
                    }
                } else {
                    saveInFlight = false;
                    if (disposed) finishClose();
                }
            });
            if (!accepted) {
                saveInFlight = false;
                terrain.completeGameplaySave(ticket, false);
                if (disposed) {
                    if (finalSaveAttempts < 3) requestSave(2);
                    else finishClose();
                }
            }
        }

        private void finishClose() {
            saveWorker.close();
            closeNativeSession();
        }

        private void closeNativeSession() {
            if (terrain != null) {
                terrain.close();
                terrain = null;
            }
        }

        /** Releases only objects owned by the currently active EGL context. */
        private void releaseGpuResources() {
            int bufferCount = chunks.size() + retiredBufferCount + (outlineBufferId == 0 ? 0 : 1);
            if (bufferCount > 0) {
                int[] buffers = new int[bufferCount];
                int index = 0;
                for (GpuChunk chunk : chunks.values()) buffers[index++] = chunk.buffer;
                for (int retired = 0; retired < retiredBufferCount; retired++) {
                    buffers[index++] = retiredBufferIds[retired];
                }
                if (outlineBufferId != 0) buffers[index++] = outlineBufferId;
                GLES20.glDeleteBuffers(buffers.length, buffers, 0);
            }
            chunks.clear();
            outlineBufferId = 0;
            retiredBufferCount = 0;
            gpuMeshBytes = 0;
            if (program != 0) {
                GLES20.glDeleteProgram(program);
                program = 0;
            }
        }

        void release() {
            clearInput();
            jumpRequested = false;
            simulationAccumulatorNanos = 0L;
            lastSimulationNanos = 0L;
            disposed = true;
            requestSave(2);
            NativeTerrainBridge pending = pendingTerrain;
            pendingTerrain = null;
            if (pending != null) {
                try { pending.close(); } catch (RuntimeException ignored) { }
            }
            if (terrain == null && !saveInFlight) saveWorker.close();
            releaseGpuResources();
            sessionOpener.shutdown();
        }

        @Override
        public void onSurfaceCreated(GL10 gl, EGLConfig config) {
            // A recreated EGL context invalidates GPU handles, not the saved
            // world session. Re-open only when no session is currently attached.
            if (terrain == null && pendingTerrain == null) openSessionAsync();
            if (terrain != null) {
                for (GpuChunk chunk : chunks.values()) {
                    terrain.releaseMeshUpload(chunk.x, chunk.z);
                }
            }
            lastFrameNanos = 0L;
            maxFrameIntervalSinceTick = latestVsyncIntervalNanos;
            latestObservedVsyncGapNanos = latestVsyncIntervalNanos;
            consumedVsyncSequence = vsyncSequence;
            chunks.clear();
            outlineBufferId = 0;
            retiredBufferCount = 0;
            gpuMeshBytes = 0;
            program = 0;
            GLES20.glClearColor(0.04f, 0.06f, 0.10f, 1f);
            GLES20.glEnable(GLES20.GL_DEPTH_TEST);

            int vertex = compile(GLES20.GL_VERTEX_SHADER, VERTEX);
            int fragment = 0;
            try {
                fragment = compile(GLES20.GL_FRAGMENT_SHADER, FRAGMENT);
                program = GLES20.glCreateProgram();
                if (program == 0) {
                    throw new IllegalStateException("GLES2 could not allocate shader program");
                }
                GLES20.glAttachShader(program, vertex);
                GLES20.glAttachShader(program, fragment);
                GLES20.glBindAttribLocation(program, 0, "aPosition");
                GLES20.glBindAttribLocation(program, 1, "aColor");
                GLES20.glLinkProgram(program);
                int[] status = new int[1];
                GLES20.glGetProgramiv(program, GLES20.GL_LINK_STATUS, status, 0);
                if (status[0] == 0) {
                    String log = GLES20.glGetProgramInfoLog(program);
                    throw new IllegalStateException("GLES2 shader link failed: " + log);
                }
            } catch (RuntimeException failure) {
                if (program != 0) {
                    GLES20.glDeleteProgram(program);
                    program = 0;
                }
                throw failure;
            } finally {
                GLES20.glDeleteShader(vertex);
                if (fragment != 0) GLES20.glDeleteShader(fragment);
            }
            positionLocation = GLES20.glGetAttribLocation(program, "aPosition");
            colorLocation = GLES20.glGetAttribLocation(program, "aColor");
            matrixLocation = GLES20.glGetUniformLocation(program, "uMvp");
            chunkOffsetLocation = GLES20.glGetUniformLocation(program, "uChunkOffset");
            int[] outlineBuffer = new int[1];
            GLES20.glGenBuffers(1, outlineBuffer, 0);
            outlineBufferId = outlineBuffer[0];
            if (outlineBufferId != 0) {
                GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, outlineBufferId);
                GLES20.glBufferData(GLES20.GL_ARRAY_BUFFER, OUTLINE_BUFFER_BYTES, null,
                        GLES20.GL_DYNAMIC_DRAW);
                GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
            }
        }

        @Override
        public void onSurfaceChanged(GL10 gl, int width, int height) {
            GLES20.glViewport(0, 0, width, height);
            float aspect = width / (float) Math.max(1, height);
            Matrix.perspectiveM(projection, 0, 52f, aspect, 0.1f, 30f);
        }

        @Override
        public void onDrawFrame(GL10 gl) {
            GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT | GLES20.GL_DEPTH_BUFFER_BIT);
            if (program == 0) return;
            if (terrain == null) {
                NativeTerrainBridge ready = pendingTerrain;
                if (ready != null) {
                    pendingTerrain = null;
                    terrain = ready;
                } else {
                    return;
                }
            }
            uploadedBytesThisFrame = 0L;

            long now = System.nanoTime();
            if (lastAutosaveNanos == 0L) lastAutosaveNanos = now;
            if (now - lastAutosaveNanos >= 60_000_000_000L) {
                lastAutosaveNanos = now;
                requestSave(0);
            }

            long currentVsyncSequence = vsyncSequence;
            long elapsedVsyncs = currentVsyncSequence - consumedVsyncSequence;
            if (elapsedVsyncs > 0L) {
                // Saturate before multiplying so a long pause or a delayed
                // callback cannot overflow the signed nanosecond counter.
                    frameIntervalNanos = NativeTerrainBridge.estimateFrameInterval(
                        elapsedVsyncs, latestVsyncIntervalNanos, latestObservedVsyncGapNanos);
                consumedVsyncSequence = currentVsyncSequence;
            } else if (lastFrameNanos != 0L) {
                // Fallback for the initial frame before Choreographer has
                // delivered a timestamp to the renderer.
                frameIntervalNanos = Math.max(1L, now - lastFrameNanos);
            }
            lastFrameNanos = now;
            // Capture every rendered-frame interval, not only the coarser
            // terrain tick's worst interval, so rolling averages remain meaningful.
            terrain.recordFrameInterval(frameIntervalNanos);
            maxFrameIntervalSinceTick = Math.max(
                    maxFrameIntervalSinceTick, frameIntervalNanos);

            int spawnChunkX = (int) Math.floor(playerWorldX / 16f);
            int spawnChunkZ = (int) Math.floor(playerWorldZ / 16f);
            if (!spawnTerrainReady) {
                spawnTerrainReady = chunks.containsKey(chunkKey(spawnChunkX, spawnChunkZ));
            }
            float deltaSeconds = Math.min(frameIntervalNanos / 1_000_000_000f, 0.25f);
            ByteBuffer gameplayState = terrain.gameplayFrame(
                    spawnTerrainReady ? movementXMilli.get() / 1000f : 0f,
                    spawnTerrainReady ? movementYMilli.get() / 1000f : 0f,
                    pendingLookDxMilli.getAndSet(0) / 1000f,
                    pendingLookDyMilli.getAndSet(0) / 1000f,
                    spawnTerrainReady && jumpHeld.get(),
                    spawnTerrainReady && mineHeld.get(),
                    spawnTerrainReady && placeHeld.get(),
                    pausePressed.getAndSet(false),
                    inventoryPressed.getAndSet(false),
                    resumePressed.getAndSet(false),
                    pendingHotbarSlot.getAndSet(-1),
                    spawnTerrainReady ? deltaSeconds : 0f);
            if (gameplayState != null) {
                playerPose[0] = gameplayState.getFloat(0);
                playerPose[1] = gameplayState.getFloat(4);
                playerPose[2] = gameplayState.getFloat(8);
                playerPose[3] = gameplayState.getFloat(12);
                playerPose[4] = gameplayState.getFloat(16);
                playerWorldX = playerPose[0];
                playerWorldZ = playerPose[2];
                if (now - lastHotbarUiUpdateNanos >= 250_000_000L) {
                    lastHotbarUiUpdateNanos = now;
                    latestHudState = readHudState(gameplayState);
                    hudSink.accept(latestHudState);
                    craftingSink.accept(terrain.craftingState());
                }
            }

            // Terrain scheduling remains bounded to 30 Hz, while the renderer
            // follows display vsync. Rust adjusts generation, meshing and upload
            // budgets from observed frame pacing and CPU-memory pressure.
            if (now - lastTickNanos >= 33_000_000L) {
                lastTickNanos = now;
                int centerChunkX = (int) Math.floor(playerPose[0] / 16.0f);
                int centerChunkZ = (int) Math.floor(playerPose[2] / 16.0f);
                int uploadBudget = terrain.tick(centerChunkX, centerChunkZ, maxFrameIntervalSinceTick,
                        latestVsyncIntervalNanos);
                maxFrameIntervalSinceTick = latestVsyncIntervalNanos;
                // Process old-world deletions before uploads: a coordinate may
                // already have been regenerated and uploaded in this same tick.
                drainRetiredGpuBuffers(96);
                // Never upload a regenerated coordinate while an older
                // deletion notification for that coordinate is still pending.
                if (drainGpuRemovals(96)) {
                    drainMeshUploads(uploadBudget);
                }
                if (now - lastTelemetryNanos >= 1_000_000_000L) {
                    lastTelemetryNanos = now;
                    publishRuntimeTelemetry();
                }
            }

            // The gameplay session reports yaw/pitch in radians.
            final float horizontalScale = 0.28f / 16f;
            final float verticalScale = 0.0175f;
            float yawRadians = playerPose[3];
            float pitchRadians = playerPose[4];
            float sinYaw = (float) Math.sin(yawRadians);
            float cosYaw = (float) Math.cos(yawRadians);
            float sinPitch = (float) Math.sin(pitchRadians);
            float cosPitch = (float) Math.cos(pitchRadians);
            float eyeX = playerPose[0] * horizontalScale;
            float eyeY = playerPose[1] * verticalScale - 1.12f + 1.62f * verticalScale;
            float eyeZ = playerPose[2] * horizontalScale;
            float lookX = eyeX - sinYaw * cosPitch * horizontalScale;
            float lookY = eyeY - sinPitch * verticalScale;
            float lookZ = eyeZ + cosYaw * cosPitch * horizontalScale;
            Matrix.setLookAtM(view, 0, eyeX, eyeY, eyeZ,
                    lookX, lookY, lookZ, 0f, 1f, 0f);
            Matrix.setIdentityM(model, 0);
            Matrix.multiplyMM(viewModel, 0, view, 0, model, 0);
            Matrix.multiplyMM(mvp, 0, projection, 0, viewModel, 0);

            frameNumber++;
            visibleGpuChunks = 0;
            culledGpuChunks = 0;
            drawCallsThisFrame = 0;
            GLES20.glUseProgram(program);
            GLES20.glUniformMatrix4fv(matrixLocation, 1, false, mvp, 0);
            GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
            GLES20.glEnableVertexAttribArray(positionLocation);
            GLES20.glEnableVertexAttribArray(colorLocation);
            frustumSphereBuffer.clear();
            int cullCount = 0;
            for (GpuChunk chunk : chunks.values()) {
                if (cullCount >= frameChunkScratch.length) break;
                frameChunkScratch[cullCount] = chunk;
                // Coordinates and conservative radius are packed as platform data;
                // the actual plane extraction and visibility decisions are Rust-owned.
                frustumSphereBuffer.putFloat((chunk.x + 0.5f) * 0.28f);
                frustumSphereBuffer.putFloat(0.025f);
                frustumSphereBuffer.putFloat((chunk.z + 0.5f) * 0.28f);
                frustumSphereBuffer.putFloat(0.72f);
                cullCount++;
            }
            frustumSphereBuffer.flip();
            visibilityMaskBuffer.clear();
            int culledCount = NativeTerrainBridge.cullSpheres(
                    mvp, frustumSphereBuffer, visibilityMaskBuffer, cullCount);
            boolean hasVisibilityMask = culledCount == cullCount;
            for (int i = 0; i < cullCount; i++) {
                GpuChunk chunk = frameChunkScratch[i];
                frameChunkScratch[i] = null;
                if (hasVisibilityMask && visibilityMaskBuffer.get(i) == 0) {
                    culledGpuChunks++;
                    continue;
                }
                visibleGpuChunks++;
                chunk.lastUsedFrame = frameNumber;
                GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, chunk.buffer);
                GLES20.glVertexAttribPointer(positionLocation, 3, GLES20.GL_UNSIGNED_SHORT,
                        false, 10, 0);
                GLES20.glVertexAttribPointer(colorLocation, 3, GLES20.GL_UNSIGNED_BYTE,
                        true, 10, 6);
                GLES20.glUniform2f(chunkOffsetLocation, chunk.x, chunk.z);
                GLES20.glDrawArrays(GLES20.GL_TRIANGLES, 0, chunk.vertexCount);
                drawCallsThisFrame++;
            }
            drawTargetOutline(gameplayState);
            GLES20.glDisableVertexAttribArray(positionLocation);
            GLES20.glDisableVertexAttribArray(colorLocation);
            GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
        }

        private static int[] readHudState(ByteBuffer state) {
            int[] values = new int[56];
            values[0] = Math.max(0, Math.min(8, (int) state.getFloat(48)));
            for (int slot = 0; slot < 27; slot++) {
                int sourceOffset = 52 + slot * 8;
                values[1 + slot * 2] = (int) state.getFloat(sourceOffset);
                values[2 + slot * 2] = (int) state.getFloat(sourceOffset + 4);
            }
            values[55] = (int) state.getFloat(44);
            return values;
        }

        private void drawTargetOutline(ByteBuffer gameplayState) {
            if (outlineBufferId == 0 || gameplayState == null
                    || gameplayState.getFloat(24) < 0.5f) {
                return;
            }
            int blockX = (int) gameplayState.getFloat(28);
            int blockY = (int) gameplayState.getFloat(32);
            int blockZ = (int) gameplayState.getFloat(36);
            int chunkX = Math.floorDiv(blockX, 16);
            int chunkZ = Math.floorDiv(blockZ, 16);
            int localX = Math.floorMod(blockX, 16);
            int localZ = Math.floorMod(blockZ, 16);

            outlineVertices.clear();
            for (int cornerIndex : BLOCK_EDGES) {
                int[] corner = BLOCK_CORNERS[cornerIndex];
                outlineVertices.putShort((short) (localX + corner[0]));
                outlineVertices.putShort((short) (blockY + corner[1]));
                outlineVertices.putShort((short) (localZ + corner[2]));
                outlineVertices.put((byte) 255);
                outlineVertices.put((byte) 240);
                outlineVertices.put((byte) 32);
            }
            outlineVertices.flip();

            GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, outlineBufferId);
            GLES20.glBufferSubData(
                    GLES20.GL_ARRAY_BUFFER, 0, outlineVertices.remaining(), outlineVertices);
            GLES20.glVertexAttribPointer(positionLocation, 3, GLES20.GL_UNSIGNED_SHORT,
                    false, 10, 0);
            GLES20.glVertexAttribPointer(colorLocation, 3, GLES20.GL_UNSIGNED_BYTE,
                    true, 10, 6);
            GLES20.glUniform2f(chunkOffsetLocation, chunkX, chunkZ);
            GLES20.glLineWidth(2f);
            GLES20.glDepthFunc(GLES20.GL_LEQUAL);
            GLES20.glDrawArrays(GLES20.GL_LINES, 0, OUTLINE_VERTEX_COUNT);
            GLES20.glDepthFunc(GLES20.GL_LESS);
        }

        private void publishRuntimeTelemetry() {
            int[] frame = terrain.frameMetrics();
            int[] memory = terrain.memoryStats();
            if (frame == null || memory == null || frame.length < 7 || memory.length < 7) return;
            String value = String.format(Locale.US,
                    "Frame avg %.2f ms · p95 %.2f ms · p99 %.2f ms · worst %.2f ms · est. %.1f FPS\n"
                            + "CPU meshes %.1f MiB · worker estimate %.1f MiB\n"
                            + "Loaded chunks %d · CPU meshes %d · excludes scratch/direct/GPU memory",
                    frame[1] / 1000.0,
                    frame[5] / 1000.0,
                    frame[6] / 1000.0,
                    frame[2] / 1000.0,
                    frame[3] / 1000.0,
                    memory[4] / (1024.0 * 1024.0),
                    memory[3] / (1024.0 * 1024.0),
                    memory[5],
                    memory[6]);
            telemetrySink.accept(value);
        }

        private void drainMeshUploads(int maximum) {
            if (maximum <= 0) return;
            evictedThisFrame.clear();
            // Allocate the bounded transfer buffer only when the first mesh is ready.
            if (uploadBuffer == null) {
                try {
                    uploadBuffer = ByteBuffer.allocateDirect(MAX_PACKED_MESH_BYTES)
                            .order(ByteOrder.nativeOrder());
                } catch (OutOfMemoryError allocationFailure) {
                    // Leave the Rust mesh unacknowledged; a later tick may
                    // retry after transient native-memory pressure subsides.
                    return;
                }
            }
            for (int i = 0; i < maximum; i++) {
                uploadBuffer.clear();
                int packedLength = terrain.nextMeshUploadInto(positionScratch, uploadBuffer);
                if (packedLength <= 0
                        || packedLength > MAX_PACKED_MESH_BYTES
                        || packedLength % 10 != 0) {
                    break;
                }
                uploadBuffer.position(0);
                uploadBuffer.limit(packedLength);

                long key = chunkKey(positionScratch[0], positionScratch[1]);
                // A just-evicted coordinate is not eligible for re-upload in
                // this same drain pass; it can be reconsidered on the next tick.
                if (evictedThisFrame.contains(key)) continue;
                GpuChunk existing = chunks.get(key);
                int previousBytes = existing == null ? 0 : existing.bytes;
                if (existing == null && chunks.size() >= MAX_GPU_RESIDENT_CHUNKS) break;
                if (retiredBufferCount > 0) {
                    // Do not allocate more GPU storage while any failed delete
                    // is outstanding. This bounds memory and prevents LRU churn.
                    break;
                }
                // Reserve the complete replacement payload while the previous
                // VBO remains valid. This keeps failed updates transactional.
                if (!ensureGpuCapacity(packedLength, key)) break;
                if (!clearGlErrors()) break;

                glBufferScratch[0] = 0;
                GLES20.glGenBuffers(1, glBufferScratch, 0);
                int replacementBuffer = glBufferScratch[0];
                int generateError = GLES20.glGetError();
                if (generateError != GLES20.GL_NO_ERROR || replacementBuffer == 0) {
                    if (replacementBuffer != 0) {
                        discardStagedBuffer(replacementBuffer, packedLength);
                    }
                    continue;
                }

                GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, replacementBuffer);
                int bindError = GLES20.glGetError();
                if (bindError == GLES20.GL_NO_ERROR) {
                    GLES20.glBufferData(GLES20.GL_ARRAY_BUFFER, packedLength,
                            uploadBuffer, GLES20.GL_DYNAMIC_DRAW);
                }
                int uploadError = GLES20.glGetError();
                GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
                int unbindError = GLES20.glGetError();
                if (bindError != GLES20.GL_NO_ERROR
                        || uploadError != GLES20.GL_NO_ERROR
                        || unbindError != GLES20.GL_NO_ERROR) {
                    discardStagedBuffer(replacementBuffer, packedLength);
                    continue;
                }

                // Prepare Java bookkeeping before acknowledging the Rust
                // revision. Allocation failure must not strand an acknowledged
                // mesh without a tracked VBO.
                final GpuChunk uploaded;
                try {
                    uploaded = new GpuChunk(positionScratch[0], positionScratch[1],
                            replacementBuffer, packedLength / 10, packedLength, frameNumber);
                    chunks.put(key, uploaded);
                } catch (OutOfMemoryError allocationFailure) {
                    if (existing == null) chunks.remove(key);
                    else chunks.put(key, existing);
                    discardStagedBuffer(replacementBuffer, packedLength);
                    continue;
                }

                // Rust may reject an acknowledgement if the CPU mesh revision
                // changed while this payload was being prepared. Restore the
                // previous map entry and discard the staged replacement.
                if (!terrain.acknowledgeMeshUpload(positionScratch[0], positionScratch[1])) {
                    if (existing == null) chunks.remove(key);
                    else chunks.put(key, existing);
                    discardStagedBuffer(replacementBuffer, packedLength);
                    continue;
                }

                gpuMeshBytes += packedLength;
                uploadedBytesThisFrame += packedLength;
                // Delete the old VBO only after Rust and GLES both accepted
                // the replacement. If deletion fails, retain its handle and
                // payload charge until a later GL-thread retry succeeds.
                if (existing != null) {
                    glBufferScratch[0] = existing.buffer;
                    GLES20.glDeleteBuffers(1, glBufferScratch, 0);
                    if (GLES20.glGetError() == GLES20.GL_NO_ERROR) {
                        gpuMeshBytes = Math.max(0, gpuMeshBytes - previousBytes);
                    } else {
                        addRetiredBuffer(existing.buffer, previousBytes);
                    }
                }
            }
        }

        /** Clears stale GL errors without an unbounded loop. */
        private static boolean clearGlErrors() {
            for (int errors = 0; errors < 8; errors++) {
                if (GLES20.glGetError() == GLES20.GL_NO_ERROR) return true;
            }
            return false;
        }

        private void drainRetiredGpuBuffers(int maximum) {
            for (int i = retiredBufferCount - 1; i >= 0 && maximum > 0; i--, maximum--) {
                if (!clearGlErrors()) break;
                glBufferScratch[0] = retiredBufferIds[i];
                GLES20.glDeleteBuffers(1, glBufferScratch, 0);
                if (GLES20.glGetError() != GLES20.GL_NO_ERROR) continue;
                gpuMeshBytes = Math.max(0, gpuMeshBytes - retiredBufferBytes[i]);
                int last = --retiredBufferCount;
                retiredBufferIds[i] = retiredBufferIds[last];
                retiredBufferBytes[i] = retiredBufferBytes[last];
                retiredBufferIds[last] = 0;
                retiredBufferBytes[last] = 0;
            }
        }

        private void addRetiredBuffer(int buffer, int bytes) {
            if (retiredBufferCount >= MAX_RETIRED_GPU_BUFFERS) return;
            retiredBufferIds[retiredBufferCount] = buffer;
            retiredBufferBytes[retiredBufferCount] = bytes;
            retiredBufferCount++;
        }

        private void discardStagedBuffer(int buffer, int bytes) {
            glBufferScratch[0] = buffer;
            GLES20.glDeleteBuffers(1, glBufferScratch, 0);
            if (GLES20.glGetError() != GLES20.GL_NO_ERROR) {
                addRetiredBuffer(buffer, bytes);
                gpuMeshBytes += bytes;
            }
        }

        private boolean drainGpuRemovals(int maximum) {
            int processed = 0;
            for (; processed < maximum; processed++) {
                int removalStatus = terrain.nextGpuRemoval(positionScratch);
                if (removalStatus == 0) return true;
                if (removalStatus < 0) return false;
                long key = chunkKey(positionScratch[0], positionScratch[1]);
                GpuChunk pending = chunks.get(key);
                if (pending != null) {
                    // Do not drop the Rust notification or Java accounting if
                    // GLES rejects deletion; retry it on a later render tick.
                    if (!clearGlErrors()) return false;
                    glBufferScratch[0] = pending.buffer;
                    GLES20.glDeleteBuffers(1, glBufferScratch, 0);
                    if (GLES20.glGetError() != GLES20.GL_NO_ERROR) return false;
                    chunks.remove(key);
                    gpuMeshBytes = Math.max(0, gpuMeshBytes - pending.bytes);
                }
                // A missing Java entry means this VBO was already evicted and
                // deleted by the LRU path, so the notification is now obsolete.
                if (!terrain.acknowledgeGpuRemoval(positionScratch[0], positionScratch[1])) {
                    return false;
                }
            }
            // Conservatively defer uploads for one frame when the work budget
            // was exhausted; the next call confirms whether the queue is empty.
            return processed < maximum;
        }

        private boolean ensureGpuCapacity(int additionalBytes, long protectedKey) {
            while ((long) gpuMeshBytes + additionalBytes > MAX_GPU_MESH_BYTES) {
                long oldestKey = 0L;
                GpuChunk oldest = null;
                for (java.util.Map.Entry<Long, GpuChunk> entry : chunks.entrySet()) {
                    if (entry.getKey() == protectedKey) continue;
                    GpuChunk candidate = entry.getValue();
                    if (oldest == null || candidate.lastUsedFrame < oldest.lastUsedFrame) {
                        oldest = candidate;
                        oldestKey = entry.getKey();
                    }
                }
                if (oldest == null || retiredBufferCount >= MAX_RETIRED_GPU_BUFFERS) {
                    return false;
                }
                // Rust must first relinquish the uploaded revision. If JNI
                // cannot confirm that transition, keep the live VBO untouched.
                if (!clearGlErrors()) return false;
                if (!terrain.releaseMeshUpload(oldest.x, oldest.z)) return false;
                evictedThisFrame.add(oldestKey);
                glBufferScratch[0] = oldest.buffer;
                GLES20.glDeleteBuffers(1, glBufferScratch, 0);
                if (GLES20.glGetError() != GLES20.GL_NO_ERROR) {
                    // Rust can now re-offer this mesh, but the failed GL handle
                    // remains charged until a later deletion retry succeeds.
                    chunks.remove(oldestKey);
                    addRetiredBuffer(oldest.buffer, oldest.bytes);
                    return false;
                }
                chunks.remove(oldestKey);
                gpuMeshBytes = Math.max(0, gpuMeshBytes - oldest.bytes);
            }
            return true;
        }

        private static long chunkKey(int x, int z) {
            return (((long) x) << 32) ^ (z & 0xFFFF_FFFFL);
        }

        private static final class GpuChunk {
            final int x;
            final int z;
            final int buffer;
            int vertexCount;
            int bytes;
            long lastUsedFrame;

            GpuChunk(int x, int z, int buffer, int vertexCount,
                    int bytes, long lastUsedFrame) {
                this.x = x;
                this.z = z;
                this.buffer = buffer;
                this.vertexCount = vertexCount;
                this.bytes = bytes;
                this.lastUsedFrame = lastUsedFrame;
            }
        }

        private static int compile(int type, String source) {
            int shader = GLES20.glCreateShader(type);
            if (shader == 0) {
                throw new IllegalStateException("GLES2 could not allocate shader");
            }
            GLES20.glShaderSource(shader, source);
            GLES20.glCompileShader(shader);
            int[] status = new int[1];
            GLES20.glGetShaderiv(shader, GLES20.GL_COMPILE_STATUS, status, 0);
            if (status[0] == 0) {
                String log = GLES20.glGetShaderInfoLog(shader);
                GLES20.glDeleteShader(shader);
                throw new IllegalStateException("GLES2 shader compile failed: " + log);
            }
            return shader;
        }
    }
}
