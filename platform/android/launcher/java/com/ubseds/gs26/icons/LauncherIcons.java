package com.ubseds.gs26.icons;

import android.app.Activity;
import android.app.ActivityManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.drawable.AdaptiveIconDrawable;
import android.graphics.drawable.Drawable;
import android.os.Build;

import java.util.ArrayList;
import java.util.List;

/** Package-manager adapter shared by phone and Wear. Only launcher aliases are switched. */
public final class LauncherIcons {
    private LauncherIcons() {}

    private static final String ALIAS_PREFIX = "com.ubseds.gs26.launcher.";
    private static final String RETIRED = "com.ubseds.gs26.retired";

    public static int index(String id) { return LauncherTransition.IDS.indexOf(id); }
    public static String id(int index) {
        return LauncherTransition.valid(index) ? LauncherTransition.IDS.get(index) : null;
    }

    /** The same artwork Android resolves for this alias, including inactive choices. */
    public static int artwork(Context context, String id) {
        if (index(id) < 0) return 0;
        try {
            return context.getPackageManager().getActivityInfo(alias(context.getPackageName(), id),
                    PackageManager.MATCH_DISABLED_COMPONENTS).icon;
        } catch (PackageManager.NameNotFoundException | RuntimeException unavailable) {
            return 0;
        }
    }

    /** Recognizes a retained manifest alias, including choices absent from the current catalog. */
    public static boolean isRetired(Context ctx, String id) {
        if (id == null || !id.matches("[a-z][a-z0-9_]*")) return false;
        try {
            PackageManager manager = ctx.getPackageManager();
            ActivityInfo info = manager.getActivityInfo(alias(ctx.getPackageName(), id),
                    PackageManager.MATCH_DISABLED_COMPONENTS | PackageManager.GET_META_DATA);
            return retired(info);
        } catch (PackageManager.NameNotFoundException | RuntimeException unknown) {
            return false;
        }
    }

    private static ComponentName alias(String packageName, String id) {
        String name = Character.toUpperCase(id.charAt(0)) + id.substring(1);
        return new ComponentName(packageName, ALIAS_PREFIX + name);
    }

    private static boolean retired(ActivityInfo info) {
        return info.targetActivity != null && info.name.startsWith(ALIAS_PREFIX)
                && info.metaData != null && info.metaData.getBoolean(RETIRED);
    }

    public static synchronized int current(Context ctx) {
        try {
            return LauncherTransition.current(new AndroidStore(ctx));
        } catch (RuntimeException unavailable) {
            return -1;
        }
    }

    public static synchronized int apply(Context ctx, int desired) {
        int actual;
        try {
            actual = LauncherTransition.apply(new AndroidStore(ctx), desired);
        } catch (RuntimeException unavailable) {
            return -1;
        }
        if (actual >= 0 && ctx instanceof Activity) describeTask((Activity) ctx, actual);
        return actual;
    }

    /**
     * Recents shows the chosen artwork. The app's task starts at its real activity (see
     * LauncherEntry), so without this it would show the default icon. Pixel's Recents ignores
     * icon resources in a task description, so the artwork is drawn into a bitmap.
     */
    public static void describeTask(Activity activity) {
        describeTask(activity, current(activity));
    }

    @SuppressWarnings("deprecation")
    private static void describeTask(Activity activity, int choice) {
        if (!LauncherTransition.valid(choice)) return;
        int icon = artwork(activity, id(choice));
        if (icon == 0) return;
        activity.runOnUiThread(() -> {
            try {
                Drawable art = activity.getDrawable(icon);
                ActivityManager manager = (ActivityManager) activity.getSystemService(Context.ACTIVITY_SERVICE);
                if (art == null || manager == null) return;
                int size = manager.getLauncherLargeIconSize();
                Bitmap bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
                Canvas canvas = new Canvas(bitmap);
                if (Build.VERSION.SDK_INT >= 26 && art instanceof AdaptiveIconDrawable) {
                    // A full square, unmasked; Recents applies its own shape. The visible part is
                    // 72 of the layers' 108 dp.
                    AdaptiveIconDrawable adaptive = (AdaptiveIconDrawable) art;
                    int bleed = size / 4;
                    for (Drawable layer : new Drawable[] {adaptive.getBackground(), adaptive.getForeground()}) {
                        if (layer == null) continue;
                        layer.setBounds(-bleed, -bleed, size + bleed, size + bleed);
                        layer.draw(canvas);
                    }
                } else {
                    art.setBounds(0, 0, size, size);
                    art.draw(canvas);
                }
                // Pixel's Recents puts a bitmap icon on a plate of the task's primary colour (white if
                // unset). Using the artwork's own background (its corner) makes it look like the launcher icon.
                int background = bitmap.getPixel(0, 0);
                activity.setTaskDescription(background >>> 24 == 0xFF
                        ? new ActivityManager.TaskDescription(null, bitmap, background)
                        : new ActivityManager.TaskDescription(null, bitmap));
            } catch (RuntimeException ignored) {
                // Recents keeps the default icon.
            }
        });
    }

    private static class AndroidStore implements LauncherTransition.Store {
        private final PackageManager manager;
        private final String packageName;
        private final SharedPreferences journal;
        private final ActivityInfo[] entries = new ActivityInfo[LauncherTransition.IDS.size()];

        AndroidStore(Context ctx) {
            manager = ctx.getPackageManager();
            packageName = ctx.getPackageName();
            journal = ctx.getSharedPreferences("launcher_icon_transition", Context.MODE_PRIVATE);
        }

        private ComponentName alias(int index) {
            return LauncherIcons.alias(packageName, LauncherTransition.IDS.get(index));
        }

        private ActivityInfo entry(int index) {
            if (entries[index] == null) {
                try {
                    entries[index] = manager.getActivityInfo(alias(index),
                            PackageManager.MATCH_DISABLED_COMPONENTS | PackageManager.GET_META_DATA);
                } catch (PackageManager.NameNotFoundException absent) {
                    throw new IllegalStateException("Missing launcher component", absent);
                }
            }
            return entries[index];
        }

        public boolean selectable(int index) { return !retired(entry(index)); }

        public boolean enabled(int index) {
            int state = manager.getComponentEnabledSetting(alias(index));
            return state == PackageManager.COMPONENT_ENABLED_STATE_ENABLED
                    || (state == PackageManager.COMPONENT_ENABLED_STATE_DEFAULT && entry(index).enabled);
        }

        public List<String> enabledRetired() {
            List<String> retired = new ArrayList<>();
            Intent launcher = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER).setPackage(packageName);
            for (ResolveInfo resolved : manager.queryIntentActivities(launcher, PackageManager.GET_META_DATA)) {
                ActivityInfo info = resolved.activityInfo;
                if (info != null && packageName.equals(info.packageName) && retired(info)) {
                    retired.add(info.name);
                }
            }
            return retired;
        }

        public int pending() {
            String id = journal.getString("pending_id", null);
            if (id != null) return index(id);
            int legacy = journal.getInt("pending", -1);
            return LauncherCatalog.fromLegacyIndex(legacy);
        }

        public boolean record(int index) {
            SharedPreferences.Editor editor = journal.edit();
            editor.remove("pending");
            if (index < 0) editor.remove("pending_id");
            else editor.putString("pending_id", id(index));
            return editor.commit();
        }

        public boolean atomic() { return Build.VERSION.SDK_INT >= 33; }

        public void change(int desired, List<Integer> indexes, List<String> retired) {
            if (Build.VERSION.SDK_INT >= 33) {
                applyBatch(desired, indexes, retired);
            } else {
                if (indexes.contains(desired)) {
                    manager.setComponentEnabledSetting(alias(desired), state(true), PackageManager.DONT_KILL_APP);
                }
                if (!enabled(desired)) throw new IllegalStateException("Requested launcher is unavailable");
                for (int index : indexes) {
                    if (index != desired) {
                        manager.setComponentEnabledSetting(alias(index), state(false), PackageManager.DONT_KILL_APP);
                    }
                }
                for (String name : retired) {
                    manager.setComponentEnabledSetting(new ComponentName(packageName, name), state(false), PackageManager.DONT_KILL_APP);
                }
            }
        }

        @android.annotation.TargetApi(33)
        private void applyBatch(int desired, List<Integer> indexes, List<String> retired) {
            List<PackageManager.ComponentEnabledSetting> batch = new ArrayList<>();
            for (int index : indexes) {
                batch.add(new PackageManager.ComponentEnabledSetting(alias(index), state(index == desired),
                        PackageManager.DONT_KILL_APP));
            }
            for (String name : retired) {
                batch.add(new PackageManager.ComponentEnabledSetting(new ComponentName(packageName, name), state(false),
                        PackageManager.DONT_KILL_APP));
            }
            manager.setComponentEnabledSettings(batch);
        }

        private int state(boolean active) {
            return active ? PackageManager.COMPONENT_ENABLED_STATE_ENABLED : PackageManager.COMPONENT_ENABLED_STATE_DISABLED;
        }
    }
}
