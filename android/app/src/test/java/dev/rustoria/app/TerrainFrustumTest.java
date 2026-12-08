package dev.rustoria.app;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public final class TerrainFrustumTest {
    private static float[] identity() {
        return new float[] {
                1, 0, 0, 0,
                0, 1, 0, 0,
                0, 0, 1, 0,
                0, 0, 0, 1
        };
    }

    @Test
    public void keepsSphereInsideClipVolume() {
        TerrainFrustum frustum = new TerrainFrustum();
        frustum.update(identity());

        assertTrue(frustum.isSphereVisible(0.0f, 0.0f, 0.0f, 0.1f));
    }

    @Test
    public void rejectsSphereFullyOutsideEachHorizontalSide() {
        TerrainFrustum frustum = new TerrainFrustum();
        frustum.update(identity());

        assertFalse(frustum.isSphereVisible(2.0f, 0.0f, 0.0f, 0.5f));
        assertFalse(frustum.isSphereVisible(-2.0f, 0.0f, 0.0f, 0.5f));
        assertFalse(frustum.isSphereVisible(0.0f, 2.0f, 0.0f, 0.5f));
        assertFalse(frustum.isSphereVisible(0.0f, -2.0f, 0.0f, 0.5f));
    }

    @Test
    public void rejectsSphereBeyondNearAndFarPlanes() {
        TerrainFrustum frustum = new TerrainFrustum();
        frustum.update(identity());

        assertFalse(frustum.isSphereVisible(0.0f, 0.0f, -2.0f, 0.5f));
        assertFalse(frustum.isSphereVisible(0.0f, 0.0f, 2.0f, 0.5f));
    }

    @Test
    public void extractsPlanesFromColumnMajorTranslatedMatrix() {
        TerrainFrustum frustum = new TerrainFrustum();
        float[] translated = identity();
        translated[12] = -2.0f;
        frustum.update(translated);

        assertFalse(frustum.isSphereVisible(0.0f, 0.0f, 0.0f, 0.5f));
    }

    @Test
    public void retainsSphereIntersectingAClipPlane() {
        TerrainFrustum frustum = new TerrainFrustum();
        frustum.update(identity());

        assertTrue(frustum.isSphereVisible(1.2f, 0.0f, 0.0f, 0.25f));
    }
}
