package dev.rustoria.app;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Bundle;
import android.view.Gravity;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.List;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;

/** Small SAF world catalogue; storage enumeration never runs on the UI thread. */
public final class WorldPickerActivity extends Activity {
    private static final String PREFS = "rustoria_storage";
    private static final String TREE_URI = "tree_uri";
    private final ThreadPoolExecutor catalogueWorker = new ThreadPoolExecutor(
            1,
            1,
            0L,
            TimeUnit.MILLISECONDS,
            new ArrayBlockingQueue<>(1),
            runnable -> {
                Thread thread = new Thread(runnable, "rustoria-world-catalogue");
                thread.setDaemon(true);
                return thread;
            },
            new ThreadPoolExecutor.DiscardOldestPolicy());
    private LinearLayout list;
    private Uri tree;

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().setStatusBarColor(0xFF0A0F18);
        getWindow().setNavigationBarColor(0xFF0A0F18);
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setPadding(dp(20), dp(24), dp(20), dp(20));
        page.setBackgroundColor(0xFF0A0F18);
        TextView title = new TextView(this);
        title.setText("YOUR WORLDS");
        title.setTextColor(0xFFEFF5FA);
        title.setTextSize(22);
        title.setGravity(Gravity.CENTER_VERTICAL);
        page.addView(title);
        TextView detail = new TextView(this);
        detail.setText("Choose a saved world or create a new one. World data stays in shared Internal storage/Rustoria/Worlds.");
        detail.setTextColor(0xFF97A6B8);
        detail.setTextSize(13);
        detail.setPadding(0, dp(10), 0, dp(18));
        page.addView(detail);
        Button create = new Button(this);
        create.setText("Create new world");
        create.setAllCaps(false);
        create.setOnClickListener(v -> launchWorld(WorldCatalogue.newWorldId()));
        page.addView(create, new LinearLayout.LayoutParams(-1, dp(48)));
        list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);
        page.addView(list, new LinearLayout.LayoutParams(-1, -2));
        setContentView(page);

        SharedPreferences prefs = getSharedPreferences(PREFS, MODE_PRIVATE);
        String saved = prefs.getString(TREE_URI, null);
        if (saved == null) {
            showError("Choose the shared storage folder on the home screen first.");
            return;
        }
        tree = Uri.parse(saved);
        boolean granted = false;
        for (android.content.UriPermission permission : getContentResolver().getPersistedUriPermissions()) {
            if (tree.equals(permission.getUri())
                    && permission.isReadPermission() && permission.isWritePermission()) {
                granted = true;
                break;
            }
        }
        if (!granted) {
            showError("Storage permission is missing. Return to the home screen and select the folder again.");
            return;
        }
        loadWorlds();
    }

    private void loadWorlds() {
        list.removeAllViews();
        TextView loading = new TextView(this);
        loading.setText("Loading saved worlds…");
        loading.setTextColor(0xFF97A6B8);
        loading.setPadding(0, dp(18), 0, dp(18));
        list.addView(loading);
        catalogueWorker.execute(() -> {
            List<String> ids = null;
            Exception failure = null;
            try {
                StorageAccess.prepareRoot(this, tree);
                ids = WorldCatalogue.listWorldIds(this, tree);
            } catch (Exception error) {
                failure = error;
            }
            final List<String> result = ids;
            final Exception problem = failure;
            runOnUiThread(() -> {
                if (isFinishing()) return;
                list.removeAllViews();
                if (problem != null) {
                    showError(problem.getMessage());
                    return;
                }
                if (result.isEmpty()) {
                    TextView empty = new TextView(this);
                    empty.setText("No saved worlds yet.");
                    empty.setTextColor(0xFF97A6B8);
                    empty.setPadding(0, dp(20), 0, dp(20));
                    list.addView(empty);
                }
                for (String id : result) {
                    Button open = new Button(this);
                    open.setText(id);
                    open.setAllCaps(false);
                    open.setOnClickListener(v -> launchWorld(id));
                    LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, dp(48));
                    params.topMargin = dp(8);
                    list.addView(open, params);
                }
            });
        });
    }

    private void launchWorld(String worldId) {
        if (tree == null) {
            showError("Shared storage is not connected.");
            return;
        }
        Intent intent = new Intent(this, GlesPreviewActivity.class);
        intent.setData(tree);
        intent.putExtra("world_id", worldId);
        intent.putExtra("world_seed", System.nanoTime());
        startActivity(intent);
    }

    private void showError(String message) {
        new AlertDialog.Builder(this)
                .setTitle("World storage")
                .setMessage(message == null ? "Could not load the world catalogue." : message)
                .setPositiveButton("OK", (dialog, which) -> dialog.dismiss())
                .show();
    }

    @Override protected void onDestroy() {
        catalogueWorker.shutdown();
        super.onDestroy();
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }
}
