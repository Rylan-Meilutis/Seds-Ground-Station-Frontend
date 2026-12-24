# Android and Wear OS launcher icons

Android Settings offers Ground station, Ground station light, Dish and planet, Launch pad, One colour and the original UB SEDS logo. The package manager applies the choice to the launcher. The real app activity continues to open replay files and serve existing explicit links. A fresh installation enables Ground station. Each alternate has a stable component name so an app update can retain the installed choice. The launcher controls when its icon cache refreshes.

The app stays open when the icon changes. Android closes a task that was started through an alias as soon as that alias is disabled, even with `DONT_KILL_APP`. So the aliases are launcher entries only. Each one opens `LauncherEntry` (`platform/android/launcher/java/com/ubseds/gs26/icons/LauncherEntry.java`), which has no window, no task affinity and no Recents entry. It starts the real activity named in its `com.ubseds.gs26.app_activity` meta-data in the app's normal task and closes at once. Disabling an alias then finds nothing of the running app to close. The phone and the watch both work this way, on every Android version. Because the app's task now starts at the real activity, the activity sets the chosen artwork as its Recents icon (`LauncherIcons.describeTask`). `scripts/android_launcher_catalog.py` generates `LauncherEntry` with the aliases.

Before this change the closed activity also ended the process. When the phone activity is destroyed without a configuration change, Tao's Android event loop calls `std::process::exit` (`vendor-tao/src/platform_impl/android/mod.rs`, `EventLoop::run`). The C++ static destructors that `exit` runs destroy a mutex in `libhwui.so` while its `hwuiTask0`/`hwuiTask1` threads still lock it. That prints `FORTIFY: pthread_mutex_lock called on a destroyed mutex` a few times, but the process still exits with status 0. Picking an icon no longer destroys the activity, so this no longer happens there. Removing the task from the shell (`am stack remove`) still shows it.

An update from a build whose aliases opened the real activity directly keeps the installed choice, because the alias names do not change. Home Screen shortcuts point at the alias, so they keep working across the update.

Android 13 and later change the launcher components in one package-manager operation. Android 7 through 12 enable the requested component first. If a change is interrupted, both entries can briefly appear. The next app start or picker read completes the saved change. The picker reports success after reading back exactly one active entry. A failed readback leaves the choice unconfirmed.

Watch Settings opens even before a watch has station data. Under **App icon**, **Follow phone** is the default. Selecting one of the six designs on the watch saves a local override. A phone change still updates the cached phone preference while the override is active. Selecting **Follow phone** again applies the most recently received choice, including when the watch is offline. When a software update retires a previously saved watch or phone choice, the watch uses Ground station. Its package must explicitly identify the alias as retired. Until the first phone choice arrives, the watch keeps its current icon and shows “Waiting for a phone icon.”

Some launchers move an existing home-screen shortcut when the icon changes. Notification taps and WebView recovery open the app's permanent activity, so a notification posted before an icon change still opens the app.

When retiring a choice, keep its original component name in both manifests. Point it at `com.ubseds.gs26.icons.LauncherEntry` like the other aliases (the generator does this), keep its launcher intent filter, set its default artwork to `@mipmap/ic_launcher`, and set `android:enabled="false"`. Inside the alias add `<meta-data android:name="com.ubseds.gs26.retired" android:value="true"/>`. Record the old ID in the shared catalog's `retired` list. This preserves the installed launcher entry across the update until the app next reads its choice. It then restores Ground station or keeps an already selected current choice before disabling the old entry. An unrecognized or inconsistent state stays unconfirmed.

The Android phone publishes its installed choice to the paired Wear OS companion through the Wear Data Layer. Reconnecting the watch or reopening it can pick up the last published choice. Its listener accepts the six known icon names. An offline watch keeps its current icon. If paired sources disagree, the watch keeps its current choice. The phone can change its own launcher icon without a watch.

Opening the Android phone app through any launcher icon checks and finishes an interrupted change, even when Wear services are unavailable. When a watch becomes reachable, the phone publishes the current installed choice again. This also recovers from a previous Data Layer failure while the phone app stays open. A local Wear override continues to take precedence.

The Android build installs the startup hook in both a new and a previously generated phone activity. Rebuilding the patched activity keeps a single hook.

The Wear build reuses the existing Android adaptive and density-specific assets. The default watch icon remains in its own resource folder. System notifications and tiles keep their own artwork. [Android activity aliases](https://developer.android.com/guide/topics/manifest/activity-alias-element), [Android package manager](https://developer.android.com/reference/android/content/pm/PackageManager), [Wear Data Layer events](https://developer.android.com/training/wearables/data/events).

### Android upgrade regression

On an isolated Android 7 emulator, generate the two fixture versions with `python3 tests/android_launcher/upgrade_fixture.py "$fixture_dir"`. Build them with `watch/wear/gradlew -p "$fixture_dir" --offline :app:assemblePriorDebug :app:assembleUpdatedDebug :app:assembleUpdatedDebugAndroidTest`. The fixture packages the production launcher code and an empty activity. It requests no permissions.

Install the prior APK and the updated AndroidTest APK. The runner is `com.ubseds.gs26.upgradefixture.test/com.ubseds.gs26.icons.PhoneUpgradeInstrumentation`. Run it with `am instrument -w -e stage prepare` to select the old icon. Replace the prior APK using `adb install -r` and run the same instrumentation without the `stage` argument. The prior APK has the earlier layout, with the aliases opening the real activity directly; the updated APK has `LauncherEntry`. It checks update recovery, recognition of a retired alias, delivery of a pending notification created before a second icon selection, and that the activity opened from the launcher stays open across two more icon changes. On a fresh copy, repeat the two install steps with stages `keep` and `verify-kept` to check that a still-offered choice survives the same update. Stage `stays-open` runs only the stay-open check. It passes on the updated APK. On Android 16 it fails on the prior APK, where the alias's task is closed; Android 7 did not close it, so there both pass.

The Wear instrumentation also exercises historical watch preferences. Its synthetic retired alias lives in the test APK. The emulator can keep the real activity open while the test fixture removes launcher resolution to check the error display and recover through Settings.

## Updating the Android launcher catalog

The phone picker, both Android launcher packages and the Wear Settings picker use the entries in
`icons/app-icons.json`. Keep each existing `android_legacy_index` on its icon when reordering the
catalog. Those numbers decode interrupted selections saved by older Android versions. New choices
omit that field. Move an ID to `retired` when removing an icon that shipped.

After changing the catalog, run `python3 scripts/android_launcher_catalog.py --write` to refresh
the shared Android Java lookup and both packaged manifests. The normal phone packaging step and
Wear’s Gradle `preBuild` check those outputs. Wear shows the package manager’s own launcher
artwork for each choice. The icon artwork generator and its check are described in `docs/app-icons.md`.
