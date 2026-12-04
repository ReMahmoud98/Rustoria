package dev.rustoria.app;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.DocumentsContract;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** Launches the real system folder picker so Android issues the test package's URI grant. */
public final class TestStoragePickerActivity extends Activity {
    private static final int REQUEST_TREE = 73;
    private static volatile CountDownLatch resultLatch = new CountDownLatch(1);
    static volatile Uri selectedTreeUri;
    static volatile Throwable selectionError;

    static void resetResult() {
        selectedTreeUri = null;
        selectionError = null;
        resultLatch = new CountDownLatch(1);
    }

    static boolean awaitResult(long timeoutMillis) throws InterruptedException {
        return resultLatch.await(timeoutMillis, TimeUnit.MILLISECONDS);
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        if (savedInstanceState != null) return;
        Intent picker = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
        picker.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        if (Build.VERSION.SDK_INT >= 26) {
            Uri initialTree = DocumentsContract.buildTreeDocumentUri(
                    TestDocumentsProvider.AUTHORITY, TestDocumentsProvider.ROOT_ID);
            picker.putExtra(DocumentsContract.EXTRA_INITIAL_URI, initialTree);
        }
        startActivityForResult(picker, REQUEST_TREE);
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != REQUEST_TREE) return;
        try {
            if (resultCode != RESULT_OK || data == null || data.getData() == null) {
                throw new IllegalStateException("The system folder picker was cancelled or returned no URI.");
            }
            int grantFlags = data.getFlags() & (Intent.FLAG_GRANT_READ_URI_PERMISSION
                    | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
            if (grantFlags != (Intent.FLAG_GRANT_READ_URI_PERMISSION
                    | Intent.FLAG_GRANT_WRITE_URI_PERMISSION)) {
                throw new SecurityException("The system picker did not return both read and write grants.");
            }
            getContentResolver().takePersistableUriPermission(data.getData(), grantFlags);
            selectedTreeUri = data.getData();
        } catch (Throwable error) {
            selectionError = error;
        } finally {
            resultLatch.countDown();
            finish();
        }
    }
}
