package dev.rustoria.app;

/**
 * Allocation-free sphere/frustum visibility test for the GLES preview.
 *
 * The matrix is column-major, matching Android's OpenGL Matrix utilities.
 * Plane equations are extracted from clip-space row combinations and
 * normalized once per rendered frame.
 */
final class TerrainFrustum {
    private static final int PLANE_COUNT = 6;
    private static final int COMPONENTS = 4;
    private final float[] planes = new float[PLANE_COUNT * COMPONENTS];

    void update(float[] matrix) {
        if (matrix == null || matrix.length < 16) {
            throw new IllegalArgumentException("A 4x4 column-major matrix is required");
        }

        setPlane(0, matrix[3] + matrix[0], matrix[7] + matrix[4],
                matrix[11] + matrix[8], matrix[15] + matrix[12]);
        setPlane(1, matrix[3] - matrix[0], matrix[7] - matrix[4],
                matrix[11] - matrix[8], matrix[15] - matrix[12]);
        setPlane(2, matrix[3] + matrix[1], matrix[7] + matrix[5],
                matrix[11] + matrix[9], matrix[15] + matrix[13]);
        setPlane(3, matrix[3] - matrix[1], matrix[7] - matrix[5],
                matrix[11] - matrix[9], matrix[15] - matrix[13]);
        setPlane(4, matrix[3] + matrix[2], matrix[7] + matrix[6],
                matrix[11] + matrix[10], matrix[15] + matrix[14]);
        setPlane(5, matrix[3] - matrix[2], matrix[7] - matrix[6],
                matrix[11] - matrix[10], matrix[15] - matrix[14]);
    }

    boolean isSphereVisible(float x, float y, float z, float radius) {
        if (radius < 0.0f) {
            throw new IllegalArgumentException("Sphere radius cannot be negative");
        }
        for (int plane = 0; plane < PLANE_COUNT; plane++) {
            int offset = plane * COMPONENTS;
            float distance = planes[offset] * x
                    + planes[offset + 1] * y
                    + planes[offset + 2] * z
                    + planes[offset + 3];
            if (distance < -radius) {
                return false;
            }
        }
        return true;
    }

    private void setPlane(int plane, float a, float b, float c, float d) {
        float length = (float) Math.sqrt(a * a + b * b + c * c);
        int offset = plane * COMPONENTS;
        if (length <= 0.000001f) {
            planes[offset] = 0.0f;
            planes[offset + 1] = 0.0f;
            planes[offset + 2] = 0.0f;
            planes[offset + 3] = Float.POSITIVE_INFINITY;
            return;
        }
        float inverseLength = 1.0f / length;
        planes[offset] = a * inverseLength;
        planes[offset + 1] = b * inverseLength;
        planes[offset + 2] = c * inverseLength;
        planes[offset + 3] = d * inverseLength;
    }
}
