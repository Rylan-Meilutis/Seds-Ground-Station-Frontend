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
