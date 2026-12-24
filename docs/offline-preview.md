<a id="demo-mode-and-replay-files-the-live-dashboard-on-a-local-station"></a>

# Demo mode and replay files

**Explore offline** opens the dashboard with a local demo station. On the web,
opening `/preview` directly starts the demo. Its bar controls the demo clock
and includes **Open replay file**.

**Open replay file** opens a saved recording in the read-only Replay workspace.
The player starts paused at the first saved instant. It reads the selected file
directly. Opening a file from the demo closes the demo dashboard. **Close replay**
returns to the demo or to the screen from which the file was opened.
[Replay workspace](replay-workspace.md).

## Opening a replay file

The connection page and the connection-failure card carry **Open replay
file** (a file input: the system document picker on iOS and Android, the
file dialog on desktops, the browser's picker on the web). On the connection
page it is one of the bottom-row buttons, beside **Explore offline**, with no
description above the station form, so the form and its TLS option fit a
phone screen; the failure card adds "or drop a .gsreplay file here" on
desktops and browsers. On both, the whole screen takes a dropped file. It needs no station address, sign-in or stored setting, so it
works on a device that has never been connected.

Connection screens and operating-system file associations pass the file to
`src/opened_file.rs`. On the preview route, `offline_preview::starting_session`
recognises a bundle or portable JSON. The file branch opens the Replay
workspace. A file over 192 MiB is refused before it is read. If opening fails,
**No replay open** shows the reason and offers another file.

Recent replays (desktop only): a replay opened from a path on Linux, macOS
or Windows (picked, dropped, double-clicked or named on the command line) is
remembered by name and path, newest first, at most five, in
`<data dir>/gs26/recent_replays.json` (`src/recent_replays.rs`). The
connection page lists those whose file still exists; one click opens it
again. Phones hand over copies or security-scoped URLs that do not outlive
the session and the browser never sees a path, so neither lists recent
files.

A connected dashboard can also open a file explicitly through **Replay → Open
file**. The panes read that file independently of the connected station.
[Operating-system file associations](replay-bundle.md#opening-files-from-other-apps).

## How it works

The dashboard selects its transport when its connection starts
(`src/telemetry_dashboard/transport/station_link.rs`). The table covers the
connected dashboard and demo. A file supplies its data directly to Replay.

| Selection | HTTP | Live frames | Commands and writes |
| --- | --- | --- | --- |
| Remote (default) | `{base}/api/...` over reqwest / fetch | `/ws` WebSocket | sent to the station |
| Local (demo dashboard) | answered by `LocalStation::request` | `LocalStation::frames`, fed to the same message handlers | answered by the local station; nothing is sent |

- Every HTTP helper asks `station_link` before it builds a request (auth,
  `saved_json`, settings writes, downloads, commands, mode transport,
  firmware, plumbing, GSE configuration, SD download, the `/api/recent`
  seed). The WebSocket supervisor asks once per connection.
- While a local station is selected the base URL is
  `local-station://this-device`, which no HTTP client or WebSocket can
  reach: a call site that missed the local answer fails instead of sending.
- `LocalStation` (`local_station/station.rs`) serves a session as a station:
  - a bundle entry under the route it snapshots, or an export computed from
    the bundle (`local_station/exports.rs`);
  - routes computed from the rows: `/api/recent`, `/flightstate`, boards,
    topology with per-board health, alerts, action policy (the layout's
    commands), launch clock, recordings and the recording store, replay
    snapshot and windows, checklists (demo);
  - frames as its playback clock passes them: `TelemetryBatch`,
    `FlightState`, `LaunchClock`, `FlightMaxima`, `Warning`, `BoardStatus`,
    `NetworkTopology`, `NetworkTime`, and a `Notification` answering each
    command;
  - the T clock from the playback clock (below) and the current flight's
    maxima computed from the rows as the station computes them
    (`local_station/maxima.rs`, GroundStation26 `flight_maxima.rs`: tracked
    from T-0 while the clock counts up, one extreme per source with its T+
    time, preferred source first; `GET /api/flight_maxima` too). The FC's own
    text reports of its maxima are messages, which a local session does not
    carry, so the FC-reported line stays empty;
  - the recorded station mode (`/api/station_mode`, `/api/station-modes`
    with changes not supported), the recorded flight review as
    `/api/flight_review/live`, the 3D view configuration of a replay file,
    the firmware record (below) and an empty translation catalog;
  - a live-only route: 404 with one plain sentence the panel shows as is,
    for example "Live cameras need a Ground Station." or "Flashing needs a
    station." (`local_station::station::live_only`). A station setting the
    session does not hold says "Demo mode has no station settings…" or
    "This replay does not include the station's settings…". Any other
    route: "Not available offline: this route needs a Ground Station.";
    `saved_json` passes the local station's sentence through unwrapped.
- One T clock: the playback bar and the dashboard header both show the
  local station's launch clock (`LocalStation::tclock_at`), formatted by
  `tclock::launch_clock_text`. The station sends it as held samples
  (`anchor_timestamp_ms: null`, `duration_ms` = time left or elapsed), one
  per 100 ms tick while it runs, which the header shows without advancing
  them on the wall clock; so it follows playback at any speed, after a seek
  and stops when paused. Both show whole seconds (`T- 00:04`, `T+ 01:18`,
  `H:MM:SS` from an hour). Before the countdown the demo station's idle
  clock carries its countdown length and both show it (`T- 00:10`); a
  recording, whose Launch is T-0, has none and both show `T- --:--`. The
  bar shows the position into the session beside it.
  `tests/tclock-agreement-browser.mjs` checks the two agree at 1x, 10x,
  after a seek and paused.
- Rows are stamped with the wall-clock time they are pushed, so the live
  charts, ages and staleness checks behave as with a station. A demo seek or restart remounts the dashboard and reseeds its
  history from the new position.

## Demo mode

A looping 380 s scenario: fill, arm, a 10 s countdown, the GroundStation26
IGT `nominal_10k` mock flight to about 10,000 ft, landing. Seven boards
report and four example warnings fire. Its layout, boards, calibration and
checklists are data in `local_station/demo.rs` in the station's shapes;
nothing in the pages names them.

While the page is hidden (a background tab, a minimised window, a locked
phone) the demo holds still. Its local clock pauses, so
nothing is simulated or pushed and the bar does not tick. When the page shows
again playback carries on from where it stopped, without a burst of the
hidden time's rows; a pause the operator chose stays paused
(`LocalStation::hold_hidden`, `dashboard_transport.rs`).

Commands and writes are acknowledged by the demo station: "Demo: “Vent”
acknowledged. Nothing was sent; no station is connected." (a notification for
socket commands, HTTP 409 with the same text for writes).

## Replay files

Both `*.gsreplay` and `*.seds-replay.json` open in the same file player. Choose a
saved event, move the slider or press Play to inspect the recorded panes.
**Recorded details** follows the same cursor. A bundle can include recorded
diagrams, graphs, camera segments and map data. Each pane reports gaps or missing
content. [Portable files in Replay](replay-portable.md).

## Firmware tab

The demo dashboard includes a read-only Firmware tab. Its local-station adapter
also understands firmware metadata saved in earlier bundles
(`firmware_recorded.rs`): "Recorded firmware and board health, read-only.
Flashing needs a station: connect to a Ground Station to update a board." It
shows `GET /api/recordings/{id}/firmware` for the session's recording (a
bundle's `derived/firmware.json`): per board the rows recorded, the firmware
build where the recording names it, and the health from its `BOARD_HEALTH`
reports (report count, uptime at the first and last report, resets during
the recording, die temperature, reset flags, watchdog mask, service faults,
heap peak), plus firmware transfers during the recording.

Board firmware does not report its build over SEDSnet, so a hardware
recording names no build; the record's `identity_note` says so. Firmware
simulation captures name each board's repository, ref, commit and SEDSnet
commit (the capture manifest's `versions.simulated_firmware`). A portable
replay file lists the boards it heard without health. The demo shows example
builds and health.

## Offline inventory

This inventory describes the local-station adapter, including compatibility with
bundled route snapshots. It records an earlier dashboard sweep in demo mode and
with a fixture bundle (`window.__gs26LocalMisses` lists them in the
browser; `LocalStation::misses` in tests). "Before" is the state before this
sweep; "owned elsewhere" routes are handled by other work.

| Route | Where | Before | Now |
| --- | --- | --- | --- |
| `/api/recordings/{id}/firmware` | Firmware tab | (tab showed live flashing; `/api/firmware/targets` failed) | bundle `derived/firmware.json`; demo data; replay file: boards heard |
| `/api/firmware/targets`, `/api/firmware/updates*`, `/api/firmware/flash/*` | Firmware tab | 404 error | not requested offline; the tab says "Flashing needs a station" (live only) |
| `/api/station_mode` | Settings, operating-mode line | "Operating mode: unavailable" | computed: the recorded mode |
| `/api/station-modes` | Settings → Ground Station, mode change | "Mode observation: Not available offline … (HTTP 404 …)" | computed: recorded mode only, `change_supported: false` with the reason "…changing mode needs a Ground Station." |
| `/api/flight_review/live` | Motor & flight | "Cannot read the motor and flight summary: Export request failed (404)…" | computed from the bundle's `/api/flight_review/recording/{id}`; demo: empty flight section |
| `/api/i18n/catalog` | every page | silent 404 | bundle `config/station/i18n_catalog_en.json` (English); otherwise an empty catalog (the UI's own wording) |
| `/api/vehicle_visualization` | Replay | silent 404 (demo) | bundle entry; else the replay document's `view_config` |
| `/api/map_config` | Map | silent 404 (demo) | demo map around its launch site; bundle entry |
| `/api/fill_targets`, `/api/auto_zero`, `/api/calibration/kg50_input`, `/api/gse/config`, `/api/fc/launch-site`, `/api/safety/about`, `/api/station/parameters` | Settings → Ground Station (Fill & launch, Loadcells, Sequences & limits, Safety) | "… unavailable: Export request failed (404): Not available offline…" | bundle `config/station/*` (station settings at export, read-only); demo: "Demo mode has no station settings; connect to a Ground Station to see them." |
| `/api/station/settings/access` | Settings → Ground Station (which categories and settings are listed) | — | answered on the device: the settings a replay snapshots (Fill & launch, Loadcells, Sequences & limits, Flight), shown read-only by the replay itself |
| `/api/apogee_planner` | Settings → Flight | 404 error (demo) | bundle entry; demo: the settings sentence |
| `/api/calibration_config`, `/api/diagrams`, `/api/vehicle/geometry` | Dashboard, System overview, Replay | silent 404 (demo) | bundle entries; demo: built-in defaults (diagrams from the layout, generic rocket) |
| `/api/live_streams`, `/api/media-assets/*`, `/api/video/*` | Mission Live, media | "Camera service unavailable: Export request failed (404)…" | live only: "Live cameras need a Ground Station." (recorded camera/voice playback: owned elsewhere) |
| `/api/stream/raw/catalog` | Raw streams | "Raw stream catalog unavailable: Export request failed (404)…" | live only: "The raw packet feed is live only; it needs a Ground Station." |
| `/api/gse/status` | Dashboard (GSE sequences) | silent 404 | live only: "GSE sequences run on a Ground Station." |
| `/api/actuator/plumbing/status` | Settings → Sequences & limits | "Actuator configuration unavailable: Export request failed (404)…" | live only: "Actuator status is live only; it needs a Ground Station." |
| `/api/mission-settings` | Settings → Network & clocks | "Shared settings are unavailable on this station" | live only (inter-station sync), unchanged wording |
| `/api/firmware-sim` | Settings → Mode | silent 404 | live only: "Firmware simulation runs on a Ground Station." |
| `/api/igt` | Dashboard | silent 404 | live only: "The integrated ground test runs on a Ground Station." |
| `/api/proximity` | Dashboard | silent 404 | live only |
| `/api/recovery` | Dashboard | silent 404 | live only |
| `/api/radio/reject-test`, `/api/radio/modem` | Dashboard, Connection Status | silent 404 | live only |
| `/api/board-recovery/status` | Connection Status | silent 404 | live only |
| `/api/antenna/status` | Map, 3D map, Replay, Settings | silent 404 | bundle `derived/stations.json`: the ground station and RRLS positions at export place the map, 3D map and Replay markers; the export moment's rocket fix and signal are left out (tracking is live only); without the entry (demo, older bundles, `records=false`): live only |
| `/api/rrls/status` | Actions | silent 404 | live only |
| `/api/checklists/sync` | Checklists | silent 404 | live only (checklists come from `/api/checklists`) |
| report, motor/flight custom windows, SD-resolved exports, checklist and recovery exports | Data Export, Report Studio, Motor & flight | — | owned elsewhere |

Writes (commands, settings saves, uploads, flashing, admin and user
management, pairing, power, SD downloads) never leave the device: the demo
acknowledges them, a replay refuses them ("Replay is read-only: … was not
sent.").

## Isolation and cost

- Preferences and caches the dashboard writes while a local station is
  selected go to a scratch overlay (native: `persist`; browser: a
  `localStorage` overlay in page memory). The browser keeps demo diagnostics in
  that overlay through the final dashboard reset when opening a file or leaving
  the demo. Saved station addresses, credentials, layouts, calibration and
  checklists are untouched.
- A file replay draws its track against the map data included in the file.
  Missing ground coverage shows a labelled wireframe. The demo dashboard’s
  native tile handler stays on the device.
- The watch companion shows local data as the phone's offline data: "No
  ground station · offline data" on every watch page, no Actions tab and no
  buttons (docs/watch-companion.md).
- Leaving the route drops the selection, the station, its rows and the
  overlay. With a station connected nothing of this runs: one thread-local
  read per HTTP request, nothing per row. The dashboard route asserts in
  debug builds that no local session is alive.

## Validation

```sh
cargo test --bin groundstation_frontend -- local_station offline_preview
dx build --platform web --release
node scripts/serve-static.mjs target/dx/groundstation_frontend/release/web/public 19096 station_ui/rendering &
node tests/offline-preview-browser.mjs
```

The preview server supplies the bundled rendering modules under `/assets/three/`.
`tests/offline-preview-browser.mjs` exercises the demo dashboard, opens a
synthetic bundle and a portable file in Replay, then closes the file and returns
to the demo. `tests/open-replay-browser.mjs` covers opening and dropping a file
from a failed connection, plus the message for a damaged file.
`tests/replay-workspace-browser.mjs` covers the connected saved picker and the
shared playback cursor.

`tests/live-ingest-benchmark.mjs` measures live telemetry ingest and render
against a mock station, for before/after comparisons of the transport.
