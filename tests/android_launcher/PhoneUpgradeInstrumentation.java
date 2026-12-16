package com.ubseds.gs26.icons;

import android.app.Activity;
import android.app.Instrumentation;
import android.app.PendingIntent;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Bundle;
import com.ubseds.gs26.PhoneAppIntent;

/** Run after replacing the fixture APK with the version that retires Former. */
public class PhoneUpgradeInstrumentation extends Instrumentation {
    private String stage;

    @Override public void onCreate(Bundle args) {
        super.onCreate(args);
        stage = args == null ? null : args.getString("stage");
        start();
    }

    private static void check(boolean value, String message) {
        if (!value) throw new AssertionError(message);
    }

    @Override public void onStart() {
        Context ctx = getTargetContext();
        Bundle result = new Bundle();
        int code = Activity.RESULT_OK;
        try {
            if ("keep".equals(stage) || "verify-kept".equals(stage)) {
                if ("keep".equals(stage)) check(LauncherIcons.apply(ctx, 2) == 2, "Could not select Dish");
                check(LauncherIcons.current(ctx) == 2, "Surviving choice was lost");
                result.putString("checks", "Existing Dish selection confirmed");
                finish(code, result);
                return;
            }
            if ("prepare".equals(stage)) {
                PackageManager pm = ctx.getPackageManager();
                pm.setComponentEnabledSetting(new ComponentName(ctx, "com.ubseds.gs26.launcher.Former"),
                        PackageManager.COMPONENT_ENABLED_STATE_ENABLED, PackageManager.DONT_KILL_APP);
                pm.setComponentEnabledSetting(new ComponentName(ctx, "com.ubseds.gs26.launcher.Station"),
                        PackageManager.COMPONENT_ENABLED_STATE_DISABLED, PackageManager.DONT_KILL_APP);
                result.putString("checks", "Prior release selected Former");
                finish(code, result);
                return;
            }
            Intent old = ctx.getPackageManager().getLaunchIntentForPackage(ctx.getPackageName());
            check(old != null && old.getComponent().getClassName().endsWith(".Former"),
                    "Package update lost the prior launcher before the app ran");
            check(LauncherIcons.isRetired(ctx, "former") && !LauncherIcons.isRetired(ctx, "neverknown")
                    && !LauncherIcons.isRetired(ctx, "station"), "Unknown and retired must differ");
            check(LauncherIcons.current(ctx) == 0, "Retired selection did not return to the default");
            check(old.resolveActivityInfo(ctx.getPackageManager(), 0) == null, "Old alias is still enabled");
            check(LauncherIcons.apply(ctx, 2) == 2, "Could not select second launcher");

            Intent before = PhoneAppIntent.open(ctx);
            PendingIntent posted = PendingIntent.getActivity(ctx, 0, before,
                    PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
            Intent aliasBefore = ctx.getPackageManager().getLaunchIntentForPackage(ctx.getPackageName());
            check(LauncherIcons.apply(ctx, 3) == 3, "Could not change launcher after notification");
            check(aliasBefore.resolveActivityInfo(ctx.getPackageManager(), 0) == null,
                    "Original notification implementation would still resolve");
            ActivityMonitor monitor = addMonitor("dev.dioxus.main.MainActivity", null, false);
            try {
                posted.send();
                Activity opened = waitForMonitorWithTimeout(monitor, 10000);
                check(opened != null, "Previously created notification did not open the real activity");
                runOnMainSync(opened::finish);
            } finally {
                removeMonitor(monitor);
            }
            result.putString("checks", "Upgrade, retired and unknown metadata, disabled alias, and pre-switch notification tap passed");
        } catch (Throwable failure) {
            code = Activity.RESULT_CANCELED;
            result.putString("failure", failure.toString());
        }
        finish(code, result);
    }
}
