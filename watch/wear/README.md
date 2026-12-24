# GS26 Wear OS companion

Wear OS app for the UBSEDS GS phone app. It shows the configured data pages,
an auto-cycle page, a recovery compass over a cached station map and up to two
opt-in action buttons per page. It gets its data from the phone over the Wear
Data Layer (and sends the phone only `hello`, `activity`, `settings` and the
`tiles` report), or, while the phone's data is
not fresh, from the station directly with the scoped watch token the phone
provisioned (stored encrypted with an Android Keystore key). Page actions go
to the station's `POST /api/command` with that token. The protocol and
behaviour are specified in `../../docs/watch-companion.md`.

```
core/   pure Kotlin/JVM: wire models + parsing, geodesy, formatting,
        settings editing, compass, link-state, direct-link route and
        action models (unit tested)
app/    Wear OS app (Compose for Wear OS, minSdk 30)
```

## App icon

Open **Watch settings → App icon** to select one of the six designs or **Follow phone**. A local watch choice survives reconnecting and restarting. Follow phone uses the last icon received from Android while the watch is offline. The picker is available before the station sends any data. Turn the crown or swipe to reach the remaining designs. [Android launcher behavior](../../docs/android-launcher-icons.md).

## Voice chat

The Voice page (and the "GS push to talk" tile, which opens it and joins)
gives push-to-talk on the station's voice chat channel (`../../docs/watch-companion.md`
"Voice"). The watch connects straight to `/api/voice/ws` with its watch
token (granted voice only for accounts with the voice permission) using
`core/VoiceSocket.kt` (a small RFC 6455 client, no extra library) and Opus
from the platform `MediaCodec` (PCM16 when the codec is missing); after two
failed direct attempts it relays through the phone (`/gs26/watch_voice` out,
`/gs26/voice` in). `voice/VoiceEngine.kt` runs the session inside
`voice/VoiceService.kt`, a foreground service of type `microphone`, so voice
continues with the wrist down until Leave. The crown sets the volume on the
voice page. Permissions: `RECORD_AUDIO` (asked on the first Join),
`POST_NOTIFICATIONS` (Android 13+, for the ongoing notification),
`FOREGROUND_SERVICE_MICROPHONE`, `MODIFY_AUDIO_SETTINGS`, `VIBRATE`,
`BLUETOOTH_CONNECT` (headset route). The core logic (push-to-talk, reconnect,
transport, framing, mixing, relay envelopes) is checked against the `voice`
vectors.

## Requirements

* JDK 17 or newer (Gradle 9.9 with the Android Gradle plugin 9.5, whose
  built-in Kotlin replaces the `org.jetbrains.kotlin.android` plugin)
* Android SDK with `platforms;android-37.2` and `build-tools;36.0.0`
  (`ANDROID_HOME` set, or `sdk.dir` in an untracked `local.properties`). The
  app compiles against API 37.2 (Compose UI 1.13 needs at least 37.1; Wear
  Compose 1.7, Lifecycle 2.11 and Core 1.19 need 37) and still targets API 36.

## Build and test

```sh
./gradlew :core:test :app:assembleDebug
./gradlew :app:lintDebug          # optional
```

`:core:test` checks the shared vectors in `../test-vectors.json` (the same file
the Rust and Swift tests use) plus protocol, settings, compass and link-loss
cases. The debug APK is written to `app/build/outputs/apk/debug/app-debug.apk`.

From the frontend root, `python3 build.py --target wearos` (or `wearos_sim`,
optionally `--debug` or `--docker`) runs the same Gradle tasks with the phone's
application id from `Dioxus.toml` and copies the APK to `dist/GS26-WearOS.apk`.
The app has no native code, so one APK covers watches (`arm64-v8a`,
`armeabi-v7a`) and the `x86_64` emulator. Release builds are signed with the
phone app's key (`ANDROID_KEYSTORE_PATH`, `ANDROID_KEY_ALIAS`,
`ANDROID_KEYSTORE_PASSWORD`).

## Install on a watch

1. Enable developer options and ADB debugging (Wi-Fi debugging on most
   watches) on the watch, then pair: `adb pair <ip>:<pair-port>` and
   `adb connect <ip>:<port>`.
2. `adb -s <watch> install -r app/build/outputs/apk/debug/app-debug.apk`
   (or, from the frontend root, `python3 build.py wearos_deploy debug`, which
   builds, picks the watch from `adb devices` and installs it (open GS26 from the app list);
   `wearos_sim_deploy debug` for a running Wear OS emulator)
3. Open the GS app on the paired phone. Until the watch is synced it shows
   one page with what is missing ("Open the GS app on your phone", "Connect
   the phone app to a ground station", "Sign in on your phone", "Waiting for
   the ground station"; `docs/watch-companion.md`, "Before the watch is
   synced"); then its tabs, starting on the Dashboard.

## Data Layer pairing rules

The Data Layer only connects a watch app to a phone app that has the **same
applicationId and the same signing certificate**.

* The applicationId defaults to `com.UBSEDS.GS26` (the `identifier` in
  `Dioxus.toml`). Confirm it against the generated phone project's
  `app/build.gradle.kts` under `target/dx/`
  (`grep -r applicationId $(find target/dx -name build.gradle.kts)` from `ui/`).
  If it differs, build with
  `./gradlew :app:assembleDebug -Pgs26.applicationId=<phone id>` or change
  `gs26.applicationId` in `gradle.properties`.
* Debug builds of both apps on the same machine share
  `~/.android/debug.keystore`, so they match. For release, sign the watch APK
  with the phone app's release key (add a `signingConfigs` block or sign with
  `apksigner`).

Capabilities: the watch advertises `gs26_watch` (`res/values/wear.xml`); it
sends to nodes advertising `gs26_phone`.

## Behaviour notes

* Actions: locked on every launch (core `ActionsLock`, in memory only). The
  lock glyph leads each Actions screen's header row; a tap on it, or on a
  locked button (dimmed, with a lock badge), asks "Unlock actions?". It
  locks again 60 s after the unlock, when the activity stops, or with a tap
  on the glyph; no phone push, settings sync or migration changes it. Abort
  bypasses the lock (never dimmed or asking to unlock; `commandGate` lets it
  through) and keeps its rules (never disabled by the policy, Confirm live
  at once). The buttons fill the screen below the header row (the lock
  glyph, the section title and "n/m", the one page indicator; a round face
  has no room for it beside TimeText, core `headerBesideTime`; core
  `ActionGridLayout`): one two-column grid per face on every screen (2 x 3
  where its rows hold two lines of a name, 2 x 2 on 192 dp; core
  `ActionGridArea`), names wrapped at spaces and shrunk slightly only when
  they still do not fit, a short last screen with fewer, taller rows, an
  odd last button full width (both columns, same row height), and a
  lone Abort as one large full-width button, not the whole screen; text
  sizes in dp, so the system font size moves nothing; nothing overlaps
  (core `ActionsTabLayout`, `ActionsLockTest`); a disabled one is dimmed and
  its tap opens the confirm step with the reason and Confirm disabled.
* Snapshots: DataItem `/gs26/snapshot` (`json`, `seq`). The last one and its
  receive time are kept in SharedPreferences, so the app opens with the last
  data and shows "Phone link lost · last data …" after `link_timeout_s`.
* Settings edits apply at once, show "Syncing with phone…" until a snapshot
  echoes `updated_ms` ≥ the edit, and are sent both as a message on
  `/gs26/watch` and as DataItem `/gs26/watch_settings` (`json` = the same
  `{"v":1,"type":"settings",...}` message, plus `updated_ms`).
* GPS and the rotation-vector sensor run only while the compass page is on
  screen and the app is resumed. Location permission is requested the first
  time the compass page is shown.
* Map background: manifest DataItem `/gs26/map`, one DataItem per tile
  `/gs26/tile/{z}/{x}/{y}` (Asset `tile`). Tiles are copied to
  `filesDir/map_tiles` (capped at the size cap) and reported back with a
  `tiles` message. Missing view tiles also come straight from the station
  (core `TileSource`: the direct link with the watch token, else the
  station the phone's snapshot names, `station.base`, without one, trusting
  its certificate only as the phone does: the pinned leaf SHA-256
  `station.tls_sha256`, else `station.skip_tls`, for that host only, through
  a per-connection pinning TrustManager, core `StationTrust`); with
  nothing cached the map says which path is missing ("No map tiles: phone
  not reachable, station not set up", "station certificate not trusted",
  core `TileSources`), and each fetch logs under the tag `GsPhoneLink`.
  Scrolling lists fill the screen and scroll behind the time and the page
  dots with the ScalingLazyColumn's own edge scaling and fading, inset only
  at rest (`fullScreenListPadding`, core `ListInsets`). The compass map fills
  the round screen; its two buttons sit on the right (orientation above
  locate; without a compass the orientation button is struck through and a
  tap says "No compass · drag to turn"); the target name stands alone (the
  distance moves under it only when the distance line has no room). The
  compass map takes a maps app's gestures (as the phone's maps and the
  Apple Watch): a one-finger drag inside the map pans and stops following,
  a swipe from the left or right edge (20 dp) changes page, rotary input
  (crown or bezel) zooms the map, tiles cached or not (240 px per level, a
  tick at each whole level, core `MapCrown`; it never pages, and the map
  page shows no scroll or position indicator), a double tap zooms in at the finger (the tap for the
  next target waits out the double-tap time), a pinch zooms and a twist
  turns about the fingers' midpoint (a pinch turns only past 25 dp of arc,
  a twist zooms only past a 7% spread), and turning by hand (twist, or
  dragging the orientation button) stops following. The logic is in core
  `MapDrag` (`route`), `MapCrown`, `TwoFingers` and `MapCamera.moveAbout`
  (tests: `MapGestureTest`, the `map_view` vectors); the table is in
  `docs/watch-companion.md` ("Gestures").
