package com.ubseds.gs26.icons;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ResolveInfo;
import android.os.Bundle;
import java.util.List;

/** Exercises the real package manager on an isolated test installation. Restores its original choice. */
public class LauncherIconInstrumentation extends Instrumentation {
    @Override public void onCreate(Bundle arguments) {
        super.onCreate(arguments);
        start();
    }

    protected void expect(boolean condition, String description) {
        if (!condition) throw new AssertionError(description);
    }

    protected void verifyCompanion(Context ctx, Bundle report) {}

    @Override public void onStart() {
        Context ctx = getTargetContext();
        Bundle report = new Bundle();
        int result = Activity.RESULT_OK;
        int original = LauncherIcons.current(ctx);
        try {
            expect(original >= 0, "Missing initial launcher");
            int count = LauncherCatalog.IDS.size();
            for (int id = 0; id < count; id++) {
                int preview = LauncherIcons.artwork(ctx, LauncherIcons.id(id));
                expect(LauncherIcons.apply(ctx, id) == id, "Package manager rejected " + id);
                expect(LauncherIcons.current(ctx) == id, "Wrong active choice " + id);
                Intent intent = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
                        .setPackage(ctx.getPackageName());
                List<ResolveInfo> resolved = ctx.getPackageManager().queryIntentActivities(intent, 0);
                expect(resolved.size() == 1, "Expected one launcher after choice " + id);
                String name = LauncherIcons.id(id);
                String expected = "com.ubseds.gs26.launcher." + Character.toUpperCase(name.charAt(0)) + name.substring(1);
                expect(expected.equals(resolved.get(0).activityInfo.name), "Launcher resolved to the wrong component");
                String resource = "ic_launcher" + (id == 0 ? "" : "_" + name);
                expect(resource.equals(ctx.getResources().getResourceEntryName(resolved.get(0).activityInfo.icon)),
                        "Launcher returned the wrong artwork");
                expect(preview != 0 && preview == resolved.get(0).activityInfo.icon,
                        "Inactive chooser artwork differs from the installed launcher icon");
            }
            expect(LauncherIcons.apply(ctx, -7) == -1, "Unknown ID accepted");
            expect(LauncherIcons.current(ctx) == count - 1, "Unknown ID changed an active alias");
            verifyCompanion(ctx, report);
            report.putString("launcher_choices", count + " selections, " + (count * 6) + " package-manager assertions, 2 invalid-input checks");
        } catch (Throwable failure) {
            result = Activity.RESULT_CANCELED;
            report.putString("error", failure.toString());
        } finally {
            if (original >= 0 && LauncherIcons.apply(ctx, original) != original) {
                result = Activity.RESULT_CANCELED;
                report.putString("restore", "Could not restore the original choice");
            }
        }
        finish(result, report);
    }
}
