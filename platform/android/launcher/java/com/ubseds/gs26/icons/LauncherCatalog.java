// Generated from icons/app-icons.json by scripts/android_launcher_catalog.py.
package com.ubseds.gs26.icons;

import java.util.Arrays;
import java.util.Collections;
import java.util.List;

public final class LauncherCatalog {
    private LauncherCatalog() {}
    public static final List<String> IDS = Collections.unmodifiableList(Arrays.asList("station", "light", "dish", "pad", "mono", "ubseds"));
    public static final List<String> LABELS = Collections.unmodifiableList(Arrays.asList("Ground station", "Ground station, light", "Dish and planet", "Launch pad", "One colour", "UB SEDS"));
    private static final int[] HISTORICAL_INDICES = {0, 1, 2, 3, 4, 5};

    static int fromLegacyIndex(int value) {
        if (value < 0) return -1;
        for (int index = 0; index < HISTORICAL_INDICES.length; index++) {
            if (HISTORICAL_INDICES[index] == value) return index;
        }
        return -1;
    }
}
