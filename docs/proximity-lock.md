# Personnel proximity lock (app side)

The station's optional lock that refuses arming and pressurizing while people
are near the pad. The station side (what is refused, stale policy,
override, RRLS, audit, API) is in GroundStation26 `docs/proximity-lock.md`.
This page covers what the app does on each device.

## Privacy model

- The device compares **its own location** with the **pad**: the station's
  saved pad position (`pad` in the status; set in Admin → Station locations).
  The rocket's live or manual position is never the centre. Without a pad it
  cannot tell; the station then only warns (distance can't be checked, so
  devices near the pad are not detected and nothing is refused for
  proximity).
- It sends the station only `participating`, `in_range` (true / false /
  null), an accuracy class (`high`/`medium`/`low`), which reference it used
  (always `pad`), whether it reports in the background, why it does not
  participate (`user`/`permission_denied`/`unsupported`), why it cannot tell
  when `in_range` is null (`cannot_tell`: `no_fix`/`no_reference`/
  `awaiting_permission`), a heartbeat counter and its clock. The report type (`proximity_lock::Report`) has no field that
  could carry a place, and the station refuses any extra field. A test
  serializes a report and checks that no coordinate, distance or bearing
  appears.
- Coordinates handed to the native layers (the reference point for the OS
  geofence, the device's fixes) stay on the device. The native code sends
  nothing; the Rust reporter sends the flag over the existing signed-in
  session.
- The opt-out and the device name are stored on the device only
  (`proximity_lock_prefs_v1`, per station and account); the device id is a
  random `prox-…` (`proximity_device_id_v1`).
- The recovery search (Map tab) is separate and is the only feature that
  sends a location track. It has its own explicit opt-in on each device, for
  one running search, with a visible "Sharing" indicator and "Stop sharing"
  (backend-contract.md, "Recovery search"). The proximity lock never uses
  it, and opting in to one never opts in to the other. While it shares, the
  track keeps recording with the app in the background ("Recovery search in
  the background" below), reusing this page's location permission flow but
  never its participation default.

## Decision on the device

`src/telemetry_dashboard/safety/proximity_lock.rs`:

- distance: spherical haversine (`watch_companion::geodesy::distance_m`, the
  watch compass's, checked against `watch/test-vectors.json`);
- **conservative accuracy**: in range whenever `distance − accuracy ≤ radius`;
  an unknown accuracy counts as 100 m;
- **hysteresis**: once in range, out only when `distance − accuracy > radius +
  exit margin` (both from the station's settings);
- a fix older than 5 minutes, or no reference, reports `in_range: null`
  (the station treats it as unknown) with `cannot_tell` saying which. The
  station names each unknown device with its reason ("no report for over
  60 s", "cannot tell: no pad location set at the station"); the Settings device table shows the station's
  `unknown_reason` as given.
- **a held fix is never stale for standing still**: the 5 minutes are the age
  of the newest fix the operating system delivered, never how long the
  position stayed the same. Every source below refreshes a held fix on a
  timer whether or not the device moves (iOS and the browser every 60 s,
  Android every 10 s), so a device with a working fix that stays put stays
  current. A device is stale ("cannot tell: no recent location fix") only
  when fixes stop arriving (location off, no signal) or the permission is
  lost. Tests: `safety/proximity_lock/tests.rs` (a stationary device
  refreshed for an hour stays in range; one whose fixes stop goes stale just
  after 5 minutes), `tests/test_proximity_fresh_fix.py` (each platform's
  refresh), and on the station a device re-reporting the same flag for 12
  minutes stays current.
- **stale is warn only** (decision 2026-12-08, made the only choice on
  2026-12-24: "a phone that drops should only warn since we do not want to
  block launch for an offline client"; `stale_policy` is always `warn`): an
  unknown device never blocks arming, fill or Launch, and its warning clears
  by itself when it reports again. A station not yet updated (a Pi or RRLS
  with "block" saved) still decodes: the app reads "block" as `warn`. It must not pass
  silently, so a participating device without a current fix for 30 s
  (`OWN_FIX_WARN_AFTER_MS`) shows a warning on its own screen ("this device
  has no current location fix … It only warns about unknown devices and does
  not block: stay clear of the pad until location returns",
  `data-proximity-own-stale`), and the station lists it as unknown with that
  reason in its warning.

The reporter (`proximity_lock_view::ProximityRuntime`, mounted once at the
dashboard's root, outside every view, so antenna aiming, stream mode or a
hidden page never stop it) evaluates every second,
sends on every change and every 15 s (opted-out devices every 5 minutes),
and backs off 5 s after an error.

## Taking part

- When the station opts in, every signed-in device takes part by default.
- Before asking for location the app shows an explanation: what the
  lock does, that only "in range"/"out of range" is sent, and that the user
  can opt out. "Allow location" asks the OS; "Opt out on this device" opts
  out. Until the prompt is answered the device reports "cannot tell".
- The account page (the sidebar's Account, or Settings > Client > Account), "This device" (per user and per device; the lock's
  rules stay in Ground Station > Safety): "Take part on this device", the
  location permission, "Your device reports: in range / out of range / not
  participating / cannot tell (why)", the background note, the device name
  shown to the station (Save name appears once the name is changed; an
  empty name says it needs 1 to 48 characters), and the last report error.
- A denied OS permission counts as opting out, and the UI says so.

## Platforms

| Platform | How | In the background |
| --- | --- | --- |
| iOS | `assets/ProximityShim.m`: its own CLLocationManager (the device uses the newer of its fix and the dashboard's own CoreLocation fix, the one the map draws, under the same 5-minute freshness, so it can tell in the foreground while the shim's background location is off); "When In Use" then "Always" on request; while taking part: standard location updates that continue in the background (`UIBackgroundModes` `location`, `allowsBackgroundLocationUpdates`, no automatic pausing, blue indicator). The distance filter delivers only movement, so a 60 s timer (`kFixRefreshS`, the same as `FOREGROUND_FIX_REFRESH_MS`, 10 s tolerance) lifts the filter until the next update, refreshing a held fix on a phone that stays put; the timer runs only while location does. No significant-change, region, visit or condition monitoring (they relaunch a closed app). Battery: ~100 m accuracy and a 50 m distance filter while more than 1 km outside the lockout radius plus exit margin, ~10 m and 5 m near it. Location runs while taking part even without a pad. | Yes while the app runs (backgrounded, not closed): "Always" or "While Using" (started in the open app). Closing the app stops it; nothing relaunches it. |
| Android | `ProximityBridge`, `ProximityService` (foreground service type `location`, ongoing notification "Proximity lock", `stopWithTask`, `START_NOT_STICKY`): fused location every 10 s, time-based (no minimum distance, so a phone that stays put keeps a current fix), into the same Rust fix the map uses. No geofence. The service runs while taking part even without a pad. Permissions: FINE/COARSE first, then ACCESS_BACKGROUND_LOCATION after an in-app rationale (Android 11+ opens Settings), so the service can still get location when Rust starts it with the app in the background. | Yes while the app runs (the service keeps the process alive). Swiping the app away stops the service; it is never restarted. |
| macOS, Windows, Linux | The desktop location (CoreLocation, Windows location, GeoClue) every 15 s while the app is open. | No: best effort while open. |
| Web | `navigator.geolocation.watchPosition` while the page is open, plus a fresh `getCurrentPosition` every minute (`FOREGROUND_FIX_REFRESH_MS`): a watch reports only movement, so on a browser that stays put the fix aged past 5 minutes and the device reported "cannot tell" (which does not block under the default warn policy) for about a second every 5 minutes, unlocking every proximity-locked command for that second. | No: browsers throttle or stop hidden pages. |
| Watches | Do not take part (they send no proximity report; their own fix is not judged stale while their location runs). | |

When a device stops reporting, the station only warns (it lists the device
by name) and never blocks; the warning goes away when the device reports
again. See the station doc.

### In the background

Background reporting runs **only while the app runs**: in front, or in the
background without having been closed. Once the user closes the app (swipes
it away in the app switcher) it stays closed: nothing relaunches it for
location or anything else.

- What keeps it running in the background: iOS standard location updates
  with `allowsBackgroundLocationUpdates` (blue location indicator, no
  automatic pausing); Android the `ProximityService` foreground service
  (ongoing "Proximity lock" notification). That is as long as each OS allows
  an app to keep running; neither uses audio or VoIP modes to stay alive.
- Only while it serves the lock (`proximity_lock_view::background_want`,
  tested): this device takes part (signed in, not opted out, permission
  granted), the station has the lock on, and the station answered within
  the last 30 minutes (`STATION_SILENT_STOP_MS`; reports cannot reach a
  silent station). Otherwise it is off and iOS suspends the app as usual.
  It also stops when the reporter goes away (sign-out, leaving the
  dashboard) and the first decision of every launch is always applied.
- Never relaunched: no significant-change, region (geofence), visit or
  condition monitoring on iOS; no geofence, boot receiver, alarm, job or
  sticky service on Android; services stop with the task. Builds before
  2026-12 registered iOS significant-change and region monitoring, which iOS
  keeps across launches and which relaunched the app in the background
  whenever the phone moved ("the app keeps opening itself"); every launch
  now cancels those registrations (`ProximityShim.m` `+load`).
- A background launch for something else (the Apple Watch asking for data
  or a settings sync; docs/watch-companion.md, "When the watch wakes the
  phone app") never starts location: it waits until the user opens the
  app.
- Trade-off: a phone whose user closed the app (or that the OS terminated or
  that crashed) stops reporting. iOS and Android do not let an app prevent
  the user from swiping it away. The station then sees the device as
  unknown after its heartbeat timeout, which only warns, and the
  proximity override (all modes) covers a closed or crashed device. Keep the
  app open (it may be in the background) at the pad.
- `tests/test_background_launch_policy.py` checks all of the above
  statically (no relaunch APIs, background modes, Android manifest and
  services).

Play Store and App Store: background location needs the store's declaration
(Google Play's background location form with the rationale; App Store review
notes explaining the "Always" use). The usage strings say the location stays
on the phone.

## UI

- **No permanent badge.** Nothing proximity-related takes vertical space on
  the views (`ProximityBanner` now renders only the location explanation
  while its answer is pending).
- **Nothing is shown until a refused command is tried.** No toast, banner or
  line for a stale or unknown device, someone near the pad, the lock being
  active or overridden, a missing pad or this device's own location problems.
  Gated controls carry only a small lock badge ("Locked", from the station's
  `attempt_message`); trying one shows one short line at that card, the
  station's words ("Refused: proximity lock (rylan's browser within 150 m)"),
  with the station's full reason behind (i). An allowed command never shows
  it. The station broadcasts nothing about the lock either (it refuses only to
  the client that tried); see the station's `docs/proximity-lock.md`.
- **Always allowed** (the station's `NEVER_GATED`, served first in
  `allowed_commands`): Abort, Pause fill, Cancel fill, Dump, NormallyOpen, and
  every manual valve command, opening or closing (Nitrogen, Nitrous, Pilot,
  NitrogenClose, NitrousClose). Manual valve controls are never disabled or
  badged for the lock; the station enforces it.
- **Settings > Ground Station > Safety** holds the lock's status and the
  station's settings (administrators only; other accounts do not see that
  card at all, see "Settings access" in
  [backend-contract.md](backend-contract.md)); this device's choices are in
  **Settings > Client > Account**:
  - **Proximity lock** (`ProximityStatusPanel`, always shown): off / on and
    clear / active with the station's reason / overridden (by whom, why,
    time left) / warning; the pad (its coordinates, or "not set", with "Set in
    Station locations" for administrators and the menu path for everyone
    else); the station's summary; who is in range, unknown or ignored; the
    station's lists ("Refused while active: …", "Always allowed: …");
    "Override proximity lock…" (command permission, confirm dialog), "End
    override now" (command permission), "Ignore this device…" for a stuck or
    crashed device (command permission, confirm dialog) and "Count it again"
    (command permission); the device list
    (administrators remove unknown devices).
  - **This device** (`ProximityUserSettings`, on the account page:
    the sidebar's Account or Settings > Client > Account): see "Taking part".
  - **Proximity lock settings** (`ProximityAdminSettings`): below.
  The former client settings tab "Proximity" is gone. The Actions tab has
  no proximity block. The explanation shown before the location request
  names Settings > Client > Account as the place to opt out.
- **Controls**: the station disables gated controls with the reason (shown
  at the card when someone tries it, with the lock badge before that); the commands it always allows (Abort, Pause
  and Cancel fill and the other safing commands, the exemptions) stay enabled.
- **Generic**: the app holds no command names for the lock; which commands
  are gated, allowed and exemptible come from the station's status
  (`blocked_commands`, `allowed_commands`, `gateable_commands`). A Python test
  (`tests/test_proximity_generic.py`) fails if command names appear in the
  proximity code.
- **Proximity lock settings** (`ProximityAdminSettings`): on/off, radius,
  exit margin, heartbeat timeout, blocked classes, the exemptions (one
  checkbox per command the station lists as gateable), the automatic fill
  pause, and the fixed line that a device that stops reporting only warns
  (`data-proximity-stale-warn-only`; there is no block choice). Saved with a confirm dialog
  listing each change; read-only for non-administrators.
- **Admin → Station locations**: the pad row (typed, or this device's
  location) and the manual rocket position with the rocket mode.
- **About safety**: the station's catalog has a "Personnel proximity lock"
  section with the live state.

## Tests

- Rust: `proximity_lock/tests.rs` (haversine vectors, hysteresis, the
  accuracy rule, the reference choice, participation, the serialized report,
  the one-shot problems and their dedup, settings, override and ignore
  requests, preferences), `proximity_lock_view` (no badge, the Actions
  notice, toasts, the permission explanation, settings rendering, heartbeats),
  `backend_contract_tests` (the station's proximity fixtures),
  `proximity_native` (fence movement tolerance), `background_want` (background
  location only while taking part and the station answers).
- Never relaunched: `tests/test_background_launch_policy.py` (no relaunch
  APIs, background modes, Android services stop with the task) and WatchCore
  `PhoneWakeTests` (when the watch may launch the phone app).
- Kotlin (JVM, offline with the Wear build's cache):
  `watch/wear/gradlew -p platform/android/unit-tests --offline test` runs
  `ProximityPolicyTest` (permission states, the request order,
  user-facing text).
- Python: `tests/test_proximity_lock_platform.py` (manifest, Play Services
  location dependency, iOS usage strings and background mode added once,
  the shim's symbols and that it has no networking).
- Recovery search in the background: Rust `recovery_search` tests (the
  gate, background fixes through the same outbox), `recovery_search_native`
  (the native queue), `recovery_search_view` (the recovery search sheet's note); Kotlin
  `SearchTrackPolicyTest`; Python
  `tests/test_search_track_background_platform.py` (manifests, the services,
  the plists, the shim, that the native code starts only from the gate and
  sends nothing).
- The iOS shim is Objective-C and is not compiled on Linux; there is no Swift
  in the phone app.

## Device test checklist

Station: lock on, radius 150 m, a pad position saved.

1. iOS and Android, fresh install, signed in: the explanation appears; "Allow
   location" shows the OS prompt; the station lists the device as reporting.
2. Walk from 300 m to 100 m from the pad: the station shows "in range"
   within a few seconds; Fill and supply opens are disabled with the device
   name; Abort, vent, dump and supply close stay enabled; a Fill press via
   API answers 409 with the name.
3. Walk back out: "out of range" only beyond 180 m (radius + margin), with no
   flapping at 150–180 m.
4. Settings > Client > Account > This device: turn "Take part" off: the device becomes "not
   participating" at once and the lock clears; on again: it reports again.
5. Deny location in the OS: "not participating (location permission denied)"
   on the station and in the app.
6. Background (Always / Allow all the time): lock the phone, walk into range:
   the station shows "in range" without opening the app. Android shows the
   "Proximity lock" notification while taking part.
7. "While using" only: background the app for several minutes: the station
   shows the device unknown after 60 s; a warning lists it and nothing is
   refused. Open the app again: the warning goes away by itself.
8. Force-quit the app: unknown after 60 s (same as 7).
9. Clear the pad in Station locations: every device shows a one-shot "no pad
   location set … warning only" warning and Fill is allowed (distance can't
   be checked); set it again.
10. Override as an operator with command permission (5 min, reason): a
    one-shot warning and
    Settings > Ground Station > Safety show it; Fill allowed; "End override now" ends it; letting it
    expire restores the lock; the audit lists each step. Ignore one device
    the same way: the others still count.
11. Enter range during a fill: the fill pauses (as Pause fill), a warning and
    notification name the device; it does not resume by itself; Abort, Pause
    and Cancel still work; Fill (resume) is refused until the area is clear.
12. Web: the browser prompt; reporting stops when the tab is hidden for more
    than the timeout.
13. RRLS: a device signed in to the RRLS in range: commands sent from the RRLS
    are refused there (409) before forwarding.

## Recovery search in the background

A recovery search track (Map tab; backend-contract.md, "Recovery search")
keeps recording while the app is in the background, but only for a user who
shares it.

### The gate

`recovery_search::background_recording(mode, supported, permission)` is true
only when all of these hold:

- the device **shares**: the station's search is running and the station
  accepted **this device's own opt-in** ("Share my track for this search…",
  confirmed) for that session (`recovery_search::mode` is `Sharing`). The
  proximity lock's "everyone takes part by default" never applies here;
- the platform can record in the background (iOS, Android, the watches);
- the OS location permission is granted. "While using" is enough, because
  recording always starts from the user's tap in the open app; the app never
  asks for "Always" / "Allow all the time" for the search. A user who never
  allowed location is asked for "while using" from the opt-in tap, through
  the proximity lock's permission flow (`proximity_native::request_permission`).

The runtime (`recovery_search_view`) evaluates the gate every second and
starts or stops the native recorder (`recovery_search_native`). It stops at
once when the user presses Stop sharing (in the app, or in the Android
notification), when the station reports the search stopped, another session,
or the opt-in gone, when the station refuses an upload as not opted in, when
location is no longer allowed, and when the dashboard goes away. A
local-only track ("Draw my track on this map only") never records in the
background.

### One path for every fix

The native recorder keeps every fix in a bounded buffer (iOS: in the shim;
Android: a Rust queue filled over JNI; 20,000 fixes, oldest dropped). The
runtime takes them every second and feeds them through the same thinning,
persisted outbox (`recovery_search_outbox_v1`) and upload as foreground
fixes (`recovery_search::record_fixes`); while the recorder runs, its fixes
replace the dashboard's location so each fix is recorded once with its own
time and accuracy. The upload needs no app in front: the location
background mode (iOS) or the foreground service (Android) keeps the process
and its Rust loop running. If the OS still pauses the loop, fixes wait in the
native buffer; if there is no signal, they wait in the outbox and go when the
station is reachable again. If the OS kills the app, recording stops; fixes
already in the outbox are uploaded when the app runs again (during the
station's late-upload window).

### Platforms

| Platform | How | Visible to the user |
| --- | --- | --- |
| iOS | `assets/SearchTrackShim.m`: its own CLLocationManager, `allowsBackgroundLocationUpdates` while sharing (`UIBackgroundModes` `location`, already declared for the proximity lock), best accuracy, 5 m distance filter, no automatic pausing. Starts only in a process the user opened (never in a background launch by the watch). Stops (and drops its buffer) on stop or when location is turned off; closing the app ends it and nothing relaunches it. | The blue location indicator (`showsBackgroundLocationIndicator = YES`) whenever it records in the background; the app's red "● Sharing" indicator. |
| Android | `SearchTrackBridge`, `SearchTrackService`: a foreground service of type `location` (fused location every 5 s / 5 m) started by Rust from the open app; stops when the user swipes the app away (`stopWithTask`, `onTaskRemoved`) and is never restarted. Manifest: `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_LOCATION`, FINE/COARSE, `POST_NOTIFICATIONS` (asked once on Android 13+ when sharing starts). No `ACCESS_BACKGROUND_LOCATION` is needed or asked for: a location service started while the app is in front keeps "while in use" access. | Ongoing notification "Recovery search: sharing your track" with "Stop sharing". Without the notification permission (Android 13+) the service still runs and shows in the task manager. |
| Apple Watch | Background location updates (`UIBackgroundModes` `location` in the watch app), only while the watch records its shared track (docs/watch-companion.md, "Recovery search"). | The watch's "● SHARING TRACK" page and the system location indicator. |
| Wear OS | `SearchTrackService` (watch app): a foreground service of type `location`, started from the open app while the watch records. | Ongoing "Recovery search" notification with "Stop sharing". |
| macOS, Windows, Linux, web | No background recording: records while the app or page is open (the recovery search sheet says so). | |

Android may refuse to start the service when the app is not in front
(Android 12+), for example after a restart in the background: the app then
records while open and Rust asks again every 30 s. App Store and Play
review: the search uses the existing "location" background mode and the
Play foreground service type `location` declaration (rationale: a recovery
search track the user chose to share, shown while it runs).

### Device test steps

Station: start a recovery search (Map tab). Phones signed in, location
"while using" allowed.

1. **Not opted in** (iOS, Android): with a search running, do not share.
   Background the app for 5 minutes and walk: no blue indicator (iOS), no
   "Recovery search" notification (Android), and the station lists no track
   for the device.
2. **iOS**: tap the map's Recovery search button (or the "Search on" chip),
   "Share my track for this search…", confirm. The sheet says it keeps
   recording in the background. Lock the phone and walk 300 m: the
   blue indicator shows; the station's map draws the track as you walk (no
   app in front). Unlock: the track has no gap.
3. **iOS, no signal**: walk out of coverage with the phone locked, come
   back: the missing part uploads (the sheet's "waiting for signal" count
   falls to 0).
4. **iOS, stop**: the station stops the search with the phone locked: the
   blue indicator goes away within a few seconds of the next status poll.
   Share again and press Stop sharing: the indicator goes at once.
5. **Android**: share and confirm. On Android 13+ allow notifications. The
   "Recovery search: sharing your track" notification appears. Switch to
   another app, lock the screen, walk 300 m: the track appears on the
   station. "Stop sharing" in the notification: the notification goes, the
   station shows the device no longer sharing, the app's recovery search sheet agrees.
6. **Android, end**: share again, stop the search on the station with the
   app in the background: the notification goes after the next status poll.
7. **Android, permissions**: deny notifications on Android 13+: sharing
   still records in the background (the service shows in the task manager).
   Revoke location in Settings while sharing: recording stops; the recovery search sheet
   asks to allow location.
8. **Apple Watch**: share on the watch ("Share watch track…"). Lower the
   wrist and walk for 5 minutes: the watch keeps "fixes waiting" and the
   phone relays them (station map). Stop the search: the watch stops
   location (no location indicator) after its next snapshot.
9. **Wear OS**: share on the watch. The "Recovery search" notification
   appears; let the screen go ambient and walk: the track reaches the
   station through the phone. "Stop sharing" in the notification ends it.
10. **Force quit** (any): recording stops; reopen the app: fixes taken
    before the quit are uploaded.

