# Android and Wear OS launcher icons

Android Settings offers Ground station, Ground station light, Dish and planet, Launch pad, One colour and the original UB SEDS logo. The package manager applies the choice to the launcher. The real app activity continues to open replay files and serve existing explicit links. A fresh installation enables Ground station. Each alternate has a stable component name so an app update can retain the installed choice. The launcher controls when its icon cache refreshes.

Android 13 and later change the launcher components in one package-manager operation. Android 7 through 12 enable the requested component first. If a change is interrupted, both entries can briefly appear. The next app start or picker read completes the saved change. The picker reports success after reading back exactly one active entry. A failed readback leaves the choice unconfirmed.

Watch Settings opens even before a watch has station data. Under **App icon**, **Follow phone** is the default. Selecting one of the six designs on the watch saves a local override. A phone change still updates the cached phone preference while the override is active. Selecting **Follow phone** again applies the most recently received choice, including when the watch is offline. When a software update retires a previously saved watch or phone choice, the watch uses Ground station. Its package must explicitly identify the alias as retired. Until the first phone choice arrives, the watch keeps its current icon and shows “Waiting for a phone icon.”

Some launchers move an existing home-screen shortcut when the icon changes. Notification taps and WebView recovery open the app's permanent activity, so a notification posted before an icon change still opens the app.

When retiring a choice, keep its original component name in both manifests. Point it at the normal activity, keep its launcher intent filter, set its default artwork to `@mipmap/ic_launcher`, and set `android:enabled="false"`. Inside the alias add `<meta-data android:name="com.ubseds.gs26.retired" android:value="true"/>`. Record the old ID in the shared catalog's `retired` list. This preserves the installed launcher entry across the update until the app next reads its choice. It then restores Ground station or keeps an already selected current choice before disabling the old entry. An unrecognized or inconsistent state stays unconfirmed.

The Android phone publishes its installed choice to the paired Wear OS companion through the Wear Data Layer. Reconnecting the watch or reopening it can pick up the last published choice. Its listener accepts the six known icon names. An offline watch keeps its current icon. If paired sources disagree, the watch keeps its current choice. The phone can change its own launcher icon without a watch.

Opening the Android phone app through any launcher icon checks and finishes an interrupted change, even when Wear services are unavailable. When a watch becomes reachable, the phone publishes the current installed choice again. This also recovers from a previous Data Layer failure while the phone app stays open. A local Wear override continues to take precedence.

The Android build installs the startup hook in both a new and a previously generated phone activity. Rebuilding the patched activity keeps a single hook.

The Wear build reuses the existing Android adaptive and density-specific assets. The default watch icon remains in its own resource folder. System notifications and tiles keep their own artwork. [Android activity aliases](https://developer.android.com/guide/topics/manifest/activity-alias-element), [Android package manager](https://developer.android.com/reference/android/content/pm/PackageManager), [Wear Data Layer events](https://developer.android.com/training/wearables/data/events).

### Android upgrade regression

On an isolated Android 7 emulator, generate the two fixture versions with `python3 tests/android_launcher/upgrade_fixture.py "$fixture_dir"`. Build them with `watch/wear/gradlew -p "$fixture_dir" --offline :app:assemblePriorDebug :app:assembleUpdatedDebug :app:assembleUpdatedDebugAndroidTest`. The fixture packages the production launcher code and an empty activity. It requests no permissions.

Install the prior APK and the updated AndroidTest APK. The runner is `com.ubseds.gs26.upgradefixture.test/com.ubseds.gs26.icons.PhoneUpgradeInstrumentation`. Run it with `am instrument -w -e stage prepare` to select the old icon. Replace the prior APK using `adb install -r` and run the same instrumentation without the `stage` argument. It checks update recovery, recognition of a retired alias, and delivery of a pending notification created before a second icon selection. On a fresh copy, repeat the two install steps with stages `keep` and `verify-kept` to check that a still-offered choice survives the same update.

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
