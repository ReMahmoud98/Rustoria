package dev.rustoria.app;

import android.app.Activity;
import android.opengl.GLES20;
import android.opengl.GLSurfaceView;
import android.os.Bundle;
import android.view.Gravity;
import android.widget.FrameLayout;
import android.widget.TextView;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.FloatBuffer;

import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

/**
 * Device-side OpenGL ES 2.0 capability probe.
 * This intentionally renders a single triangle; it is not the game renderer yet.
 */
public final class GlesPreviewActivity extends Activity {
    private GLSurfaceView surface;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        surface = new GLSurfaceView(this);
        surface.setEGLContextClientVersion(2);
        surface.setRenderer(new TriangleRenderer());
        surface.setRenderMode(GLSurfaceView.RENDERMODE_WHEN_DIRTY);

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(0xFF0A0F18);
        root.addView(surface, new FrameLayout.LayoutParams(-1, -1));

        TextView label = new TextView(this);
        label.setText("RUSTORIA · OPENGL ES 2.0\nFirst renderer frame · triangle test");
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

    private static final class TriangleRenderer implements GLSurfaceView.Renderer {
        private static final String VERTEX =
                "attribute vec2 aPosition;\n" +
                "void main(){ gl_Position=vec4(aPosition,0.0,1.0); }";
        private static final String FRAGMENT =
                "precision mediump float;\n" +
                "void main(){ gl_FragColor=vec4(0.29,0.83,0.72,1.0); }";

        private final FloatBuffer vertices;
        private int program;
        private int positionLocation;

        TriangleRenderer() {
            float[] points = {
                    0.0f, 0.62f,
                    -0.58f, -0.48f,
                    0.58f, -0.48f
            };
            vertices = ByteBuffer.allocateDirect(points.length * 4)
                    .order(ByteOrder.nativeOrder()).asFloatBuffer();
            vertices.put(points).position(0);
        }

        @Override
        public void onSurfaceCreated(GL10 gl, EGLConfig config) {
            GLES20.glClearColor(0.04f, 0.06f, 0.10f, 1.0f);
            int vertex = compile(GLES20.GL_VERTEX_SHADER, VERTEX);
            int fragment = compile(GLES20.GL_FRAGMENT_SHADER, FRAGMENT);
            program = GLES20.glCreateProgram();
            GLES20.glAttachShader(program, vertex);
            GLES20.glAttachShader(program, fragment);
            GLES20.glBindAttribLocation(program, 0, "aPosition");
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
        }

        @Override
        public void onSurfaceChanged(GL10 gl, int width, int height) {
            GLES20.glViewport(0, 0, width, height);
        }

        @Override
        public void onDrawFrame(GL10 gl) {
            GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT | GLES20.GL_DEPTH_BUFFER_BIT);
            if (program == 0) return;
            GLES20.glUseProgram(program);
            vertices.position(0);
            GLES20.glEnableVertexAttribArray(positionLocation);
            GLES20.glVertexAttribPointer(positionLocation, 2, GLES20.GL_FLOAT,
                    false, 2 * 4, vertices);
            GLES20.glDrawArrays(GLES20.GL_TRIANGLES, 0, 3);
            GLES20.glDisableVertexAttribArray(positionLocation);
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
