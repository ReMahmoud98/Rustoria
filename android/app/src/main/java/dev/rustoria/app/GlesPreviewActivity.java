package dev.rustoria.app;

import android.app.Activity;
import android.opengl.GLES20;
import android.opengl.GLSurfaceView;
import android.opengl.Matrix;
import android.os.Bundle;
import android.view.Gravity;
import android.view.MotionEvent;
import android.widget.FrameLayout;
import android.widget.TextView;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.FloatBuffer;

import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

/** OpenGL ES 2.0 device probe rendering a touch-rotatable colored cube. */
public final class GlesPreviewActivity extends Activity {
    private GLSurfaceView surface;
    private CubeRenderer renderer;
    private float lastX;
    private float lastY;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        surface = new GLSurfaceView(this);
        surface.setEGLContextClientVersion(2);
        renderer = new CubeRenderer();
        surface.setRenderer(renderer);
        surface.setRenderMode(GLSurfaceView.RENDERMODE_WHEN_DIRTY);
        surface.setOnTouchListener((view, event) -> {
            if (event.getAction() == MotionEvent.ACTION_DOWN) {
                lastX = event.getX();
                lastY = event.getY();
                return true;
            }
            if (event.getAction() == MotionEvent.ACTION_MOVE) {
                float dx = event.getX() - lastX;
                float dy = event.getY() - lastY;
                lastX = event.getX();
                lastY = event.getY();
                renderer.rotate(dx * 0.55f, dy * 0.55f);
                surface.requestRender();
                return true;
            }
            return event.getAction() == MotionEvent.ACTION_UP;
        });

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(0xFF0A0F18);
        root.addView(surface, new FrameLayout.LayoutParams(-1, -1));

        TextView label = new TextView(this);
        label.setText("RUSTORIA · OPENGL ES 2.0\nTouch and drag to rotate the cube");
        label.setTextColor(0xFFEFF5FA);
        label.setTextSize(14);
        label.setGravity(Gravity.CENTER);
        label.setPadding(20, 14, 20, 14);
        FrameLayout.LayoutParams labelParams = new FrameLayout.LayoutParams(
                -1, -2, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        root.addView(label, labelParams);
        setContentView(root);
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (surface != null) surface.onResume();
    }

    @Override
    protected void onPause() {
        if (surface != null) surface.onPause();
        super.onPause();
    }

    private static final class CubeRenderer implements GLSurfaceView.Renderer {
        private static final String VERTEX =
                "attribute vec3 aPosition;\n" +
                "attribute vec3 aColor;\n" +
                "uniform mat4 uMvp;\n" +
                "varying vec3 vColor;\n" +
                "void main(){ gl_Position=uMvp*vec4(aPosition,1.0); vColor=aColor; }";
        private static final String FRAGMENT =
                "precision mediump float;\n" +
                "varying vec3 vColor;\n" +
                "void main(){ gl_FragColor=vec4(vColor,1.0); }";

        // Six faces, two triangles per face. Each vertex stores XYZ + RGB.
        private static final float[] CUBE = {
            // Front
            -1,-1, 1, 0.20f,0.75f,0.64f,  1,-1, 1, 0.20f,0.75f,0.64f,  1, 1, 1, 0.20f,0.75f,0.64f,
            -1,-1, 1, 0.20f,0.75f,0.64f,  1, 1, 1, 0.20f,0.75f,0.64f, -1, 1, 1, 0.20f,0.75f,0.64f,
            // Back
            1,-1,-1, 0.15f,0.48f,0.56f, -1,-1,-1, 0.15f,0.48f,0.56f, -1, 1,-1, 0.15f,0.48f,0.56f,
            1,-1,-1, 0.15f,0.48f,0.56f, -1, 1,-1, 0.15f,0.48f,0.56f, 1, 1,-1, 0.15f,0.48f,0.56f,
            // Left
            -1,-1,-1, 0.25f,0.55f,0.42f, -1,-1, 1, 0.25f,0.55f,0.42f, -1, 1, 1, 0.25f,0.55f,0.42f,
            -1,-1,-1, 0.25f,0.55f,0.42f, -1, 1, 1, 0.25f,0.55f,0.42f, -1, 1,-1, 0.25f,0.55f,0.42f,
            // Right
            1,-1, 1, 0.62f,0.72f,0.30f, 1,-1,-1, 0.62f,0.72f,0.30f, 1, 1,-1, 0.62f,0.72f,0.30f,
            1,-1, 1, 0.62f,0.72f,0.30f, 1, 1,-1, 0.62f,0.72f,0.30f, 1, 1, 1, 0.62f,0.72f,0.30f,
            // Top
            -1, 1, 1, 0.35f,0.68f,0.90f, 1, 1, 1, 0.35f,0.68f,0.90f, 1, 1,-1, 0.35f,0.68f,0.90f,
            -1, 1, 1, 0.35f,0.68f,0.90f, 1, 1,-1, 0.35f,0.68f,0.90f, -1, 1,-1, 0.35f,0.68f,0.90f,
            // Bottom
            -1,-1,-1, 0.58f,0.38f,0.24f, 1,-1,-1, 0.58f,0.38f,0.24f, 1,-1, 1, 0.58f,0.38f,0.24f,
            -1,-1,-1, 0.58f,0.38f,0.24f, 1,-1, 1, 0.58f,0.38f,0.24f, -1,-1, 1, 0.58f,0.38f,0.24f
        };

        private final FloatBuffer vertices;
        private final float[] projection = new float[16];
        private final float[] view = new float[16];
        private final float[] model = new float[16];
        private final float[] viewModel = new float[16];
        private final float[] mvp = new float[16];
        private int program;
        private int positionLocation;
        private int colorLocation;
        private int matrixLocation;
        private volatile float angleX = 24f;
        private volatile float angleY = -32f;

        CubeRenderer() {
            vertices = ByteBuffer.allocateDirect(CUBE.length * 4)
                    .order(ByteOrder.nativeOrder()).asFloatBuffer();
            vertices.put(CUBE).position(0);
        }

        void rotate(float dx, float dy) {
            angleY += dx;
            angleX = Math.max(-85f, Math.min(85f, angleX + dy));
        }

        @Override
        public void onSurfaceCreated(GL10 gl, EGLConfig config) {
            GLES20.glClearColor(0.04f, 0.06f, 0.10f, 1f);
            GLES20.glEnable(GLES20.GL_DEPTH_TEST);
            int vertex = compile(GLES20.GL_VERTEX_SHADER, VERTEX);
            int fragment = compile(GLES20.GL_FRAGMENT_SHADER, FRAGMENT);
            program = GLES20.glCreateProgram();
            GLES20.glAttachShader(program, vertex);
            GLES20.glAttachShader(program, fragment);
            GLES20.glBindAttribLocation(program, 0, "aPosition");
            GLES20.glBindAttribLocation(program, 1, "aColor");
            GLES20.glLinkProgram(program);
            int[] status = new int[1];
            GLES20.glGetProgramiv(program, GLES20.GL_LINK_STATUS, status, 0);
            if (status[0] == 0) {
                String log = GLES20.glGetProgramInfoLog(program);
                GLES20.glDeleteProgram(program);
                program = 0;
                throw new IllegalStateException("GLES2 shader link failed: " + log);
            }
            GLES20.glDeleteShader(vertex);
            GLES20.glDeleteShader(fragment);
            positionLocation = GLES20.glGetAttribLocation(program, "aPosition");
            colorLocation = GLES20.glGetAttribLocation(program, "aColor");
            matrixLocation = GLES20.glGetUniformLocation(program, "uMvp");
        }

        @Override
        public void onSurfaceChanged(GL10 gl, int width, int height) {
            GLES20.glViewport(0, 0, width, height);
            float aspect = width / (float) Math.max(1, height);
            Matrix.perspectiveM(projection, 0, 52f, aspect, 0.1f, 20f);
        }

        @Override
        public void onDrawFrame(GL10 gl) {
            GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT | GLES20.GL_DEPTH_BUFFER_BIT);
            if (program == 0) return;
            Matrix.setLookAtM(view, 0, 0f, 0f, 5.2f, 0f, 0f, 0f, 0f, 1f, 0f);
            Matrix.setIdentityM(model, 0);
            Matrix.rotateM(model, 0, angleX, 1f, 0f, 0f);
            Matrix.rotateM(model, 0, angleY, 0f, 1f, 0f);
            Matrix.multiplyMM(viewModel, 0, view, 0, model, 0);
            Matrix.multiplyMM(mvp, 0, projection, 0, viewModel, 0);

            GLES20.glUseProgram(program);
            GLES20.glUniformMatrix4fv(matrixLocation, 1, false, mvp, 0);
            vertices.position(0);
            GLES20.glEnableVertexAttribArray(positionLocation);
            GLES20.glVertexAttribPointer(positionLocation, 3, GLES20.GL_FLOAT,
                    false, 6 * 4, vertices);
            vertices.position(3);
            GLES20.glEnableVertexAttribArray(colorLocation);
            GLES20.glVertexAttribPointer(colorLocation, 3, GLES20.GL_FLOAT,
                    false, 6 * 4, vertices);
            GLES20.glDrawArrays(GLES20.GL_TRIANGLES, 0, CUBE.length / 6);
            GLES20.glDisableVertexAttribArray(positionLocation);
            GLES20.glDisableVertexAttribArray(colorLocation);
        }

        private static int compile(int type, String source) {
            int shader = GLES20.glCreateShader(type);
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
