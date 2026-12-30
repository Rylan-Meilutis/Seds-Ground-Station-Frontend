# Backend API Reference

## Simulator availability

The public, read-only `GET /api/station/simulator` response names the sidebar
entry in its top-level `provider` field. The station returns `flightforge`
when it serves the FlightForge pages through `worker_rpc`, and `station` for
the built-in Simulator. A station can advertise `predict_burn` and identify
FlightForge in `motor_provider.provider` while keeping its built-in page.
The dashboard follows the top-level choice, including on older two-field
responses. A missing route or legacy HTML shell opens Simulator.
The top-level `label` names the entry (for example `FlightForge` when the
station's Simulator runs fly FlightForge's burn) and `title` heads the page
(`Simulator · FlightForge`); `Simulator` or no value keeps the translated name. The Simulator page shows `GET /api/sim/catalog`'s
`model` once (the model, or the station's reason for its fallback) and each
run's `motor_provider` as a "Motor: …" line.

The navigation rail, page title, tab picker and Pages editor use the
FlightForge menu icon for the FlightForge provider and for a station page
labelled `FlightForge`. All other Simulator entries keep the flask, including
older stations that omit the metadata. A different motor provider alone
does not rename or rebrand the tab. The saved page ID stays `simulator`.
Neither watch currently offers this page.

The built-in Simulator distinguishes a missing catalog, an access refusal, an unreadable reply and a station outage. Failed status reads replace the loading message. A long station reason opens in the explanation dialog.

The Simulator archive list reads the existing `GET /api/sim/runs`. A successful response with `{"runs":[]}` identifies an empty archive. The reader shows the station’s refusal for a failed request and an unreadable-list message for a successful document without a `runs` array.

## Simulation progress

`GET /api/sim/progress` (view data; pushed as a status resource) lists the
station's simulations in progress and the ones that ended in the last 15
minutes: Simulator runs, FlightForge tasks through the station and the
planner's Flight setup. Each has a stage, parts done (`done` of `total`
`unit`), `fraction`, its start, last update and end in station time, the
time left (`eta_s`, from the last update), `cancellable`, the reason of a
failure and what a finished one made (`result`). The header shows a small
indicator while any runs (it opens the Simulator and never moves the
header's other controls); the Simulator page's Simulations card shows the
bars, Cancel (`POST /api/sim/progress/{id}/cancel`, operators and
administrators) and Open result. `revisions` count changes of the runs,
recordings, refined values, targets and Flight setup result: pages read a
list again when its count moves. A station that does not push it shows no
progress, and the runs list keeps its old timer there.

## Simulator pages

The Simulator's tab row: Runs, Motors and Flight (`GET /api/sim/runs` rows
as cards with their `preview` chart), Flight setup (`/api/sim/flight_setup`),
Targets (`/api/sim/targets`; the station's operational fill targets are shown
read only and never written), Compare (`GET /api/sim/compare`) and Refine
(`/api/flightforge/worker`, `/api/flightforge/refines`, `/api/flightforge/refined`,
`/api/flightforge/motor_refines` for Motor by hand). Flight cards also read
`/api/flightforge/flights`: the newest FlightForge flight of each run, with the
impulse in flight and at the pad and whether the passes converged; with an
older FlightForge the card says the run's pad thrust curve was flown, and why.
"Fly in FlightForge" opens FlightForge's New flight for the run
(`GET /api/flightforge/flight_form?run_id=`): Thrust from (Motor package or
Saved run), Goal (Fly this fill or Reach a target apogee, with Solve for N2O
fill, Nitrogen or Both), Flight name, then the Target apogee, Motor (with
Nozzle flow), Vehicle (Refined vehicle; Edit values) and Launch (the weather
source: Launch weather, the station's weather now or Standard air; the five
weather values and the rail) cards. The station sends every value with its
source and every off choice with its reason; the page sends back only what
was chosen or typed. The result shows FlightForge's Flight numbers, the
landing distance and bearing from the pad, a target's Answer, Weather flown,
Inputs and notes.
Each page reads its list again when `/api/sim/progress` `revisions` moves.
Run, refine, keep and save controls are shown only to accounts with command
permission; deleting a refine only to administrators. The catalog's
`defaults.fill_kg` (the planning targets) starts the run form at that fill.

The Simulator page's "Live FlightForge flight" card reads `flightforge_live`
from `/api/live_prediction`. It shows whether the station setting is on, why
no flight runs (or that it is paused during Launch and after an abort), the
mode (on the pad, in flight, after landing) and that FlightForge runs at the
lowest priority on one core.
- On the pad: the newest flight's measured fill, tank pressure and N2O
  temperature (sources behind a disclosure), its apogee, top speed and
  landing, and whether its burn is the in-flight prediction's motor.
- In flight and after landing: FlightForge's flight with the measured thrust,
  burnout and winds beside the built-in predictor's apogee, the difference,
  and how far apart the two landings are.

In flight, the live apogee card adds how much the prediction moved since the
last update and against the pre-flight estimate, with each cause's share
(`in_flight.moved`).

After landing, the Recovery card (Simulator page, and compact on the Map tab:
one line with the rest behind "Where it came down, against the predictions";
`recovery`) gives where the rocket came down, the bearing and distance from the ground
station (or the launch site, labelled), the drift from the pad, how far off
the pre-flight prediction and the last in-flight estimate were, and "How the
landing estimate evolved": each estimate as it came with its error. The flight
review's prediction accuracy shows the same table from the recording
(`landing_convergence`). In flight the map's landing area is the station's
live estimate from the measured winds.

## Recording downloads (all modes)

The Data tab uses GET /api/recordings for a descending session list of
{id, bytes, active}, then GET /api/recordings/{id}/csv for a CSV attachment.
Both endpoints require ViewData permission and accept the normal Bearer token.
The CSV fields are id, received_timestamp_ms, source_timestamp_ms, sender_id,
data_type, values_json, and payload_json. JSON arrays are quoted CSV cells.
The export is all recorded telemetry, not chart-downsampled values. An active
recording is bounded at its last committed row when the request begins.
Recording is always on; there are no recording commands. `GET /api/recordings`
entries carry `kind` (`rolling`, `capture`, `attachment`, `legacy`),
`event_type`, `label`, `start_ms` and `end_ms`. `GET /api/recordings/store`
feeds the Recordings panel. `POST /api/recordings/snapshot` keeps a capture.
`POST /api/recordings/settings` updates the recording policy. Saved record
removal uses `POST /api/data/delete/preview` and `POST /api/data/delete`
with the station's `delete_saved_data` grant. `GET`/`POST /api/system/power` is the admin Station power panel. A
capture manifest's `board_sd` lists the FC/DAQ SD launch files attached to it
automatically (with an optional `lead_up_file`), downloaded from
`GET /api/recordings/{id}/board_sd/{board}/{file}`. The ring reports
`budget_bytes` (ceiling, default 50 GB) and `effective_budget_bytes` (limited
by free disk above `reserve_free_mb`). `board_sd_fetch` reports the background DAQ lead-up
fetches (phase, bytes fetched, message) shown in the Recordings panel. The
`recording_status` message adds `always_on` and `captures` (in progress).

The picker uses the saved event or window start to group recordings by local
day and displays it as station time. The recording APIs supply host-clock
timestamps. They do not supply a historical network instant or offset. A legacy ID such as
`groundstation_recording_2025-01-15_04-15-06_123.db` carries the UTC start time
in its name. The picker uses it only if metadata has no usable start time and
labels the source “from file name”. A store entry with `event_type: "hitl"`,
`capture_purpose: "test_fire"` and `title: "Test fire (HITL)"` belongs in
the Test fire folder. The station’s display title can identify the purpose
when the separate field is absent. A custom `label` remains the displayed
name. Other hardware HITL entries stay in the HITL folder.

## Saved report presentation

The client uses the existing recording, burn report and fire archive reads.
For example, an archive record can include the following optional fields.

```json
{"burn_detected":true,"status_label":"Rejected","reason":"Duplicate entry."}
```

The review state determines sorting and the available decisions. Its label
and reason are display text. A false `burn_detected` removes the record from
the fire grid. A separately opened report then says “No burn detected”.
A missing flag leaves older records visible. Missing numbers do not imply
zero or determine whether a burn occurred. Displaying saved values and chart
captions requires no additional API requests. When the archive carries a
review flag, the archive reads its own `fire_review` permission from
`GET /api/station/settings/access` on the same station session. The cards
remain readable while this request is pending or refused. The archive does
not depend on a prior visit to Settings. A legacy archive without that flag
continues to use its original command permission.

## Shared checklist lists

When a checklist is open, File details reads `GET /api/station/motor-prediction` using the current station’s viewer session. The display uses `setup.grain`, `setup.grain_source`, `setup.motor.name` and `setup.motor.sha256`. Station program and worker API versions describe software separately. Both checklist views share one read, with another on explicit Refresh. A missing endpoint, old HTML shell or response without a setup field indicates an older interface. If the station returns broken JSON or a setup of the wrong type, File details reports that the data could not be read. A station-supplied setup refusal appears beside the available file fields when the grain is missing.

The station session must report `authenticated: true`, `anonymous: false` and
`permissions.view_data: true` for checklist reads and progress. A guest with
public telemetry access sees no checklist page. A saved selection or a
request from another view cannot restore it or start polling. Sign-off
requires `permissions.sign_checklists`. Editing templates and resolving
paired conflicts require admin access.

The read-only view uses the same `GET /api/checklists` document as the progress view.
It displays each list’s `id`, `title` and ordered `items`. Each item has an `id`, `text`
and `checked` state. Progress conflicts come from `GET /api/checklists/sync`. Both reads
use the signed-in viewer session. Selecting a list is local to the open page.

A temporary read failure labels the last document from the same station and session.
A refused read clears the document. Both checklist views show the station’s reason, or the HTTP
status when the response gives no reason. The next successful read restores the list.

## Live telemetry and firmware

The firmware-update tab refreshes `GET /api/firmware/targets` every two seconds
while mounted, so later discovery becomes selectable without reopening the tab.
It preserves the selected board and disables new uploads if target refresh fails.
Discovery and OTA support are separate: the backend must advertise both before a
target can be flashed. Current supported receivers are RF, Power, Valve, Gateway,
Actuator and DAQ. Flight Computer remains unsupported until its application wires
in the compatible live OTA receiver; discovery alone does not imply OTA support.

Board status `age_ms` is the age when the backend creates its snapshot, not a
live counter. On receipt the frontend attaches a local monotonic timestamp and
displays `age_ms + elapsed_since_receipt`, refreshed every 100 ms in board-age
views. Cloning/rendering a snapshot does not reset the anchor. The local timestamp
is not serialized; the wire format is unchanged. Unknown age stays unavailable.

Live dashboard stats include optional backend-owned `binding` metadata:
`{data_type,sender_id,index,scale,offset}`. When present, the operator dashboard
reads the corresponding WebSocket sample on each telemetry render (16 ms
coalescing), instead of waiting for `/api/dashboard_status` HTTP polling. Bound
values become unavailable after five seconds without fresh data; older backends
without bindings retain HTTP-value fallback. Mission/Vehicle views participate in
live rendering. The backend defaults to 20 ms telemetry batches, so 200 ms FC
samples are not reduced to 1 Hz by this path. Physical board/radio rates are not
changed by these UI updates. Bindings remain backend-owned, not UI settings.
Delayed streamer views continue using delayed program values, not live samples.

This document describes the backend contract that the frontend currently expects.

This reference targets the current frontend and backend. Dependency versions are recorded in `Cargo.toml` and `Cargo.lock`.

It has also been checked against the current `../groundstation26` backend implementation in:

- `backend/src/web.rs`
- `backend/src/state.rs`
- `backend/src/types.rs`

It is derived from the frontend source, not from an external OpenAPI spec. If you change the frontend route usage, update this file.

## Transport Model

Base URL example:

```text
https://backend.example.com
```

Derived URLs:

- HTTP route: `https://backend.example.com/api/layout`
- WebSocket route: `wss://backend.example.com/ws`

Authentication:

- HTTP requests include `Authorization: Bearer <token>` when logged in
- WebSocket connections append `?token=<token>` when logged in

Command uplink:

- The frontend sends commands over WebSocket
- Payload shape:

```json
{ "cmd": "Abort" }
```

- After the operator confirmed a control's action-policy `confirm` dialog, the
  frame carries its id: `{ "cmd": "Nitrogen", "confirm": "<id>" }`

## Compatibility Levels

### Required For Basic App Connectivity

| Method | Path | Notes |
| --- | --- | --- |
| `GET` | `/api/layout` | Required layout/config payload |
| `GET` | `/api/recent` | Telemetry history seed |
| `GET` | `/api/alerts` | Warning/error history |
| `GET` | `/api/map_config` | Map defaults |
| `GET` | `/tiles/{z}/{x}/{y}.jpg` | Map tile source used by the built-in map |
| `GET` | `/flightstate` | Current flight state string |
| `GET` | `/api/gps` | Rocket GPS seed, can be null |
| `GET` | `/api/auth/session` | Session status |
| `POST` | `/api/auth/login` | Login endpoint |
| `POST` | `/api/auth/logout` | Logout endpoint |
| `GET` | `/ws` | WebSocket upgrade endpoint |

### Recommended For Full Dashboard Behavior

| Method | Path | Notes |
| --- | --- | --- |
| `GET` | `/api/action_policy` | Enables/disables action buttons |
| `POST` | `/api/alerts/ack` | Shared warning/error acknowledge state |
| `GET`/`POST` | `/api/alerts/reviews` | Shared Acknowledge/Dismiss of one condition occurrence |
| `GET` | `/api/network_time` | Shared network clock |
| `GET` | `/api/launch_clock` | Current T-minus/T-plus clock snapshot |
| `GET` | `/api/network_topology` | Topology tab |
| `GET` | `/api/boards` | Board presence summary |
| `GET` | `/api/messages` | Messages tab seed |
| `GET` | `/api/notifications` | Persistent notifications |
| `POST` | `/api/notifications/{id}/dismiss` | Mark notification dismissed |
| `GET` | `/api/fill_targets` | Actions tab fill panel |
| `POST` | `/api/fill_targets` | Save fill targets |
| `GET` | `/api/calibration_config` | Calibration tab layout |
| `GET` | `/api/calibration` | Calibration document |
| `POST` | `/api/calibration` | Save calibration document |
| `GET` | `/api/calibration/inputs` | Every DAQ load-cell input setting: label, endpoint, choices, current status |
| `GET` | `/api/calibration/kg50_input` | Selected 50 kg input against the input the DAQ reports |
| `POST` | `/api/calibration/kg50_input` | Select the 50 kg input (`{"input":"amp2"\|"p6_differential"}`) |
| `POST` | `/api/calibration/capture_zero` | Capture a zero point |
| `POST` | `/api/calibration/capture_span` | Capture a span point |
| `POST` | `/api/calibration/refit` | Recompute calibration fit |
| `GET` | `/api/vehicle_visualization` | 3D vehicle asset, stages, animation clips, and telemetry bindings |
| `GET` | `/api/dashboard_status` | Server-resolved live dashboard statistics and T clock |
| `GET` / `POST` | `/api/stream-roles` | Admin-only role listing/assignment |
| `POST` / `PUT` | `/api/vehicle_visualization` | Backend administration; no binding editor in UI |
| `GET` | `/api/media-assets/program/state` | Scoped delayed audience telemetry and current editorial state |
| `GET` | `/api/media-assets/hls/{id}/{file}` | Scoped HLS with server-enforced release delay |
| `GET` | `/api/live_streams` | Camera angles, broadcast banner, and live-stat bindings |
| `POST` | `/api/live_streams/control` | Stream-master broadcast control |
| `GET`, `POST` | `/api/studio/obs-key` | Stream manager’s read-only OBS address status, explicit creation and replacement. Creation and replacement return the address once. |
| `DELETE` | `/api/studio/obs-key/{key_id}` | Revoke the matching OBS address. Old IDs return a conflict and a station reason. |
| `GET` | `/api/i18n/catalog?lang=<code>` | Optional translation catalog |
| `POST` | `/api/i18n/translate` | Optional translation service |

## Optional backend-defined modes

Settings → Ground Station → Mode uses `GET /api/station-modes` and explicit
`POST /api/station-modes/prepare` / `POST /api/station-modes/confirm` operations.
The independent [mode integration contract](station-modes.md) supports arbitrary
backend-defined IDs and labels without SEDS board-recovery routes. Missing,
read-only, stale or unauthorized capabilities disable requests. A current build
label does not enable runtime switching. Simulation is orthogonal to policy mode;
only explicit advertised pairs can be prepared. Both client epoch integration and
the backend’s real transition/domain implementation must qualify before changes
are enabled. Preparation and readback retain the existing session.

## HTTP Schemas

### `GET /api/auth/session`

The app scopes each check to its station and current session. Changing
station or replacing a login retires outstanding checks. A 401 clears only
the login whose request was rejected. The app then asks once as a guest.
A late reply cannot restore the old login or sign out its replacement.

Response:

```json
{
  "authenticated": false,
  "username": null,
  "permissions": {
    "view_data": true,
    "send_commands": false
  },
  "expires_at_ms": null,
  "anonymous": true,
  "session_type": null,
  "roles": [],
  "allowed_commands": []
}
```

Notes:

- `allowed_commands` can be empty to mean "no command whitelist beyond permissions"
- if you support anonymous read-only mode, this route should still return `200`

### `POST /api/auth/login`

Request:

```json
{
  "username": "operator",
  "password": "secret",
  "remember_me": true
}
```

Response:

```json
{
  "token": "opaque-session-token",
  "session": {
    "authenticated": true,
    "username": "operator",
    "permissions": {
      "view_data": true,
      "send_commands": true
    },
    "expires_at_ms": 1760000000000,
    "anonymous": false,
    "session_type": "session",
    "roles": [],
    "allowed_commands": ["Abort", "Arm", "Ignite"]
  }
}
```

### `POST /api/auth/logout`

The frontend sends a POST and only needs a success status code.

- Returning `200`, `204`, or another `2xx` is sufficient

### `GET /api/recent`

The Data chart time axis uses the existing sample window. Cursor, zoom, full screen and reset operate on this device. Connection history uses the sampled last-seen timestamps already held by that chart.

Response types:

```json
[
  {
    "timestamp_ms": 1750000000000,
    "data_type": "GPS",
    "sender_id": "FC",
    "values": [42.9586, -78.8119, 1200.0]
  }
]
```

Or streamed newline-delimited JSON on native builds:

```text
{"timestamp_ms":1750000000000,"data_type":"GPS","sender_id":"FC","values":[42.9586,-78.8119,1200.0]}
{"timestamp_ms":1750000000100,"data_type":"ACCEL","sender_id":"FC","values":[0.1,0.2,9.7]}
{"timestamp_ms":1750000000200,"data_type":"KG1000","sender_id":"DAQ","values":[9.5754]}
```

Schema:

- `timestamp_ms: i64`
- `data_type: string`
- `sender_id: string`
- `values: (number | null)[]`

Notes:

- the frontend uses `values[0]` and `values[1]` as latitude/longitude for `GPS_NAV`, `GPS_DATA`, `GPS`, or `ROCKET_GPS` (without a layout `gps` binding; `values[2]` is the altitude)
- `GPS_NAV` (the RF board's fix, 11 values: lat, lon, alt, vel_n, vel_e, vel_d, h_acc, v_acc, s_acc, fix_type, num_sv) is skipped while its `fix_type` (`values[9]`) is 0 (no fix), and its altitude while it is a 2D fix (2); -1 or a missing field means unknown and the fix is used
- an empty array is acceptable
- `KG1000` is accepted as the raw 1000 kg loadcell source, but it is treated as raw-only telemetry by the current frontend. Backends should publish `LOADCELL_WEIGHT_KG` and `LOADCELL_FILL_PERCENT` explicitly for calibrated displays and charts.
- native builds accept either the array response or NDJSON-style streaming for faster reseed startup
- native builds advertise `Accept: application/x-ndjson` on this route
- if you stream, emit one complete telemetry row per line and start sending bytes promptly
- the native streaming path is enabled when the response content type contains `ndjson` or `json-seq`
- web builds should still be treated as requiring the array response path for compatibility
- see [`docs/backend-recent-streaming.md`](backend-recent-streaming.md) for the current streaming-specific behavior

### `GET /api/board_abort`

The optional `abort_progress.boards` list supplies one row per board. In Errors,
a row with `stage: "confirmed"` and `confirmed_ms` shows the elapsed time.
The optional `confirmed_by` field adds a source label for `board_report` or
`readback`. With an omitted or unfamiliar source, the row shows the time alone.

### `GET /api/alerts`

Response type:

```json
[
  {
    "timestamp_ms": 1750000001000,
    "severity": "warning",
    "message": "Tank pressure high"
  },
  {
    "timestamp_ms": 1750000002000,
    "severity": "error",
    "message": "Igniter continuity lost"
  }
]
```

`severity` is expected to be either:

- `warning`
- `error`

### `GET /flightstate`

Returns the live backend state used by command gating and WebSocket snapshots,
not recording history or an empty-history Startup fallback (`Cache-Control:
no-store`). `/api/gse/status` adds `request_gate` with `hitl_mode`, `flight_state`,
`prelaunch` and `button_interlock_satisfied`; Actions displays these backend gates
for diagnostics. Neither refresh nor diagnostics changes the live flight state.

Response type:

```json
"Armed"
```

This route returns a bare JSON string, not an object.

### `GET /api/launch_clock`

Response type:

```json
{
  "kind": "t_minus",
  "anchor_timestamp_ms": 1750000000000,
  "duration_ms": 10000
}
```

Schema:

- `kind: "idle" | "t_minus" | "t_plus"`
- `anchor_timestamp_ms: i64 | null`
- `duration_ms: i64 | null`

Semantics:

- `idle` means no backend-started launch clock is active. `duration_ms` is the countdown length the next Launch runs (fixture `launch-clock/get-idle`), shown in the header as `T- 00:10`.
- `t_minus` means countdown is active; remaining time is `duration_ms - (network_now_ms - anchor_timestamp_ms)`, clamped at zero.
- `t_plus` means launch has crossed T0; elapsed time is `network_now_ms - anchor_timestamp_ms`.
- Once `t_minus` starts, the backend must not reset or re-anchor it from repeated launch commands, stale flight-state packets, or reconnect/reseed flow.
- Once `t_plus` starts, the backend must not reset it to idle, restart `t_minus`, or re-anchor `t_plus`.
- Frontends should display `T- 00:00` after countdown completion until a backend `t_plus` update arrives.
- The header shows `T-`/`T+` and whole seconds (`T- 00:10`, `T+ 01:18`, `H:MM:SS` from an hour), in one colour and weight in every state. It shows dashes (`T- --:--`) only when the station has sent no clock, or an idle clock without a countdown length.
- A held sample has `anchor_timestamp_ms: null` and `duration_ms` set: for `t_minus` the time left, for `t_plus` the time elapsed. Frontends show it as sent and do not advance it on their own clock; the sender sends a new sample whenever it changes. The local station (demo mode, replays) sends its playback clock this way, one sample per tick, so the clock follows playback speed, seeks and pauses.

### `GET /api/gps`

Response type:

```json
{
  "rocket": {
    "lat": 42.9586,
    "lon": -78.8119
  }
}
```

Empty GPS seed:

```json
{
  "rocket": null
}
```

### `GET /api/map_config`

Response type:

```json
{
  "max_native_zoom": 12,
  "max_display_zoom": 13,
  "default_center_lat": 31.0,
  "default_center_lon": -99.0,
  "default_zoom": 7.0,
  "map_title": "Recovery Map",
  "tracked_asset_label": "Rocket"
}
```

Notes:

- `max_display_zoom` defaults to one level above `max_native_zoom` in the frontend if omitted.
- blank or non-finite numeric values are sanitized by the frontend, but the backend should still send valid values.
- the tile source itself is requested from `/tiles/{z}/{x}/{y}.jpg` on the configured host.
- Android builds expose the map source to MapLibre as `https://gs26.local/tiles/{z}/{x}/{y}.jpg`; the app's WebView client intercepts that host and proxies it to the configured Ground Station tile route.
- the frontend persists the last effective `max_native_zoom` per tile URL template in browser/native storage and reuses it if the backend is unavailable later. This allows cached high-zoom map tiles and previously zoomed-in map views to restore without requiring `/api/map_config` to be reachable.
- map tile caches are keyed by tile URL/Ground Station URL. Tiles cached for one configured URL are not reused after the operator switches to another configured URL.
- map prefetch warms the visible/user/rocket tile area from the effective minimum zoom through the effective native max zoom so cached maps can remain visible when operators zoom out offline.
- persistent high-resolution map prefetch is budget-controlled by the frontend cache storage limit. It no longer has a fixed tile-count cap; fixed caps are only used in memory-sensitive runtime paths such as tracking prefetch and DOM fallback rendering.
- the Settings UI is split into `General`, `Map`, `Telemetry`, `History`, and `Maintenance` tabs. It lets operators separately enable/disable data cache, map tile cache, and map tile prefetch, set separate user and rocket prefetch radii, and choose telemetry retention/view windows. History controls use the user-facing labels `Keep recent data` and `Show charts for`, with both preset and custom minute values. Radius values are displayed in the selected distance units.
- the frontend estimates user-radius, rocket-radius, and combined prefetch storage by sampling tile size and multiplying by planned tile count. If the combined estimate exceeds the configured cache budget, the prefetch is blocked with a budget warning.
- display overzoom is allowed above native tile zoom, but the tile source is capped at the native max zoom so offline views reuse cached native tiles instead of requesting uncached synthetic higher-zoom tile URLs.

### `GET /tiles/{z}/{x}/{y}.jpg`

The frontend map loads raster tiles from this path by default. On Android, the visible tile URL is the app-local `https://gs26.local/tiles/...` proxy, but the backend still only needs to serve this same `/tiles/{z}/{x}/{y}.jpg` route on the configured Ground Station base URL.

Notes:

- serving standard `image/jpeg` tile responses is sufficient
- a tile made up from a coarser one (the station has none there yet) should say so with `x-gs26-tile-source: fallback:<ancestor zoom>` (GroundStation26 sends `exact` otherwise): the app shows it but does not cache it, so the real tile replaces it once the station has it
- a `404` for a specific missing tile is tolerated by the native connection tester
- if you proxy an upstream tile source, keep this route shape stable for compatibility
- if tile size varies heavily by zoom/region, the frontend's prefetch storage estimate is approximate because it samples one tile size and applies that size to the plan

Example:

```text
GET /tiles/7/31/47.jpg
```

### `GET /api/boards`

Response type:

```json
{
  "boards": [
    {
      "board": "FlightComputer",
      "board_label": "Flight Computer",
      "sender_id": "FC",
      "seen": true,
      "packet_count": 1280,
      "last_seen_ms": 1750000002500,
      "age_ms": 250
    }
  ]
}
```

Notes:

- `sender_id` is backend-defined. The frontend no longer assumes a fixed board list or a fixed sender-id enum.
- `packet_count` is part of the current frontend contract and is used by the topology tab instead of inferred frontend telemetry-row counts.

### `GET /api/alerts/disconnections` and `POST /api/alerts/disconnections`

GET requires viewing permission. The station returns `can_acknowledge` and `boards`. Each active outage has a station `source`, display `label`, `authority`, `occurrence_id`, `raised_at_ms`, `message`, `connected: false` and a nullable `acknowledgement` (the note made in the current station run; only it quiets the outage) and a nullable `earlier_acknowledgement` (the latest note from an earlier run, history only). The note contains `acknowledged_by` and `acknowledged_at_ms`. A successful empty list means the station currently reports no outage. Reconnecting removes the occurrence from this list.

After a user confirms one outage, an administrator can POST `{"authority":"example","occurrence_id":"outage-example","confirm":true}`. The reply echoes the two identifiers, `connected: false` and the note. Repeating the same request retains its original author and timestamp. A stale occurrence returns HTTP 409, an unconfirmed request returns 400 and an unauthorized write returns 403. A station-supplied `reason` explains a refusal. The active alert and board connection are reported separately.

### `GET /api/alerts/reviews` and `POST /api/alerts/reviews`

GET requires viewing permission and returns `{"version":1,"can_review":true,"can_review_outages":false,"reviews":[{"run_authority":"station-b","authority":"station-a","occurrence_id":"station-a:4","source":"station","action":"acknowledge","change":2,"reviewed_by":"example-user","reviewed_at_ms":12000}]}` for the occurrences in the current condition snapshot, made in the current station run. `run_authority` is the snapshot `authority` when the review was saved; after a station restart earlier reviews stay in the station's audit history but are not listed, so a restored State unknown row needs a fresh acknowledgement. `can_review` is true for a signed-in account with the Actions permission (`send_commands`; administrators hold it); a viewer with viewing data alone still reads the reviews, gets `can_review: false`, and the app shows it no Acknowledge or Dismiss for station conditions. `can_review_outages` adds the administrator rule for board outages.

POST `{"authority":"station-a","occurrence_id":"station-a:4","action":"acknowledge","change":2}` (or `"dismiss"`) records one review of that version and returns `{"review":{...}}`; a repeat for the same version returns its first reviewer and time. `change` is the condition record's version counter the client displayed (the station moves it on every state or message change); a `change` that is not current, or a request without one, is refused with 409 `occurrence_changed` and stores nothing, and the app shows "This alert changed. Check it again before acknowledging." A review covers the record only while its `change` equals the record's. `acknowledge` applies to an active or unknown occurrence, `dismiss` only to a resolved one. Refusals carry `code` and `reason`: 403 `sign_in_required`, `actions_required` (no Actions permission: "Only accounts with the Actions permission can acknowledge or dismiss alerts for every viewer.") or `admin_required`, 409 `occurrence_changed`, `still_active` or `already_resolved`, 503 `audit_unavailable`. A new review sends the WebSocket hint `AlertReviewsChanged`. A review is an audit row only: no command, no condition or board state change.

### `GET /api/network_topology`

Response type:

```json
{
  "generated_ms": 1750000003000,
  "simulated": false,
  "nodes": [
    {
      "id": "fc",
      "label": "Flight Computer",
      "kind": "board",
      "status": "online",
      "group": "airframe",
      "sender_id": "FC",
      "endpoints": ["telemetry", "commands"],
      "show_in_details": true,
      "detail": "Primary telemetry source"
    }
  ],
  "links": [
    {
      "source": "fc",
      "target": "rf",
      "label": "UART",
      "status": "online"
    }
  ]
}
```

Enums:

- `kind`: `router`, `endpoint`, `side`, `board`
- `status`: `online`, `offline`, `simulated`

Optional `link_health` (missing from older stations): the station's links to
the systems it depends on, for the System overview
([example](api-examples/network-topology.json),
[live-diagrams.md](live-diagrams.md#link-health)):

```json
"link_health": [
  { "id": "fill", "label": "Fill system", "state": "fresh", "age_ms": 200,
    "stale_after_ms": 3000, "lost_after_ms": 12000, "summary": "4/4 boards",
    "detail": "GW heard 0.2 s ago, …" }
]
```

- `state`: `fresh`, `stale`, `lost`, `idle`, `unknown` (an unknown value reads as `unknown`)
- `age_ms`, `stale_after_ms`, `lost_after_ms`: the client re-ages the entry with them; without them it keeps `state`
- `summary`: shown beside the state; `detail`: the longer explanation

### `GET /api/network_time`

Response type:

```json
{
  "timestamp_ms": 1750000003500
}
```

### `GET /api/messages`

Response type:

```json
[
  {
    "id": 201,
    "timestamp_ms": 1750000003800,
    "message": "FC: boot complete",
    "persistent": true,
    "action_label": null,
    "action_cmd": null
  }
]
```

Notes:

- the frontend treats this as a snapshot-style payload, not an append delta
- multiline message bodies are preserved by the UI
- the current `groundstation26` backend uses the same shape as notifications for message entries

### `GET /api/notifications`

Response type:

```json
[
  {
    "id": 101,
    "timestamp_ms": 1750000004000,
    "message": "Preflight checklist incomplete",
    "persistent": true,
    "action_label": "Open Actions",
    "action_cmd": "Abort"
  }
]
```

Notes:

- `persistent` defaults to `true` in the frontend
- `action_label` and `action_cmd` are optional
- users can clear visible local notification history from the Notifications tab; backend notifications can still return on the next `/api/notifications` or WebSocket `Notifications` payload unless dismissed server-side
- every notification is information; only a live WebSocket `Notification` pops up. The popup (`toast.rs`) slides in, fades out after 5 s or when dismissed, and pauses while it is hovered, touched, pressed or holds keyboard focus (at least 2 s more after that ends); with reduced motion it does not slide and fades in 120 ms. The UI has no per-message styling or timing: the backend only sends the text, e.g. `Igniter fired: current rose to 5.9 A (estimated)`
- frontend-generated WebSocket disconnect notifications are local-only, appear at most once during an outage, are not retained in notification history, and are removed automatically when the WebSocket reconnects

### `POST /api/alerts/ack`

Request type:

```json
{
  "warning_timestamp_ms": 1750000001000,
  "error_timestamp_ms": 1750000002000
}
```

Schema:

- `warning_timestamp_ms`: `i64`
- `error_timestamp_ms`: `i64`

Response type:

```json
{
  "warning_ack_timestamp_ms": 1750000001000,
  "error_ack_timestamp_ms": 1750000002000
}
```

Response schema:

- `warning_ack_timestamp_ms`: `i64`
- `error_ack_timestamp_ms`: `i64`

Notes:

- needs the Actions permission (`send_commands`); without it the station answers 403 with a plain-text reason and changes nothing. The app shows Acknowledge (Errors tab), Clear warnings and Dismiss resolved only to accounts with that permission
- this is the shared backend acknowledgement path for warnings/errors; the frontend posts both timestamps together so a backend can maintain one shared operator/hardware acknowledgement state
- the frontend also supports remote ack broadcasts from hardware/operator inputs through the same shared state
- a WebSocket `AlertAckState` message uses the same response shape

### `POST /api/notifications/{id}/dismiss`

The frontend only requires a success status code.

### `GET /api/action_policy`

Response type:

```json
{
  "key_enabled": true,
  "software_buttons_enabled": true,
  "controls": [
    {
      "cmd": "Abort",
      "enabled": true,
      "blink": "fast",
      "actuated": false
    },
    {
      "cmd": "Arm",
      "enabled": false,
      "blink": "none",
      "actuated": null
    }
  ]
}
```

`blink` values:

- `none`
- `slow`
- `fast`

Optional `confirm` on a control, `{"id", "title", "message", "button"}`: the
press shows that dialog (the one dialog of the press; it replaces the layout's
`confirm`), Cancel sends nothing, and the confirmed press is sent with the id
(`{"cmd", "confirm"}` on the WebSocket, `{"command", "confirm"}` on
`POST /api/command`). A `confirm` without an `id` is ignored.

Optional `command_flags`, `{"<cmd>": {flags}}`: the station's per-command flags.
The app's generic command code (account permissions, button enable, the command
owner, the board-abort constraint) asks these flags and names no command
(`src/control_flags.rs`). Only set flags are listed; a command without an entry
has none:

- `emergency`: the emergency stop (ABORT). Its control is never disabled or
  greyed: the app treats it as enabled whatever `controls[].enabled`,
  `software_buttons_enabled`, a board abort, missing board state or the
  retraction gate say (a `disabled_reason` for it is information only), also
  when `controls` does not list it, and it keeps the legacy emergency authority
  while the station does not fence commands by policy epoch. Every path that
  stores a policy in the app (seed, `/ws`, the post-send resync and the RRLS
  poll of this route) marks it enabled first, so no reader sees it disabled.
  Accounts that may not send it still do not get it (permissions).
- `bypass_proxy`: an RRLS sends it without the primary command link.
- `blocked_by_board_abort`: disabled while the board-abort snapshot blocks
  Launch (the "Launch disabled: …" reason).
- `phase_step`: that block does not apply while `local_phase_controls` is set.
- `permission_alias`: the `allowed_commands` entry that grants it (a close
  toggle granted by its valve's entry).

```json
"command_flags": {
  "Abort": {"emergency": true, "bypass_proxy": true},
  "Launch": {"blocked_by_board_abort": true},
  "AdvanceFlightState": {"blocked_by_board_abort": true, "phase_step": true},
  "NitrogenClose": {"permission_alias": "Nitrogen"}
}
```

The app has a built-in copy of these flags (`actions/control_flag_fallback.rs`,
equal to GroundStation26's declaration) and a list of the commands it knows.
For a known command the built-in flags are always used and the declaration is
advisory: a mismatch is written to the app's debug log once and changes
nothing, so the emergency stop is never locked out, demoted or greyed, and no
control, permission or reason differs from the built-in table. For a command
the app does not know, a declaration may only add `blocked_by_board_abort`;
`emergency`, `bypass_proxy`, `phase_step` and `permission_alias` are refused
(logged). A malformed `command_flags` reads as absent and never rejects the
policy.

### `GET /api/fill_targets`

Response type:

```json
{
  "version": 1,
  "nitrogen": {
    "target_mass_kg": 12.5,
    "target_pressure_psi": 450.0
  },
  "nitrous": {
    "target_mass_kg": 18.0,
    "target_pressure_psi": 760.0
  }
}
```

### `POST /api/fill_targets`

Request and response are the same shape as `GET /api/fill_targets`. The
request may add `"actions_unlocked": true`; the app sends it only while the
Actions unlock is on. Outside a quiet ground phase (Startup, Idle or Landed,
not aborted, no GSE work, judged by the station from its own state) a target
change without it is refused with 409 and a plain reason, which the app shows.
The Actions toggle is client-side, so the station trusts the flag for it; with
the flag it still requires its software buttons on when the layout's
`fill_targets_require_actions_enabled` asks. A change of `fill_source` alone
is exempt.

### `GET /api/station/parameters`

Equipment values the operators set ahead of time (GroundStation26
`docs/backend/station-parameters.md`): today the N2 and N2O regulator set
pressures and the N2 bottle pressure. The UI renders whatever the list holds
in Settings → Ground Station: the section named by `section` (`mission` = Fill
& launch, `loadcells`, `sequences`, `flight`, `network`, `safety`,
`administration`; any other key shows under Fill & launch), one card per
`group` in list order, each parameter with its unit, range, default and `help`
behind (i). A parameter whose `editable` is false is not shown at all, and a
group left empty has no card.

```json
{
  "version": 1,
  "revision": 0,
  "parameters": [
    {
      "id": "n2o_regulator_set_psi",
      "label": "N2O regulator set pressure",
      "section": "mission",
      "group": "Fill system supply",
      "unit": "psi",
      "type": "number",
      "min": 0.0,
      "max": 1500.0,
      "step": 5.0,
      "default": 750.0,
      "value": 750.0,
      "configured": false,
      "help": "The outlet pressure the nitrous bottle's regulator is set to. ...",
      "edit_permission": "send_commands",
      "editable": true,
      "updated_at_ms": null,
      "updated_by": null
    }
  ]
}
```

- `type`: `number` or `integer` (whole numbers only). `step` is the input
  increment; the station checks only the range.
- `value` is the effective value (`default` unless `configured`).
- `edit_permission`: `send_commands` or `admin`; `editable` is for the
  requesting account.
- `control` and `choices` (present only for a parameter with named values):
  `choices: [{"value": 1.0, "label": "On"}, {"value": 0.0, "label": "Off"}]`,
  each optionally with `disabled_reason` (shown with its label, not
  choosable). `"control": "boolean"` (an `integer` 0-1, `step` 1, exactly two
  choices with values 0 and 1; today `stream_voice_levelling`) is an on/off
  switch showing its current choice's label. Other valid choices (no
  `control`, or `"choice"`) are a button group for up to three and a select
  for more. Choosing only stages the value: Save and its confirmation, which
  names the choice labels, send it. An unknown `control`, or choices outside
  the range, a duplicate value, a blank label or a value/default not among
  them, leave the number field.
- `warnings` (may be absent from an older station: none): each pressure set
  point above the regulator feeding it, `{id, target, target_psi, regulator,
  regulator_label, regulator_psi, sections, basis, message}`, e.g.
  `{"id": "n2o_fill_target", "target": "N2O fill target", "target_psi": 750.0,
  "regulator": "n2o_regulator_set_psi", "regulator_label": "N2O regulator set
  pressure", "regulator_psi": 650.0, "sections": ["mission", "sequences"],
  "basis": "no_supercharge", "message": "N2O fill target 750 psi is above the
  N2O regulator set pressure 650 psi; it can't be reached (Supercharge is off,
  so the tank is not supercharged and reaches at most the N2O regulator set
  pressure and the N2O vapour pressure)."}`. N2 and N2O have separate
  regulators: nitrogen set points are checked against the N2 regulator; the
  nitrous tank target against the N2 regulator when the tank is supercharged
  (GSE Supercharge configured, `basis` `supercharge`), the N2O regulator when
  it is not (`no_supercharge`), and the N2 regulator when the station does not
  know (`supercharge_unknown`, e.g. an RRLS); `basis` is null for the nitrogen
  set points (absent from an older station). The station decides the rule;
  the UI shows `message` in each section `sections` names (none: Fill &
  launch) and re-reads the list every 2 s while a section is open. A warning
  only; the station also posts it on the warnings channel.

### `PUT /api/station/parameters`

```json
{"expected_revision": 0, "values": {"n2o_regulator_set_psi": 650, "n2_bottle_psi": null}}
```

Only the changed values; `null` returns a parameter to its default. All or
nothing. 200 returns the list (as `GET`). Refusals are `{"error": "..."}`:
400 malformed or unknown id, 403 without the parameter's `edit_permission`,
409 stale `expected_revision` (adds `current`, the list now; the UI reloads),
422 out of range or not a whole number. Each change is a station message and
an entry in `GET /api/station/parameters/audit`
(`{entries:[{at_ms, by, id, label, from, to, reset}]}`).

### `GET /api/calibration_config`

Response type:

```json
{
  "capture_target_samples": 200,
  "fit_modes": [
    "best",
    "linear",
    "linear_zero",
    "parabolic",
    "parabolic_zero",
    "cubic",
    "cubic_zero",
    "quartic",
    "quartic_zero"
  ],
  "sensors": [
    {
      "id": "KG50",
      "label": "50kg",
      "data_type": "KG50",
      "channel": "ch0",
      "fit_color": "#f59e0b",
      "raw_label": "Raw",
      "expected_label": "kg",
      "formatter": {
        "precision": 7
      },
      "fit_modes": ["best", "linear", "linear_zero", "parabolic", "parabolic_zero"]
    },
    {
      "id": "IADC",
      "label": "Ox Tank Pressure",
      "data_type": "OX_TANK_PRESSURE",
      "channel": "iadc",
      "fit_color": "#a78bfa",
      "raw_label": "Raw",
      "expected_label": "psi",
      "formatter": {
        "precision": 7
      },
      "fit_modes": ["best", "linear", "parabolic", "quartic"]
    }
  ]
}
```

The backend reads this from `backend/config/calibration_config.json` by default, or from
`GS_CALIBRATION_CONFIG_PATH` when set. `fit_modes` at the top level defines the backend-supported
regressions. A sensor can override that list with its own `fit_modes`. The frontend must use these
backend-provided modes rather than hard-coding regression choices. A sensor may also provide a
`formatter` payload with the same shape used by the data tab so raw calibration values use the
same backend-defined precision. Optional `sender_id` names the board the sensor is read from
(GroundStation26 sends `"DAQ"` for `KG1000` and `KG50`): Live Raw, captures and the ADC
temperature then take only rows from that sender received within the last 2 s. Without it a
load cell is read from `DAQ` and any other sensor from any sender.

Optional `recalibrate_offset` (the kg sensors; GroundStation26 serves its station parameter
`recalibrate_offset_kg`, default 2): the Calibration Fit card suggests recalibrating when the
channel's re-zero offset, what its fit reads at its `zero_raw`, is larger
([calibration-fit-card.md](calibration-fit-card.md)). Without it no suggestion is shown.

Optional `repeat_points: true` keeps every capture, also several at the same known value: each point
then carries `direction` (`up` or `down`, from the previous capture) and `at_ms` (capture time, UTC
ms), and the point list shows how far a `down` point reads from the `up` point at the same value.
Without it a repeated value replaces its point. Optional `capture_limits`
(`rail_low`, `rail_high`, `max_spread`, `max_settle`, optional `outlier_floor` and
`refuse_unsteady`, in the stored unit, volts) checks each capture: a sample at or beyond a rail
refuses it (an omitted rail is not checked); a larger spread (median absolute deviation), a reading
still moving (first to last third) or more than 10 % outliers (outside 3.5 MAD, at least
`outlier_floor`, default 1e-6) keeps the point and warns, or refuses it with
`refuse_unsteady: true`. GroundStation26 serves these for the DAQ load cells for the input selected
now (AMP1, P5, AMP2, P6), together with `raw_label` (`mV` on P5 and P6) and
`input: {id, label, connector, needs_calibration}`; the page shows "Input: label, connector" under
the sensors and a warning when the input still needs a calibration. These served values are the
only capture limits the app uses: a sensor without them (an older station) is captured without
limits. Each capture first reads `/api/calibration_config` again, so it uses the limits of the
input selected on the station now; if that input changed since the page loaded, the page shows the
new input and the capture is refused until the operator captures again.
The first entry of a sensor's `fit_modes` is its default until a fit is saved.

`raw_label` is the reading's unit: `V` or `mV` show the reading (always volts on the wire) as
volts or millivolts for any data type; anything else shows it as a raw number. `expected_label`
is the calibrated unit (`kg`, `psi`).

Optional `store: {id, endpoint}` says the sensor's calibration is in another station document
than `/api/calibration`: the page loads it with `GET endpoint` (same shape as
`GET /api/calibration`: `version`, `revision`, `extra_channels`) and saves one channel with
`POST endpoint` (same body and refusals as `POST /api/calibration`). The page edits one document
at a time; sensors are locked while it has unsaved changes. GroundStation26 serves the HTFP's
channels this way (`/api/calibration/htfp`, its own revision).

The station decides which sensors are listed and how they are labelled: `requires_paired` (the
pairing kind of hardware the sensor belongs to) and `pressure_role_labels` are applied by the
station before it answers (a sensor of unpaired hardware is left out, the HTFP PT is labelled
for its current role, e.g. "HTFP Chamber PT"); the page renders `sensors` as sent and never
filters or relabels them itself.

Supported regression mode ids are:

- `best`
- `linear`
- `linear_zero`
- `parabolic` / `poly2`
- `parabolic_zero` / `poly2_zero`
- `cubic` / `poly3`
- `cubic_zero` / `poly3_zero`
- `quartic` / `poly4`
- `quartic_zero` / `poly4_zero`

### `GET /api/calibration`

Response type:

```json
{
  "full_mass_kg": 10.0,
  "ch0": { "m": 1.0, "b": 0.0 },
  "ch1": { "m": 1.0, "b": 0.0 },
  "iadc": { "m": 1.0, "b": 0.0 },
  "ch0_zero_raw": 0.0,
  "ch1_zero_raw": 0.0,
  "iadc_zero_raw": 0.0,
  "points": [
    { "kg": 5.0, "ch0_raw": 123.4 }
  ],
  "points_ch1": [
    { "kg": 25.0, "ch1_raw": 456.7 }
  ],
  "points_iadc": [
    { "expected": 300.0, "iadc_raw": 789.0 }
  ],
  "ch0_fit": {
    "type": "linear",
    "a": 1.0,
    "b": 0.0,
    "c": null,
    "d": null,
    "e": null,
    "x0": null
  },
  "ch1_fit": null,
  "iadc_fit": null,
  "extra_channels": {
    "aux_pressure": {
      "linear": { "m": 1.0, "b": 0.0 },
      "zero_raw": null,
      "points": [
        { "expected": 100.0, "raw": 123.4 }
      ],
      "fit": {
        "type": "linear",
        "a": null,
        "b": null,
        "c": null,
        "d": null,
        "e": null,
        "x0": null
      }
    }
  },
  "weights_kg": [0.0, 5.0, 10.0],
  "mcp_vref_v": 2.4,
  "mcp_vref_note": "",
  "mcp_vref_changed_ms": 0,
  "revision": 41
}
```

`revision` is the station's revision of this document; every write of the
calibration file adds one. A document without it (an older station or a cached
copy) is revision 0. `mcp_vref_v` is the DAQ MCP3564R reference (V) the
load-cell volts in the document are in, and `mcp_vref_changed_ms` the station
time it last changed (0: not since the field existed).

Legacy channels remain present for compatibility:

- `ch0` uses `points` with `{ "kg", "ch0_raw" }`
- `ch1` uses `points_ch1` with `{ "kg", "ch1_raw" }`
- `iadc` uses `points_iadc` with `{ "expected", "iadc_raw" }`

Future channels should use `extra_channels[channel_id]` with generic `{ "expected", "raw" }`
points plus `linear`, `zero_raw`, and `fit` metadata.

Frontend behavior notes:

- The frontend caches the last successful `/api/calibration_config` and `/api/calibration` responses per configured Ground Station URL and restores them on later offline mounts.
- If the backend disconnects after calibration data was already loaded, the calibration tab keeps showing the cached last-seen data instead of going blank.
- Unsaved frontend-only calibration edits are stored locally per Ground Station URL until saved or replaced by a newer successful backend save.
- The calibration UI includes a `Preserve regression when changing zero point` toggle. This only affects local frontend editing behavior; it does not change the request schema.

### `GET /api/calibration/inputs`

Every DAQ load-cell input setting the station has, so the page draws one control per setting
without knowing any input ([example](api-examples/calibration-inputs.json)):
`inputs[]` with `id` (the settings catalog id; the control is shown only when
`/api/station/settings/access` lists it), `label`, `endpoint`, `choices[]` (`value`, `label`,
`short_label` for status lines, optional `note` shown while selected), optional `note`, and
`status` (as `GET endpoint`). Choosing sends `POST endpoint` with `{"input": value}`; the reply's
`id` member must equal the value for the choice to count as confirmed. Only one input operation
runs at a time; calibration captures wait until it is confirmed. GroundStation26 serves
`kg50_input` (AMP2 / P6) and `kg1000_input` (AMP1 / P5); the defaults are P6 and P5. A station
without this route shows no input control.

### `GET /api/calibration/kg50_input`

```json
{"selected":"p6_differential","board_input":"p6_differential","board_age_ms":12,"state":"synced"}
```

`board_input` comes from the DAQ's own reports: `KG50` while it scans AMP2 and
tagged `DAQ_KG50_SELECTED` while it scans P6. `state` is `synced`, `syncing` or
`mismatch` (the board reports another input, and `mismatch` means for over ten
seconds) or `no_readback` (no report for three seconds, so `board_input` is only
the last value seen). The Ground Station's saved selection wins any mismatch and
is re-sent every two seconds until the DAQ reports it.

### `POST /api/calibration`

Request:

```json
{
  "channel": "ch1",
  "calibration": { "...": "the edited document, same shape as GET /api/calibration" },
  "revision": 41,
  "fitted_mcp_vref_v": 2.4
}
```

Only `channel` is saved; everything else comes from the station's current file.
`revision` is the revision of the document the edit started from and
`fitted_mcp_vref_v` that document's `mcp_vref_v`, the reference the points and
fit were captured and fitted at (the UI omits it only when the loaded document
had none). The response is the saved document, with the next revision.

Refusals (plain-text body for the operator):

- `409`: the station's revision is not `revision` ("Calibration changed on the
  station since it was loaded (loaded revision 41, station revision 42).
  Nothing was saved: reload the calibration and re-apply your changes."), the
  station's reference is not `fitted_mcp_vref_v`, or (for `kg50`) the 50 kg
  input changed. Also used for a refused edit (a point at the ADC rail) and
  closed admission; the UI treats a 409 as stale only when a fresh
  `GET /api/calibration` shows another revision, reference or input.
- `428`: no `revision` (a client from before revisions).
- `422`: no `fitted_mcp_vref_v` for `ch1` or `kg50`.

The station stamps the saved channel and thermal entry with
`fitted_mcp_vref_v`; it never substitutes or converts to the current setting.

### `POST /api/calibration/capture_zero`

Request:

```json
{
  "sensor_id": "ch0",
  "raw": 123.4,
  "capture_started_ms": 1767225600000,
  "revision": 41,
  "mcp_vref_v": 2.4
}
```

`revision` and `mcp_vref_v` (the reference of the document the reading was
taken against; required for KG1000/KG50) follow the `POST /api/calibration`
rules. A capture whose samples began before the reference last changed is
refused (409). The UI does not call this route.

Response:

- same shape as `GET /api/calibration`

### `POST /api/calibration/capture_span`

Request:

```json
{
  "sensor_id": "ch0",
  "raw": 345.6,
  "known_kg": 5.0,
  "revision": 42,
  "mcp_vref_v": 2.4
}
```

Same rules as `capture_zero`.

Response:

- same shape as `GET /api/calibration`

### `POST /api/calibration/refit`

A stub on current stations: it writes nothing (the revision does not move) and
returns the current document; the UI refits locally and saves.

Request:

```json
{
  "channel": "ch0",
  "mode": "best"
}
```

Response:

- same shape as `GET /api/calibration`

### `GET /api/vehicle_visualization`

Returns the backend-owned GLB model and live telemetry bindings used by the primary Dashboard and operator Mission
fallback. Relative asset URLs are resolved against the selected Ground Station.

```json
{
  "flight_phase_version": 1,
  "title": "Rocket",
  "model_url": "/assets/models/vehicle.glb",
  "renderer_url": "/assets/three/vehicle-renderer.js",
  "model_alt": "Single-stage rocket with aft fins",
  "camera_orbit": "",
  "phase_animations": {},
  "attitude": {
    "roll": null,
    "pitch": null,
    "yaw": null
  },
  "stages": [
    {
      "id": "stage-1",
      "label": "Single stage",
      "separation": null,
      "components": []
    }
  ],
  "ground_systems": [],
  "motions": [
    {
      "node": "motor-flame",
      "transform": "visible",
      "axis": [
        0,
        1,
        0
      ],
      "from": 0,
      "to": 1,
      "binding": null,
      "phase_values": {
        "*": 0,
        "Ascent": 1
      }
    },
    {
      "node": "drogue-parachute",
      "transform": "scale",
      "axis": [
        1,
        1,
        1
      ],
      "from": 0.001,
      "to": 1,
      "binding": null,
      "phase_values": {
        "*": 0,
        "Descent": 1
      }
    },
    {
      "node": "main-parachute",
      "transform": "scale",
      "axis": [
        1,
        1,
        1
      ],
      "from": 0.001,
      "to": 1,
      "binding": null,
      "phase_values": {
        "*": 0,
        "Reefing": 1,
        "Landed": 1,
        "Recovery": 1
      }
    }
  ]
}
```

Telemetry bindings accept `data_type`, optional `sender_id`, `index`, optional `scale` (default
`1`), and optional `offset` (default `0`). Supported component kinds include `motor`, `fin`,
`gimbal`, `air_brake`, `tank`, `propellant`, `parachute`, and `link`. Unknown kinds remain visible
as generic systems. `phase_animations` values must match named animation clips in the GLB.

The JSON above is the current stock single-stage configuration; placeholder custom control-surface
bindings below illustrate other backend profiles, not sensors present on the current rocket.
The GLB response must be browser-readable. Scoped backend asset tickets avoid requiring bearer
headers on model requests. The frontend loads the offline `/assets/three/vehicle-renderer.js`
module and its bundled Three.js dependencies; no public CDN is required. `renderer_url` is a
compatibility field, not an override used by this frontend. Configuration adds
`motions`, each with `node`, `transform` (`rotate`, `translate`, `scale`, `visible`), `axis`,
`from`, `to`, optional telemetry `binding`, and `phase_values`. Values are normalized 0–1;
rotation endpoints are degrees. Bound telemetry older than five seconds is unknown, not a
fabricated state. Named nodes must exist in the GLB. For example:

```json
{"node":"fin-pivot-0","transform":"rotate","axis":[1,0,0],"from":-30,"to":30,
 "binding":{"data_type":"FIN_POSITION","index":0,"scale":0.016666667,"offset":0.5},
 "phase_values":{}}
```

The data type above is illustrative: backend administrators bind actual firmware signals in
the stage-model directory `_presentation.json`; there is no user-facing binding editor.
`POST /api/vehicle_visualization` remains available for backend administration and returns
`{"saved":true}`; it requires configuration/hardware permission, not just a stream role.
Existing PUT clients receive 204. Phase clips and node motions are interpolated, including
parachute, gimbal, aft-fin and GSE level nodes. The stock rocket is single-stage (`stage-1`)
with no upper fins or airbrakes. Other backend vehicle profiles can still be multi-stage.

### Dashboard and viewing modes

Dashboard opens on the model and a cycling telemetry bar; there is no separate Vehicle tab.
Settings → General → Viewing mode → Ground Station view restores the instrument/control view
on the current device. Streamer is available in the same settings section to any viewer;
it does not require a stream-manager role. Exit streamer returns to Dashboard.

`GET /api/dashboard_status` requires viewing access and returns `{phase,t_clock,stats}`.
Each stat is `{label,value,unit,precision}` with bindings resolved by the backend; missing or
older-than-five-second values are null. The live dashboard and delayed streamer bars cycle
three fields every five seconds, retaining state and T clock. Default backend fields include
RF GPS altitude/latitude/longitude, calibrated tank pressure, fill mass and fill percentage.
The streamer uses the same fields from delayed snapshots, never from this live endpoint.

### `GET /api/live_streams`

```json
{
  "title": "Flight Test 1",
  "default_stream_id": "pad-wide",
  "program_url": "/api/media-assets/program?ticket=EXAMPLE_PROGRAM_TICKET",
  "can_manage_stream": true,
  "can_preview_live": true,
  "streams": [
    {
      "id": "pad-wide",
      "label": "pad-wide",
      "url": "/api/media-assets/streams/pad-wide?ticket=EXAMPLE_PAD_WIDE_TICKET",
      "kind": "webrtc",
      "poster_url": "",
      "online": true
    },
    {
      "id": "tower",
      "label": "tower",
      "url": "/api/media-assets/streams/tower?ticket=EXAMPLE_TOWER_TICKET",
      "kind": "webrtc",
      "poster_url": "",
      "online": true
    },
    {
      "id": "onboard",
      "label": "onboard",
      "url": "/api/media-assets/streams/onboard?ticket=EXAMPLE_ONBOARD_TICKET",
      "kind": "webrtc",
      "poster_url": "",
      "online": false
    }
  ],
  "stats": [
    {
      "label": "Altitude",
      "binding": {
        "data_type": "GPS_DATA",
        "sender_id": "RF",
        "index": 2,
        "scale": 1,
        "offset": 0
      },
      "unit": "m",
      "precision": 1
    },
    {
      "label": "Tank pressure",
      "binding": {
        "data_type": "PRESSURE_TRANSDUCER_CALIBRATED",
        "sender_id": null,
        "index": 0,
        "scale": 1,
        "offset": 0
      },
      "unit": "psi",
      "precision": 1
    }
  ],
  "broadcast": {
    "label": "Flight Test 1",
    "featured_stream_id": "pad-wide",
    "hidden_stream_ids": [],
    "layout": "hero",
    "delay_seconds": 10,
    "revision": 1
  }
}
```

The example is a manager response with a customized two-stat profile. The backend's empty/missing
profile defaults contain six fields; the matching [viewer response](api-examples/live-streams-viewer.json)
omits preview URLs. All `EXAMPLE_*_TICKET` values are placeholders, not usable credentials.

`broadcast.layout` accepts `hero` (featured camera), `grid` (cameras), `model`
(model only), and `grid-model` (cameras plus one model tile). Model choices use the
same stream-management authorization as other broadcast changes. In camera-only
layouts a model appears only when there are no available cameras; camera buffering
does not insert a model. Dashboard live-camera cards use the scoped preview URLs
and `can_preview_live`, and persist only camera IDs and presentation settings.

`kind` may be `video` (browser-supported media/HLS), `iframe` or `webrtc` (backend-hosted player),
or `mjpeg`. Multiple online streams become selectable camera angles. When none plays, the
program shows its vehicle artwork and valve panel. The Dashboard itself has no model.
Mission Live and Settings → Streamer embed `program_url`, a delayed HLS program with matching delayed telemetry, banner and camera
layout. The program buffers rather than falling back to live data. Only Mission Live, for an
operator, covers the program's video area with the live System overview while the program shows no
camera, when the station serves a diagram (`GET /api/diagrams`; see
[media-and-dashboard.md](media-and-dashboard.md)); the program itself is unchanged. Scoped expiring URLs support media
elements without bearer headers. The T−/T+ clock appears in the dashboard status bar and Mission
data banner. The streamer program receives `telemetry.t_clock`, formatted at the delayed snapshot
time, and shows an unknown value while buffering; it must not substitute the live launch clock.
Viewer responses omit live previews; managers and hardware
operators get live WebRTC previews. Clients use the returned capability flags as authoritative.

### `POST /api/live_streams/control`

Request and response use the `broadcast` object shown above. Account/session `roles` contains
`stream_master` or `stream_admin`; `session_type` is not a role. Legacy explicit `StreamControl`
grants remain supported unless the account has `stream_viewer`. These roles do not grant hardware
commands. The backend increments and persists `revision`, returns 403 for unauthorized callers,
409 for stale revisions, and 400 for invalid delay limits. `delay_seconds` is a server-enforced
minimum of 3–60 seconds (default 10); playback adds about 2.5 seconds of buffering plus jitter.
Managers cut the current delayed program while previewing live footage. Camera switches fade
over 550 ms; hidden cameras are removed. Delay changes rebuild buffers without a live fallback.
The program preloads up to eight visible angles and requires H.264/Media Source Extensions.

### `GET` / `POST /api/stream-roles`

Stream-admin-only role management. GET returns sanitized `{username, roles, disabled}` accounts.
POST accepts `{"username":"producer","stream_master":true}` (false revokes) and returns
`{"saved":true}`. The backend rechecks roles on every request and schedules closure of tracked
live previews on revocation, unless the account retains operator/admin access. Role changes
never broaden hardware command permissions. Bootstrap the first trusted admin by adding
`"roles":["stream_admin"]` to an existing account in `backend/users/users.json`, with
`permissions.view_data:true`; administrators cannot be created through this endpoint.
The manager UI is in Mission → Stream controls → Broadcast studio → Stream manager roles.

### `GET /api/layout`

This is the largest payload in the frontend contract. It controls tab visibility, actions, data labels, chart behavior, state widgets, board placeholders, theming, and battery estimation settings.

Theme behavior notes:

- Ground Station-provided theme colors are only used when the user selects the `backend` preset, labeled as the Ground Station theme in the UI
- built-in presets such as `default`, `light`, `sunset`, `forest`, and `high_contrast` come from the app's compiled theme catalog
- operators can edit built-in theme presets in [`assets/themes/presets.json`](../assets/themes/presets.json), which is compiled into the app during build

A minimal valid example is provided in:

- [`docs/api-examples/layout.minimal.json`](api-examples/layout.minimal.json)

A richer example is provided in:

- [`docs/api-examples/layout.full.json`](api-examples/layout.full.json)

Important enum values used by layout:

- `connection_tab.sections[].kind`: `board_status`, `latency`
- `state_tab.states[].sections[].widgets[].kind`: `board_status`, `summary`, `chart`, `valve_state`, `map`, `actions`
- `value formatter kind`: `number`, `integer`
- `data chart scale mode`: `shared`, `per_series`
- `data display filter kind`: `raw`, `time_average`, `low_pass`, `high_pass`, `exponential_average`, `median`, `min_max`, `deadband`, `rate_limit`

Generic layout behavior:

- `network_tab.expected_boards` accepts any non-empty sender id. The frontend no longer restricts this to a fixed board list.
- `data_tab.tabs[].chart.enabled` controls whether a telemetry type should render a graph. GPS or boolean telemetry should disable charts in layout instead of relying on frontend data-type names.
- `data_tab.default_display_filter`, `data_tab.tabs[].display_filter`, `data_tab.tabs[].subtabs[].display_filter`, `chart_groups[].display_filter`, `summary_items[].display_filter`, and `chart_series[].display_filter` describe UI-only display filters. Raw telemetry is still kept and cached unmodified.
- display filters use `{ "enabled": bool, "kind": "...", "window_ms": optional, "cutoff_hz": optional, "alpha": optional, "deadband": optional, "max_rate_per_sec": optional }`. Use `time_average`, `median`, or `min_max` with `window_ms`; use `low_pass` or `high_pass` with `cutoff_hz`; use `exponential_average` with `alpha`; use `deadband` with `deadband`; use `rate_limit` with `max_rate_per_sec`.
- Data display filters, how the frontend applies them: one filter per telemetry source (`data_type`, every sender filtered apart). With nothing saved on the device it is the station's: the most specific of `summary_items[]` / `chart_series[]`, `chart_groups[]`, the subtab and the tab `display_filter`, else `default_display_filter`. A choice saved on the device for a data group (Settings → Client → Data, below) wins over the station's for every source that group shows (its tab, its subtabs' `data_type`s, and the `data_type`s of its summary items, chart groups and chart series); explicit `raw` turns the station's filter off. A source shown by more than one group takes the first group's filter in layout order (a device choice before any station filter). A disabled filter or `raw` is unfiltered; a missing or invalid parameter takes the default (`window_ms` 500, `cutoff_hz` 8, `alpha` 0.25, `deadband` 0.1, `max_rate_per_sec` 10).
- Filtered: the Data tab's charts, readouts and sensor overviews and the dashboard's telemetry cards (live value and 60 s trend). `state_tab` widget `chart_series[].display_filter` is not read. Not filtered: min/max extremes, the dashboard's launch aggregate, raw streams, calibration, alerts and gates, exports, recordings and the watch: they read the raw values. A changed choice or parameter applies at once, without reload: charts redraw from the kept history and readouts restart their filter from it (a redraw waits while the page is hidden). Filters: `time_average`, `median` (window by receipt time), `min_max` (midpoint of the window's minimum and maximum), `low_pass` and `high_pass` (first order, exact for the sample spacing, so a sparse stream reads its samples), `exponential_average` (per sample), `deadband` (holds until the value moves more than the band), `rate_limit` (per second). A gap over 5 s or a clock step back starts a filter afresh.
- the settings UI calls layout-provided filter values "Groundstation default". Settings → Client → Data shows one drop-down per data tab: "Groundstation default (<kind>)" first (with the layout's parameters shown read-only; "Per view" when the tab sets none and its subtabs set different ones), then each filter kind. Operators can leave each data type on the groundstation default or override the filter kind and numeric parameters locally (saved on the device as `gs26_data_filter::<tab id>` and `gs26_data_filter_param::<tab id>::<param>`; no key means the groundstation default).
- `data_tab.tabs[].boolean_labels` and `channel_boolean_labels` control boolean value rendering. The frontend does not infer boolean rendering from a hardcoded telemetry id.
- `data_tab.sender_split_data_types` lists telemetry `data_type` values that should maintain separate chart caches per `sender_id`. Leave it empty for single shared charts.
- `data_tab.tabs[].chart_groups[]` can plot a subset of channels from the current tab with `channels`, `labels`, and `scale_mode`.
- `data_tab.tabs[].chart_groups[].chart_series` can plot lines from multiple telemetry data types in one graph. Each item uses `{ "data_type": "...", "index": N, "sender_id": "optional", "label": "..." }`. Multi-line `chart_series` are rendered as explicit per-series lines so lower-range series remain visible. Set `sender_id` when the backend publishes sender-split data for that telemetry type.
- `data_tab.tabs[].subtabs[]` can override `data_type`, `sender_id`, `channels`, `chart_groups`, and `summary_items`. If `chart_series` is omitted, the frontend can infer chart series from matching `summary_items` labels.
- `data_tab.tabs[].subtabs[].live_ingest_status` (optional) names an external board's live ingest (`"HTFP"`): the subtab shows that stream's status card above its values, from `GET /api/ingest/live/<board>` polled once a second while the subtab is open and the page visible (connected / stale / never connected, clock skew, pressure role, `kg50_absent`, refused batches and totals, `tank_pressure_source` / `chamber_pressure_source` with their reasons, `chamber_stand_in`, `stream_id`, the current gap `current_gap_ms` and the last gap `last_gap` with its backfill, refusals per reason `refused_by_code`, the station's `recorder_queue`, and `simulated`: a SIMULATED badge and notice).
- layout validation rejects duplicate data tab ids, empty labels, incomplete fill-target metadata, known `chart_series` indexes outside the referenced data type's channel count, and chart groups that reference channels outside their tab/subtab channel list.
- `state_tab` `valve_state` widgets must provide `data_type` and `valves`; the frontend no longer assumes a fixed valve telemetry id or fixed valve labels.
- `state_tab.states[].sections[].value_layout` can be `auto`, `horizontal`, or `vertical`. Use `horizontal` for telemetry value cards that should flow across the row.
- `state_tab` widgets can set `"full_width": true` to span the full section grid. This is intended for charts under horizontally arranged summary fields.
- `state_tab` chart widgets can use either `data_type` for a normal single telemetry chart or `chart_series` for explicit multi-line charts. Multi-line `chart_series` use compact per-series scaling so every configured line remains visible, and each series can include `sender_id` to target a sender-specific chart cache.
- after any WebSocket reconnect, the frontend reseeds telemetry/history from `/api/recent` and preserves live rows received during the reseed. A reseed retired mid-flight by a newer owner (another reconnect, a display clear, a clock reset) applies nothing and is re-run with the current owner, so the newest reseed always completes; a failed `/api/recent` (network, truncated body) is retried with jittered back-off even when older rows are still on screen.
- a body cut short by a dropped connection is a truncated transfer (retried), not a decode error; the frontend reads `/api/recent` against `Content-Length`. A stream that ends without TLS `close_notify` after the full `Content-Length` is accepted.
- the visible rolling telemetry window is currently pruned by local receive time rather than packet/network timestamp so delayed packets do not incorrectly evict recent on-screen history.
- operators can configure two separate telemetry timeline settings locally: `Keep recent data` controls how much recent telemetry is retained in memory/cache, and `Show charts for` controls how much of that retained telemetry the charts display at once.
- both timeline settings accept either preset buttons or custom minute values from `5` to `60`, with the chart window automatically clamped so it cannot exceed the retained duration.
- frontend WebSocket status is driven by both explicit connect/close events and observed live traffic. If live WebSocket messages resume after a platform sleep/network transition, the frontend restores the connected state even if the original open-event bookkeeping was missed.
- if the frontend sees no WebSocket activity for a short watchdog interval while the socket still appears connected, it marks the connection disconnected and starts a reconnect cycle. OS network-change events (browser online/offline, the Apple network path monitor, Android's default-network callback) wake the reconnect wait at once. A "network is unreachable"/"no route to host" failure is shown once as the device's network being down.
- native builds persist the layout per Ground Station URL plus a compact telemetry snapshot and map state locally. If the configured backend cannot be reached on startup or after a failed connect attempt, the frontend opens the dashboard with cached layout/data/GPS/map state instead of blocking on the connection screen. If there is no valid cached layout for that configured URL, the app shows the connection failure page.
- when the backend is reachable, `/api/recent` is treated as the source of truth for the telemetry cache and overwrites the cached telemetry snapshot. Cached telemetry is only used as startup/offline fallback.
- the dashboard reload button refetches `/api/layout` and reapplies the result to the current dashboard session. Cached layout is only used when live layout fetch fails.
- clear-cache controls are split in the Settings UI `Maintenance` tab: data cache only, data plus map tile cache, and all caches including layout/settings.
- the Settings UI `Maintenance` tab also includes `Clear Current Data`, which clears current visible telemetry plus the persisted telemetry cache without forcing a reconnect or reseed.
- the Settings UI `Maintenance` tab also shows rotating frontend debug logs. Operators choose an individual log artifact before using the platform-specific action: `Download Logs` on web, `Share Logs` on mobile, or `View Logs` on desktop.
- frontend debug logs intentionally omit location coordinates, telemetry payload dumps, passwords, and auth tokens. They are meant to capture UI actions, runtime events, connection transitions, and similar debugging context.
- vehicle bindings (all optional; each absent one keeps the built-in SEDS value): `gps` `{data_types[], lat_index, lon_index, alt_index}` says which rows are GPS fixes (map, vehicle view, replay track and terrain, watch rocket target); `watch_items[] {id, channels:[{data_type, sender_id?, index}]}` rebinds watch items by id; `actions_tab.controls[] {cmd, label}` names controls that are not layout buttons (the HITL interlock toggles); `actions_tab.fill_target_fluids[] {id, label}` lists the `/api/fill_targets` fluids to edit, in order, with their names.
- state summary fill targets support explicit `fill_target_fluid` (any fluid id string) and `fill_target_kind` per item. Current legacy inference also exists for `OX_TANK_PRESSURE[0]` and `LOADCELL_WEIGHT_KG[0]`, and for those legacy cases the frontend chooses nitrogen vs nitrous target mass/pressure from the current flight state.
- the valve board's oxidiser tank PT is `OX_TANK_PRESSURE` (f32, psi). It was `FUEL_TANK_PRESSURE` before 2026-11; the backend serves every live, history, replay and export row, layout and calibration config under the new name, and the client also maps the old name when it loads its own saved state (telemetry cache, layout cache, custom dashboard cards, selected data tab, cached calibration layout) and on row ingress (`TelemetryRow::refresh_interned_ids`).
- `LOADCELL_WEIGHT_KG` and `LOADCELL_FILL_PERCENT` should be published by the backend as real derived telemetry. The frontend no longer fabricates calibrated loadcell or fill-percent chart/label data from raw `KG1000`.
- `LOADCELL_FILL_PERCENT[0]` is expected to use the active fill target for the current flight state. Current frontend/backend behavior is nitrogen target during `PreFill`, `FillTest`, and `NitrogenFill`, and nitrous target otherwise.
- when `/api/fill_targets` changes, frontend loadcell fill-percentage displays are recomputed immediately from the latest calibrated mass plus the current fill-target snapshot.
- calibration sensors, labels, colors, telemetry data types, channel ids, and regression choices come from `/api/calibration_config`.

Main tab ids recognized by the frontend:

- `state`
- `connection-status`
- `map`
- `actions`
- `calibration`
- `mission` (legacy alias: `live-stream`)
- `vehicle`
- `notifications`
- `warnings`
- `errors`
- `data`
- `network-topology`
- `detailed`

### `GET /api/i18n/catalog?lang=<code>`

Response type:

```json
{
  "lang": "es",
  "translations": {
    "Warnings": "Advertencias",
    "Errors": "Errores"
  }
}
```

### `POST /api/i18n/translate`

Request:

```json
{
  "target_lang": "es",
  "texts": ["Warnings", "Errors"]
}
```

Response:

```json
{
  "lang": "es",
  "translations": {
    "Warnings": "Advertencias",
    "Errors": "Errores"
  }
}
```

## FlightForge worker messages

The station adapter must supply the negotiated `system.hello` result and the public `system.describe` response. A user with `run_simulations` can use `motors.list`, `motors.get`, `job.validate`, `job.submit`, `job.watch` and `job.cancel`. Private results use `runs.get`. A viewer can use `runs.results` and `runs.series` for public results. Compare reads each selected run ID separately, so identical display names remain distinguishable.

The shared UI accepts JSON-RPC 2.0 replies with the request ID and public errors in `error.data.text`. Job notifications carry an increasing event number. The station-facing HTTP or WebSocket route has yet to be specified. The local browser example supplies invented replies to the same view.

`runs.list` uses a search string, sort order and an opaque cursor. The UI selects each row by run ID. Metadata edits require `run_simulations`; `runs.update` uses the expected revision and `runs.delete` uses the explicitly selected ID. `settings.get` returns values and a revision. A user with `simulator_settings` may save edited values through `settings.set` with that revision. The station supplies field limits and refusal reasons.

## WebSocket Inbound Messages

The frontend deserializes inbound WebSocket messages as a tagged enum:

```json
{
  "ty": "Telemetry",
  "data": {
    "timestamp_ms": 1750000000000,
    "data_type": "GPS",
    "sender_id": "FC",
    "values": [42.9586, -78.8119, 1200.0]
  }
}
```

Supported `ty` values:

- `Telemetry`
- `TelemetryBatch`
- `FlightState`
- `LaunchClock`
- `Warning`
- `Error`
- `AlertAckState`
- `BoardStatus`
- `NetworkTopology`
- `Messages`
- `Notifications`
- `ActionPolicy`
- `FillTargets`
- `RecordingStatus`
- `NetworkTime`

Examples are available in:

- [`docs/api-examples/websocket-messages.json`](api-examples/websocket-messages.json)

Payload notes:

- `Telemetry` payload is one `TelemetryRow`
- `TelemetryBatch` payload is `TelemetryRow[]`
- `FlightState` payload is `{ "state": "<string>" }`
- `LaunchClock` payload is the same shape as `GET /api/launch_clock`
- `Warning` and `Error` payloads are `{ "timestamp_ms": <i64>, "message": "<string>" }`
- `AlertAckState` payload is `{ "warning_ack_timestamp_ms": <i64>, "error_ack_timestamp_ms": <i64> }`
- `BoardStatus`, `NetworkTopology`, `Messages`, `Notifications`, `ActionPolicy`, `FillTargets`, `RecordingStatus`, and `NetworkTime` reuse the same shapes as their HTTP endpoints

## Implementation Advice

- Start with empty-but-valid data for noncritical routes.
- Keep route names and casing exact.
- If auth is not implemented yet, return an anonymous session from `/api/auth/session` and accept no-op login/logout.
- If you are prototyping, implement `/api/layout`, `/api/recent`, `/flightstate`, `/api/gps`, and WebSocket first. That gives you the fastest end-to-end feedback.

## Current presentation examples

See [example index](api-examples/README.md) for the single-stage model, manager/viewer
streams, server-resolved dashboard status, delayed program state, and role API bodies.
The backend's `docs/frontend/examples/` contains byte-identical media examples. Update
both repositories together when changing these shapes. `/api/dashboard_status` polling
is about 500 ms plus request time; the program polls every 500 ms plus request time,
preloads at most eight visible cameras, and retains delayed telemetry for up to 90 s.

### GSE ground setup and confirmation

Ground setup appears in both Dashboard/state and Mission before Launch and disappears
from Launch through flight/recovery. It includes the equipment scene, status, checklist,
and only two numeric settings: nitrogen maximum pressure (`nitrogen_target_psi`) and
`pressure_step_psi` (positive, default 50 psi; final step capped at the target).
`pressure_ceiling_psi`, `maximum_zero_offset_psi`, and `grouped_panel` remain
backend-owned configuration, preserved by UI saves. Missing safety limits still
disable automation.

The Actions tab retains its prior controls; GSE sequence actions are in the main button
section alongside manual controls, not embedded in ground setup. The dry self-test
confirmation checkbox must be checked, and all backend action-policy gates must pass.

- `GET /api/gse/config`, `GET /api/gse/status`: ViewData.
- `POST` / `PUT /api/gse/config`: SendCommands, saves full configuration.
  Outside a quiet ground phase the body must also carry
  `"actions_unlocked": true` (as for `POST /api/fill_targets`), else 409.

#### GSE configuration fields

The UI edits these `/api/gse/config` fields only when the GET response carries
them; a missing field is hidden and never sent, so older stations keep their own
values. Everything else in the document, including unknown fields, is sent back
unchanged.

| Field | Meaning | Station default | Client check (station decides) |
| --- | --- | --- | --- |
| `launch_mass_min_kg`, `launch_mass_max_kg` | Inclusive nitrous mass window that permits plumbing retraction, Launch and the first Supercharge. Absolute, not relative to the fill target; the fill target stays the automatic cutoff and hold level. HITL skips it along with the rest of the operational Launch gate. Also carried by the paired `mission/gse_limits` document. | 4.0 / 9.0 kg | both finite, 0 < min < max |

The UI shows the values the station sends and has no built-in default for them.
- `POST /api/gse/self-test-confirmation`: `{"confirmed":true}` or false, echoes the
  object. Requires SendCommands and ValveSelfTest authorization; 403 otherwise.
  Returns 409 during active sequences or for unlock after nitrogen testing starts.
  Confirmation is consumed by testing and is not persisted on backend restart.

The checkable/resettable ground checklist is stored locally per ground-station URL.
It is an operator reminder, not shared execution state, certification or an interlock.

### Streamer model fallback and compact navigation

Normal tab navigation stays in one horizontally scrolling row, including narrow
screens. Streamer mode does not render header/tab navigation at all; Exit streamer
remains available. Without active/decoded video, the backend-selected GLB fills the
scene. With video, a basic single-stage 2D rocket is shown in the corner.

`/api/media-assets/program/state` adds static `model` configuration (the vehicle
schema, including scoped asset URL). `telemetry.model_state` contains resolved
`motions` with nullable `value`, `attitude` in pitch/yaw/roll degrees, `orbit`, and
`clip`, sampled into the same delayed history as phase/stats/T clock. Missing delayed
state uses neutral/unknown visuals, never live values. A camera relay outage can still
return model/telemetry state. The full-size WebGL model is unmounted while video plays.
# Model scene and HITL action updates

Mission Live ground setup is status/settings/checklist only. Its secondary GSE
model is not mounted or synchronized; the main media/model area owns visualization.
This is a presentation change and does not change backend contracts.

HITL layouts now include `ToggleGroundStationControl` ("Ground station control"),
an illuminated command toggle whose default is ON. Read enabled/actuated state
from `action_policy.controls`; do not persist or infer it in the client. It enables
main-sequence target/plateau cutoff for one-button Start Fill. OFF requires operator
stopping; pressure and sequence interlocks remain enforced. Automatic cutoff uses
Pause Fill and awaits valve acknowledgements, not a simulated frontend valve state.

Connection recovery: the backend's one-second network-time messages serve as
activity heartbeats. Both transports reconnect/reseed after 15 seconds without
incoming activity; native sends are limited to five seconds and never replayed.
Browser HTTP GETs abort after 15 seconds (300 seconds for large recent-history
transfers). WebSocket callbacks are detached and released at teardown, and
old-epoch callbacks cannot enqueue live telemetry. Disconnected controls remain
subject to existing authorization and backend interlocks.

The pinned Tao 0.34.8 patch in `vendor-tao` runs iOS event observers in common
run-loop modes, including tracking mode. See its patch note for the required
physical-device scrolling/background/resume validation.

Calibration labels are **New sequence** / **Continue existing**, with direction
options **Low to high** / **High to low**. Both use the same editable mass and
point-update workflow. Starting a new sequence preserves the prefilled mass;
only its first capture replaces existing data, including in high-to-low mode.
Zero captures remain fixed at 0 kg. Calibration wire endpoints are unchanged.
Direction selection never sends a calibration POST or clears points. The
high-to-low dialog includes **Finish at zero…** then **Capture Zero**; this
records the final unloaded measurement without shifting previous raw samples.
Only explicit **Save** publishes changes. A delayed save response is applied
only if the local calibration still matches the submitted snapshot.

Vehicle and delayed program model configuration now include `ground_model_url`.
The bundled site GLB shows tanks, manifold, tower and rocket before launch; Launch
and later phases use the rocket-only `model_url`. Streamer mode selects using the
delayed phase. Separate Dashboard/Mission viewer instances have independent IDs.
Empty stage cards are hidden, and the Mission data bar uses a responsive horizontal
grid (wrapping on narrow screens).

Sequence actions lead the Actions panel; Igniter and Igniter Sequence are grouped
with manual valves. Only Valve Self-test uses its confirmation checkbox. HITL
sequence request buttons follow the manual-button interlock, but every request
still passes normal backend pressure, state, and safety checks before actuation.
Rejected starts produce notifications. Regular/test-fire button availability is
still sequenced; backend pressure ceiling and PT-offset limits remain mandatory.

Enabled GSE sequence buttons illuminate in both Actions and State panels. HITL
accepts sequence requests in Startup, Idle, PreFill, FillTest, NitrogenFill,
NitrousFill and Armed when the valve/button interlock permits; launch, recovery
and abort states remain blocked. Enabled means a request can be made, not that
its pressure prerequisites have passed or its valves are actuated.

Calibration initialization is a mount-scoped future, not a reactive reload
effect. Hooks execute even while the sensor layout is empty. Background refresh
responses must not replace edits made while the request was in flight.

Notification snapshots are idempotent state, not new events. The frontend tracks
seen `(id, timestamp_ms)` identities per backend across reloads, deduplicates
snapshot/history entries, and does not replay already-seen transient toasts or
locally dismissed entries. Persistent unresolved alerts remain visible but are
not marked newly unread on reload. Routine GSE pause/cancel/pass/self-test
completion notices are transient; sequence faults remain persistent. The wire
schema is unchanged. Clearing local app storage resets replay tracking.

Normalized charts reserve space for every horizontal per-series scale label.
On narrow screens the chart panel scrolls horizontally, preserving a minimum
160 px plot width instead of clipping labels or collapsing the plot. Both scale
label orientations retain an explicit chart height. No backend contract changes.

### Dedicated stream devices and replay

Mission/stream viewer mode mounts only the program player; stream-manager mode
mounts only broadcast management and preview. Neither shows mission warnings,
notifications, status widgets or GSE controls. A stream-viewer-only account stays
in the player and can sign out. Other users leave with **‹ Back to …** (the
page they came from), or **Exit stream mode** when the Streamer setting is on.

`POST /api/live_streams/control` accepts `replay: null` to return live, or a replay
object alongside the existing broadcast fields and current `revision`:

```json
{"id":"","duration_seconds":20,"speed":0.25,"cameras":[{"id":"pad-wide","x":50,"y":50,"zoom":1}],"started_at_ms":0,"source_end_ms":0}
```

The server fills replay ID and timestamps. Select 1–8 cameras, 1–20 seconds and
speed 1, 0.5 or 0.25. Camera order is display order. Pan is 0–100%; zoom is 1–3.
Replay is taken from the audience timeline, independently of the live layout.
Camera selection may include a camera hidden from the live program. Retaining
an active replay ID lets the operator reorder/reframe its captured cameras
without resetting time; duration/speed/new source changes require a new replay.
Playback automatically returns live. Voice chat is muted during replay;
selected camera sound follows playback speed. Viewer accounts cannot control it.

Source telemetry snapshots are retained with each replay so slow motion does not age them out of the live ring (up to 128 snapshots per clip). Missing historical telemetry stays unavailable rather than showing current values.

Encoded clips are frozen on station disk (256 MiB per clip; two retained clips,
plus one in-progress capture), preserving footage while live HLS advances.
Insufficient/discontinuous footage is rejected. Failed capture does not publish
a new program. Clip access requires a camera-scoped ticket or authorized session.
A service restart returns to the live program rather than resuming old replay.

The layout response includes `test_fire_mode`, set by the backend build mode.
Flight dashboards/programs hide GSE fill data from Launch onward. Test-fire
retains it and shows calibrated 1000 kg load-cell thrust in newtons (kg × 9.80665).
Recorded/calibrated sensor values remain in their original units.

The layout response also includes `live_diagram`: the System overview view for the
mode it is served in (`flight` in normal, HITL and testing; `test_fire`;
`ground_test` in an integrated ground test), resolved by the station from the
layout file's `live_diagrams` map (mode → view id). See
[live-diagrams.md](live-diagrams.md).

Flight-state wire codes follow the flight computer: `11` is `Descent`, `12` is `Reefing`, and `13` is `Landed`. Layout, vehicle and rundown phase maps returned by the backend include `flight_phase_version: 1`. Saved maps without that field are converted on read, preserving their original numeric phase meaning; this requires no database migration. Vehicle and broadcast mutations require `flight_phase_version: 1` in the vehicle or rundown object. Requests from an older UI that drops this field are rejected without changing saved settings; reload the updated UI before editing. New clients preserve the returned version when editing a map and omit version 0 when talking to older backends.

## Apogee planner (Settings → Flight)

`GET /api/apogee_planner` serves everything the planner panel shows; the UI
adds nothing of its own. A plan (`POST /api/apogee_planner/compute`) is the
N2O fill mass and supercharge pressure for the target apogee, from the
station's weather (forecast with winds and temperatures aloft, cached, FC
barometer, or manual entry), its archive fires (`fit_fire_ids` narrows them)
and its vehicle (the default or an imported `.ork`, with its recovery). The
panel shows the band factor by factor, the landing zone ("Show trajectory and
landing zone on the map" fetches `GET /api/flight_plans/{landing_zone.flight_plan_id}`
and draws it on the Map tab), the OpenRocket check, and the station limits.
"Set as fill targets…" (`POST /api/apogee_planner/apply {plan_id}`) is enabled
only when a manual fill-target edit would be (command permission; Actions
enabled when the layout requires it) and the station's `apply_preview.allowed`
is true; its confirmation lists old → new, every warning, the station's supply
warning the new nitrous pressure target would raise (`apply_preview.supply_warnings`,
the station's wording) and the plan it came from. The regulator set pressures it
plans against are the station parameters; changing one makes the plan stale and
the station refuses to apply it until it is computed again. Shapes: [backend-contract.md](backend-contract.md) section 5.8.1; the
station's documentation: GroundStation26 `docs/apogee-planner.md`.

## Launch weather (Settings → Flight → Apogee planner)

`GET /api/launch_weather` serves the station's one launch plan (date and time
with its offset, a saved place or typed coordinates, typed values) and the
weather it pulled for that hour: the status, the service and endpoint
(forecast ahead, archive for old days), the hour, the fetch time, every
surface value with its source and the wind profile. The card shows it as sent
and reads it when shown and after a save. Editors (`can_edit`) save with
`PUT /api/launch_weather {expected_revision, plan}` (`plan` null clears it);
the station's `error` is shown on a refusal (400 invalid plan, 403, 409 stale
revision). Viewers see the same card without inputs. Advisory: predictions
only. Shapes: [backend-contract.md](backend-contract.md#launch-weather).

## Configured station preferences

The ordinary station parameter catalog may add numeric or whole-number controls under `site.*`. A row can declare a finite set of labeled numeric choices, including a 0/1 switch. Use its stable `id`, the original value revision and the opaque `schema_revision` in a `PUT /api/station/parameters` following an explicit user save. The matching request member is `expected_schema_revision`. Only the server's `editable` rows can be written. After success, read `GET /api/station/parameters` again. Display a returned refusal, schema problem or saved-value explanation as supplied. An app talking to an older station keeps its existing parameter forms. [Wire example](backend-contract.md#configured-station-preferences)

On the existing Loadcells source field, the optional `help` and `choices:[{"value":"…","label":"…"}]` of the `fill_source` settings-access row supply plain display text. Stable existing values determine matching. The app preserves its original field and option names when descriptions are absent. `GET /api/fill_targets` `fill_source_choices:[{"value","label","disabled","reason","note"?}]` wins over both: its label replaces the option's, a disabled source is listed but not choosable as "label — reason" (GroundStation26: the 1000 kg cell while the tank may hold nitrous), and the selected source's note is shown under the field.

### Station choice readout

The Settings page reads the station’s `GET /api/station/motor-prediction` select descriptors with its existing ViewData access. Choice labels, counts, reasons and configured status come from the response. Both Settings and Checklists use the same response. Settings displays the station’s ordered select descriptors, while Checklists reads file provenance from its separate `setup` field. Even a descriptor marked editable is read-only on these surfaces. The station’s separately authorized `PUT` is outside both readers.

## Video in a saved recording

The saved-replay viewer reads the selected recording’s closed camera segments from `GET /api/recordings/{id}/replay/video`. The response includes the covered UTC intervals and any recorded Program identity. The existing authenticated MP4 read supplies the selected clip. See [Recorded video in saved replay](backend-contract.md#recorded-video-in-saved-replay).

## Saved report index

Motor & flight lists saved reports from `GET /api/burn_reports`, grouped by their
station-published creation date in UTC. An undated entry remains reachable.
Choosing a card reads its existing detail by the report ID. Recording files,
SD downloads and general recording exports remain on the recording page.

The index distinguishes the station’s processing status from its burn outcome.
When a producer explicitly supplies the optional boolean `burn_detected`,
false displays “No burn detected” and true permits display of independently
supplied impulse and duration (including zero). Current legacy indexes omit
this boolean and show “Burn result unavailable”. A missing scalar and a
provisional or final label do not establish a burn outcome. Independently
reported peak values retain their supplied N or kgf units. An explicit negative
outcome hides the saved peak. When the index supplies
`curve_preview`, a card draws the saved pairs of seconds and newtons in order.
Two to 32 finite samples with increasing times form a preview. An explicit
negative outcome, missing samples or an unusable preview leaves the card
without a chart. The list makes one read for all cards.

The separate fire archive stays beside recordings in Data Export. Opening
that page reads `GET /api/fire_archive` and leaves the saved report index
unloaded until the user visits Motor & flight.

The report list and detail use the same station and account as the mounted
page. HTTP failures show the station’s refusal reason if present. A malformed
success response shows “Cannot read the saved report data.” The response
body stays out of the message.

### Recorded system diagrams

The saved-recording player reads the selected recording's existing replay context and windows.
A `diagram_catalog` in the context supplies the System overview drawings. Their recorded
observations follow the same cursor as the other replay tabs.
See [the recorded system diagram contract](backend-contract.md#recorded-system-diagrams).

### Choose a saved run

Motor & flight lists `GET /api/recordings`. The shared saved-run dialog enriches
matching IDs from `GET /api/recordings/store`. Selecting a recording uses the
existing recording-scoped replay context and window reads. Switching IDs
unmounts the old reader. A returned context must declare the selected ID and
read-only replay. The context may include an optional `configuration_id` label.
