# GS26 Apple Watch companion

watchOS 10+ companion for the GS26 phone app. A few horizontal tabs that
scroll or page vertically: a dashboard (state, T-clock, link, alerts,
highlighted data and actions), the data cards, an Actions tab with every
watch action the station offers (one two-column grid on every screen:
2 x 3 on 41-49 mm, 2 x 2 on 40 mm, the full width from under the time to
the page dots; the lock glyph and section title beside the time; one page
indicator, the system's dots; each button the whole name,
wrapped at spaces; a short last screen with fewer, taller rows; an odd
last button full width (both columns, same row height); a lone
Abort one large button; each with a Confirm/Cancel step that shows
the command; the actions but Abort are locked on every launch: the lock
glyph at the start of each screen's header asks "Unlock actions?", and
they lock again after 60 s or in the background; Abort bypasses the lock), an
auto-cycle page, a recovery compass over a cached station map (tiles sent
by the phone with `transferFile`, or fetched from the station: with the
watch token, or without one at the station the phone's snapshot names,
trusting its certificate only as the phone does: the pinned leaf SHA-256
`station.tls_sha256`, else the phone's skip-TLS for that host only;
"No map tiles: phone not reachable, station not set up" names a missing
path; the map fills the screen edge to edge, both buttons on the right
(orientation above locate; without a compass the orientation button is
struck through and a tap says "No compass · drag to turn"), the target
name alone (the distance moves under it only when the distance line has
no room); as in a maps app: drag inside the map to pan, double tap to
zoom in at the finger (locate returns to the fitted zoom), a swipe from
within 20 pt of the left or right edge (or the page dots) changes page,
the Digital Crown zooms the map, one detent per level, tiles cached or
not (WatchCore `MapCrown`; it never pages, and the map page shows no
scroll bar or crown indicator), and turning
the map by hand with the orientation button stops following, while its
tap keeps it) and voice. The dashboard, cards and tabs can be rearranged on
the watch (touch and hold, drag), and the watch settings edited. Data comes from the
phone, or from the station directly (URLSession, scoped watch token in the
keychain) while the phone app is suspended. Protocol and behaviour:
`docs/watch-companion.md`.

```
watch/apple/
├── project.yml          XcodeGen spec (watchOS app target + scheme)
├── GS26Watch/           SwiftUI app sources + Info.plist
└── WatchCore/           Swift package: wire models, geodesy, settings,
                         compass/link/clock logic, direct-link route and
                         action logic, XCTests (Foundation only)
```

## Voice chat

The Voice page (and the "Push to talk" complication / Smart Stack widget,
target `GS26WatchWidgets`, which opens `gs26://voice`) joins the station's
voice chat channel; protocol in `docs/watch-companion.md` "Voice".

* `GS26Watch/VoiceSession.swift`: a CallKit outgoing call ("GS voice chat")
  keeps audio, the microphone and the socket alive with the wrist down
  (watchOS 9+; `UIBackgroundModes` `audio` + `voip`). Transport is
  `URLSessionWebSocketTask` to `/api/voice/ws` with the watch token, or the
  phone relay when the station cannot be reached directly. Opus through
  `AVAudioConverter` (16 kHz mono, 20 ms packets), PCM16 if the watch has no
  Opus encoder. Playback mixes speakers with WatchCore `VoiceMixer`.
* `GS26Watch/VoicePage.swift`: push-to-talk button (hold or tap-to-toggle,
  from the phone's watch settings), talkers, Join/Leave, Digital Crown
  volume.
* Logic shared with Wear OS (state machine, backoff, framing, mixer) is in
  `WatchCore/Sources/WatchCore/Voice.swift`, tested against the `voice`
  vectors (`swift test`).

Signing: the widget extension has its own bundle id
(`com.UBSEDS.GS26.watchkitapp.widgets`). It is optional: `build.py` keeps it
on a device only when a profile for that id exists and otherwise installs
the watch app without it (see `docs/watch-companion.md`, "Optional: the
push-to-talk complication"); simulators always include it.
The `voip` background mode is reviewed by App Store review; voice here is a
real two-way call, which is what it requires. Things to check on a device:
CallKit on the watch, whether watchOS offers the Opus encoder at 16 kHz in
`AVAudioConverter` (otherwise it falls back to PCM16, 256 kbit/s), and which
route (watch speaker vs. AirPods) the system picks: watchOS routes calls
itself, so the "speaker"/"bluetooth" route setting is best effort.

## Build (macOS)

1. Install Xcode 15 or newer (16 recommended) from the App Store, open it
   once and install the watchOS platform when asked
   (Xcode › Settings › Platforms).
2. Install XcodeGen: `brew install xcodegen`
3. Generate the project:
   ```sh
   cd watch/apple
   xcodegen generate
   open GS26Watch.xcodeproj
   ```
4. Select the `GS26Watch` target › Signing & Capabilities › choose your
   Team (or set `DEVELOPMENT_TEAM` in `project.yml` and regenerate). It must
   be the same team that signs the iOS app.
5. Pick the `GS26Watch` scheme and your paired Apple Watch (or a watchOS
   simulator) as the destination, then Run. A real watch needs Developer
   Mode enabled on both the iPhone and the watch.

The app icon is `GS26Watch/Assets.xcassets/AppIcon.appiconset`: one
1024x1024 opaque PNG (watchOS 9+ single-size icon) made from the iOS icon by
`python3 scripts/generate_watch_icons.py`, which also writes the Wear OS
launcher foregrounds. Rerun it after changing `assets/icon_1024x1024.png`.

## Debug launch hook

DEBUG builds read two launch environment variables, so a simulator audit
can open any tab, and any screen of the Actions tab, without tapping
(`GS26Watch/DebugLaunch.swift`; Xcode 27 on the Mac has no Simulator.app).
Release builds compile neither the reads nor the hook.

* `GS26_DEBUG_TAB`: `dashboard`, `data`, `settings`, `search`, a page id
  (`actions`, `compass`, ...) or a page kind (`actions`, `compass` or `map`,
  `voice`, `cycle`). Opened once, as soon as that tab exists (page tabs arrive
  with the phone's first snapshot); RootView.
* `GS26_DEBUG_SUB`: the Actions tab's screen to open first, 0-based;
  ActionsPage.

With `simctl`, prefix them with `SIMCTL_CHILD_`:

```sh
# Actions tab, fifth screen (0-based 4)
SIMCTL_CHILD_GS26_DEBUG_TAB=actions SIMCTL_CHILD_GS26_DEBUG_SUB=4 \
  xcrun simctl launch --terminate-running-process booted com.UBSEDS.GS26.watchkitapp
xcrun simctl io booted screenshot actions-4.png
# Settings, then the map
SIMCTL_CHILD_GS26_DEBUG_TAB=settings \
  xcrun simctl launch --terminate-running-process booted com.UBSEDS.GS26.watchkitapp
SIMCTL_CHILD_GS26_DEBUG_TAB=map \
  xcrun simctl launch --terminate-running-process booted com.UBSEDS.GS26.watchkitapp
```

In Xcode: Product › Scheme › Edit Scheme › Run › Arguments › Environment
Variables.

The map's tile path is logged to Console (subsystem
`com.ubseds.gs26.watch`, category `tiles`; with simctl:
`xcrun simctl spawn booted log stream --level info --predicate
'subsystem == "com.ubseds.gs26.watch" AND category == "tiles"'`):
WatchConnectivity activation, manifest and tile files from the phone,
provisioning, the tile source and its certificate trust (pinned / skipped
for this host / system), refused certificates, skipped fetches and each
station request with its answer (docs/watch-companion.md "Tile paths",
"Station trust").

Lists use the whole screen: they scroll behind the time and the page dots
with the system scroll edge effect (watchOS 26 `scrollEdgeEffectStyle`),
inset only at rest (`fullScreenList`, WatchCore `ListInsets`;
docs/watch-companion.md "Scrolling lists").

## Tests

The core logic is a plain Swift package and runs on macOS or Linux:

```sh
swift test --package-path watch/apple/WatchCore
```

The tests read `watch/test-vectors.json` (the same vectors as the Rust test
`shared_test_vectors_match` and the Wear OS tests) and also cover near-pole
and short distances, staleness, link loss, settings editing, decoding the
documented example snapshot and unknown page kinds. In Xcode, open
`WatchCore/Package.swift` directly to run them with ⌘U.

## Companion relationship

* The iOS app's bundle id is `com.UBSEDS.GS26`. The watch app's
  `Info.plist` sets `WKCompanionAppBundleIdentifier` to exactly that, and its
  own bundle id is `com.UBSEDS.GS26.watchkitapp`. Both apps must be signed by
  the same team or WatchConnectivity will not pair them.
* **Development:** `python3 build.py watchos_deploy` dev-signs the phone
  app with the watch app embedded, installs it on the iPhone and the watch
  app on the paired watch (`watchos_sim_deploy` for simulators; see
  `docs/watch-companion.md`, "Deploy to a watch for testing"). Or install
  the phone app with `python3 build.py ios_deploy` and the watch app from
  Xcode directly onto the paired watch (step 5 above). If the watch keeps showing
  "Open the GS app on your phone" while the phone app is open, check that
  both are signed by the same team, and look at Settings › Maintenance ›
  "Watch link" on the phone: the bits must include `activated`, `paired` and
  `app installed` (`WCSession.isWatchAppInstalled` is evaluated by the
  phone).
* **Builds with the phone app:** `python3 build.py --target watchos`
  (device, `arm64_32` + `arm64`), `--target watchos_sim` (Apple silicon
  simulator) or `--target watchos_sim_intel` build the iOS app, generate this
  project with XcodeGen, build the watch app and embed it as
  `GS26.app/Watch/GS26Watch.app`. `--dry-run` prints the commands.
* **Distribution:** a signed `watchos` build signs the embedded watch app
  first, with the profile in `IOS_WATCH_DISTRIBUTION_MOBILEPROVISION` (bundle
  id `com.UBSEDS.GS26.watchkitapp`, same team), then the iOS app.
  `--no-sign` leaves both unsigned. `--target watchos --final` is the
  TestFlight build with the watch app inside (needs that profile); the
  embedded copies get the phone app's version and build. See
  `docs/releasing.md` → "The Apple Watch app in the IPA".
* The phone side (`assets/WatchBridge.m`) needs `WatchConnectivity.framework`
  linked; `build.rs` already does that for iOS builds.

## What the watch sends

Only three messages, as JSON strings under the key `gs26_watch`:

| Message | When | Transport |
| --- | --- | --- |
| `{"v":1,"type":"hello"}` | session activated, phone became reachable | `sendMessage` (dropped if unreachable) |
| `{"v":1,"type":"activity","foreground":…,"page":…}` | scene phase change, page change, every 15 s while the link is kept up (on screen, also wrist down; in the background during a voice call or a shared search track) | `sendMessage` (dropped if unreachable) |
| `{"v":1,"type":"settings","settings":{…}}` | each settings edit | `sendMessage` when reachable, otherwise `transferUserInfo` (older queued settings are cancelled) |

`sendMessage` is called without a reply handler, so the phone delegate must
implement `session:didReceiveMessage:` (and `session:didReceiveUserInfo:` for
queued settings). The watch receives snapshots under the key `gs26` from both
`updateApplicationContext` and `sendMessage`, stores the last one with its
receive time, and keeps showing it (with "Phone link lost · last data …")
when updates stop for `link_timeout_s`.

## Battery

* Location and heading run only while the compass page is visible and the
  app is active; they stop when you swipe away or lower your wrist.
* Map tiles arrive in the background as queued file transfers and stay in
  Application Support/map_tiles (capped at the "Map background" size cap,
  1–5 MB); the watch fetches missing view tiles from the station itself
  only while the compass is on screen and the app is in front.
* `power = recovery`: `kCLLocationAccuracyBest`, 2 m distance filter.
  Otherwise `kCLLocationAccuracyNearestTenMeters`, 5 m filter.
  Heading filter 2°.
* Clocks and ages tick locally once per second; the phone sets the snapshot
  rate from the watch's `activity` messages.
