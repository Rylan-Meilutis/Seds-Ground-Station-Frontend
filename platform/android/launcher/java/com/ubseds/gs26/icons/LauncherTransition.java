package com.ubseds.gs26.icons;

import java.util.ArrayList;
import java.util.List;

/** Reconciles the packaged aliases with the active launcher and interrupted pre-33 switches. */
final class LauncherTransition {
    static final List<String> IDS = LauncherCatalog.IDS;

    interface Store {
        boolean selectable(int index);
        boolean enabled(int index);
        int pending();
        boolean record(int index);
        boolean atomic();
        List<String> enabledRetired();
        void change(int desired, List<Integer> indexes, List<String> retired);
    }

    private LauncherTransition() {}

    static int current(Store store) {
        int pending = store.pending();
        if (valid(pending) && store.selectable(pending)) return apply(store, pending);
        int active = observed(store);
        if (active == MULTIPLE) return -1;
        if (valid(pending) || !store.enabledRetired().isEmpty()) {
            // An old alias stays launchable with the default artwork until this migration runs.
            return apply(store, active < 0 ? 0 : active);
        }
        return active;
    }

    private static final int MULTIPLE = -2;

    private static int observed(Store store) {
        int active = -1;
        for (int i = 0; i < IDS.size(); i++) {
            if (store.selectable(i) && store.enabled(i)) {
                if (active >= 0) return MULTIPLE;
                active = i;
            }
        }
        return active;
    }

    static boolean valid(int index) { return index >= 0 && index < IDS.size(); }

    static int apply(Store store, int desired) {
        if (!valid(desired) || !store.selectable(desired)) return -1;
        List<Integer> changes = new ArrayList<>();
        // Read all components before changing any. An incomplete package must stay usable.
        if (!store.enabled(desired)) changes.add(desired);
        for (int i = 0; i < IDS.size(); i++) {
            if (i != desired && store.selectable(i) && store.enabled(i)) changes.add(i);
        }
        List<String> retired = store.enabledRetired();
        if (!changes.isEmpty() || !retired.isEmpty()) {
            if (!store.atomic() && !store.record(desired)) return -1;
            // Older Android enables the desired entry before disabling any previous entry.
            store.change(desired, changes, retired);
        }
        if (observed(store) != desired || !store.enabledRetired().isEmpty()) return -1;
        if (store.pending() != -1 && !store.record(-1)) return -1;
        return desired;
    }
}
