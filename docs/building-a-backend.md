# Building a backend for this UI

This guide is for teams who want to drive this UI from their own ground
station software, written from scratch in whatever language you like. It walks
through the HTTP and WebSocket API the UI needs, in the order you would
build it: first the few routes that get a dashboard on screen, then the
optional features one at a time.

The UI is deliberately generic. Tabs, telemetry channels, buttons and their
confirmation text, map settings, credits, accounts and permissions all come
from your backend. Nothing about your vehicle needs to be compiled into the
app.

Some useful companions:

- [backend-contract.md](backend-contract.md) is the exhaustive reference:
  every route, every WebSocket message and what the UI does when each one is
  missing. Use it when this guide is not specific enough.
- [api-examples/](api-examples/README.md) and
  [tests/fixtures/backend-contract/](../tests/fixtures/backend-contract/) hold
  real request and response bodies. The fixtures were captured from the
  reference implementation and are decoded by the UI's own tests, so they are
  the most trustworthy examples available.
- [examples/minimal-backend/server.py](examples/minimal-backend/server.py) is
  a runnable sketch of the smallest working backend (about 200 lines of
  Python).
- The reference implementation is GroundStation26, the station this UI was
  built with. It is one way to do it, not a requirement: it has its own radio
  network, boards and hardware that your backend does not need. Its behaviour
  is used below as an example where that helps.

---

## Contents

1. [The shape of it](#1-the-shape-of-it)
2. [Serve the app and let it find you](#2-serve-the-app-and-let-it-find-you)
3. [Session: open mode or sign-in](#3-session-open-mode-or-sign-in)
4. [Layout: what the UI shows](#4-layout-what-the-ui-shows)
5. [History and current state](#5-history-and-current-state)
6. [Live updates over the WebSocket](#6-live-updates-over-the-websocket)
7. [A minimal backend you can run](#7-a-minimal-backend-you-can-run)
8. [Actions and confirmations](#8-actions-and-confirmations)
9. [Health and status](#9-health-and-status)
10. [Maps](#10-maps)
11. [Voice chat](#11-voice-chat)
12. [Watch and lock-screen live status](#12-watch-and-lock-screen-live-status)
13. [Cameras and media](#13-cameras-and-media)
14. [Recordings and replay](#14-recordings-and-replay)
15. [Station modes](#15-station-modes)
16. [Everything else](#16-everything-else)
17. [Testing your backend](#17-testing-your-backend)
18. [Troubleshooting](#18-troubleshooting)

---

## 1. The shape of it

The UI talks to exactly one backend at a time, through one base URL such as
`https://station.example:8443`:

- **HTTP JSON** requests to `{base}/api/...`, plus `{base}/flightstate` and
  map tiles at `{base}/tiles/{z}/{x}/{y}.jpg`.
- **One WebSocket** at `{base}/ws` (`ws://` or `wss://` on the same host and
  port) for live telemetry, status snapshots and the commands the operator
  sends.
- A few **optional pages** your backend serves for voice chat and cameras.

Every HTTP request carries `Authorization: Bearer <token>` once the user has
signed in. The WebSocket gets the token as a query parameter,
`/ws?token=<token>`, because browsers cannot set headers on a WebSocket.

Here is what you need, roughly in build order:

| Step | Routes | Needed? |
| --- | --- | --- |
| Session | `GET /api/auth/session` | Yes, always |
| Layout | `GET /api/layout` | Yes, always |
| History and state | `GET /api/recent`, `GET /flightstate` | Strongly recommended (may return empty data) |
| Live data | `GET /ws` | Yes, for anything live |
| Buttons | `GET /api/action_policy` and commands on `/ws` | When your layout has actions |
| Board list | `GET /api/boards` | Recommended |
| Alerts | `GET /api/alerts` | Recommended |
| Sign-in | `POST /api/auth/challenge`, `/api/auth/login`, `/api/auth/logout` | Only if you want accounts |
| Map | `GET /api/map_config`, `GET /tiles/{z}/{x}/{y}.jpg` | When the layout has a map |
| Everything else | see sections 9 to 16 | Optional |

The UI is written to degrade rather than break. A route that returns 404 or
fails usually means "keep the previous value and try again later", and a
missing feature hides itself or shows a short "unavailable" note. The
exceptions are safety-related controls, which fail closed: a button with no
policy entry stays disabled, with a reason shown.

Two general rules that save a lot of debugging:

- **Field names and WebSocket `ty` values are case-sensitive.** `TelemetryBatch`
  works; `telemetryBatch` is silently ignored.
- **Unknown fields are ignored, missing optional fields get defaults.** You can
  start with small documents and grow them. The handful of required fields
  are called out below.

---

## 2. Serve the app and let it find you

### Browser

The web build talks to whatever origin served it. So the easiest setup is to
serve the built app from your backend:

1. Build it: `python3 build.py web` (see the [README](../README.md)). The
   output lands in `dist/public/`.
2. Serve those files from your backend's root.
3. Send `index.html` for the app's own paths too (`/`, `/dashboard`, `/login`,
   `/connect`, `/preview`, `/version`, `/settings`), the usual single-page-app
   fallback. The example server does exactly this with `--app`.

Because the page and the API share an origin, you need no CORS headers.

### Native apps (desktop, iOS, Android)

The user types your address on the connection screen. With nothing saved the
app assumes `http://localhost:3000`. Any host and port work; just make HTTP
and the WebSocket share them.

The connection screen also has a **Discover stations** button. It sends a UDP
broadcast (`GS26-FIND1` on port 49363) and lists stations that answer. This is
optional: if you do not implement a responder, users type the address, which
always works. See [station-discovery.md](station-discovery.md) if you want it.

### HTTPS

Plain HTTP works for telemetry and commands. Use HTTPS when you can:

- Browsers only allow microphone, camera and location access on a secure
  origin, so voice chat and some phone features need it.
- Native apps can connect to a self-signed certificate. If verification fails
  the app says so and offers **Skip SSL verification** for that one station.
- A browser needs to trust your certificate properly (install it on the
  device, or use one from a CA the device trusts).

For comparison, the reference implementation listens on HTTP port 3000 and
HTTPS port 443 and generates a self-signed certificate on first start.

---

## 3. Session: open mode or sign-in

`GET /api/auth/session` is the one route the UI cannot do without. It asks it
before showing anything, and again every 5 seconds to pick up permission
changes.

**The rule that matters:** the dashboard opens when
`permissions.view_data` is `true`. Otherwise the user sees "Sign In Required".
If the request fails outright (404, network error, invalid JSON) the UI shows
a connection-failed card instead.

### Open mode: no accounts

If your station runs on a closed network and you do not want accounts yet,
answer every request with the same session:

```json
{
  "authenticated": true,
  "anonymous": false,
  "username": "operator",
  "roles": [],
  "permissions": { "view_data": true, "send_commands": true },
  "allowed_commands": [],
  "station_name": "Example Station"
}
```

That is enough for the dashboard, the data tabs and the buttons. A read-only
display would set `send_commands` to `false`.

One limitation: voice chat and the camera pages need a real sign-in token
(section 11), so open mode cannot use them.

### What the session controls

| Field | Effect in the UI |
| --- | --- |
| `permissions.view_data` | Opens the dashboard at all |
| `permissions.send_commands` | Shows the Actions tab and enables buttons (with the action policy, section 8) |
| `allowed_commands` | Empty means every command; otherwise only these command names |
| `roles` | `"admin"` grants every permission and the administration pages. `stream_master`, `stream_admin` and `stream_viewer` are for the broadcast tools |
| `permissions.voice_transmit` | Voice chat tab (also needs a signed-in, non-anonymous session) |
| `permissions.camera_publish` | Cameras tab (same condition) |
| `permissions.set_system_time`, `permissions.sign_checklists` | Station clock setting and checklist sign-off |
| `can_view_calibration`, `can_edit_calibration` | Calibration pages |
| `station_name` | Shown as the station's name |

Unknown permission flags default to `false`. These are presentation gates
only: **your backend must enforce the same rules** and answer 401 or 403 when
something is not allowed. The UI shows that error to the user.

Examples: [an operator session](../tests/fixtures/backend-contract/auth/session-operator.json)
and [an anonymous one](../tests/fixtures/backend-contract/auth/session-anonymous.json).

### Adding sign-in

If you want accounts, implement three more routes. The password never leaves
the device; the client proves it knows it.

1. `POST /api/auth/challenge` with `{"username": "alice"}` returns:

   ```json
   {
     "challenge_id": "c-123",
     "algorithm": "pbkdf2_sha256",
     "iterations": 210000,
     "salt_b64": "<standard base64 salt>",
     "server_nonce_b64": "<random nonce>"
   }
   ```

   `algorithm` must be exactly `pbkdf2_sha256`.

2. The client computes:

   - `verifier = PBKDF2-HMAC-SHA256(password, base64decode(salt_b64), iterations)`, 32 bytes.
   - `message` = the compact JSON (no spaces), keys in this order:
     `{"username":"alice","challenge_id":"c-123","server_nonce_b64":"...","client_nonce_b64":"...","remember_me":true}`.
     The username is trimmed and lower-cased. `client_nonce_b64` is 32 random
     bytes in URL-safe base64 without padding.
   - `proof_b64 = base64url_nopad(HMAC-SHA256(key=verifier, message))`.

3. `POST /api/auth/login` with
   `{username, challenge_id, client_nonce_b64, proof_b64, remember_me}`. Your
   server stores the verifier (not the password), rebuilds the same message,
   checks the proof and replies `{"token": "...", "session": {...}}` where
   `session` has the shape above.

4. `POST /api/auth/logout` (empty body) ends the session. The UI clears its
   copy whatever you answer.

From then on, look the token up on every request: the `Authorization: Bearer`
header for HTTP, `?token=` for `/ws`. A **401** on the session route makes the
UI forget its saved token and ask again without it, so expired tokens recover
cleanly. The challenge fixture is
[auth/challenge.json](../tests/fixtures/backend-contract/auth/challenge.json).

---

## 4. Layout: what the UI shows

`GET /api/layout` describes the screens: which tabs exist, which telemetry
channels each data tab shows, what the dashboard's state view contains and
which buttons the Actions tab has. The UI caches it per station, shows the
cached copy instantly on the next start and replaces it when your answer
arrives.

### Required fields

Five fields are required: `version`, `connection_tab`, `actions_tab`,
`data_tab` and `state_tab`. Everything else has a default. This is a complete,
valid layout (the one the example server uses, trimmed):

```json
{
  "version": 1,
  "branding": { "app_name": "Example Station", "dashboard_title": "Example" },
  "main_tabs": ["state", "connection-status", "actions", "data"],
  "connection_tab": { "sections": [{ "kind": "board_status", "title": "Boards" }] },
  "actions_tab": {
    "actions": [
      { "label": "Abort", "cmd": "Abort", "border": "#ef4444", "bg": "#450a0a", "fg": "#fecaca" }
    ]
  },
  "data_tab": {
    "tabs": [
      { "id": "DEMO_SENSOR", "label": "Sensor",
        "channels": ["Temperature", "Pressure"], "chart": { "enabled": true } }
    ]
  },
  "state_tab": {
    "states": [{
      "states": ["Startup", "Idle", "Fill", "Armed", "Launch", "InFlight", "Landed", "Aborted"],
      "sections": [
        { "title": "Boards", "widgets": [{ "kind": "board_status" }] },
        { "title": "Sensor", "widgets": [{
            "kind": "summary", "data_type": "DEMO_SENSOR",
            "items": [{ "label": "Temperature", "index": 0,
                        "formatter": { "precision": 1, "suffix": " °C" } }] }] }
      ]
    }]
  }
}
```

Larger examples: [layout.minimal.json](api-examples/layout.minimal.json) and
[layout.full.json](api-examples/layout.full.json).

### Tabs

`main_tabs` lists tab ids in order. The UI accepts only ids it knows:
`state`, `connection-status`, `map`, `actions`, `data`, `detailed`,
`network-topology`, `calibration`, `firmware-update`, `mission`,
`stream-manager`, `my-dashboard`, `media`, `live-stream`, `vehicle`,
`messages`, `notifications`, `warnings` and `errors`. An unknown or duplicate
id makes the whole layout invalid.

A few things are decided by the UI, not by `main_tabs`:

- The Dashboard (`state`) is always there.
- The Actions tab appears only for a session that may send commands, and only
  if `actions_tab.actions` is not empty.
- `network-topology` also needs `"network_tab": {"enabled": true}`.
- Some views (for example Data Export and System overview) are added
  automatically and show "unavailable" if you do not serve their routes. The
  voice and camera tabs appear when the session has those permissions.
- Each viewer can still hide offered tabs and change their order
  (Settings → Layout). You decide which tabs exist; they decide which they see.

### Data tabs and channels

The UI does not know what your telemetry means. It knows rows, each with a
`data_type` (a string you choose), a `sender_id` (which board or source sent
it) and a `values` array. A data tab maps a `data_type` to names:

- `id` is the `data_type` the tab shows.
- `channels` names `values[0]`, `values[1]` and so on, in order.
- Optional: `channel_formatters` (precision, prefix, suffix per channel),
  `channel_boolean_labels` (show 0/1 as "Open"/"Closed"), `chart_groups`,
  `subtabs`, `display_filter`.
- `sender_split_data_types` lists types that several boards send, so the UI
  charts each sender separately.

### Dashboard

`state_tab.states` is a list of entries. Each names the flight states it
applies to (`states`) and the `sections` to show then. Widget `kind`s are
`board_status`, `summary`, `chart`, `valve_state`, `map` and `actions`. A
`summary` must have at least one item; `index` picks the value within the
row.

The dashboard's customisable cards start from your data tabs: by default each
viewer gets cards for the channels you describe, and can then rearrange them
on their own device. You do not serve the cards themselves.

### Common mistakes

- **Unknown tab id** or a duplicate data tab id: the layout is rejected and
  the UI says "The layout file is not valid for this frontend version".
- **A missing required field**, or a typo in one: the JSON does not decode
  and the UI shows "Dashboard layout unavailable" with the parser's message
  under "Connection details".
- **More `channel_formatters` or `channel_boolean_labels` than `channels`**:
  rejected.
- **A chart index past the end of the tab's `channels`**: rejected.
- **Channel names in the wrong order**: not rejected, just wrong. Values are
  matched by position.

---

## 5. History and current state

Right after connecting (and after every reconnect) the UI asks for recent
history and the current state, so charts are not empty while live data
starts.

### `GET /api/recent`

The UI requests `/api/recent?display=true&max_rows=12000` and expects an array
of telemetry rows. Returning `[]` is fine while you have no history.

```json
[
  { "timestamp_ms": 1750000000000, "data_type": "DEMO_SENSOR",
    "sender_id": "DEMO", "values": [21.4, 101.2] }
]
```

| Field | Type | Notes |
| --- | --- | --- |
| `timestamp_ms` | integer | Milliseconds since the Unix epoch (UTC). Required |
| `data_type` | string | Required; must match a layout data tab `id` to be named |
| `values` | array of numbers or `null` | Required; `null` means "no value" |
| `sender_id` | string | Recommended; defaults to empty |

Native apps send `Accept: application/x-ndjson`. If you answer with a
`Content-Type` containing `ndjson` you may stream one row per line, which
shows history sooner. A plain JSON array always works. Details:
[backend-recent-streaming.md](backend-recent-streaming.md).

### `GET /api/system/time` (optional)

`{"utc_ms": 1750000000000}`, your clock. The UI uses it to line up history if
your clock and the viewer's disagree. Without it, history still loads.

### `GET /flightstate`

`{"state": "Idle"}`. The state is a string; the UI's built-in state names are
`Startup`, `Idle`, `Fill`, `Armed`, `Launch`, `InFlight`, `Landed` and
`Aborted`, and the dashboard entry whose `states` list contains the current
state is shown. If your system has no notion of flight states, always send
`Idle` and list it in your dashboard entry. Optional extra fields such as
`label` are shown when present
([example](../tests/fixtures/backend-contract/flight-state/get-fill.json)).

### `GET /api/alerts`

Asked as `/api/alerts?minutes=20`. Returns recent warnings and errors:

```json
[
  { "timestamp_ms": 1767225602000, "severity": "error", "message": "Sensor lost" },
  { "timestamp_ms": 1767225601000, "severity": "warning", "message": "Battery low" }
]
```

`severity` is `warning` or `error`. Return `[]` when there are none.

### Also asked on connect (all optional)

`/api/notifications`, `/api/messages`, `/api/action_policy`, `/api/boards`,
`/api/network_topology`, `/api/launch_clock`, `/api/fill_targets`,
`/api/recording_status` and `/api/network_time`. Each one that fails is
skipped quietly and filled in later by the matching WebSocket message.

---

## 6. Live updates over the WebSocket

`GET /ws` upgrades to a WebSocket. Every message from you is a JSON text frame
of the form `{"ty": "<Name>", "data": <payload>}`; messages without a payload
omit `data`.

### Sending telemetry

```json
{ "ty": "TelemetryBatch", "data": [
  { "timestamp_ms": 1750000000000, "data_type": "DEMO_SENSOR", "sender_id": "DEMO", "values": [21.4, 101.2] }
] }
```

Rows have the same shape as `/api/recent`. Batch as many as you like; the
reference implementation flushes about every 20 ms. The UI coalesces
rendering, so a high message rate does not mean a high redraw rate.

### Keep it talking

**If the UI hears nothing for 15 seconds it closes the socket, reconnects
and reloads history.** If your data can pause (nothing is powered yet, say),
send something every few seconds anyway: a `NetworkTime` or `BoardStatus`
snapshot works well. After a failed attempt the UI waits with exponential
back-off and jitter: about 250 ms first, doubling up to 10 s while the page is
visible (1.5 s to 30 s while hidden), back to the start after a successful
connection. When the phone or browser reports a network change (Wi-Fi,
cellular or VPN back up) it reconnects at once. A run of identical connect
errors is logged once with a "repeated N times in S s" count.

### Status snapshots

These replace the UI's copy of that state when they arrive. Payloads are the
same as the matching HTTP route, so you can share code.

| `ty` | Payload | Same as |
| --- | --- | --- |
| `FlightState` | `{"state": "Idle", ...}` | `GET /flightstate` |
| `BoardStatus` | `{"boards": [...]}` | `GET /api/boards` |
| `ActionPolicy` | action policy | `GET /api/action_policy` |
| `Warning`, `Error` | `{"timestamp_ms", "message"}` | one entry of `/api/alerts` |
| `Notification` | `{"id", "timestamp_ms", "message"}` | a short information popup (auto-dismisses after 5 s unless the operator is using it) |
| `Notifications`, `Messages` | arrays of the above | `/api/notifications`, `/api/messages` |
| `NetworkTopology` | topology | `GET /api/network_topology` |
| `LaunchClock` | launch clock | `GET /api/launch_clock` |
| `StationModeChanged` | `{"mode"?, "label"?}` | makes the UI re-read the layout |
| `DashboardReset` | none | clears charts and reloads `/api/recent` |
| `CalibrationChanged` | none | reloads `/api/recent`; shown values stay until replaced |

### Pushing status instead of being polled (optional)

Several panels poll status routes (`/api/gse/status` every 500 ms,
`/api/station_mode`, `/api/recovery`, `/api/igt` and others). You can push
them instead. Make the **first frame** of every connection:

```json
{ "ty": "ResourceSnapshot", "data": { "version": 1,
  "paths": ["/api/gse/status"],
  "resources": [ { "path": "/api/gse/status", "status": 200, "body": { "phase": "idle" } } ] } }
```

and send `{"ty": "Resource", "data": {"path", "status", "body"}}` whenever
one of those replies changes. `body` is exactly what `GET path` would return
(a refusal's text as a JSON string, with its HTTP `status`). List only the
routes the signed-in session may read. The UI then stops polling the listed
routes and reads the pushed replies; anything not listed is polled as before.
This is entirely optional: without a snapshot every panel polls.

The full list is in
[backend-contract.md, section 4.1](backend-contract.md#41-main-channel-get-ws),
with examples in [websocket-messages.json](api-examples/websocket-messages.json).
Unknown `ty` values are ignored, so you can add your own without breaking
anything.

### Commands from the UI

The UI sends only commands on this socket, as text frames:

```json
{ "cmd": "Abort" }
```

It sends no subscriptions, acknowledgements or application-level pings. (It
does answer WebSocket protocol pings, so your server's built-in keep-alive is
fine.) Section 8 covers what happens around a command.

`Abort` may arrive several times in quick succession: every press of the button
is sent, without the repeat limit of the other commands and without a
`confirm` dialog. Accept each one. If the action policy sets `Abort` to
`enabled: false`, the UI does not send it and shows your `disabled_reason` in
the button. A station with the role `rrls` gets `Abort` as `POST /api/command`
under every policy and link state, if the account may send it; the button shows
the outcome from `/api/rrls/control`: a `pending` `Abort` with an `error`, else a
`last` `Abort` that is not `primary_accepted` (phase `local_stop_retained`: there
is no main station to confirm it).

---

## 7. A minimal backend you can run

[examples/minimal-backend/server.py](examples/minimal-backend/server.py) puts
sections 3 to 6 together in about 200 lines of Python with one dependency
(`aiohttp`). It is an example, not production code: open mode, static
layout, one invented sensor, no storage.

```sh
python3 -m pip install aiohttp
python3 docs/examples/minimal-backend/server.py --port 8080
# optional: also serve the web build from the same origin
python3 docs/examples/minimal-backend/server.py --port 8080 --app dist/public
```

Point the native app at `http://<your machine>:8080` (or open that address
in a browser if you passed `--app`). You should see the dashboard with a live
sensor, the board list, a Data tab with a chart, and an Actions tab whose
**Ping** button asks for confirmation and gets a reply notification.

The core of it, in outline:

```python
# Example only: the routes the UI needs for a first dashboard.
GET  /api/auth/session   -> SESSION            # open mode, section 3
GET  /api/layout         -> LAYOUT             # section 4
GET  /api/recent         -> []                 # no history yet
GET  /api/alerts         -> []
GET  /flightstate        -> {"state": "Idle"}
GET  /api/boards         -> {"boards": [...]}
GET  /api/action_policy  -> {"key_enabled": true, "software_buttons_enabled": true, "controls": [...]}
GET  /ws:
    send {"ty": "FlightState", "data": {"state": "Idle"}}
    every 200 ms: send {"ty": "TelemetryBatch", "data": [row]}
    every 2 s:    send {"ty": "BoardStatus", "data": boards()}
    on {"cmd": X}: log it, send {"ty": "Notification", "data": {...}}
```

Check it with curl before opening the UI:

```sh
curl -s localhost:8080/api/auth/session
curl -s localhost:8080/api/layout | python3 -m json.tool | head
curl -s localhost:8080/api/boards
```

Then replace the pieces with your own: your accounts, your layout, your data
source.

---

## 8. Actions and confirmations

Buttons are made from three things:

1. **The layout** (`actions_tab.actions`) says which buttons exist, their
   labels, colour roles and order.
2. **The action policy** (`GET /api/action_policy` and the `ActionPolicy`
   WebSocket message) says, right now, which are enabled and why not.
3. **The session** says whether this user may send commands at all.

### Layout entries

```json
{ "label": "Vent", "cmd": "Vent",
  "border": "#38bdf8", "bg": "#0c4a6e", "fg": "#e0f2fe",
  "confirm": { "title": "Open the vent?", "message": "Tank pressure will drop.", "button": "Open vent" } }
```

`label`, `cmd`, `border`, `bg` and `fg` are required. `cmd` is the name you
receive. Optional extras: `confirm`, `group`, `section`, `role`,
`illuminated`, and row/spacing hints (`new_row_before`, `spacer_after` and
friends). Order in the list is the order on screen.

A button's colours come from its `role`, a key of the app's one colour table
(`watch/action-roles.json`, shared by the phone, web app and both watches):
`danger` (Abort: the most prominent), `valve_dump`, `valve_vent`,
`valve_pilot`, `valve_nitrogen`, `valve_nitrous`, `fill_lines`,
`fill_sequence`, `ignition`, `fc`, `av_bay`, `recovery`, `testing` or
`neutral`. Serve only the key; without one (or with a key the app does not
know) the button takes the table's role for its command (`command_roles`,
GroundStation26's own commands), else its `section`'s role. Each role has a full-brightness
look for an enabled button and the same hue dimmed for a disabled one, in
dark and light themes. Its brightness follows its output's state from
the action policy (`actuated`, sequence progress): open (confirmed on/open,
sequence running or done) glows from behind in its role colour, closed is
clearly dimmer, an output nothing has confirmed is dim and greyed with a
solid border, and a disabled button that is not open is dimmer still and
desaturated. `border`, `bg` and `fg` are still required but no
longer colour the Actions tab.

Each Actions-tab section (`section`) is laid out as one continuous grid in
list order: as many buttons per row as the width allows (two on a phone),
with equal-width columns through the last row. A lone button keeps its
column width. A `group` change and the row/spacing
hints never start a new row there; the UI keeps them only as data (the
"GSE sequence actions" group still leads its section with its status panel).

With `confirm`, the UI shows your title, message and button text and sends
the command only after the user confirms. A few command names have built-in
confirmation text that the phone and desktop apps use instead of yours
(`ResetFlightState`, `ResetTClock`, `IgtExit`); the watch shows yours.

Choose your own command names freely, but know that a few names carry
built-in behaviour from the reference implementation: for example `Nitrogen`
and `Nitrous` toggle into `NitrogenClose`/`NitrousClose`, `ValveSelfTest`
needs an extra confirmation, and `IgtEnter`/`IgtThrust` never go through
the plain command path. The list is in
[backend-contract.md, section 7.3](backend-contract.md#73-commands-states-and-procedures).
Avoid those names unless you mean that behaviour.

`actions_tab.disable_actions_by_default: true` starts each session with the
UI's "Actions Disabled" switch on, so only Abort works until the user turns it
off.

### The action policy

```json
{
  "key_enabled": true,
  "software_buttons_enabled": true,
  "controls": [
    { "cmd": "Abort", "enabled": true, "blink": "none", "actuated": null },
    { "cmd": "Vent", "enabled": false, "blink": "none", "actuated": null,
      "disabled_reason": "Tank pressure is below the vent threshold" }
  ]
}
```

| Field | Meaning |
| --- | --- |
| `key_enabled`, `controls` | Required |
| `software_buttons_enabled` | `false` disables every button on the Actions tab except `Abort` and shows "Actions are currently disabled by the ground station." (default `true`) |
| `controls[].cmd`, `enabled`, `blink`, `actuated` | Required per control. `blink` is `none`, `slow` or `fast`; `actuated` is `true`, `false` or `null` (unknown) and lights the button |
| `controls[].disabled_reason` | Shown as the reason when `enabled` is `false` |
| `controls[].confirm` | Optional `{id, title, message, button}`: a press of this control shows that dialog first (Cancel sends nothing) and the confirmed press arrives as `{"cmd": "...", "confirm": "<id>"}`. It replaces the layout's `confirm` for the same command. Refuse the press without the id while you serve it. The watch shows such an action disabled ("<title> Confirm in the app") |

**Every layout button needs a policy entry.** A button whose `cmd` is not in
`controls` stays disabled with "Command missing from backend policy". The
only exception is `Abort`, which stays usable without an entry (for anyone
allowed to send commands), also while `software_buttons_enabled` is `false`: accept it
then too. Only its own entry with `enabled: false` stops the UI from sending it.

Send a fresh `ActionPolicy` over the WebSocket whenever something changes. A
real fixture: [action-policy/get.json](../tests/fixtures/backend-contract/action-policy/get.json).

### Receiving a command

The UI sends `{"cmd": "Vent"}` on `/ws`. What you do is up to you, but:

- **Check permissions again on the server.** The UI hides what the user cannot
  do; it does not protect you.
- **Report the result through state**, not a reply message: update the
  policy's `actuated`, the flight state or the telemetry. A short
  `Notification` or a `Warning` is a good way to say "refused because...".

### Why a button is greyed out

Each disabled button prints its reason in small text under its label. The
UI shows the first reason that applies, in this order:

| Reason shown | Cause |
| --- | --- |
| Not permitted by your account | No `send_commands`, or `cmd` not in a non-empty `allowed_commands` |
| Actions Disabled is on (header toggle) | The user's switch, or `disable_actions_by_default` |
| your `disabled_reason` | The policy entry is disabled and gives a reason |
| Software controls disabled by backend | `software_buttons_enabled: false` |
| Command missing from backend policy | No `controls` entry for this `cmd` |
| Disabled by GroundStation | `enabled: false` with no reason |

Before your first policy arrives, every button except Abort is disabled.

---

## 9. Health and status

### Boards: `GET /api/boards`

Your "boards" are whatever sources send data: microcontrollers, services,
simulators. The Connection tab lists them and the dashboard's
`board_status` widget summarises them.

```json
{ "boards": [
  { "board": "DEMO", "board_label": "Demo sensor", "sender_id": "DEMO",
    "seen": true, "packet_count": 1520, "last_seen_ms": 1750000000000, "age_ms": 120 }
] }
```

`board`, `sender_id` and `seen` are required; `last_seen_ms` and `age_ms` may
be `null` before anything arrives. `age_ms` is how long ago you last heard
from it, measured by you. Send the same payload as a `BoardStatus` message
every few seconds.

`network_tab.expected_boards` in the layout lists the `sender_id`s you expect,
so the Connection tab shows a silent one as "not seen" instead of leaving it
out.

### Network health and health lines (optional)

`GET /api/network_topology` (and the `NetworkTopology` message) drives the
Network tab: `nodes` and `links` for the diagram
([example](api-examples/network-topology.json)), and `health` rows for the
network health card. Optional `link_health` entries are your own links (any
ids you choose) that System overview diagrams bind as
`{"status": "link:<id>"}` ([live-diagrams.md](live-diagrams.md#link-health)).

A `health` row can carry `health_lines`, your own one-line status items shown
as given:

```json
"health_lines": [
  { "key": "kalman", "name": "Kalman", "badge": "Running", "tone": "healthy",
    "value": "filter running (converged)" }
]
```

`tone` is `healthy`, `warning`, `unhealthy`, `neutral` or `stale`. Health rows
have a number of required counters; copy the
[fixture](../tests/fixtures/backend-contract/network-diagnostics/fc-health-card.json)
as a starting point.

### Alerts and notifications

- `Warning` and `Error` messages appear in the alert lists and badges, with
  history from `/api/alerts`. Acknowledgements are kept on the device unless
  you implement `POST /api/alerts/ack` and the `AlertAckState` message.
- `Notification` (`{"id": 17, "timestamp_ms": ..., "message": "..."}`) pops
  up for 5 seconds. `id` must be a number. `Notifications` and `Messages`
  carry history for the notification centre and Messages tab.

---

## 10. Maps

Add `"map"` to `main_tabs` to get the Map tab.

### `GET /api/map_config`

```json
{
  "max_native_zoom": 12,
  "default_center_lat": 31.0,
  "default_center_lon": -99.0,
  "default_zoom": 7.0,
  "map_title": "Recovery Map",
  "tracked_asset_label": "Rocket"
}
```

Only `max_native_zoom` (the deepest zoom you have tiles for) is required.
Without this route the map opens at the defaults above with the title "Map".
The UI zooms past your deepest tiles by scaling them, but never requests
deeper ones.

### Tiles: `GET /tiles/{z}/{x}/{y}.jpg`

Standard web-map (XYZ) JPEG tiles. Answer **204 or 404** for tiles you do not
have; the map shows those squares blank.

**Serve tiles without requiring sign-in.** The browser build loads them
directly as images, without a token. (The reference implementation does the
same.) Tiles are cached on the device, so the map works offline for areas
already seen.

### Where the tracked object is

The map marks the vehicle from your telemetry. By default it looks for rows
of type `GPS_NAV`, `GPS_DATA`, `GPS` or `ROCKET_GPS` (in that order of
preference) with latitude, longitude and altitude at indices 0, 1 and 2. Tell it your own with a layout field:

```json
"gps": { "data_types": ["TRACKER_FIX"], "lat_index": 0, "lon_index": 1, "alt_index": 2 }
```

The same binding feeds the 3D view, replays and the watch.

### 3D terrain, buildings and credits (optional)

The Map tab has a 2D/3D button on the map. For real ground in 3D, serve:

- `GET /api/terrain/heightmap?lat=&lon=&extent_m=&size=`: an elevation grid,
  or `{"available": false, "reason": "..."}` (HTTP 200) when you have none.
  The UI then draws flat ground and logs the reason. It asks around the pad
  and, when the view moves well away (the viewer far from the pad), around
  the view's centre, so cover the areas people use the map in. It asks twice
  per point: 12 km, then the inner 3 km at a finer spacing; answer the second
  from finer elevation data if you have it, or the same data resampled. As the
  3D camera moves it also asks for the 3 km block under the camera (the same
  `extent_m=3000` request around another point of the 12 km grid).
- `GET /api/terrain/status`: coverage used by the Map tab. The app also
  keys its caches of tiles, heightmaps and buildings with it (DEM tile counts
  per zoom, imagery and buildings counts); you may add a `data_version` string
  that changes whenever your offline data changes, for exact invalidation. The
  app caches those replies itself on every platform, so no cache headers
  (`Cache-Control`, `ETag`) are needed on `/tiles/*`, the heightmap or the
  buildings (backend-contract.md "Caching the 3D ground").
- `GET /api/buildings?lat=&lon=&radius_m=&max_buildings=&encoding=gs26-bldg-v2`:
  building footprints with heights (`gs26-bldg-v1`), or with their appearance
  (type, levels, materials, roof shape, colours: `gs26-bldg-v2`, optional),
  or `{"available": false, ...}`. Which areas get buildings is up to you; the
  reference implementation only covers a few pre-downloaded high-detail
  regions. Without appearance the UI picks facades from each building's size.
- `GET /api/credits`: attribution for your map data and software, listed on
  the About page. The UI has no attribution of its own for your data, so if
  your tiles or terrain need credit, list it here.

```json
{ "version": 1, "credits": [
  { "id": "imagery", "kind": "map_data", "name": "Example imagery",
    "text": "Imagery: Example Provider", "url": "https://example.com/terms", "license": "Example terms" }
] }
```

`kind` is `map_data` or `software`. Formats for all of these are in
[backend-contract.md, section 12](backend-contract.md#12-terrain-and-the-3d-map),
with fixtures under `terrain/`, `buildings/` and `credits/` in the
[fixtures folder](../tests/fixtures/backend-contract/).

`GET /api/flight_phases` adds a track coloured by flight phase; skip it and
the map simply has no phase track.

---

## 11. Voice chat

Push-to-talk voice between operators. It is optional and the biggest single
piece of work in this guide, so leave it until the rest works.

What the UI does:

- Shows a Voice tab only to a **signed-in, non-anonymous** session with
  `view_data` and `voice_transmit` (or the `admin` role).
- Embeds your page at `/radio?embedded=1` and hands it the session token.

What you serve:

- `/radio`: the voice page. It ships in this repository as
  `station_ui/pages/voice.html` and loads `voice.js`, `voice-worklet.js`,
  `media-login.js` and `stay-awake.js` (all in `station_ui/scripts/`) from
  `/assets/`.
- `GET /api/voice/status`: whether this user may transmit.
- `GET /api/voice/ws`: the audio relay. The first text frame is
  `{"type": "auth", "token": "..."}`; after that the page sends and receives
  audio frames and small control messages.

The relay protocol (frame format, roster, who has the floor) is documented
with the reference implementation, in its voice chat document under
`docs/backend/`, and in [watch-companion.md, "Voice"](watch-companion.md#voice)
for watches. Microphones need HTTPS (section 2).

---

## 12. Watch and lock-screen live status

### Lock-screen live status

On phones, the app shows the flight state, T-clock, abort state and up to four
readings on the lock screen (iOS Live Activity, Android ongoing
notification). You choose the readings in the layout:

```json
"live_summary": [
  { "label": "Altitude", "unit": "m", "decimals": 0,
    "channels": [{ "data_type": "TRACKER_FIX", "index": 2 }] },
  { "label": "Tank", "unit": "psi", "decimals": 0,
    "channels": [{ "data_type": "TANK_PRESSURE", "index": 0, "sender_id": "DAQ" }] }
]
```

Each reading shows the newest finite value across its channels, rounded to
`decimals` (default 1, at most 6), with no unit conversion, or "--" when none
of its channels has had a value in the last 2 minutes. Send at most four, each
with a label and at least one channel. Without `live_summary` the lock
screen shows state, T-clock and abort only. More:
[live-activity.md](live-activity.md); a real example:
[layout/live-summary.json](../tests/fixtures/backend-contract/layout/live-summary.json).

### Watch

The watch apps normally talk to the phone, which talks to you, so most of
the watch works with no extra routes. To give it buttons, serve
`GET /api/watch/actions`:

```json
{
  "actions": [
    { "cmd": "Vent", "label": "Vent", "enabled": true, "watch_safe": true,
      "confirm": { "title": "Open the vent?", "message": "Tank pressure will drop.", "button": "Open vent" } }
  ],
  "excluded": [],
  "dashboard": { "items": [], "actions": ["Vent"] }
}
```

List only the commands this user may send. Launch and pyro-class commands
(`Launch`, `GroundStationLaunch` and a few others) are dropped unless you mark
them `"watch_safe": true`. `dashboard` is the default watch dashboard until
the user arranges their own. Without this route the watch simply has no
actions.

The layout's optional `watch_items` field rebinds the watch's built-in
telemetry items to your channels. A direct watch-to-station link (without the
phone) needs extra routes; see
[watch-companion.md, "Direct link"](watch-companion.md#direct-link).

---

## 13. Cameras and media

Camera support is optional, and cameras are off until someone starts them, so
a backend without any cameras is completely normal.

- `GET /api/live_streams` describes the available streams, which the user may
  preview, and the audience programme
  ([manager example](api-examples/live-streams.json),
  [viewer example](api-examples/live-streams-viewer.json)). Without it, camera
  cards and the live stream view show as unavailable.
- The Cameras tab appears for sessions with `camera_publish` or a stream
  management role, and embeds your `/media?embedded=1` page
  (`station_ui/pages/media.html` in this repository). Like voice, it needs a
  signed-in session.

The broadcast and stream manager features build on these; see
[media-and-dashboard.md](media-and-dashboard.md) and
[broadcast-studio.md](broadcast-studio.md). This area is still changing, so
check the reference document before building much of it.

---

## 14. Recordings and replay

Start small:

- `GET /api/recordings` lists what you have recorded:

  ```json
  [ { "id": "2026-11-28-run1", "bytes": 1048576, "active": false, "label": "Cold flow run 1" } ]
  ```

  `id`, `bytes` and `active` are required (`active` is `true` for the one
  being written now).
- `GET /api/recordings/{id}/csv` downloads one as CSV, and
  `GET /api/recordings/csv?start_ms=&end_ms=` downloads a time range.

That covers the basic recording downloads. Richer features build on
more routes: the 3D and flight replays, report exports and the self-contained
replay bundle (`.gsreplay`) that opens offline. See
[backend-contract.md, section 5.8](backend-contract.md#58-recordings-replay-exports-reports-and-flight-review),
[replay-bundle.md](replay-bundle.md) and
[recorded-vehicle-replay.md](recorded-vehicle-replay.md).

Replay files also work with no backend at all: users can open a
`.gsreplay` or `*.seds-replay.json` file directly in the app.

---

## 15. Station modes

Station modes let an administrator switch the whole station between, say,
flight, ground test and simulation, with the layout following the mode.
**Skip this at first.** Without the mode routes the UI just has nothing to
switch between.

When you are ready:

- `GET /api/station-modes` advertises your modes, their labels and which
  combinations can be selected. Start with a descriptive, read-only document
  (`"change_supported": false`), like
  [station-modes.custom.json](api-examples/station-modes.custom.json).
- Switching is a two-step prepare/confirm exchange with server-written
  confirmation text.
- After a switch, send `StationModeChanged` on the WebSocket; the UI re-reads
  `/api/layout`, so each mode can have its own layout.

The protocol is careful about stale or conflicting state, so read
[station-modes.md](station-modes.md) in full before offering real switching.

---

## 16. Everything else

All optional; each degrades cleanly when absent. The reference document has
the details.

| Feature | Start with |
| --- | --- |
| Calibration | `GET /api/calibration_config` (sensors, labels, fit modes) |
| Launch clock / T-clock | `GET /api/launch_clock`, `LaunchClock` message |
| Fill targets | `GET /api/fill_targets` and the layout's `actions_tab.fill_target_fluids` |
| Proximity lock | `GET /api/proximity` ([proximity-lock.md](proximity-lock.md)) |
| Checklists | `GET /api/checklists` ([checklist-signoff.md](checklist-signoff.md)) |
| System overview | `GET /api/diagrams` ([live-diagrams.md](live-diagrams.md)) |
| 3D vehicle | `GET /api/vehicle_visualization`, `GET /api/vehicle/geometry` |
| Translations | `GET /api/i18n/catalog?lang=` |
| Theme and branding | the layout's `branding` and `theme` |

---

## 17. Testing your backend

**Curl first.** Every route in this guide is a plain GET you can try by hand.
If curl gets the right JSON, most UI problems are layout or naming problems.

**Test connection in the native app.** The connection screen's test probes
the core routes and the WebSocket and shows the status of each:

| Route | Counts as working |
| --- | --- |
| `GET /api/auth/session`, `/api/recent`, `/api/alerts`, `/api/layout`, `/api/map_config`, `/flightstate`, `/api/gps` | 200 |
| `POST /api/auth/challenge`, `/api/auth/login` | 200, 400, 401, 403 or 415 |
| `POST /api/auth/logout` | 200, 204, 401 or 403 |
| `GET /tiles` | 200, 403 or 404 |
| `GET /ws` (plain GET) | 101, 400 or 426 |

`/api/gps` is only used by this test; `{"rocket": null}` is a fine answer.
A failed probe here is diagnostic only and does not stop you connecting.

**Compare with the fixtures.** The
[fixtures folder](../tests/fixtures/backend-contract/) is a checklist of real
answers. Diff your responses against the matching file for each feature you
build. If you can build the UI, the decoding tests can also read a folder of
your own captures with the same file names:

```sh
GS_CONTRACT_FIXTURES_DIR=/path/to/your/captures cargo test backend_contract -- --test-threads=1
```

Some of those tests check the reference implementation's particular values,
so treat a failure as a pointer to read that test, not proof of a bug in your
backend. See [backend-contract-tests.md](backend-contract-tests.md).

**Look at the demo.** **Explore offline** on the connection screen (or
`/preview` in a browser) runs the full dashboard against a small station
simulated on the device, with its own layout and data. It is a working
example of every core message; see [offline-preview.md](offline-preview.md).

---

## 18. Troubleshooting

**The connection screen says it cannot reach the station, or shows a failed
session check.**
`GET /api/auth/session` did not return 200 with valid JSON. Try it with curl
from the same network. On native apps, a certificate problem says so and
offers **Skip SSL verification**.

**It says "Sign In Required" even though I want open mode.**
Your session has `permissions.view_data` missing or `false`. Add it (section
3). `authenticated` alone is not enough.

**The UI stays on "Loading layout…".**
This shows while your `/api/layout` request is still outstanding and nothing
is cached. Your server is not answering that route (check it is not waiting
on something), or it is slow: the UI gives up after its HTTP timeout and then
shows "Dashboard layout unavailable".

**"Dashboard layout unavailable".**
The request failed or the JSON did not decode. Open **Connection details** on
that screen for the actual error: usually a missing required field
(`version`, `connection_tab`, `actions_tab`, `data_tab`, `state_tab`) or a
required field inside one (each action needs `border`, `bg`, `fg`).

**"The layout file is not valid for this frontend version".**
The JSON decoded but broke a rule: an unknown or duplicate `main_tabs` id, a
duplicate or empty data tab id, a summary widget with no items, too many
formatters, or an index past the end of a tab's channels (section 4).

**The dashboard loads but stays empty, or the data tab has no values.**
Check that live rows arrive as `{"ty": "TelemetryBatch", "data": [...]}`
(exact capitalisation), that each row's `data_type` matches a data tab `id`,
and that `timestamp_ms` is in milliseconds, not seconds.

**The dashboard keeps reconnecting, or the history reloads every 15 seconds.**
The socket went quiet for more than 15 seconds. Send a snapshot every few
seconds even when there is no telemetry (section 6).

**There is no Actions tab.**
The session cannot send commands (`send_commands` false and no `admin`
role), or `actions_tab.actions` is empty.

**Actions are greyed out.**
Read the small text under each button, then find it in the table in section 8.
The usual one for a new backend is "Command missing from backend policy":
every layout button needs an entry in `/api/action_policy`.

**I press a button and nothing happens on the server.**
Commands arrive on the `/ws` socket as `{"cmd": "..."}` text frames, not as
HTTP requests. Check your WebSocket handler reads incoming frames, and that
your layout entry had a `confirm` the user may not have accepted.

**The map is blank.**
Tiles are failing. Open one in a browser, e.g. `/tiles/12/1000/1500.jpg`.
Check it is a JPEG, does not require sign-in, and exists at zoom levels up to
your `max_native_zoom`. If the map is centred somewhere unexpected (central
Texas), `/api/map_config` is missing and the defaults are in use.

**There is no Map tab.** Add `"map"` to `main_tabs`.

**The vehicle never appears on the map.**
The UI does not recognise your GPS rows. Add the layout's `gps` binding with
your `data_types` and indices (section 10).

**The 3D view has flat ground.** `/api/terrain/heightmap` is missing or
answers `"available": false`. That is the expected fallback.

**There is no Voice tab, or voice says "Sign in from the dashboard to join
voice chat".**
Voice needs a signed-in, non-anonymous session with `voice_transmit` (or
`admin`), and a real token, so open mode cannot use it (section 11).

**The watch says "Phone not reachable".**
That is the watch-to-phone link, not your backend: open the app on the phone
and keep it nearby. "Can't reach <address>" or "Sign in on the phone" on the
watch mean the phone cannot reach your backend, or its session lacks
`view_data`.

**The watch has no actions.** `/api/watch/actions` is missing or lists
nothing for this user. Launch and pyro-class commands also need
`"watch_safe": true`.

**The lock screen shows state and clock but no readings.** Add `live_summary`
to the layout (section 12), and check the channels have had a value in the
last 2 minutes; otherwise each reading shows "--".

**Proximity says "Cannot tell: no fresh rocket fix and no launch site
configured at the station".**
The device compares its own location with the vehicle's position, so it
needs one of: GPS rows the UI recognises (section 10) received in the last 2
minutes, or a launch site in your `/api/proximity` status as
`"pad": {"lat_deg": ..., "lon_deg": ...}`. "Cannot tell: no recent location
fix on this device" is the phone's own location instead (permissions or no
signal).

**Something else looks wrong.**
Check the reference: [backend-contract.md](backend-contract.md) lists, for
every route, what the UI does when it fails, and section 1.3 explains the
general rules.
