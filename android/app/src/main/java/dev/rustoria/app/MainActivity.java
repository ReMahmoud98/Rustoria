package dev.rustoria.app;

import android.app.Activity;
import android.os.Bundle;
import android.widget.TextView;

public final class MainActivity extends Activity {
    private static native int nativeSmoke();

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        TextView status = new TextView(this);
        status.setTextSize(18.0f);
        status.setPadding(32, 48, 32, 32);

        try {
            System.loadLibrary("rustoria_engine");
            int marker = nativeSmoke();
            if (marker == 0x52535452) {
                status.setText("Rustoria native engine loaded successfully.\nARMv7 JNI smoke test passed.");
            } else {
                status.setText("Native library loaded, but the smoke marker was unexpected: 0x"
                        + Integer.toHexString(marker));
            }
        } catch (LinkageError error) {
            status.setText("Rustoria native load failed:\n" + error);
        }

        setContentView(status);
    }
}
