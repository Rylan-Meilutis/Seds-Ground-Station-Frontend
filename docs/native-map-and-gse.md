# Native map and GSE diagnostics

ARM Linux native builds default to the existing 2D raster map renderer because
some Raspberry Pi WebKit installations show a blank WebGL canvas despite
successful tile delivery. Browser builds keep MapLibre. The raster renderer
preserves tiles and position markers but does not offer all WebGL interactions.
Set `GS26_MAP_RENDERER=webgl` to retry WebGL, or `raster` to explicitly select
the compatibility renderer. Native tile fetching has bounded connection and
request timeouts. Validate the rendered map on the target Pi after deployment;
the mocked DOM tests do not exercise its GPU/WebKit stack.

Tabs retain horizontal scrolling but hide the overlapping scrollbar. Network
nodes show last-seen time and elapsed age, including offline known connections.

The GSE action panel shows backend rejection/configuration diagnostics. Configure
the maximum acceptable empty-tank PT offset in GSE settings before automation.
Pressure failure thresholds are nitrogen target +100 psi and nitrous target
+50 psi, constrained by any lower optional hardware ceiling. All interlocks
and sensor freshness prerequisites remain enforced.

## Without map tiles

The map never goes empty for want of tiles. Under the imagery there is
always a plain base (`static/ground_map/16_plain_base.js`): the theme's
background (dark slate, or light grey-blue in a light theme, following
`--gs26-app-background`), a grid every round distance (10 m to 2000 km, or
25 ft to 1000 mi with imperial units; a cell at least 70 px wide) and, bottom
left, a scale bar one cell long with its length ("200 m"). The north
indicator shows whenever the map is turned; north-up, the grid's lines run
north-south. Where the station has no tiles, the device is offline or a tile
is not cached, the rocket, the GroundStation, RRLS and pad, the viewer, the
guide line, the paths and the landing area draw on this base; tiles cover it
where they load. The same base is drawn by the WebGL map (web, iOS, Android,
desktop) and by the raster renderer of ARM Linux builds (an SVG grid under
its tiles, the same scale bar). The "No map tiles from the station" notice
(`map_tab/tiles_notice.rs`) still says why. The watches draw the same idea
on their compass map (docs/watch-companion.md "Map background").
Tests: `tests/map-plain-base.test.cjs`, `tests/map-markers-no-tiles-browser.mjs`.

## No fix is no position

A receiver without a fix, a zeroed struct and a missing JSON number all come
out as exactly (0, 0), so the app treats (0, 0), non-finite and out-of-range
coordinates as no position wherever a position enters: this device's GPS
(CoreLocation, Android location, browser geolocation, GeoClue, Windows), a
manual entry, the rocket's GPS telemetry, the station's GroundStation, RRLS and
pad fixes (`/api/antenna/status`), saved map state and the watches. One rule
per language: `src/geo_position.rs` (`valid_lat_lon`, `valid_position`),
`isUsableLatLng` in `static/ground_map/` and `validLatLon` in
`station_ui/rendering/three/replay-scene.js` (the same rule, checked by
`tests/map-no-fix.test.cjs`), `assets/GS26GeoPosition.h` for the iOS shims,
`GeoPosition.kt` for the Android callbacks, and the watch apps' own helpers.

Without a fix there is no viewer marker, heading, guide line, follow-me
recentre, distance or bearing; without a rocket fix there is no rocket marker,
guide line or distance, and the map's altitude chip reads "Rocket alt No fix"
(never 0.00 ft). With neither, the 2D map centres once on the pad, else the
GroundStation, else the RRLS; the viewer's first real fix still centres on
the viewer. Coordinate text (Data tab, positions, proximity pad, launch site,
flight review, exports) goes through one formatter (`format_lat_lon` and
friends) and reads "No fix" rather than "0.000000, 0.000000".

## No fix, no dot

The viewer's dot, its heading cone, the guide line and the 3D marker show only
a fix of this app session that the location source still holds, so they always
agree with the "User location unavailable" notice (floating over the map,
minimizable to a "No location" chip; docs/ui-text.md "Floating notices") and
the distance chip (all read the same position: `effective_user` in
`map_tab.rs`):

- No previous session's position: the saved map view keeps no viewer position
  (older builds stored `userLat`/`userLon`; the hydrate step removes them), and
  a cached operating-system location measured before the session started is
  dropped: CoreLocation's `location` (handed over on resume, often the first
  delivery after start; `LocationShim.m`) and Android's last-known location
  (`gps_android.rs`), by `gps::fix_of_this_session` (5 s clock slack).
- The source goes away: location denied or restricted (iOS/macOS, also with
  Location Services off), the permission missing or refused (Android), or
  denied in the browser. The native poll (`gps::native_position_update`) then
  clears the position it put there (never a manual one typed since); the 2D
  map drops the dot, its glide and dead reckoning (`clearGroundMapUserFix`);
  the window position the 3D view reads is cleared with it
  (`js_update_markers` on native, the browser watch on the web).
- A held fix stays: standing still sends no new fix, and the last one is kept
  (it never ages out for that). A position briefly unavailable or a timeout
  keeps it too.

Tests: `tests/map-no-fix.test.cjs` (restart with a stored position and no
fix: no dot; fix then lost: no dot), `gps.rs` tests (session rule, native
poll), `js_bridge.rs` (window position cleared), `tests/test_no_fix_no_dot.py`
(every source applies the rule).

## Location modes

On macOS, **Allow location** in the map uses Core Location's foreground
permission prompt. The signed app includes the Location entitlement and
a purpose string. If access was denied, enable the app in System Settings
→ Privacy & Security → Location Services.

The device's own position runs only as hard as the screen needs, switched by
the app's view and by the fixes' own speed, never by polling (the same rule
on every platform: `assets/LocationShim.m`,
`platform/android/.../LocationModePolicy.kt`, WatchCore `LocationMode`, Wear
core `LocationMode.kt`):

| Mode | When | iOS / macOS (`LocationShim.m`) | Android (`LocationShim.kt`) | Watches |
| --- | --- | --- | --- | --- |
| Moving | a location view (Recovery Map, recovery search) is on screen and the fixes say ≥ 0.8 m/s, until they have said < 0.4 m/s for 20 s | every fix (`kCLDistanceFilterNone`), best accuracy, `otherNavigation`: about one a second | GPS and network every 1 s | Apple Watch: every fix, best accuracy, `fitness`; Wear OS: fused high accuracy every 1 s |
| Still | a location view is on screen, not moving | ten-metre accuracy, 5 m filter (walking again wakes it), and one fresh fix every 10 s | GPS and network every 5 s | Apple Watch: 5 m filter; Wear OS: balanced power every 5 s |
| Hidden | no location view on screen (also with the app in the background; never turned off) | ten-metre accuracy, 5 m filter, and one fresh fix every 10 s: whichever comes first; no heading | network provider only (Wi-Fi and cell, balanced power, no GPS stream) with a 5 m minimum distance, and one single fix (`getCurrentLocation`, `requestSingleUpdate` before Android 11) 10 s after the last fix: whichever comes first; no heading sensor | off (the watch location runs only on the compass page or while recording a search track; no hidden mode) |

Hidden and still keep a held fix no older than 10 s or 5 m without a
continuous high-accuracy stream. The 10 s refresh is one fix: on iOS the
`kFixRefreshS` timer (1 s tolerance) lifts the distance filter and the next
fix puts it back; on Android a single request that ends with its fix (any fix,
from the stream or the refresh, pushes the next refresh 10 s out). The
accuracy is the cheapest that makes a 5 m filter mean anything: iOS
`kCLLocationAccuracyNearestTenMeters` (Wi-Fi, cell and GPS only as needed;
hundred-metre fixes jitter by more than 5 m and would trip the filter on
noise, while best accuracy keeps GPS on); Android's network provider is its
balanced-power source (`PRIORITY_BALANCED_POWER_ACCURACY` under Google Play
services, typically tens of metres from Wi-Fi), so the GPS stays off while
hidden. A phone without a network provider takes the 10 s single fix from
GPS and has no stream between refreshes. The proximity lock's own location
(`docs/proximity-lock.md`) is separate and keeps its own cadence.

Rust tells the native side which view is on screen (`gps::use_location_view`,
mounted by the map tab, which also holds the recovery search sheet; `gs26_location_set_view_active`
on iOS/macOS, `LocationShim.setViewActive` on Android). Until it does, a
view counts as on screen. A fix without a speed keeps the mode. Recovery
power and a shared search track keep the watches at their fine settings.
The heading runs only while a view is on screen: iOS/macOS a 1° heading
filter, Android the rotation-vector sensor, the Apple Watch a 1° filter
(Wear OS registers its sensor only on the compass page). Every native
heading is true north: Android adds the declination at the latest fix
(`GeomagneticField`, as Wear OS does) to the rotation-vector heading, which
is magnetic; iOS/macOS use CoreLocation's `trueHeading`, or before it has
one the magnetic heading plus the last declination it showed; the Apple
Watch likewise. The hidden mode
still refreshes the position every minute: the station link and the
proximity lock's foreground fallback read it.

Every fix keeps its speed and course where the system gives them, for the
map's smoothing: `gps::latest_device_motion()` (`DeviceMotion { speed_mps,
course_deg, accuracy_m, at_ms }`, `None` fields where unknown); iOS
`gs26_last_speed_mps` / `gs26_last_course_deg` (NaN when CoreLocation's
speed, course or their accuracy is negative); Android
`LocationShim.nativeOnLocationMotion(speedMps, courseDeg, fixTimeMs)` (NaN
without `hasSpeed` / `hasBearing`), sent just before each
`nativeOnLocationUpdate`. On iOS and Android the map tab publishes each
new native fix as `window.__gs26_device_fix` (`latitude`, `longitude`,
`accuracy_m`, `speed_mps`, `course_deg`, `at`; `null` where unknown), the
same object the browser writes, with exactly the coordinates the map draws.
The web map reads `GeolocationPosition.coords`
(`speed`, `heading`, `accuracy`) and `timestamp`; the Apple Watch
`CLLocation` (`speed`, `course`, their accuracies) and Wear OS `Location`
(`speed`, `bearing`).

Tests: `tests/test_location_modes.py` (every shim's switch, the same
thresholds everywhere), Android `LocationModePolicyTest`, Wear core
`LocationModeTest`, WatchCore `LocationModeTests` (Mac).
