package dev.rustoria.app;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.view.Gravity;
import android.widget.FrameLayout;
import android.view.View;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

public final class MainActivity extends Activity {
    private static final int BG = Color.rgb(10, 15, 24);
    private static final int PANEL = Color.rgb(20, 29, 43);
    private static final int PANEL_ALT = Color.rgb(25, 37, 53);
    private static final int TEXT = Color.rgb(239, 245, 250);
    private static final int MUTED = Color.rgb(151, 166, 184);
    private static final int ACCENT = Color.rgb(73, 211, 184);

    private String engineStatus;
    private boolean engineLoaded;
    private TextView storageStatus;
    private FrameLayout appContent;
    private LinearLayout drawerPanel;
    private View drawerScrim;
    private static final int REQUEST_STORAGE_TREE = 1001;
    private static final String STORAGE_PREFS = "rustoria_storage";
    private static final String STORAGE_TREE_URI = "tree_uri";

    private static native int nativeSmoke();
    private static native int nativeStorageRoundTrip(WorldDocumentStorage storage);
    private static native int nativeGenerationStorageRoundTrip(WorldDocumentStorage storage);

    static int verifyNativeStorageBridge(WorldDocumentStorage storage) {
        return nativeStorageRoundTrip(storage);
    }

    static int verifyNativeGenerationStorageBridge(WorldDocumentStorage storage) {
        return nativeGenerationStorageRoundTrip(storage);
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        getWindow().setStatusBarColor(BG);
        getWindow().setNavigationBarColor(BG);
        getWindow().getDecorView().setSystemUiVisibility(0);

        checkNativeEngine();
        setContentView(buildAppShell());
        refreshStorageStatus();
    }

    private void checkNativeEngine() {
        try {
            System.loadLibrary("rustoria_engine");
            int marker = nativeSmoke();
            engineLoaded = marker == 0x52535452;
            engineStatus = engineLoaded
                    ? "Native engine connected · ARMv7 JNI check passed"
                    : "Library loaded, but the native check returned an unexpected value";
        } catch (LinkageError | RuntimeException error) {
            engineLoaded = false;
            engineStatus = "Native engine is not available: " + error.getClass().getSimpleName();
        }
    }


    /** Main shell and navigation drawer. Play reports the missing runtime honestly. */
    private View buildAppShell() {
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(BG);
        LinearLayout shell = new LinearLayout(this);
        shell.setOrientation(LinearLayout.VERTICAL);
        shell.setBackgroundColor(BG);
        LinearLayout toolbar = new LinearLayout(this);
        toolbar.setGravity(Gravity.CENTER_VERTICAL);
        toolbar.setPadding(dp(12), dp(8), dp(18), dp(8));
        toolbar.setBackgroundColor(PANEL);
        Button menu = new Button(this);
        menu.setText("☰");
        menu.setTextSize(22);
        menu.setAllCaps(false);
        menu.setTextColor(TEXT);
        menu.setBackground(round(PANEL_ALT, 12));
        menu.setOnClickListener(view -> openDrawer());
        toolbar.addView(menu, new LinearLayout.LayoutParams(dp(48), dp(48)));
        LinearLayout brand = new LinearLayout(this);
        brand.setOrientation(LinearLayout.VERTICAL);
        brand.setPadding(dp(12), 0, 0, 0);
        brand.addView(text("RUSTORIA", 16, TEXT, true));
        brand.addView(text("MOBILE LAUNCHER", 10, MUTED, true));
        toolbar.addView(brand, new LinearLayout.LayoutParams(0, -2, 1));
        shell.addView(toolbar, new LinearLayout.LayoutParams(-1, -2));
        appContent = new FrameLayout(this);
        appContent.addView(buildHomeScreen(), new FrameLayout.LayoutParams(-1, -1));
        shell.addView(appContent, new LinearLayout.LayoutParams(-1, 0, 1));
        root.addView(shell, new FrameLayout.LayoutParams(-1, -1));

        drawerScrim = new View(this);
        drawerScrim.setBackgroundColor(0x99000000);
        drawerScrim.setVisibility(View.GONE);
        drawerScrim.setOnClickListener(view -> closeDrawer());
        root.addView(drawerScrim, new FrameLayout.LayoutParams(-1, -1));
        drawerPanel = new LinearLayout(this);
        drawerPanel.setOrientation(LinearLayout.VERTICAL);
        drawerPanel.setPadding(dp(18), dp(24), dp(18), dp(18));
        drawerPanel.setBackground(round(PANEL, 0));
        drawerPanel.setElevation(dp(12));
        drawerPanel.setVisibility(View.GONE);
        drawerPanel.addView(text("RUSTORIA", 20, TEXT, true));
        drawerPanel.addView(text("NAVIGATION", 10, ACCENT, true));
        addDrawerItem("Home", "home");
        addDrawerItem("Play Minecraft 1.10.2", "play");
        addDrawerItem("Worlds", "worlds");
        addDrawerItem("Mods", "mods");
        addDrawerItem("Storage", "storage");
        addDrawerItem("Multiplayer", "multiplayer");
        addDrawerItem("Settings", "settings");
        addDrawerItem("Engine status", "engine");
        TextView note = text("Minecraft / Forge runtime integration is not available yet.", 11, MUTED, false);
        note.setPadding(0, dp(20), 0, 0);
        drawerPanel.addView(note);
        root.addView(drawerPanel, new FrameLayout.LayoutParams(
                dp(292), -1, Gravity.START | Gravity.TOP));
        return root;
    }

    private void addDrawerItem(String label, String section) {
        Button item = new Button(this);
        item.setText(label);
        item.setAllCaps(false);
        item.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
        item.setTextColor(TEXT);
        item.setTextSize(14);
        item.setBackground(round(PANEL_ALT, 12));
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, dp(48));
        params.topMargin = dp(8);
        drawerPanel.addView(item, params);
        item.setOnClickListener(view -> {
            showSection(section);
            closeDrawer();
        });
    }

    private void openDrawer() {
        if (drawerPanel == null || drawerScrim == null) return;
        drawerScrim.setVisibility(View.VISIBLE);
        drawerPanel.setVisibility(View.VISIBLE);
    }

    private void closeDrawer() {
        if (drawerPanel == null || drawerScrim == null) return;
        drawerPanel.setVisibility(View.GONE);
        drawerScrim.setVisibility(View.GONE);
    }

    private void showSection(String section) {
        if (appContent == null) return;
        appContent.removeAllViews();
        View page = "home".equals(section) ? buildHomeScreen() : buildSectionScreen(section);
        appContent.addView(page, new FrameLayout.LayoutParams(-1, -1));
        if ("storage".equals(section)) refreshStorageStatus();
    }

    private View buildSectionScreen(String section) {
        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setBackgroundColor(BG);
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setPadding(dp(22), dp(24), dp(22), dp(28));
        scroll.addView(page);
        if ("play".equals(section)) {
            page.addView(text("PLAY", 11, ACCENT, true));
            page.addView(text("Minecraft 1.10.2", 28, TEXT, true));
            addSectionText(page, "The Play button is visible, but this repository does not yet contain a Minecraft Java runtime, version installer, Forge bootstrap, or game process controller.");
            addSectionText(page, "The target setup is Minecraft 1.10.2 + Forge with a separate Mods profile. Official game files and compatible Forge libraries must be installed before a real session can start.");
            Button launch = sectionButton("Launch Minecraft 1.10.2", true);
            launch.setOnClickListener(view -> new AlertDialog.Builder(this)
                    .setTitle("Game runtime not integrated")
                    .setMessage("Rustoria currently contains an early voxel-engine prototype, not a Minecraft Java launcher. Minecraft 1.10.2 and Forge cannot launch until the Java runtime, version metadata, libraries, natives, Forge installer, and process lifecycle are implemented.")
                    .setPositiveButton("OK", null).show());
            page.addView(launch, sectionButtonParams());
            Button mods = sectionButton("Open Mods", false);
            mods.setOnClickListener(view -> showSection("mods"));
            page.addView(mods, sectionButtonParams());
        } else if ("mods".equals(section)) {
            page.addView(text("MODS", 11, ACCENT, true));
            page.addView(text("Minecraft 1.10.2 profile", 25, TEXT, true));
            addSectionText(page, "The intended design is a dedicated 1.10.2 mods directory and Forge profile, isolated from other versions. Mod installation and dependency resolution are not implemented yet.");
            addSectionText(page, "Mod files must not be treated as launchable until the matching Forge runtime and profile isolation are ready.");
        } else if ("worlds".equals(section)) {
            page.addView(text("WORLDS", 11, ACCENT, true));
            page.addView(text("World catalogue", 25, TEXT, true));
            addSectionText(page, "World creation, loading, and gameplay are not connected to a playable session yet. The Rust world/session and renderer work remains an engine prototype.");
        } else if ("storage".equals(section)) {
            page.addView(text("STORAGE", 11, ACCENT, true));
            page.addView(text("Game files and worlds", 25, TEXT, true));
            storageStatus = text("Checking shared storage…", 13, MUTED, false);
            storageStatus.setPadding(0, dp(12), 0, dp(12));
            page.addView(storageStatus);
            Button choose = sectionButton("Choose storage folder", true);
            choose.setOnClickListener(view -> chooseStorageFolder());
            page.addView(choose, sectionButtonParams());
            Button test = sectionButton("Test Rust ↔ Android storage", false);
            test.setOnClickListener(view -> runStorageBridgeTest());
            page.addView(test, sectionButtonParams());
        } else if ("multiplayer".equals(section)) {
            page.addView(text("MULTIPLAYER", 11, ACCENT, true));
            page.addView(text("Local network play", 25, TEXT, true));
            addSectionText(page, "LAN discovery, hosting, and joining are not implemented. This section will be connected after a playable game runtime exists.");
        } else if ("settings".equals(section)) {
            page.addView(text("SETTINGS", 11, ACCENT, true));
            page.addView(text("Launcher preferences", 25, TEXT, true));
            addSectionText(page, "Settings will appear here when each option is connected to a real runtime behavior. No non-functional performance switches are exposed.");
        } else if ("engine".equals(section)) {
            page.addView(text("ENGINE", 11, ACCENT, true));
            page.addView(text(engineLoaded ? "Rust engine connected" : "Engine needs attention", 25, TEXT, true));
            addSectionText(page, engineStatus);
            Button preview = sectionButton("Open GLES2 engine preview", true);
            preview.setOnClickListener(view -> startActivity(new Intent(this, GlesPreviewActivity.class)));
            page.addView(preview, sectionButtonParams());
        }
        return scroll;
    }

    private void addSectionText(LinearLayout page, String value) {
        TextView detail = text(value, 14, MUTED, false);
        detail.setLineSpacing(dp(5), 1.0f);
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, -2);
        params.topMargin = dp(14);
        page.addView(detail, params);
    }

    private Button sectionButton(String label, boolean primary) {
        Button button = new Button(this);
        button.setText(label);
        button.setAllCaps(false);
        button.setTextColor(primary ? BG : TEXT);
        button.setBackground(round(primary ? ACCENT : PANEL_ALT, 12));
        return button;
    }

    private LinearLayout.LayoutParams sectionButtonParams() {
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, dp(50));
        params.topMargin = dp(14);
        return params;
    }

    private View buildHomeScreen() {
        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setBackgroundColor(BG);

        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setPadding(dp(24), dp(28), dp(24), dp(28));
        scroll.addView(page);

        LinearLayout brandRow = new LinearLayout(this);
        brandRow.setGravity(Gravity.CENTER_VERTICAL);
        brandRow.setOrientation(LinearLayout.HORIZONTAL);
        TextView mark = text("R", 25, TEXT, true);
        mark.setGravity(Gravity.CENTER);
        mark.setBackground(round(ACCENT, 18));
        brandRow.addView(mark, new LinearLayout.LayoutParams(dp(52), dp(52)));

        LinearLayout brandCopy = new LinearLayout(this);
        brandCopy.setOrientation(LinearLayout.VERTICAL);
        brandCopy.setPadding(dp(14), 0, 0, 0);
        brandCopy.addView(text("RUSTORIA", 17, TEXT, true));
        brandCopy.addView(text("ANDROID · EARLY BUILD", 10, MUTED, true));
        brandRow.addView(brandCopy, new LinearLayout.LayoutParams(0, -2, 1));
        page.addView(brandRow);

        TextView version = text("PROTOTYPE 0.1.0", 11, ACCENT, true);
        version.setPadding(dp(12), dp(8), dp(12), dp(8));
        version.setBackground(round(Color.rgb(19, 55, 55), 30));
        LinearLayout.LayoutParams versionParams = new LinearLayout.LayoutParams(-2, -2);
        versionParams.topMargin = dp(34);
        page.addView(version, versionParams);

        TextView headline = text("A new world\nbegins here.", 34, TEXT, true);
        headline.setLineSpacing(dp(2), 1.0f);
        LinearLayout.LayoutParams headlineParams = new LinearLayout.LayoutParams(-1, -2);
        headlineParams.topMargin = dp(16);
        page.addView(headline, headlineParams);

        TextView intro = text(
                "Rustoria is targeting Minecraft Java 1.10.2 + Forge + mods on Android ARMv7. Launcher runtime integration is in progress.",
                15, MUTED, false);
        intro.setLineSpacing(dp(5), 1.0f);
        LinearLayout.LayoutParams introParams = new LinearLayout.LayoutParams(-1, -2);
        introParams.topMargin = dp(12);
        page.addView(intro, introParams);

        LinearLayout playCard = card();
        LinearLayout.LayoutParams playCardParams = new LinearLayout.LayoutParams(-1, -2);
        playCardParams.topMargin = dp(22);
        page.addView(playCard, playCardParams);
        playCard.addView(text("READY TO PLAY?", 11, ACCENT, true));
        TextView playTitle = text("Minecraft 1.10.2 · Forge", 21, TEXT, true);
        LinearLayout.LayoutParams playTitleParams = new LinearLayout.LayoutParams(-1, -2);
        playTitleParams.topMargin = dp(8);
        playCard.addView(playTitle, playTitleParams);
        TextView playInfo = text(
                "The game runtime is not integrated yet. Open the Play page to see what is still required.",
                13, MUTED, false);
        playInfo.setLineSpacing(dp(4), 1.0f);
        LinearLayout.LayoutParams playInfoParams = new LinearLayout.LayoutParams(-1, -2);
        playInfoParams.topMargin = dp(8);
        playCard.addView(playInfo, playInfoParams);
        Button playNow = sectionButton("Play Minecraft 1.10.2", true);
        playNow.setOnClickListener(view -> showSection("play"));
        playCard.addView(playNow, sectionButtonParams());
        Button manageMods = sectionButton("Manage Mods", false);
        manageMods.setOnClickListener(view -> showSection("mods"));
        playCard.addView(manageMods, sectionButtonParams());

        LinearLayout engineCard = card();
        LinearLayout.LayoutParams cardParams = new LinearLayout.LayoutParams(-1, -2);
        cardParams.topMargin = dp(30);
        page.addView(engineCard, cardParams);
        engineCard.addView(text("ENGINE CONNECTION", 11, MUTED, true));
        TextView engineTitle = text(engineLoaded ? "Engine is connected" : "Engine check needs attention",
                19, TEXT, true);
        LinearLayout.LayoutParams titleParams = new LinearLayout.LayoutParams(-1, -2);
        titleParams.topMargin = dp(12);
        engineCard.addView(engineTitle, titleParams);
        TextView engineDetail = text(engineStatus, 13, engineLoaded ? ACCENT : Color.rgb(255, 185, 120), false);
        engineDetail.setLineSpacing(dp(4), 1.0f);
        LinearLayout.LayoutParams detailParams = new LinearLayout.LayoutParams(-1, -2);
        detailParams.topMargin = dp(8);
        engineCard.addView(engineDetail, detailParams);

        LinearLayout storageCard = card();
        LinearLayout.LayoutParams storageParams = new LinearLayout.LayoutParams(-1, -2);
        storageParams.topMargin = dp(18);
        page.addView(storageCard, storageParams);
        storageCard.addView(text("WORLD STORAGE", 11, MUTED, true));
        storageStatus = text("Choose Internal storage or the Rustoria folder inside it. Rustoria will prepare Worlds and Backups without creating a nested Rustoria folder.", 13, MUTED, false);
        storageStatus.setLineSpacing(dp(4), 1.0f);
        LinearLayout.LayoutParams storageStatusParams = new LinearLayout.LayoutParams(-1, -2);
        storageStatusParams.topMargin = dp(10);
        storageCard.addView(storageStatus, storageStatusParams);

        Button chooseFolder = new Button(this);
        chooseFolder.setText("Choose storage folder");
        chooseFolder.setAllCaps(false);
        chooseFolder.setTextColor(BG);
        chooseFolder.setBackground(round(ACCENT, 12));
        chooseFolder.setOnClickListener(view -> chooseStorageFolder());
        LinearLayout.LayoutParams chooseParams = new LinearLayout.LayoutParams(-1, dp(48));
        chooseParams.topMargin = dp(14);
        storageCard.addView(chooseFolder, chooseParams);

        Button testStorage = new Button(this);
        testStorage.setText("Test Rust ↔ Android storage");
        testStorage.setAllCaps(false);
        testStorage.setTextColor(TEXT);
        testStorage.setBackground(round(PANEL_ALT, 12));
        testStorage.setOnClickListener(view -> runStorageBridgeTest());
        LinearLayout.LayoutParams testParams = new LinearLayout.LayoutParams(-1, dp(48));
        testParams.topMargin = dp(10);
        storageCard.addView(testStorage, testParams);

        TextView worldsHeading = text("YOUR GAME", 11, MUTED, true);
        LinearLayout.LayoutParams worldsParams = new LinearLayout.LayoutParams(-1, -2);
        worldsParams.topMargin = dp(30);
        page.addView(worldsHeading, worldsParams);

        LinearLayout worldsCard = card();
        LinearLayout.LayoutParams worldsCardParams = new LinearLayout.LayoutParams(-1, -2);
        worldsCardParams.topMargin = dp(12);
        page.addView(worldsCard, worldsCardParams);
        worldsCard.addView(text("Worlds", 19, TEXT, true));
        TextView worldsDetail = text(
                "World creation and the 3D renderer are still under development. No playable world is available in this build.",
                13, MUTED, false);
        worldsDetail.setLineSpacing(dp(4), 1.0f);
        LinearLayout.LayoutParams worldsDetailParams = new LinearLayout.LayoutParams(-1, -2);
        worldsDetailParams.topMargin = dp(8);
        worldsCard.addView(worldsDetail, worldsDetailParams);
        TextView unavailable = text("WORLD SYSTEM — COMING NEXT", 10, MUTED, true);
        unavailable.setGravity(Gravity.CENTER);
        unavailable.setPadding(dp(12), dp(12), dp(12), dp(12));
        unavailable.setBackground(round(PANEL_ALT, 12));
        LinearLayout.LayoutParams unavailableParams = new LinearLayout.LayoutParams(-1, -2);
        unavailableParams.topMargin = dp(18);
        worldsCard.addView(unavailable, unavailableParams);

        Button worldCatalogue = new Button(this);
        worldCatalogue.setText("Open world catalogue");
        worldCatalogue.setAllCaps(false);
        worldCatalogue.setTextColor(BG);
        worldCatalogue.setBackground(round(ACCENT, 12));
        worldCatalogue.setOnClickListener(view ->
                startActivity(new Intent(this, WorldPickerActivity.class)));
        LinearLayout.LayoutParams worldCatalogueParams = new LinearLayout.LayoutParams(-1, dp(48));
        worldCatalogueParams.topMargin = dp(12);
        worldsCard.addView(worldCatalogue, worldCatalogueParams);

        LinearLayout nextCard = card();
        LinearLayout.LayoutParams nextParams = new LinearLayout.LayoutParams(-1, -2);
        nextParams.topMargin = dp(12);
        page.addView(nextCard, nextParams);
        nextCard.addView(text("What comes next", 17, TEXT, true));
        nextCard.addView(text(
                "World catalogue, saved-session opening, and bounded autosave are connected. Player controls and the gameplay camera are next.",
                13, MUTED, false));

        TextView footer = text("RUSTORIA IS A WORK IN PROGRESS · BUILT FOR ARMv7", 10, MUTED, true);
        footer.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams footerParams = new LinearLayout.LayoutParams(-1, -2);
        footerParams.topMargin = dp(30);
        page.addView(footer, footerParams);

        return scroll;
    }


    private void chooseStorageFolder() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        try {
            startActivityForResult(intent, REQUEST_STORAGE_TREE);
        } catch (RuntimeException error) {
            if (storageStatus != null) storageStatus.setText(
                    "Android could not open the folder picker: " + error.getClass().getSimpleName());
        }
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != REQUEST_STORAGE_TREE || resultCode != RESULT_OK || data == null) return;

        Uri treeUri = data.getData();
        if (treeUri == null) {
            if (storageStatus != null) storageStatus.setText("No folder was selected.");
            return;
        }

        final int requiredFlags = Intent.FLAG_GRANT_READ_URI_PERMISSION
                | Intent.FLAG_GRANT_WRITE_URI_PERMISSION;
        int grantedFlags = data.getFlags() & requiredFlags;
        SharedPreferences prefs = getSharedPreferences(STORAGE_PREFS, MODE_PRIVATE);
        String previousTree = prefs.getString(STORAGE_TREE_URI, null);
        int previouslyPersistedFlags = getPersistedGrantFlags(treeUri);
        boolean persistedNewGrant = false;
        try {
            if (grantedFlags != requiredFlags) {
                throw new SecurityException("Android did not grant both read and write folder permissions.");
            }
            getContentResolver().takePersistableUriPermission(treeUri, grantedFlags);
            persistedNewGrant = true;
            StorageAccess.prepareRoot(this, treeUri);
            if (!prefs.edit().putString(STORAGE_TREE_URI, treeUri.toString()).commit()) {
                throw new IllegalStateException("Could not save the selected storage folder preference.");
            }

            // Once the replacement folder is fully usable, release the old
            // persisted grant. A failed new selection must not discard the
            // previously working storage location.
            if (previousTree != null && !previousTree.equals(treeUri.toString())) {
                try {
                    getContentResolver().releasePersistableUriPermission(
                            Uri.parse(previousTree), requiredFlags);
                } catch (RuntimeException ignored) {
                    // The old grant may already have been revoked independently.
                }
            }
            refreshStorageStatus();
        } catch (Exception error) {
            int newlyAddedFlags = grantedFlags & ~previouslyPersistedFlags;
            if (persistedNewGrant && newlyAddedFlags != 0) {
                try {
                    getContentResolver().releasePersistableUriPermission(treeUri, newlyAddedFlags);
                } catch (RuntimeException ignored) {
                    // Keep the original setup failure as the actionable error.
                }
            }
            if (storageStatus != null) storageStatus.setText(
                    "Storage setup failed: " + error.getMessage()
                            + " Your existing files were not deleted.");
        }
    }

    private int getPersistedGrantFlags(Uri treeUri) {
        int flags = 0;
        for (android.content.UriPermission permission
                : getContentResolver().getPersistedUriPermissions()) {
            if (!treeUri.equals(permission.getUri())) continue;
            if (permission.isReadPermission()) {
                flags |= Intent.FLAG_GRANT_READ_URI_PERMISSION;
            }
            if (permission.isWritePermission()) {
                flags |= Intent.FLAG_GRANT_WRITE_URI_PERMISSION;
            }
        }
        return flags;
    }

    private boolean hasPersistedReadWriteGrant(Uri treeUri) {
        for (android.content.UriPermission permission
                : getContentResolver().getPersistedUriPermissions()) {
            if (treeUri.equals(permission.getUri())
                    && permission.isReadPermission() && permission.isWritePermission()) {
                return true;
            }
        }
        return false;
    }

    private void runStorageBridgeTest() {
        SharedPreferences prefs = getSharedPreferences(STORAGE_PREFS, MODE_PRIVATE);
        String saved = prefs.getString(STORAGE_TREE_URI, null);
        if (saved == null) {
            storageStatus.setText("Choose the shared Internal storage folder before running the bridge test.");
            return;
        }
        try {
            Uri tree = Uri.parse(saved);
            if (!hasPersistedReadWriteGrant(tree)) {
                throw new SecurityException("Shared-storage permission is missing. Select the folder again.");
            }
            WorldDocumentStorage storage =
                    new WorldDocumentStorage(this, tree, "jni_storage_check");
            int result = verifyNativeStorageBridge(storage);
            if (result != 0) {
                storageStatus.setText("Legacy Rust ↔ Android SAF round-trip failed (code " + result
                        + "). Check folder-provider rename support and permissions.");
                return;
            }
            int generationResult = verifyNativeGenerationStorageBridge(storage);
            if (generationResult == 0) {
                storageStatus.setText("Rust ↔ Android SAF checks passed: legacy file round-trip and generation-based snapshot commit/load. Test data is isolated in Worlds/jni_storage_check.");
            } else {
                storageStatus.setText("Legacy storage passed, but generation snapshot round-trip failed (code "
                        + generationResult + "). Existing committed files were not intentionally removed.");
            }
        } catch (Exception | LinkageError error) {
            storageStatus.setText("Storage bridge test failed: " + error.getMessage());
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        refreshRevokedStorageGrantWarning();
    }

    /**
     * Detect a grant revoked while the activity was in the background without
     * replacing a more useful storage-picker/setup error shown by onActivityResult.
     */
    private void refreshRevokedStorageGrantWarning() {
        if (storageStatus == null) return;
        SharedPreferences prefs = getSharedPreferences(STORAGE_PREFS, MODE_PRIVATE);
        String saved = prefs.getString(STORAGE_TREE_URI, null);
        if (saved == null) return;
        Uri treeUri = Uri.parse(saved);
        if (!hasPersistedReadWriteGrant(treeUri)) {
            storageStatus.setText("Folder permission is missing or was revoked. Select the storage folder again. Existing files are preserved.");
        }
    }

    private void refreshStorageStatus() {
        if (storageStatus == null) return;
        SharedPreferences prefs = getSharedPreferences(STORAGE_PREFS, MODE_PRIVATE);
        String saved = prefs.getString(STORAGE_TREE_URI, null);
        if (saved == null) {
            storageStatus.setText("Not connected. Select Internal storage or the Rustoria folder inside it. Rustoria will prepare Worlds and Backups there.");
            return;
        }
        Uri uri = Uri.parse(saved);
        if (!hasPersistedReadWriteGrant(uri)) {
            storageStatus.setText("Folder permission is missing or was revoked. Select the storage folder again. Existing files are preserved.");
            return;
        }
        try {
            StorageAccess.prepareRoot(this, uri);
            storageStatus.setText("Connected: shared Internal storage/Rustoria/Worlds and Backups. SAF permission is saved. Use the storage test button to verify the Rust ↔ SAF bridge; gameplay world saving is not connected yet.");
        } catch (Exception error) {
            storageStatus.setText("Storage needs attention: " + error.getMessage());
        }
    }

    private LinearLayout card() {
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(dp(18), dp(18), dp(18), dp(18));
        layout.setBackground(round(PANEL, 18));
        return layout;
    }

    private TextView text(String value, float size, int color, boolean bold) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextSize(size);
        view.setTextColor(color);
        view.setTypeface(Typeface.DEFAULT, bold ? Typeface.BOLD : Typeface.NORMAL);
        return view;
    }

    private GradientDrawable round(int color, int radius) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(color);
        drawable.setCornerRadius(dp(radius));
        return drawable;
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }
}
