package org.obsidianchat.app;

import android.app.NativeActivity;
import android.content.Intent;

public final class OnyxMainActivity extends NativeActivity {
    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if (intent != null) {
            setIntent(intent);
        }
    }
}
