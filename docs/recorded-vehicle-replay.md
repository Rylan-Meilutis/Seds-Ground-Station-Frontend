# Recorded vehicle replay

<a id="the-3d-replay-page"></a>

## The Replay page

Open **Replay** in the sidebar or bookmark `/dashboard?tab=replay` on your
station. The dashboard opens saved links ending in `?tab=vehicle`,
`?tab=3d-replay`, `#vehicle` or `#3d-replay` and updates the address to
`?tab=replay`. A station layout or saved tab selection that uses `vehicle`
also opens Replay.

**Replay** uses the same full-height map as Map, with a playback clock below it.
Both pages show imagery, terrain, buildings, station markers and the flight path
coloured by phase. They share the controls for layers, recovery search, 2D and
3D views, full screen, zoom, recentering and the compass.

- **Chips** in the map's top-left column, never over its controls: the recording to replay
  (and *Live flight* while the station has one), the readouts and the camera.
- **Readouts**: a chip (T-clock · flight state · altitude) that opens into a small card
  with the T-clock, the state, altitude above the pad, speed and vertical speed; tap the
  card to fold it. A readout shows only when the recording has a fix at that time (none
  past the end of the track or across a recorded gap). Units follow the map's distance
  setting (m or ft). Open by default on a desktop, folded on a phone.
- **Camera**: one chip with a menu: *Follow rocket*, *Free camera* (the default) and
  *Show the whole flight*. Dragging the map ends following, as on the Map page.
- **The bar** under the map (inside its card, so full screen keeps it): the T-clock, the
  flight state and the time into the recording; the **timeline** across the whole
  recording; and the controls: back 10 s, back 1 s, play/pause, forward 1 s, forward 10 s,
  the speed (0.25×–16×), the **events** list (jump to T-0 or any event), **Live** (shown
  only while the station has a live flight: follows its newest point; scrub to look back)
  and the tools (⋯).

**The timeline.** Its colours are the station's flight-phase segments (the palette below);
the marks are T-0 and the station's events (`liftoff`, `burnout`, `apogee`, `drogue`,
`main`, `landing`, and any other kind the station sends, such as an abort or an igniter
attempt, shown under its `label` or its kind in words; an abort is red). T-0 is the
station's `t0_ms` when it sends one, else the `liftoff` event; without either the clock
reads the time from the recording's start (`Rec 02:39`). The flight state at the cursor is
the phase segment holding it. Drag anywhere on the timeline to scrub (the cursor, the path,
the rocket and the readouts follow at once); with the timeline focused, arrow keys step
1 s (Shift: 10 s), Home/End go to the ends and Space plays or pauses.

**Data.** A recording: `GET /api/recordings/{id}/replay` (its frozen row boundary and time
span) and `GET /api/recordings/{id}/replay/trajectory?upper_id=N` (the rocket's fixes with
the station's `phases` and `events`; at most 8192 points). Live: `GET /api/flight_phases`,
the same document. The page names nothing itself: phases and events are the station's.
Speed is the fixes' recorded GPS velocity (`velocity_ned`) when present, else the distance
between the two fixes around the cursor over their time.

**Drawing.** `src/telemetry_dashboard/replay/replay_map.js` (`GS26ReplayMap`) runs the clock
and draws through `framePacer` (`station_ui/rendering/three/replay-scene.js`, the 3D map's
display-rate pacer): at most one frame per display refresh, only while playing or after a
scrub or a button, none while the page is hidden. Each frame hands the cursor to both maps
(`window.setGroundMapReplayCursor({at_ms, lat, lon, alt})`,
`static/ground_map/17_replay_cursor.js`; the 3D view takes it through the
`gs26-replay-cursor` event): the path is drawn up to the cursor (appending while playing),
a short segment joins its last fix to the rocket, and the rocket glyph stands at the
position interpolated between the fixes. The track itself reaches the map through
`map_3d::REPLAY_TRACK` (the map then fetches the ground and buildings around it); leaving
the page clears both and the Map page shows the live flight again. Map and Replay
share one map, so split view never pairs them.

**Phones.** The map takes the height; the bar sits under it with 44 px controls (wrapping
on a narrow screen); the floating notices stay above the bar (`--gs26-replay-bar-h`) and
the header's ABORT is untouched.

**Tools (⋯).** Reload the recording list or choose *Open a replay file* to open
a `.gsreplay` bundle or `.seds-replay.json` file in Replay on a local station.
For a recording, the menu also offers *Export portable replay* and signal-loss
prediction at the selected time. The info button explains the page.

`node tests/replay-map.test.mjs` checks the player's model (scrub time to rocket, T-clock,
state and readouts; events; the clock) and `node tests/replay-map-browser.mjs` (after
building the web bundle) the page at 390x844 and 1440x900 against a synthetic station.

## Saved-sample windows

Selecting an active recording freezes its current row boundary; Reload explicitly selects
a new snapshot. The audience programme's recorded-flight scene and the replay tools read
recorded samples through authenticated, read-only APIs:

- `GET /api/recordings/{id}/replay` returns the frozen maximum row ID and recorded
  reception-time range.
- `GET /api/recordings/{id}/replay/window` accepts `upper_id`, `after_id`,
  `start_ms`, `end_ms` and a JSON array in `types`. Windows are limited to 30
  seconds and 32 types, with 512 rows per page. The first page includes the last
  earlier saved value for each requested source/type so recorded latched state
  remains available when seeking.

Rendering uses saved values and saved FC phase only. It never substitutes live
telemetry, current calibration or the current flight phase. The replay timeline uses
saved reception timestamps; source timestamps remain available in API rows and are not
presented as a new monotonic time source.

## Flight scene and camera

The audience programme's recorded-flight scene and the exported players use the bundled Three.js renderer, with a Canvas2D compatibility
preview. It loads a bounded saved GPS trajectory from
`GET /api/recordings/{id}/replay/trajectory?upper_id=N` once per frozen snapshot,
independently of the exact sample windows. The response contains `upper_id`,
`points` (`timestamp_ms`, `latitude`, `longitude`, `altitude_m`, optional
`break_before`), `truncated`, `sampled` and optional `source_sender_id`.
At most 8192 sampled points are accepted. One recorded GPS sender is selected for
the snapshot (RF preferred, FC fallback), and the exact position uses that same
sender. Sources are never stitched together. The exact rocket position and attitude
continue to come only from previous fresh samples at the selected replay time.
A missing current position switches to a clearly labelled reference-attitude mode:
the model stays available at a neutral artwork origin while geographic ground and
trajectory are hidden. The artwork origin is not presented as a measured position.
Missing attitude axes remain explicitly unavailable in the readout.

The first valid saved GPS fix defines the local east/up/north coordinate origin.
It does **not** establish surveyed ground elevation. The curved ground is a
mean-radius Earth reference using the GPS altitude datum, not downloaded terrain
or a claimed measurement of local ground. The scene labels that distinction.
Trajectory segments respect saved `break_before` boundaries; without that metadata,
they do not bridge GPS gaps longer than five seconds. A sampled
trajectory is labelled; it does not replace raw recording data.

Follow (the default) tracks the recorded rocket position; pinching, double-tapping
or scrolling zooms and keeps following. Dragging, twisting, sliding two fingers up or
down, or right-dragging leaves a free view that stays where it was put while the
rocket flies, with the 3D map's gestures (docs/backend-contract.md §12). The follow
button on the scene (the map's locate arrow: filled while following, an outline in
the free view) switches between them, next to zoom buttons and the compass. Flight
path frames the saved trajectory; Reset restores the follow camera. Camera controls
also provide 44px buttons. Focus the scene for arrow-key orbit, W/A/S/D pan, Q/E vertical
movement, F follow and R reset. Camera actions remain available while paused.
No scene feature subscribes to live telemetry or dispatches a hardware command.

`node tests/replay-scene.test.mjs` exercises coordinate and gap handling without a
Rust/UI build. `node tests/replay-scene-browser.mjs` serves the actual renderer and
GLB in an isolated local fixture to exercise high-altitude placement, reference
ground, trajectory, camera controls, reference-attitude mode during missing GPS and narrow layouts.
Set `GS_REPLAY_WEBGL=1` to require an explicit Chrome SwiftShader WebGL run;
otherwise the fixture reports the renderer actually selected by the browser.


## Flight replay

The standalone flight replay plays a flight as flight states rather than positions
over time, with no app or station: the exported offline HTML file and the
offline workspace’s Replay & summary section. It is `GSOfflineReplay.mount`
in `station_ui/rendering/three/offline-replay.js` with `mountFlightScene` in
`replay-scene.js`. In the app, the Replay tab shows recordings and the live
flight on the map. Nothing here sends a command.

**Flight state.** Phases come from the recorded `FLIGHT_STATE` rows (the `phase`
name, else the number in `values[0]`), with the shared flight-plan vocabulary and
palette:

| FlightState | phase | colour |
|---|---|---|
| Startup, Idle, PreFill/Fill, FillTest, NitrogenFill, NitrousFill, Armed | pad | `#94a3b8` |
| Launch, Ascent (InFlight with no detail) | boost | `#f97316` |
| Coast, Apogee (an apogee marker, `#ffffff`) | coast | `#facc15` |
| Descent | drogue | `#38bdf8` |
| Reefing | main | `#22c55e` |
| Landed, Recovery | landed | `#a78bfa` |
| Aborted | the previous phase | |

Events are the transitions: ignition (into boost), burnout (boost → coast), apogee
(the Apogee row), drogue, main, landing. A flight review (`flight.events`,
`flight.apogee`) or a plan (`events[].t_s` from `created_ms`) only fills an event
the rows lack; with neither, apogee is the highest recorded altitude between
ignition and the drogue. T-0 is the ignition. The T-clock reads `T+ MM:SS`,
`T+ H:MM:SS`, `T+ D:HH:MM:SS`, `T- …` before T-0 and `T --:--` without one.

**The model.** The vehicle is the station geometry (`buildVehicle`); nothing names
a vehicle. On the pad it stands on the pad and rail at the first fix. In boost the
plume's length follows the recorded thrust (a `THRUST` type, else the largest
`KG…` load cell), else the chamber pressure, each against its recorded maximum,
else nominal. Attitude: the recorded FC attitude (`view_config.attitude`) while
free-flying, else the direction of the velocity from the track (a central
difference over ±2.5 s, so a single bad fix does not flip it), else vertical.
At the drogue the airframe parts at `separations[0]` and the drogue opens at its
`recovery` diameter and line length; the main joins it at Reefing. Landed lies on
the ground. The track is coloured by phase and drawn up to the replay time, with
event markers.

**Position.** One GPS sender (the backend trajectory's, else FC, else RF), never
stitched. A fix that exactly repeats the previous one is a held fix and is dropped.
Height is the barometric altitude above the pad when it is recorded (GPS height is
the weakest axis, worst in boost), else the GPS altitude; between fixes the
position is interpolated for display.

**Ground.** The scene loads `terrain.js` (`loadTerrain`; the player script ships
it as a module next to the scene) and places the track, pad, stations, overlays
and the landing point on its `heightAt`; the track is shifted by the terrain
height at the pad. The heightmap comes from `replay_extras.terrain`: a bundle's
`terrain/heightmap.json`, the station's `GET /api/terrain/heightmap` around the
track when the dashboard opens a recording (centred on the first fix, the track
plus 1 km, 2–30 km, as a bundle requests it; `replay_terrain.rs`), or the copy
inside a standalone file. Without one the ground is a curved surface at the pad
altitude with a scale grid, labelled as such; the player never fetches terrain
itself.

**Same ground and buildings as the 3D map.** The scene is its own renderer (the
vehicle, cameras and timeline), but its ground and buildings are the 3D map's:
the same `terrain.js` with the finer grid of the inner quarter
(`replay_extras.terrain_near`, the station's heightmap of that square), the
map's imagery (in the app the 2D map's own tile source, `gs26FetchMapTileBitmap`;
in a standalone file its embedded tiles), the same `buildings.js` with the
station's buildings around the track (`replay_extras.buildings`, `GET
/api/buildings` with appearance: facades, imagery roofs, pitched roofs) and the
map's light (`TERRAIN_LIGHT`) once the terrain is up. Its ground also runs to
the horizon like the map's (the far rings to 300 km with their coarse imagery);
a standalone file embeds the rings' tiles after the grid's, while they fit in
its terrain budget, and draws plain ground where they do not. In the app the
imagery is also sharpest nearest the camera, like the map's (the same
`ImageryClipmap`: four camera-centred levels, 1,024 px each, from the live tile
source); a standalone file draws only the tiles it carries, as before. The note under the scene
gives the terrain, imagery and buildings attribution. The software renderer
(no WebGL) draws no buildings.

**Sensors.** The HUD and the charts bind generically: for each role the recorded
data types are matched by name and the channel by the layout's data-tab channel
names; units come from `channel_formatters[].suffix` or a `(unit)` in the channel
name. A role with no recorded data shows a dash.

| Role | Data types (first present) | Fallback |
|---|---|---|
| Altitude | `BAROMETER_DATA` "Altitude", `ASCENT_STATE`/`DESCENT_STATE` "Altitude" | GPS height above the pad |
| Velocity | `VEHICLE_SPEED`, `ASCENT_STATE`/`DESCENT_STATE` "Velocity" | speed along the track |
| Acceleration | `ACCEL_DATA`, `IMU_DATA` (magnitude of the first three) | — |
| Chamber pressure | `…CHAMBER_PRESSURE`, `DAQ_LOADCELL_CHAMBER` | — |
| Tank pressure | `…TANK_PRESSURE` | — |
| Thrust | `…THRUST…`, the largest `KG…` | — |
| Battery | `BATTERY_VOLTAGE` (FC, PB, RF first) | — |
| GPS fix | `GPS_STATUS` (module state), `GPS_SATELLITE_NUMBER` | — |
| Radio link | `…RSSI…`, `…LINK_QUALITY…`, `…SNR…` | — |

**Time.** Play/pause, the slider, the phase timeline (click a segment or an event
marker), step a frame (the next/previous recorded fix) or an event, jump to
ignition, burnout, apogee, drogue, main or landing, 0.1×–20× speed, optional slow
motion (0.25×) within 1.5 s of an event, and an A/B loop.

**Cameras.** Follow, chase (behind along the path), pad view, ground station (the
station positions from `/api/antenna/status` or a bundle's `derived/stations.json`;
press again for the next), free view and top-down (north up); keys 1–6, `F` toggles
following. All but the free view track the rocket; a pinch, double tap or scroll
zooms and keeps them. A pan, twist, two-finger tilt or right-drag leaves them for the
free view from where the camera is, which stays put through seeks and playback at
any speed so the flight can be watched from the pad, the side or below; the follow
button (bottom right) returns to the camera left. The gestures are the 3D map's
(docs/backend-contract.md §12). Under a
canopy the camera frames the chute too. Far views mark the vehicle with a locator
dot; the model keeps its true size.

**Predicted.** A plan bundle (`manifest.predicted` or `replay.predicted`) shows a
Predicted badge and its label on the scene and in the time readout. Plan overlays
(MapOverlay, the contract's format) are drawn dashed at 55 % with the landing
ellipse on the ground: a plan's own overlay, a recording bundle's
`derived/flight_plans.json`, or the five latest `/api/flight_plans` when connected.
`<gs-vehicle-viewer>` takes the same array in `data-overlays`.

**Test fire.** A `test_fire` replay keeps the motor on the stand with the rocket
apart; the stand plume burns while the recorded thrust (or chamber pressure) is
above 5 % of its maximum and scales with it.

**Performance.** The scene redraws only on change. The software renderer, four or
fewer cores, 2 GB or less memory, or a phone-width screen use the low budget:
pixel ratio 1, fewer segments, no plume glow or flicker.

Tests: `node tests/flight-replay.test.mjs` (timeline from rows, attitude from
velocity, plume scale, chute sizes, time controls, camera modes, overlays,
channel binding, predicted label); `node tests/flight-replay-browser.mjs` plays
the nominal 10k bundle in Chrome (WebGL and Canvas2D), with
`GS_FLIGHT_REPLAY_SCREENSHOTS=DIR` for screenshots. The fixture records no main
deployment (no Reefing row; its flight review has `main: null`), so the main
screenshot uses a copy with one Reefing row added.

## Audience recorded-flight scene

Stream Studio offers a **Recorded flight replay** panel. Its recording list
starts with the station's saved flights (`GET /api/recordings/flights`), newest
first, each with the best data the station has first: the flight computer's SD
card merged with the station's recording once the card's file has been pulled
after landing, else the station's recording; the other sources of the same
flight follow, then every recording. The latest flight's best source is
preselected and **Data:** shows the station's label for the selected source.
**Play replay on stream** puts it on the programme; the panel then shows
**On the stream: REPLAY · <source>**, and the audience scene shows the same
label under **RECORDED FLIGHT · REPLAY**. The station picks and names the
source; the UI only shows it. Playback, pause, seek, quarter-to-four-times speed and looping
are persisted by the server. Rewind pauses at the beginning. Stop restores the
ordinary program layout. Automatic saved-data growth does not invalidate an open scene/rundown draft and cannot be rolled back by saving that draft. Explicit replay controls use a separate authenticated control route. A competing operator's newer revision is preserved;
stale controls require a refresh rather than silently overwriting it.

Selection freezes the recording's row boundary. **Refresh saved snapshot** includes
newly saved rows while preserving the current absolute replay time. It never
reads live telemetry. **Follow newly saved data** optionally persists automatic refreshes, at most once every five seconds for all viewers together. These updates preserve playback position and pause; they never switch into a later flight in the same recording. Saved FC phases trim playback to the latest recorded ascent
through recovery plus five seconds when available. Recordings without flight
phases use their full saved range. Overlapping wall-clock epochs are rejected
rather than combining different flights.

The audience scene displays **RECORDED FLIGHT · REPLAY**, its saved timestamp,
and reference-ground qualification. The trajectory appears progressively up to
that timestamp, never revealing future saved path segments. The geometry is
allocated once per snapshot and clipped by draw range. Follow, path overview,
drag orbit, keyboard pan and touch pinch remain available while paused.

Audience requests use a narrow program media capability, not a login token.
Only the currently selected recording and frozen row boundary are readable;
window sizes remain bounded. Uploaded models receive a separate model-scoped
capability. A disconnected scene freezes and reports its status rather than
switching to current telemetry.

Additional regressions:

- `node tests/saved-replay-player.test.mjs` checks replay timing, source freshness,
  recording changes and bounded retries.
- `node tests/program-recorded-replay-browser.mjs` exercises the real audience
  page and bundled renderer at desktop, 390px and 320px widths.

Linux Chromium WebGL tests cover the actual scene, including a synthetic 9 km
apogee, visible ground and horizon, drag orbit, touch pinch, progressive trajectory,
pause and recording switches. These checks do not replace physical Raspberry Pi,
iOS or Android GPU testing. Ground is an Earth-radius reference, not terrain.

## Portable offline replay and export

In **Data Export**, explicitly select a saved recording first, load its preview,
then select channels and the time window for CSV/Excel/PDF. Valve CSV updates keep
the numeric value and include a readable channel/state label; unknowns remain
unknown. Names/state words come from the station layout at export, not a claim
about historical configuration.

**Export portable replay** saves all saved channels in that recording (up to
200,000 rows and 64 MiB; larger selections fail explicitly without truncation).
Choose standalone HTML to open the saved file directly without a server, app
login, external scripts or a connection. The standalone file also carries the
station's terrain around the track, when the station has it, within 4 MiB: the
heightmap first (`replay_extras.terrain`; without it there is no terrain), then
the imagery tiles the 3D scene paints (`replay_extras.terrain_tiles`,
`{"z/x/y": base64 JPEG}`), nearest the pad first, until the cap. Tiles over the
cap are left out (the scene paints what it has over the terrain) and the export
status says how many were included. The finer near heightmap
(`replay_extras.terrain_near`, about 45 KB) and the station's buildings around
the track (`replay_extras.buildings`, at most 15,000 buildings and 3 MiB; a
larger reply is left out whole) go in beside it. The GroundStation does not produce this
file, so it is not one of the exports a replay bundle reproduces byte for
byte; exported from a replay bundle offline, it takes the bundle's heightmap and
tiles. Choose portable JSON to import through
**Replay → ⋯ → Open a replay file** (the app's replay view) or into the standalone HTML player.
The file carries saved receive/source timestamps, decoded values, schema,
export-time vehicle configuration, layout/units and explicit valve mappings.
It does not replace historical values with live data or recalibration.

The portable player is an illustrative flight-vehicle or test-fire motor-stand
schematic, separate from the station's 3D model renderer. Valve labels update at
each saved sample; missing/stale values remain unknown. Tank progress is shown
only with a configured saved binding and valid min/max. No synthetic pressure,
fill or GPS values are generated. The file stores export-time configuration;
it cannot reconstruct configuration that was never recorded. External/custom
3D model assets are not downloaded into the portable file. No replay control
sends hardware commands.

Tests: `node tests/offline-replay.test.mjs`; real offline Chromium test
`tests/offline-replay-browser.mjs` consumes the actual Rust-produced HTML via
`GS_REPLAY_HTML_PROOF`. It tests offline file import, named valve changes,
configuration/units roundtrip, null data and flight/stand distinction.
