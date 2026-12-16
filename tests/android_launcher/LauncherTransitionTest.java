package com.ubseds.gs26.icons;

import java.util.Arrays;
import java.util.List;

public class LauncherTransitionTest {
    private static int checks;
    private static void check(boolean value) {
        if (!value) throw new AssertionError();
        checks++;
    }

    private static class Store implements LauncherTransition.Store {
        final boolean[] active = new boolean[6];
        final boolean atomic;
        int retiredIndex = -1;
        int journal = -1;
        boolean interrupt, journalFails, ignoredUpdate;
        int calls;
        final java.util.List<String> retired = new java.util.ArrayList<>();
        public List<String> enabledRetired() { return new java.util.ArrayList<>(retired); }
        public void change(int desired, List<Integer> changes, List<String> old) {
            change(desired, changes);
            if (!ignoredUpdate) {
                retired.removeAll(old);
                if (retiredIndex >= 0 && !old.isEmpty()) active[retiredIndex] = false;
            }
        }

        Store(int initial, boolean atomic) {
            active[initial] = true;
            this.atomic = atomic;
        }

        public boolean selectable(int i) { return i != retiredIndex; }
        public boolean enabled(int i) { return active[i]; }
        public int pending() { return journal; }
        public boolean record(int index) {
            if (journalFails) return false;
            journal = index;
            return true;
        }
        public boolean atomic() { return atomic; }

        public void change(int desired, List<Integer> changes) {
            calls++;
            if (ignoredUpdate) return;
            for (int index : changes) {
                active[index] = index == desired;
                if (!atomic) {
                    check(active[desired]); // Never leave the app without a launcher.
                    check(journal == desired);
                    if (interrupt) throw new IllegalStateException("Interrupted after first change");
                }
            }
        }
    }

    public static void main(String[] args) {
        check(LauncherTransition.IDS.equals(Arrays.asList("station", "light", "dish", "pad", "mono", "ubseds")));
        for (boolean atomic : new boolean[] {false, true}) {
            for (int initial = 0; initial < 6; initial++) {
                for (int desired = 0; desired < 6; desired++) {
                    Store store = new Store(initial, atomic);
                    check(LauncherTransition.current(store) == initial);
                    check(LauncherTransition.apply(store, desired) == desired);
                    check(LauncherTransition.current(store) == desired);
                    check(store.journal == -1);
                    check(store.calls == (initial == desired ? 0 : 1));
                }
            }
        }
        for (boolean atomic : new boolean[] {false, true}) {
            Store upgrade = new Store(0, atomic);
            upgrade.active[0] = false;
            upgrade.retired.add("com.ubseds.gs26.launcher.Former");
            if (LauncherTransition.current(upgrade) != 0 || !upgrade.active[0] || !upgrade.retired.isEmpty())
                throw new AssertionError("Retired launcher did not recover to Ground station after update");
            Store indexed = new Store(5, atomic);
            indexed.retiredIndex = 5;
            indexed.journal = 5;
            indexed.retired.add("com.ubseds.gs26.launcher.Ubseds"); // Only this fixture retires the sixth choice.
            check(LauncherTransition.apply(indexed, 5) == -1 && indexed.active[5] && indexed.calls == 0);
            check(LauncherTransition.current(indexed) == 0 && indexed.active[0] && !indexed.active[5]);
            check(indexed.journal == -1 && indexed.retired.isEmpty());
            Store unknown = new Store(0, atomic);
            unknown.active[0] = false;
            check(LauncherTransition.current(unknown) == -1 && unknown.calls == 0);
            Store preserved = new Store(3, atomic);
            preserved.retired.add("com.ubseds.gs26.launcher.Former");
            check(LauncherTransition.current(preserved) == 3 && preserved.retired.isEmpty());
        }
        Store old = new Store(2, false);
        old.interrupt = true;
        try {
            LauncherTransition.apply(old, 4);
            throw new AssertionError("Did not interrupt");
        } catch (IllegalStateException expected) {
            check(old.active[2] && old.active[4] && old.journal == 4);
        }
        old.interrupt = false;
        check(LauncherTransition.current(old) == 4);
        check(!old.active[2] && old.journal == -1);
        old.active[0] = true;
        check(LauncherTransition.current(old) == -1);
        check(LauncherTransition.apply(old, 0) == 0);
        old.journalFails = true;
        check(LauncherTransition.apply(old, 1) == -1 && old.active[0] && !old.active[1]);
        Store newer = new Store(5, true);
        newer.ignoredUpdate = true;
        check(LauncherTransition.apply(newer, 0) == -1 && newer.active[5]);
        check(LauncherTransition.apply(newer, -7) == -1 && newer.calls == 1);
        check(LauncherTransition.apply(newer, 6) == -1 && newer.calls == 1);
        System.out.println(checks + " launcher assertions passed");
    }
}
