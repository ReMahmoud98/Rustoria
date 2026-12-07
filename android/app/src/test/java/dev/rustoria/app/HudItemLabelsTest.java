package dev.rustoria.app;

import static org.junit.Assert.assertEquals;

import org.junit.Test;

public final class HudItemLabelsTest {
    @Test
    public void baseGamePresentationIdsHaveStableLabels() {
        assertEquals("BED", HudItemLabels.label(1));
        assertEquals("COAL", HudItemLabels.label(2));
        assertEquals("DIRT", HudItemLabels.label(3));
        assertEquals("GRASS", HudItemLabels.label(4));
        assertEquals("IRON", HudItemLabels.label(5));
        assertEquals("LEAF", HudItemLabels.label(6));
        assertEquals("LOG", HudItemLabels.label(7));
        assertEquals("PLANK", HudItemLabels.label(8));
        assertEquals("SAND", HudItemLabels.label(9));
        assertEquals("STICK", HudItemLabels.label(10));
        assertEquals("STONE", HudItemLabels.label(11));
        assertEquals("RAW COAL", HudItemLabels.label(12));
        assertEquals("RAW IRON", HudItemLabels.label(13));
        assertEquals("IRON PICK", HudItemLabels.label(14));
        assertEquals("STONE PICK", HudItemLabels.label(15));
        assertEquals("WOOD PICK", HudItemLabels.label(16));
    }

    @Test
    public void unknownAndEmptyPresentationIdsRemainUnambiguous() {
        assertEquals("", HudItemLabels.label(0));
        assertEquals("#17", HudItemLabels.label(17));
    }
}
