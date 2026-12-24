package com.ubseds.gs26.icons;

import android.app.Activity;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.os.Bundle;

/**
 * Target of every launcher alias. Android finishes the task an alias started when that alias is
 * disabled, so the aliases only open this activity in its own short-lived task. It starts the
 * real app activity in the app's normal task and closes; changing the icon then leaves the app open.
 */
public final class LauncherEntry extends Activity {
    static final String APP_ACTIVITY = "com.ubseds.gs26.app_activity";

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        try {
            ActivityInfo info = getPackageManager().getActivityInfo(
                    new ComponentName(this, LauncherEntry.class), PackageManager.GET_META_DATA);
            String app = info.metaData == null ? null : info.metaData.getString(APP_ACTIVITY);
            if (app != null) {
                Intent open = Intent.makeMainActivity(new ComponentName(this, app))
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                open.setSourceBounds(getIntent().getSourceBounds());
                startActivity(open);
            }
        } catch (PackageManager.NameNotFoundException | RuntimeException unavailable) {
            // Nothing to open: the package is incomplete. Close rather than show an empty screen.
        }
        finish();
    }
}
