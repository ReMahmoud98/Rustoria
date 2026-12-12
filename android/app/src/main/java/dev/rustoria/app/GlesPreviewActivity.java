package dev.rustoria.app;

import android.app.Activity;
import android.content.Context;
import android.content.ClipData;
import android.content.ClipDescription;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.opengl.GLSurfaceView;
import android.os.Bundle;
import android.view.Choreographer;
import android.view.DragEvent;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.widget.FrameLayout;
import android.widget.EditText;
import android.widget.ScrollView;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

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
    private LinearLayout pausePanel;
    private TextView pauseStatus;
    private TextView crosshair;
    private LinearLayout itemBrowserPanel;
    private EditText itemBrowserQuery;
    private LinearLayout itemBrowserResults;
    private TextView itemBrowserStatus;
    private LinearLayout villagerPanel;
    private TextView villagerPanelStatus;
    private TextView villagerQuestObjective;
    private boolean framePumpActive;
    private final ByteBuffer touchPointerBuffer =
            ByteBuffer.allocateDirect(NativeTerrainBridge.MAX_TOUCH_POINTERS * 12).order(ByteOrder.nativeOrder());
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
            unavailable.setTextColor(NativeTerrainBridge.HUD_COLOR_HEADING_TEXT);
            unavailable.setGravity(Gravity.CENTER);
            setContentView(unavailable);
            return;
        }
        Uri treeUri = getIntent().getData();
        String worldId = getIntent().getStringExtra("world_id");
        if (treeUri == null || worldId == null
                || !NativeTerrainBridge.nativeIsValidWorldId(worldId)) {
            TextView unavailable = new TextView(this);
            unavailable.setText("Open a world from the Rustoria world catalogue.");
            unavailable.setTextColor(NativeTerrainBridge.HUD_COLOR_HEADING_TEXT);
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
            int pointerCount = Math.min(event.getPointerCount(), NativeTerrainBridge.MAX_TOUCH_POINTERS);
            int actionPointerId = action == MotionEvent.ACTION_CANCEL
                    || pointerCount == 0 ? -1 : event.getPointerId(event.getActionIndex());
            touchPointerBuffer.clear();
            for (int index = 0; index < pointerCount; index++) {
                touchPointerBuffer.putInt(event.getPointerId(index));
                touchPointerBuffer.putFloat(event.getX(index));
                touchPointerBuffer.putFloat(event.getY(index));
            }
            touchPointerBuffer.flip();
            float[] mapped = renderer.mapTouchEvent(
                    action, actionPointerId, view.getWidth(),
                    getResources().getDisplayMetrics().density,
                    touchPointerBuffer, pointerCount);
            if (mapped != null && mapped.length >= 5) {
                renderer.setMoveInput(mapped[0], mapped[1]);
                renderer.rotate(mapped[2], mapped[3]);
                if (mapped[4] >= 0.5f) renderer.requestJump();
            }
            surface.requestRender();
            return true;
        });

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(NativeTerrainBridge.HUD_COLOR_BACKGROUND);
        root.addView(surface, new FrameLayout.LayoutParams(-1, -1));

        TextView label = new TextView(this);
        label.setText(NativeTerrainBridge.HUD_STATIC_LABELS[5]);
        label.setTextColor(NativeTerrainBridge.HUD_COLOR_HEADING_TEXT);
        label.setTextSize(NativeTerrainBridge.HUD_TEXT_SECTION_SP);
        label.setGravity(Gravity.CENTER);
        label.setPadding(20, 14, 20, 14);
        FrameLayout.LayoutParams labelParams = new FrameLayout.LayoutParams(
                -1, -2, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        root.addView(label, labelParams);

        telemetry = new TextView(this);
        telemetry.setText("Waiting for Rust gameplay telemetry…");
        telemetry.setTextColor(NativeTerrainBridge.HUD_COLOR_TELEMETRY_TEXT);
        telemetry.setTextSize(NativeTerrainBridge.HUD_TEXT_BODY_SP);
        telemetry.setPadding(12, 8, 12, 8);
        FrameLayout.LayoutParams telemetryParams = new FrameLayout.LayoutParams(
                -1, -2, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        telemetryParams.setMargins(dp(12), 0, dp(12), dp(164));
        root.addView(telemetry, telemetryParams);

        addHudActionControls(root, renderer);
        hotbarContainer = addHotbarControls(root, renderer);
        addInventoryPanel(root);
        addPausePanel(root, renderer);
        addItemBrowserPanel(root, renderer);
        addVillagerPanel(root, renderer);
        addCrosshair(root);
        setContentView(root);
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private void resetInventoryDragVisuals() {
        if (inventoryViews != null) {
            for (TextView view : inventoryViews) {
                if (view != null) view.setAlpha(1f);
            }
        }
        if (craftingViews != null) {
            for (TextView view : craftingViews) {
                if (view != null) view.setAlpha(1f);
            }
        }
    }

    private GradientDrawable controlBackground() {
        GradientDrawable background = new GradientDrawable();
        background.setColor(NativeTerrainBridge.HUD_COLOR_CONTROL_FILL);
        background.setCornerRadius(dp(28));
        background.setStroke(dp(2), NativeTerrainBridge.HUD_COLOR_BORDER);
        return background;
    }

    private void addHudActionControls(FrameLayout root, TerrainRenderer target) {
        int[] descriptors = NativeTerrainBridge.HUD_ACTION_DESCRIPTORS;
        String[] labels = NativeTerrainBridge.HUD_ACTION_LABELS;
        for (int index = 0; index < labels.length; index++) {
            int offset = index * 5;
            int gravity = descriptors[offset + 1] == 0
                    ? Gravity.BOTTOM | Gravity.RIGHT : Gravity.TOP | Gravity.RIGHT;
            addActionControl(root, target, labels[index], descriptors[offset],
                    gravity, descriptors[offset + 2], descriptors[offset + 3],
                    descriptors[offset + 4]);
        }
    }

    private void addActionControl(FrameLayout root, TerrainRenderer target, String label,
            int action, int gravity, int rightMargin, int bottomMargin, int topMargin) {
        TextView control = new TextView(this);
        control.setText(label);
        control.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        control.setTextSize(NativeTerrainBridge.HUD_TEXT_BODY_SP);
        control.setGravity(Gravity.CENTER);
        control.setBackground(controlBackground());
        FrameLayout.LayoutParams params =
                new FrameLayout.LayoutParams(dp(NativeTerrainBridge.HUD_ACTION_SIZE_DP), dp(NativeTerrainBridge.HUD_ACTION_SIZE_DP), gravity);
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
            surface.requestRender();
            return true;
        });
    }

    private GradientDrawable inventorySelectionBackground() {
        GradientDrawable background = new GradientDrawable();
        background.setColor(NativeTerrainBridge.HUD_COLOR_INVENTORY_SELECTED_FILL);
        background.setCornerRadius(dp(10));
        background.setStroke(dp(3), NativeTerrainBridge.HUD_COLOR_INVENTORY_SELECTED_BORDER);
        return background;
    }

    private GradientDrawable selectedControlBackground() {
        GradientDrawable background = new GradientDrawable();
        background.setColor(NativeTerrainBridge.HUD_COLOR_SELECTED_FILL);
        background.setCornerRadius(dp(10));
        background.setStroke(dp(3), NativeTerrainBridge.HUD_COLOR_SELECTED_BORDER);
        return background;
    }

    private LinearLayout addHotbarControls(FrameLayout root, TerrainRenderer target) {
        LinearLayout hotbar = new LinearLayout(this);
        hotbar.setOrientation(LinearLayout.HORIZONTAL);
        hotbar.setGravity(Gravity.CENTER);
        FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(
                -2, dp(NativeTerrainBridge.HUD_HOTBAR_HEIGHT_DP), Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        params.setMargins(0, 0, 0, dp(NativeTerrainBridge.HUD_HOTBAR_BOTTOM_MARGIN_DP));
        root.addView(hotbar, params);
        TextView[] cells = new TextView[NativeTerrainBridge.HOTBAR_SLOTS];
        hotbarViews = cells;
        for (int slot = 0; slot < cells.length; slot++) {
            final int selectedSlot = slot;
            TextView cell = new TextView(this);
            cell.setText(Integer.toString(slot + 1));
            cell.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
            cell.setTextSize(NativeTerrainBridge.HUD_TEXT_BUTTON_SP);
            cell.setGravity(Gravity.CENTER);
            cell.setBackground(slot == 0 ? selectedControlBackground() : controlBackground());
            LinearLayout.LayoutParams cellParams =
                    new LinearLayout.LayoutParams(dp(NativeTerrainBridge.HUD_HOTBAR_CELL_WIDTH_DP), dp(NativeTerrainBridge.HUD_HOTBAR_CELL_HEIGHT_DP));
            cellParams.setMargins(dp(NativeTerrainBridge.HUD_HOTBAR_CELL_GAP_DP), 0, dp(NativeTerrainBridge.HUD_HOTBAR_CELL_GAP_DP), 0);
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
        background.setColor(NativeTerrainBridge.HUD_COLOR_PANEL_FILL);
        background.setCornerRadius(dp(16));
        background.setStroke(dp(2), NativeTerrainBridge.HUD_COLOR_BORDER);
        return background;
    }

    private void addInventoryPanel(FrameLayout root) {
        inventoryPanel = new LinearLayout(this);
        inventoryPanel.setOrientation(LinearLayout.VERTICAL);
        inventoryPanel.setGravity(Gravity.CENTER);
        inventoryPanel.setPadding(dp(8), dp(8), dp(8), dp(8));
        inventoryPanel.setBackground(panelBackground());
        FrameLayout.LayoutParams panelParams = new FrameLayout.LayoutParams(
                dp(NativeTerrainBridge.HUD_INVENTORY_PANEL_WIDTH_DP), dp(NativeTerrainBridge.HUD_INVENTORY_PANEL_HEIGHT_DP), Gravity.CENTER);
        root.addView(inventoryPanel, panelParams);

        TextView heading = new TextView(this);
        heading.setText(NativeTerrainBridge.HUD_STATIC_LABELS[0]);
        heading.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        heading.setTextSize(NativeTerrainBridge.HUD_TEXT_SECTION_SP);
        heading.setGravity(Gravity.CENTER);
        inventoryPanel.addView(heading, new LinearLayout.LayoutParams(-1, dp(NativeTerrainBridge.HUD_INVENTORY_HEADING_HEIGHT_DP)));

        TextView craftingHeading = new TextView(this);
        craftingHeading.setText(NativeTerrainBridge.HUD_STATIC_LABELS[1] + " · " + NativeTerrainBridge.CRAFTING_GRID_COLUMNS + " × " + NativeTerrainBridge.CRAFTING_GRID_COLUMNS);
        craftingHeading.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        craftingHeading.setTextSize(NativeTerrainBridge.HUD_TEXT_BUTTON_SP);
        craftingHeading.setGravity(Gravity.CENTER);
        inventoryPanel.addView(craftingHeading, new LinearLayout.LayoutParams(-1, dp(NativeTerrainBridge.HUD_CRAFTING_HEADING_HEIGHT_DP)));

        craftingViews = new TextView[NativeTerrainBridge.CRAFTING_GRID_SLOTS];
        for (int rowIndex = 0; rowIndex < NativeTerrainBridge.CRAFTING_GRID_SLOTS / NativeTerrainBridge.CRAFTING_GRID_COLUMNS; rowIndex++) {
            LinearLayout row = new LinearLayout(this);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.setGravity(Gravity.CENTER);
            inventoryPanel.addView(row, new LinearLayout.LayoutParams(-1, dp(NativeTerrainBridge.HUD_CRAFTING_ROW_HEIGHT_DP)));
            for (int column = 0; column < NativeTerrainBridge.CRAFTING_GRID_COLUMNS; column++) {
                int gridSlot = rowIndex * NativeTerrainBridge.CRAFTING_GRID_COLUMNS + column;
                TextView cell = new TextView(this);
                cell.setText("·");
                cell.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
                cell.setTextSize(NativeTerrainBridge.HUD_TEXT_SMALL_SP);
                cell.setGravity(Gravity.CENTER);
                cell.setBackground(controlBackground());
                LinearLayout.LayoutParams cellParams =
                        new LinearLayout.LayoutParams(dp(NativeTerrainBridge.HUD_CRAFTING_CELL_WIDTH_DP), dp(NativeTerrainBridge.HUD_CRAFTING_CELL_HEIGHT_DP));
                cellParams.setMargins(dp(NativeTerrainBridge.HUD_CRAFTING_CELL_GAP_DP), 0, dp(NativeTerrainBridge.HUD_CRAFTING_CELL_GAP_DP), 0);
                row.addView(cell, cellParams);
                craftingViews[gridSlot] = cell;
                final float[] craftingDragOrigin = new float[2];
                final boolean[] craftingDragStarted = new boolean[1];
                final int craftingDragSlop = ViewConfiguration.get(this).getScaledTouchSlop();
                cell.setOnTouchListener((view, event) -> {
                    if (event.getActionMasked() == MotionEvent.ACTION_DOWN) {
                        craftingDragOrigin[0] = event.getX();
                        craftingDragOrigin[1] = event.getY();
                        craftingDragStarted[0] = false;
                        return false;
                    }
                    if (event.getActionMasked() == MotionEvent.ACTION_MOVE && !craftingDragStarted[0]) {
                        float dx = event.getX() - craftingDragOrigin[0];
                        float dy = event.getY() - craftingDragOrigin[1];
                        if (dx * dx + dy * dy > craftingDragSlop * craftingDragSlop) {
                            ClipData data = ClipData.newPlainText(
                                    "rustoria-crafting-slot", Integer.toString(gridSlot));
                            View.DragShadowBuilder shadow = new View.DragShadowBuilder(view);
                            craftingDragStarted[0] = view.startDragAndDrop(data, shadow, null, 0);
                            if (craftingDragStarted[0]) {
                                view.setAlpha(0.65f);
                                return true;
                            }
                        }
                    }
                    if (event.getActionMasked() == MotionEvent.ACTION_UP
                            || event.getActionMasked() == MotionEvent.ACTION_CANCEL) {
                        boolean consumed = craftingDragStarted[0];
                        craftingDragStarted[0] = false;
                        view.setAlpha(1f);
                        return consumed;
                    }
                    return craftingDragStarted[0];
                });
                cell.setOnDragListener((view, event) -> {
                    if (event.getAction() == DragEvent.ACTION_DRAG_STARTED) {
                        return event.getClipDescription() != null
                                && event.getClipDescription().hasMimeType(
                                        ClipDescription.MIMETYPE_TEXT_PLAIN)
                                && "rustoria-inventory-slot".contentEquals(
                                        event.getClipDescription().getLabel());
                    }
                    if (event.getAction() == DragEvent.ACTION_DROP) {
                        int sourceSlot;
                        try {
                            sourceSlot = Integer.parseInt(
                                    event.getClipData().getItemAt(0).getText().toString());
                        } catch (RuntimeException invalidPayload) {
                            return false;
                        }
                        surface.queueEvent(() -> {
                            if (renderer != null && !renderer.applyInventoryDrag(0, sourceSlot, 1, gridSlot)) {
                                runOnUiThread(() -> Toast.makeText(
                                        GlesPreviewActivity.this,
                                        "Stack could not be moved into crafting",
                                        Toast.LENGTH_SHORT).show());
                            }
                        });
                        return true;
                    }
                    if (event.getAction() == DragEvent.ACTION_DRAG_ENDED) {
                        view.setAlpha(1f);
                        return true;
                    }
                    return true;
                });
                cell.setOnClickListener(view -> surface.queueEvent(() -> {
                    if (renderer != null) renderer.tapCraftingSlot(gridSlot);
                }));
            }
        }

        LinearLayout craftingActions = new LinearLayout(this);
        craftingActions.setOrientation(LinearLayout.HORIZONTAL);
        craftingActions.setGravity(Gravity.CENTER);
        inventoryPanel.addView(craftingActions,
                new LinearLayout.LayoutParams(-1, dp(NativeTerrainBridge.HUD_CRAFTING_ACTION_ROW_HEIGHT_DP)));
        craftingOutput = new TextView(this);
        craftingOutput.setText(NativeTerrainBridge.HUD_STATIC_LABELS[2]);
        craftingOutput.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        craftingOutput.setTextSize(NativeTerrainBridge.HUD_TEXT_SMALL_SP);
        craftingOutput.setGravity(Gravity.CENTER);
        craftingOutput.setBackground(selectedControlBackground());
        craftingActions.addView(craftingOutput,
                new LinearLayout.LayoutParams(dp(NativeTerrainBridge.HUD_CRAFTING_ACTION_WIDTH_DP), dp(NativeTerrainBridge.HUD_CRAFTING_ACTION_HEIGHT_DP)));
        craftingOutput.setOnClickListener(view ->
                surface.queueEvent(() -> {
                    if (renderer != null) renderer.craftOne();
                }));
        TextView returnAll = new TextView(this);
        returnAll.setText(NativeTerrainBridge.HUD_STATIC_LABELS[3]);
        returnAll.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        returnAll.setTextSize(NativeTerrainBridge.HUD_TEXT_SMALL_SP);
        returnAll.setGravity(Gravity.CENTER);
        returnAll.setBackground(controlBackground());
        LinearLayout.LayoutParams returnParams =
                new LinearLayout.LayoutParams(dp(NativeTerrainBridge.HUD_CRAFTING_ACTION_WIDTH_DP), dp(NativeTerrainBridge.HUD_CRAFTING_ACTION_HEIGHT_DP));
        returnParams.setMargins(dp(NativeTerrainBridge.HUD_RETURN_ACTION_GAP_DP), 0, 0, 0);
        craftingActions.addView(returnAll, returnParams);
        returnAll.setOnClickListener(view ->
                surface.queueEvent(() -> {
                    if (renderer != null) renderer.returnAllCrafting();
                }));

        inventoryViews = new TextView[NativeTerrainBridge.INVENTORY_SLOTS];
        for (int rowIndex = 0; rowIndex < (NativeTerrainBridge.INVENTORY_SLOTS + NativeTerrainBridge.HOTBAR_SLOTS - 1) / NativeTerrainBridge.HOTBAR_SLOTS; rowIndex++) {
            LinearLayout row = new LinearLayout(this);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.setGravity(Gravity.CENTER);
            LinearLayout.LayoutParams rowParams =
                    new LinearLayout.LayoutParams(-1, dp(NativeTerrainBridge.HUD_INVENTORY_ROW_HEIGHT_DP));
            inventoryPanel.addView(row, rowParams);
            for (int column = 0; column < NativeTerrainBridge.HOTBAR_SLOTS; column++) {
                int slot = rowIndex * NativeTerrainBridge.HOTBAR_SLOTS + column;
                TextView cell = new TextView(this);
                cell.setText(Integer.toString(slot + 1));
                cell.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
                cell.setTextSize(NativeTerrainBridge.HUD_TEXT_SMALL_SP);
                cell.setGravity(Gravity.CENTER);
                cell.setBackground(slot < NativeTerrainBridge.HOTBAR_SLOTS
                        ? selectedControlBackground() : controlBackground());
                LinearLayout.LayoutParams cellParams =
                        new LinearLayout.LayoutParams(dp(NativeTerrainBridge.HUD_INVENTORY_CELL_WIDTH_DP), dp(NativeTerrainBridge.HUD_INVENTORY_CELL_HEIGHT_DP));
                cellParams.setMargins(dp(NativeTerrainBridge.HUD_INVENTORY_CELL_GAP_DP), 0, dp(NativeTerrainBridge.HUD_INVENTORY_CELL_GAP_DP), 0);
                row.addView(cell, cellParams);
                inventoryViews[slot] = cell;
                final float[] dragOrigin = new float[2];
                final boolean[] dragStarted = new boolean[1];
                final int dragSlop = ViewConfiguration.get(this).getScaledTouchSlop();
                cell.setOnTouchListener((view, event) -> {
                    if (event.getActionMasked() == MotionEvent.ACTION_DOWN) {
                        dragOrigin[0] = event.getX();
                        dragOrigin[1] = event.getY();
                        dragStarted[0] = false;
                        return false;
                    }
                    if (event.getActionMasked() == MotionEvent.ACTION_MOVE && !dragStarted[0]) {
                        float dx = event.getX() - dragOrigin[0];
                        float dy = event.getY() - dragOrigin[1];
                        if (dx * dx + dy * dy > dragSlop * dragSlop) {
                            ClipData data = ClipData.newPlainText(
                                    "rustoria-inventory-slot", Integer.toString(slot));
                            View.DragShadowBuilder shadow = new View.DragShadowBuilder(view);
                            dragStarted[0] = view.startDragAndDrop(data, shadow, null, 0);
                            if (dragStarted[0]) {
                                view.setAlpha(0.65f);
                                return true;
                            }
                        }
                    }
                    if (event.getActionMasked() == MotionEvent.ACTION_UP
                            || event.getActionMasked() == MotionEvent.ACTION_CANCEL) {
                        boolean consumed = dragStarted[0];
                        dragStarted[0] = false;
                        view.setAlpha(1f);
                        return consumed;
                    }
                    return dragStarted[0];
                });
                cell.setOnDragListener((view, event) -> {
                    if (event.getAction() == DragEvent.ACTION_DRAG_STARTED) {
                        return event.getClipDescription() != null
                                && event.getClipDescription().hasMimeType(ClipDescription.MIMETYPE_TEXT_PLAIN)
                                && ("rustoria-inventory-slot".contentEquals(event.getClipDescription().getLabel())
                                        || "rustoria-crafting-slot".contentEquals(event.getClipDescription().getLabel()));
                    }
                    if (event.getAction() == DragEvent.ACTION_DROP) {
                        int sourceSlot;
                        try {
                            sourceSlot = Integer.parseInt(
                                    event.getClipData().getItemAt(0).getText().toString());
                        } catch (RuntimeException invalidPayload) {
                            return false;
                        }
                        CharSequence dragLabel = event.getClipDescription() == null
                                ? "" : event.getClipDescription().getLabel();
                        boolean fromCrafting = "rustoria-crafting-slot".contentEquals(dragLabel);
                        if (fromCrafting) {
                            if (sourceSlot < 0 || sourceSlot >= NativeTerrainBridge.CRAFTING_GRID_SLOTS) {
                                return false;
                            }
                        } else if (sourceSlot < 0 || sourceSlot >= inventoryViews.length
                                || sourceSlot == slot) {
                            return false;
                        }
                        surface.queueEvent(() -> {
                            if (renderer == null) return;
                            boolean moved = renderer.applyInventoryDrag(
                                    fromCrafting ? 1 : 0, sourceSlot, 0, slot);
                            if (!moved) {
                                runOnUiThread(() -> Toast.makeText(
                                        GlesPreviewActivity.this,
                                        fromCrafting ? "Crafting stack could not be moved" : "Stack could not be moved",
                                        Toast.LENGTH_SHORT).show());
                            }
                        });
                        return true;
                    }
                    if (event.getAction() == DragEvent.ACTION_DRAG_ENDED) {
                        view.setAlpha(1f);
                        return true;
                    }
                    return true;
                });
                cell.setOnClickListener(view -> surface.queueEvent(() -> {
                    if (renderer != null) renderer.tapInventorySlot(slot);
                }));
                cell.setOnLongClickListener(view -> {
                    surface.queueEvent(() -> {
                        if (renderer != null) {
                            renderer.clearInventorySelection();
                            renderer.moveInventoryIntoCrafting(slot);
                        }
                    });
                    return true;
                });
            }
        }
        inventoryPanel.setVisibility(View.GONE);
    }

    private void addPausePanel(FrameLayout root, TerrainRenderer target) {
        pausePanel = new LinearLayout(this);
        pausePanel.setOrientation(LinearLayout.VERTICAL);
        pausePanel.setGravity(Gravity.CENTER);
        int padding = dp(NativeTerrainBridge.HUD_ITEM_BROWSER_PADDING_DP);
        pausePanel.setPadding(padding, padding, padding, padding);
        pausePanel.setBackground(panelBackground());

        TextView heading = new TextView(this);
        heading.setText(NativeTerrainBridge.HUD_STATIC_LABELS[4]);
        heading.setTextColor(NativeTerrainBridge.HUD_COLOR_HEADING_TEXT);
        heading.setTextSize(NativeTerrainBridge.HUD_TEXT_PAUSE_SP);
        heading.setGravity(Gravity.CENTER);
        pausePanel.addView(heading, new LinearLayout.LayoutParams(
                -1, dp(NativeTerrainBridge.HUD_INVENTORY_HEADING_HEIGHT_DP)));

        pauseStatus = new TextView(this);
        pauseStatus.setText(NativeTerrainBridge.HUD_STATIC_LABELS[44]);
        pauseStatus.setTextColor(NativeTerrainBridge.HUD_COLOR_STATUS_TEXT);
        pauseStatus.setTextSize(NativeTerrainBridge.HUD_TEXT_SMALL_SP);
        pauseStatus.setGravity(Gravity.CENTER);
        pauseStatus.setMaxLines(2);
        pausePanel.addView(pauseStatus, new LinearLayout.LayoutParams(
                -1, dp(NativeTerrainBridge.HUD_CRAFTING_ACTION_ROW_HEIGHT_DP)));

        TextView resume = new TextView(this);
        resume.setText(NativeTerrainBridge.HUD_STATIC_LABELS[42]);
        resume.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        resume.setTextSize(NativeTerrainBridge.HUD_TEXT_BUTTON_SP);
        resume.setGravity(Gravity.CENTER);
        resume.setBackground(controlBackground());
        LinearLayout.LayoutParams resumeParams = new LinearLayout.LayoutParams(
                -1, dp(NativeTerrainBridge.HUD_CRAFTING_ACTION_ROW_HEIGHT_DP));
        resumeParams.setMargins(0, dp(NativeTerrainBridge.HUD_ITEM_BROWSER_SEARCH_BUTTON_PADDING_Y_DP), 0, 0);
        pausePanel.addView(resume, resumeParams);
        resume.setOnClickListener(view -> surface.queueEvent(() -> target.setActionState(5, true)));

        TextView save = new TextView(this);
        save.setText(NativeTerrainBridge.HUD_STATIC_LABELS[43]);
        save.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        save.setTextSize(NativeTerrainBridge.HUD_TEXT_BUTTON_SP);
        save.setGravity(Gravity.CENTER);
        save.setBackground(controlBackground());
        LinearLayout.LayoutParams saveParams = new LinearLayout.LayoutParams(
                -1, dp(NativeTerrainBridge.HUD_CRAFTING_ACTION_ROW_HEIGHT_DP));
        saveParams.setMargins(0, dp(NativeTerrainBridge.HUD_ITEM_BROWSER_SEARCH_BUTTON_PADDING_Y_DP), 0, 0);
        pausePanel.addView(save, saveParams);
        save.setOnClickListener(view -> surface.queueEvent(() -> {
            if (!target.requestManualSave()) {
                runOnUiThread(() -> Toast.makeText(
                        GlesPreviewActivity.this,
                        NativeTerrainBridge.HUD_STATIC_LABELS[46],
                        Toast.LENGTH_SHORT).show());
            }
        }));

        FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(
                dp(NativeTerrainBridge.HUD_PAUSE_PANEL_WIDTH_DP),
                dp(NativeTerrainBridge.HUD_PAUSE_PANEL_HEIGHT_DP),
                Gravity.CENTER);
        root.addView(pausePanel, params);
        pausePanel.setVisibility(View.GONE);
    }

    private void addItemBrowserPanel(FrameLayout root, TerrainRenderer target) {
        TextView open = new TextView(this);
        open.setText(NativeTerrainBridge.HUD_STATIC_LABELS[6]);
        open.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        open.setTextSize(NativeTerrainBridge.HUD_TEXT_BUTTON_SP);
        open.setGravity(Gravity.CENTER);
        open.setPadding(dp(NativeTerrainBridge.HUD_ITEM_BROWSER_SEARCH_BUTTON_PADDING_X_DP), dp(NativeTerrainBridge.HUD_ITEM_BROWSER_SEARCH_BUTTON_PADDING_Y_DP), dp(NativeTerrainBridge.HUD_ITEM_BROWSER_SEARCH_BUTTON_PADDING_X_DP), dp(NativeTerrainBridge.HUD_ITEM_BROWSER_SEARCH_BUTTON_PADDING_Y_DP));
        open.setBackground(controlBackground());
        FrameLayout.LayoutParams openParams = new FrameLayout.LayoutParams(
                -2, -2, Gravity.TOP | Gravity.LEFT);
        openParams.setMargins(dp(NativeTerrainBridge.HUD_ITEM_BROWSER_OPEN_LEFT_MARGIN_DP), dp(NativeTerrainBridge.HUD_ITEM_BROWSER_OPEN_TOP_MARGIN_DP), 0, 0);
        root.addView(open, openParams);

        itemBrowserPanel = new LinearLayout(this);
        itemBrowserPanel.setOrientation(LinearLayout.VERTICAL);
        itemBrowserPanel.setPadding(dp(NativeTerrainBridge.HUD_ITEM_BROWSER_PADDING_DP), dp(NativeTerrainBridge.HUD_ITEM_BROWSER_PADDING_DP), dp(NativeTerrainBridge.HUD_ITEM_BROWSER_PADDING_DP), dp(NativeTerrainBridge.HUD_ITEM_BROWSER_PADDING_DP));
        itemBrowserPanel.setBackground(panelBackground());
        FrameLayout.LayoutParams panelParams = new FrameLayout.LayoutParams(
                -1, dp(NativeTerrainBridge.HUD_ITEM_BROWSER_HEIGHT_DP), Gravity.CENTER);
        panelParams.setMargins(dp(NativeTerrainBridge.HUD_ITEM_BROWSER_OUTER_MARGIN_DP), 0, dp(NativeTerrainBridge.HUD_ITEM_BROWSER_OUTER_MARGIN_DP), 0);
        root.addView(itemBrowserPanel, panelParams);

        LinearLayout heading = new LinearLayout(this);
        heading.setOrientation(LinearLayout.HORIZONTAL);
        heading.setGravity(Gravity.CENTER_VERTICAL);
        TextView title = new TextView(this);
        title.setText(NativeTerrainBridge.HUD_STATIC_LABELS[7]);
        title.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        title.setTextSize(NativeTerrainBridge.HUD_TEXT_TITLE_SP);
        heading.addView(title, new LinearLayout.LayoutParams(0, -2, 1f));
        TextView close = new TextView(this);
        close.setText(NativeTerrainBridge.HUD_STATIC_LABELS[8]);
        close.setTextColor(NativeTerrainBridge.HUD_COLOR_ACTION_ACCENT);
        close.setPadding(dp(10), dp(6), dp(10), dp(6));
        close.setOnClickListener(view -> {
            target.setItemBrowserOpen(false);
            refreshItemBrowser(-1, 0);
        });
        heading.addView(close);
        itemBrowserPanel.addView(heading);

        LinearLayout searchRow = new LinearLayout(this);
        searchRow.setOrientation(LinearLayout.HORIZONTAL);
        itemBrowserQuery = new EditText(this);
        itemBrowserQuery.setSingleLine(true);
        itemBrowserQuery.setHint(NativeTerrainBridge.HUD_STATIC_LABELS[9]);
        itemBrowserQuery.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        itemBrowserQuery.setHintTextColor(NativeTerrainBridge.HUD_COLOR_INPUT_HINT);
        searchRow.addView(itemBrowserQuery, new LinearLayout.LayoutParams(0, dp(NativeTerrainBridge.HUD_ITEM_BROWSER_SEARCH_HEIGHT_DP), 1f));
        TextView search = new TextView(this);
        search.setText(NativeTerrainBridge.HUD_STATIC_LABELS[10]);
        search.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        search.setGravity(Gravity.CENTER);
        search.setPadding(dp(12), 0, dp(12), 0);
        search.setOnClickListener(view -> {
            refreshItemBrowser(-1, -2);
        });
        searchRow.addView(search, new LinearLayout.LayoutParams(-2, dp(NativeTerrainBridge.HUD_ITEM_BROWSER_SEARCH_HEIGHT_DP)));
        itemBrowserPanel.addView(searchRow);

        LinearLayout categories = new LinearLayout(this);
        categories.setOrientation(LinearLayout.HORIZONTAL);
        String[] names = java.util.Arrays.copyOfRange(NativeTerrainBridge.HUD_STATIC_LABELS, 11, 15);
        for (int index = 0; index < names.length; index++) {
            final int category = index;
            TextView tab = new TextView(this);
            tab.setText(names[index]);
            tab.setTextColor(NativeTerrainBridge.HUD_COLOR_CATEGORY_TEXT);
            tab.setGravity(Gravity.CENTER);
            tab.setPadding(dp(NativeTerrainBridge.HUD_ITEM_BROWSER_RESULT_PADDING_DP), dp(NativeTerrainBridge.HUD_ITEM_BROWSER_RESULT_PADDING_DP), dp(NativeTerrainBridge.HUD_ITEM_BROWSER_RESULT_PADDING_DP), dp(NativeTerrainBridge.HUD_ITEM_BROWSER_RESULT_PADDING_DP));
            tab.setOnClickListener(view -> {
                refreshItemBrowser(category, -2);
            });
            categories.addView(tab, new LinearLayout.LayoutParams(0, dp(NativeTerrainBridge.HUD_ITEM_BROWSER_TAB_HEIGHT_DP), 1f));
        }
        itemBrowserPanel.addView(categories);

        itemBrowserStatus = new TextView(this);
        itemBrowserStatus.setTextColor(NativeTerrainBridge.HUD_COLOR_STATUS_TEXT);
        itemBrowserStatus.setTextSize(NativeTerrainBridge.HUD_TEXT_BODY_SP);
        itemBrowserPanel.addView(itemBrowserStatus);

        ScrollView scroll = new ScrollView(this);
        itemBrowserResults = new LinearLayout(this);
        itemBrowserResults.setOrientation(LinearLayout.VERTICAL);
        scroll.addView(itemBrowserResults);
        itemBrowserPanel.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1f));

        LinearLayout paging = new LinearLayout(this);
        paging.setOrientation(LinearLayout.HORIZONTAL);
        TextView previous = new TextView(this);
        previous.setText(NativeTerrainBridge.HUD_STATIC_LABELS[15]);
        previous.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        previous.setPadding(dp(12), dp(8), dp(12), dp(8));
        previous.setOnClickListener(view -> {
            refreshItemBrowser(-1, -1);
        });
        TextView next = new TextView(this);
        next.setText(NativeTerrainBridge.HUD_STATIC_LABELS[16]);
        next.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        next.setPadding(dp(12), dp(8), dp(12), dp(8));
        next.setOnClickListener(view -> {
            refreshItemBrowser(-1, 1);
        });
        paging.addView(previous, new LinearLayout.LayoutParams(0, -2, 1f));
        paging.addView(next, new LinearLayout.LayoutParams(0, -2, 1f));
        itemBrowserPanel.addView(paging);
        itemBrowserPanel.setVisibility(View.GONE);
        open.setOnClickListener(view -> {
            target.setItemBrowserOpen(true);
            if (villagerPanel != null) villagerPanel.setVisibility(View.GONE);
            refreshItemBrowser(-1, -2);
        });
    }

    private void addVillagerPanel(FrameLayout root, TerrainRenderer target) {
        TextView open = new TextView(this);
        open.setText(NativeTerrainBridge.HUD_STATIC_LABELS[25]);
        open.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        open.setTextSize(NativeTerrainBridge.HUD_TEXT_BODY_SP);
        open.setGravity(Gravity.CENTER);
        open.setPadding(dp(12), dp(8), dp(12), dp(8));
        open.setBackground(controlBackground());
        FrameLayout.LayoutParams openParams = new FrameLayout.LayoutParams(
                -2, -2, Gravity.TOP | Gravity.LEFT);
        openParams.setMargins(dp(12), dp(64), 0, 0);
        root.addView(open, openParams);

        villagerPanel = new LinearLayout(this);
        villagerPanel.setOrientation(LinearLayout.VERTICAL);
        villagerPanel.setPadding(dp(12), dp(10), dp(12), dp(10));
        villagerPanel.setBackground(panelBackground());
        FrameLayout.LayoutParams panelParams = new FrameLayout.LayoutParams(
                dp(300), -2, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        panelParams.setMargins(dp(8), dp(64), dp(8), 0);
        root.addView(villagerPanel, panelParams);

        LinearLayout heading = new LinearLayout(this);
        heading.setOrientation(LinearLayout.HORIZONTAL);
        heading.setGravity(Gravity.CENTER_VERTICAL);
        TextView title = new TextView(this);
        title.setText(NativeTerrainBridge.HUD_STATIC_LABELS[26]);
        title.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        title.setTextSize(NativeTerrainBridge.HUD_TEXT_SECTION_SP);
        heading.addView(title, new LinearLayout.LayoutParams(0, -2, 1f));
        TextView close = new TextView(this);
        close.setText("×");
        close.setTextColor(NativeTerrainBridge.HUD_COLOR_ACTION_ACCENT);
        close.setTextSize(NativeTerrainBridge.HUD_TEXT_TITLE_SP);
        close.setPadding(dp(10), dp(4), dp(10), dp(4));
        close.setOnClickListener(view -> target.setVillagerPanelOpen(false));
        heading.addView(close);
        villagerPanel.addView(heading);

        villagerPanelStatus = new TextView(this);
        villagerPanelStatus.setText(NativeTerrainBridge.HUD_STATIC_LABELS[27]);
        villagerPanelStatus.setTextColor(NativeTerrainBridge.HUD_COLOR_STATUS_TEXT);
        villagerPanelStatus.setTextSize(NativeTerrainBridge.HUD_TEXT_BODY_SP);
        villagerPanelStatus.setPadding(0, dp(8), 0, dp(8));
        villagerPanel.addView(villagerPanelStatus);

        LinearLayout actions = new LinearLayout(this);
        actions.setOrientation(LinearLayout.HORIZONTAL);
        actions.setGravity(Gravity.CENTER);
        addVillagerAction(actions, target, NativeTerrainBridge.HUD_STATIC_LABELS[17], 0);
        addVillagerAction(actions, target, NativeTerrainBridge.HUD_STATIC_LABELS[18], 4);
        addVillagerAction(actions, target, NativeTerrainBridge.HUD_STATIC_LABELS[19], 5);
        addVillagerAction(actions, target, NativeTerrainBridge.HUD_STATIC_LABELS[20], 13);
        villagerPanel.addView(actions);

        villagerQuestObjective = new TextView(this);
        villagerQuestObjective.setText(NativeTerrainBridge.HUD_STATIC_LABELS[24]);
        villagerQuestObjective.setTextColor(NativeTerrainBridge.HUD_COLOR_STATUS_TEXT);
        villagerQuestObjective.setTextSize(NativeTerrainBridge.HUD_TEXT_SMALL_SP);
        villagerQuestObjective.setPadding(0, dp(8), 0, dp(4));
        villagerPanel.addView(villagerQuestObjective);

        LinearLayout questActions = new LinearLayout(this);
        questActions.setOrientation(LinearLayout.HORIZONTAL);
        questActions.setGravity(Gravity.CENTER);
        addVillagerQuestAction(questActions, target, NativeTerrainBridge.HUD_STATIC_LABELS[21], 0);
        addVillagerQuestAction(questActions, target, NativeTerrainBridge.HUD_STATIC_LABELS[22], 1);
        addVillagerQuestAction(questActions, target, NativeTerrainBridge.HUD_STATIC_LABELS[23], 2);
        villagerPanel.addView(questActions);

        LinearLayout marriageActions = new LinearLayout(this);
        marriageActions.setOrientation(LinearLayout.HORIZONTAL);
        marriageActions.setGravity(Gravity.CENTER);
        addVillagerMarriageAction(marriageActions, target, NativeTerrainBridge.HUD_STATIC_LABELS[37], 0);
        addVillagerMarriageAction(marriageActions, target, NativeTerrainBridge.HUD_STATIC_LABELS[38], 1);
        villagerPanel.addView(marriageActions);

        LinearLayout marriageActionsSecondary = new LinearLayout(this);
        marriageActionsSecondary.setOrientation(LinearLayout.HORIZONTAL);
        marriageActionsSecondary.setGravity(Gravity.CENTER);
        addVillagerMarriageAction(marriageActionsSecondary, target, NativeTerrainBridge.HUD_STATIC_LABELS[39], 2);
        addVillagerMarriageAction(marriageActionsSecondary, target, NativeTerrainBridge.HUD_STATIC_LABELS[40], 3);
        villagerPanel.addView(marriageActionsSecondary);
        villagerPanel.setVisibility(View.GONE);

        open.setOnClickListener(view -> {
            target.setVillagerPanelOpen(true);
            if (itemBrowserPanel != null) itemBrowserPanel.setVisibility(View.GONE);
            villagerPanel.setVisibility(View.VISIBLE);
            villagerPanelStatus.setText(NativeTerrainBridge.HUD_STATIC_LABELS[28]);
            surface.queueEvent(() -> publishVillagerState(target.inspectNearestVillager()));
        });
    }

    private void addVillagerAction(LinearLayout row, TerrainRenderer target,
            String label, int actionId) {
        TextView action = new TextView(this);
        action.setText(label);
        action.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        action.setTextSize(NativeTerrainBridge.HUD_TEXT_SMALL_SP);
        action.setGravity(Gravity.CENTER);
        action.setPadding(dp(6), dp(8), dp(6), dp(8));
        action.setBackground(controlBackground());
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(0, -2, 1f);
        params.setMargins(dp(2), 0, dp(2), 0);
        row.addView(action, params);
        action.setOnClickListener(view ->
                surface.queueEvent(() -> publishVillagerState(
                        target.interactWithSelectedVillager(actionId))));
    }

    private void addVillagerQuestAction(LinearLayout row, TerrainRenderer target,
            String label, int action) {
        TextView control = new TextView(this);
        control.setText(label);
        control.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        control.setTextSize(NativeTerrainBridge.HUD_TEXT_SMALL_SP);
        control.setGravity(Gravity.CENTER);
        control.setPadding(dp(6), dp(8), dp(6), dp(8));
        control.setBackground(controlBackground());
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(0, -2, 1f);
        params.setMargins(dp(2), 0, dp(2), 0);
        row.addView(control, params);
        control.setOnClickListener(view ->
                surface.queueEvent(() -> publishVillagerState(
                        target.performSelectedVillagerQuestAction(action))));
    }

    private void addVillagerMarriageAction(LinearLayout row, TerrainRenderer target,
            String label, int action) {
        TextView control = new TextView(this);
        control.setText(label);
        control.setTextColor(NativeTerrainBridge.HUD_COLOR_PRIMARY_TEXT);
        control.setTextSize(NativeTerrainBridge.HUD_TEXT_SMALL_SP);
        control.setGravity(Gravity.CENTER);
        control.setPadding(dp(6), dp(8), dp(6), dp(8));
        control.setBackground(controlBackground());
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(0, -2, 1f);
        params.setMargins(dp(2), 0, dp(2), 0);
        row.addView(control, params);
        control.setOnClickListener(view ->
                surface.queueEvent(() -> publishVillagerState(
                        target.performSelectedVillagerMarriageAction(action))));
    }

    private void publishVillagerState(String row) {
        runOnUiThread(() -> {
            if (villagerPanelStatus == null) return;
            if (row == null) {
                villagerPanelStatus.setText(NativeTerrainBridge.HUD_STATIC_LABELS[29]);
                return;
            }
            if (row.startsWith("ERROR|")) {
                villagerPanelStatus.setText(row.substring("ERROR|".length()));
                return;
            }
            String[] fields = row.split("\\|", -1);
            if (fields.length != 9 || !"VILLAGER".equals(fields[0])) {
                villagerPanelStatus.setText(NativeTerrainBridge.HUD_STATIC_LABELS[30]);
                return;
            }
            villagerPanelStatus.setText("Villager #" + fields[1] + " · " + fields[2]
                    + "\n" + fields[3] + " · Relationship " + fields[4] + "/100"
                    + "\\nInteractions: " + fields[5] + " · Quest: " + fields[6]
                    + "\n" + fields[7]);
        });
    }

    private void refreshItemBrowser(int category, int navigation) {
        if (renderer == null || itemBrowserResults == null) return;
        boolean open = renderer.itemBrowserIsOpen();
        itemBrowserPanel.setVisibility(open ? View.VISIBLE : View.GONE);
        if (!open) return;
        String query = itemBrowserQuery == null ? "" : itemBrowserQuery.getText().toString();
        String[] rows = renderer.itemBrowserPage(query, category, navigation, 32);
        itemBrowserResults.removeAllViews();
        if (rows.length == 0 || !rows[0].startsWith("META|")) {
            itemBrowserStatus.setText("World session is not ready yet.");
            return;
        }
        String[] metadata = rows[0].split("\\|", -1);
        int total = metadata.length == 4 ? Integer.parseInt(metadata[1]) : 0;
        int offset = metadata.length == 4 ? Integer.parseInt(metadata[2]) : 0;
        itemBrowserStatus.setText(total + " matches · page from " + offset);
        for (int index = 1; index < rows.length; index++) {
            String[] fields = rows[index].split("\\|", -1);
            if (fields.length != 7 || !"ITEM".equals(fields[0])) continue;
            int outputRecipes = fields[5].isEmpty() ? 0 : fields[5].split(",").length;
            int inputRecipes = fields[6].isEmpty() ? 0 : fields[6].split(",").length;
            TextView entry = new TextView(this);
            entry.setText(fields[1] + "\n" + fields[2] + " · " + fields[3]
                    + " · stack " + fields[4] + " · recipes " + outputRecipes + "/" + inputRecipes);
            entry.setTextColor(NativeTerrainBridge.HUD_COLOR_ITEM_TEXT);
            entry.setTextSize(NativeTerrainBridge.HUD_TEXT_BODY_SP);
            entry.setPadding(dp(NativeTerrainBridge.HUD_ITEM_BROWSER_RESULT_PADDING_DP), dp(NativeTerrainBridge.HUD_ITEM_BROWSER_RESULT_PADDING_DP), dp(NativeTerrainBridge.HUD_ITEM_BROWSER_RESULT_PADDING_DP), dp(NativeTerrainBridge.HUD_ITEM_BROWSER_RESULT_PADDING_DP));
            entry.setOnClickListener(view -> {
                String[] producing = renderer.itemBrowserRecipes(fields[1], 0);
                String[] consuming = renderer.itemBrowserRecipes(fields[1], 1);
                StringBuilder detail = new StringBuilder(fields[1]).append("\n");
                appendRecipeDetails(detail, "Made by", producing);
                appendRecipeDetails(detail, "Used in", consuming);
                entry.setText(detail.toString());
            });
            itemBrowserResults.addView(entry);
        }
    }

    private void appendRecipeDetails(StringBuilder target, String heading, String[] rows) {
        target.append(heading).append(":\n");
        if (rows == null || rows.length <= 1) {
            target.append("  No recipes\n");
            return;
        }
        for (int index = 1; index < rows.length; index++) {
            String[] recipe = rows[index].split("\\|", -1);
            if (recipe.length != 5 || !"RECIPE".equals(recipe[0])) continue;
            target.append("  ").append(recipe[1]).append(" → ")
                    .append(recipe[2]).append(" ×").append(recipe[3]).append("\n");
            if (!recipe[4].isEmpty()) {
                String[] ingredients = recipe[4].split(",");
                for (String ingredient : ingredients) {
                    target.append("    ").append(ingredient.replace('=', ' ')).append("\n");
                }
            }
        }
    }

    private void addCrosshair(FrameLayout root) {
        crosshair = new TextView(this);
        crosshair.setText("+");
        crosshair.setTextColor(NativeTerrainBridge.HUD_COLOR_CROSSHAIR);
        crosshair.setTextSize(NativeTerrainBridge.HUD_TEXT_CROSSHAIR_SP);
        crosshair.setGravity(Gravity.CENTER);
        FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(
                dp(NativeTerrainBridge.HUD_CROSSHAIR_SIZE_DP), dp(NativeTerrainBridge.HUD_CROSSHAIR_SIZE_DP), Gravity.CENTER);
        root.addView(crosshair, params);
    }

    private void publishHudState(int[] state) {
        if (hotbarViews == null || inventoryViews == null || state == null) return;
        String[] labels = NativeTerrainBridge.formatHudLabels(state);
        int[] metadata = NativeTerrainBridge.hudMetadata(state);
        int selected = metadata[0];
        int progressOffset = 2 * NativeTerrainBridge.INVENTORY_SLOTS + 2;
        int progress = state.length > progressOffset ? state[progressOffset] : 0;
        int durabilityOffset = 2 * NativeTerrainBridge.INVENTORY_SLOTS + 3;
        if (state.length >= durabilityOffset + NativeTerrainBridge.INVENTORY_SLOTS) {
            for (int slot = 0; slot < NativeTerrainBridge.INVENTORY_SLOTS; slot++) {
                int durability = state[durabilityOffset + slot];
                if (durability > 0) {
                    labels[NativeTerrainBridge.HOTBAR_SLOTS + slot] += " " + durability;
                    if (slot < NativeTerrainBridge.HOTBAR_SLOTS) labels[slot] += " " + durability;
                }
            }
        }
        if (progress > 0 && selected < labels.length) {
            labels[selected] += " " + progress + "%";
            if (selected < NativeTerrainBridge.HOTBAR_SLOTS) {
                labels[NativeTerrainBridge.HOTBAR_SLOTS + selected] += " " + progress + "%";
            }
        }
        boolean paused = metadata[1] != 0;
        boolean inventoryOpen = metadata[2] != 0;
        boolean crosshairVisible = metadata[3] != 0;
        boolean hotbarVisible = metadata[4] != 0;
        boolean villagerPanelOpen = renderer != null && renderer.villagerPanelIsOpen();
        boolean itemBrowserOpen = renderer != null && renderer.itemBrowserIsOpen();
        boolean saveInFlight = renderer != null && renderer.saveInFlight();
        int selectedInventorySlot = renderer == null || !inventoryOpen
                ? -1 : renderer.inventorySelectionSlot();
        if (!inventoryOpen && renderer != null) renderer.clearInventorySelection();
        runOnUiThread(() -> {
            for (int slot = 0; slot < NativeTerrainBridge.HOTBAR_SLOTS; slot++) {
                hotbarViews[slot].setText(labels[slot]);
                hotbarViews[slot].setBackground(slot == selected
                        ? selectedControlBackground() : controlBackground());
            }
            for (int slot = 0; slot < NativeTerrainBridge.INVENTORY_SLOTS; slot++) {
                inventoryViews[slot].setText(labels[NativeTerrainBridge.HOTBAR_SLOTS + slot]);
                inventoryViews[slot].setBackground(slot == selectedInventorySlot
                        ? inventorySelectionBackground()
                        : (slot < NativeTerrainBridge.HOTBAR_SLOTS && slot == selected
                                ? selectedControlBackground() : controlBackground()));
            }
            hotbarContainer.setVisibility(hotbarVisible ? View.VISIBLE : View.GONE);
            inventoryPanel.setVisibility(inventoryOpen ? View.VISIBLE : View.GONE);
            pausePanel.setVisibility(paused ? View.VISIBLE : View.GONE);
            pauseStatus.setText(saveInFlight
                    ? NativeTerrainBridge.HUD_STATIC_LABELS[45]
                    : NativeTerrainBridge.HUD_STATIC_LABELS[44]);
            if (villagerPanel != null) {
                villagerPanel.setVisibility(villagerPanelOpen ? View.VISIBLE : View.GONE);
            }
            if (itemBrowserPanel != null) {
                itemBrowserPanel.setVisibility(itemBrowserOpen ? View.VISIBLE : View.GONE);
            }
            crosshair.setVisibility(crosshairVisible ? View.VISIBLE : View.GONE);
        });
    }

    private void publishCraftingState(int[] state) {
        if (craftingViews == null || craftingOutput == null || state == null
                || state.length < 2 * NativeTerrainBridge.CRAFTING_GRID_SLOTS + 2) return;
        String[] labels = NativeTerrainBridge.formatCraftingLabels(state);
        boolean outputAvailable = NativeTerrainBridge.craftingOutputAvailable(state);
        int selectedCraftingSlot = renderer == null ? -1 : renderer.craftingSelectionSlot();
        runOnUiThread(() -> {
            for (int slot = 0; slot < NativeTerrainBridge.CRAFTING_GRID_SLOTS; slot++) {
                craftingViews[slot].setText(labels[slot]);
                craftingViews[slot].setBackground(slot == selectedCraftingSlot
                        ? inventorySelectionBackground() : controlBackground());
            }
            craftingOutput.setText(labels[NativeTerrainBridge.CRAFTING_GRID_SLOTS]);
            craftingOutput.setAlpha(outputAvailable ? 1f : 0.55f);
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
        if (itemBrowserPanel != null) itemBrowserPanel.setVisibility(View.GONE);
        if (villagerPanel != null) villagerPanel.setVisibility(View.GONE);
        resetInventoryDragVisuals();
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
        private long selectedVillagerId;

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

        // Shader source and rendering policy are owned by the Rust renderer.

        private static final int MAX_PACKED_MESH_BYTES =
                NativeTerrainBridge.MAX_PACKED_MESH_BYTES_PER_CHUNK;
        private static final int MAX_RETIRED_GPU_BUFFERS = NativeTerrainBridge.MAX_RETIRED_GPU_BUFFERS;
        private final java.util.HashMap<Long, GpuChunk> chunks = new java.util.HashMap<>(32);
        private final java.util.HashSet<Long> evictedThisFrame = new java.util.HashSet<>(32);
        // Fixed storage keeps failed GL deletions bounded without allocating on retry.
        private final int[] retiredBufferIds = new int[MAX_RETIRED_GPU_BUFFERS];
        private final int[] retiredBufferBytes = new int[MAX_RETIRED_GPU_BUFFERS];
        private int retiredBufferCount;
        private long frameNumber;
        private final float[] mvp = new float[16];
        private int surfaceWidth = 1;
        private int surfaceHeight = 1;
        // Rust builds the visible draw list into reusable direct buffers.
        private final ByteBuffer drawCandidateBuffer = ByteBuffer.allocateDirect(
                NativeTerrainBridge.MAX_GPU_RESIDENT_CHUNKS * NativeTerrainBridge.GLES_DRAW_RECORD_BYTES)
                .order(ByteOrder.nativeOrder());
        private final ByteBuffer drawCommandBuffer = ByteBuffer.allocateDirect(
                NativeTerrainBridge.MAX_GPU_RESIDENT_CHUNKS * NativeTerrainBridge.GLES_DRAW_RECORD_BYTES)
                .order(ByteOrder.nativeOrder());
        private final int[] drawStats = new int[2];
        private int visibleGpuChunks;
        private int culledGpuChunks;
        private int drawCallsThisFrame;
        private long uploadedBytesThisFrame;
        // One bounded reusable transfer buffer avoids a new JNI byte[] and a second copy per mesh.
        private ByteBuffer uploadBuffer;
        private final int[] positionScratch = new int[2];
        private static final int OUTLINE_BUFFER_BYTES = NativeTerrainBridge.TARGET_OUTLINE_BYTES;
        private int outlineBufferId;
        private static final int DROPPED_ITEM_RANGE_BYTES = NativeTerrainBridge.DROPPED_ITEM_RANGE_BYTES;
        private final ByteBuffer itemAtlasPixels = ByteBuffer.allocateDirect(
                NativeTerrainBridge.ITEM_ATLAS_BYTES).order(ByteOrder.nativeOrder());
        private int itemAtlasTexture;
        private boolean itemAtlasBudgetReserved;
        private final ByteBuffer droppedItemVertices = ByteBuffer.allocateDirect(
                NativeTerrainBridge.DROPPED_ITEM_VERTEX_BYTES).order(ByteOrder.nativeOrder());
        private final ByteBuffer droppedItemRanges = ByteBuffer.allocateDirect(
                DROPPED_ITEM_RANGE_BYTES).order(ByteOrder.nativeOrder());
        private int droppedItemProgram;
        private int droppedItemBuffer;
        private boolean droppedItemBudgetReserved;
        private boolean droppedItemBufferReady;
        private int droppedItemPositionLocation;
        private int droppedItemUvLocation;
        private int droppedItemAtlasLocation;
        private int droppedItemMatrixLocation;
        private int droppedItemChunkOffsetLocation;
        private final ByteBuffer villagerModelVertices = ByteBuffer.allocateDirect(
                NativeTerrainBridge.VILLAGER_MODEL_VERTEX_BYTES).order(ByteOrder.nativeOrder());
        private int villagerModelProgram;
        private int villagerModelBuffer;
        private boolean villagerModelBudgetReserved;
        private boolean villagerModelBufferReady;
        private int villagerModelPositionLocation;
        private int villagerModelColorLocation;
        private int villagerModelMatrixLocation;
        private NativeTerrainBridge terrain;
        private int program;
        private int positionLocation;
        private int colorLocation;
        private int terrainUvLocation;
        private int terrainAtlasTileLocation;
        private int matrixLocation;
        private int chunkOffsetLocation;
        private int terrainAtlasLocation;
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
        private final AtomicBoolean jumpPressed = new AtomicBoolean();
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


        float[] mapTouchEvent(int action, int actionPointerId, int width, float density,
                ByteBuffer pointers, int pointerCount) {
            return terrain.mapTouchEvent(
                    action, actionPointerId, width, density, pointers, pointerCount);
        }

        void rotate(float dx, float dy) {
            pendingLookDxMilli.addAndGet(Math.round(dx * 1000f));
            pendingLookDyMilli.addAndGet(Math.round(dy * 1000f));
        }

        void setMoveInput(float strafe, float forward) {
            movementXMilli.set(Math.round(clamp(strafe) * 1000f));
            movementYMilli.set(Math.round(clamp(forward) * 1000f));
        }

        void requestJump() {
            jumpPressed.set(true);
        }

        void setActionState(int action, boolean pressed) {
            if (terrain != null) terrain.setHudActionState(action, pressed);
        }

        String inspectNearestVillager() {
            NativeTerrainBridge active = terrain;
            if (active == null) return null;
            long entityId = active.nearestVillager(4.0f);
            if (entityId <= 0) {
                selectedVillagerId = 0;
                return null;
            }
            selectedVillagerId = entityId;
            String row = active.villagerInteractionRow(entityId);
            if (row == null) selectedVillagerId = 0;
            return row;
        }

        String interactWithSelectedVillager(int actionId) {
            NativeTerrainBridge active = terrain;
            long entityId = selectedVillagerId;
            if (active == null || entityId <= 0) return "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[32];
            if (active.nearestVillager(4.0f) != entityId) {
                selectedVillagerId = 0;
                return "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[33];
            }
            if (!active.interactVillager(entityId, actionId, false)) {
                return "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[34];
            }
            String row = active.villagerInteractionRow(entityId);
            if (row == null) {
                selectedVillagerId = 0;
                return "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[36];
            }
            return row;
        }

        String performSelectedVillagerQuestAction(int action) {
            NativeTerrainBridge active = terrain;
            long entityId = selectedVillagerId;
            if (active == null || entityId <= 0) return "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[32];
            if (active.nearestVillager(4.0f) != entityId) {
                selectedVillagerId = 0;
                return "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[33];
            }
            boolean changed;
            if (action == 0) {
                changed = active.offerVillagerQuest(entityId);
            } else if (action == 1) {
                changed = active.interactVillager(entityId, 9, false);
            } else if (action == 2) {
                changed = active.completeVillagerQuest(entityId);
            } else {
                return "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[35];
            }
            if (!changed) {
                return action == 2
                        ? "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[31]
                        : "ERROR|That quest action is not available right now.";
            }
            String row = active.villagerInteractionRow(entityId);
            if (row == null) {
                selectedVillagerId = 0;
                return "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[36];
            }
            return row;
        }

        String performSelectedVillagerMarriageAction(int action) {
            NativeTerrainBridge active = terrain;
            long entityId = selectedVillagerId;
            if (active == null || entityId <= 0) return "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[32];
            if (active.nearestVillager(4.0f) != entityId) {
                selectedVillagerId = 0;
                return "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[33];
            }
            boolean changed;
            if (action == 0) {
                changed = active.proposeVillagerMarriage(entityId);
            } else if (action == 1) {
                changed = active.acceptVillagerMarriage(entityId);
            } else if (action == 2) {
                changed = active.cancelVillagerMarriage(entityId);
            } else if (action == 3) {
                changed = active.divorceVillagerFromPlayer(entityId);
            } else {
                return "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[41];
            }
            if (!changed) return "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[41];
            String row = active.villagerInteractionRow(entityId);
            if (row == null) {
                selectedVillagerId = 0;
                return "ERROR|" + NativeTerrainBridge.HUD_STATIC_LABELS[36];
            }
            return row;
        }

        void selectHotbar(int slot) {
            if (slot >= 0 && slot < NativeTerrainBridge.HOTBAR_SLOTS) pendingHotbarSlot.set(slot);
        }

        int tapInventorySlot(int slot) {
            if (terrain == null) return -1;
            int selected = terrain.tapInventorySlot(slot);
            craftingSink.accept(terrain.craftingState());
            return selected;
        }

        int inventorySelectionSlot() {
            return terrain == null ? -1 : terrain.inventorySelectionSlot();
        }

        boolean applyInventoryDrag(
                int sourceKind, int sourceSlot, int destinationKind, int destinationSlot) {
            if (terrain == null) return false;
            boolean applied = terrain.applyInventoryDrag(
                    sourceKind, sourceSlot, destinationKind, destinationSlot);
            if (applied) craftingSink.accept(terrain.craftingState());
            return applied;
        }

        boolean tapCraftingSlot(int slot) {
            if (terrain == null || slot < 0 || slot >= NativeTerrainBridge.CRAFTING_GRID_SLOTS) {
                return false;
            }
            boolean accepted = terrain.tapCraftingSlot(slot);
            craftingSink.accept(terrain.craftingState());
            return accepted;
        }

        int craftingSelectionSlot() {
            return terrain == null ? -1 : terrain.craftingSelectionSlot();
        }

        boolean setItemBrowserOpen(boolean open) {
            NativeTerrainBridge active = terrain;
            return active != null && active.setItemBrowserOpen(open);
        }

        boolean itemBrowserIsOpen() {
            NativeTerrainBridge active = terrain;
            return active != null && active.itemBrowserIsOpen();
        }

        boolean setVillagerPanelOpen(boolean open) {
            NativeTerrainBridge active = terrain;
            return active != null && active.setVillagerPanelOpen(open);
        }

        boolean villagerPanelIsOpen() {
            NativeTerrainBridge active = terrain;
            return active != null && active.villagerPanelIsOpen();
        }

        String[] itemBrowserPage(String query, int category, int navigation, int pageSize) {
            NativeTerrainBridge active = terrain;
            return active == null ? new String[0]
                    : active.itemBrowserPage(query, category, navigation, pageSize);
        }

        String[] itemBrowserRecipes(String itemKey, int direction) {
            NativeTerrainBridge active = terrain;
            return active == null ? new String[0]
                    : active.itemBrowserRecipes(itemKey, direction);
        }

        void clearInventorySelection() {
            if (terrain != null) terrain.clearInventorySelection();
        }

        void moveInventoryIntoCrafting(int inventorySlot) {
            if (terrain == null || inventorySlot < 0
                    || inventorySlot >= NativeTerrainBridge.INVENTORY_SLOTS) return;
            if (terrain.moveInventoryToFirstCraftingSlot(inventorySlot)) {
                craftingSink.accept(terrain.craftingState());
            }
        }

        boolean moveCraftingToInventory(int gridSlot, int inventorySlot) {
            if (terrain == null || gridSlot < 0
                    || gridSlot >= NativeTerrainBridge.CRAFTING_GRID_SLOTS
                    || inventorySlot < 0 || inventorySlot >= NativeTerrainBridge.INVENTORY_SLOTS) {
                return false;
            }
            if (!terrain.moveCraftingToInventory(gridSlot, inventorySlot)) return false;
            craftingSink.accept(terrain.craftingState());
            return true;
        }

        boolean moveInventoryToCrafting(int inventorySlot, int gridSlot) {
            if (terrain == null || inventorySlot < 0
                    || inventorySlot >= NativeTerrainBridge.INVENTORY_SLOTS
                    || gridSlot < 0 || gridSlot >= NativeTerrainBridge.CRAFTING_GRID_SLOTS) {
                return false;
            }
            if (!terrain.moveInventoryToCraftingAll(inventorySlot, gridSlot)) return false;
            craftingSink.accept(terrain.craftingState());
            return true;
        }

        int moveInventoryStack(int first, int second) {
            if (terrain == null || first < 0 || second < 0
                    || first >= NativeTerrainBridge.INVENTORY_SLOTS
                    || second >= NativeTerrainBridge.INVENTORY_SLOTS) return 0;
            return terrain.moveInventoryStack(first, second);
        }

        void swapInventorySlots(int first, int second) {
            if (terrain != null && first >= 0 && second >= 0
                    && first < NativeTerrainBridge.INVENTORY_SLOTS
                    && second < NativeTerrainBridge.INVENTORY_SLOTS) {
                terrain.swapInventorySlots(first, second);
            }
        }

        void splitInventoryStackToFirstEmptySlot(int sourceSlot) {
            if (terrain != null && sourceSlot >= 0
                    && sourceSlot < NativeTerrainBridge.INVENTORY_SLOTS) {
                terrain.splitInventoryStackToFirstEmptySlot(sourceSlot);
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
            jumpPressed.set(false);
            if (terrain != null) terrain.resetTransientUiState();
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
            releaseGpuResources();
        }

        private boolean requestSave(int reason) {
            if (terrain == null || activeStorage == null || saveInFlight) return false;
            final long ticket;
            try {
                ticket = terrain.prepareGameplaySave();
            } catch (RuntimeException failure) {
                android.util.Log.e("Rustoria", "Could not capture world save snapshot", failure);
                // A final snapshot that cannot be captured cannot be retried by
                // the worker. Preserve the last committed manifest and release
                // the native session rather than leaking it after Activity close.
                if (disposed && reason == 2) finishClose();
                return false;
            }
            if (ticket == 0L) {
                if (disposed && reason == 2) finishClose();
                return true;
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
                return false;
            }
            return true;
        }

        boolean requestManualSave() {
            return requestSave(0);
        }

        boolean saveInFlight() {
            return saveInFlight;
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
            int bufferCount = chunks.size() + retiredBufferCount
                    + (outlineBufferId == 0 ? 0 : 1) + (droppedItemBuffer == 0 ? 0 : 1)
                    + (villagerModelBuffer == 0 ? 0 : 1);
            if (bufferCount > 0) {
                int[] buffers = new int[bufferCount];
                int index = 0;
                for (GpuChunk chunk : chunks.values()) buffers[index++] = chunk.buffer;
                for (int retired = 0; retired < retiredBufferCount; retired++) {
                    buffers[index++] = retiredBufferIds[retired];
                }
                if (outlineBufferId != 0) buffers[index++] = outlineBufferId;
                if (droppedItemBuffer != 0) buffers[index++] = droppedItemBuffer;
                if (villagerModelBuffer != 0) buffers[index++] = villagerModelBuffer;
                NativeTerrainBridge.deleteArrayBuffers(buffers);
            }
            chunks.clear();
            outlineBufferId = 0;
            droppedItemBuffer = 0;
            villagerModelBuffer = 0;
            villagerModelBudgetReserved = false;
            villagerModelBufferReady = false;
            if (itemAtlasTexture != 0) {
                NativeTerrainBridge.deleteItemAtlasTexture(itemAtlasTexture);
                itemAtlasTexture = 0;
            }
            itemAtlasBudgetReserved = false;
            droppedItemBudgetReserved = false;
            droppedItemBufferReady = false;
            retiredBufferCount = 0;
            if (terrain != null) terrain.resetGpuContext();
            if (program != 0) {
                NativeTerrainBridge.deleteTerrainProgram(program);
                program = 0;
            }
            if (droppedItemProgram != 0) {
                NativeTerrainBridge.deleteTerrainProgram(droppedItemProgram);
                droppedItemProgram = 0;
            }
            if (villagerModelProgram != 0) {
                NativeTerrainBridge.deleteTerrainProgram(villagerModelProgram);
                villagerModelProgram = 0;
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
            if (terrain != null) terrain.resetGpuContext();
            lastFrameNanos = 0L;
            maxFrameIntervalSinceTick = latestVsyncIntervalNanos;
            latestObservedVsyncGapNanos = latestVsyncIntervalNanos;
            consumedVsyncSequence = vsyncSequence;
            chunks.clear();
            outlineBufferId = 0;
            droppedItemBuffer = 0;
            itemAtlasTexture = 0;
            itemAtlasBudgetReserved = false;
            droppedItemBudgetReserved = false;
            droppedItemBufferReady = false;
            droppedItemProgram = 0;
            villagerModelProgram = 0;
            villagerModelBuffer = 0;
            villagerModelBudgetReserved = false;
            villagerModelBufferReady = false;
            retiredBufferCount = 0;
            program = 0;
            NativeTerrainBridge.initializeGlesContext();

            int[] programInfo = NativeTerrainBridge.createTerrainProgram();
            program = programInfo[0];
            positionLocation = programInfo[1];
            colorLocation = programInfo[2];
            terrainUvLocation = programInfo[3];
            terrainAtlasTileLocation = programInfo[4];
            matrixLocation = programInfo[5];
            chunkOffsetLocation = programInfo[6];
            terrainAtlasLocation = programInfo[7];
            int[] outlineAllocation =
                    NativeTerrainBridge.createArrayBuffer(OUTLINE_BUFFER_BYTES, null);
            outlineBufferId = outlineAllocation[0];
            if (outlineBufferId != 0 && outlineAllocation[1] != 1) {
                NativeTerrainBridge.deleteArrayBuffer(outlineBufferId);
                outlineBufferId = 0;
            }
            int[] itemProgramInfo = NativeTerrainBridge.createDroppedItemProgram();
            droppedItemProgram = itemProgramInfo[0];
            droppedItemPositionLocation = itemProgramInfo[1];
            droppedItemUvLocation = itemProgramInfo[2];
            droppedItemMatrixLocation = itemProgramInfo[3];
            droppedItemChunkOffsetLocation = itemProgramInfo[4];
            droppedItemAtlasLocation = itemProgramInfo[5];
            int[] villagerProgramInfo = NativeTerrainBridge.createVillagerModelProgram();
            villagerModelProgram = villagerProgramInfo[0];
            villagerModelPositionLocation = villagerProgramInfo[1];
            villagerModelColorLocation = villagerProgramInfo[2];
            villagerModelMatrixLocation = villagerProgramInfo[3];
        }

        @Override
        public void onSurfaceChanged(GL10 gl, int width, int height) {
            NativeTerrainBridge.resizeGlesViewport(width, height);
            surfaceWidth = Math.max(1, width);
            surfaceHeight = Math.max(1, height);
        }

        @Override
        public void onDrawFrame(GL10 gl) {
            NativeTerrainBridge.clearGlesFrame();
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
            boolean tapJump = jumpPressed.getAndSet(false);
            ByteBuffer gameplayState = terrain.gameplayFrame(
                    spawnTerrainReady ? movementXMilli.get() / 1000f : 0f,
                    spawnTerrainReady ? movementYMilli.get() / 1000f : 0f,
                    pendingLookDxMilli.getAndSet(0) / 1000f,
                    pendingLookDyMilli.getAndSet(0) / 1000f,
                    spawnTerrainReady && tapJump,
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
                    int[] hudState = readHudState(gameplayState);
                    hudSink.accept(hudState);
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

            // Camera and projection policy are owned by Rust; Android only
            // supplies the current viewport and the latest Rust gameplay pose.
            if (!NativeTerrainBridge.updateCameraMatrix(
                    playerPose, surfaceWidth, surfaceHeight, mvp)) {
                return;
            }

            frameNumber++;
            visibleGpuChunks = 0;
            culledGpuChunks = 0;
            drawCallsThisFrame = 0;
            drawCandidateBuffer.clear();
            int candidateCount = 0;
            for (GpuChunk chunk : chunks.values()) {
                if (candidateCount >= NativeTerrainBridge.MAX_GPU_RESIDENT_CHUNKS) break;
                drawCandidateBuffer.putInt(chunk.x);
                drawCandidateBuffer.putInt(chunk.z);
                drawCandidateBuffer.putInt(chunk.buffer);
                drawCandidateBuffer.putInt(chunk.vertexCount);
                candidateCount++;
            }
            drawCandidateBuffer.flip();
            drawCommandBuffer.clear();
            if (!NativeTerrainBridge.buildDrawCommands(
                    mvp, drawCandidateBuffer, drawCommandBuffer, candidateCount, drawStats)) {
                return;
            }
            visibleGpuChunks = drawStats[0];
            culledGpuChunks = drawStats[1];
            drawCommandBuffer.position(0);
            drawCommandBuffer.limit(visibleGpuChunks * NativeTerrainBridge.GLES_DRAW_RECORD_BYTES);
            for (int index = 0; index < visibleGpuChunks; index++) {
                int offset = index * NativeTerrainBridge.GLES_DRAW_RECORD_BYTES;
                terrain.markGpuChunkUsed(
                        drawCommandBuffer.getInt(offset),
                        drawCommandBuffer.getInt(offset + 4),
                        frameNumber);
            }

            boolean outlineEnabled = gameplayState != null
                    && gameplayState.getFloat(24) >= 0.5f;
            int blockX = outlineEnabled ? (int) gameplayState.getFloat(28) : 0;
            int blockY = outlineEnabled ? (int) gameplayState.getFloat(32) : 0;
            int blockZ = outlineEnabled ? (int) gameplayState.getFloat(36) : 0;
            if (program != 0 && itemAtlasTexture == 0 && !itemAtlasBudgetReserved) {
                if (terrain.reserveGpuAuxiliaryBytes(NativeTerrainBridge.ITEM_ATLAS_BYTES)) {
                    itemAtlasBudgetReserved = true;
                    itemAtlasPixels.clear();
                    if (NativeTerrainBridge.buildItemAtlas(itemAtlasPixels)) {
                        itemAtlasTexture = NativeTerrainBridge.createItemAtlasTexture(itemAtlasPixels);
                    }
                    if (itemAtlasTexture == 0) {
                        terrain.releaseGpuAuxiliaryBytes(NativeTerrainBridge.ITEM_ATLAS_BYTES);
                        itemAtlasBudgetReserved = false;
                    }
                }
            }
            int drawCalls = itemAtlasTexture > 0
                    ? NativeTerrainBridge.drawTerrain(
                            program, positionLocation, colorLocation, terrainUvLocation,
                            terrainAtlasTileLocation, matrixLocation, chunkOffsetLocation,
                            terrainAtlasLocation, itemAtlasTexture, mvp, drawCommandBuffer,
                            visibleGpuChunks, outlineBufferId, outlineEnabled, blockX, blockY, blockZ)
                    : 0;
            if (drawCalls < 0) return;
            drawCallsThisFrame = drawCalls;
            if (droppedItemProgram != 0 && itemAtlasTexture > 0
                    && droppedItemBuffer == 0 && !droppedItemBudgetReserved) {
                if (terrain.reserveGpuAuxiliaryBytes(NativeTerrainBridge.DROPPED_ITEM_VERTEX_BYTES)) {
                    droppedItemBudgetReserved = true;
                    int[] itemAllocation = NativeTerrainBridge.createArrayBuffer(
                            NativeTerrainBridge.DROPPED_ITEM_VERTEX_BYTES, null);
                    droppedItemBuffer = itemAllocation[0];
                    droppedItemBufferReady = droppedItemBuffer != 0 && itemAllocation[1] == 1;
                    if (!droppedItemBufferReady) {
                        if (droppedItemBuffer == 0
                                || NativeTerrainBridge.deleteArrayBuffer(droppedItemBuffer)) {
                            droppedItemBuffer = 0;
                            terrain.releaseGpuAuxiliaryBytes(
                                    NativeTerrainBridge.DROPPED_ITEM_VERTEX_BYTES);
                            droppedItemBudgetReserved = false;
                        }
                    }
                }
            }
            if (droppedItemProgram != 0 && itemAtlasTexture > 0 && droppedItemBuffer != 0
                    && itemAtlasBudgetReserved && droppedItemBudgetReserved && droppedItemBufferReady) {
                droppedItemVertices.clear();
                droppedItemRanges.clear();
                int[] itemStats = terrain.buildDroppedItemRenderBatch(
                        mvp, droppedItemVertices, droppedItemRanges);
                int itemVertexCount = itemStats[0];
                int itemRangeCount = itemStats[1];
                if (itemVertexCount > 0 && itemRangeCount > 0) {
                    int vertexBytes = itemVertexCount * NativeTerrainBridge.PACKED_VERTEX_STRIDE;
                    if (NativeTerrainBridge.updateArrayBufferSubData(
                            droppedItemBuffer, droppedItemVertices, vertexBytes)) {
                        droppedItemRanges.position(0);
                        droppedItemRanges.limit(itemRangeCount * DROPPED_ITEM_RANGE_BYTES);
                        int itemDrawCalls = NativeTerrainBridge.drawDroppedItems(
                                droppedItemProgram, droppedItemPositionLocation,
                                droppedItemUvLocation, droppedItemMatrixLocation,
                                droppedItemChunkOffsetLocation, droppedItemAtlasLocation,
                                itemAtlasTexture, mvp, droppedItemBuffer,
                                itemVertexCount, droppedItemRanges, itemRangeCount);
                        if (itemDrawCalls < 0) return;
                        drawCallsThisFrame += itemDrawCalls;
                    }
                }
            }
            if (villagerModelProgram != 0 && villagerModelBuffer == 0
                    && !villagerModelBudgetReserved) {
                if (terrain.reserveGpuAuxiliaryBytes(NativeTerrainBridge.VILLAGER_MODEL_VERTEX_BYTES)) {
                    villagerModelBudgetReserved = true;
                    int[] modelAllocation = NativeTerrainBridge.createArrayBuffer(
                            NativeTerrainBridge.VILLAGER_MODEL_VERTEX_BYTES, null);
                    villagerModelBuffer = modelAllocation[0];
                    villagerModelBufferReady = villagerModelBuffer != 0 && modelAllocation[1] == 1;
                    if (!villagerModelBufferReady) {
                        if (villagerModelBuffer == 0
                                || NativeTerrainBridge.deleteArrayBuffer(villagerModelBuffer)) {
                            villagerModelBuffer = 0;
                            terrain.releaseGpuAuxiliaryBytes(
                                    NativeTerrainBridge.VILLAGER_MODEL_VERTEX_BYTES);
                            villagerModelBudgetReserved = false;
                        }
                    }
                }
            }
            if (villagerModelProgram != 0 && villagerModelBuffer != 0
                    && villagerModelBudgetReserved && villagerModelBufferReady) {
                villagerModelVertices.clear();
                int[] modelStats = terrain.buildVillagerModelRenderBatch(villagerModelVertices);
                int modelVertexCount = modelStats[0];
                if (modelVertexCount > 0) {
                    int vertexBytes = modelVertexCount * NativeTerrainBridge.VILLAGER_MODEL_VERTEX_STRIDE;
                    if (NativeTerrainBridge.updateArrayBufferSubData(
                            villagerModelBuffer, villagerModelVertices, vertexBytes)) {
                        int modelDrawCalls = NativeTerrainBridge.drawVillagerModels(
                                villagerModelProgram, villagerModelPositionLocation,
                                villagerModelColorLocation, villagerModelMatrixLocation,
                                mvp, villagerModelBuffer, modelVertexCount);
                        if (modelDrawCalls < 0) return;
                        drawCallsThisFrame += modelDrawCalls;
                    }
                }
            }
        }

        private static int[] readHudState(ByteBuffer state) {
            int slots = NativeTerrainBridge.INVENTORY_SLOTS;
            int[] values = new int[2 * slots + 3 + slots];
            values[0] = Math.max(0, Math.min(NativeTerrainBridge.HOTBAR_SLOTS - 1,
                    (int) state.getFloat(12 * Float.BYTES)));
            for (int slot = 0; slot < NativeTerrainBridge.INVENTORY_SLOTS; slot++) {
                int sourceOffset = 13 * Float.BYTES + slot * 2 * Float.BYTES;
                values[1 + slot * 2] = (int) state.getFloat(sourceOffset);
                values[2 + slot * 2] = (int) state.getFloat(sourceOffset + Float.BYTES);
            }
            values[1 + 2 * slots] = (int) state.getFloat(11 * Float.BYTES);
            values[2 * slots + 2] = Math.round(state.getFloat((13 + 2 * slots) * Float.BYTES) * 100f);
            for (int slot = 0; slot < slots; slot++) {
                values[2 * slots + 3 + slot] =
                        (int) state.getFloat((14 + 2 * slots + slot) * Float.BYTES);
            }
            return values;
        }


        private void publishRuntimeTelemetry() {
            int[] frame = terrain.frameMetrics();
            int[] memory = terrain.memoryStats();
            int[] gpu = terrain.gpuMemoryStats();
            if (frame == null || memory == null || gpu == null
                    || frame.length < 7 || memory.length < 7 || gpu.length < 6) return;
            String value = String.format(Locale.US,
                    "Frame avg %.2f ms · p95 %.2f ms · p99 %.2f ms · worst %.2f ms · est. %.1f FPS\n"
                            + "CPU meshes %.1f MiB · worker estimate %.1f MiB\n"
                            + "Loaded chunks %d · CPU meshes %d\nGPU active %.1f MiB · retired %.1f MiB · residents %d",
                    frame[1] / 1000.0,
                    frame[5] / 1000.0,
                    frame[6] / 1000.0,
                    frame[2] / 1000.0,
                    frame[3] / 1000.0,
                    memory[4] / (1024.0 * 1024.0),
                    memory[3] / (1024.0 * 1024.0),
                    memory[5],
                    memory[6],
                    gpu[0] / (1024.0 * 1024.0),
                    gpu[2] / (1024.0 * 1024.0),
                    gpu[3]);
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
                    return;
                }
            }
            for (int i = 0; i < maximum; i++) {
                uploadBuffer.clear();
                int packedLength = terrain.nextMeshUploadInto(positionScratch, uploadBuffer);
                if (packedLength <= 0
                        || packedLength > MAX_PACKED_MESH_BYTES
                        || packedLength % NativeTerrainBridge.PACKED_VERTEX_STRIDE != 0) {
                    break;
                }
                uploadBuffer.position(0);
                uploadBuffer.limit(packedLength);

                int chunkX = positionScratch[0];
                int chunkZ = positionScratch[1];
                long key = chunkKey(chunkX, chunkZ);
                if (evictedThisFrame.contains(key)) continue;
                GpuChunk existing = chunks.get(key);
                int previousBytes = existing == null ? 0 : existing.bytes;
                if (!ensureGpuCapacity(packedLength, chunkX, chunkZ)
                        || !terrain.reserveGpuUpload(chunkX, chunkZ, packedLength)) {
                    break;
                }
                if (!clearGlErrors()) {
                    terrain.cancelGpuUpload(chunkX, chunkZ, true);
                    break;
                }

                int[] allocation =
                        NativeTerrainBridge.createArrayBuffer(packedLength, uploadBuffer);
                int replacementBuffer = allocation[0];
                if (replacementBuffer == 0 || allocation[1] != 1) {
                    if (replacementBuffer != 0) {
                        discardStagedBuffer(replacementBuffer, packedLength, chunkX, chunkZ);
                    } else {
                        terrain.cancelGpuUpload(chunkX, chunkZ, true);
                    }
                    continue;
                }

                final GpuChunk uploaded;
                try {
                    uploaded = new GpuChunk(chunkX, chunkZ,
                            replacementBuffer, packedLength / NativeTerrainBridge.PACKED_VERTEX_STRIDE, packedLength);
                    chunks.put(key, uploaded);
                } catch (OutOfMemoryError allocationFailure) {
                    if (existing == null) chunks.remove(key);
                    else chunks.put(key, existing);
                    discardStagedBuffer(replacementBuffer, packedLength, chunkX, chunkZ);
                    continue;
                }

                if (!terrain.acknowledgeMeshUpload(chunkX, chunkZ)) {
                    if (existing == null) chunks.remove(key);
                    else chunks.put(key, existing);
                    discardStagedBuffer(replacementBuffer, packedLength, chunkX, chunkZ);
                    continue;
                }

                uploadedBytesThisFrame += packedLength;
                if (existing != null) {
                    if (NativeTerrainBridge.deleteArrayBuffer(existing.buffer)) {
                        terrain.releaseRetiredGpuBytes(previousBytes);
                    } else {
                        addRetiredBuffer(existing.buffer, previousBytes);
                    }
                }
            }
        }

        /** Clears stale GL errors without an unbounded loop. */
        private static boolean clearGlErrors() {
            return NativeTerrainBridge.clearGlErrors();
        }

        private void drainRetiredGpuBuffers(int maximum) {
            for (int i = retiredBufferCount - 1; i >= 0 && maximum > 0; i--, maximum--) {
                if (!clearGlErrors()) break;
                if (!NativeTerrainBridge.deleteArrayBuffer(retiredBufferIds[i])) continue;
                int bytes = retiredBufferBytes[i];
                if (!terrain.releaseRetiredGpuBytes(bytes)) {
                    android.util.Log.e("Rustoria", "Retired GLES byte accounting mismatch");
                }
                int last = --retiredBufferCount;
                retiredBufferIds[i] = retiredBufferIds[last];
                retiredBufferBytes[i] = retiredBufferBytes[last];
                retiredBufferIds[last] = 0;
                retiredBufferBytes[last] = 0;
            }
        }

        private void addRetiredBuffer(int buffer, int bytes) {
            if (retiredBufferCount >= MAX_RETIRED_GPU_BUFFERS) {
                android.util.Log.e("Rustoria", "Retired GLES handle table is full");
                return;
            }
            retiredBufferIds[retiredBufferCount] = buffer;
            retiredBufferBytes[retiredBufferCount] = bytes;
            retiredBufferCount++;
        }

        private void discardStagedBuffer(int buffer, int bytes, int chunkX, int chunkZ) {
            boolean deleted = NativeTerrainBridge.deleteArrayBuffer(buffer);
            terrain.cancelGpuUpload(chunkX, chunkZ, deleted);
            if (!deleted) addRetiredBuffer(buffer, bytes);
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
                    if (!clearGlErrors()) return false;
                    if (!NativeTerrainBridge.deleteArrayBuffer(pending.buffer)) return false;
                    chunks.remove(key);
                }
                if (!terrain.acknowledgeGpuRemoval(positionScratch[0], positionScratch[1])) {
                    return false;
                }
            }
            return processed < maximum;
        }

        /** Rust owns the byte/count budget and chooses the LRU resident to evict. */
        private boolean ensureGpuCapacity(int additionalBytes, int protectedX, int protectedZ) {
            while (!terrain.canReserveGpuUpload(protectedX, protectedZ, additionalBytes)) {
                int eviction = terrain.oldestGpuChunk(protectedX, protectedZ, positionScratch);
                if (eviction <= 0) return false;
                long oldestKey = chunkKey(positionScratch[0], positionScratch[1]);
                GpuChunk oldest = chunks.get(oldestKey);
                if (oldest == null) {
                    // The Rust ledger is authoritative; a missing Java handle
                    // means the context adapter has already discarded that name.
                    terrain.releaseGpuBuffer(positionScratch[0], positionScratch[1], true);
                    continue;
                }
                if (!clearGlErrors()
                        || !terrain.releaseMeshUpload(oldest.x, oldest.z)) {
                    return false;
                }
                evictedThisFrame.add(oldestKey);
                boolean deleted = NativeTerrainBridge.deleteArrayBuffer(oldest.buffer);
                chunks.remove(oldestKey);
                if (!terrain.releaseGpuBuffer(oldest.x, oldest.z, deleted)) {
                    return false;
                }
                if (!deleted) {
                    addRetiredBuffer(oldest.buffer, oldest.bytes);
                    return false;
                }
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
            GpuChunk(int x, int z, int buffer, int vertexCount, int bytes) {
                this.x = x;
                this.z = z;
                this.buffer = buffer;
                this.vertexCount = vertexCount;
                this.bytes = bytes;
            }
        }

    }
}
