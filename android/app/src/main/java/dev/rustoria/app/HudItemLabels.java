package dev.rustoria.app;

/** Compact labels for the frozen Rust base-game HUD presentation IDs. */
final class HudItemLabels {
    private HudItemLabels() {}

    static String label(int presentationIndex) {
        switch (presentationIndex) {
            case 1: return "BED";
            case 2: return "COAL";
            case 3: return "DIRT";
            case 4: return "GRASS";
            case 5: return "IRON";
            case 6: return "LEAF";
            case 7: return "LOG";
            case 8: return "PLANK";
            case 9: return "SAND";
            case 10: return "STICK";
            case 11: return "STONE";
            case 12: return "RAW COAL";
            case 13: return "RAW IRON";
            case 14: return "IRON PICK";
            case 15: return "STONE PICK";
            case 16: return "WOOD PICK";
            default: return presentationIndex > 0 ? "#" + presentationIndex : "";
        }
    }
}
