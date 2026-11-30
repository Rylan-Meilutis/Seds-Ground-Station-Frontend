# Lock-screen live status

While the phone app is connected to a station during an operation it shows
the flight state, the T-clock, whether an abort is active and a few key
readings on the lock screen:

- **iOS 16.2+**: a Live Activity on the lock screen and in the Dynamic Island
  (compact, expanded and minimal).
- **Android 16+**: a Live Update (a promoted ongoing notification: expanded
  at the top of the shade and on the lock screen, with a status-bar chip
  showing the running T-clock, "Abort", a held clock or the state).
- **Android 15 and older**, or with Live Updates turned off for the app: an
  ongoing, silent, low-priority notification with a chronometer for the
  T-clock.

Web and desktop show nothing extra.

## What it shows

| Field | Source |
| --- | --- |
| State | The operator state the dashboard shows (`mission_phase::StateView`, e.g. "In flight · Descent"); "Connected" before the station names one |
| T-clock | The station's launch clock. A running countdown or count-up carries its T-0 on the phone's clock, so it ticks without updates: SwiftUI `Text(timerInterval:countsDown:)` / `Text(_:style: .timer)` on iOS, `setUsesChronometer` (counting down before T-0) on Android. A held clock shows its text |
| Abort | Set while the station reports the flight aborted or a board has an active (not dismissed) abort: "Abort: Flight computer", "+N" for more boards. Red banner / red icon on iOS, red accent and first in the title on Android |
| Link | "reconnecting" while the dashboard's socket is down |
| Readings | The station's `live_summary` in `/api/layout` (at most 4, in order): `{label, unit, decimals, channels:[{data_type, sender_id?, index}]}`. Each shows the newest finite value of its channels with `decimals`, or "--" with no value in the last 2 minutes |

The UI has no built-in readings and names no vehicle channel: a station
without `live_summary` gets state, T-clock and abort only. GroundStation's
shipped layouts name altitude, velocity, ox tank and load cell (flight, HITL)
and ox tank, chamber, load cell and fill (test fire); see GroundStation
`docs/frontend/api.md` and the contract fixture `layout/live-summary`.

## When it runs

Settings → General → **Lock screen status** (phone apps only, saved on the
device, key `gs_live_activity_mode`):

- **During operations** (default): while connected to a station and the phase
  is Fill, Launch, In flight or Landed, the T-clock is running or held, or an
  abort is active.
- **While connected**: whenever the dashboard is connected to a station.
- **Off**.

Under the choices Settings says only what is missing on this device
(`live_activity/settings.rs`, from what the platform bridge reports):

| Device | Note | Choices |
| --- | --- | --- |
| iOS 16.2+, build with the Live Activity, allowed | none | enabled |
| iOS older than 16.2 | "Needs iOS 16.2 or later (this device runs iOS 15.8)." | disabled, Off shown |
| A build without the Live Activity (simulator builds, a build without the profile) | "This build doesn't include the Live Activity." | disabled, Off shown |
| Live Activities turned off for the app | "Live Activities are off for this app. Turn them on in iOS Settings …" | enabled |
| Android, notifications not allowed | "Notifications are off for this app. Allow them in Android Settings …" | enabled (choosing one asks for the permission) |
| Android 15 or older | "Shows as an ongoing notification. Live Updates (the status-bar chip) need Android 16 or later (this device runs Android 14)." | enabled |
| Android 16, Live Updates turned off for the app | "Live Updates are off for this app, so it shows as an ongoing notification. …" | enabled |

While it can't run, the saved choice is kept (for a later build or device)
and Off shows as selected. The iOS version comes from `kern.osproductversion`
and "in this build" from whether `GS26LiveActivityKit` loads; Android reports
`LiveStatusBridge.liveUpdates` (0 before Android 16, 1 turned off,
2 available, from `NotificationManager.canPostPromotedNotifications()`) and
`LiveStatusBridge.osVersion`. The web build has no card; the browser test
`tests/live-status-settings-browser.mjs` stands in a phone with
`window.__gs26LiveStatusCapability` (`{platform, os_version, in_build,
availability, live_updates}` with the native codes).

It ends when the dashboard goes (sign-out, another station, the connect
page), when the operation ends, after 5 minutes without the station, and on
the next app start (left-overs). Demo and replay stations never start it.

## Updates

There is no push server: the station is on a local network and the app keeps
running in the background while connected, so it updates the status itself
(`src/telemetry_dashboard/live_activity`):

- state, clock kind, a T-0 that moved by 1.5 s or more, abort, link: at once
  (at most once a second);
- readings alone: at most every 15 s;
- otherwise every 60 s, which moves the iOS stale date (3 minutes; a stale
  activity is dimmed and says "no update from the app").

If the system refuses (iOS starts a Live Activity only while the app is in
the foreground; Android without notification permission) the app tries again
on the next tick.

## iOS

`liveactivity/apple` (XcodeGen, `project.yml`):

- `GS26LiveActivity` (app extension, iOS 16.2, `com.UBSEDS.GS26.liveactivity`):
  the WidgetKit `ActivityConfiguration` views. No App Group, no shared data.
- `GS26LiveActivityKit` (framework, iOS 15 like the app, ActivityKit weak
  linked): C entry points `gs26_live_activity_state`, `_update(json)` and
  `_end`. ActivityKit is Swift only and the app binary is Rust, so the app
  opens `@executable_path/Frameworks/GS26LiveActivityKit.framework` with
  `dlopen` at run time (`live_activity/native.rs`). A build without it
  finds no framework and shows nothing; nothing else changes.
- `Shared/GS26LiveActivityAttributes.swift`: the one `ActivityAttributes`
  type, compiled into both (ActivityKit matches them by name).

`build.py` (`package_ios_ipa_with_script`, every signed device build) looks
for a profile for `<phone id>.liveactivity`:
`IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION` for store builds;
`IOS_LIVE_ACTIVITY_DEVELOPMENT_MOBILEPROVISION`,
`Groundstation_liveactivity_dev.mobileprovision` or an installed Xcode profile
for development builds. With one it builds the project unsigned
(`xcodegen`, `xcodebuild`), copies the extension to `PlugIns/` and the
framework to `Frameworks/`, gives both the app's version and build, sets
`NSSupportsLiveActivities` in the app's Info.plist, and the signer signs the
extension with its profile (`LIVE_ACTIVITY_PROVISION`). Without one it prints
"Live Activity skipped: …" and the app is built as before. Simulator builds
do not embed it.

Release (TestFlight) wiring, the secret
`IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION_B64` and the owner steps:
`docs/releasing.md`, "The Live Activity in the IPA". The App ID needs no
capability; the profile is an ordinary App Store profile.

The Swift sources cannot be compiled on the Linux CI hosts;
`tests/test_ci_live_activity_store.py` checks the project, plists, entry
points and fields against the Rust and Kotlin sides, and the macOS store
build compiles them.

## Android

`platform/android/kotlin/com/ubseds/gs26/LiveStatusBridge.kt` (JNI from
`live_activity/native.rs`): channel "Live flight status"
(`IMPORTANCE_LOW`, no sound, no vibration, no badge, public on the lock
screen), notification id 2629, `setOngoing(true)`, `setOnlyAlertOnce(true)`,
category status, local only (not bridged to a watch), a tap opens the app.
Without `POST_NOTIFICATIONS` (Android 13+) it asks once, shared with the
recovery search and proximity lock notices, and shows on the next update
once allowed. Android 14 lets the user swipe an ongoing notification away on
an unlocked phone; it stays away until the state, clock kind or abort
changes. Pure logic (texts, chronometer, re-post rule, chip text):
`LiveStatusPolicy.kt`, tested in `platform/android/unit-tests`.

### Live Updates (Android 16, API 36)

On Android 16 and later the same notification asks to be promoted to a
Live Update: the manifest declares `POST_PROMOTED_NOTIFICATIONS`
(install-time), the notification carries
`Notification.EXTRA_REQUEST_PROMOTED_ONGOING` (`"android.requestPromotedOngoing"`;
the compile SDK android-36 has no constant for it yet, android-36.1's
`Notification.Builder.setRequestPromotedOngoing` sets the same extra) and
`setShortCriticalText` for the status-bar chip. It already meets the
promotion rules: ongoing, a content title, `BigTextStyle`, not colorized,
no custom views, not a group summary, a channel above `IMPORTANCE_MIN`.
The system decides; the user can turn Live Updates off for the app
(Settings → Notifications → the app → Live Updates,
`Settings.ACTION_APP_NOTIFICATION_PROMOTION_SETTINGS`), and then the plain
ongoing notification shows as before. It stays silent (the channel is
unchanged, `setOnlyAlertOnce`) and is not re-posted after the user swipes
it away until the situation changes.

The chip (`LiveStatusPolicy.chipText`, at most about 7 characters show):

| Situation | Chip |
| --- | --- |
| Abort active | "Abort" |
| T-clock running | the chronometer itself (`setWhen` + `setUsesChronometer`, counting down before T-0); no chip text |
| Clock held | the held clock, compacted ("T-01:00") |
| Reconnecting | the icon only |
| Otherwise | the state's first part ("In flight" of "In flight · Descent"); a state too long for the chip shows the icon only |
