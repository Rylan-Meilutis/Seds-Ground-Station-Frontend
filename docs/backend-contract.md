# Backend contract for the ground-station UI

> **New here?** Start with [Building a backend for this UI](building-a-backend.md).
> It is a friendly, step-by-step guide for teams writing their own backend:
> the minimum routes to get a dashboard on screen, a small runnable example,
> each optional feature in turn and a troubleshooting list. Come back to this
> page when you need the exact details of a route or message.

This is the entry point for anyone building, replacing or extending a backend
for this UI, or reusing the UI for a different vehicle. It lists every backend
interaction the code makes (HTTP routes, WebSocket channels, station-served
pages and assets), what the UI does when one is missing, which data is already
supplied by the backend, and which vehicle-specific details are still compiled
into the frontend.

It is an index. Detailed request/response schemas live in the documents linked
from each table; a concise schema is given here only where none exists
elsewhere. The inventory was built from the source (`src/`, `watch/`,
`static/`, `station_ui/`), not from older documentation, and was cross-checked
against the GroundStation26 router (`backend/src/web.rs` and the route modules
it merges).

Contents:

1. [Overview](#1-overview)
2. [Minimum backend for a working UI](#2-minimum-backend-for-a-working-ui)
3. [Auth, session, discovery and local persistence](#3-auth-session-discovery-and-local-persistence)
4. [WebSocket channels](#4-websocket-channels)
5. [Route reference](#5-route-reference)
6. [Generic-UI rules](#6-generic-ui-rules)
7. [Hard-coding audit](#7-hard-coding-audit)
8. [Contract checks](#8-contract-checks)
9. [Related documents](#9-related-documents)
10. [Offline replay files](#10-offline-replay-files) (bundle format: [replay-bundle.md](replay-bundle.md))
11. [Demo mode: a local reference station](#11-demo-mode-a-local-reference-station)
12. [Terrain and the 3D map](#12-terrain-and-the-3d-map)

[Appendix: route index](#appendix-route-index)

---

## 1. Overview

### 1.1 Architecture

The UI is one Rust/Dioxus code base built for the browser (wasm), desktop
(Linux, macOS, Windows), iOS and Android. Watch apps (Apple Watch, Wear OS) are
separate native code under `watch/` and normally talk to the phone, not the
station.

Every build talks to exactly one station base URL at a time:

- HTTP JSON requests to `{base}/api/...` (plus `{base}/flightstate` and
  `{base}/tiles/...`).
- One long-lived WebSocket `{base_ws}/ws` carrying live telemetry, alerts,
  state snapshots and outbound commands.
- Two optional WebSockets: the raw stream feed `/api/stream/raw/ws` and voice
  chat `/api/voice/ws`.
- Station-served HTML pages embedded in webviews or iframes (`/media`,
  `/radio`, `/api/media-assets/...`).

Request helpers (all add `Authorization: Bearer <token>` when signed in):

| Helper | File | Notes |
| --- | --- | --- |
| `http_get_json`, `http_get_json_captured` | `src/telemetry_dashboard/dashboard_transport.rs` | GET, 15 s timeout (wasm) / 8 s (native); `/api/recent` and `/api/recordings/report` (matched on the route, with or without a query) 300 s (`GS_RECENT_HTTP_TIMEOUT_SECS`, 15-600) |
| `http_post_json`, `http_post_empty` | same | POST JSON / POST without body (8 s) |
| `station_settings_request::{get, post, post_captured, put_captured, patch_captured, delete_captured, post_bytes_captured, post_captured_no_redirect}` | `src/telemetry_dashboard/settings/station_settings_request.rs` | Settings and safety writes; PUT/PATCH/DELETE accept an empty 2xx body; `no_redirect` variants reject redirects; native writes wait 30 s for the answer (the station saves to disk first; reads 8 s), and a failure before any status names the method, route, failed step and the whole cause chain (e.g. `PUT /api/apogee_planner/settings: no response within 30 s (…)`) |
| `neutral_request_owner::{get, post}` | `src/telemetry_dashboard/actions/neutral_request_owner.rs` | Admin, media and history panels |
| `recording_download::saved_json`, `download_csv_path_owned` | `src/telemetry_dashboard/recording/recording_download.rs` | GET JSON / file downloads |
| `auth::*` (reqwest / gloo-net) | `src/auth.rs` | Session, challenge, login, logout |
| `command_owner::post_primary` | `src/telemetry_dashboard/actions/command_owner.rs` | `POST /api/command` |
| `command_owner::post_command` (ABORT without a socket, `abort_press::send_over_http`) | `src/telemetry_dashboard/actions/command_owner.rs` | `POST /api/command` |
| Direct reqwest / gloo-net | `firmware_update_tab.rs`, `plumbing_drive.rs`, `gse_config_compatibility.rs`, `native_station.rs`, `native_media.rs`, `station_mode_transport.rs`, `sd_board_download.rs` | Same headers, feature-specific bodies |

Policy-epoch headers: when the station advertises epoch fencing (via
`GET /api/station-modes`), mutating requests carry `X-Station-Policy-Epoch`
(and `X-Station-Control-Origin` where required), live reads validate the
response headers `X-Station-Epoch-Scope: mode` and `X-Station-Policy-Epoch`,
and WebSocket commands carry `policy_epoch` / `control_origin` fields. A backend
that does not advertise fencing needs none of this. Details:
[station-modes.md, "Original ownership and epoch fences"](station-modes.md#original-ownership-and-epoch-fences).

### 1.2 How the base URL is chosen

| Platform | Base URL | Code |
| --- | --- | --- |
| Browser (wasm) | The page's own origin, unless a base was saved; WebSocket uses `ws(s)://` + same host | `UrlConfig::base_http` / `base_ws` in `src/telemetry_dashboard/dashboard_connection.rs` |
| Native (desktop, iOS, Android) | The address saved on the connection screen (`gs_base_url`), filled manually or from LAN discovery; default `http://localhost:3000` when nothing is saved | same; `src/app_connect_page.rs`, `src/native_station.rs` |
| Paired failover (RRLS/primary) | Signed `GS26-STATION1` UDP handover and `GET /api/station/discovery?nonce=` verification against the pairing key from the session | `src/native_station.rs`, `static/station_discovery.js` |
| Watch direct link | `base` provisioned by the phone together with a watch token | `watch/*/Direct.*` |

HTTPS is preferred; native builds allow a per-station "skip TLS verification"
choice (`gs_skip_tls_verify_*`). See [station-discovery.md](station-discovery.md)
and GroundStation26 `docs/backend/station-discovery.md`.

### 1.3 Versioning and degradation

The frontend and GroundStation26 are developed and deployed together from
their `dev` branches; there is no old/new interoperability matrix and breaking
wire changes are allowed when both sides change together. Even so, the UI is
written to degrade rather than crash:

- **Missing route (404, 405, network error).** Background seeds and polls use
  `if let Ok(..)` and keep the previous value (alerts, notifications, boards,
  topology, launch clock, recording status, network time, fill targets, action
  policy). Feature panels show a short "unavailable" or error message, or hide
  themselves. Nothing retries faster than its normal poll interval.
- **Missing field.** Almost every DTO uses `#[serde(default)]` or `Option<T>`,
  so an absent field reads as empty/false/`None`. Required fields are few:
  `LayoutConfig.version`, `connection_tab`, `actions_tab`, `data_tab`,
  `state_tab`; `TelemetryRow.timestamp_ms`, `data_type`, `values`;
  `SessionStatus` needs nothing (all default).
- **Unknown field or unknown WebSocket `ty`.** Ignored.
- **Fail-closed areas.** Safety-relevant features treat missing or malformed
  data as "not allowed": action buttons without a policy entry, station mode
  switching, board recovery (unknown board sets are refused), proximity lock,
  ground-test tickets (IGT), firmware flashing. These show a disabled control
  with a reason instead of guessing.
- **Layout invalid.** `/api/layout` that fails `LayoutConfig::validate` shows
  "The layout file is not valid for this frontend version" and keeps the
  cached layout if one exists.
- **401.** The auth layer clears the stored session for that station and
  returns to sign-in (`src/auth.rs`).

On-failure codes used in the tables below:

| Code | Meaning |
| --- | --- |
| K | Error ignored; previous value kept; retried on next poll/reconnect |
| M | Error text shown in the panel; nothing applied |
| H | Panel or control hidden / shows "unavailable" |
| C | Fail closed: control disabled with a reason |
| P | Connection test reports the route as failed (native connect screen) |

---

## 2. Minimum backend for a working UI

The smallest backend that gives sign-in, a laid-out dashboard, live telemetry
and the board list:

| Need | Routes / messages |
| --- | --- |
| Session | `GET /api/auth/session` (anonymous allowed: `{"authenticated":false,"anonymous":true,"permissions":{"view_data":true}}`; the dashboard opens whenever `permissions.view_data` is true) |
| Sign-in (optional if anonymous is enough) | `POST /api/auth/challenge`, `POST /api/auth/login`, `POST /api/auth/logout` |
| Layout | `GET /api/layout` |
| History seed | `GET /api/recent` (may return `[]`), `GET /api/system/time` (optional, aligns clocks) |
| Live data | `GET /ws` upgrade; send `{"ty":"TelemetryBatch","data":[TelemetryRow...]}` |
| State | `GET /flightstate` and WS `FlightState` |
| Boards | `GET /api/boards` and WS `BoardStatus` |
| Map (if the layout shows it) | `GET /api/map_config`, `GET /tiles/{z}/{x}/{y}.jpg` (404 is fine) |
| Buttons (if the layout has actions) | `GET /api/action_policy` and WS `ActionPolicy`; commands arrive on `/ws` as `{"cmd":"<Name>"}` |

Everything else is optional; missing routes degrade as described in 1.3.
[backend-api.md, "Compatibility Levels"](backend-api.md#compatibility-levels)
has the older required/recommended split; GroundStation26
`docs/frontend/api.md` ("Startup Flow") describes the same from the backend
side.

Worked sequence (browser, signed-in operator):

1. Page loads from `https://gs.example`; base URL is the origin.
2. `GET /api/auth/session` with the saved bearer token. 401 or
   `authenticated:false` shows the login form.
3. Login: `POST /api/auth/challenge {"username":"op"}` returns
   `{challenge_id, algorithm:"pbkdf2_sha256", iterations, salt_b64, server_nonce_b64}`.
   The client derives `PBKDF2-SHA256(password, salt, iterations)` and sends
   `POST /api/auth/login {username, challenge_id, client_nonce_b64, proof_b64, remember_me}`,
   where `proof_b64` is HMAC-SHA256 over the JSON proof payload (base64url,
   no padding). The reply `{token, session}` is stored per station.
4. `GET /api/layout` (cached locally per station), `GET /api/action_policy`,
   `GET /flightstate`, `GET /api/calibration_config`.
5. Connect `wss://gs.example/ws?token=<token>`.
6. Seed: `GET /api/system/time`, `GET /api/recent?display=true&max_rows=12000`,
   `GET /api/alerts?minutes=20`, `/api/notifications`, `/api/messages`,
   `/api/action_policy`, `/api/fill_targets`, `/api/launch_clock`,
   `/api/boards`, `/api/network_topology`, `/api/recording_status`,
   `/api/network_time` (each optional).
7. Live: `TelemetryBatch` frames update charts and cards; snapshot messages
   replace their state.
8. Operator presses a button: UI checks `permissions.send_commands` /
   `allowed_commands` and the action-policy entry, then sends
   `{"cmd":"Dump"}` on `/ws`.
9. No WebSocket traffic for 15 s: the UI reconnects and repeats step 6.

---

## 3. Auth, session, discovery and local persistence

The current session’s `permissions.view_data` determines whether the dashboard
can open. Before it opens, the app reads `GET /api/auth/session` once per station
address (again only on an explicit retry or another address); saving the same
address again, as the dashboard does when it mounts, does not repeat the read.
The app asks for the guest session again after a sign-out or an
expired login. A guest with this grant can browse and open the account form
without leaving the page.

A WebSocket `{"ty":"SessionChanged"}` message asks the app to refresh
`GET /api/auth/session`. The message contains no permissions. The existing
five-second session check also covers older stations and missed messages.
When permissions change, the app refreshes the station layout and resource
subscriptions with the new session. After a station hint, a successful read
also invalidates the signed-in account’s layout and settings access when
the session fields are unchanged. If the read fails, the next regular poll
for that login carries the pending check. A successful read clears it. An
unchanged poll with no pending hint leaves field access alone. A different
login starts with its own permissions. Neither check implies that the station
definitions changed.

### 3.1 Session and roles

`GET /api/auth/session` returns `SessionStatus` (`src/auth.rs`); example:
[api-examples/auth-session.anonymous.json](api-examples/auth-session.anonymous.json),
schema: [backend-api.md](backend-api.md#get-apiauthsession).

| Field | Type | Used for |
| --- | --- | --- |
| `authenticated`, `anonymous` | bool | Signed-in state. Guest sessions have no camera or voice access. |
| `username` | string? | Header, audit text |
| `roles` | string[] | `admin` grants every permission client-side; `stream_master`, `stream_admin`, `stream_viewer` gate broadcast tools |
| `permissions` | object of bool: `view_data`, `send_commands`, `set_system_time`, `voice_transmit`, `camera_publish`, `sign_checklists`, `upload_board_data`, `simulator_settings` | Tab and control gating (unknown flags default to false); `simulator_settings` is admin-assignable in Users and permissions (shown on and fixed while `send_commands` is on, which implies it) |
| `allowed_commands` | string[] | Empty = all commands; otherwise per-command allow list (`NitrogenClose`/`NitrousClose` are checked as `Nitrogen`/`Nitrous`) |
| `can_view_calibration`, `can_edit_calibration` | bool? | Calibration page and load-cell settings |
| `can_edit_simulator_settings` | bool? | Settings › Ground Station › Weather and the Simulator page's "Edit weather inputs" sheet (absent: `simulator_settings` or `send_commands`, signed in). Grants no command |
| `session_type`, `expires_at_ms` | string?, i64? | Display only |
| `station_name`, `station_role` (`primary`/`rrls`) | string? | RRLS behaviour (command proxy, labels) |
| `station_pairing` | object? | Paired failover discovery key (`installation_id`, `station_id`, `verify_key`, `peers[]`) |
| `operating_mode` | any | Shown in RRLS mode labels |

Client gates (`src/auth.rs`): `can_view_data`, `can_view_checklists` (a signed-in
data viewer), `can_view_actions`
(`send_commands`), `can_send_command(cmd)`, `can_view_calibration`,
`can_edit_calibration`, `can_edit_simulator_settings`, `can_manage_stream`, `can_publish_camera`,
`can_join_voice`, `is_admin`. The Settings "Administration" section and the
administration console (users, pairing, physical panel, sequence access, stream
tokens, host power) are shown to `admin` only. These are presentation gates;
the backend must enforce the same rules (it returns 401/403, shown as M).

On an RRLS (`station_role:"rrls"`), commands other than `ResetTClock` and
`RadioModemCheck` are forwarded to the primary through `POST /api/command`
when `GET /api/rrls/control` reports the proxy `available` and the command in
`supported_commands`; `takeover_commands` are sent locally.
See GroundStation26 `docs/backend/rrls.md`.

### 3.2 Connection setup (native)

The native connect screen (`src/app_connect_page.rs`, `src/app_connection.rs`)
runs a connection test against: `GET /api/auth/session` (200),
`POST /api/auth/challenge`, `POST /api/auth/login` (200/400/401/403/415 all
count as reachable), `POST /api/auth/logout`, `GET /api/recent`,
`GET /api/alerts`, `GET /api/layout`, `GET /api/map_config`, `GET /flightstate`,
`GET /api/gps` (200), `GET /tiles` (200/403/404), `GET /ws` (101/400/426).
LAN discovery uses UDP `GS26-FIND1` on port 49363 (hints only, no trust).

### 3.3 What is stored locally

Browser: `localStorage` of the origin. Native: `storage.json` and
`auth_session.json` under the app data directory
([native-persistence.md](native-persistence.md)).

| Data | Key(s) | Survives disconnect | Notes |
| --- | --- | --- | --- |
| Station address | `gs_base_url`, `gs_skip_tls_verify_*` | yes | Native only |
| Session token | `auth_session_v1` (per host scope, max 20) | yes, if `remember_me` | Live authority (command proxy) is never restored from cache |
| Layout | `gs_layout_cache_v10_<base>` | yes | Shown immediately, replaced by `/api/layout` |
| Calibration layout and file | `gs_calibration_layout_v2_*`, `gs_calibration_file_v2_*` (another document than `/api/calibration`: the key plus its endpoint), drafts `gs_calibration_draft_v2_*` (with the document and sensor they edit) | yes | Re-read on open; drafts are client-only |
| Map config, view, tiles | `gs26_ground_map_config_v1`, `gs26_ground_map_state_v3`, tile cache (`gs26_tile_cache_enabled`, budget `gs_cache_budget_mb`) | yes | Map works offline from cached tiles |
| Telemetry rows | `gs_telemetry_rows_cache_v1` (opt-in `gs_data_cache_enabled`) | yes | Discarded on reseed; history comes from `/api/recent` |
| Alert acks, dismissed notifications, dismissed board aborts | `gs_last_warning_ack_ts`, `gs_last_error_ack_ts`, `gs_notification_dismissed_ids_v1`, `gs_dismissed_board_aborts` | yes | Shared acks come from `AlertAckState` when enabled |
| UI preferences | theme, language, tabs, units, chart options, personal dashboard, watch settings (`watch_settings_v1`), proximity prefs | yes | Watch settings also sync via `/api/account/client-settings/watch` |
| Native app icon | Device launcher or desktop app preference (for example, `dish`) | yes | Local to the installed app. Read the device again after changing it. Android also shares its selection with a paired Wear OS watch. |

Nothing persisted locally grants command authority. After a disconnect the UI
keeps the last values with a stale/disconnected banner, reconnects
automatically, and replaces history with a fresh `/api/recent` seed.
[offline-preview.md](offline-preview.md) describes the disconnected native
preview.

#### Sensor readouts

Stale readings and status labels follow one rule
(`src/telemetry_dashboard/data/sensor_freshness.rs`) covers every live sensor
readout: dashboard cards and pinned telemetry, Data readouts, live-diagram
readings and the watch items. A reading older than its stale limit (10 s;
a diagram's `stale_ms`, a watch item's own limit) shows "No data" as its
value, never the old number; the last value follows only as small text
("last 898.94 psig, 17 min ago"). The age is the time since the UI received
the row (rows from `/api/recent` age from their timestamp). When the layout's
`channel_statuses` names a status channel for the reading and the status row
received with it (at most 500 ms earlier) has a labelled value, the label
(e.g. "No sensor") is shown instead of the number. GroundStation26
`/api/watch/status` applies the same stale rule.

### 3.4 No fix is no position

A receiver without a fix, an unset field or a zeroed buffer reads exactly
(0, 0), so the station and the app treat (0, 0), non-finite and out-of-range
coordinates as no position (GroundStation26 `backend/src/geo_valid.rs`, the
app's `src/geo_position.rs`). The station serves such a position absent or
null, never `0, 0`: the `GET /api/antenna/status` roles, `GET /api/gps`,
`GET /api/watch/status` targets (whose `gps_altitude` item then reads
"No fix" with no `value`, as the phone's snapshot does), live flight tracks,
replay trajectories and recovery tracks. Saving a (0, 0) station position or
launch site is refused (400). Exports leave a no-fix coordinate empty and
text reads "No fix". The app still checks every position it receives.

---

## 4. WebSocket channels

### 4.1 Main channel `GET /ws`

URL: `{base_ws}/ws?token=<token>` (token omitted when signed out). Handler:
`handle_ws_message` and `try_handle_ws_telemetry_message_fast` in
`src/telemetry_dashboard/dashboard_transport.rs`; enum `WsInMsg` in
`src/telemetry_dashboard/dashboard_messages.rs`. Frames are JSON
`{"ty": "<Variant>", "data": <payload>}`; unit variants have no `data`.
Examples: [api-examples/websocket-messages.json](api-examples/websocket-messages.json).

Inbound (backend to UI), every variant the UI handles:

| `ty` | Payload | UI effect |
| --- | --- | --- |
| `Telemetry` | one `TelemetryRow` | Fast path; queued for charts/cards (backend currently sends only batches) |
| `TelemetryBatch` | `TelemetryRow[]` | Fast path; main live data. Row: `timestamp_ms` i64, `received_timestamp_ms` i64?, `source_timestamp_ms` i64?, `data_type` string, `sender_id` string?, `values` (f32 or null)[], `over_range`/`over_range_low` u32 bitmasks? ([backend-recent-streaming.md](backend-recent-streaming.md#telemetryrow-shape)) |
| `FlightState` | `{state, ...StateDetail}` (fill sub-phase, FC phase flattened) | Header state, mission phase |
| `MissionPhase` | `MissionPhaseView` | Mission-phase strip |
| `FlightMaxima` | `FlightMaximaView` | Max altitude/velocity readouts |
| `FcEstimator` | `FcEstimatorView` | Estimator notice |
| `IgtStatus` | `igt::IgtStatus` (same as `GET /api/igt`); `thrust_stream` (`igt::ThrustStream`: `state`, `state_label`, `level`, `rows[{label, value, level}]` shown as given, plus counters) or null — GroundStation26 `docs/integrated-ground-test.md` 13.7 | Ground-test ticket panel, IGT banner (thrust stream rows) |
| `ProximityLock` | `proximity_lock::Status` (same as `GET /api/proximity`) | One-shot proximity warnings, Settings → Ground Station → Safety status |
| `LaunchClock` | same as `GET /api/launch_clock` | T-clock |
| `Warning`, `Error` | `{timestamp_ms, message, condition?}` (`condition` flattened `ConditionLink`) | Alert lists, badges |
| `AlertAckState` | `{warning_ack_timestamp_ms, error_ack_timestamp_ms, history_cleared_through_ms?}` | Shared acknowledgements |
| `AlertConditions` | `alert_conditions::Snapshot` | Active-condition panel; an undecodable frame invalidates the view |
| `BoardStatus` | `{boards: BoardStatusEntry[]}` (same as `GET /api/boards`) | Connection tab, board freshness |
| `BoardAbort` | `BoardAbortSnapshot` (same as `GET /api/board_abort`) | Board abort banners, launch gating. Give each entry of `active_errors` its own `source` (GroundStation26: `board_abort:<board>`); the app also shows entries that share `board` and `source` |
| `NetworkTopology` | same as `GET /api/network_topology` | Topology tab |
| `Notifications` | `PersistentNotification[]` | Notification centre history (never pops up) |
| `Notification` | `PersistentNotification` | One live information popup, dedupe by `(id, timestamp_ms)`. It slides in, auto-dismisses after 5 s with a fade, and holds while the operator hovers, touches, presses or keyboard-focuses it (at least 2 s more after that ends). Example: the station's "Igniter fired: current rose to X A (estimated)" ([fixture](../tests/fixtures/backend-contract/websocket/notification-igniter-fired.json)) |
| `Messages` | `PersistentNotification[]` | Messages tab |
| `ActionPolicy` | same as `GET /api/action_policy` | Button enable/blink/reason; `command_flags` (the station's per-command flags: `emergency`, `bypass_proxy`, `blocked_by_board_abort`, `phase_step`, `permission_alias`; [detail](backend-api.md#get-apiaction_policy)) are what the generic command code asks, through one resolver (`src/control_flags.rs`): for a command the app knows its built-in copy is used and the declaration is advisory (mismatches logged); for another command a declaration may only add `blocked_by_board_abort`. The `emergency` control (ABORT) is never disabled or greyed, whatever its `enabled`, `software_buttons_enabled` or the board-abort state say (every write of a policy into a dashboard signal goes through `set_action_policy`, which marks it enabled: seed, `/ws`, post-send resync, RRLS poll, mode switch); only account permission can hide it. `controls[].disabled_reason` is the card's title and the line a try on the disabled card shows; `controls[].attempt_message` (optional, the proximity lock) marks a control the lock alone disables: the card shows a "Locked" badge and, only when tried, that one short line with `disabled_reason` behind (i); `controls[].confirm` (optional, `{id, title, message, button}`, GroundStation `sequences::CommandConfirm`) is a press the station wants confirmed now: the press shows that dialog (title, message and the confirm button's text; Cancel sends nothing) and the confirmed press goes out with the id (`{"cmd", "confirm": id}` on `/ws`, `{"command", "confirm"}` on `POST /api/command`). It is the one dialog of that press: it replaces the app's own copy and the layout's `confirm` for the same command (`command_confirmation::dialog`). A `confirm` without an `id`, or not an object, reads as absent. The station refuses the plain press while it is set (today: Nitrogen and Nitrous opens during a seeded FC post-launch hold, GroundStation26 `docs/frontend/api.md`; StartFill with id `fill_zero_continue`, "Zero not confirmed", while the station's automatic zero before a fill is off and the cell was not zeroed for this fill, GroundStation26 `gse/fill_zero.rs`; every StartFill press, mouse, touch or key, on the Actions tab goes through this dialog, `actions/fill_zero_confirm_tests.rs`, `tests/fill-zero-confirm-browser.mjs`). The HITL interlock toggles on the board-abort card ask the same way; the watch cannot send the id, so it shows such an action disabled ("<title> Confirm in the app", `watch_companion::actions::needs_app_confirmation`); Abort never waits for a dialog |
| `FillTargets` | same as `GET /api/fill_targets` | Fill panel |
| `RecordingStatus` | same as `GET /api/recording_status` | Recording indicator |
| `NetworkTime` | same as `GET /api/network_time` | Network clock offset |
| `StationModeChanged` | `{mode?, label?, policy_epoch?, layout_revision?}` | Re-read `/api/layout` and mode status; keep session |
| `DashboardReset` | none | The station reset its data: clear what is shown and reseed from `/api/recent` |
| `CalibrationChanged` | none | Reseed the history from `/api/recent`. Cards keep their last values until the reseed and the next live rows replace them (never a blank or no-data state while samples arrive); the station also sends it on every connect |
| `ResourceSnapshot` | `{version: 1, paths: string[], resources: Resource[]}` | First frame of a connection to a current station: the status routes it pushes to this session (capability flag) and their current replies. Those routes stop being polled (section 4.1.1) |
| `Resource` | `{path, status, body}` | One pushed route's new reply: `status` is the HTTP status the route would answer, `body` its JSON (a refusal's text as a JSON string) |

Outbound (UI to backend): commands only, as text frames
`{"cmd":"<CommandName>", "policy_epoch"?: "<epoch>", "control_origin"?: "<origin>", "confirm"?: "<id>"}`
(`CommandOwner::wire_message` in `command_owner.rs`; `confirm` only after the
operator confirmed that control's action-policy `confirm` dialog, with its `id`). Command names come from
`layout.actions_tab` / `action_policy.controls[].cmd`; what the generic command
code does with one is read through flags (`action_policy.command_flags`, advisory for
the commands the app knows); the UI hard-codes a few
(section 7). The UI sends no subscriptions, pings or acks on `/ws`; native
builds answer WebSocket Ping frames.

Reconnect and idle behaviour:

- No inbound frame for more than 15 s: close, reconnect, reseed
  (`ws_activity_expired`). The backend should send at least one frame
  (e.g. `NetworkTime` or a telemetry batch) every few seconds.
- Reconnect delay 250 ms when the page is visible, 1.5 s when hidden.
- Native connect timeout 8 s (`GS_WS_CONNECT_TIMEOUT_SECS`, 3-30).
- After reconnect: flight state, layout and action policy are re-read, then
  the seed list in section 2 step 6.
- Frames from a superseded connection, station or sign-in are dropped
  (`incoming_epoch.rs`).

### 4.1.1 Pushed status routes (optional)

A station may push status routes over `/ws` instead of having them polled.
Handled in `src/telemetry_dashboard/transport/status_push.rs`; the station side is
GroundStation26 `backend/src/resource_push.rs` (`docs/frontend/api.md`,
"Pushed status routes"). Fixtures: `websocket/resource-snapshot`,
`websocket/resource`.

- **Capability.** The first frame of a connection is `ResourceSnapshot`
  (`version` 1). Its `paths` are the routes this session is pushed, with the
  current reply of each in `resources`. Frames from older stations never
  carry it, so nothing changes for them: every panel polls as before.
- **Reads.** Every HTTP GET helper asks `station_link::request` first, which
  answers a pushed path from the last `Resource`/snapshot reply (status and
  body as HTTP would have returned them). Panels keep their decode and
  staleness code; only their timer becomes `status_push::wait(path, poll_ms)`,
  which returns as soon as the route changes and otherwise wakes every 3 s
  without a request.
- **Freshness.** A pushed value is only vouched for while the socket is live:
  after a disconnect, or 3 s without any frame (the station sends
  `NetworkTime` every second), pushed paths answer HTTP 503 "Live connection
  is reconnecting" from the cache, so panels apply their existing outage
  rules while the socket's own reconnect restores a fresh snapshot. No polls
  start during that time. If the socket has not delivered a new snapshot
  within 5 s, panels poll over HTTP at their old intervals until it does.
- **Scope.** The capability is per connection epoch and sign-in: another
  station, a reconnect after sign-in or sign-out, or a snapshot with another
  `version` drops it. A path not listed is read over HTTP as before.
- **Hidden pages.** In the browser, `Resource` frames update the store
  directly from the socket callback, so the data stays current while a
  hidden page's runtime pump is throttled; panels render on their next wake.

The routes GroundStation26 pushes: `/api/gse/status`, `/api/station_mode`,
`/api/station-modes`, `/api/rrls/control`, `/api/recovery`,
`/api/radio/reject-test`, `/api/rrls/status`, `/api/igt`, `/api/proximity`,
`/api/board-config/status`, `/api/radio/modem`, `/api/radio/link_stats`,
`/api/antenna/status`, `/api/flight_phases`, `/api/firmware-sim`,
`/api/los_prediction`, `/api/recovery_search/searched_area`, `/api/sim/progress`.

### 4.2 Raw stream feed

`GET /api/stream/raw/ws?token=<stream token>&types=<glob,...>&senders=<id,...>&max_hz=<n>`
(and the NDJSON twin `GET /api/stream/raw`). The UI only builds these URLs for
copy/paste and lists the catalog and tokens; it does not consume the feed
itself (`src/telemetry_dashboard/data/raw_streams_tab.rs`). See
[live-diagrams.md, "Raw streams tab"](live-diagrams.md#raw-streams-tab) and
GroundStation26 `docs/backend/raw-stream-feed.md`.

### 4.3 Voice chat

`GET /api/voice/ws` is opened by the phone's watch voice relay
(`src/telemetry_dashboard/watch_companion/voice_relay.rs`: first text frame is
an auth message with a voice grant token and codec, then binary audio frames)
and by the watch apps directly (`watch/apple/GS26Watch/VoiceSession.swift`,
`watch/wear/core/.../Voice.kt`). The in-app voice tab embeds the station page
`/radio?embedded=1`, which opens its own socket. See
[watch-companion.md, "Voice"](watch-companion.md#voice) and GroundStation26
`docs/backend/crew-voice.md`.

The voice page's `auth` adds `"wait": true` (wait for a place in a full call
or until a disable ends; the station answers `waiting` and later `joined` on
the same socket), `"rejoin": true` on an automatic rejoin (refused with
`{"type":"error","code":"kicked"}` after a kick) and `"device"`, the page's
device id (the app's id for this run from `gs26-session`, else one per page)
that the station's kick fence holds. It reads `joined.can_moderate`,
`moderation` (`muted`, `deafened`: the station's mute/deafen of this account),
`moderation_list` (administrators: `disabled[]` with `user`, `remaining_ms`,
`by`, and for a restored disable the station's clock cannot judge yet
`clock_synced: false`, `ends_at_ms` and `note`, which the page shows in place
of the time left) and the roster's `admin_muted`/`deafened`/`admin` (administrators get
no moderation controls on another administrator's row; the station refuses
moderating one with 403), and administrators post
`POST /api/voice/moderation` (`{action, peer | user, minutes?}`). The same
account state reaches beyond the call (GroundStation26
`docs/backend/crew-voice.md`, "Beyond the call"; administrators exempt): the
commentary socket `/api/program/commentary/ws` sends the call's `moderation`
message (a muted account's frames are dropped at the station) and, for a
disabled account, `{"type":"waiting","reason":"disabled","remaining_ms","message"}`
in place of (or after) `joined`, then `joined` again on the same socket when
the disable ends; it refuses with `{"type":"error","code":"moderation_unavailable"}`
while the station cannot read its stored moderation. The studio audio desk
(`studio-audio.js`) shows these and keeps commentary's microphone off while
held. `GET /api/media-assets/program/audio` leaves crew and radio frames out
for a deafened account (commentary frames stay, `cursor` still advances) and
adds `"moderation":{"deafened":true,"message":…}`; the programme player
(`program-audio.js`) shows that message in place of "Voice chat included".
While an administrator has deafened the whole stream the batch has no crew or
radio frames for anyone and carries `"stream_deafened":{"message":…}`, which the
player shows first. The broadcast studio reads `GET /api/voice/stream-deafen`
(`deafened`, `readable`, `saved`, `unsaved`, `by`, `message`, `can_change`) every
3 s for its notice and, when `can_change`, posts `POST /api/voice/stream-deafen`
`{"deafened": bool}` (`stream_deafen.rs`). A refusal, including 503 for a change
the station applied but could not save (`saved: false`, `error`), and a `GET`
with `unsaved` are shown as an alert (`role="alert"`), never as success.
`stream_deafened` in `/api/voice/status` is public (any viewer). The broadcast settings it posts to
`/api/live_streams/control` round-trip `comms_audio_gain_db` and
`commentary_audio_gain_db` (dB, the station accepts -24 to +12), set with the
studio's two level sliders.
The dashboard's `gs26-session` message to the embedded page carries `link` (its
own link to the station), `account` (the signed-in username, empty when
signed out), `device` (a random id per app run, memory only) and `intent` (the page's last `gs26-intent`, kept per station and
account sign-in in memory only, `media/stream_intent.rs`), so a reloaded frame
rejoins while the app runs and a relaunched app joins nothing. A session for
another account, or none, drops the intent in the dashboard and the page (a
renewed token of the same account keeps it); the camera page stops sharing on
any new session. The watch relay and
watch apps send neither field and keep today's behaviour.

---

## 5. Route reference

Columns: Method; Path (variable segments as `{name}`, query parameters listed
separately); Body / response; Used by; Permission (what the UI checks; the
backend enforces); On failure (codes in 1.3). "Detail" links point to the
schema. Where the path is built at run time, the variable segment is shown as
`{name}`.

### 5.1 Session, discovery and connection

| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| GET | `/api/auth/session` | → `SessionStatus` ([detail](backend-api.md#get-apiauthsession)) | `auth.rs`, `native_station.rs` (handover check), connect test | none | sign-in screen; P |
| POST | `/api/auth/challenge` | `{username}` → `{challenge_id, algorithm, iterations, salt_b64, server_nonce_b64}` | `auth.rs` | none | M |
| POST | `/api/auth/login` | `{username, challenge_id, client_nonce_b64, proof_b64, remember_me}` → `{token, session}` ([detail](backend-api.md#post-apiauthlogin)) | `auth.rs` | none | M |
| POST | `/api/auth/logout` | empty → any | `auth.rs` | session | local session cleared anyway |
| GET | `/api/station/discovery` | query `nonce` → signed station identity (Ed25519 over nonce) | `native_station.rs`, `static/station_discovery.js` (paired failover) | none | candidate ignored |
| GET | `/api/gps` | → rocket GPS seed or null (null also for a no-fix row: (0, 0), not a number, or a `GPS_NAV` fix type 0/1) ([detail](backend-api.md#get-apigps)) | connect test only | view_data | P |
| GET | `/tiles` | probe only (any of 200/403/404) | connect test | none | P |

### 5.2 Live telemetry, history, alerts and notifications

| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| GET | `/ws` | WebSocket, section 4.1 | `dashboard_transport.rs` | view_data | reconnect loop |
| GET | `/api/recent` | query `display=true`, `max_rows` → `TelemetryRow[]` (may stream) ([detail](backend-api.md#get-apirecent), [streaming](backend-recent-streaming.md)) | reseed (`dashboard_transport.rs`), connect test | view_data | K (keeps existing history) |
| GET | `/api/system/time` | → `{utc_ms, ...ClockStatus}` | reseed clock alignment; Settings → System clock | view_data | K / M |
| POST | `/api/system/time` | `{utc_ms, ...}` → `ClockStatus` | Settings → System clock (`recording_download.rs`) | `set_system_time` | M |
| GET | `/api/alerts` | query `minutes` → `[{timestamp_ms, severity:"warning"\|"error", message, condition?}]` ([detail](backend-api.md#get-apialerts)) | seed, connect test | view_data | K |
| POST | `/api/alerts/ack` | `{warning_timestamp_ms, error_timestamp_ms}` → `AlertAckStateMsg` ([detail](backend-api.md#post-apialertsack)) | alert badges | send_commands (Actions); hidden without it | local ack only |
| GET | `/api/alerts/reviews` | → `{version, can_review, can_review_outages, reviews:[{run_authority, authority, occurrence_id, source, action, reviewed_by, reviewed_at_ms}]}` ([detail](backend-api.md#get-apialertsreviews-and-post-apialertsreviews)) | Warnings and Errors condition rows, header attention (`alerts/occurrence_reviews.rs`) | view_data | reviews stay on this device |
| POST | `/api/alerts/reviews` | `{authority, occurrence_id, action:"acknowledge"\|"dismiss"}` → `{review}` ([detail](backend-api.md#get-apialertsreviews-and-post-apialertsreviews)) | Acknowledge / Dismiss on a condition row | signed-in send_commands (Actions), 403 `actions_required` otherwise; admin for a board outage | kept on this device |
| POST | `/api/alerts/history/clear` | `{confirm:true}` → `{history_cleared_through_ms, ...}` | Errors tab | admin or operator per backend | M |
| GET | `/api/notifications` | → `PersistentNotification[]` ([detail](backend-api.md#get-apinotifications), [fixture](../tests/fixtures/backend-contract/notifications/igniter-fired.json)) | seed | view_data | K |
| POST | `/api/notifications/{id}/dismiss` | empty → 2xx ([detail](backend-api.md#post-apinotificationsiddismiss)) | notification centre | view_data | local dismiss kept |
| GET | `/api/messages` | → `PersistentNotification[]` ([detail](backend-api.md#get-apimessages)) | seed | view_data | K |
| GET | `/api/boards` | → `{boards:[{board, board_label, sender_id, seen, packet_count, last_seen_ms?, age_ms?}]}` ([detail](backend-api.md#get-apiboards)) | seed, Connection tab | view_data | K |
| GET | `/api/network_topology` | → topology ([detail](backend-api.md#get-apinetwork_topology)); `link_health:[{id, label, state, age_ms, stale_after_ms, lost_after_ms, summary, detail}]` (optional; `state` fresh, stale, lost, idle or unknown; the station's links to the fill system, the AV bay and the RRLS, bound by the System overview as `{"status": "link:<id>"}` and aged by the client against the given limits; fixture `network-topology/link-health`; [live-diagrams.md](live-diagrams.md#link-health)); each `health[]` row may carry `health_lines:[{key, name, badge, tone, value}]` (tone healthy, warning, unhealthy, neutral or stale), station-described lines the network health card renders as given beside its own Network/State/SD lines (the FC's SD card and Kalman filter: Disabled, Armed or Running with the FC state and who started it; Unknown without a fresh FC report) | seed, Network tab | view_data | K |
| GET | `/api/network_time` | → `NetworkTimeMsg` ([detail](backend-api.md#get-apinetwork_time)) | seed | view_data | K |
| POST | `/api/network_time` | `{source:"client", utc_ms}` → any | Settings → Station clocks (`actions_tab.rs`) | send_commands | M |
| GET | `/api/recording_status` | → `RecordingStatusMsg` | seed | view_data | K |
| GET | `/api/i18n/catalog` | query `lang` → `{lang, translations:{en:text}}` ([detail](backend-api.md#get-apii18ncataloglangcode)) | language switch | none | English shown |
| POST | `/api/i18n/translate` | `{target_lang, texts[]}` → `{translations}` ([detail](backend-api.md#post-apii18ntranslate)) | language switch | none | English shown |
| GET | `/api/stream/raw/catalog` | → streams seen with rates | Raw streams tab | view_data | M |
| GET | `/api/stream/raw` | query `token`, `types`, `senders`, `max_hz`; NDJSON | URL shown for copy only | stream token | n/a |
| GET | `/api/stream/raw/ws` | same query; WebSocket | URL shown for copy only | stream token | n/a |
| GET | `/api/admin/stream-tokens` | → `{tokens:[{id, scope, issuer?, expires_at_ms?, last_used_ms?}]}` | Raw streams tab | admin | M |
| POST | `/api/admin/stream-tokens` | `IssueRequest` → issued token (shown once) | Raw streams tab | admin | M |
| POST | `/api/admin/stream-tokens/{id}/revoke` | `{}` → `{revoked}` | Raw streams tab | admin | M |

### 5.3 Layout, configuration, map and positions

| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| GET | `/api/layout` | → `LayoutConfig` ([detail](backend-api.md#get-apilayout), examples [full](api-examples/layout.full.json) / [minimal](api-examples/layout.minimal.json)); optional vehicle bindings `gps:{data_types[], lat_index, lon_index, alt_index}`, `watch_items:[{id, channels:[{data_type, sender_id?, index}]}]`, `live_summary:[{label, unit, decimals, channels:[{data_type, sender_id?, index}]}]` (the lock-screen live status readings, at most 4; [live-activity.md](live-activity.md)), `channel_statuses:[{data_type, sender_id?, index, status:{data_type, sender_id?, index}, labels:{"<integer>": "<text>"}}]` (a status channel that stands in for a reading: a status row received with the reading, at most 500 ms before it, whose value is a key of `labels` shows that label, e.g. "No sensor", instead of the number on dashboard cards and Data readouts; [sensor readouts](#sensor-readouts)), `actions_tab.controls:[{cmd, label}]`, `actions_tab.fill_target_fluids:[{id, label}]` (section 6.1); `actions_tab.actions[].section` and `.section_label` (the backend's Actions section id and its operator label; the watch's header for a signed-out phone's layout actions), `actions_tab.actions[].role` (the button's colour role, GroundStation `sequences::control_role`: `danger`, `valve_dump`, `valve_vent`, `valve_pilot`, `valve_nitrogen`, `valve_nitrous`, `fill_lines`, `fill_sequence`, `ignition`, `fc`, `av_bay`, `recovery`, `testing`, `neutral`; the station serves only the key, the colours are the app's one table `watch/action-roles.json`, `actions/tile_style.rs`, shared with both watches; absent or unknown (a station built before it served `role`): the command's role from that table's `command_roles` (a copy of `control_role`'s per-command keys), else the section's role; the layout's `bg`/`border`/`fg` no longer colour the Actions tab), `actions_tab.actions[].confirm:{title, message, button}` (optional: the UI asks for confirmation with that text before sending the command; while the action policy serves its own `confirm` for the command, that dialog is shown instead, never both. For the commands with built-in confirmation text, `ResetFlightState`, `ResetTClock` and `IgtExit`, the app's own text is shown instead and the layout's is ignored (`command_confirmation.rs`); the watch does the opposite and prefers the layout's text (`watch_companion/protocol.rs`). `IgtEnter` and `IgtThrust` never use this dialog: they go through their own ticketed, typed confirmation (entering fires the pyros)); `live_diagram` (the live-diagram view for the served mode, from the layout's `live_diagrams` map; absent from older stations: the tab falls back to the mode flags); `launch_capture_window_ms` (how long after the launch-clock anchor the dashboard keeps its launch capture; absent: 30 000 with `test_fire_mode`, else 600 000) | dashboard, mode switch, vehicle export, live diagrams | view_data | cached layout or error banner |
| GET | `/api/diagrams` | → `{diagrams:[topology], errors:[{file, error}]}`: one view per station mode (`flight`, `test_fire`, `ground_test`) and `network`, served expanded (a file's `include`, the ground test taking the flight view's AV bay and station frames, is resolved by the station; a view still carrying `include` is expanded by the client too); an older station or bundle may serve `fill`, `av_bay`, `stand` (still shown). Bindings may name `{"status": "link:<id>"}` (an entry of the topology's `link_health`) and edges may be `spi`; a reading may carry `priority` (its rank among the key values of the phone summary, lowest first; [live-diagrams.md](live-diagrams.md#size-on-screen)) | System overview tab, id `live-diagrams` ([live-diagrams.md](live-diagrams.md)); Mission Live's no-camera view, only when at least one valid topology is served | view_data | H (bundled copies; Mission Live keeps the programme's valve panel) |
| GET | `/api/definitions/version` | → `{layout, diagrams}`: 16-hex content hashes of what `/api/layout` and `/api/diagrams` serve now (`Cache-Control: no-store`); contract fixture `definitions/version` | Polled every 10 s while the page shows; the System overview re-reads `/api/diagrams` and the dashboard re-reads `/api/layout` only when its hash changed ([live-diagrams.md](live-diagrams.md#changes-on-the-station)) | view_data | L (404: not polled again until the app reloads; changes then show after Reload) |
| GET | `/api/vehicle_visualization` | → `VehicleVisualizationConfig` ([detail](backend-api.md#get-apivehicle_visualization), [example](api-examples/vehicle-visualization.json)) | Vehicle tab, replay export | view_data | H |
| GET | `/api/map_config` | → `{max_native_zoom, max_display_zoom, default_center_lat, default_center_lon, default_zoom, map_title, tracked_asset_label}` ([detail](backend-api.md#get-apimap_config), [example](api-examples/map-config.json)) | Map tab, watch map sync, connect test | view_data | cached config; watch plans z15 |
| GET | `/tiles/{z}/{x}/{y}.jpg` | JPEG tile ([detail](backend-api.md#get-tileszxyjpg)); `x-gs26-tile-source: fallback:<z>` marks one made up from a coarser tile (shown, never cached) | map (browser direct; native via local `gs26://` / `gs26.localhost` proxy in `main.rs`), watch direct | none: the browser loads tiles as images without a token, so tiles must not require sign-in (like `/terrain`); watch direct sends its watch token | blank tile (204 or 404 for a missing tile) |
| GET | `/terrain/{z}/{x}/{y}.png` | cached Terrarium DEM tile, 404 when not cached ([section 12](#12-terrain-and-the-3d-map)) | tools; the UI reads the decoded grid below | none (like `/tiles`) | — |
| GET | `/api/terrain/heightmap` | query `lat`, `lon`, `extent_m` (200–60,000, default 12,000), `size` (2–257, default 129) → `gs26.heightmap` grid or `{available:false, reason}` ([section 12](#12-terrain-and-the-3d-map)) | Map tab 3D view | view_data | flat ground at pad altitude, then the plain reference ground |
| GET | `/api/terrain/status` | query `lat`, `lon`, `radius_m` (default: launch site, 6 km) → `{dem, imagery, check, buildings?, download_hint?}` coverage | Map tab 3D view (the fallback centre when there is no track); the map's "No map tiles from the station" notice (`imagery.available` false, or every `check.imagery[].present` 0: "... around the launch site"; polled every 60 s while the map is open) | view_data | coverage unavailable |
| GET | `/api/flight_phases` | → `{source, window_start_ms, current_phase, phases, events, source_sender_id, points, sampled}` ([section 12](#12-terrain-and-the-3d-map)) | Map polls the current flight track every 2 s and colours it by phase in 2D and 3D. | view_data | no track |
| GET | `/api/station_positions` | → `{revision, ground_station, rrls, pad, rocket, rocket_mode, updated_at_ms, updated_by, launch_site?, launch_site_supported?}` document; `rocket_mode` is `auto` (GPS, else the manual rocket position), `manual` or `gps`; `launch_site` is the configured FC launch site `Site` (null: the FC's compiled default), `launch_site_supported` is false on the RRLS (no Launch site row) | Admin → Station locations (GroundStation, RRLS, Pad, Launch site, Rocket rows; each with "Use this device’s location") | admin | M |
| POST | `/api/station_positions` | `Update` = `{expected_revision, ground_station, rrls, pad, rocket, rocket_mode, launch_site?}` (every row; an omitted row clears; a (0, 0) row or launch site is refused with 400; `launch_site` only when the Launch site row changed: a `Site`, or `null` to reset to the compiled default, sent after a confirmation that names the source and accuracy) → document | Admin → Station locations | admin (a launch site change: admin on the primary station; 403/400 before anything is saved) | M |
| GET | `/api/antenna/status` | → `{rocket?: StationFix, ground_station?: StationFix, rrls?: StationFix, pad?: StationFix, ...rssi}` (`rocket` follows `rocket_mode`: `manual: true` when it is the manual position; `pad` is the saved pad, always `manual`); `StationFix` = `{latitude, longitude, altitude_m?, altitude_reference?, accuracy_m?, age_ms, stale, source, manual}`; a role without a real position (no fix, (0, 0), not a number) is absent/null, never `0, 0` (see [No fix is no position](#34-no-fix-is-no-position)) | Map markers (2D and 3D, incl. the pad), Data tab "Positions" card (rocket, pad, GS and RRLS coordinates with provenance, on the layout's GPS category or the first one), antenna aiming, system overview, custom dashboard, watch, flight replay ground-station camera | view_data | K |
| GET | `/api/fc/launch-site` | → `{configured?: Site, compiled_default?: Site, fc_reported?: Site, confirmed, pending}`; `Site` = `{lat_deg, lon_deg, alt_msl_m}` | Admin → Station locations → Launch site row (the FC's state, compiled default and reported site; re-read every 5 s) | view_data | M |
| PUT | `/api/fc/launch-site` | `Site` or `{reset: true}` → the status | not used by the UI (the row saves through `POST /api/station_positions`) | admin | — |
| GET | `/api/station/settings/access` | → `{version, settings:[{id, section, label, requires:[[need]], editable, confirm:"required"\|"none", affects}]}` (version 2 adds `confirm` and `affects`: whether a change asks first and what it affects; a row without `confirm` asks first; `app_settings`: the app-local `app:` ids whose confirmed change the station audits, the `required` rows of the app's `LOCAL` table); needs `signed_in`, `send_commands`, `command:<name>`, `calibration_view`, `calibration_edit`, `set_system_time`, `admin`; `parameter:<id>` entries for the station parameters; the administration categories are sections `users`, `pairing`, `locations`, `sequence_access`, `physical_panel`, `power` | Settings → Ground Station: only settings with `editable` are shown and a section with none is not listed (administrators: everything); no read-only, disabled or "needs permission" copies. Read again when the account or its permissions change, and on Reload | view_data | H (while reading: a status line; an error: the reason and "Try again", no settings) |
| GET | `/api/station/parameters` | → `{version, revision, parameters:[{id, label, section, group, unit, type, min, max, step, default, value, configured, help, edit_permission, editable, updated_at_ms?, updated_by?, control?, choices?:[{value, label, disabled_reason?}]}], warnings?:[{id, target, target_psi, regulator, regulator_label, regulator_psi, sections, basis?, message}]}` ([detail](backend-api.md#get-apistationparameters)); generic list of equipment values set ahead of time (today the N2 and N2O regulator set pressures and the N2 bottle pressure) | Settings → Ground Station: one card per `group` in the section `section` names (unknown keys: Fill & launch), help behind (i); each warning's `message` in the sections it names (a set point above its regulator; re-read every 2 s while open). A row with `control:"boolean"` (an `integer` 0-1, `step` 1, exactly two `choices` with values 0 and 1; today `stream_voice_levelling`) is an on/off switch showing the label of its current choice; a row with valid `choices` (labelled, unique, in range, its value and default among them; no `control` or `"choice"`) is a button group for up to three and a select for more (settings select rule); a choice with `disabled_reason` is shown, not choosable, with the reason beside its label. A switch, button or select only stages the value: Save and its confirmation (which names the choice labels) send it, nothing is sent by a key press or timer. Any other `control`, or choices that do not fit the row, leave the range-checked number field. Same fields on the `site.` rows ([below](#configured-station-preferences)) | view_data | H (404 from an older station: nothing shown; other errors: a notice) |
| PUT | `/api/station/parameters` | `{expected_revision, values:{id: number\|null}}` (null = default; all or nothing) → the list; 400 malformed/unknown id, 403 without `edit_permission`, 409 stale revision (`{error, current}`), 422 out of range | same | per parameter `edit_permission`: `send_commands` (`admin` reserved) | M (the station's `error` text; 409 reloads the list) |
| POST | `/api/station/settings/confirmations` | `{setting, from, to, device}` (strings; `setting` a served id, `parameter:<id>` or an app-local id the access list serves in `app_settings`) → 204 (400 for any other id, 429 after 10 a minute per user, 503 when the station's database queue is busy and the row was only logged; control characters become spaces). Sent after a change the operator confirmed in the settings confirmation was accepted (or one its own dialog confirmed: the re-zero, "Set as fill targets", a launch-site change); the station writes one audit row (user, device, old and new value) and grants or refuses nothing else. Best effort: a failure is not shown | Every settings confirmation (`settings/setting_confirm.rs`) | the setting's own permission (`app:` ids: signed in) | — (no UI) |
| GET | `/api/simulator/settings` | → `{version, revision, section:"weather", settings:[{id, label, section, group, type:"bool"\|"integer"\|"select", unit, min?, max?, step?, options?:[{value, label, disabled_reason?}], default, value, configured, help, edit_permission, editable, updated_at_ms?, updated_by?}], manual:{entered_ms, entered_by, surface:{wind_mps, wind_from_deg, gust_mps, temp_c, pressure_hpa?, relative_humidity_pct?}, levels:[{h_agl_m, speed_mps, from_deg, temp_c?}]}\|null, manual_limits, provider:{enabled, name, observation_age_s?, aloft_model_run_ms?, last_error?, …}, ground_baro:{configured, latest?\|note}, precedence:[string], can_edit}` (GroundStation26 `docs/live-prediction.md`; fixtures `simulator/settings-viewer`, `simulator/settings-operator`; the list includes the Simulator's `run_kind` select `auto`/`flight`/`test_fire`, display only) | Settings › Ground Station › Weather, the Simulator Motor section's run kind select (disabled with the reason without `simulator_settings`) (the generic list rendered by type: toggle, whole number, select with disabled options showing why; one card per `group`), and the Simulator page's "Edit weather inputs" sheet | view_data; the section is listed when `settings/access` marks `simulator_weather_sources`/`simulator_manual_weather` editable | K (no Weather section) |
| PUT | `/api/simulator/settings` | `{expected_revision, values:{id: value\|null}}` → the list; 400 bad value (nothing saved), 401/403 without `simulator_settings`/`send_commands`, 409 stale revision (`{error, current}`) | same: Save settings | simulator_settings | M |
| PUT | `/api/simulator/manual_weather` | `{expected_revision, manual:{surface, levels}\|null}` → the list (the station stamps `entered_ms`, `entered_by`); 400 out of range | same: Save manual weather / Clear entry | simulator_settings | M |
| GET | `/api/launch_weather` | → `{plan, revision, updated_at_ms, updated_by, weather, label, age_s, places, saved_sites, provider_enabled, rules, limits, advisory, can_edit, edit_permission, now_ms}` ([Launch weather](#launch-weather)) | Settings › Ground Station › Flight › Apogee planner: Launch weather card | view_data | K (no card on 404; other failures say so in the card) |
| PUT | `/api/launch_weather` | `{expected_revision, plan\|null}` → the view; 400 `{error}` invalid plan, 403 without `simulator_settings`, 409 `{error, current}` stale revision | same: Save, Clear plan | simulator_settings | M (the station's `error` shown, the view read again) |
| GET | `/api/station/parameters/audit` | → `{entries:[{at_ms, by, id, label, from, to, reset}]}` | not shown yet | view_data | — |

GroundStation26 detail: `docs/backend/station-positions.md`,
`docs/backend/offline-maps.md`, `docs/backend/video-and-models.md`.

### 5.4 Flight state, launch clock, sequences and GSE

| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| GET | `/flightstate` | → `{state, ...detail}` ([detail](backend-api.md#get-flightstate)) | header, mission phase, connect test | view_data | K |
| GET | `/api/launch_clock` | → `LaunchClockMsg` ([detail](backend-api.md#get-apilaunch_clock)) | seed | view_data | K |
| GET | `/api/fill_targets` | → `FillTargetsConfig` ([detail](backend-api.md#get-apifill_targets), [example](api-examples/fill-targets.json)); optional `fill_source_choices` `[{value, label, disabled, reason, note?}]`: the station's label wins for that source; a disabled source stays in the list, not choosable, as "label — reason"; the selected source's `note` shows under the list (`station_settings::fill_source_choices`, `tests/fill-source-choices-browser.mjs`). A POST refused with 409 shows the station's text | seed, Data tab, Loadcells settings | view_data | K |
| POST | `/api/fill_targets` | `FillTargetsConfig` → same ([detail](backend-api.md#post-apifill_targets)) | Settings | send_commands | M |
| GET | `/api/auto_zero` | → `{enabled?, before_launch?}` | Settings → Fill & launch | send_commands | option shown off |
| POST | `/api/auto_zero` | `{enabled}` or `{before_launch}` → same | same | send_commands | M |
| POST | `/api/auto_zero/launch/cancel` | empty → 2xx | launch zero notice | `Launch` allowed | M |
| GET | `/api/gse/status` | → GSE status (sequences, pressures, qualification). Optional `fill_mass_limit` (also in the pushed copy): `{limit_kg, release_below_kg, release_hold_s, cell, reading_kg\|null, watched, note\|null, locked, ignored: null\|{by, at_ms, reading_kg}, refuses_open, reason\|null, ignored_notice\|null, storage_error, release_ready, reopen: {label, path, permission, shown, available, unavailable_reason\|null, confirm: {title, message, button}}, switch: {label, on, path, permission, available, unavailable_reason\|null, confirm: null\|{title, message, button}}}`. While `ignored` is set every page shows `ignored_notice` in red; while `refuses_open` it shows `reason` (warning colours). Both show `note` as a small line; while neither is set, a `note` (the station cannot watch the limit: the 50 kg cell is dead or frozen) shows alone in warning colours without the switch. Ignored and refusing offer `switch.label` to an account that may send `switch.permission`: ignoring asks first with `switch.confirm` (when set), turning it back on does not. While `switch.available` is false (true when absent) the switch is shown disabled with `switch.unavailable_reason`. While `reopen.shown` the notice offers `reopen.label` to an account that may send `reopen.permission`, disabled with `reopen.unavailable_reason` until `reopen.available` is true (false when absent); a press asks `reopen.confirm`, then posts `reopen.path`. A field without its text, or a `switch.path` outside `/api/`, shows nothing (`actions::fill_mass_limit_notice`, `tests/fill-mass-limit-browser.mjs`) | GSE panel, sequence progress, settings, fill mass limit notice | view_data | H |
| POST | `fill_mass_limit.reopen.path` (GroundStation26: `/api/gse/fill-mass-limit/reopen`) | `{}` (the station reads no body) → the new `fill_mass_limit` object, shown until the next status; 403/409 text is shown in the notice | fill mass limit notice | send_commands + `reopen.permission` | M |
| POST | `fill_mass_limit.switch.path` (GroundStation26: `/api/gse/fill-mass-limit/ignore`) | `{"ignore": true\|false}` → the new `fill_mass_limit` object, shown until the next status; 403/409 text is shown in the notice | fill mass limit notice | send_commands + `switch.permission` | M |
| GET | `/api/gse/config` | → GSE settings, incl. optional `launch_mass_min_kg` / `launch_mass_max_kg` ([detail](backend-api.md#gse-configuration-fields)) | Settings → Sequences (`gse_config_compatibility.rs`) | send_commands | M |
| POST | `/api/gse/config` | settings → saved settings; unknown keys are not sent (feature-detected); the Launch mass window is sent only when the GET carried both fields | same | send_commands | M |
| POST | `/api/gse/abort/clear` | `{}` → any | GSE panel, Actions | send_commands | M |
| POST | `/api/gse/self-test-confirmation` | `{confirmed}` → any | isolation checkbox (`actions_tab.rs`) | send_commands | M |
| POST | `/api/gse/cold-flow/start` | `{}` → any | cold flow, sequence host | send_commands | M |
| POST | `/api/gse/cold-flow/release` | run intent → any; the Release button follows the run's live gate `sequence_progress.controls[].release: {allowed, reason}` (optional, served while the cold flow awaits its release): present, the button is drawn, disabled with the station's `reason` when `allowed` is false (a launch lock); absent (older stations), the button shows only while the run's `cold_flow_release_allowed` is true (`sequence_progress_view.rs`) | sequence host | send_commands | M |
| POST | `/api/gse/cold-flow/override` | `{reason}` → any | GSE panel | send_commands | M |
| POST | `/api/gse/qualification/reset` | `{}` → any | GSE panel | send_commands | M |
| POST | `/api/gse/overpressure/acknowledge` | `{}` → any | GSE panel | send_commands | M |
| POST | `/api/gse/sequences/pause` | `RunKey` → any | sequence progress | send_commands | M |
| POST | `/api/gse/sequences/resume` | `RunKey` → any | sequence progress | send_commands | M |
| POST | `/api/gse/sequences/cancel` | `RunKey` → any | sequence progress | send_commands | M |
| POST | `/api/gse/sequences/dump` | `RunKey` → any | sequence progress | send_commands | M |
| GET | `/api/gse/sequences/results/{backend_instance}/{reset_epoch}/{run_id}` | → result snapshot | sequence progress | view_data | M |
| GET | `/api/gse/fill-dump-tests` | → `{version, tests:[result]}`, newest first, each without `series` but with `preview` (`[[t_s, mass_kg]]`, at most 60 points) | Sequence history → Fill and dump tests (`fill_dump_view.rs`) | view_data | M |
| GET | `/api/gse/fill-dump-tests/{id}` | → one result with `series` (`[{t_s, mass_kg, pressure_psi}]`) and `links` (`recording_id`, `recording_url`, `capture_status`, `board_files [{board, file, rows, bytes, url}]`, `daq {phase, message, done}`) | same, opened result | view_data | M |
| GET | `/api/safety/about` | → safety catalog | Settings → Safety | view_data | H |
| GET | `/api/igt` | → `IgtStatus` | ground-test ticket panel | view_data | C |
| POST | `/api/igt/prepare` | `{action}` (`enter`, `enter_thrust`; entering fires the recovery pyros, so the station asks an admin for the typed `required_confirmation`) → `Prepared` (challenge) | same | send_commands | M |
| POST | `/api/igt/confirm` | confirm request (typed text) → any | same | send_commands | M |
| PUT | `/api/igt/settings` | settings update → any | same | admin per backend | M |
| GET | `/api/checklists` | → `Document` (revision, checklists, items) | Checklists, including the read-only list ([checklist-signoff.md](checklist-signoff.md)) | signed-in view_data | M |
| POST | `/api/checklists` | `Document` (edit) → `Document` | Checklists editor | admin per backend | M |
| POST | `/api/checklists/check` | `Check` → `Document` | Checklists | signed-in view_data | M |
| POST | `/api/checklists/sign` | `{checklist_id, revision}` → `Document` | Checklists | `sign_checklists` | M |
| POST | `/api/checklists/resolve` | `Resolve` → `Document` | paired conflict resolve | admin | M |
| GET | `/api/checklists/sync` | → `SyncStatus` | Checklists | signed-in view_data | K |
| GET | `/api/checklists/export` | JSON file | Recordings → exports | view_data | M |
| GET | `/api/checklists/export.csv` | CSV file | Recordings → exports | view_data | M |

GroundStation26 detail: `docs/backend/gse-sequences.md`,
`docs/backend/checklists.md`, `docs/backend/checklist-signoff.md`.

**Full fill and dump test** (GroundStation26 `docs/backend/fill-dump-test.md`;
offered only in the Test Fire, Testing and HITL modes). The three controls are
ordinary Actions commands: `StartFillDumpTest` ("Fill and dump test"),
`OpenDumpForTest` ("Open Dump and Vent") and `EndFillDumpTest`. The station
serves them in the layout with their `confirm` text and in the action policy
with their disabled reasons; the app adds a missing one only when the policy
lists it (`actions_tab/supply.rs`) and sends nothing else. `/api/gse/status`
carries `fill_dump_test` (`version` 1, `available`, `active`; while a run
exists also `id`, `state`, `state_label`, `prompt`, `warning`, `target_kg`,
`mass_now_kg`, `pressure_now_psi`, `mass_available`, `pressure_available`,
`state_elapsed_s`, `dump_open`, `vent_open`, `durations_s` and the result
fields below). The Actions GSE sequence panel shows it as the live card
(`FillDumpLive`): the station's state label and prompt, its 20-minute warning,
mass against the target ("unavailable" when stale), tank pressure, Dump and
Vent, and the fill, hold and dump times.
While a test runs the station disables the other GSE sequence controls with
the disabled reason "Fill and dump test running: ..." (shown like any other
reason), and a dump-phase sensor fault (mass below the fault limit, or a
frozen mass or pressure) arrives as `sensor_fault` and as the `prompt`; the
app shows the station's text and decides nothing. When a run fails or is
cancelled part way the station opens Dump and Vent once by itself (result
`relief_opened`, and the `reason` ends "The station opened Dump and Vent
once."); a run interrupted by a station restart sends nothing and its
`reason` and `prompt` ask the operator to open Dump and Vent by hand. The app
sends nothing for either.

A result (`fill_dump_view.rs` `Summary`): `id`, `started_utc_ms`, `operator`,
`relief_opened` (not shown separately; the `reason` says it),
`station_mode`, `target_kg`, `state`, `state_label`, `terminal`, `reason`,
`dump_by`, `times_utc_ms` (`closed`, `fill_started`, `full`, `dump`, `abort`,
`ended`), `durations_s` (`fill`, `hold`, `dump`, `total`), `mass_kg`
(`at_fill_start`, `at_full`, `at_dump`, `peak`, `final`), `pressure_psi`
(`at_full`, `peak`, `final`), `fill_rate_kg_s`, `dump_rate_kg_s`, `warnings`,
`daq_file`. Missing values show a dash. The Sequence history tab lists the
saved tests as a card grid (date, state, fill, hold and dump time, fill rate,
mass at full, peak pressure, a small mass chart); **Open result** shows the
mass and tank pressure plots with Full and Dump marked, every value, and
download buttons for the GS capture and each attached board file (DAQ cut-out,
HTFP), or the DAQ download's status while it is pending.

### 5.5 Commands, action policy and RRLS

| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| (WS) | `/ws` | `{"cmd":...}` frames, section 4.1 | every action button | `can_send_command` + policy | button feedback times out |
| POST | `/api/command` | JSON string body, e.g. `"Turbocharge"`, or `{"command": "<name>", "confirm": "<id>"}` after the operator confirmed the control's action-policy `confirm` dialog (409 with the reason when the station wants that confirmation and it is missing); headers `X-Station-Policy-Epoch`, `X-Station-Control-Origin` when fenced → `CommandProxyStatus` (RRLS) or 2xx | RRLS primary proxy (`command_owner.rs`), GSE Supercharge (`gse_panel.rs`), watch direct link, ABORT when the live socket does not take the press (`abort_press.rs`: one `"Abort"` per press, same bearer token and fencing headers as the socket's session, no retry; 2xx reads as "station accepted" with the reply text when it is not JSON, 408/429/5xx/no answer as "not confirmed", other 4xx as "refused", no connection as "not sent") | send_commands | M |
| GET | `/api/action_policy` | → `ActionPolicyMsg` ([detail](backend-api.md#get-apiaction_policy), [example](api-examples/action-policy.json)) | dashboard, mode layout, seed | view_data | C (controls without policy stay disabled) |
| GET | `/api/rrls/control` | → `CommandProxyStatus` `{supported, paired, connected, available, supported_commands[], takeover, takeover_commands[], pending?, last?, reason}` | RRLS command routing | session | proxy treated unavailable |
| GET | `/api/rrls/status` | → `{enabled, role?, forwarding, relay_requested}` | recovery status strip | view_data | H |
| GET | `/api/board_abort` | → `BoardAbortSnapshot`; while the station is Aborted it adds `abort_progress` `{epoch, sent_ms, boards:[{board, board_label, stage: "not_sent"\|"sent"\|"acknowledged"\|"confirmed", acknowledged_ms?, confirmed_ms?, confirmed_by?: "board_report"\|"readback"}]}` (ms after the press; GroundStation26 `docs/abort-confirmation.md`), which the Errors tab shows as the Abort progress card. `not_sent`: that board's link has had no adapter since the station started. A stage that the app does not know reads as "Unknown state". Only the station's `confirmed` stage with its time reads as confirmed. A recognized `confirmed_by` adds the source label. An omitted or unfamiliar source leaves just the confirmation and elapsed time. The title names the boards of this list by `board_label` ("Abort confirmed by: …", "Waiting for: …", "Not sent to: …"); an empty list reads as "no board has confirmed it" | board abort readiness, Errors tab | view_data | K |
| POST | `/api/board_abort/refresh` | `{}` → reply | same | send_commands | M |
| GET | `/api/watch/actions` | → `ActionCatalog` `{actions:[{cmd, label, section?, section_label?, role?, abort, watch_safe, enabled, reason?, confirm?:{title, message, button}}], excluded:[{cmd, reason}], dashboard?:{items:[watch item id], actions:[cmd]}}` (a `max_per_page` field from the station is ignored: the UI's `ActionCatalog` has no such field): the watch-eligible commands the account may send (every served `actions_tab.actions` command `POST /api/command` accepts in this mode, GSE sequences included, then the station's other commands), in the layout's Actions-tab order with the layout's `label`/`confirm`; `section_label` is the section's operator label the watch shows as its Actions header (else the mode profile's `section_labels`, else the UI fallback); `role` is the button's colour role, as on the layout's actions; every label a watch can show is in contract fixture `watch/action-labels`, which the watch label-fit tests check on the smallest watches ([watch-companion.md](watch-companion.md), "Actions screen layout"); `dashboard` is the default watch dashboard (highlighted items and actions) until the user arranges their own ([watch-companion.md, "Watch tabs"](watch-companion.md#watch-tabs)). Older stations omit `confirm`/`dashboard`: no confirmation text, no default highlights. The watch's Actions tab also lists the served layout's other `actions_tab.actions` (minus `excluded` and the never-on-watch classes) as disabled ("Sign in on the phone" / "Not permitted for your account"), so it is never empty for lack of an account | watch Actions tab, dashboard, page buttons, watch settings | session | the Actions tab lists the layout's actions, all disabled |

HITL valve warning (GroundStation26 to-do 413): `action_policy.hitl_launch_reset`
`{message, launch_seen_utc_ms, commands:[cmd]}` is present in HITL after a Launch
until a Reset all boards completes. The app shows `message` as a notice on every
page while it is present, and after a command in `commands` was
sent it adds an alert naming that command, until dismissed or the warning ends
(`actions/hitl_launch_notice.rs`). The station sends the list (the manual valves,
and since GroundStation26 to-do 697 also `StartFillDumpTest` and `OpenDumpForTest`,
whose alert shows after their confirmation was accepted and the command sent); the
app keeps no copy of it. A warning only: the press is sent exactly as
before, with no extra step or delay. Older stations omit the field: no notice.

"Sent" means on either route: over the WebSocket once the frame went out, or on
an RRLS through the primary (`POST /api/command`) once the RRLS admitted it
(HTTP 202; the primary's later acceptance or rejection does not change the
alert). The press is sent exactly as before (same request, same timing, nothing
added). An RRLS shows the notice only if its mirrored policy carries the field
(tests: `tests/hitl-launch-reset-warning-browser.mjs`,
`tests/hitl-launch-reset-routes-browser.mjs`).

The command vocabulary is backend-defined (`layout.actions_tab`,
`action_policy.controls`). GroundStation26 `docs/frontend/api.md`
("Command Submission") describes the backend side.

### 5.6 Boards, network health, recovery, SD and bench tools

The Connection page reads `GET /api/alerts/disconnections` with viewing permission. The station returns its current outages and its `can_acknowledge` decision. Confirming an individual outage records an administrator’s note via `POST /api/alerts/disconnections`. Label, occurrence identity, note author and timestamps all come from the station. The independent active alert and board state continue to be displayed. [Wire fields and refusals](backend-api.md#get-apialertsdisconnections-and-post-apialertsdisconnections)



| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| GET | `/api/board-recovery/status` | → recovery `Status` (`boards[]`, permissions, mode capability, operation, confirmation) | Connectivity recovery ([board-recovery-ui.md](board-recovery-ui.md)) | view_data | C |
| POST | `/api/board-recovery/prepare` | prepare request → challenge | same | send_commands | M |
| POST | `/api/board-recovery/confirm` | confirmation → `Accepted` | same | send_commands | M |
| POST | `/api/board-recovery/query` | `{board}` → `Accepted` | same; plumbing drive (`{"board":"AB"}`) | send_commands | M |
| POST | `/api/board-recovery/finish-without-absent` | body → any | same | send_commands | M |
| POST | `/api/board-recovery/recover-station` | `{confirm:true}` → any | station recover | send_commands | M |
| GET | `/api/board-config/status` | → sync status | board config sync banner | view_data | H |
| POST | `/api/board-config/resolve` | `{item, keep}` → any | same | send_commands | M |
| GET | `/api/actuator/plumbing/status` | → plumbing drive status | plumbing drive panel | view_data | H |
| POST | `/api/actuator/plumbing/query` | `{}` → any | same | send_commands | K |
| POST | `/api/actuator/plumbing/settings` | settings → any (epoch headers) | same | send_commands | M |
| POST | `/api/actuator/plumbing/retraction-history/inspect` | `{}` → `Inspection` | retraction history | send_commands | M |
| POST | `/api/actuator/plumbing/retraction-history/reset` | body → any | same | send_commands | M |
| POST | `/api/network-health/daq/sd/retry` | `{}` → any | network health (DAQ storage) | send_commands | M |
| GET | `/api/radio/modem` | → `ModemStatus` | radio modem health | view_data | H |
| POST | `/api/radio/modem/check` | `{mode}` → `CheckReply` | same | send_commands | M |
| GET | `/api/radio/link_stats` | → `LinkStatsStatus` | radio link statistics | view_data | H |
| POST | `/api/radio/link_stats/read` | `{}` → `ReadReply` | same | send_commands | M |
| GET | `/api/radio/reject-test` | → `RadioTestStatus` | radio reject test | view_data | H |
| POST | `/api/radio/reject-test/start` | `{variant, duration_s, confirm:true}` → any | same | send_commands | M |
| POST | `/api/radio/reject-test/stop` | `{}` → any | same | send_commands | M |
| GET | `/api/sd_download` | → `{boards[], allowed, blocked_reason?, listings[], jobs[], local[]}` | SD download panel (`sd_board_download.rs`) | view_data | H |
| POST | `/api/sd_download/{board}/list` | empty → any (`board` lower-case) | same | send_commands | M |
| POST | `/api/sd_download/{board}/start` | `{dir, name}` → any | same | send_commands | M |
| POST | `/api/sd_download/jobs/{id}/cancel` | empty → any | same | send_commands | M |
| POST | `/api/sd_download/fc/resume` | `{}` → any | recording store (FC SD collection) | admin per backend | M |
| POST | `/api/sd_download/fc/stop` | `{}` → any | same | admin per backend | M |
| GET | `/api/daq/dac` | → `DacStatus` | DAQ DAC bench panel | view_data | H |
| POST | `/api/daq/dac/config` | channel config → any | same | send_commands | M |
| POST | `/api/daq/dac/disable` | `{channel_id?}` → any | same | send_commands | M |
| POST | `/api/daq/dac/preview` | config → preview | same | send_commands | M |
| GET | `/api/daq/dac/validation` | → `Validation` | same | view_data | H |
| POST | `/api/daq/dac/validation` | `{target}` → any | same | send_commands | M |
| GET | `/api/daq/dac/sweep` | → `SweepStatus` | same | view_data | K |
| POST | `/api/daq/dac/sweep` | sweep request → any | same | send_commands | M |
| POST | `/api/daq/dac/sweep/cancel` | `{}` → any | same | send_commands | M |
| GET | `/api/firmware-sim` | → simulator status | firmware simulator panel, DAC sim patch | view_data | H |
| POST | `/api/firmware-sim/control` | control body → status (sections replace; `faults` and `patch` merge per key, so the UI sends the keys it edits, off as false/0) | same | send_commands | M |

DAQ DAC output limit: the limit is at the P10 connector. `GET /api/daq/dac`
serves `connector_range_v` (currently 0.10-2.00 V), `buffer_gain` (connector
volts per DAC-pin volt, currently 1: the DAQ hardware is unreworked, so P10
follows the DAC pin) and `dac_pin_range_v` (derived: connector range / gain,
currently 0.10-2.00 V); the UI reads them from there, never assumes a gain,
and every request is in connector volts. `POST /api/daq/dac/config` and
`/preview` refuse a voltage request outside that limit (DC: offset;
otherwise offset +/- amplitude) with `400 {"error": "..."}` naming the
limits; they no longer clamp it, so `clamped` lists only timing fields
(frequency, steps, dwell, duty, sweep). A channel's `last_result` may be
`out_of_range` (DAQ result 7) when the DAQ itself refused a request, or
`refused_network` (8: an ST-Link bench request while the network is up);
`disable_reason` may be `network` (6: a bench output stopped when the
network came up). The status also carries `bench_output` (an ST-Link bench
output is running; its channel shows a sequence the station did not send)
and `guard_clamped` (the DAQ's write-level guard clamped a code since boot;
should never happen).

DAQ DAC channels: `channel` is the DAQ's board output index (0 = OUT1,
1 = OUT2), as on the DAQ's wire and SD rows. Each `channels[]` entry carries
`label`, the station's display name with the connector pin (currently
`OUT1 -> P10 pin 5 (PA5, DAC1 OUT2)` and `OUT2 -> P10 pin 2 (PA4, DAC1 OUT1)`:
P10 crosses the MCU channels). The UI shows `label` verbatim on the channel
cards, the active-output banner and the validation channel picker, and never
derives a pin from the index; without a label it shows `DAC channel N`.

GroundStation26 detail: `docs/backend/board-resync.md`,
`docs/backend/sd-network-download.md`, `docs/backend/sd-transfer.md`,
`docs/backend/daq-sd-health.md`, `docs/backend/rfd-modem-check.md`,
`docs/backend/radio-reference-testing.md`.

### 5.7 Calibration

| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| GET | `/api/calibration_config` | → `{capture_target_samples, fit_modes[], sensors:[{id, label, data_type, channel, fit_color?, raw_label?, expected_label?, fit_modes?, formatter?, sender_id?, store?:{id, endpoint}, requires_paired?, pressure_role_labels?, rezero?, repeat_points?, capture_limits?:{rail_low?, rail_high?, max_spread, max_settle, outlier_floor?, refuse_unsteady?}, input?:{id, label, connector, needs_calibration}, recalibrate_offset?}]}` ([detail](backend-api.md#get-apicalibration_config), [example](api-examples/calibration-config.json)). The page renders exactly these sensors (labels as sent; the station leaves out sensors of unpaired hardware); a sensor with `store` is loaded from and saved to `store.endpoint` instead of `/api/calibration`; a sensor with `rezero: true` gets **Re-zero…** (below); with `repeat_points: true` every capture is kept, also at a known value used before, with `points[].direction` (`up`/`down`) and `points[].at_ms`, and the list shows the down − up difference (without it a repeated value replaces its point); `capture_limits` (stored units) refuse a capture with a sample at a rail and warn about spread, settling or outliers (refuse them with `refuse_unsteady`); they are the only capture limits the page uses (the station serves the DAQ load cells' limits, unit and `input` for the selected input; each capture re-reads this route first); the first `fit_modes` entry is the default for a sensor without a saved fit; `recalibrate_offset` (kg sensors, the station parameter `recalibrate_offset_kg`): the Calibration Fit card suggests recalibrating when the channel's drift (its zero against the zeros its points were captured against, on the fit) is larger | Calibration page | can_view_calibration | cached / H |
| GET | `/api/calibration` | → `CalibrationFile` ([detail](backend-api.md#get-apicalibration), [example](api-examples/calibration-file.json)) | Calibration page, Loadcells settings (MCP VREF), network health | can_view_calibration | M |
| POST | `/api/calibration` | `{channel, calibration, revision, fitted_mcp_vref_v?}` → `CalibrationFile` ([detail](backend-api.md#post-apicalibration)); 409 stale revision or reference, 428 no revision, 422 no reference for a load cell | Calibration page | can_edit_calibration | stale: keep the draft, show the station's reason, offer Reload (confirmed); other: M |
| GET | `/api/calibration/htfp` (a sensor's `store.endpoint`) | → `CalibrationFile` shape `{version, revision, extra_channels, channel_sources?}` (`channel_sources[channel]`: `{origin: "station"\|"htfp", at_ms, by?, base_revision?}`, shown as the channel's Calibration source): the station-owned HTFP calibration (`htfp_kg1000`, `htfp_kg50`, `htfp_pt`, volts → kg/psi) | Calibration page (HTFP sensors) | can_view_calibration | M |
| POST | `/api/calibration/htfp` | `{channel, calibration, revision}` → that document; 409 stale revision or unknown channel, 428 no revision; its own revision, never the load-cell one | Calibration page | can_edit_calibration | as `POST /api/calibration` |
| POST | `/api/calibration/rezero`, `{store.endpoint}/rezero` (`/api/calibration/htfp/rezero`) | `{action:"preview", sensor_id}` → `{preview_id, sensor_id, revision, previous_zero_raw, zero_raw, reading_before, previous_zero_reading_after, raw_unit, unit, samples, window_ms, …}`; `{action:"apply", sensor_id, preview_id}` and `{action:"undo", sensor_id, revision, from_zero_raw, to_zero_raw}` → `{kind:"zero", action, sensor_id, previous_zero_raw, zero_raw, previous_revision, revision, warning?, …}`; refusals are 404/409/428 text with the station's reason (no fresh sample, faulted, countdown or fire window, fill running, tare running). GroundStation26 `docs/backend/calibration-rezero.md` | Calibration page: **Re-zero…** measures, a dialog shows the old and new zero (raw, reads now, reads after) and **Re-zero** saves only the zero; then "Zero changed a → b" with **Undo** (confirmed) while the station still has that zero and revision; the document is reloaded after each change. The station keeps points and fit and moves only `zero_raw` (dated by the channel's `zero_changed_ms`); each point keeps `points[].zero_raw_ref`, the zero it was captured against (missing on older points: where the fit reads 0), and the page sets it on every capture and sends it back on save; the Calibration Fit card and the page's refit use each point at `raw + (zero_raw − reference)`, so the card draws the live curve `base(V) − base(zero_raw)` with the points moved to the current zero, names the move ("Points moved to the current zero (+0.4268 mV = 6.271 kg since they were captured …)") and the intercept after the re-zero, and lists each point's fit residual and its reading now ([calibration-fit-card.md](calibration-fit-card.md)). Disabled with unsaved changes or a running capture/save | can_edit_calibration | refusal: the station's reason under the button; nothing changes |
| GET | `/api/calibration/inputs` | → `{inputs:[{id, label, endpoint, choices:[{value, label, short_label?, note?}], note?, status}]}` ([detail](backend-api.md#get-apicalibrationinputs), [example](api-examples/calibration-inputs.json)). Loadcells settings draws one input control per entry the settings catalog lists; `POST endpoint` `{input:value}` selects (reply carries the value under `id`) | Loadcells settings | view_data; POST can_edit_calibration | H |
| GET/POST | `/api/calibration/kg1000_input` | as `kg50_input` with `amp1`/`p5_differential` | Loadcells settings (via `/api/calibration/inputs`) | view_data; POST can_edit_calibration | H |
| GET | `/api/calibration/kg50_input` | → `Kg50BoardStatus` ([detail](backend-api.md#get-apicalibrationkg50_input)) | Data tab, Loadcells settings | view_data | H |
| POST | `/api/calibration/kg50_input` | `{input:"amp2"\|"p6_differential"}` → any | Loadcells settings | can_edit_calibration | M |
| POST | `/api/calibration/mcp_vref` | `{mcp_vref_v}` → any | Loadcells settings | can_edit_calibration | M |
| GET | `/api/calibration/thermal_settling` | query `sensor_id` → settling report | Calibration page | can_view_calibration | M |
| POST | `/api/calibration/capture_thermal_zero` | body → `CalibrationFile` | Calibration page | can_edit_calibration | M |
| GET | `/api/calibration/long_zero` | → long-zero status | Calibration page | can_view_calibration | K |
| POST | `/api/calibration/long_zero` | start body → status | Calibration page | can_edit_calibration | M |
| POST | `/api/calibration/long_zero/stop` | body → status | Calibration page | can_edit_calibration | M |
| POST | `/api/calibration/long_zero/apply` | body → `CalibrationFile` | Calibration page | can_edit_calibration | M |

Calibration revisions: `CalibrationFile.revision` (u64, missing means 0) moves on
every station write of the calibration file (an editor save, captures, long
zero, thermal point, 50 kg input, MCP reference, chamber PT, automatic zero,
a paired-station document). A save names the `revision` of the document it
was edited from and `fitted_mcp_vref_v`, that document's `mcp_vref_v`: the
reference its points and fit were captured and fitted at. The station
refuses a save from another revision or reference instead of overwriting or
restamping it. The editor then fetches `GET /api/calibration`; when the
station's revision, reference or 50 kg input differs from the draft's it
shows "Not saved. <station reason> Your unsaved changes are kept on this
client until you reload." with **Reload station calibration…**, which opens
the existing discard-and-reload confirmation. A 409 that is not stale (a
railed point, closed admission) is shown as "Save failed: …" and the draft
stays saveable. Edits made while a save was in flight move to the revision the
station wrote only when it is exactly the next one. Test:
`tests/calibration-save-conflict.mjs`, `calibration_sequence_tests.rs`.

See [temperature-compensation.md](temperature-compensation.md#acquisition-and-wire-contract)
and GroundStation26 `docs/backend/paired-calibration.md` and
`docs/frontend/api.md` (Calibration revisions and reference provenance).

### 5.8 Recordings, replay, exports, reports and flight review

| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| GET | `/api/recordings` | → `Recording[]`; `start_ms` is the saved station host epoch. The catalogue supplies no historical network offset. For older `groundstation_recording_YYYY-MM-DD_HH-MM-SS_mmm.db` names the picker can recover the UTC instant when metadata is missing. Rows and day folders use the client’s local time zone. | Recordings, vehicle replay, recorded broadcast | view_data | M |
| GET | `/api/recordings/csv` | query `start_ms`, `end_ms`; CSV | time-range export ([backend-api.md](backend-api.md#recording-downloads-all-modes)) | view_data | M |
| GET | `/api/recordings/{id}/csv` | CSV | recording export | view_data | M |
| GET | `/api/recordings/{id}/file` | database file | recording store | view_data | M |
| POST | `/api/data/delete/preview` | `{items, protected, accepted_fire}` → `{items, would_delete, total_bytes, needs}` | Saved data review | delete_saved_data | M |
| POST | `/api/data/delete` | Same body → `{results, deleted, not_deleted, bytes_freed}` | Confirmed deletion | delete_saved_data | M |
| GET | `/api/recordings/{id}/board_sd/{board}/{file}` | file | recording store (board SD captures) | view_data | M |
| GET | `/api/recordings/store` | → `StoreView`; each capture has a saved `label`, display `title` and, on supporting stations, optional `capture_purpose` (e.g. `test_fire`). An existing `event_type` and the station’s explicit display title support older responses. Hardware provenance alone does not identify a test fire. | recording store | view_data | M |
| POST | `/api/recordings/snapshot` | body → any | recording store | send_commands | M |
| POST | `/api/recordings/settings` | `Settings` → `Settings` | recording store | admin per backend | M |
| GET | `/api/recordings/report` | query `request` (URL-encoded JSON; optional `generated_ms` pins the Excel/PDF document time) → report | Report studio | view_data | M |
| GET | `/api/recordings/{id}/replay` | → replay snapshot (`upper_id`, series) | diagnostics, vehicle replay | view_data | M |
| GET | `/api/recordings/{id}/replay/window` | query `upper_id`, `after_id`, `start_ms`, `end_ms`, `types` (≤32 types, ≤30 s) → rows | saved replay, vehicle replay, diagnostics | view_data | M |
| GET | `/api/recordings/flights` | → `Flights` `{flights: [{capture_id, label, event_type, station_mode, simulated, window_start_ms, window_end_ms, replay_id, data_source, alternatives: [{replay_id, data_source}]}], can_broadcast}`: saved launch/HITL captures, newest first, each with the station's best source first (the capture merged with its board SD files once they reached the station, else the capture). `data_source` is `{kind, label, boards}` (`board_sd_merged`, `board_sd`, `ground_station`, `attachment`, `fire_archive`); the UI shows `label` as it is. `can_broadcast` = stream-manager access | recorded broadcast (Stream Manager), `replay/vehicle_replay.rs` `Flights` | view_data | K (the recording list alone) |
| GET | `/api/recordings/{id}/replay/flight` | → `{start_ms?, end_ms?, upper_id, data_source}` | recorded broadcast | view_data | M |
| GET | `/api/recordings/{id}/replay/context` | → `ReplayContext` (series, mode spans, `data_source`, `view_profiles`: each view's `label`, `tabs` and `split_bodies`; the replay names views and lists tabs from these only) | saved replay (overview: Replayed from) | view_data | M |
| GET | `/api/recordings/{id}/replay/events` | `start_ms` and `end_ms` give an inclusive range. Pass both `after_ms` and `after_id` from `next` until null. The reply identifies the recording and includes dated event IDs, kinds, labels and provenance. | Replay → Events | view_data | K |
| GET | `/api/recordings/{id}/replay/video` | Trusted local capture ID, UTC start/end, and finalized archived camera or explicitly identified Program clip descriptors. | Replay → Cameras | view_data plus stream management | M |
| GET | `/api/media-assets/recordings/{stream}/{file}` | Existing private MP4. Playback sends the current station session in the normal authorization header. | Selected archived video segment | view_data plus stream management | M |
| GET | `/api/recordings/{id}/replay/overlays` | → overlays | saved replay | view_data | K |
| GET | `/api/recordings/{id}/replay/alerts` | → alerts | saved replay | view_data | K |
| GET | `/api/recordings/{id}/replay/layout` | query `view` (`normal`, `test_fire`, `testing`, `hitl`, `integrated_ground_test`) → `LayoutConfig` | saved replay | view_data | M |
| GET | `/api/recordings/{id}/replay/trajectory` | query `upper_id` → trajectory, with `phases`, `events` and a `phase` per point ([section 12](#12-terrain-and-the-3d-map)) | Replay’s recorded 3D track and dated trajectory events, recorded programme scene | view_data | M |
| GET | `/api/recordings/{id}/replay/export` | → portable replay file ([section 10](#10-offline-replay-files)) | portable replay export in Report Studio | view_data | M |
| GET | `/api/recordings/{id}/bundle` | query (all optional; flags take `1`/`true`): `tiles` (bool), `tiles_max_mb` (≤32), `terrain` (bool, default = `tiles`), `records` (bool, default true: checklists and recovery history), `sd_files` (bool), `sd_files_max_mb` (≤64; original SD files of an SD-resolved recording), `review` (bool, default true: the review inputs), `video` (bool), `video_max_mb` (≤64), `voice` (bool), `voice_max_mb` (≤16), `reports` (bool: standard Excel/PDF reports), `reports_max_mb` (≤64) → `.gsreplay` ZIP ([replay-bundle.md](replay-bundle.md), [recorded media](replay-bundle.md#recorded-media)). The UI sends only `video`/`video_max_mb`, `voice`/`voice_max_mb` and `reports=true`, from the checkboxes beside the button (`recording_store_view.rs`, `bundle_media_options.rs`) | Recordings panel → Download replay bundle | view_data | M |
| POST | `/api/recordings/import` | `.gsreplay` bytes (≤256 MiB) → 201 `{id, label, rows, alerts, start_ms, end_ms, source, csv_sha256}`; 409 `{error, id}` duplicate; 400/413/422 ([replay-bundle.md](replay-bundle.md#import-into-a-station)) | not yet in the UI | admin | M |
| GET | `/api/vehicle/geometry` | → vehicle geometry (GroundStation26 `docs/vehicle-geometry.md`) | attached to portable replay files as `vehicle_geometry` | view_data | K (file falls back to the generic rocket) |
| GET | `/api/recordings/{id}/sd/sources` | query `after_id` → `SourcePage` | SD recording import; offline from a bundle (every page) | view_data | M |
| GET | `/api/recordings/{id}/sd/sources/{sha256}` | file | SD recording import; offline from a bundle made with `sd_files` | view_data | M |
| GET | `/api/recordings/{id}/firmware` | → `{recording, provenance, station, firmware_simulator, sedsnet, identity_note, boards[{sender_id, board_label, rows, first_ms, last_ms, firmware, firmware_source, health{reports, undecoded_reports, first_ms, last_ms, first_uptime_s, last_uptime_s, resets_observed, watchdog_missing_mask, last}}], updates[]}` (GroundStation26 `docs/backend/replay-bundle.md`, "Recorded firmware and board health") | Firmware tab offline (bundle `derived/firmware.json`) | view_data | K (the tab says no record) |
| POST | `/api/recordings/{id}/sd/imports` | `{manifest, filename}` → `{upload_id}` (`station_ui/sd-recording-upload.js`) | SD recording import | send_commands | M |
| PUT | `/api/recordings/{id}/sd/imports/{token}` | CSV body | same | send_commands | M |
| DELETE | `/api/recordings/{id}/sd/imports/{token}` | none (abort) | same | send_commands | M |
| POST | `/api/recordings/{id}/sd/imports/{token}/download` | body → result | same (network source) | send_commands | M |
| POST | `/api/board_sd/uploads?filename=<name>[&capture=<id>]` | the raw file (`Content-Type: text/csv`) → `UploadResult` `{status: matched\|lead_up\|pending\|ambiguous\|no_capture\|invalid, upload_id, file, board, bytes, data_from_ms, data_to_ms, rows, already, capture?, matched_by?, candidates[], message}` (200 matched/lead_up, 202 pending/ambiguous/no_capture, 422 invalid); `station_ui/board-sd-upload.js` streams each File | Recordings › Upload board SD files (no recording selected; several files at once) | `upload_board_data` | M |
| GET | `/api/board_sd/uploads` | → `{uploads:[Waiting], max_bytes, max_waiting, boards}` | same: files waiting for their capture or a choice | `upload_board_data` | M |
| GET | `/api/board_sd/uploads/{upload_id}` | → `UploadResult` | (unattended clients) | `upload_board_data` | O |
| POST | `/api/board_sd/uploads/{upload_id}/attach` | `{capture}` → `UploadResult` | same: the operator's choice | `upload_board_data` | M |
| DELETE | `/api/board_sd/uploads/{upload_id}` | → 204 | same: drop a waiting file | `upload_board_data` | M |
| POST, GET | `/api/ingest/live/HTFP` | HTFP live batches (the HTFP PT's `pressure_role`: `ox_tank` with `tank_psi`, `chamber` with `chamber_psi`, or `off`) → reply with counts (`tank_psi_missing`, `chamber_psi_missing`, ...), launch clock, `t0_utc_ms`, `tank_pressure_source` (the burn report's fields plus `fire_t0_utc_ms`, `fire_final`, `valve_board_present`, `htfp_present`) and `chamber_pressure_source` (the burn report's fields plus `fire_t0_utc_ms`, `fire_final`, `daq_present`, `htfp_present`); a role contradiction or a pressure field outside its role → 400 `pressure_role`; a batch from another `stream_id` while the current stream sent one in the last 2 s → 409 `stream_conflict` (`retry_after_ms` 2000; the other stream takes over after 2 s of silence; fixture `integration/htfp-live-reply-stream-conflict`); `t0_utc_ms` and the sources' `fire_t0_utc_ms` are in GS network time (the base of `server_utc_ms`); a full station recorder queue → 503 `busy` with `Retry-After`; `limits.max_late_ms` (300000: how late a resent batch may be); GET (also `/api/ingest/live/HTFP/status`) → stream status with `pressure_role`, `chamber_stand_in` (TEMPORARY: the HTFP chamber PT shown as the DAQ chamber pressure), `current_gap_ms` (silent for over 2 s now), `last_gap` (`started_utc_ms`, `ended_utc_ms`, `gap_ms`, `backfilled_samples`), `refused_by_code`, `recorder_queue` (`queued`, `capacity`, `high_water`), `recent_batches` (the last 50 requests) and `simulated` (the last batch was simulated data: batch `simulated: true`, feature `simulated_flag`, or a `SIM-` stream_id; recorded and shown as sender `HTFP_SIM`) (contract fixtures `integration/htfp-live-*`) | POST: the HTFP UI, not this app; board data upload tokens (`gsu1.`) reach it. GET: the HTFP stream status card on the data subtab whose `live_ingest_status` is `HTFP` (`data/live_ingest_status.rs`, 1 Hz while shown and visible) | `upload_board_data` (GET also `view_data`) | O |
| GET | `/api/admin/upload-tokens` | → `[{id, label, issuer, created_ms, expires_at_ms, permissions, paired}]` (`paired`: `{kind, device_name, device_id}` for a token pairing issued, else null) | same: board data upload tokens; Settings → Ground Station → Pairing → Pair extra hardware (paired devices) | admin | M |
| POST | `/api/admin/upload-tokens` | `{label, ttl_hours}` → `{id, token, label, issuer, created_ms, expires_at_ms, permissions}` (token shown once) | same | admin | M |
| POST | `/api/admin/upload-tokens/{id}/revoke` | `{}` → `{revoked}` | same | admin | M |
| GET | `/api/recovery` | → `{recovery_marker_supported, clock_reset_request_supported, reset, clock, synchronized, clock_known?, persistence_error?, station, events[]}` | recovery marker | view_data | H |
| POST | `/api/recovery/reached` | `{launch_session}` → `Event` | recovery marker | send_commands | M |
| GET | `/api/recovery/export.{kind}` | `kind` = `csv` or `json`: `/api/recovery/export.csv`, `/api/recovery/export.json` | Recordings → exports | view_data | M |
| GET | `/api/flight_review/live` | → `LiveReview`; the simulated marking below | Flight review | view_data | M |
| GET | `/api/flight_review/recording/{id}` | query `from_ms`, `to_ms` (optional window) → `RecordingReview`; the simulated marking below; without a window also `prediction_accuracy` (below; left out, not null, for a window) | Flight review (its "Prediction accuracy" section); flight replay events (`flight.events`, `flight.apogee`) | view_data | M |
| GET | `/api/flight_review/recording/{id}/oscillation` | → `Analysis` (GroundStation26 `docs/loadcell-oscillation.md`, DSP in `docs/fft-analysis.md`): the load-cell FFT analysis with the recording's saved settings, else the defaults (recommended filter): `windows` `[{id, label, from_s, to_s}]` (shown as given), `window`, `reference_window`, `channels` `[{key, label, unit, sources, samples, sample_rate_hz, nyquist_hz, resampled, window_name, detrend, fft_size, resolution_hz, enbw_bins, effective_resolution_hz, window_width_hz, step_hz, spectrum, spectrum_filtered, window_spectra: [{id, label, from_s, to_s, resolution_hz, step_hz, spectrum}], spectrogram: {times_s, freqs_hz, db, db_min, db_max, window, segment_s, overlap, resolution_hz, enbw_bins}, peaks: [{freq_hz, amplitude, floor, prominence_db, width_hz, excess_width_hz, q, q_lower_bound, likely_stand_resonance, notched, suggested_notch: {freq_hz, q}, reasons}], raw, filtered, notes, error}]`, `mode` (`off`, `auto`, `manual`), `mode_label`, `applied`, `recommended` `{notches, lowpass_hz, envelope_bandwidth_hz, notch_from_hz, ripple_kg, reasons}`, `filter_label`, `impulse_change_pct`, `derived` `[{key, label, unit, raw, filtered, change, change_pct, flag}]`, `thrust_raw`, `thrust_filtered`, `suggested_notches`, `fft` `{signals: [{key, label, unit, sources: [{id, label, available, reason, sample_rate_hz, from_s, to_s, samples}]}], windows: [{id, label, advanced, coherent_gain, enbw_bins, half_power_bins, parameter}], max_points, defaults: RunSpec}`, `runs` `[{id, spec, saved_by, saved_ms}]`, `settings`, `settings_origin` (`saved`, `default`, `request`), `saved` `{saved_by, saved_ms}`, `can_save`, `notes`; 422 `{error}` without a burn | Motor & flight summary of a recording ("Load-cell FFT analysis") | view_data | M |
| POST | `/api/flight_review/recording/{id}/oscillation/preview` | body `Settings` `{window, custom_from_s, custom_to_s, mode, notches: [{freq_hz, q}], lowpass_hz, thresholds}` (notches and low-pass sent only for `manual`; thresholds passed through as served) → `Analysis` with them (`settings_origin: request`); nothing saved | Load-cell FFT analysis: Filter choice, Add notch, Apply | view_data | M |
| PUT | `/api/flight_review/recording/{id}/oscillation/settings` | body `Settings` → `Analysis` (`settings_origin: saved`); 403 unless the account may save (`loadcell_oscillation` in `/api/station/settings/access`; the save is shown only when `can_save`), confirmation asked first | Load-cell FFT analysis: Save for this fire | admin | M |
| GET | `/api/flight_review/recording/{id}/oscillation/export.csv` | the analysis with the saved settings as CSV (download) | Load-cell FFT analysis: Download CSV | view_data | M |
| GET | `/api/flight_review/recording/{id}/oscillation/export.zip` | the export ZIP (README, report.json, full-resolution fft.csv, readings per sensor as read and resampled, thrust.csv, burn-curve.csv, spectrograms, saved runs) | Load-cell FFT analysis: Export analysis (.zip) | view_data | M |
| POST | `/api/flight_review/recording/{id}/oscillation/fft` | body `RunSpec` `{label, signal, source, range, from_s, to_s, window, kaiser_beta, sidelobe_db, method, segment_s, overlap_pct, pad, detrend, scale, nw, tapers, weighting, confidence_pct, adc_bits, adc_span, pre_floor, cross_signal, zoom_from_hz, zoom_to_hz, zoom_points}` → `RunResult` `{label, spec, signal_label, unit, value_unit, source_label, sources, from_s, to_s, resampled, plan, display_step_hz, spectrum, confidence: {level_pct, dof, lower, upper}, adc_floor: {bits, span, lsb, rms, value}, pre_floor, cross: {other_key, other_label, other_unit, transfer_unit, threshold, averages, effective_averages, coherence, phase_deg, transfer}, zoom: {from_hz, to_hz, step_hz, resolution_hz, enbw_bins, spectrum}, notes}`; `phase_deg` is in degrees within (−180, 180] (never −180), identical on every platform; 400/422 `{error}` for impossible settings | Custom FFT runs: Run FFT (also recomputes saved runs) | view_data | M |
| GET | `/api/flight_review/recording/{id}/oscillation/fft.csv` | query `spec` (the `RunSpec` JSON) → the run's CSV, every bin, settings in the header (download) | Custom FFT runs: Download CSV | view_data | M |
| POST | `/api/flight_review/fft_plan` | body `{spec: RunSpec, sample_rate_hz, samples}` → `Plan` `{samples, sample_rate_hz, segment, hop, averages, fft_size, bins, resolution_hz, enbw_bins, effective_resolution_hz, step_hz, coherent_gain, half_power_bins, dof, window, method, detrend}`; 422 `{error}` with the reason; reads no recording | Custom FFT runs: the plan line before running | view_data | M |
| PUT | `/api/flight_review/recording/{id}/oscillation/runs` | body `RunSpec` → `{runs: [{id, spec, saved_by, saved_ms}]}`; 403 unless the account may save; confirmation asked first | Custom FFT runs: Save with the recording | admin | M |
| DELETE | `/api/flight_review/recording/{id}/oscillation/runs/{run}` | → `{runs}`; 403 unless the account may save; 404 for an unknown run; confirmation asked first | Custom FFT runs: Delete saved run | admin | M |
| GET | `/api/flight_review/recording/{id}/{kind}` | `kind` = `motor_export` or `flight_export`; query `from_ms`, `to_ms` (optional window), `raster` (default `true`; `false` leaves the PNG charts and PDF report out; the UI does not send it, and an offline replay answers as the station does with `false`); ZIP | Flight review | view_data | M |
| GET | `/api/burn_reports` | → `List` with `reports`, and `missing`: the burns the station could make no report of, each `{id, capture_id, capture_label, simulated, reason, text}`; the view shows `text` as it is above the cards (and no "No saved reports yet." when there are some); optional `curve_preview` holds 2–32 saved `[time_s, thrust_n]` pairs in increasing time order. Optional `burn_detected` is the recorded outcome; omitted means unknown. `peak_thrust_n` and `peak_thrust_kgf` are independently optional. Cards hide peaks and previews on an explicit negative outcome. | Date-grouped saved reports on Motor & flight | view_data | M |
| GET | `/api/burn_reports/{id}` | → `Report`: the computed motor data, including `incomplete` (the station's sentence when the recording ends in the burn, absent otherwise; its flag `burn_not_fully_recorded` comes first in `quality_flags`; the view then shows peak thrust and burn time as "≥", and the total impulse is "≥" through `impulse_lower_bound`), the flag `kg1000_above_rating` (readings of the 1000 kg cell held above its rated load, the station parameters `kg1000_rated_kg` / `htfp_kg1000_rated_kg`, were left out; shown as any flag), the flag `kg1000_spikes` (short bursts of the 1000 kg cell's readings dropped as spikes by the station parameters `kg1000_spike_ratio` / `kg1000_spike_floor_kg`; shown as any flag), the flag `readings_marked_unreliable` and optional `unreliable_readings` `[{channel: kg1000\|kg50, from_s, to_s, reason, fire_id}]` (load-cell readings the station's fire archive marks unreliable for this fire were left out of the peak, the curve and the impulse; the flag is shown as any flag; absent on other reports), `tank_psi_max`, `environment` `{fill_kg, tank_psi_at_ignition, n2o_temp_c, n2o_temp_source, ambient_c, ambient_pa, ambient_source}`, `phases` (see "Burn phases" below), `coverage.htfp_sd`/`htfp_rows` and `coverage.htfp_live`/`htfp_live_rows` (the HTFP live stream `HTFP_LIVE`: the lowest-priority load-cell source and the HTFP PT trace until the HTFP SD file is merged), `kg50_absent` (no calibrated KG50: thrust from KG1000 alone, `fill_at_ignition_kg`, `fill_after_kg`, `propellant_consumed_kg`, `isp_s`, the O/F split, `environment.fill_kg` and `predicted` null; flag `kg50_absent`), `trace_sources` `{kg1000, kg50, tank, chamber}` (each a list of `daq_sd\|htfp_sd\|daq_telemetry\|valve_board_telemetry\|htfp_live`; the view shows it as "Trace sources"), `tank_pressure_source` `{source: valve_board\|htfp\|none, reason, valve_board, htfp, secondary, tank_pt_suspect}` (health `healthy\|absent\|disabled_at_source\|sensor_fault\|railed\|floating\|flat`) and `tank_secondary_curve` (one tank PT per fire, the same rule and fields as the live ingest's `tank_pressure_source`; the capture manifest's `details.tank_pressure_source` repeats it and the Recordings panel shows it), `chamber_pressure_source` `{source: daq\|htfp\|none, reason, daq, htfp, secondary, chamber_pt_suspect}` (health `healthy\|absent\|not_installed\|disabled_at_source\|no_signal\|over_range\|invalid`) and `chamber_secondary_curve` (one chamber PT per fire: the DAQ's when installed and healthy, else the HTFP PT in its `chamber` role; `chamber`/`chamber_curve` come from the chosen one; `details.chamber_pressure_source` repeats it; the burn report view and the Recordings panel show it as the tank source is shown) ; `measured_thrust_source`, `measured_thrust_label` and `comparison` (the model prediction against the measured burn: total impulse, burn time, liquid and vapour burn, transition, peak thrust, each with `error` and `error_pct`; `predicted` also carries `liquid_burn_s`, `vapor_burn_s`, `transition_s`, and `provider`, `provider_label`, `motor_file` `{name, sha256, sha256_short}`, `grain_source` when the station's motor provider made it), `predicted_unavailable` (why there is no prediction, in the station's words; left out when there is one), `motor_setup` (`{provider, provider_label, motor, grain, grain_label, grain_source, purpose, motor_source, motor_reason, refusal}`: the capture's stamped setup, or (no stamp) the station's for the recording's purpose when it computed the report; the prediction uses the motor for that purpose (the recording's station mode, else the stamp's `purpose`, else the station's mode now); left out on reports saved before setups existed; a prediction made with another provider, motor file version or grain adds flag `motor_setup_mismatch`) and `channels` (per channel `kg1000`, `kg50`, `tank`, `chamber`: `label`, `primary_source`, `sources [{source, kind: sd\|radio, rows, rate_hz}]`, `effective_rate_hz`, `gaps [{from_s, to_s, duration_s, overlaps_burn}]`, `longest_gap_s`, `gap_overlaps_burn`, `degraded [{from_s, to_s, received_pct, longest_gap_s, overlaps_burn}]`, `summary [string]`; empty on older reports; a gap during the burn also adds flag `data_gap_in_burn`) | Burn reports; the Motor & flight tab (`/api/flight_review/...` carries the same `report`); both show the measured-thrust label and the comparison table, and a "Data received" section with one row per channel (sources and rates, effective rate, gaps and the longest) and each `summary` line as given (e.g. "Tank PT mostly not received T-1.00 s … T+2.00 s (3.00 s): 22 % of samples, longest gap 0.96 s, during the burn") | view_data | M |
| GET | `/api/fire_archive` | → `Archive`: each fire also carries `tank_psi_max`, `chamber_peak_psi`, `phases`, `channels` and `gap_overlaps_burn` (the burn report's per-channel record; the fire details show its "Data received" section) and the served `environment` (contract fixture `fire-archive/list`); optional `unreliable_readings` `[{channel, from_s, to_s, reason}]` (load-cell readings of this fire known to be wrong, s from the burn report's ignition reference; the offline review applies them as the station does; not shown in the fire details); optional `ignition_ms` (network time of the fire, ms since the Unix epoch; also read as `fired_ms`, `fired_at_ms` or `time_ms`; null shows `date`), `burn_detected`, `status_label`, `reason` and `review.reason`/`reviewed_by`/`reviewed_ms` and `display_label` (a plain name without the time; also `plain_label`). Without them the app takes the name and the `YYYY-MM-DD HH:MM:SS UTC` (or `HHMMSS`) time out of `label`, shows the time in local time and names a `HITL run` a test fire | Recordings → Fire archive places accepted fires first, preserving station order within each group. A nonempty top-level `status_label` identifies the station-filtered list. Show every such returned record and its supplied `reason`, including imports, ambiguous readings and previous decisions with `burn_detected=false`. False prevents Accept. On the earlier response without a top-level label, false hides the record. The normal archive uses the default listing without an audit query. Older records use the review state, `review.reason` or first line of review notes. A simulated record from the review route cannot be accepted. | view_data | M |
| POST | `/api/fire_archive/{id}/review` | `{status: accepted\|rejected\|pending, reason}` → `Fire`. Used for Accept/Reject when the archive's records carry `burn_detected`; then reviewing needs `fire_review` (`/api/station/settings/access`, an administrator), no Actions unlock | Fire archive | settings (fire_review) | M |
| PATCH | `/api/fire_archive/{id}` | patch → `Fire`. Accept/Reject on a station without the review route (the reason goes into `notes`), and the exclude toggle and metadata. Current stations use the same `fire_review` grant as the review route. | Fire archive | settings (fire_review), legacy send_commands | M |
| GET | `/api/fire_archive/{id}/thrust` | → `Curve` (also `channels`, as each fire's `channels`) | Fire archive | view_data | M |
| GET | `/api/fire_archive/{id}/samples` | `?every_ms=` (0–60000, thinned; both edges of every gap kept) → CSV `t_ms,t_s,channel,value,source`: the merged samples at full rate with their provenance | not shown; for analysis tools and exports | view_data | M |

**Review simulated marking** (GroundStation26 `backend/src/flight_review/labels.rs`,
`docs/apogee-planner.md` section 10). `LiveReview` and `RecordingReview` carry
`simulated` (any section), `motor_simulated`, `flight_simulated`, `simulated_notice`
(the station's notice text, `null` when everything is real) and `mode_label` (the
mode's display name). The station decides them from the data's actual source (the
sim switches, the capture's provenance, a simulated fire archive record; the
integrated ground test's replay flag marks only the flight); the operating mode alone
never makes data simulated, so a HITL review on hardware has all of them false and no
notice. The UI renders the flags, the notice and the label as given and never checks
a mode id for them (it shows the raw `mode` when `mode_label` is empty). Burn reports
and fire archive entries carry `simulated` decided the same way.

**Prediction accuracy** (GroundStation26 `backend/src/flight_review/accuracy.rs`,
`docs/apogee-planner.md` section 10, `docs/live-prediction.md` "History";
`src/telemetry_dashboard/flight/prediction_accuracy_view.rs`). A whole-recording
`RecordingReview` carries `prediction_accuracy`: the live predictor's recorded stages
matched to the flight by the station (by `flight_id` and time) and compared with the
review's actuals, or in a test fire the burn report's motor comparison. Fields: `kind`
(`flight` \| `motor`), `title`, `status` (`compared` \| `no_history` \| `no_match` \|
`no_prediction`), `status_label` (shown as given), `flight_ids`, `records_matched`,
`time_zero_ms`, `time_zero_label`, `actual` `{apogee_m, apogee_source, max_speed_mps,
max_speed_source, landing_lat_deg, landing_lon_deg, landing_source}` (null: shown "not
recorded"), `columns` `[{id, label, unit}]`, `stages` and `refinements` (rows `{record_id,
stage, label, seq, created_ms, t_s, detail, metrics: [{id, label, unit, predicted,
actual, error, error_pct, note}], landing: {predicted_lat_deg, predicted_lon_deg,
distance_m, bearing_deg, note}}`; `error` = actual − predicted; `note` is the station's
reason where there is no error), `apogee_chart` `{title, unit, x_label, points: [{t_s,
value, stage, label, before_launch}], actual, actual_label}`, `apogee_convergence`
`{title, unit, x_label, confidence, points: [{seq, t_s, apogee_m, low_m, high_m, basis,
error_m, error_pct, band_held}], actual, actual_label, marks: [{id, label, t_s, apogee_m,
low_m, high_m, error_m, error_pct}], within_5pct_from_s, within_1pct_from_s,
band_held_share, updates}` (every live apogee update; drawn as the band, the prediction
line and the dashed actual, with the milestones, the within-5 %/1 % times and the band's
hit share as rows; absent or empty on an older station: not shown), `landing_convergence` `{actual, points: [{t_s, source, label, lat_deg, lon_deg, error_m}], last_by_source, note}` (every landing estimate as it came; a "How the landing estimate evolved" table; absent: not shown), `landing_plot` `{title,
reference, actual, pad, predicted: [{label, stage, lat_deg, lon_deg, east_m, north_m}]}`,
`motor` `{prediction_label, measured_label, rows}` (the `ComparisonRow` list) and
`notes`. The UI computes no error and fills in no actual: it renders the per-stage and
in-flight tables (the columns as labelled), the apogee chart (points before the launch
in a left panel in minutes, the rest in seconds, the actual apogee as a dashed reference
line when not null) and the landing plot (east/north metres around the station's
reference). Fixtures: `flight-review/prediction-accuracy` (a whole flight-capture
review), `flight-review/prediction-accuracy-test-fire`.

**Burn phases** (GroundStation26 `docs/apogee-planner.md` 8.1). `phases` on a burn report
or an archived fire: `detector_version`; times in s from the ignition reference
`ignition_s`, `liquid_start_s`, `transition_s` (the liquid running out) ± `transition_sigma_s`,
`burnout_s`, `tank_empty_s`; durations `total_burn_s`, `liquid_burn_s`, `vapor_burn_s`;
`liquid_impulse_ns`, `vapor_impulse_ns`, `liquid_impulse_fraction`, `liquid_avg_thrust_n`,
`vapor_avg_thrust_n` (absent without trusted thrust); `tank_psi_at_transition`;
`confidence` (0-1) and `confidence_label` (`high`, `medium`, `low`, `none`); `channels`;
`evidence` [{channel, knee_s, slope_before, slope_after, fit_gain, window, used, note}];
`notes`; `markers` [{t_s, label, kind}]. Every field may be absent or null (older
reports have no `phases`). The UI shows the rows it can fill and draws `markers` on the
burn's charts with the station's `label`, whatever their `kind`. A flight or burn plan's
`burn.phases` gives the model's and the predicted (learned) liquid and vapour burn times.
| GET | `/api/apogee_planner` | → planner `Status` (below) | Apogee planner | view_data | H |
| PUT | `/api/apogee_planner/settings` | settings → `Status` (merged into the stored settings; the UI sends back every field it was served, including ones it does not model; another `version` → 409) | same | send_commands | M |
| POST | `/api/apogee_planner/compute` | `{}` → `Plan` | same | send_commands | M |
| POST | `/api/apogee_planner/apply` | `{plan_id}` → `Applied`; "Set as fill targets", gated like a manual fill-target edit (send_commands, operator admission, and in the UI, only while a sequence runs, Actions enabled when `fill_targets_require_actions_enabled`); 409 with the reason above the regulator that caps the tank pressure (N2 supercharged, N2O not), outside the Launch mass window, stale, unreachable or mid-fill; only the two nitrous targets change | same | send_commands | M (reason shown) |
| POST | `/api/apogee_planner/weather/fetch` | `{}` → `Weather`; 429 while one runs; within 60 s of the last request the cache is returned | same | send_commands | M |
| POST | `/api/apogee_planner/sim_environment/apply` | `{}` → any | same | send_commands | M |
| POST | `/api/apogee_planner/calibrate_flight` | `{actual_apogee_m}` → `Status` | same | send_commands | M |
| POST | `/api/apogee_planner/ork` | OpenRocket file (octet-stream) → `Status` | same | send_commands | M |
| DELETE | `/api/apogee_planner/ork` | none → `Status` | same | send_commands | M |
| GET | `/api/flight_plans` | → `{plans: [PlanSummary], defaults: PlanRequest, limits: {max_samples, max_plans}}` ([5.8.1](#581-flight-plans-loss-of-signal-prediction-and-map-overlays)) | Simulator → Flight simulation | view_data | M |
| POST | `/api/flight_plans/run` | `PlanRequest` → plan document (any station mode; read-only computation) | same | send_commands | M (station's refusal shown) |
| GET | `/api/flight_plans/{id}` | → plan document | flight plan details and “Show on map” on the Map tab | view_data | M |
| DELETE | `/api/flight_plans/{id}` | none → `{deleted: id}` | same | send_commands | M |
| GET | `/api/flight_plans/{id}/csv` | `text/csv` attachment `<id>.csv` | same → Export CSV | view_data | M |
| GET | `/api/flight_plans/{id}/json` | plan document as attachment `<id>.json` | same → Export JSON | view_data | M |
| GET | `/api/flight_plans/{id}/bundle` | `.gsreplay` with `manifest.predicted: true` ([replay-bundle.md](replay-bundle.md#predicted-bundles-flight-plans)) | same → Play in replay (offline workspace) | view_data | M |
| GET | `/api/live_prediction` | → the station's live predictor status (GroundStation26 `docs/live-prediction.md`): `targets` and `estimate` (newest pre-fill-targets / post-fill-estimate records: `inputs` with `sources` (`source`, `age_s`, `note`) and `weather_detail` (`surface` per field `value`/`source` kind `measured`\|`estimated`\|`forecast`\|`manual`\|`assumed`/`label`/`age_s`/`note`; `layers` winds aloft by `h_agl_m` with `speed_mps`, `from_deg`, `temp_c`, `source`, `label`, `age_s`; `layers_note`; `sources` `id`/`label`/`enabled`/`available`/`used_for`/`age_s`/`note`; `pressure_altitude_m`, `density_altitude_m`), `collected` (`fill_kg`, `tank_pressure_psi`, `tank_pressure_age_s`, `tank_temp_c`, `dry_mass_kg`, `wet_mass_kg`, `motor_model`, `vehicle`, `model_version`, `model_source`, `compute_ms`) and `output` (each flight, `output.targets.flight` / `output.current_fill`: `apogee_m`, `apogee_label` (shown as the targets figure's label: e.g. "Apogee at the fill solved for the target (equals the target by construction)"), `apogee_basis` `solved_for_target`\|`loaded_fill`, `apogee_band` {`confidence`, `low_m`, `high_m`, `sigma_m`, `method`, `contributors` [{`key`, `label`, `spread`, `source`, `measured`, `sigma_m`, `share`, `minus_m`, `plus_m`}]} shown as "X (lo–hi, 90 %)" with the inputs behind an (i), `apogee_band_m` {`p05`, `p95`} (the ends; an older station's only band, shown without a confidence), `motor_model`, `trajectory` {`points` [[t_s, east_m, north_m, up_m]], `events` [{`kind`, `t_s`, `east_m`, `north_m`, `up_m`}]} (the targets' one is the Simulator side profile's planned ascent), `landing_zone`)), `display_unit` `ft`\|`m` (altitudes on the page and the pre-fire line; absent: metres), `stage_now` (`post_fill_estimate` shows the Actions tab's pre-fire line "Est. apogee from current fill: X (lo–hi, 90 %) (target Y)" in `display_unit`), `in_flight` (`altitude` `gps_msl_m`/`baro_msl_m`/`fused_msl_m`/`disagree`/`gps_altitude_dropout`/`baro_rejected` shown as "Altitude: GPS X m / baro Y m"; `inputs` with `weather_detail` and `rocket_barometer`; `prediction.path` points `t_ms`, `lat_deg`, `lon_deg`, `alt_msl_m` MSL, `phase`, starting at the rocket's newest state; `events` `apogee`/`drogue`/`main`/`landing`; `actual_apogee_m_agl`; `apogee` (the live apogee: `apogee_m_agl`, `band` as `apogee_band` above, `basis` `boost`\|`coast`\|`measured`, `time_to_apogee_s`, `motor`, `boost.thrust_source`) with `created_ms`, `age_s`, `stale`, `stale_after_s`: while `stage_now` is `in_flight` Mission Live, the Map tab and the Dashboard show "Predicted apogee" with a Prediction badge, "X (lo–hi, 90 %)" in `display_unit`, the basis line and "Updated N s ago", aged on this client from `created_ms` against the station clock estimate; past `stale_after_s` (or `stale: true`) a Stale badge and "No new prediction for N s"; absent: no card); `in_flight.moved` (how much the live apogee moved and why: `step_m`, `step_reasons`, `since_first_m`, `since_preflight_m`, `preflight_m`, `causes` [{`id`, `label`, `moved_m`}], `note`) shown on that card as "Moved +X since the last update (reasons), +Y against the pre-flight estimate" with the causes in a disclosure; absent: no line; `in_flight.inputs.burnout` (`burnout_measured_s`, `model_burn_s`, `source`), `apogee_trace` (this flight's live apogee per update), `landing` (`area.source` `rocket_gps`/`predicted_drift`, `source_label`, `estimate`), `overlays` under the layer ids `landing_area` (post-landing area, else the fresh in-flight estimate from measured winds, else the pre-flight zone) and `predicted_path` (MapOverlay), `recovery` (null before landing: `landed` {`lat_deg`, `lon_deg`, `radius_m`, `source`, `last_fix`}, `drift_from_pad`, `preflight` (+`inside_area`), `in_flight` (+`computed_ms`), `from_station` (+`source`), each leg `distance_m`/`bearing_deg`; `note`; `landing_trace` {`actual` (rocket GPS on the ground, or null), `entries` [{`source` `in_flight_estimate`\|`flightforge`\|`post_landing`, `label`, `t_ms`, `lat_deg`, `lon_deg`, `error_m`, `error_bearing_deg`}], `note`} shown as the card's "How the landing estimate evolved" table) shown as the Recovery card on the Map tab and the Simulator page; absent: no card, `flightforge_live` (the live FlightForge flight: `enabled`, `setting`, `state` `off`\|`ready`\|`running`\|`idle`, `reason` (also why it is paused), `mode` `pad`\|`in_flight`\|`landed`\|`paused`, `limits` {`cores`, `nice`, `cpu`}, `pending`, `latest` {`mode` `pad`\|`measured`, `inputs` (pad: `fill_kg`, `tank_psig`, `tank_c`, `weather_label`, `sources`; measured: `thrust_factor`, `burnout_s`, `wind_layers`), `result` (`apogee_m`, `max_speed_m_s`, `landing` `distance_m`/`bearing_deg`), `comparison` (measured: `builtin.apogee_m`, `apogee_difference_m`, `landing_apart` `distance_m`/`bearing_deg`), `state`, `error`, `used_for_burn`}, `flights`) shown as the Simulator page's "Live FlightForge flight" card with its mode badge; absent: no card, `history` summaries, `motor_prediction` (always computed in every mode: `available`/`reason`, `prediction` with `basis`, `curves` [{`id`, `label`, `unit`, `points`}], `markers` (`ignition`/`transition`/`transition_predicted`/`burnout`), `phases` (`liquid_burn_s`, `vapour_burn_s`, …), `impulse` (`required_ns`, `available_ns`, `margin_ns`, `margin_pct`, `fill_for_required_kg`, `required_status`), `motor` and `flight` scalars [{`id`, `label`, `value`, `text`, `unit`}], `sensitivities`, `unavailable`, `warnings`; `summary` (the pre-fire numbers and the watch's `motor`); `run_kind` {`setting`, `effective` `flight`\|`test_fire`, `reason`, `flight_heading`, `emphasis` `motor`\|`flight`, `thrust_cell`}; `measured` {`measured_thrust_source` `load_cell`\|`trajectory_weather`\|`none`, `label` (ends in ": data ended during the burn" when the cell's data stopped under thrust), `load_cell` (with `data_ended`: impulse and peak are then lower bounds, the first note says so, no burn time, nothing compared; the view shows the label and notes as given), `trajectory_weather`, `comparison` [{`id`, `label`, `unit`, `predicted`, `measured`, `error`, `error_pct`}]}; `overlays` [{`id`, `label`, `unit`, `channel` {`data_type`, `sender_id`, `index`}, `relative`, `predicted`, `measured`, `transition_s`}]); pushed over `/ws` | Simulator page (view only; editors also get the weather sheet; its Motor section draws `motor_prediction`), Mission Live's motor panel, the watch's `motor`, map layers `landing_area` / `predicted_path`, the Actions tab's pre-fire line (and its motor line from `motor_prediction.summary`) | view_data | K (the page says it is reading; no layers; no pre-fire line) |
| GET | `/api/live_prediction/history/{id}` | → one stored run: `stage`, `seq`, `created_ms`, `flight_id`, `model_version`, `model_source`, `inputs`, `collected`, `output` | Simulator run history | view_data | K |
| GET | `/api/sim/catalog` | → `{format:"gs26.sim_catalog", label:"SIMULATION", run:{allowed, reason, station_mode, data_source, permission}, engines:[{id, label, engine, available, reason?, description}], motor_models:[{id, label, description, needs_curve, default, unavailable?}], model?:{provider, label, program_version, program_commit, api_version, reason}, radio_loss_pct:[number], defaults:{kind, motor_model, target_apogee_m, supercharge_psi, fill_kg?, planning_targets?, tank_temp_c, wind?:{speed_mps, from_deg, gust_mps}, launch:{rail_length_m, tilt_deg, azimuth_deg}, radio_loss_pct, dispersion_samples}, limits:{key:[lo, hi]}, presets:[{id, name, builtin, request}], settings:{keep_days, max_runs, landing_radius_m}, storage:{runs, pinned, bytes}, running}` (GroundStation26 `docs/simulator-runs.md`; fixtures `sim/catalog`, `sim/catalog-refused`) | Simulator page's run form: the engines (an unavailable one disabled with its `reason`), the station's motor models (none hard-coded; the `default: true` one is preselected), the radio-loss choices, presets; `model` as one line under the form's intro: its `reason` when present (the station runs its fallback model and says why), else "Motor model: `label` · commit `program_commit`"; Run disabled with `run.reason` when `run.allowed` is false | view_data | K (the page says the station offers no runs) |
| GET, POST | `/api/sim/runs` | GET → `{label, runs:[row], storage, settings, running}` (a row: `id`, `name`, `note`, `pinned`, `created_ms`, `created_by`, `kind` `flight`\|`ground_test`, `engine`, `status` `running`\|`done`\|`stopped`\|`failed`, `progress`, `stage`, `error`, `inputs_summary`, `preview` {`x_s`, `y`, `kind` `thrust_n`\|`altitude_m`} or null (the Motors and Flight cards' chart; the station's list-preview shape, as for fires and flights), `headline` {`apogee_m`, `max_speed_mps`, `max_mach`, `drift_m`, `drift_bearing_deg`, `landing_s`, `impulse_ns`, `burn_s`, `peak_thrust_n`, `fell_back`, `checks_passed`, `checks_total`}, `imported`, `request`, `label`, `simulated`); POST `{name?, kind?, motor_model?, thrust_curve_csv?, fill_kg?\|target_apogee_m?, supercharge_psi?, tank_temp_c?, wind?:{speed_mps, from_deg, gust_mps?}, launch?:{tilt_deg?, azimuth_deg?}, radio_loss_pct?, radio_cut_s?, dispersion_samples?, seed?, preset?}` → 202 and the new row (`status: running`); 409 with `{error}` on a real-hardware station or while a run is in progress (fixture `sim/runs`) | Simulator page: Run, the progress line and the floating SIMULATION notice (read again when `/api/sim/progress` changes; polled every second while one runs on a station without it), the runs list (search, filter, sort, pin first) | view_data; POST send_commands | K |
| GET, PATCH, DELETE | `/api/sim/runs/{id}` | GET → the run (no engine document): the row's fields plus `motor_provider?` {`provider`, `label`, `model`, `program_version?`, `program_commit?`, `motor_file?` {`name`, `sha256`}, `grain?`, `grain_source?`, `reason?`} (what made the run's motor, shown as one "Motor: …" line under the inputs summary), `result` {`kind`, `series` {`t_s`, `altitude_m`, `speed_mps`, `vertical_mps`, `accel_mps2`, `thrust_n`, `tank_psi`, `n2o_kg`, `phase`; a ground test `t_s`, `thrust_n`, `tank_psi`, `chamber_psi`, `n2o_kg`; null where the motor model has no tank}, `phases` [{`phase`, `start_s`, `end_s`}], `events` [{`kind`, `label`, `t_s`, `e_m`, `n_m`, `u_m`, `lat_deg`, `lon_deg`}], `stats`, `checks` [{`id`, `label`, `pass`, `detail`}], `link` {`loss_pct`, `cut_s`, `received_fraction`, …, `los` {`landing`, `landing_ellipse`, `error_m`, `landing_inside`, `last_fix_s`}\|null}, `site`, `wind`, `landing_zone` (95 % ellipse: `center_e_m`, `center_n_m`, `semi_major_m`, `semi_minor_m`, `major_bearing_deg`), `landing_circle_m`, `trajectory` [[t, e, n, u]], `warnings`} (fixtures `sim/run-flight`, `sim/run-ground-test`); PATCH `{name?, note?, pinned?}` → the row; DELETE → `{deleted:[id]}` | Simulator page: the result view (stat tiles, checks, the charts on one time axis with phase bands and event marks, the radio, the top-down landing area and the side profile), compare (two or more runs overlaid), rename, note, pin | view_data; PATCH/DELETE send_commands | K |
| GET, POST | `/api/sim/progress`, `/api/sim/progress/{id}/cancel` | GET → `{format:"gs26.sim_progress", seq, tasks:[{id, source, kind, label, state, stage, done, total, unit, fraction, started_ms, updated_ms, ended_ms, eta_s, cancellable, error, result:{kind, id}\|null, by}], revisions:{runs, recordings, refined, targets, flight_setup}}`, also pushed as a status resource (fixture `sim/progress`); cancel → 202, or 409/404 `{error}` | Every page: the header's running indicator ("Simulation 33 %", "2 simulations"; it opens the Simulator). Simulator page: the Simulations card (bar, stage, parts done, elapsed time against the station clock, the time left, Cancel when `cancellable` and the user may send commands, Open result, how an ended one ended). The runs list is read again when `revisions.runs` or a run's progress changes (no timer on a station that pushes it) | view_data; cancel send_commands | K (no progress shown; the runs list keeps its timer) |
| GET, PUT, DELETE | `/api/sim/targets` | → `{format:"gs26.sim_targets", label, planning:{fill_mass_kg, pressure_psi, source:"manual"\|"flight_setup", set_ms, by}\|null, operational:{fill_mass_kg, pressure_psi}, note, limits}`; PUT `{fill_mass_kg, pressure_psi, source?}` and DELETE → the same | Simulator › Targets: the planning targets (tiles, Save, Clear) and the station's fill targets read only; Flight setup's "Use as targets" (PUT with `source:"flight_setup"`) | view_data; PUT/DELETE send_commands | K (the page shows the refusal) |
| GET, POST | `/api/sim/flight_setup` | → `{format:"gs26.sim_flight_setup", result:{id, computed_ms, by, vehicle, solution:{status, target_apogee_m, fill_mass_kg, supercharge_psi, apogee_m, apogee_band_m, max_achievable_apogee_m, rail_exit_mps, max_mach, time_to_apogee_s, drift_m, warnings, …}}\|null, running, limits, note}`; POST `{target_apogee_m}` → 202 `{task}`, 409 while one runs | Simulator › Flight setup: the target (in the user's altitude unit), Compute, the tiles, the status note, the warnings, Use as targets | view_data; POST send_commands | K |
| GET | `/api/sim/compare?kind=flight\|fire&runs=&recordings=&fires=` | → `{format:"gs26.sim_compare", kind, quantity, unit, aligned_on, reference, series:[{id, source, label, simulated, points:[[t_s, value]]}], rows:[{key, label, quantity, values:[{series, value, delta, pct}]}], warnings}` | Simulator › Compare: the chart (runs dashed) and the table ("3150 m (+150 m, +5.0 %)"; the reference without delta) | view_data | K |
| GET | `/api/flightforge/worker` | → `{format:"gs26.flightforge_worker", running, program, api, commit, capabilities, reason, features:[{id, label, needs_api, needs_capabilities, available, reason}]}` | Simulator › Refine: the feature's `reason` instead of the controls when `refine` (or `manual_refine` for Fly values) is not available | view_data | K |
| GET, POST | `/api/flightforge/refines`, `/api/flightforge/refines/{id}` | GET → `{refines:[record], refined, limits}` / the record `{id, label, created_ms, run_id, run_name, recording_id, recording_label, fit, state, error, result:{fitted:{cd_scale?, dry_mass_kg?:{value, sigma, start, at_limit}}, correlation, quality:{rms_before_m, rms_after_m, apogee:{measured_m, before_m, after_m}, …}, curves:{time_s, measured_m, before_m, after_m}, warnings}\|null, manual:[{cd_scale, dry_mass_kg, rms_m, apogee_m, curve:{time_s, measured_m, sim_m}, at_ms}]}`; POST `{recording_id, run_id, fit}` → 202 and the record; DELETE `/{id}` → `{deleted:[id]}` | Simulator › Refine: the cards, the detail (tiles, chart, tries), Refine, Delete (with a confirm) | view_data; POST send_commands; DELETE administrator | K |
| POST | `/api/flightforge/refines/{id}/manual` | `{cd_scale?, dry_mass_kg?}` → 202 `{task}` | Simulator › Refine: Fly values | send_commands | K |
| GET, PUT, DELETE | `/api/flightforge/refined` | → `{refined:{label:"refined", cd_scale, dry_mass_kg, cd_scale_sigma, dry_mass_sigma_kg, refine_id, method, recording_id, set_ms, by}\|null}`; PUT `{refine_id, method:"fit"\|"manual", manual_index?}` | Simulator › Refine: "Values in use" (Refined badge), Keep values, Keep (a try), Clear | view_data; PUT/DELETE send_commands | K |
| GET, POST | `/api/flightforge/flights`, `/api/flightforge/flights/{id}` | GET → `{flights:[record without curves and track]}` / the record `{id, label, run_id, run_name, basis:"coupled"\|"pad_curve", basis_reason, state, error, request:{thrust_from, goal, refined_vehicle, vehicle, rail, weather, weather_label, conditions, wind_profile_levels, nozzle_flow, notes}, result:{basis, basis_reason, apogee_m, coupled:{passes, converged, model, last_change_m, tolerance_m, nozzle_flow, tries:[{pass, apogee_agl_m, impulse_ns}]}\|null, impulse_ns, pad_impulse_ns, impulse_gain_ns, impulse_gain_percent, peak_thrust_n, pad_peak_thrust_n, curves:{time_s, flight_thrust_n, pad_thrust_n, …}, track, warnings, figures:[{key, label, value, unit}], phases, events, weather:{wind_model, surface_wind_m_s, wind_from_deg, temperature_c, pressure_pa, sources}, notes, landing:{lat_deg, lon_deg, distance_m, bearing_deg}\|null, ground_track, answer, limits, tries}\|null}` (fixture `sim/ff-new-flight`); POST `{run_id, name?, thrust_from?, goal?, target_apogee_m?, tolerance_m?, solve_for?, refined_vehicle?, vehicle?, rail?, weather?, typed?, nozzle_flow?}` (only what the person chose or typed) → 202 and the record, 400 `{error}` naming the field | Simulator › Flight: each flight card's FlightForge part (impulse in flight and at the pad, gain, Converged, the pad-curve or not-settled note); Fly in FlightForge opens FlightForge's New flight; the result shows its Flight numbers (FlightForge's figures with its units, the landing distance and bearing from the pad), a target's Answer, Weather flown, Inputs, notes (plain, not warnings), thrust in flight against the pad, passes and warnings; progress result kind `ff_flight` opens it | view_data; POST send_commands | K |
| GET | `/api/flightforge/flight_form?run_id=` | FlightForge's New flight for a run (fixture `sim/ff-new-flight-form`): `{run:{id, name, motor, inputs}, error, thrust_from, goal, target:{fields, solve_for}, vehicle:{refined, fields, refined_fields, blank}, launch:{rail, weather:{default, choices:[{id, label, available, reason, label_detail, place, fields, wind_profile_levels}]}, typed_rule}, nozzle_flow, advisory}`; each choice group `{label, default, choices:[{id, label, available, reason}]}`, each field `{id, label, unit, min, max, value, source}` | Simulator › Flight › New flight: the pinned line (Thrust from, Goal, Flight name, Fly / Find the fill / Find the nitrogen / Find fill and nitrogen, Close), the Target apogee card (with Solve for), Motor (the package and Nozzle flow, or the motor run), Vehicle (Refined vehicle, Edit values with the fields as placeholders, Reset to the rocket's values) and Launch (the weather source with its label, the five weather values as placeholders with their sources, the rail). Choice groups of up to three are buttons; an off choice is disabled and its reason shown. Blank fields send nothing: the station's values fly | view_data | K |
| GET, POST | `/api/flightforge/motor_refines`, `/api/flightforge/motor_refines/{id}` | GET → `{factors:[{id, label}], motors:[name], records:[{id, motor, values, state, error, created_ms, result:{by_hand, comparison:{measured, before, after}, factors, run_inputs, warnings}\|null}]}`; POST `{motor, values:{factor: number}}` → 202 and the record | Simulator › Refine › Motor by hand: motor (chips, a select above three), the factors (left empty: the motor's own), Burn, the records with impulse before → after and the fire's; `manual_motor_refine`'s reason when off | view_data; POST send_commands | K |
| POST | `/api/sim/runs/{id}/stop`, `/api/sim/runs/import` | stop → `{id, status:"stopping"}` (a stopped run keeps no results); import (a `/json` export, any content type, up to 16 MB) → 201 and the new row (`imported: true`) | Simulator page: Stop, Import a run | send_commands | K |
| GET | `/api/sim/runs/{id}/json`, `/api/sim/runs/{id}/csv`, `/api/sim/runs/{id}/bundle` | the whole run (with the engine document), the series as CSV headed `# SIMULATION: …`, a predicted `.gsreplay` labelled SIMULATION (flight runs) | Simulator page: Export run, Export CSV, Export recording, Open in replay (the bundle opened in the replay workspace) | view_data | K |
| GET, PUT | `/api/sim/settings` | → `{settings:{keep_days, max_runs, landing_radius_m}, storage}`; PUT the settings → the same plus `removed` (the retention applied at once; pinned runs stay) | Simulator page: Retention (and the landing circle the checks and the map use) | view_data; PUT send_commands | K |
| POST, DELETE | `/api/sim/presets`, `/api/sim/presets/{id}` | POST `{name, request}` → 201 `{id, name, builtin:false, request}`; DELETE a saved one (the station's own: 404) | Simulator page: Save preset | send_commands | K |
| GET | `/api/los_prediction` | → `LosState` ([5.8.1](#581-flight-plans-loss-of-signal-prediction-and-map-overlays)), polled every 2 s on the Map tab | Map tab card and overlay; phone watch relay | view_data | K (no card; 404 polls every 30 s) |
| PUT | `/api/los_prediction/settings` | `{enabled, timeout_s}` (2–60 s) → any | Settings → Flight → Loss-of-signal prediction | admin | M |
| POST | `/api/los_prediction/simulate` | `{last_fix: {t_ms, lat_deg, lon_deg, alt_msl_m, ve_mps?, vn_mps?, vu_mps?}, phase, elapsed_s, site?}` → `LosState` with `state: "predicting"` | Legacy simulation service. The read-only Replay page never calls this route. | view_data | M |

The in-page map preview reads the existing overlays. A location lookup reads
the same station fix as the Map page. Cached imagery, saved places and layer
choices stay local. If the station supplies nonnegative distances in metres
in `landing_area.estimate`, the preview reads `min_distance_m`, `distance_m`
and `max_distance_m` individually. The preview never infers missing limits
from the shape on the map. It sends no station write. The preview and picker
share local zoom and locate controls. Locate requests a single device position
on demand. The position stays in the map view and never fills in a location or
updates the station.


See [recorded-vehicle-replay.md](recorded-vehicle-replay.md) and GroundStation26
`docs/backend/data-capture.md`, `docs/backend/rolling-recording.md`.

#### 5.8.1 Flight plans, loss-of-signal prediction and map overlays

The station computes; the UI renders. Nothing below is computed in the UI
except the bearing and distance from the viewer's own location. The
backend's contract fixtures are `tests/fixtures/backend-contract/flight-plans/`
(`list`, `plan`, `run-forbidden`, `bundle-manifest`) and `.../los-prediction/`
(`idle`, `simulate`); `tests/fixtures/flight-predict-mock/` adds hand-made
predicting/resolved states and a plan with burn curves. Fields beyond the
shapes below (`compute_ms`, `summary.liftoff_s`/`burnout_s`/`descent_s`/
`impulse_sigma_rel`, `burn.thrust_factor`, `from_station.landing_bearing_deg`/
`landing_distance_m`, `simulated`, `comparison.lost_ms`/`alt_error_m`) are
read where shown and otherwise ignored; null strings read as empty.

**Flight phases** (plan points, tracks): `pad`, `boost`, `coast`, `drogue`,
`main`, `landed`; `apogee` is a marker. Palette (every renderer): pad
`#94a3b8`, boost `#f97316`, coast `#facc15`, apogee marker `#ffffff` with a
dark outline, drogue `#38bdf8`, main `#22c55e`, landed `#a78bfa`, unknown
`#64748b`. Predicted plan tracks use the same colours, dashed, 55 % opacity.
LOS data is pink `#f472b6` (dashed path, hollow predicted-position ring,
areas filled 15 % with a dashed outline). A landing area (a plan's or the
live predictor's `landing_ellipse`, `landing_area` or `landing_zone`, and its
`landing` marker; not a LOS prediction's, which stays pink) is lavender
`#d8b4fe` over a dark `#0f172a` casing (the 2D outline is a 2 px dashed line on
a 4.5 px casing; the point is lavender with a dark outline), its area tinted
`#a855f7` at 22 % (25 % in 3D): on every imagery and on light and dark legend
panels one of the pair keeps 3:1 (`tests/map-3d.test.mjs`). Search coverage: covered `#22c55e` 30 %,
uncovered `#ef4444` 25 %, searcher tracks `#0ea5e9 #eab308 #ec4899 #14b8a6
#f97316 #8b5cf6`.

`MapOverlay` (drawn on the live Map in 2D and 3D):

    {"id": "flight_plan:fp-1767225600000-1a2b3c4d", "kind": "flight_plan", "label": "Predicted: SWEET V6 8.5 kg", "predicted": true,
     "tracks": [{"id": "boost", "phase": "boost", "label": "Powered ascent", "style": "predicted", "points": [[31.758, -102.046, 890.0]]}],
     "markers": [{"id": "landing", "kind": "landing", "label": "Predicted landing", "lat_deg": 31.76, "lon_deg": -102.03, "alt_msl_m": 890.0}],
     "areas": [{"id": "landing_ellipse", "kind": "landing_ellipse", "label": "95% landing area", "polygon": [[31.76, -102.03], [31.761, -102.031]]}]}

- Points are `[lat_deg, lon_deg, alt_msl_m]` (altitude may be null).
  Polygons are open rings of at most 72 points.
- `kind`: `flight_plan`, `los_prediction`, `search_coverage` or
  `searched_area`. Marker kinds: `landing`, `apogee`, `event`,
  `predicted_position`, `last_fix`. Area kinds: `landing_ellipse`,
  `position_uncertainty`, `search_swath`, `uncovered`, `searched_area`. An
  area may carry `color` (`#rrggbb`, the station's colour for it; the
  `searched_area` areas use it, filled without an outline).
- Optional `layer` (on the overlay or on one of its tracks, markers or areas):
  the map layer it is drawn under, a stable id of the map's Layers sheet
  (section 12, "Map layers"), e.g. `landing_area`, `searched_area`,
  `predicted_path`. Without it the UI picks the layer from the kinds; an
  overlay whose `id` (or provider) is one of those ids lands under it too.
- The UI hands overlays to `window.setGroundMapOverlays(provider, overlays)`
  (`static/ground_map/12_overlays.js`; providers `flight_plan`, `los`, `los_replay`,
  `search`, `searched_area`; `[]` clears one). The merged list is
  `window.__gs26_map_overlays`, announced by the `gs26-map-overlays` window
  event. The legacy vehicle viewer accepts the same array in `data-overlays`.
- On the 2D map, labels never cover each other or the station, rocket and
  overlay points: each takes the first free spot beside its point (right,
  left, diagonals, one row up or down; areas above or below their top
  vertex). `last_fix`, `predicted_position` and `landing` labels are always
  shown; the others (apogee and searcher names first, then events, areas and
  the overlay's own label) are hidden when no spot is free and appear while
  the pointer is near their point or for 5 s after a tap on it. Zoom,
  rotation and resizing lay them out again.

`PlanRequest` (`POST /api/flight_plans/run`; every field optional,
`defaults` shows them filled in):

    {"kind": "flight", "label": "8.5 kg nominal", "fill_kg": 8.5, "target_apogee_m": null, "supercharge_psi": 750, "tank_temp_c": null,
     "motor_model": "physics",
     "weather": {"source": "manual", "manual": {"surface_temp_c": 20, "surface_pressure_hpa": null, "wind_mps": 4, "wind_from_deg": 300, "gust_mps": 1,
                 "wind_1km_mps": null, "wind_1km_from_deg": null, "wind_3km_mps": null, "wind_3km_from_deg": null}},
     "launch": {"rail_length_m": 5.18, "tilt_deg": 2.0, "azimuth_deg": 0.0},
     "site": {"lat_deg": 31.758, "lon_deg": -102.046, "alt_msl_m": 890.0},
     "dispersion": {"samples": 50, "seed": 1}}

`kind` is `flight` or `burn` (motor curves only, no trajectory or overlay).
Give `fill_kg` or `target_apogee_m` (the planner's solver picks the fill).
`weather.source` is `planner`, `manual` or `cached`. The UI sends `site: null`
unless the operator overrides the site.

`PlanSummary`: `{id, label, kind, created_ms, created_by, fill_kg, apogee_m,
landing: {lat_deg, lon_deg, drift_m, bearing_deg} | null, dispersion_samples,
warnings}` (`warnings` is a count).

Plan document (`format` `gs26.flight_plan`, `version` 1, `predicted: true`):
`id`, `label`, `kind`, `created_ms`, `created_by`, `station_mode`, `inputs`
(the resolved request with the weather used), `vehicle_source`,
`motor_model`, `site`, `summary` (`fill_kg`, `supercharge_psi`,
`tank_temp_c`, `impulse_ns`, `burn_s`, `apogee_m`, `apogee_msl_m`,
`time_to_apogee_s`, `max_speed_mps`, `max_mach`, `rail_exit_mps`,
`landing_s`, `drift_m`, `drift_bearing_deg`), `events[]` (`kind` ∈
`ignition`, `liftoff`, `rail_exit`, `burnout`, `apogee`, `drogue`, `main`,
`landing`; `t_s` from ignition; `lat_deg`, `lon_deg`, `alt_msl_m`, `e_m`,
`n_m`, `u_m`), `points[]` (`t_s`, `phase`, `e_m`, `n_m`, `u_m`, `lat_deg`,
`lon_deg`, `alt_msl_m`, `ve_mps`, `vn_mps`, `vu_mps`, `attitude_q` (ENU, w x
y z, null after apogee)), `thrust_curve {t_s[], thrust_n[]}`, `burn` (`t_s`,
`thrust_n`, `chamber_psi`, `tank_psi`, `mdot_ox_kg_s`, `mdot_fuel_kg_s`,
`of_ratio`, `n2o_kg`, `summary`; null for the `scaling` motor model),
`landing {lat_deg, lon_deg, alt_msl_m, e_m, n_m, t_s}`, `dispersion` (null
when `samples` is 0: `samples`, `seed`, `sigmas`, `apogee_m {mean, sd, p05,
p95}`, `landing_ellipse {center_lat_deg, center_lon_deg, semi_major_m,
semi_minor_m, major_bearing_deg, confidence, polygon}`, `landing_points`),
`warnings[]` (text) and `overlay` (a `MapOverlay`).

Planner `Status` (`GET /api/apogee_planner`) adds, next to `settings`,
`last_plan`, `applied`, `weather_cache`, `vehicle`, `motor_fit`, `apply_gate`,
`post_flight`, `flight_calibration` and `online_request_preview`:

- `apply_preview` (null without a plan): `{plan_id, computed_ms, from: Targets,
  to: Targets, warnings[], supply_warnings[], basis, allowed, refusal}` — the
  confirmation of "Set as fill targets" is built from it (old → new, each
  warning, `basis` = the plan it came from); `refusal` is the station's reason
  when `allowed` is false (the tank pressure target above the regulator that
  caps it: N2 when supercharged or not known, N2O when Supercharge is off; a
  regulator set pressure changed or Supercharge switched since the plan,
  outside the Launch mass window, stale, mid-fill).
  `supply_warnings[]` (absent from older stations: none) is the station's own
  supply-warning `message` (as in `/api/station/parameters` `warnings`) that
  the plan's nitrous pressure target would raise once applied; shown under the
  button and in the confirmation, informational only. A station that leaves
  `basis` empty gets "From the plan computed <local time>" from `computed_ms`.
- Fires (newer stations; absent fields keep the older behaviour):
  `available_fires[]` `fire_ms` (shown in local time after the label) and
  `most_recent` (marked "most recent"); with no saved `fit_fire_ids` the boxes
  follow `selected`, and ticking back to the station's default set (the most
  recent fire; every fire on a station without `fire_ms`) saves no selection.
  `excluded_fires[]` `{id, label, fire_ms, status, why, reason, reviewed_by,
  reviewed_ms, burn_detected, simulated}` are listed under "Not used by the
  fit" with the station's `why` and `reason`. `motor_fit.fires[]` `fire_ms`.
- The regulators (`station_limits.regulators`, each plan's
  `limits.regulators`) are the station parameters (`source` "station
  parameters"); the planner adds no regulator values of its own.
  `supercharge` (true/false/null, absent from older stations) is whether the
  tank is supercharged (GSE Supercharge configured), which picks the
  regulator that caps the tank pressure target; the UI shows it, the station
  applies it.
- `available_fires[]`: `{id, label, fill_kg, impulse_ns, impulse_sigma_ns,
  tank_psi_at_ignition, ambient_c, has_thrust_curve, selected}`; the
  selection is the setting `fit_fire_ids` (null: every fire).
- `station_limits`: `{regulators: {n2_psi, n2o_psi, source, supercharge},
  launch_mass_window_kg: [min, max] | null, fill_tolerance_kg}`.
- `station_pressure`: `{pressure_pa, age_s, source}` | null (FC barometer on
  the pad, used when the setting `use_station_pressure` is on).
- `weather_fetch`: `{last_attempt_ms, last_error, in_flight, min_interval_s,
  auto_refresh_s, auto_max_age_s}`.
- `recovery`: `{source: "ork" | "vehicle.json", config, devices[{name, kind,
  cd, area_m2, deploy_event, deploy_altitude_agl_m, deploy_delay_s}], notes[]}`.
- `openrocket_check[]`: `{name, status, dry_mass_kg, propellant_kg,
  rod_length_m, rod_angle_deg, wind_mps, site_msl_m, openrocket: Summary,
  station: Summary, apogee_error_pct}` with `Summary` = `{apogee_m,
  max_velocity_mps, time_to_apogee_s, rail_exit_mps, max_mach}`.

Settings add `weather_source: "auto"`, `manual_weather.relative_humidity_pct`,
`fit_fire_ids`, `use_station_pressure` and `landing_samples` (the UI sends
back what it does not edit). `Plan` adds `sensitivity[] {factor, label,
minus_apogee_m, plus_apogee_m, sigma_m, share}` (the band's inputs, largest
share first; the table shows each share), `apogee_band_confidence` (0.9: the
`apogee_band_m` interval is shown as the "90 % band"; absent or 0 from an older
station: "±1σ"), `apogee_band` (the full band as in `/api/live_prediction`),
`apogee_per_kg_m`, `landing_en_m`,
`landing_zone {flight_plan_id, landing, landing_ellipse, apogee_m, samples,
sigmas, compute_ms, drift_m, drift_bearing_deg, landing_s}` (the plan flown as
a stored flight plan; the UI fetches `GET /api/flight_plans/{id}` to draw it
on the map), `physics_fit {source, reduced_chi2, fire_ids, quality[], ...}`
and, in `limits`, `fill_limit_sources[]`, `regulators` and
`launch_mass_window_kg`. `weather` adds `relative_humidity_pct` and
`pressure_source`; `surface_pressure_pa` may be null (standard pressure).
`Plan.learned_model` (absent: the base models) is `{version, components[]}`,
the accepted learned model version the plan flew (station docs/model-learning.md).
`post_flight` adds `band_confidence` (same rule for its band's name).
Flight plan `dispersion.sigmas` adds `temp_k`, `fill_rel`, `main_deploy_m`
and `drogue_delay_s`.

`LosState` (`GET /api/los_prediction`, and the simulate reply):

    {"state": "predicting", "label": "Predicted: no signal", "advisory": true, "settings": {"enabled": true, "timeout_s": 5},
     "last_fix": {"t_ms": 0, "lat_deg": 31.759, "lon_deg": -102.04, "alt_msl_m": 2500, "alt_agl_m": 1610, "ve_mps": 3.5, "vn_mps": -1.0, "vu_mps": -25.0, "source": "FC GPS"},
     "signal_lost_ms": 0, "since_fix_s": 12.3, "phase": "drogue",
     "predicted_now": {"lat_deg": 31.7591, "lon_deg": -102.039, "alt_msl_m": 2190, "alt_agl_m": 1300, "sigma_m": 25},
     "landing": {"lat_deg": 31.76, "lon_deg": -102.03, "alt_msl_m": 890, "t_ms": 0, "in_s": 140, "semi_major_m": 220, "semi_minor_m": 90},
     "station": {"lat_deg": 31.75, "lon_deg": -102.05}, "from_station": {"bearing_deg": 70.1, "distance_m": 1500},
     "wind_source": "manual", "overlay": {"…": "MapOverlay, kind los_prediction"}, "comparison": null, "history": []}

- `state`: `idle` (not in flight or disabled), `armed` (in flight with
  signal), `predicting` (no rocket packet, or no rocket GPS fix, for
  `timeout_s` between launch and Landed; packets without a position keep it
  predicting), `resolved` (signal or a GPS fix came back; `comparison` =
  `{resolved_ms, resolved_by: "signal"|"gps_fix", predicted, actual, error_m,
  since_fix_s}`). `history` holds the last 10 comparisons.
- While predicting: `basis` (what the estimate stands on, in words) and
  `deployments_seen {drogue, main}`. Newer stations add `weather` (the weather
  item below) and `estimate {label: "Estimate, not a measurement", advisory:
  true, updated_ms, basis[]}`: the items it stands on, each with a `kind` —
  `gps_fix {source, t_ms, age_s, alt_msl_m}`, `weather {provider, choice,
  fetched_ms, valid_time_ms, age_s}` (the times null for manual weather) (choice in words: the applied plan's, a
  forecast refreshed since the plan, ...), `measured_wind {layers, fixes,
  from_agl_m, to_agl_m}` (winds the flight measured under its canopies),
  `descent_rate {canopy, measured_mps, model_mps, scale}`, `baro {t_ms, age_s,
  alt_agl_m, vu_mps, dead_reckoned_s, position_sigma_m}` (the FC barometer
  re-anchored the altitude), `learned_model {version}` and `deployments {drogue,
  main}`. Unknown kinds are to be ignored.
- While `armed` (in flight, signal up), newer stations add `tracking` (else
  null): `{label: "Estimate from the live data", advisory: true, computed_ms,
  phase, landing, from_station, estimate: {basis[]}}`, the landing estimated
  from the live data every 2 s.
- Every field except `state`, `label`, `advisory`, `settings` and `history`
  may be null.
- The Map tab shows the card and overlay while `predicting` or `resolved`.
  Bearing and distance are from the viewer's own location; `from_station`
  is the fallback when the viewer's position is unknown.

### 5.9 Station settings, modes, system and administration

Ground Station Settings reads the optional ViewData route `GET /api/station/motor-prediction` using the current station connection and login. Its ordered `settings[]` describes the available choices. **Ground Station → Motor** collects `flightforge_motor`, `motor_grain` and their file details, including when a station assigns the rows to the legacy `mission` section. Other fields retain their supplied section and group. Additional station-defined sections appear on the overview under their group headings.

Each row supplies its label, help and ordered options. A saved `value` matches an option by its value. The station can mark a default and report the active file or grain in `setup` even when the saved choice is null. Motor matches the active key to an offered choice and uses the supplied setup label when the choice is absent. A refused setup can show an available default without marking it active. **Saved choice unavailable** applies when the saved value has disappeared from the catalogue and the station supplies no active value. Options retain the station’s disabled state and reason.

For the motor rows, the authenticated catalogue’s `editable` flag reflects the station’s check of `edit_permission`. It is the source of edit access in the app, independently of the Actions toggle and the separate `/api/station/settings/access` list. A read-only row shows the current value and a reason. For an editable choice, the confirmation shows the old and new values and what changes, with Cancel initially focused. On confirmation, the app sends `PUT /api/station/motor-prediction` with `expected_revision` and the selected value. It posts the confirmation to `/api/station/settings/confirmations` after a newer revision acknowledges the submitted value. Cancelling leaves the stored setting unchanged.

The audit POST returns 204 No Content. If that response is missing or refused, the Motor section keeps the acknowledged selection, reports that the log entry is unconfirmed and leaves the controls usable. It does not repeat the write. A separate audit request cannot guarantee an entry if the client loses its connection or session before receiving the save response.

An older station can omit the route or return its HTML shell. Malformed JSON and HTTP access failures produce an unavailable state. An ordinary-settings access failure has its own retry while available catalogue data remains visible. Replies belong to their original station connection and login, including a new login under the same username.


| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| GET | `/api/station_mode` | → mode status (`effective_mode`, `synchronized`, ..., `mode_profile`: what the effective mode means, below) | header mode label (`station_mode.rs`), Actions sections (`action_sections.rs`), ground-test presentation (`igt.rs`, `igt_view.rs`), HITL interlocks (`board_abort_readiness.rs`) | view_data | H |
| GET | `/api/station-modes` | → mode capabilities V2 ([station-modes.md](station-modes.md), [example](api-examples/station-modes.custom.json)); `modes[].profile` per mode, `options[].switch_note` (shown in the switch review) | Settings → Mode | view_data | C |
| POST | `/api/station-modes/prepare` | option → challenge | same | admin per backend | M |
| POST | `/api/station-modes/confirm` | challenge answer → accepted | same | admin per backend | M |
| GET | `/api/mission-settings` | → paired settings `Status`; the `mission/gse_limits` summary adds "Launch mass window" (`launch_mass_min_kg` to `launch_mass_max_kg`) only when the document has both | Settings → Network (paired settings) | view_data | M |
| GET | `/api/mission-settings/conflicts` | → `{key: Document}` | same | view_data | M |
| POST | `/api/mission-settings/resolve` | resolve request → `Resolved` | same | send_commands | M |
| GET | `/api/account/client-settings/watch` | → server watch-settings document (generic route `/api/account/client-settings/{namespace}`) | watch companion | session | local settings kept |
| POST | `/api/account/client-settings/watch` | update → document | watch companion | session | M |
| GET | `/api/system/power` | → `PowerStatus` | Admin → host power | admin | M |
| POST | `/api/system/power` | `{action, confirm:true, force?:"FORCE"}` → any | same | admin | M |
| GET | `/api/admin/users` | → `Account[]` | Admin console | admin | M |
| POST | `/api/admin/users` | `Account` → `Account` (update) | same | admin | M |
| POST | `/api/admin/users/create` | `Account` → `Account` | same | admin | M |
| POST | `/api/admin/users/delete` | `{username}` → `Deleted` | same | admin | M |
| GET | `/api/admin/physical-panel` | → `Status` | Admin → physical panel | admin | M |
| POST | `/api/admin/physical-panel` | `{panel_mode}` → `Status` | same | admin | M |
| GET | `/api/admin/physical-panel/press-test` | → `PressTest` | same | admin | M |
| GET | `/api/admin/sequence-access` | → `Status` | Admin → sequence access | admin | M |
| POST | `/api/admin/sequence-access` | `{launch_sequence_only}` → `Status` | same | admin | M |
| GET | `/api/station/pairing` | → pairing `Status` (`exchange.phase` `show_code`/`joining`/`saved`/`failed`; `exchange.code` is the primary's one-time code, sent to administrators only; `attempts_left`); fixtures `station-pairing/*` | Admin → station pairing | admin | M |
| POST | `/api/station/pairing/start` | `{}` → `Status` (primary: opens a window and shows an 8-character one-time code, five minutes, three RRLS tries; 409 on RRLS or when already paired) | same | admin | M |
| POST | `/api/station/pairing/join` | `{code}` → `Status` (RRLS: uses the code shown on the primary, case-insensitive, hyphen optional; 409 on the primary, for a malformed code or when already paired) | same | admin | M |
| POST | `/api/station/pairing/cancel` | `{}` → any | same | admin | M |
| POST | `/api/station/pairing/unpair` | `{}` → any | same | admin | M |
| GET | `/api/pairing/device-kinds` | → `[{kind, label, permissions, description, instructions}]` | Settings → Ground Station → Pairing → Pair extra hardware | admin | M |
| POST | `/api/pairing/device-codes` | `{kind, label?, ttl_hours}` → `{id, code, kind, label, expires_at_ms, expires_in_ms, ttl_hours, instructions}` (code shown once) | same | admin | M |
| GET | `/api/pairing/device-codes/{id}` | → `{id, kind, label, state, expires_at_ms, expires_in_ms, device_name, claimed_at_ms, token_id, reason}` (`state`: waiting, claimed, expired, cancelled) | same (polled once a second while a code waits) | admin | M |
| POST | `/api/pairing/device-codes/{id}/cancel` | `{}` → the status above | same | admin | M |

#### Mode profile

The UI never branches on a station mode id (`normal`, `hitl`, ...). It
presents a mode from the properties the station serves for it
(`mode/mode_profile.rs`; GroundStation26 `backend/src/station_mode/profile.rs`),
so a mode the station adds needs no UI change. A mode id is used only as an
opaque key: the remembered Actions-section choices
(`actions.user_<operator>.mode_<id>.<section>`), the station's last mode
(`gs26_actions_last_mode_v2.<station>`, which stores the id with its profile)
and equality with the current mode. Contract fixture `station-modes/snapshot`
(`modes[].profile`); `station-mode/status` (`mode_profile`).

| Property | UI decision |
| --- | --- |
| `label` | The mode name in the operating-mode notice. |
| `action_sections` | Actions-tab section order and default open state after Safety (`[{section, label, open}]`). A section holding a control that is not listed is appended open; Safety always leads. |
| `section_labels` | Every section's operator label (`[{section, label}]`, Safety, Ground test and Other included): the Actions-tab headers and, when an action carries no `section_label`, the watch's Actions header (`ModeProfile::section_label`). `ActionSection::label` is only the fallback for a station that serves none; stored open/closed choices stay keyed by the `section` id. |
| `ground_test` | `always`: the Ground test section always shows and leads, its commands show, the SIMULATED FLIGHT DATA banner and stand panels apply. `with_replay`: the same only while `/api/igt` reports `igt_active` (otherwise the section is listed last and closed, without commands, with the hint to turn on the replay). `never`: none of it. |
| `ground_test_settings` | The `/api/igt/settings` toggles shown in the Ground test panel (`mock_wet_dress`, `hitl_replay`). |
| `primary_interlocks` | Launch readiness shows "HITL enforcement at the primary" and the retained interlock configuration applies. |
| `switch_note` | Shown in the station mode switch review (also served per option as `options[].switch_note`). |

Without a served profile (an effective mode without one, or no mode read
yet) the Actions page uses the station's last remembered mode, else the
launch-path-first order with every section open but Testing; no ground-test
presentation, no interlocks and the mode name "unavailable" are shown.

Related served names: `/api/safety/about` `build_label` (the About safety
build name) and `/api/recordings/{id}/replay/context` `view_profiles`
(each replay view's `label`, `tabs` and `split_bodies`; contract fixture
`replay-context/view-profiles`). The local-station adapter
(`local_station/station/mode_profiles.rs`) serves the same profiles. The file
workspace reads the saved profiles in the replay context.

GroundStation26 detail: `docs/backend/station-modes.md`,
`docs/backend/client-settings.md`, `docs/backend/host-power.md`,
`docs/backend/system-time.md`, `docs/backend/container-accounts.md`.

### 5.10 Proximity lock

| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| GET | `/api/proximity` | → `Status` (also WS `ProximityLock`) | one-shot warnings, Settings → Ground Station → Safety (status, pad, devices) | view_data | C |
| POST | `/api/proximity/report` | device report → `Status` (`reference` is only `"pad"`) | device participation | session | retried next report |
| PUT | `/api/proximity/settings` | settings → `Status` (incl. `exempt_commands`, `auto_pause_fill`) | Settings → Safety | admin per backend | M |
| POST | `/api/proximity/override` | `{minutes, reason, confirm}` → `Status` | Settings → Ground Station → Safety | send_commands | M |
| POST | `/api/proximity/override/end` | `{}` → `Status` | same | send_commands | M |
| POST | `/api/proximity/dismiss` | `{id}` → `Status` | Settings → Safety | admin (backend) | M |
| POST | `/api/proximity/ignore` | `{id, minutes, reason, confirm}` → `Status` (one stuck/crashed device stops counting until it expires) | Settings → Ground Station → Safety | send_commands | M |
| POST | `/api/proximity/ignore/end` | `{id}` → `Status` | same | send_commands | M |

The station decides which commands the lock gates: `Status.blocked_commands`
(refused while `active`), `allowed_commands` (always run: the station's
never-gated safing commands plus `settings.exempt_commands`) and
`gateable_commands` (what an administrator may exempt). The UI holds no
command names for the lock and renders only these lists; the station enforces
them on every command path. The geofence centre is `Status.pad`, the saved pad
station position; while the lock is on and `pad` is absent the station only
warns (`warning`: distance cannot be checked; nothing is refused for
proximity and unknown devices only warn). Devices carry `ignored` (`{by, reason,
expires_ms, remaining_s}`) while an operator ignores them; `counts.ignored`
counts them. Fixtures: `proximity/status-active`, `proximity/ignore`,
`proximity/status-no-pad`.

Detail: [proximity-lock.md](proximity-lock.md).

#### Recovery search

The Map tab's recovery search controls (`recovery_search.rs`,
`recovery_search_view.rs`; GroundStation26 `docs/backend/recovery-search.md`).
They are not a card above the map: the **Recovery search** button (magnifier
icon, in the map's floating button group under Map layers; its accessible name
says "(on)" or "(stopped)", and a dot on the icon shows a running search, red
while this device shares its track) opens the recovery search sheet, a bottom
sheet on a phone and a popover beside the buttons on wider screens, like the
Layers sheet (modal; Escape, the close button or a tap outside close it, and
focus returns to the button). The sheet holds the same controls the card had:
the state, coverage and searchers from the station, Start/Stop search, the swath
width, the predicted landing area, "Share my track for this search…" and "Stop
sharing" (with the same confirmations), "Draw my track on this map only" and
the searched-area legend and clears. It stays mounted while closed, so a request
in flight finishes. While a search runs (or this device shares) a small chip at
the top left of the map reads "Search on · <covered>" ("● Sharing · …" while
sharing); tapping it opens the sheet (`tests/recovery-search-control-browser.mjs`).
The runtime is mounted once in the dashboard. It polls the status every 5 s
while a search exists (every 20 s otherwise) and hands the `overlay` to the map
with `window.setGroundMapOverlays?.("search", [overlay, local track])`. The
shared searched area (`searched_area.rs`, `searched_area_view.rs`) follows
`GET /api/recovery_search/searched_area`, which the station pushes over `/ws`
(polled every 5 s / 20 s from a station that does not), and draws its overlay
as provider `searched_area` with the stable overlay id `searched_area` (the
map's "Searched area" layer).

| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| GET | `/api/recovery_search?device_id=` | → `Status`: `active`, `session_id`, `accepting_uploads`, `settings.swath_width_m`, `target`, `stats` (`percent_covered`, areas, `searchers`, `sharing`, `points`, `distance_m`), `searchers[]`, `overlay` (MapOverlay `search_coverage`), `you` (this device: `sharing`, `opt_in_id`, `max_seq`), `own_user_id`, `can_clear_own`, `can_clear_all`, `primary_link` (on an RRLS: `linked`, `following`, `waiting_fixes`, `waiting_clears`; else null) | panel, runtime | view_data | C |
| POST | `/api/recovery_search/start` | `{}` or `{swath_width_m, target}` → `Status` | panel | send_commands | M |
| POST | `/api/recovery_search/stop` | `{}` → `Status` | panel | send_commands | M |
| PUT | `/api/recovery_search/settings` | `{swath_width_m?, target?: {polygon, source, label} \| null}` → `Status` | panel ("Set swath", "Use predicted landing area", "Remove area") | send_commands | M |
| POST | `/api/recovery_search/opt_in` | `{device_id, device_name, platform, sharing, delete_my_track, swath_width_m?}` → `{session_id, sharing, opt_in_id, max_seq}`; `swath_width_m` is this device's sweep width (Settings > Map), sent with `sharing: true` | "Share my track…", "Stop sharing", the "Share my searched area during recovery" setting, the watch relay | signed-in session | M (an opt-out sent offline is resent); the setting retries at most every 30 s |
| POST | `/api/recovery_search/track` | `{v:1, session_id, opt_in_id, device_id, points:[{seq, t_ms, lat, lon, acc_m}]}` → `{accepted, duplicates, rejected, full, stored_points, max_seq}` | runtime upload | signed-in, opted in | 409 `search_off` / `session_mismatch`, 403 `not_opted_in`: stop sharing and discard the buffer; 400/413: drop that batch; anything else: keep and retry (2 s doubling to 60 s) |
| GET | `/api/recovery_search/searched_area` | → `SearchedArea`: `session_id`, `active`, `cleared_ms`, `cleared_by`, `users[]` (`id`, `username`, `label` "Searched by X", `color`, `devices`, `sharing`, `points`, `area_m2`, `swath_width_m[]`, `first_ms`, `last_ms`), `overlay` (MapOverlay `searched_area`: areas with `label`, `color`, `user`, `last_ms`) | runtime (map layer), panel legend ("Searched by X, N min ago") | view_data | K (keeps the last layer; 404: no layer) |
| DELETE | `/api/recovery_search/tracks?user=<id>` | → `Status` | panel "Clear my searched area…" (own `own_user_id`, `Status.can_clear_own`); the legend's per-user "Clear" (admin, `can_clear_all`); confirmed | signed in: own id; admin: any id | M; 404 `unknown_user`; while disconnected nothing is sent: "Reconnect to clear" |
| DELETE | `/api/recovery_search/tracks` | → `Status` | panel "Clear all…" (confirmed) | admin (`Status.can_clear_all`) | M; while disconnected: "Reconnect to clear" |
| GET | `/api/los_prediction`, `/api/flight_plans`, `/api/flight_plans/{id}` | the landing ellipse polygon for "Use predicted landing area" | panel | view_data | M ("No prediction is available.") |

Privacy (mandatory; compare [proximity-lock.md](proximity-lock.md), where no
location ever leaves the device):

- Sharing is an explicit opt-in on each device, for the current search only.
  A confirmation states what is sent and to whom. A red "● Sharing your
  location track" indicator shows while it is on, and "Stop sharing" ends it
  at once (with an option to delete the uploaded track). A new search needs a
  new opt-in.
- The device records for sharing only while the station's search is running
  **and** the station has accepted this device's opt-in for that session
  (`recovery_search::mode`). It sends only fixes buffered under that opt-in.
  The station refuses anything else and the device discards its buffer when
  refused, when the search's late-upload window closes, or when the user
  stops sharing.
- While it shares, the device keeps recording with the app in the
  background (iOS background location with the blue indicator, Android's
  location foreground service with a "Recovery search" notification), only
  under the same opt-in and running search, and stops when either ends
  ([proximity-lock.md](proximity-lock.md), "Recovery search in the
  background"). Background fixes take the same outbox and upload.
- "Draw my track on this map only" records the device's own track for its
  own map. It is never uploaded.
- The station keeps the tracks only for the session. Everyone who has a
  searched area can clear their own ("Clear my searched area…", all their
  devices); an administrator can clear anyone's (the legend's "Clear") or all
  of it ("Clear all…"). The station decides (`can_clear_own`,
  `can_clear_all`); each clear asks for confirmation first. A clear removes
  what was recorded up to it; positions recorded later stay.
- A clear is a request of its own, captured when the user confirms (never
  the panel's mount-time settings owner, which a reconnect retires), so it
  works right after a reconnect. It is not queued: while the dashboard is not
  connected to the station nothing is sent and the panel says "Reconnect to
  clear"; the button works again once connected. (Track points are different:
  they wait in the outbox, below.)
- Through an RRLS (GroundStation26 `docs/backend/recovery-search.md`,
  "Through an RRLS") everything above works the same; the RRLS forwards to the
  primary and shows the primary's layer. The panel shows `primary_link`
  ("Through the RRLS: …", with how many changes still wait for the primary).
- "Share my searched area during recovery" (Settings > Map, per device, off
  by default, saved as `recovery_search_share_area_v1` with the sweep width,
  10/20/30/50/100 m, default 20 m) is the user's standing opt-in: with it on,
  the device opts in by itself when a search is running
  (`searched_area::auto_opt_in_due`), never while none runs, never without
  granted location (it asks only from the user's own tap on the setting), and
  not again in a search where the user pressed "Stop sharing". Turning it off
  stops sharing at once. With location denied the setting shows as
  unavailable with the reason. A "● Sharing searched area" indicator shows on
  every page while the device shares.
- The searched area is for display only; nothing on the station acts on it.

Offline tolerance: fixes are thinned on the device (one per 5 m of movement
or every 30 s, accuracy at most 100 m), buffered in `recovery_search_outbox_v1`
(at most 20,000 fixes, oldest dropped first, saved every 5 s and after each
upload) and uploaded oldest first in batches of 200. Each fix has a sequence
number that only grows, and the station keeps one fix per device and
sequence number, so a retried or late batch merges once in time order. After
a stop the station still merges fixes recorded before the stop for 30 min.
The watch relay is in [watch-companion.md](watch-companion.md) ("Recovery
search").

### 5.11 Firmware update

| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| GET | `/api/firmware/targets` | → `FirmwareTarget[]` (board, workflow, `ota_stream_port`, ...) | Firmware update tab | send_commands | H |
| POST | `/api/firmware/flash/{board}` | multipart/raw `.seds` artifact with filename; epoch headers → `FirmwareUpdateStatus` | same | send_commands | M |
| GET | `/api/firmware/updates/{id}` | → `FirmwareUpdateStatus` | same (poll) | send_commands | K |
| POST | `/api/firmware/updates/{id}/cancel` | empty → status | same | send_commands | M |

GroundStation26 `docs/frontend/api.md` ("Firmware OTA endpoints") and
`docs/backend/firmware-update-truth.md`.

### 5.12 Media, streams, programme and voice

| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| GET | `/api/live_streams` | → `LiveStreamConfig` ([detail](backend-api.md#get-apilive_streams), [manager](api-examples/live-streams.json) / [viewer](api-examples/live-streams-viewer.json) examples) | Live stream tab, studio, custom dashboard, recorded replay | view_data | H |
| POST | `/api/live_streams/control` | `BroadcastState` → `BroadcastState` ([detail](backend-api.md#post-apilive_streamscontrol)) | studio, rundown, live stream tab | `can_manage_stream` | M |
| POST | `/api/video/streams/{id}/start` | no body → `CameraRunning {id, running: true}` ([fixture](../tests/fixtures/backend-contract/cameras/start.json)); `409` for a `browser-` camera | dashboard camera cards (`custom_dashboard.rs`), `/media` page | `can_manage_stream` | card shows the error |
| POST | `/api/video/streams/{id}/stop` | no body → `CameraRunning {id, running: false}` ([fixture](../tests/fixtures/backend-contract/cameras/stop.json)); disconnects the camera | same | `can_manage_stream` | card shows the error |
| GET | `/api/studio` | → `StudioView`: `revision`, `program_url`, `program_scene_id`, `on_air`, `transition {kind: cut\|fade, duration_ms}`, `take_seq`, `layouts[]`, `scenes[]`, `sources[]`, `presets[]`, `limits` ([fixture](../tests/fixtures/backend-contract/studio/view.json), section 5.12.1) | Stream manager (`stream_switcher.rs`), polled every 2 s | `can_manage_stream` | H (status line) |
| POST | `/api/studio/layouts` | `{revision, layouts}` → `StudioView`; 409 on a stale revision, 400 when a scene still fills a removed layout/slot | Stream manager layout editor | `can_manage_stream` | M (draft kept) |
| GET | `/api/studio/main-stream` | Current `live`, `revision`, `instance_id` and optional `last_change` | Main stream publication status | `can_manage_stream` | H |
| POST | `/api/studio/main-stream` | `{live,expected_instance,expected_revision}` → updated status, or 409 on a stale request | Explicit manager confirmation | `can_manage_stream` | M |
| GET | `/api/studio/main-stream/history` | Newest first, up to 100 entries with `revision`, `live`, `by` and `at_ms`. Optional `before` revision for the next page | Stream history | `can_manage_stream` | H |
| POST | `/api/studio/scenes` | `{revision, scenes}` → `StudioView`; 409 stale, 400 invalid (unknown source, two diagrams, deleting the Program scene) | Stream manager scene editor | `can_manage_stream` | M (draft kept) |
| POST | `/api/studio/take` | `{scene_id, transition}` → `StudioView` ([request](../tests/fixtures/backend-contract/studio/take.request.json)); no revision, always applies; sets `broadcast.layout = "studio"` | Cut / Fade, hotkeys | `can_manage_stream` | M |
| GET | `/api/dashboard_status` | → the programme telemetry snapshot (`stats`, `t_clock`, ...) | Stream manager live thumbnails | view_data | thumbnails show no value |
| GET | `/api/stream-roles` | → `Account[]` ([detail](backend-api.md#get--post-apistream-roles)) | Broadcast studio | stream_admin / admin | M |
| POST | `/api/stream-roles` | `Grant` → any | same | stream_admin / admin | M |
| GET | `/api/video/transcode/hosts` | → `TranscodeHosts` | Broadcast studio | `can_manage_stream` | H |
| POST | `/api/video/transcode/hosts` | `{host_id?}` → any | same | `can_manage_stream` | M |
| GET | `/api/media-assets/recorded-vehicle/state` | → `SceneClock` (`plan`, `replay_position_ms`, `config`, `server_now_ms`, `vehicle_geometry`, `data_source`); the audience page shows `data_source.label` under RECORDED FLIGHT · REPLAY | recorded replay controls, audience recorded scene | `can_manage_stream` (or programme ticket) | M |
| POST | `/api/media-assets/recorded-vehicle/control` | `BroadcastState` → `BroadcastState` | same | `can_manage_stream` | M |
| GET | `/api/voice/ws` | WebSocket, section 4.3 | watch voice relay, watch apps | `voice_transmit` | relay stops |
| GET | `/media` | station page, query `embedded=1` | Cameras tab iframe/webview (`media_tool_tab.rs`) | `can_publish_camera` or `can_manage_stream` | H |
| GET | `/radio` | station page, query `embedded=1`; native also reads its TLS certificate (`native_media.rs`) | Voice tab | `can_join_voice` | H |
| GET | `/api/media-assets/program` | station page (ticketed) | allowed in native webview (`native_navigation.rs`); URL from `/api/live_streams` | ticket | n/a |
| GET | `/api/media-assets/recorded-vehicle` | station page (ticketed) | same | ticket | n/a |
| GET | `/api/media-assets/streams/{id}` | station page (ticketed; `id` ≤ 64 chars `[A-Za-z0-9_-]`) | same | ticket | n/a |
| GET | `/assets/models/gse-site.glb` | glTF model | GSE panel scene (`gse_panel.rs`) | none | scene hidden |
| GET | `/assets/model-viewer.min.js` | script | GSE panel scene | none | scene hidden |

Native webview allow-list only (no request is made by the UI): `/program`,
`/player`, `/studio-audio`, `/recorded-vehicle`. See section 5.15.

Cameras are opt-in. No camera sends video until an operator starts it: not
at station start, not when it is discovered, not when a page or app opens,
and not when someone views it (the relay has no on-demand sources, and a
WHEP offer for an off camera answers `409 Camera off`). After a station
restart every camera is off. `LiveStreamSpec` feeds carry `running` next to
`online` ([fixture](../tests/fixtures/backend-contract/cameras/live-streams.json));
an absent `running` (older station) counts as started. The UI shows a player
only for `running && online`, "Camera starting" for `running && !online`, and
"Camera off" with **Start camera** (stream managers only) for `!running`. A
phone's **Share camera** starts only from its own Start sharing button; that
request is its start, and a stream manager's Stop ends it.
`GET /api/video/streams` (the `/media` page) returns
`[{id, name, live, running}]` including off cameras
([fixture](../tests/fixtures/backend-contract/cameras/streams.json)).

#### 5.12.1 Stream manager: layouts, scenes and sources

Stream managers and administrators can manage a durable OBS Browser Source independently of the signed-in Program and Preview monitors. `GET /api/studio/obs-key` returns `{"key_id":null}` or the active ID. `POST /api/studio/obs-key` with `{}` creates a source. With `{"replace_key_id":"<current ID>"}` it replaces that source. Both return HTTP 201 with `key_id` and a one-time station-relative `program_url`. `DELETE /api/studio/obs-key/{key_id}` revokes the source and returns `{"key_id":null}`. A stale revision returns HTTP 409 with `code` and a displayable `reason`. A status refresh never returns the credential. The app keeps an issued address only for copying from the current panel.

Generic: the UI lists whatever the station sends and draws a source by its
`view`; nothing in the UI names a camera, diagram or scene.

- `Layout {id, name, slots[]}`; `Slot {id, x, y, width, height, z}` in percent
  of a 16:9 frame (`z` 0–9, back to front). Slots are at least 5 % and inside
  the frame; ids are `[A-Za-z0-9_-]` up to 48 characters. Up to 32 layouts of
  1–12 slots.
- `Scene {id, name, layout_id, sources: {slot id: source id}, program_bar}`.
  Up to 24 scenes (hotkeys 1–9 take the first nine). A source fills one slot
  of a scene; a scene shows at most one live diagram.
- `Source {id, kind, view, label, state, transparent, stream_id?, hidden?,
  preview_url?}`. `kind` is `camera`, `telemetry`, `overlay` or `graphic`;
  `state` is `live`, `no_signal`, `stale`, `ready`, or `off` (a camera no
  operator started). Ids: `camera:<stream>`,
  `camera-auto:<n>` (the n-th visible live camera), `diagram:<id>` (the
  station's `/api/diagrams` views, plus `diagram:mode`, the view of the
  station's mode), `telemetry:{stats,plot,tclock,map,model,recorded-replay}`,
  `overlay:{lower-third,tclock-bug,stats-bar}` (transparent),
  `graphic:{title,slate}`. `preview_url` is a ticketed live camera preview.
- `presets[]`: the station's aspect presets (`full`, `pip`, `side_by_side`,
  `grid_2x2`, `lower_third`) as slot lists for the layout editor.
- Preview is local to each operator. The programme page draws a scene with
  `program_url&scene=<id>` (Preview monitor), the programme with
  `&monitor=1` (muted, no controls), and one source with
  `&source=<id>[&transparent=1]` (an OBS browser source). The page's
  `/api/media-assets/program/state` then carries `studio` (the resolved scene:
  `{scene_id, name, program_bar, mode, take_seq, transition, slots[{..., source:
  {id, kind, view, label, transparent, stream_id, off?}}]}`; `off: true` marks
  a stopped camera, which the page draws as "Camera off" and never starts, [fixture](../tests/fixtures/backend-contract/studio/program-scene.json)).
  `scene=` and `source=` require stream-manager access.
- `POST /api/live_streams/control` never changes `broadcast.studio`; it may
  keep `layout: "studio"` only while the Program scene exists.
- Mission Live's trajectory: the programme page adds
  `trajectory_after=<cursor>` (empty at first) to its state poll and then gets
  `trajectory` (null before the station's first launch, in a replay, and for a
  request without the parameter, so monitors never pay for it):
  `{schema: "gs26.program_trajectory", version: 1, cycle, reset, cursor,
  config: {liftoff_altitude_m, stages[{id, label, separates, tracked}],
  events[{id, kind: drogue|main, label, stage_id, deploy_altitude_m}]}, pad:
  {lat, lon, alt_m}|null, points[{t_ms, lat, lon, alt_m, track, velocity_ned?}],
  events[{id, kind, label, stage_id, t_ms, lat, lon, alt_m}], predicted:
  PredictedPath + computed_ms | null}`. `points` are only those after the
  cursor, up to the programme's delayed time; `reset: true` starts the cycle
  over. Event kinds: `liftoff`, `apogee`, the configured recovery kinds,
  `separation`, `landing`. `PredictedPath` is the station's live in-flight
  prediction (`GET /api/live_prediction` `in_flight`, adapted): `{points[{t_ms, lat, lon,
  alt_m, stage_id?}], events[{kind: apogee|drogue|main|landing, t_ms, lat, lon, alt_m, stage_id?}]}`
  ([fixture](../tests/fixtures/backend-contract/program/trajectory.json),
  [two stages](../tests/fixtures/backend-contract/program/trajectory-two-stage.json),
  GroundStation26 `docs/backend/program-trajectory.md`). The page loads its
  renderer from `/assets/three/trajectory-view.js` (with
  `/assets/three/trajectory-path.js`, `three.module.js`, `three.core.js`,
  `terrain.js`, `replay-scene.js`); an older station answers 404 and the
  layout never switches. Rules: [media-and-dashboard.md](media-and-dashboard.md#trajectory).

Detail: [media-and-dashboard.md](media-and-dashboard.md),
[broadcast-studio.md](broadcast-studio.md), GroundStation26
`docs/backend/video-and-models.md`, `docs/backend/audience-studio.md`,
`docs/backend/broadcast-studio.md`, `docs/backend/crew-voice.md`.

### 5.13 Watch companion and watch direct link

The phone side (in `src/`) uses `/api/watch/actions`, `/api/auth/watch-token`,
`/api/account/client-settings/watch`, `/api/map_config`, `/api/antenna/status`,
`/api/los_prediction` (to relay the predicted rocket position) and
`/api/voice/ws`.

While a loss-of-signal prediction is `predicting`, `targets` in
`/api/watch/status` (and in the phone's snapshot) gains
`{"id": "rocket_predicted", "label": "Predicted: no signal", "lat", "lon",
"alt_m", "age_ms": <since the last fix>, "stale": false, "source":
"Prediction", "fallback": false, "predicted": true}`. Every other target
carries `"predicted": false`, except `landing_planned` (`"label": "Planned
landing (prediction)"`, `"source": "Apogee plan"`, `"predicted": true`,
`age_ms` since the plan was applied): the applied apogee plan's predicted
landing, present until the rocket lands and while no loss-of-signal
prediction runs. Watches draw it distinctly and never as the
real rocket ([watch-companion.md](watch-companion.md)). The watches talk to the station directly only in direct
mode, with a watch token issued through the phone.

| Method | Path | Body / response | Used by | Permission | On failure |
| --- | --- | --- | --- | --- | --- |
| POST | `/api/auth/watch-token` | `{device_id, commands[], voice, ...}` → `Grant` `{token, expires_at_ms, ...}` | phone (`watch_companion/mod.rs`) | session | direct link off |
| POST | `/api/auth/watch-token/revoke` | `{device_id}` → any | phone | session | ignored |
| GET | `/api/watch/status` | query `units` (`metric`/`imperial`), `stale_after_s`, `actions` (comma list) → compact status (with `motor`, the motor prediction's numbers, when the station has one; each `actions` entry `{enabled, reason?, active?}`, `active: true` while the control's output is confirmed on/open, which lights the watch tile) | watch direct (`watch/apple/WatchCore/.../Direct.swift`, `watch/wear/core/.../Direct.kt`) | watch token | watch shows phone route or "none" |
| POST | `/api/command` | JSON string command (never with a confirmation id: an action whose policy control carries `confirm` is disabled on the phone's watch states, and the station refuses a direct press of one with its reason) | watch direct | watch token (scoped commands) | accepted / refused / unknown shown |
| GET | `/tiles/{z}/{x}/{y}.jpg` | JPEG | watch compass map (`DirectLink.kt`, `Direct.swift`) | watch token | no background |

Detail: [watch-companion.md, "Direct link"](watch-companion.md#direct-link),
[wire format](watch-companion.md#wire-format-v1), GroundStation26
`docs/backend/watch-direct.md`.

### 5.14 Station pages shipped from this repository

`station_ui/` holds HTML/JS pages the GroundStation26 backend embeds and
serves (see GroundStation26 `docs/backend/browser-asset-preparation.md`).
They are not part of the Dioxus app but call the backend themselves:
`/api/auth/challenge`, `/api/auth/login`, `/api/auth/logout`,
`/api/video/streams`, `/api/video/streams/{id}/whep` (POST),
`/api/video/streams/{id}/whep/{session}` (DELETE),
`/api/video/streams/{id}/name` (POST),
`/api/video/streams/{id}/start` and `/stop` (POST), `/api/video/recordings` (query
`offset`, `limit`), `/api/video/publish` (POST, query `name`),
`/api/stage-models`, `/api/stage-models/{stage}/{name}` (GET/PUT),
`/api/vehicle_visualization`, `/api/live_streams`, `/api/voice/status`,
`/api/voice/ws`, `/api/voice/moderation` (GET/POST, administrators), `/api/voice/stream-deafen` (GET stream managers, POST administrators), `/api/program/commentary/ws`,
`/api/media-assets/program/state` (query `ticket`, `trajectory_after`) and `/api/media-assets/program/audio`
(query `ticket`, `after`), `/assets/three/trajectory-view.js` and the
three.js modules it imports, `/api/media-assets/recorded-vehicle/...`, and
`/tiles/{z}/{x}/{y}.jpg`. A replacement backend that wants the media pages
must serve these as GroundStation26 does.

### 5.15 Discrepancies with the GroundStation26 router

Checked against `.route(...)` registrations in GroundStation26
`backend/src` (including constant paths in `diagrams.rs`, `raw_stream.rs`,
`radio_reject_test.rs`, `watch.rs`, `board_recovery.rs`). Every `/api` route
the UI calls is served, with the methods the UI uses. Remaining differences:

| Item | Frontend | Backend | Impact |
| --- | --- | --- | --- |
| `/program`, `/player`, `/recorded-vehicle` | In the native webview document allow-list (`src/native_navigation.rs`) | Not routed (programme and recorded vehicle moved to `/api/media-assets/program` and `/api/media-assets/recorded-vehicle`; `/studio-audio` and `/radio` are routed) | None; allow-list entries are dead and could be removed |
| `GET /tiles` (no tile path) | Connection-test probe | Only `/tiles/{z}/{x}/{y}` is routed, so the probe gets 404 | None; 404 is accepted as reachable |
| `GET /api/gps` | Only the native connection test | Served | Route kept only for the probe |
| `docs/backend-api.md` | Still lists `POST /api/calibration/capture_zero`, `capture_span` and `refit` as recommended | Served | The UI no longer calls them; treat that doc as partly stale for those rows |

Backend routes the UI does not call (not discrepancies, listed so another team
knows they are optional for this UI): `/api/alert_conditions`,
`/api/alerts/history/clears`, `/api/fc_estimator`, `/api/flight_maxima`,
`/api/mission_phase`, `/api/network_diagnostics`,
`/api/calibration/capture_zero`, `/api/calibration/capture_span`,
`/api/calibration/refit`, `/api/calibration/chamber_pt`,
`/api/loadcell_calibration/*`, `/api/firmware/updates`, `/api/sd_download/fc`,
`/api/proximity/audit`, `/api/recordings/{id}/manifest`,
`DELETE /api/recordings/{id}`, `/api/gse/cold-flow/cancel`,
`/api/fire_archive/import`, `/api/apogee_planner/sim_environment`,
`/api/model_learning` and `/api/model_learning/*` (learned model versions and
flight records: station docs/model-learning.md),
`/api/media-assets/recorded-vehicle/trajectory`, `/valvestate`, `/version`.

---

### 5.16 Simulator provider and FlightForge

The Simulator archive list reads the existing `GET /api/sim/runs`. A successful response with `{"runs":[]}` identifies an empty archive. The reader shows the station’s refusal for a failed request and an unreadable-list message for a successful document without a `runs` array.

The dashboard reads `GET /api/station/simulator` for a viewer on the current station. A response with `provider: "flightforge"` selects FlightForge in the sidebar and tab picker. A `label` other than `Simulator` (at most 60 characters) names the one Simulator entry in the sidebar, tab picker and pane titles, e.g. `FlightForge` when the station's Simulator runs fly FlightForge's motor model; a `title` other than `Simulator` heads the Simulator page (e.g. `Simulator · FlightForge`). Absent or `Simulator`, both keep the translated name. The model and the reason the station runs its fallback (only when an installed provider cannot be used; null otherwise) come from the catalog's `model` on the Simulator page. The station advertises `worker_rpc` when it serves the FlightForge pages. The current package returns `provider: "station"` and uses Simulator, including when `capabilities` contains `predict_burn` and `motor_provider.provider` is `flightforge`. That nested field identifies the prediction provider. An older station’s HTTP 404 or HTML shell also selects the built-in Simulator. A missing, refused or unrecognized response leaves the entry named Simulator and displays its lookup status on selection. A saved tab or URL cannot open an absent FlightForge page. Station Weather and simulator settings check the public declaration when opened.

The built-in Simulator distinguishes a missing catalog, an access refusal, an unreadable reply and a station outage. Failed status reads replace the loading message. A long station reason opens in the explanation dialog.

The standalone FlightForge preview uses invented replies. Its proposed station-facing transport is pending. The UI makes no FlightForge requests on stations without an adapter. The station owns the worker handshake, filters every request by the current session and forwards numbered progress events while the page is open. A worker pipe or a worker URL must never be given to a browser. The existing Simulator has a separate API.

The standalone preview uses the dashboard’s location picker and saved-site display. Saving a named location uses the preview’s own guest storage. Station GPS, the current pad and cached map imagery are unavailable in this example.

| Session grant | Data used by the page |
|---|---|
| `view_data` | The public description and public saved results |
| `run_simulations` | The worker's input catalog and field limits, validation, submission and job progress |
| `simulator_settings` | FlightForge settings |

When the station provides only absolute pressure, the page shows gauge pressure as unavailable and the absolute reading below it.

The UI reads the optional `permissions.run_simulations` flag. An absent flag gives no access to private inputs. The page uses the live station grants even for administrators. A restored session waits for a fresh station response. A refusal includes a reason for display. Only the station can authorize the request.

Runs reads the queue and saved runs with `runs.list`. Selecting or comparing saved runs reads their public figures and series. File export and private input differences need additional station support. The settings page sends only changed values with the revision it read. On a refusal the current draft stays visible with the station's reason.

## 6. Generic-UI rules

Goal: the UI stays generic and pulls vehicle data from the backend. A backend
for another vehicle should only need to supply different data on these routes.

### 6.1 Backend-configured today

| What | Source |
| --- | --- |
| Tabs, tab order, tab labels, app name, dashboard title, theme and theme presets | `/api/layout`: `main_tabs`, `branding.{app_name, dashboard_title, tab_labels}`, `theme` |
| Which offered tabs are shown and in what order | Not backend data: a per-viewer choice in Settings → Layout. Every offered tab starts on; `main_tabs` still decides which tabs exist |
| Data tab: tabs, subtabs, channels (`data_type`, `sender_id`, index), labels, units, formatters, chart grouping, sender split; a subtab's live ingest status card (`live_ingest_status`: the board, `HTFP`); display filters (one per source, applied to the Data tab and dashboard cards; a device choice per group wins: [backend-api.md](backend-api.md) "Data display filters") | `/api/layout` `data_tab` (`display_filter`, `default_display_filter`) |
| Connection/network tabs, board labels | `/api/layout` `connection_tab`, `network_tab`; `/api/boards` `board_label`; `/api/network_topology` |
| Actions: buttons, commands, labels, groups, colours | `/api/layout` `actions_tab`; enable/blink/reason from `/api/action_policy` |
| State tab content, flight-phase naming version | `/api/layout` `state_tab`, `flight_phase_version`, `test_fire_mode` |
| Battery sources and estimator thresholds | `/api/layout` `battery.{sources, estimator}` |
| Calibration channels, fit modes, labels, and the board each sensor is read from | `/api/calibration_config` (`sensors[].sender_id`; without it a load cell is read from `DAQ`, any other sensor from any sender) |
| GPS fix data types and the latitude/longitude/altitude indices (map, vehicle view, replay track and terrain, watch rocket target) | `/api/layout` `gps` (without it `GPS_NAV`, `GPS_DATA`, `GPS`, `ROCKET_GPS` at 0/1/2; a `GPS_NAV` row reporting no fix, `values[9]` 0, is not a position, nor a 2D fix, 2, an altitude) |
| The rocket's attitude and heading (map glyphs, watch rocket arrow) | the derived `VEHICLE_ATTITUDE` telemetry rows ("Vehicle attitude" below); without any, the GPS course |
| Watch item telemetry channels | `/api/layout` `watch_items` by item id (an item not listed keeps its built-in channels); GroundStation26 `/api/watch/status` reads the same list |
| Reading status labels ("No sensor") and the status channel behind them | `/api/layout` `channel_statuses` (none built in: without it every reading shows its number) |
| Lock-screen live status readings (iOS Live Activity, Android ongoing notification): labels, units, decimals, channels | `/api/layout` `live_summary` (no built-in list: without it the status shows state, T-clock and abort only); contract fixture `layout/live-summary` |
| Names of controls that are not layout buttons (the HITL interlock toggles) | `/api/layout` `actions_tab.controls[].label` (built-in text without it) |
| Fill-target fluids edited and their names | `/api/layout` `actions_tab.fill_target_fluids` (ids are `/api/fill_targets` keys; without it nitrogen and nitrous) |
| Board recovery board set, order and reset-all phrase | `/api/board-recovery/status` `boards[].id` (the built-in seven only while it lists none) |
| Vehicle model, stages, ground systems, animations, telemetry bindings | `/api/vehicle_visualization` |
| Vehicle geometry | `GET /api/vehicle/geometry`, generated by the station from its OpenRocket design; see GroundStation26 `docs/vehicle-geometry.md` |
| System overview diagrams (topology, nodes, bindings) | `/api/diagrams`, re-read when `/api/definitions/version` `diagrams` changes |
| Map centre, zoom limits, titles, tiles | `/api/map_config`, `/tiles/...` |
| Station modes and labels, simulation pairing; per-mode Actions sections, ground-test presentation and settings, HITL interlocks, switch notes | `/api/station-modes` (`modes[].profile`), `/api/station_mode` (`mode_profile`) |
| Saved-data replay view names and tabs | `/api/recordings/{id}/replay/context` `view_profiles` |
| About safety build name | `/api/safety/about` `build_label` |
| Fill targets, GSE sequence parameters | `/api/fill_targets`, `/api/gse/config`, `/api/gse/status` |
| Fill mass limit notice: its texts, switch and reopen labels, routes, permissions, availability and confirmations | `/api/gse/status` `fill_mass_limit` |
| Which Ground Station settings each account may change (each setting's required permission and the account's answer) | `/api/station/settings/access`; contract fixtures `settings-access/*` |
| Equipment values set ahead of time (regulator set pressures, N2 bottle pressure): ids, labels, sections, cards, units, ranges, defaults (today N2 regulator 1000 psi, N2O regulator 750 psi, N2 bottle 2200 psi), help and who may edit; which set points are above their regulator and the warning text | `/api/station/parameters` (the UI has no list of its own: a parameter the station adds appears in Settings → Ground Station without a UI change); contract fixtures `station-parameters/*` |
| Camera angles, broadcast stats, programme | `/api/live_streams` |
| Stream manager layouts, scenes, sources (cameras, diagrams, telemetry views, overlays, graphics), aspect presets | `/api/studio` |
| Watch actions | `/api/watch/actions` |
| Safety text, checklists | `/api/safety/about`, `/api/checklists` |
| Firmware targets | `/api/firmware/targets` |
| Raw stream catalog | `/api/stream/raw/catalog` |
| Translations | `/api/i18n/catalog`, `/api/i18n/translate` |
| Station identity and role | `/api/auth/session` `station_name`, `station_role` |
| Extra hardware a station pairs with (kinds, labels, what each credential may do, where the code is entered) | `/api/pairing/device-kinds` (the UI has no list of its own; GroundStation26 `docs/integration/device-pairing.md`); contract fixtures `pairing/*` |

### 6.2 Hard-coded in the frontend (by design)

- The wire contract itself: message `ty` names, DTO field names, the
  `{"cmd":...}` command frame, permission flag names.
- Network flight states (`mission_phase::NETWORK_STATES`: `Startup`, `Idle`,
  `Fill`, `Armed`, `Launch`, `Landed`, `Aborted`, `InFlight`) and the mapping
  of retired detailed names. These are part of the SEDSnet contract; another
  vehicle reporting different states falls back to `Idle`.
- `Abort` is always shown when permitted (safety rule), and never greyed out
  or disabled: it is red with its ring and bloom and takes every press in
  every state. Without epoch fencing the policy never holds a manual ABORT
  back: a press is sent also with `controls[Abort].enabled: false` or
  `software_buttons_enabled: false`, and the station decides again
  (`abort_press::abort_sendable`: permission only; there is always a route).
  With epoch fencing on it does not either: every policy the app stores
  keeps the Abort control enabled (`set_action_policy`), so the emergency
  classification of `CommandOwner::capture` holds. The red button shows a
  line only for what capture would still refuse
  (`command_owner::capture_refusal`, its checks without capturing), such as
  a lost policy lease or a missing control origin. When the `/ws` socket does
  not take a press (not connected, still connecting, or closed; not on an
  RRLS, which forwards it), the press goes once over `POST /api/command`
  with the same session (Rylan, 2026-12-30), and a line beside the label
  says "No live link: one try over HTTP".
  ABORT only. One request per press, no retry or timer, and never both
  routes for one press; the button shows the station's answer (accepted,
  refused, not confirmed) or "ABORT not sent" when no connection could be
  made, and never that a board has it. An RRLS `CommandProxyStatus` reply
  reads as a forwarded ABORT; a local station's answer as "ABORT not sent";
  an answer that comes after a newer ABORT press is only logged
  (`actions/abort_press_http_tests.rs`,
  `station_policy_transport_tests/abort_http_headers.rs`,
  `tests/abort-always-red-browser.mjs`, `tests/abort-http-outcomes-browser.mjs`).
- Units conversion helpers and number formatting.
- Hardware-specific feature panels (GSE sequences, DAQ DAC, load-cell input
  selector, MCP3564R reference, igniter sense, plumbing drive, auto vent)
  appear only when their routes or data exist, but their wording and channel
  names are SEDS-specific (section 7).

Rule for new UI work: read names, labels, units, limits and channel lists from
an existing route; if none exists, add an optional field to the nearest
backend document (with `#[serde(default)]` on the UI side) and keep the
current value only as the fallback.

---

## 7. Hard-coding audit

Findings from a source search for board ids, data-type names, command names,
thresholds, geometry, diagram contents, branding, coordinates and hosts (test
modules excluded). Severity: **Blocks** = another vehicle gets wrong or missing
behaviour; **Partial** = a feature degrades for another vehicle; **Cosmetic** =
wording or sample data only; **Resolved** = fixed, the row says how.
**Small-safe** marks fixes that use data the backend already sends, with a
fallback to the current value.

### 7.1 Board ids and names

| # | Location | Hard-coded | Backend already supplies? | Severity | Recommended fix |
| --- | --- | --- | --- | --- | --- |
| B1 | `src/telemetry_dashboard/boards/board_recovery_model.rs` (`BOARD_IDS`, `canonical_targets`, `Status::board_ids`), `board_recovery_panel.rs`, `board_readback_display.rs` | Board set `RF FC PB AB VB GB DAQ`; targets outside this set were refused; reset phrase built from it | **Yes**: `/api/board-recovery/status` `boards[].id` (ordered) | Resolved | **Fixed**: `Status::board_ids()` is the station's `boards[].id` in its order (the constant only while it lists none); reset-all readiness, target order checks, the legacy `RESET STARTUP …` phrase, operation labels, the readback cache and the board rows follow it. Per-board recovery labels stay B2 |
| B2 | `src/telemetry_dashboard/boards/board_recovery_model.rs:3-18` | Recovery button labels per board (`AB`/`VB` "Recover to Idle", `FC` "Recover to Startup", others "Reset metadata") | No | Partial (other boards get no label) | New field `boards[].recovery_label` / `recovery_description` in `/api/board-recovery/status` |
| B3 | `src/telemetry_dashboard/boards/board_recovery_panel/prepare.rs:314`; `src/telemetry_dashboard/boards/board_recovery_panel.rs`; `src/telemetry_dashboard/boards/board_recovery_panel/board_views.rs:208` | `FC` startup warning; `RF FC PB` = "AV bay" boards whose queries pause | No | Partial | New field `boards[].group` (e.g. `"av_bay"`) and `boards[].startup_warning` |
| B4 | `src/telemetry_dashboard/sequence/sequence_progress_model/display.rs` (`output_source`) | Sequence output index → board/channel (`VB` 1,2,4; `AB` 2,4) | Partial: `/api/gse/status` carries outputs | Blocks for GSE sequence readback on another vehicle | New `outputs[].{board, channel}` in `/api/gse/status` |
| B5 | `src/telemetry_dashboard/boards/igniter_sense_panel.rs:80-82` | Igniter sense read from sender `AB` | No | Partial | Read `sender_id` from the layout channel or add `igniter_sense.sender_id` to `/api/igt` |
| B6 | `src/telemetry_dashboard/actions/plumbing_drive.rs:258-260` | Board query `{"board":"AB"}` after a plumbing query | No (`/api/actuator/plumbing/status` has no board field) | Partial | Add `board` to `/api/actuator/plumbing/status` and use it |
| B7 | `src/telemetry_dashboard/network/network_health.rs:56`, `:671` | `DAQ` is the only node with storage actions/diagnostics | Partial: topology nodes carry diagnostics | Partial | Advertise storage actions per node in `/api/network_topology` (e.g. `nodes[].actions[]`) |
| B8 | `src/telemetry_dashboard/calibration/calibration_tab.rs` (`CalibrationSensorSpec::reading_sender`), `telemetry_runtime.rs` (`fresh_calibration_value`/`_reading`) | Calibration readings taken only from sender `DAQ` | **Yes** (new): `/api/calibration_config` `sensors[].sender_id` | Resolved | **Fixed**: Live Raw, captures and the ADC temperature are read from the sensor's `sender_id` (fresh rows only, 2 s); without it a load cell is read from `DAQ` and any other sensor from any sender, as before. GroundStation26 names `DAQ` for `KG1000`/`KG50` |
| B9 | `src/telemetry_dashboard/boards/sd_board_download.rs:312` | Initial board selection `DAQ` | **Yes**: `/api/sd_download` `boards[]` | Resolved | **Fixed**: once the status lists `boards`, a selection the station does not offer moves to `boards[0]` (`board_selection`); `DAQ` is shown only until the list arrives |
| B10 | `src/telemetry_dashboard/replay/saved_replay.rs:31` | Rocket senders `FC RF PB FC_SD` for the "rocket"/"stand" replay tabs | No | Partial (replay tabs mis-sorted) | New `replay/context` field `rocket_senders[]` or reuse `/api/boards` with a `location` field |
| B11 | `src/telemetry_dashboard/flight/vehicle_tab.rs:568` | GPS sender fallback `FC` | Partial: replay `source_sender_id` | Partial | Fall back to the vehicle-visualization GPS binding (see D3) |

### 7.2 Data types and channels

The Data and connection-history charts display time relative to their sample window end. Connection gap captions reuse the intervals already detected by the chart. Chart navigation requires no station permission beyond the existing read access.

| # | Location | Hard-coded | Backend already supplies? | Severity | Recommended fix |
| --- | --- | --- | --- | --- | --- |
| D1 | `src/telemetry_dashboard/calibration/calibration_tab/drafts.rs:126-128`; `src/telemetry_dashboard/calibration/calibration_tab.rs:1508`; `calibration_capture.rs:114-116` | Load-cell behaviour (mV units, input selector, thermal zero) only for `KG1000`/`KG50` | Partial: `sensors[].formatter`, `raw_label` | Partial | New `sensors[].kind` (`"load_cell"`) and `sensors[].raw_unit` in `/api/calibration_config` |
| D2 | `src/telemetry_dashboard/data/data_tab.rs:248-260` | Fill-source ids `kg50`/`kg1000_absolute` mapped to `KG50`/`KG1000` subtabs | Partial: `/api/fill_targets` `fill_source` | Partial | Add `fill_sources:[{id, data_type, label}]` to `/api/fill_targets` |
| D3 | `src/telemetry_dashboard/flight/vehicle_bindings.rs`; used by `dashboard_component.rs` (`row_to_gps*`), `vehicle_replay.rs`, `vehicle_tab.rs`, `replay_terrain.rs`, `watch_companion/publisher.rs` | GPS data types `GPS_NAV`, `GPS_DATA`, `GPS`, `ROCKET_GPS` (lat=0, lon=1, alt=2) | **Yes** (new): `/api/layout` `gps` | Resolved | **Fixed**: the layout's `gps.{data_types, lat_index, lon_index, alt_index}`; the built-in types and indices only without it. The local station's own computations (`local_station/maxima.rs`, `station.rs` flight phases, review exports) mirror GroundStation26's and keep its names; `igt.rs` decodes the station's `SIM_SAMPLE` suffixes |
| D4 | `src/telemetry_dashboard/data/data_groups.rs` | Data-type families (Fill, Power, Flight) by name | No | Cosmetic (grouping only) | Optional `family` per channel in `/api/layout` `data_tab` |
| D5 | `src/telemetry_dashboard/replay/saved_replay.rs:317-333` | Replay tab filters by name fragments (`LOADCELL`, `KG1000`, `PRESSURE`, `VALVE`, ...) | No | Partial | Return `tab` per series in `/api/recordings/{id}/replay/context` |
| D6 | `src/telemetry_dashboard/data/custom_dashboard.rs` (`defaults()`), `layout_defaults` | Personal dashboard default cards: `LOADCELL_50_WEIGHT_KG`, `LOADCELL_WEIGHT_KG`, `COMBUSTION_CHAMBER_PRESSURE`, `OX_TANK_PRESSURE`, battery cards, valve cards | **Yes**: `/api/layout` `data_tab` channels, labels, units | Resolved | **Fixed**: defaults keep only cards whose data type the layout's `data_tab` names, with `VALVE_STATE` labels from its channel names and units from formatter suffixes; a layout sharing none of the built-in types gets one card per data-tab tab. An untouched built-in dashboard adopts them when the layout arrives, and Restore defaults uses them. With no data tab the built-in list remains |
| D7 | `src/telemetry_dashboard/watch_companion/registry.rs` (`telemetry_channels`), `snapshot.rs`, `publisher.rs` | Watch items bound to `ASCENT_STATE`, `GPS_*`, `OX_TANK_PRESSURE`, `COMBUSTION_CHAMBER_PRESSURE`, `LOADCELL_WEIGHT_KG`, `LOADCELL_FILL_PERCENT`, `BATTERY_VOLTAGE`@`PB` | **Yes** (new): `/api/layout` `watch_items` | Resolved | **Fixed**: an item listed in `watch_items` reads its channels (`data_type`, `sender_id?`, `index`); others keep the built-in ones. The item set, labels, units and pages stay in the registry (the watch apps render them by id). GroundStation26 `/api/watch/status` applies the same list |
| D8 | `src/telemetry_dashboard/flight/vehicle_tab/replay_files.rs:8` (`saved_valve_mappings`) | `VALVE_STATE` index → label for portable replay files (Pilot, Normally-open, Dump, Igniter, Nitrogen, Nitrous, Plumbing) | **Yes**: the layout's `VALVE_STATE` blocks (`valves`/`items`, `valve_labels`) | Resolved | **Fixed**: when the layout has a `VALVE_STATE` block, `valve_mappings` carry exactly the valves it names (any index below 128), the table only filling missing labels; with no block the table is the mapping |
| D9 | `src/telemetry_dashboard/types.rs:8-13` | Legacy rename `FUEL_TANK_PRESSURE` → `OX_TANK_PRESSURE` on ingress | n/a (mirrors backend) | Cosmetic | Keep; vehicle-neutral in effect (no-op for other names) |
| D10 | `src/telemetry_dashboard/flight/flight_review_view.rs:610-611` | Thrust chart series labelled `KG1000`/`KG50` | Partial: series come from `/api/flight_review/...` fields `kg1000_kg`, `kg50_kg` | Cosmetic | Add `series[].label` to the review response |
| D11 | `src/telemetry_dashboard/firmware/firmware_sim_panel.rs:349` | Simulator faults `kg50_bypass`/`kg1000_bypass`; bottle labels | No | Cosmetic (simulator only) | Let `/api/firmware-sim` list available faults and inputs |

### 7.3 Commands, states and procedures

| # | Location | Hard-coded | Backend already supplies? | Severity | Recommended fix |
| --- | --- | --- | --- | --- | --- |
| C1 | `src/telemetry_dashboard/actions/actions_tab/supply.rs:5-20` (`ensure_sequence_actions`) | Adds `ValveSelfTest`, `NitrogenTest`, `StartFill`, `PauseFill`, `CancelFill`, `Turbocharge` buttons if the layout lacks them | **Yes**: `/api/layout` `actions_tab` and `/api/action_policy` | Resolved | **Fixed**: a missing sequence button is added only when `/api/action_policy` `controls[]` lists its command |
| C2 | `src/telemetry_dashboard/actions/actions_tab.rs`, `src/auth.rs` | `Nitrogen`/`Nitrous` toggles send `NitrogenClose`/`NitrousClose`; permission alias | Partial (new): `/api/action_policy` `command_flags[].permission_alias` | Partial | **Fixed in part**: the permission alias is read as the `permission_alias` flag (`auth/permissions.rs`; the built-in copy for known commands, the station's declaration advisory). Left: the toggles' close command; optional `close_cmd` per action in `/api/layout` `actions_tab` |
| C3 | `src/auth/session_types.rs:77-81`; `src/auth/permissions.rs:133` | Local-only commands on RRLS: `ResetTClock`, `RadioModemCheck` | Partial: `/api/rrls/control` `takeover_commands` | Partial | Add `local_commands[]` to `/api/rrls/control` |
| C4 | `src/telemetry_dashboard/dashboard_messages.rs` (`constrain_launch_policy`) | Board abort disables `Launch`, `GroundStationLaunch`, `AdvanceFlightState`, `RewindFlightState` | **Yes** (new): `/api/action_policy` `command_flags[].blocked_by_board_abort` and `phase_step` | Resolved | **Fixed**: the controls whose flags say `blocked_by_board_abort`, except `phase_step` ones under `local_phase_controls` (built-in copy for known commands; a declaration may add the block only to a command the app does not know). The reason text ("Launch disabled: …") stays the app's |
| C11 | `src/auth/permissions.rs`, `clock.rs` (`action_policy_control_enabled`), `actions/command_owner.rs` | ABORT by name: sent by an RRLS without the primary proxy, enabled when the policy omits it, legacy emergency authority | **Yes** (new): `command_flags[].bypass_proxy`, `emergency` | Resolved | **Fixed**: read as the `emergency` and `bypass_proxy` flags, always the built-in copy (the declaration is advisory), so ABORT is never locked out and no other command gains its powers |
| C12 | `src/telemetry_dashboard/transport/dashboard_history.rs` | Launch capture window 30 s in a test fire, 10 min otherwise | **Yes** (new): `/api/layout` `launch_capture_window_ms` | Resolved | **Fixed**: the transport takes a window; the layout's value, else the same values from `test_fire_mode` (`LayoutConfig::launch_capture_window_ms`) |
| C5 | `src/telemetry_dashboard/boards/board_abort_readiness.rs` (`HITL_INTERLOCKS`, `interlock_label`) | Interlock labels (`TogglePlumbingDelayInterlock` "Retraction minimum time", ...) | **Yes** (new): `/api/layout` `actions_tab.controls[].label` | Resolved | **Fixed**: the label is the layout's `controls[]` entry for the command, the built-in text without one (GroundStation26 names them in its HITL layout, the only mode whose build has these commands). The four commands and their order stay, since the order indexes the primary's mode configuration settings |
| C6 | `src/telemetry_dashboard/watch_companion/actions.rs` | Launch/pyro command deny list | Yes: GS filters the watch catalog; `watch_safe` flag | Cosmetic (defence in depth) | Keep; document as safety rule |
| C7 | `src/telemetry_dashboard/sequence/sequence_indicator.rs:36-63`, `sequence_progress_model.rs:30-50` | Sequence kinds and phase names (`NitrogenTest`, `Turbocharge`, `raising`, `settling`, ...) | Partial: `/api/gse/status` | Partial | Return `sequences[].{kind, label, phases[]}` in `/api/gse/status` |
| C8 | `src/telemetry_dashboard/media/stream_rundown.rs:20-41`, `mission_phase.rs:78-110` | Detailed phase list (`PreFill`, `NitrogenFill`, `NitrousFill`, ...) for rundown profiles | Partial: `/api/layout` `flight_phase_version` | Partial | Add `phases[]` to `/api/live_streams` broadcast config |
| C9 | `src/telemetry_dashboard/checklists.rs:314-317` | Auto-complete triggers `valve_self_test`, `nitrogen_test`, `fill_target` | No | Partial | Add `complete_on_options[]` to `GET /api/checklists` |
| C10 | `src/telemetry_dashboard/page_layout/layout.rs` (`SummaryItem::fill_target_fluid`), `actions_tab.rs` (`fill_target_editors`), `dashboard_messages.rs` (`FillTargetsConfig::fluid`) | `FillTargetFluid` enum `nitrogen`/`nitrous` (unknown fluid failed to decode) | **Yes** (new): `/api/layout` `actions_tab.fill_target_fluids` | Partial (was Blocks) | **Fixed in part**: `fill_target_fluid` is any string, so a layout naming another propellant decodes; the fill-target editors are the layout's `fill_target_fluids` in its order and with its names. Left: the `/api/fill_targets` document and the GSE fill sequence carry exactly `nitrogen` and `nitrous` (GroundStation26 `FillTargetsConfig`), so another fluid id gets no editor until the station's fill targets become a keyed list |

### 7.4 Thresholds, geometry and wording

| # | Location | Hard-coded | Backend already supplies? | Severity | Recommended fix |
| --- | --- | --- | --- | --- | --- |
| T1 | `src/telemetry_dashboard/actions/gse_config_compatibility.rs:24-27` | Supercharge deadband must be 8-16 psi (client validation) | No | Partial | Add `turbocharge_pressure_deadband_psi_range:[min,max]` to `/api/gse/config` |
| T2 | `src/telemetry_dashboard/flight/apogee_planner/types.rs:36-71` | Planner defaults `tank_volume_l: 12.0`, `meop_psi: 750`, `min_fill_kg: 3.0`, `min_ullage_frac: 0.15` used when fields were missing (current ox tank is 15.854 L) | Yes: `/api/apogee_planner` settings | Resolved | **Fixed**: an omitted value is `None`, the field reads "not set", and saving leaves it out so the station keeps its own |
| T3 | `src/telemetry_dashboard/data/custom_dashboard.rs` (`layout_defaults`) | Battery card max 16.8 V | **Yes**: `/api/layout` `battery.sources` | Resolved | **Fixed**: a `BATTERY_VOLTAGE` card's max is the `full_voltage` of the source with the same `sender_id` (and `input_data_type`); 16.8 V only without a matching source |
| T4 | `src/telemetry_dashboard/actions/gse_panel.rs:91-93` (`gse_model_path`) | GSE scene model `/assets/models/gse-site.glb` | **Yes**: `/api/vehicle_visualization` `ground_model_url` | Resolved | **Fixed**: uses `ground_model_url` (resolved like the vehicle model), the stock model only when it is empty or the route fails |
| T5 | `src/telemetry_dashboard/actions/auto_vent_notice.rs:48-59` | "Valve Board opens Vent and Dump and closes Pilot" | No | Cosmetic | Text from the backend notice or `/api/safety/about` |
| T6 | `src/telemetry_dashboard/settings/station_settings.rs:104-116` | Settings section "Loadcells" (DAQ input, MCP3564R VREF) always present | Partial: features answer 404 when absent | Cosmetic | Hide the section when `/api/calibration/kg50_input` and VREF are unavailable |
| T7 | `src/telemetry_dashboard/settings/paired_settings.rs` | Paired-setting summaries for `Nitrous`/`Nitrogen` targets and `fill_source` names | No | Cosmetic | Add `label`/`summary` per document in `/api/mission-settings` |
| T8 | `src/telemetry_dashboard/firmware/firmware_update_tab.rs:409`, `:444` | ".seds firmware artifact", "SEDSnet stream" wording | Partial: `/api/firmware/targets` `workflow` | Cosmetic | Add `artifact_extension`/`description` to firmware targets |

### 7.5 Branding, hosts and coordinates

| # | Location | Hard-coded | Backend already supplies? | Severity | Recommended fix |
| --- | --- | --- | --- | --- | --- |
| N1 | `src/app.rs:6`, `src/main.rs:234`, `Dioxus.toml:3`, `:13` | App name `UBSEDS GS` (window title, connect/login headings via `auth::station_app_name`) | Partial: `/api/layout` `branding.app_name` (after sign-in) | Cosmetic | Keep as build-time name; use `branding.app_name` once the layout is cached |
| N2 | `src/auth.rs` (`station_name()`) | Returned `"GroundStation"` / `"RRLS"` | **Yes**: `/api/auth/session` `station_name` | Cosmetic | **Done**: uses `station_name` from the session when non-empty, the role default otherwise |
| N3 | `src/telemetry_dashboard/dashboard_component.rs` (`navigation_title`) | Navigation title fallback `"GroundStation"` | **Yes**: `/api/auth/session` `station_name` | Resolved | **Fixed**: `branding.app_name`, else `station_name`, else the role default |
| N4 | `src/telemetry_dashboard/dashboard_connection.rs`; `command_owner.rs:187`; `dashboard_transport.rs:222`, `:357`; similar in `recording_download.rs`, `station_settings_request.rs`, `firmware_update_tab.rs`, `sd_board_download.rs`, `station_mode_transport.rs`, `plumbing_drive.rs`, `gse_config_compatibility.rs`, `auth.rs:988` | Default base `http://localhost:3000` when no address is saved | n/a | Cosmetic | Keep; centralise in one constant |
| N5 | `src/telemetry_dashboard/connection_state.rs` (`map_tiles_url`) | Native tile proxy hosts `gs26.localhost`, `gs26.local`, `gs26://local` | n/a (local proxy, not a station host) | Cosmetic | Keep |
| N6 | `src/telemetry_dashboard/local_station/demo.rs` | Demo scenario data (boards, data types, valve names, battery levels) | n/a | Cosmetic | **Done**: the offline workspace no longer names any of these; the demo supplies them as a layout and samples in the station's own shapes ([section 11](#11-demo-mode-a-local-reference-station)), so it can be replaced by another vehicle's data without touching the pages |
| N7 | `src/telemetry_dashboard/dashboard_settings/translation.rs:64-139` | Built-in Spanish strings for SEDS-specific phrases | Partial: `/api/i18n/catalog` | Cosmetic | Move to the backend catalog |

No hard-coded station IP addresses or launch-site coordinates were found in
production code; coordinates and hosts in `src/` appear only in tests,
placeholders (`layout_settings_tab.rs:1211`) and log-redaction examples.

Small-safe fixes done: C1, D6, T4, N3, B9, D8, T2, T3 (with N2 and N6
earlier). With new optional backend fields: B8 (`sensors[].sender_id`), C5
(`actions_tab.controls`), D3 (`gps`), D7 (`watch_items`), `live_summary` (new, no built-in fallback), C10 in part
(`actions_tab.fill_target_fluids`); B1 uses the existing recovery
`boards[].id`. The layout fields are read by `vehicle_bindings.rs` whenever a
layout is applied, so they add no request; the demo layout names them
(section 11) and replay files carry the station's layout. Each falls back to
the built-in SEDS value, and the SEDS layouts name exactly those values
(`vehicle_bindings::tests::the_seds_layout_names_the_built_in_values`).

---

## 8. Contract checks

- [backend-contract-tests.md](backend-contract-tests.md): GroundStation26
  writes real replies and WebSocket frames to
  `backend/tests/contract-fixtures/`; this repository keeps a copy in
  `tests/fixtures/backend-contract/` and decodes each with the UI's serde
  types (`src/backend_contract.rs`, `backend_contract_tests.rs`).
  `scripts/check_backend_contract_fixtures.py` compares or refreshes the copy.
- `tests/test_backend_contract_docs.py` scans the production Rust sources
  (`src/`, skipping `#[cfg(test)]` modules and `*_tests.rs`) for string
  literals naming a station route and fails when one does not match a
  backticked path in this file. It strips the scheme/host/`{base}` prefix and
  the query string and treats any `{...}` segment (including `{}`) as one
  wildcard. Run it with `python3 -m unittest tests.test_backend_contract_docs`.
  Routes built only from constants (`format!("{LIST_PATH}/...")`) are not
  seen by the scan; keep their rows by hand.
- `src/telemetry_dashboard/local_station/tests.rs` decodes every route and
  frame the local station serves with the live dashboard's own types
  (section 11), opens the backend's replay-export and bundle fixtures in every
  mode with no station or cache (section 10), and `exports` tests compare
  each offline export with the station's export byte for byte.
- When adding a route to the UI: add a row to the relevant table and to the
  appendix, link the schema (or give a concise one here), and ask the backend
  to add a contract fixture.

---

## 9. Related documents

This repository:

- [backend-api.md](backend-api.md): per-route schemas and WebSocket payloads
  (partly stale, see 5.15).
- [api-examples/README.md](api-examples/README.md): example payloads.
- [backend-contract-tests.md](backend-contract-tests.md): fixture decoding tests.
- [backend-recent-streaming.md](backend-recent-streaming.md): `/api/recent`
  streaming and `TelemetryRow`.
- [station-modes.md](station-modes.md), [proximity-lock.md](proximity-lock.md),
  [watch-companion.md](watch-companion.md), [live-diagrams.md](live-diagrams.md),
  [station-discovery.md](station-discovery.md),
  [native-persistence.md](native-persistence.md),
  [board-recovery-ui.md](board-recovery-ui.md),
  [checklist-signoff.md](checklist-signoff.md),
  [recorded-vehicle-replay.md](recorded-vehicle-replay.md),
  [media-and-dashboard.md](media-and-dashboard.md),
  [broadcast-studio.md](broadcast-studio.md),
  [network-traffic.md](network-traffic.md),
  [native-map-and-gse.md](native-map-and-gse.md),
  [offline-preview.md](offline-preview.md),
  [temperature-compensation.md](temperature-compensation.md).

GroundStation26 (sibling repository):

- GroundStation26 `docs/frontend/api.md`: the backend's view of this contract.
- GroundStation26 `docs/shared/contracts.md`: shared wire types.
- GroundStation26 `docs/backend/contract-fixtures.md`: how fixtures are
  produced.
- GroundStation26 `docs/vehicle-geometry.md`: `GET /api/vehicle/geometry`.
- GroundStation26 `docs/integration/external-board-sd-format.md`: board SD
  uploads without a recording id, the external-board (HTFP) file format,
  board data upload tokens and the one-tank-PT-per-fire rule.
- GroundStation26 `docs/backend/*.md`: feature documents named in section 5.

---

## 10. Offline replay files

Two file types open with no station:

- the **replay bundle** (`.gsreplay`, [replay-bundle.md](replay-bundle.md)) is
  complete: rows, layout, calibration, diagrams, vehicle geometry, derived
  summaries, the recording's CSV and optional map tiles, with a hashed
  manifest;
- the older **portable replay** (`*.seds-replay.json`, below) is the bundle's
  `replay.json` on its own.

**Open replay file** on connection setup or a failed-connection card, a file
drop, or a file opened by the operating system goes to the read-only workspace
on `/preview`. It opens paused at the first saved instant, even on a device
that has never connected. On a connected station, **Replay → Open file** opens
the same player. The file’s rows, timestamps and included media supply its
panes. **Explore offline** or opening `/preview` without a file starts the
demo dashboard described in section 11.
[Opening a replay file](offline-preview.md#opening-a-replay-file).

Platforms: the browser and desktop use the file picker and drag and drop; iOS
and Android use the same file input, which opens the system document picker.
`.gsreplay` is registered as a document type on iOS and macOS (UTI
`com.ubseds.gsreplay`), as an `ACTION_VIEW`/`ACTION_SEND` intent filter on
Android, and as a file association in the Linux and Windows packages; an
opened file is forwarded to `/preview`
([replay-bundle.md](replay-bundle.md#opening-files-from-other-apps)).

What the file contains. The station's
`GET /api/recordings/{id}/replay/export` produces the samples and the app
attaches its station's configuration before saving
(`vehicle_tab::ReplayFileExport`):

| Field | Source | Required | Used for | Without it |
| --- | --- | --- | --- | --- |
| `format` = `"seds-replay"`, `version` = 1 | backend | yes | recognising the file | refused with an explanation; a newer version asks for an app update |
| `samples[]`: `{id, timestamp_ms, source_timestamp_ms?, sender_id, data_type, values[], phase?}` | backend | yes | every page | refused ("no samples") |
| `samples[]` with `data_type` `FLIGHT_STATE` (FC; `phase` name or `values[0]` = `FlightState` code) | backend | no | state timeline, dashboard section choice, mission steps | state shown as Unknown; the first dashboard section is used |
| `replay_context` (`recorded_mode`, `hitl`, `igt`, `test_fire`, `provenance`, …) | backend (`GET …/replay/export` handler) | no | mode (flight, test fire, ground test, HITL) and provenance label | mode from `mode`, else FC rows imply flight, otherwise test fire |
| `mode` (`flight` / `test_fire`) | app | no | 3D player mode | as above |
| `layout` | app (`GET /api/layout`) or the capture manifest | no | dashboard sections, data-tab names, units (`channel_formatters[].suffix`), actions | every recorded type is listed under its own name; dashboard shows the first channels |
| `view_config`, `valve_mappings` | app (`GET /api/vehicle_visualization`, layout) | no | 3D player tanks and valve names | generic labels |
| `boards[]`: `{sender_id, board_label}` | app (`GET /api/boards`), new | no | board names | the sender ids |
| `vehicle_geometry` | app (`GET /api/vehicle/geometry`), new | no | 3D vehicle shape | the generic rocket |
| `alerts[]`: `{timestamp_ms, message, severity}` | not written yet | no | Network → Warnings | none listed |
| `schema`, `sd_provenance`, `snapshot`, `recording_diagnostics_schema`, `configuration_provenance` | backend / app | no | diagnostics and provenance note | not shown |
| `predicted`, `label` | backend (flight-plan bundle `replay.json`) | no | the flight replay's "Predicted" badge and label | a recording |
| `replay_extras` (`trajectory`, `flight_review`, `flight_plan`, `flight_plans`, `stations`, `overlays`, `manifest.predicted`) | app (from a bundle's `derived/…` entries, or the routes below when connected) | no | flight replay: track, events a FLIGHT_STATE row lacks, plan overlays, ground-station camera | rows only: the track from the GPS rows, events from the FLIGHT_STATE rows, no overlays or station view |

Calibration is not needed: recorded values are already calibrated. Map tiles
are never fetched offline. Files are capped at 64 MiB (as the export).
GroundStation26's contract fixture `replay-export/flight.json` is the actual
export of a recorded `nominal_10k` flight plus the attached configuration.

For a saved station recording, Replay reads `GET /api/recordings/{id}/replay/context`
for the time interval, available series and frozen upper row ID. It uses that
ID for the saved trajectory and sample windows. The recorded layout, overlays,
events and authorized video index supply the other views. The 3D pane reads
that station’s existing map cache. For a local file, it uses the map material
included in the file. Insufficient ground coverage shows a labelled wireframe.
A device without WebGL2 can use the 2D fallback. Live flight tracking belongs
to Map. [Replay page guide](recorded-vehicle-replay.md#the-replay-page).

A station-made bundle (`GET /api/recordings/{id}/bundle`) completes
`replay.json` with `boards`, `vehicle_geometry`, `layout`, `view_config`,
`valve_mappings` and `mode` itself, so a bundle fetched by any client (or by
`curl`) is complete. Entries that snapshot a station response record its `route` for compatible
readers. The file workspace reads the included data directly.
The archive can also include station records (`GET /api/checklists`,
`/api/checklists/export`, `/api/checklists/export.csv`,
`/api/recovery/export.json`, `/api/recovery/export.csv`, byte for byte) and,
for an SD-resolved recording, its SD source list and original files. The
exports of an SD-resolved recording (time-range CSV from its rows as
received, reports from its resolved rows and provenance) are computed as for
any bundle ([replay-bundle.md](replay-bundle.md#exports-offline)).

Predicted data: a replay file or bundle with `"predicted": true` (in
`replay.json` or `manifest.json`) is a flight plan played as a recording
(`GET /api/flight_plans/{id}/bundle`). The file workspace keeps the saved prediction label and marks it as simulated.
A bundle can carry additional plans under `derived/flight_plans.json` for
readers that implement comparisons.
[Predicted bundles](replay-bundle.md#predicted-bundles-flight-plans).

The motor/flight review of a custom window and its exports
(`GET /api/flight_review/recording/{id}?from_ms&to_ms`, `.../motor_export`,
`.../flight_export` with a window) are computed on the device from the
bundle's `derived/review_inputs.json`, as a station without the hybrid motor
model's files answers them with `raster=false`
([replay-bundle.md](replay-bundle.md#review-of-a-custom-window)). The burn
report's `motor_setup` is the review inputs' `motor_setup` (the capture's
stamp, else the station's setup at export for the recording's purpose), and
without a bundled model `predicted_unavailable` is their
`prediction_refusal`; a bundle from before those keys uses the setup in its
own review (`derived/flight_review.json`).

## 11. Demo mode: a local reference station

Opened without a file, `/preview` runs the demo dashboard against a station
answered on the device (`src/telemetry_dashboard/local_station/`), selected
once at the connection boundary (`station_link.rs`; details in
[offline-preview.md](offline-preview.md)). `LocalStation::request` answers
the routes of this contract with the station's JSON, and
`LocalStation::frames` produces the `/ws` frames of section 4.1, which go
through the same handlers as a station's socket. The tests decode each route
and frame with the live dashboard's types, so the demo is also a minimal
working example of the contract.

The scenario loops every 380 s: idle, pre-fill, nitrogen and nitrous fill,
armed, a 10 s countdown, the GroundStation26 IGT `nominal_10k` flight (about
10,000 ft AGL, 2 Hz) and landing, with all seven boards reporting and four
example warnings. The dashboard, data tabs and actions come from the demo's
layout, not from code in the pages. Commands and writes are answered by the
local station ("Nothing was sent; no station is connected"; a replay answers
that it is read-only); nothing leaves the device. The Data Export panel's
checklist and recovery exports answer with small demo records in the
station's shapes (`demo::record`), and the Checklists tab shows the same
checklist document.

The demo layout also names the optional vehicle bindings of section 6.1
(`gps`, `watch_items`, `actions_tab.controls`,
`actions_tab.fill_target_fluids`), bound to the demo's own channels.

Live camera and voice are a station's. On a local station the broadcast page
says "Live cameras need a Ground Station." and "Live voice needs a Ground Station." and
does not poll `/api/live_streams`. Open a bundle in Replay to see its saved
camera segments at the shared cursor. Bundled voice bursts are separate archive
entries. [Recorded media](replay-bundle.md#recorded-media).

Cost when a station is connected: the WebSocket supervisor checks the
selection once per connection and each HTTP helper once per request (a
thread-local read); the live socket, row decode and ingest path are
unchanged. The local station, its rows and its scratch preferences exist only
while the `/preview` route is mounted. A debug assertion on the dashboard
route and `local_station::tests::selecting_a_local_station_reroutes_and_releases_everything`
check that nothing stays selected or alive.

---

## 12. Terrain and the 3D map

The map tab has a **2D / 3D** button floating over the map, top right, like a
navigation app's (it reads "3D" in 2D and "2D" in 3D; 2D is the default and the
fallback; the choice is remembered on the device). The same floating group holds
**Map layers** (markers, paths, areas and buildings), **Recovery search** (see
"Recovery search" below) and **Full screen**. Full screen covers the window (clear of a phone's notch and home
indicator) in 2D and 3D, and the same button (**Exit Fullscreen**) puts the map
back in the page; the full-screen look is a class on the map card
(`gs26-map-card-fullscreen`), not an inline style, because Dioxus keeps inline
properties a new style string leaves out (`tests/map-fullscreen-browser.mjs`).
The distance (and, when enabled, altitudes) is a chip at the top left.
The 3D view (`station_ui/rendering/three/map-3d.js`, served at
`/assets/three/map-3d.js`) drapes the map imagery over the station's terrain with
`station_ui/rendering/three/terrain.js` (also used by Replay’s recorded 3D pane) and draws the rocket
track coloured by flight phase, overlays, stations,
the pad, the rocket and the viewer. Both maps draw the track's path with the
shared flight path module (`/assets/three/trajectory-path.js`, `PhasedTrack`;
the 2D map imports it on first use from the URL the app hands over with the
track): the same smooth curve through the station's points as Mission Live's
trajectory view, split into the station's phase runs, and extended as the
track grows instead of rebuilt ([trajectory-paths.md](trajectory-paths.md#the-maps-flight-track-phasedtrack)).

Both views take the same gestures, a navigation app's (Google Maps, Apple Maps);
the 2D map gets them from MapLibre's own handlers, the 3D view from `map-3d.js`:

| Gesture | Effect |
| --- | --- |
| One-finger drag, left mouse drag | Pans by grabbing the ground: the point under the finger stays under it (3D: the ray through the finger cast onto the terrain), so sliding up moves the view backwards. A quick release flings the map on, slowing down. |
| Pinch | Zooms about the fingers' midpoint (the ground under it stays under it and slides with it). |
| Two-finger twist | Turns the map about the midpoint. A pinch turns only past a deliberate twist (25 px of arc), and a twist zooms only past a 7% spread. |
| Two fingers sliding up or down together | Tilts: up towards the horizon, down towards straight down (0.5° a pixel; 2D up to 60°, 3D to nearly level). A tilt does nothing else. |
| Two fingers sliding sideways together | Pans with the midpoint. |
| Double tap, double click | Zooms in one level at the finger or cursor. |
| Two-finger tap | Zooms out one level. |
| Double tap held, then drag | Zooms: down zooms in, up zooms out (128 px a level). |
| Scroll wheel, trackpad pinch | Zooms at the cursor. Sideways (or Shift) scrolling turns the map. |
| Right-drag, Ctrl-drag, Shift-drag | Sideways turns the map (0.8° a pixel), up and down tilts it. |
| Arrow keys / Shift+arrows | Pan / turn and tilt; `+`/`-` zoom; `R` refits (3D). |

The map is not text: a drag, a long press or a tap on it (2D or 3D, its
markers, badges, chips and buttons) pans, zooms or presses, and never selects or
highlights it, in WKWebView too (`user-select`, `-webkit-user-select`,
`-webkit-touch-callout` and `-webkit-tap-highlight-color` off over the whole map
card, its fields excepted, and `selectstart` / `dragstart` cancelled on the map
itself); text elsewhere in the app stays selectable
(`tests/map-no-select-browser.mjs`, Chromium and WebKit).

In 3D a two-finger gesture is one thing first, decided from the fingers' first
~10 px of motion: a pinch, a twist, a tilt or a slide, so a pinch never turns or
tilts by accident. Panning, turning and tilting end following; zooming (a pinch,
a double tap, a two-finger tap, scrolling) keeps it and zooms about the viewer,
who stays in the middle. A tap alone keeps following. A tilted 2D map hands its
tilt to the 3D view (`getGroundMapViewState().pitch`); otherwise 3D keeps the
tilt it last had.

**Raster fallback.** Without WebGL (MapLibre cannot start, or
`window.__gs26_prefer_raster_map` on native ARM Linux) the 2D map is plain
`<img>` tiles (`static/ground_map/09_style_and_raster_fallback.js`) with the
same gestures, thresholds and following rules as the table above: grab-the-ground
pan with a fling, a pinch about the fingers with fractional zoom (the nearest
whole tile level is drawn and scaled by 0.71 to 1.41; the last level stays under
it until the new tiles load), a twist about the fingers (the tile layer is turned
with a CSS rotation; markers and labels stay upright), double tap, two-finger
tap, double tap held, scroll and trackpad pinch at the cursor, sideways or Shift
scrolling and right- or Ctrl-drag to turn, arrows, Shift+arrows and `+`/`-`. It
has the same zoom, locate and compass buttons, and the locate button shows its
modes the same way. It does not tilt: a tilted map needs a perspective
projection of every tile and marker, which images and a CSS transform cannot
keep exact (the ground under a finger would slide) and which is what WebGL is
for; two fingers sliding up or down together do nothing there.

**3D playback controls.** The flight replay (`mountFlightScene` in
`replay-scene.js`, the offline and live flight replay and the standalone file)
and the vehicle replay (`<gs-vehicle-viewer>`) take the 3D map's gestures from
the same code (`attachMapGestures`, with the gesture helpers above, which
`map-3d.js` re-exports), on a camera that follows the rocket or is free:

| | Follow (default; also chase, pad, ground station, top-down) | Free view |
| --- | --- | --- |
| Pinch, double tap, two-finger tap, double tap held, scroll | Zooms about the rocket and keeps following | Zooms about the fingers or cursor |
| One-finger drag, two-finger slide | Leaves following for the free view, then pans | Pans by grabbing the level through the view's centre (from below too) |
| Twist, two fingers sliding up or down, right-/Ctrl-drag, sideways scroll | Leaves following for the free view, then turns or tilts | Turns or tilts about the fingers (tilt from straight down to straight up) |
| Seek, scrub, play at any speed | The camera tracks the rocket | The camera stays where it was put; the rocket flies through the scene |
| Follow button (bottom right of the scene) | Filled arrow on blue; tap for the free view | Outline arrow; tap to follow again (the tracking camera left, follow by default) |

Leaving a tracking camera keeps the picture where it was: the free view starts
from the camera's place and what it looked at. The camera buttons' **Free view**
(key 5) also enters it; `F` toggles following; Reset view returns to follow.
The zoom buttons and the compass (shown when turned) sit with the follow
button. The vehicle replay keeps its keyboard (arrows orbit, W A S D pan, Q E
rise and descend, F follows, R resets). The 3D map itself follows the viewer,
not the rocket, so it has no follow mode for the rocket.

Both views have the same on-map controls, top right below the view buttons
(`--gs26-map-ctrl-top`): zoom in/out, **locate** (off → follow me → follow me
with the map turned to the device heading → off; panning, turning or tilting
the map ends following) and the **compass** (shown when the map is turned; resets north up).
The locate button shows its mode the same way in both views: off is an outline
arrow on the theme's button colours; following is a filled arrow, white on a
solid blue button (`#1d4ed8`, with a light blue ring) that stands out in light
and dark themes; heading up is an upright filled arrow on the same blue. Its
label and tooltip say the mode ("Not following your location. Tap to follow",
"Following your location. Tap for heading up", "Following your location,
heading up. Tap to stop following") and `aria-pressed` is true while following.

Switching 2D ↔ 3D keeps the view: the same centre (the viewer while
following), the same ground scale (the 2D zoom becomes the 3D camera distance
that shows the ground at that scale, and back), the same bearing and the same
follow mode (`getGroundMapViewState` / `applyGroundMapViewState` on the 2D
runtime, `viewState` / `setViewState` on the 3D view); 3D also keeps its own
tilt for the next switch. Only the locate button (or `R` in 3D) moves the view.
The switch only changes the perspective: a view far from the 3D scene (the 2D
map a continent from the pad) is kept, not reframed or zoomed out: beyond
100 km from the scene the 3D scene moves its origin under the view (a flat
local frame does not reach that far) until the locate button returns it to the
pad; the 3D camera fits the scene only when there is no usable 2D view
(no position at all), and back in 2D no first-fix auto-centre moves the view
3D handed back.

The 3D ground follows the view: when the view centre (the viewer while
following) is more than about a third of the ground square from the ground
built so far, or the nearest ground on screen (the bottom edge's ray: at a low
tilt the camera is up to its distance behind the view centre) is within a tenth
of the square's side of its edge, the view asks for ground covering both
(`wantedTerrainCentre`, `nearestGroundAhead`) and the
app fetches the heightmap and buildings around that point; a view that asks
for the ground it already has fetches nothing, and a repeated heightmap reply
(the same area and heights) keeps the ground built. The scene is placed
at the track's first fix, else the station's launch site (the terrain status
check point), else the saved pad, else the viewer; never at 0,0. Plain ground
is drawn at once while the real ground loads, and with no DEM the flat imagery
ground goes up after at most 2.5 s even when the first imagery tile has not
arrived. A tile request that has not answered after 20 s (a WKWebView request
the native side never completes, a stalled link) is given up and asked again
later (3 s, doubling while the station keeps failing, at most a minute; a
ground texture asks three times), so it never holds one of the four loaders
and the camera's levels keep filling; the 2D map's own tile fetch gives up
after 15 s. Imagery tiles are drawn into the ground as they arrive and redrawn
together (the first at once, then at most every 250 ms), not one GPU upload
and frame per tile. The view draws only on change (a move, a new fix, a tile
batch) and writes the page only for what changed: an orbit turns the compass,
not the locate button, and markers that stay put write nothing. A track
that grows is appended to: each phase line is written and uploaded from its
first changed vertex, earlier runs, the overlays and the stations are not
touched. Another track (or a replay cursor moved back), a station or an
overlay update rebuilds those objects with new materials and frees
the old ones only after the next frame, so the shader programs they share stay
compiled (disposed first, every track update compiled and linked the same
programs again: seconds of main thread with software WebGL). The 2D map
under the 3D view (or off screen) draws nothing at all while it is covered: no
frame for arriving tiles, the style or source changes; track and overlay changes
reach it, and it is resized and drawn once, when it shows again. A gradient sky
and haze fade the far ground into the horizon. The ground reaches the horizon
in every view, as in a navigation app's 3D map: past the DEM square, two far
rings follow the Earth's curvature out to 300 km, each with its own coarse
imagery from the station's offline tiles (the middle ring, a square four times
the DEM's side, at about z11; the horizon ring at about z7, at most 36 and 16
tiles, 1,024 px each). The haze is complete at 80 % of the way to the visible
horizon from the camera's height (`horizonDistance`), or at the end of the
ground if that is nearer (`hazeRange`), so the ground runs on under the haze
and meets the sky's horizon colour over many rows of pixels, never empty sky;
the camera's clip planes and the sky dome follow the height. Imagery loads
coarsest first (horizon ring, middle ring, DEM square, then the camera's
levels below): the whole view has imagery after a few dozen small tiles, then
gains detail where the camera is. A
ground built somewhere new starts from the imagery of the one before it
(`previousImagery`), and each finer texture from the coarser ones as they
finish, so nothing turns blank while its own tiles load. Load
and camera problems (no DEM or buildings from the station and why, imagery
tiles that do not load, a camera that is not a number or under the ground, a
lost WebGL context) are written to the app's log (`[3d-map]` lines in
frontend.log, with the view's readiness, each area's terrain request and DEM,
imagery and buildings as `info` lines once per area), at most once a minute
each; areas are given relative to the pad, never as coordinates.

**Detail where the camera is.** As in a navigation app's 3D map, the imagery's
zoom follows each part of the ground's size on screen, finest nearest the
camera: at a low tilt the bottom of the screen (the ground just ahead of the
camera, where a screen pixel covers the least ground) is the sharpest, and the
zoom falls with distance. The ground's own textures (the DEM square's and the
rings') are the base; over them `terrain.js` `ImageryClipmap` lays four nested
imagery textures centred on the camera (camera-centred nested textures, a
clipmap, rather than a quadtree of tile patches: the ground is one mesh per
ring, so a texture per level drawn by the same mesh's shader needs no new
geometry, no extra draw calls and no per-patch bookkeeping, and the budget is
fixed). Level 0 is at the zoom whose texel matches a screen pixel at the
nearest visible ground (the bottom edge's ray: `fov / drawing-buffer height`
radians a pixel), capped at the station's deepest imagery zoom
(`GET /api/terrain/status` `imagery.max_zoom`, 17 at most), each next level a
zoom coarser with twice the side; each is 1,024 px (4 × 4 tiles), placed
three-eighths of its side ahead of the camera along the view (behind it is off
screen), on the tile grid. A level moves a whole tile at a time once the camera
has gone 3/4 of a tile from its place, keeping what it has drawn and fetching
only the new row; a small move fetches nothing. No level is made at or under
the zoom of the ground's own square texture, so seen from high up there are
fewer levels, or none. The ground's shader picks per pixel the finest level
that has its tile drawn there (each level's texels start transparent; its edge
fades into the next coarser level over the outer 12 % of its side,
`CLIPMAP.edge`), so coarser imagery shows while finer tiles load, nothing turns
blank and no level ends on a hard edge; it composites finest first and stops
once a pixel is covered, so most pixels read one texture. A level's texture
wraps: a tile sits at its column and row modulo 4, so a level that moves keeps
its other tiles where they are, clears only the slots it left and uploads only
the new tiles, 256 px each, at most four a frame (`CLIPMAP.uploadsPerFrame`;
clears are never held back, so a slot never shows the tile it had before),
straight into the GPU texture with mipmaps made once after the frame's last
copy. Turning the camera used to redraw and re-upload whole 1,024 px canvases
for every level that moved, in one frame. Phones use 2× anisotropic filtering,
other devices 4×. Budget: the four levels are 4 M texels
(the 2,048 px near texture they replace was the same) and at most 64 tiles (its
8 × 8 too); triangles and draw calls are unchanged, and placing the levels is a
few lines of arithmetic per frame (the view still draws only on change). Roofs
take the level over the view centre (`roofImagery`; a level's slot carries its
wrap offset, `wrap`).

**One colour, no seams.** The station's imagery comes from different sources at
different zooms (Esri World Imagery: a dark green satellite mosaic up to about
z12, paler aerial photos from z13), so the middle ring showed as a band of
another colour beyond the DEM square, and the square as a pale patch in it,
meeting on a hard edge. Each ground texture now fades into the next coarser one
over the outer eighth of its side (`OUTER_BAND`: the DEM square's into the
middle ring's, that into the horizon's, and without a clipmap the near texture
into the square's), and each is given a tone (`TONE`): once a texture is drawn
its colour is read on a 48 × 48 grid, and it is scaled (the ratio of the mean
luminances, 0.25 to 4) and offset (per channel, linear light) to the mean colour
of its finer neighbour where both have imagery, the DEM square's texture being
the reference; the clipmap's levels take the tone of the ground under their
tiles. The detail's contrast scales evenly and no channel's noise is
amplified alone. `opts.tone: false` (view and `loadTerrain`) keeps each zoom's
own colour. `data-clip-zooms` on the
view lists the levels' zooms and `view.imageryZoomAt(x, y)` the zoom drawn at a
screen point. The finer DEM follows the camera the same way: the view names the
block (a quarter of the ground's side, on its grid, snapped to 8 cells) under
the nearest ground it looks at (`view.wantedNearCentre()`, kept while that
point is well inside the current block), the app fetches that heightmap
(`GET /api/terrain/heightmap?extent_m=3000`, through its cache) and hands it
over (`view.setNearTerrain(doc)`); the block is rebuilt with its edge put
exactly on the coarse grid's edges, so it never cracks. The 3D flight replay
uses the same clipmap with a live tile source; a standalone replay file draws
only the tiles it carries, as before.

The station markers (the ground station, RRLS and the pad) never float in 3D:
each stands on the ground at its position or, where a building is drawn there,
on its roof (a flat roof's height, a pitched roof's eave: under the slope the
marker is inside the building), the higher of the two (`markerStandHeight`,
`BuildingsLayer.roofAt`). When the building is not drawn (buildings off, its
tile out of range) the marker is on the ground. A station's GPS altitude
(`altitude_m` from `GET /api/antenna/status`) places nothing and is not shown:
an antenna on a roof with a receiver's 5-15 m vertical error read as "42 m above
ground", which is the GPS, not the station, being in the air.
Each station has its own icon, the same in 2D (the MapLibre badge and the
raster fallback's) and 3D (the badge and the model on the ground): the ground
station is a laptop, the pad a rocket on its launch stand beside the tower, the
RRLS a backpack (`STATION_GLYPHS` in `buildings.js`, `GS26_STATION_GLYPHS` in
`static/ground_map/`, original 24 px stroke drawings). In 3D the badge is a
pill in the app's panel colours (theme background, text and border, so it reads
over light and dark imagery), the glyph on a disc that is teal for a live
position and slate for a saved one; the models on the ground use the same two
colours, and the pad is a concrete pad with its tower and rail inside a ring.
No label has a dashed border. Stations whose points are within
`STATION_GROUP_PX` (36 px) of each other on screen, such as a GS a few metres
from the pad, share one badge listing each (pad first; `groupStationLabels`), as do badges that
would overlap: a station badge never hides behind another.
A station role the app has no icon for shows its name alone. The watch maps
draw stations as coloured dots, not icons. The rocket glyph stands on its point
(its fins there) while within 15 m of the ground, else is centred on it. When the
view starts following the viewer in 3D (the locate button; 3D opened from a 2D
map that follows keeps the 2D scale), it zooms out (never in) until the rocket and the stations within
5 km of the viewer are on screen (`NEARBY_FRAME_M`, `frameNearby`), once; a
zoom by hand afterwards is kept. A badge near the screen edge is kept whole on
screen.
The 3D view's labels never overlap: each frame they are laid out in screen
space by priority (the rocket and the viewer's dot are never covered, then the
flight's own labels such as apogee, the pad, the ground station, the RRLS, other
stations, then overlay labels). A label whose place is taken stacks up over its
point, one to three rows, with a thin leader line down to it, keeping its row
from the frame before so it does not jump; with no row free it hides
(`declutterLabels`). Sizes come from the text, so the layout reads no layout
from the page.
The viewer (the device's GPS altitude) and the live rocket stand at their real
height in 3D, each converted to the terrain's datum (orthometric, EGM96: the
DEM's) by `station_ui/rendering/three/terrain.js`. Ellipsoid heights (Android, the
browser's Geolocation API) lose the EGM96
geoid height from a bundled 1-degree grid (0.45 m RMS, under 2 m for 99 % of
the Earth against NGA's 15-minute grid; `scripts/build_geoid_grid.py`); iOS
and macOS report mean sea level already; an unknown reference is taken as
mean sea level. A marker more than 10 m above the ground (a phone GPS's
vertical error) gets a thin line down to the ground and its height above
ground in its label; nearer, under the ground, without an altitude or over
flat stand-in ground (no DEM) it sits on the ground. Buildings are drawn with
light walls shaded by their direction to a low south-west sun, darker at the
foot, and dark slate roofs (the station's tiles carry no colours).
The viewer is a blue dot with a heading fan, the rocket a glyph drawn the same
in 2D and 3D (`GS26_ROCKET_PATH` / `ROCKET_PATH`) and pointed by the station's
vehicle attitude (below) at all times, at rest on the pad as in flight, with no
speed gate.

### Vehicle attitude

The station serves the vehicle's attitude as the derived telemetry type
`VEHICLE_ATTITUDE` (GroundStation26 `docs/vehicle-attitude.md`), one row per
Flight Computer attitude report, on `/ws` and in history like any row:
`[w, x, y, z, heading_deg, tilt_deg]`, the quaternion body to east-north-up
(x east, y north, z up; Hamilton, `w` first, the nose along body +Z), the
heading a true compass bearing (where the nose leans; within about a degree
of vertical the bearing of the body +X axis, blended smoothly up to 3°) and
the nose's tilt from vertical. The station derives it from the FC's
`ASCENT_STATE` quaternion and its "FC heading reference" station parameter (the
FC has no magnetometer); the app does no attitude physics.

The app keeps the newest row (also past the history window: the FC reports its
pad attitude once, when it calibrates) and hands it to the maps as
`window.__gs26_rocket_attitude = {q: [w, x, y, z], heading_deg, tilt_deg}` (or
`null`) with a `gs26-rocket-attitude` event
(`telemetry_runtime/rocket_attitude.rs`). The 2D glyph is rotated to
`heading_deg` on the map (`rocketDisplayHeadingDeg`); the 3D glyph points along
the nose as the camera sees it (`attitudeNose`, `rocketScreenAngle`: the
quaternion's body +Z projected on screen; seen from straight above an upright
rocket, along the heading). **Fallback:** only while no attitude has been
received (a station without a Flight Computer attitude, an older recording)
does the glyph point along the GPS course, its last movement of 5 m (2D) or
3 m (3D), and stay upright while it has not moved. The watches get the same
heading on the rocket target (`heading_deg`, `heading_source`;
[watch-companion.md](watch-companion.md)).

The viewer's heading comes from the native compass
(`setGroundMapUserHeading`) or the browser's device orientation; iOS asks for
permission on the first locate tap (`DeviceOrientationEvent.requestPermission`
needs a user gesture). The 2D runtime hands the heading to the 3D view as
`window.__gs26_user_heading_deg` with a `gs26-user-heading` event, and the app
hands both positions as `window.__gs26_user_lat/lon`, `__gs26_rocket_lat/lon`
with a `gs26-map-markers` event.

No status text is drawn on either map: the GS, RRLS and rocket coordinates are
on the Data tab (Positions). The Map tab uses the station’s coverage to show when imagery is unavailable.

### Caching the 3D ground

The app caches the map's tiles, heightmaps and buildings itself, on every
platform, and never relies on HTTP caching: whatever headers the station sends
(none, `no-store`, a short `max-age`), a reply the app has kept is not asked
for again, and the station needs no `Cache-Control`, `ETag` or `Last-Modified`
for it. An area the 3D view has shown is not asked for again when the view
comes back to it (panning away and back, the ground following the viewer, a
reload of the page or a restart of the app):

- **Where the ground goes.** The view asks for a new ground only once it is
  30 % of the ground's side away from the current one, and then for one it
  built before near there if there is one (the last 12, map-3d.js
  `chooseTerrainCentre`), else for a centre on a grid of a quarter of the side
  (3 km), so nearby and repeated views ask for the same requests. The finer
  DEM's blocks under the camera are on that ground's grid too (snapped to
  8 cells), so they repeat as well.
- **Imagery tiles**, in front: `terrain.js` `TileCache`, the tiles' bytes as
  the station sent them in memory, least recently used first out, bounded by
  bytes: 16 MiB on phones, 32 MiB on desktops and the Pi (about 1,000 and 2,000
  tiles). A tile the station does not have is remembered too; a request that
  failed is not; one request per tile at a time. The 3D map, its camera levels
  and Replay’s station-backed 3D pane share the cache. Behind it, the 2D map's
  own store (through
  `gs26FetchMapTileBytes`, which reads it also in the startup window when the
  2D map asks the network first), which the 2D map's tiles use the same way:
  its memory cache (8 MiB, least recently used out) on every platform, then
  in the web build IndexedDB (`static/ground_map/01_tile_cache.js`
  `tileStorage`: least recently used first out within the **Maximum local
  storage** setting, 500 MiB by default; it works on a plain-HTTP station page,
  where the Cache API does not exist), in the native apps the WebView's Cache
  API where it has one and the native tile handler's disk cache (`gs26://`,
  `native_storage::tile_cache_root()`, the only persistent copy in an iOS
  WebView).
- **Heightmaps and buildings** (`terrain_cache.rs`): the replies in memory
  (8 MiB on phones, 24 MiB elsewhere, least recently used first out); in the
  native apps (iOS, Android, desktop) on disk next to the map tiles
  (`<tile cache>/terrain-3d/<station>/`, at most 96 replies and 64 MiB per
  station, oldest out); in the web build in the same IndexedDB store as the
  tiles (`gs26TerrainReplyCache`, within its budget).
- **Clearing.** "Clear map tile cache" (and clearing all caches) empties all
  of it: the 3D tile cache and camera levels (`gs26ClearMap3dCaches`), the
  replies in memory, the web store and the native disk caches.
- **Keys** carry the station's data version (`stationDataVersion` /
  `station_data_version`: a hash of `GET /api/terrain/status`'s DEM tile counts
  per zoom, imagery and buildings counts, and its `data_version` when it sends
  one), so after the station downloads new data nothing old is used. A station
  that wants exact invalidation can send a `data_version` string in
  `GET /api/terrain/status` that changes whenever its offline imagery, DEM or
  buildings change; nothing else is needed.
- **Nothing pops to empty.** A ground built somewhere new starts from the
  previous ground's textures, and each texture from the coarser ones as they
  finish (see the horizon above); the camera's levels fall back to the coarser
  ones while theirs load.

`tests/map-3d-view-browser.mjs` (section 3d) pans 9 km away and back and counts
every tile request at the network layer: none on the way back (before this,
80 of the first ground's tiles were asked for again).
`tests/map-tile-store-browser.mjs` runs the web build against a station whose
every reply says `Cache-Control: no-store`, with the browser's HTTP cache off:
panning away and back, and reloading the page, in 3D and 2D, repeat no tile,
heightmap or buildings request; clearing the map tile cache empties the store.

### Sources, attribution and licence

| Layer | Source | Attribution / licence |
| --- | --- | --- |
| Imagery | the station's `/tiles/{z}/{x}/{y}.jpg` (Esri World Imagery, prefetched by GroundStation26 `download_map.py`) | "Imagery: Esri, Maxar, Earthstar Geographics and the GIS User Community"; Esri terms of use |
| DEM | the station's `/api/terrain/heightmap`, from AWS Terrain Tiles in Terrarium PNG encoding (`https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png`, keyless open data, prefetched by the same downloader) | "Terrain: Mapzen/Tilezen Terrain Tiles via AWS Open Data (SRTM, USGS 3DEP, GMTED2010, ETOPO1 and others)"; attribution required, <https://github.com/tilezen/joerd/blob/master/docs/attribution.md> |
| Buildings | the station's `/api/buildings`, OpenStreetMap footprints with heights for its high-detail regions only (prefetched by the same downloader from the Overpass API) | "Buildings: © OpenStreetMap contributors"; ODbL 1.0, <https://www.openstreetmap.org/copyright> |

The 3D view draws no attribution on the map. The station lists every credit
it needs shown in `GET /api/credits`, and the About page (Version) renders
that list in its "Credits supplied by the ground station" section, separate
from the app's own packages; the UI holds no source names of its own. Neither the station
nor the UI fetches imagery or terrain from the internet in flight: both are
prefetched for a region before the trip (GroundStation26
`docs/backend/terrain.md`). The station’s map downloader manages the offline data.

The terrain is drawn at true scale (no vertical exaggeration). Around a flat
launch site it looks flat because it is: the reference site's 12 km DEM square
(31.758, -102.046) spans 806–878 m, about 70 m of relief over 12 km. When the
station has no DEM for the area the view says nothing on the map (the app's
log says why); the `data-terrain-source` attribute of the view (`pending`,
`dem`, `flat-imagery`, `generic`) tells which ground is shown.

### `GET /api/terrain/heightmap`

```json
{"available": true, "format": "gs26.heightmap", "version": 1, "lat_deg": 31.758, "lon_deg": -102.046,
 "extent_m": 12000.0, "size": 129, "spacing_m": 93.75, "zoom": 12, "min_m": 861.3, "max_m": 905.8,
 "encoding": "u16le-base64", "base_m": 861.0, "scale_m": 0.1, "values": "…",
 "exact_fraction": 1.0, "coverage": 1.0, "source": "AWS Terrain Tiles (Terrarium)", "attribution": "Terrain: …"}
```

Sample `i` (row-major, row 0 north, column 0 west, evenly spaced over
`[-extent/2, +extent/2]` metres east/north of `lat_deg, lon_deg`) is
`base_m + u16le(values)[i] * scale_m` metres MSL. With no DEM:
`{"available": false, "format": "gs26.heightmap", "version": 1, "reason", "source", "attribution"}` (HTTP 200).

The app asks twice around the same point: `extent_m=12000&size=129` (the whole
ground, ~94 m between samples) and, when that one is available,
`extent_m=3000&size=129` (`size=65` on phones) for the inner quarter at ~23 m
(47 m). The station answers each from the DEM zoom that matches its spacing,
at least zoom 12 where it has it (zoom 12 for the 12 km square, zoom 13 for the
finer one where it has it, else the nearest coarser zoom): the source's zoom 11
tiles are offset half a pixel against its finer zooms (GroundStation26
`docs/backend/terrain.md`, "Zoom 11 is offset").
The view (`view.setTerrain(heightmap, status, centre, near)`,
`window.__gs26_map3d_terrain.near`) draws that block from it, stitched to the
outer grid. As the camera moves the view asks for the 3 km block under it
instead (`wantedNearCentre`: a block of the same ground's grid, its centre on a
grid node, so the request is the same `extent_m=3000` one around that point),
and the app hands it over with `view.setNearTerrain(doc)` (also kept as
`window.__gs26_map3d_terrain.near`); a block that does not sit on the grid is
ignored. An older station or a failed request leaves the outer grid there, as
before. The 3D flight replay asks the same pair around its track
(`replay_extras.terrain_near`).

### Map layers

The **Map layers** button (top of the floating group, both views) opens the
Layers sheet: a bottom sheet on a phone, a popover beside the buttons on wider
screens, a modal dialog (focus stays in it; Escape, the close button or a tap
outside closes it). It has one switch per layer, applied to the 2D map and the
3D view alike and remembered per device, each under its own key
`gs26_map_layer_v1.<id>` (`"1"` shown, `"0"` hidden; no value: the default,
everything shown in 2D; `gs26_map_layer_v1._ids` lists the ids stored).
Signed-in users can override the path, plan, landing area and spot choices on
this device. Those preferences use `gs26_map_layer_user_v1.<length>:<user>.<id>`
where length counts the UTF-8 bytes in the name. Each choice inherits the device
default until that user changes it. A previously hidden landing area keeps its
spot hidden until the spot gets its own setting. The simulator's
`preview_distances` choice uses this same convention and stays out of the
main Map layer list. The separate **2D / 3D** button remembers the view under
`gs26_map_layer_v1.view_3d`. It also writes the older `gs26_map_view_mode_v1`
key and reads it when the newer key is absent.

| Id | Switch | What it draws |
| --- | --- | --- |
| `buildings` | Buildings (3D view) | the station's 3D buildings (also kept as `gs26_map_buildings_v1`) |
| `rocket` | Rocket | the rocket glyph (and its line to the ground in 3D) |
| `me` | Me | the viewer's position and heading |
| `station.<role>` | Ground station, RRLS station, Pad, ... | one per station role in the station markers (`gs`, `rrls`, `pad`; the 3D pad ring and tower with `pad`) |
| `guide` | Line from me to the rocket | the guide line: the theme's accent (`--gs26-info-accent`, not a status red), thin, rounded and softly dashed; on the 2D map over a wider blurred halo in the page background colour (`gs26-guide-halo-layer`) so it reads over satellite imagery, re-coloured when the theme changes; in the 3D view the same accent, dashed and fading toward the viewer (WebGL draws 1 px lines, so no halo there) |
| `searchers` | Search teams' tracks | search coverage tracks (each searcher's, and this device's own) |
| `sim_track` | Simulated GPS track | a ground test's replayed GPS track |
| `flight_plan` | Flight plan | a flight plan's planned trajectory and apogee (`flight_plan` overlays) |
| `predicted_path` | Predicted path | the station's live predictor's path (`GET /api/live_prediction` overlay `predicted_path`, also on the Simulator page), or any overlay or layer named `predicted_path` |
| `actual_path` | Actual flight path | the flight's real track coloured by phase (`GET /api/flight_phases`) and its apogee |
| `landing_area` | Landing area | the supplied landing areas (`landing_area`, `landing_zone`, `landing_ellipse`) |
| `landing_spot` | Landing spot | the supplied `landing` markers, independently of their parent overlay's path or area. An explicit element layer still takes precedence |
| `searched_area` | Searched area | the shared searched area (`GET /api/recovery_search/searched_area`, overlay `searched_area`, a colour per user) and the search coverage areas (`search_swath`, `uncovered`, anything named `searched_area`) |
| `signal_loss` | Signal-loss prediction | a loss-of-signal prediction's path, position and uncertainty |
| `overlay.<kind>` | the overlay's label | any other overlay kind |

The sheet always lists buildings, the rocket, the viewer and the
path and area switches; the others appear when the map has something for them
(or when this device hid one before). Hiding a layer only stops its drawing:
the positions, tracks and overlays keep arriving and are published as before
(`window.__gs26_map_overlays`, the cards, recording and the search tracking are
unaffected), and the 3D scene keeps its origin and ground. The app hands the
hidden ids to both views as `window.__gs26_map_layers` (`{id: false}`) with a
`gs26-map-layers` window event; `static/ground_map/13_layers.js` classifies
what is drawn (`window.gs26MapOverlayLayer(overlay, part, element)`), hides
whole MapLibre layers (`visibility: none`, and any style layer named `<id>` or
`<id>-…` or with metadata `gs26:layer`) and leaves hidden features out of the
2D sources, so a hidden layer that changes asks for no frame;
`map-3d.js` skips building hidden objects (the actual track's group is hidden).

### 3D buildings: `GET /api/buildings`

The Layers sheet's **Buildings** switch (on by default, remembered on the
device as `gs26_map_layer_v1.buildings`) controls them. While it is on, the app
requests `GET /api/buildings?lat=&lon=&radius_m=6000&max_buildings=40000&encoding=gs26-bldg-v2`
(15,000 on phones) around the pad when 3D opens or the pad moves, with its own
credentials, and hands the reply to the view (`view.setBuildings(doc)`,
`view.setBuildingsEnabled(on)`; `window.__gs26_map3d_buildings`). The 3D
flight replay asks for the buildings around its track the same way (radius:
the track's reach plus 500 m, 1.5–6 km; `replay_extras.buildings`, also
embedded in a standalone replay file up to 3 MiB).

```json
{"available": true, "format": "gs26.buildings", "version": 1, "encoding": "gs26-bldg-v2-base64",
 "tile_zoom": 15, "extent": 4096, "lat_deg": 42.7004, "lon_deg": -77.1941, "radius_m": 1500.0,
 "buildings": 3, "truncated": false, "appearance_tiles": 2, "tiles": [{"x": 9357, "y": 12077, "count": 2, "data": "R1NCMg…"}],
 "source": "…", "attribution": "Buildings: © OpenStreetMap contributors", "license": "…"}
```

`encoding` is `gs26-bldg-v2-base64` when the station has appearance to offer
(contract fixture `buildings/area-v2`) and `gs26-bldg-v1-base64` from a
station that predates it (`buildings/area`, no `appearance_tiles`); the view
reads both. Each tile's `data` starts with its kind:

- `GSB1` (`gs26-bldg-v1`): varint count, then per building varint top and
  base (decimetres above ground), varint point count and zigzag-varint
  `(dx, dy)` deltas in tile units (0..`extent` across the tile, x east, y
  south).
- `GSB2` (`gs26-bldg-v2`): the same, then one appearance record per building
  in order: a flags byte, one byte for each field whose bit is set (bit 0
  type, 1 levels, 2 roof levels, 3 wall material, 4 roof material, 5 roof
  shape) and three bytes R, G, B each for bit 6 (wall colour) and bit 7 (roof
  colour). The codes are 1-based positions in these lists (`buildings.js`
  `KINDS`, `WALL_MATERIALS`, `ROOF_MATERIALS`, `ROOF_SHAPES`):
  - type: house, residential, commercial, industrial, civic, religious,
    outbuilding, farm, parking, greenhouse, roof;
  - wall material: brick, concrete, glass, metal, wood, plaster, stone;
  - roof material: tiles, concrete, metal, asphalt, slate, glass, grass,
    wood, gravel, stone, thatch;
  - roof shape: flat, gabled, hipped, pyramidal, skillion, dome, gambrel,
    mansard, half-hipped, round, onion, cone, saltbox, sawtooth.

A v2 reply mixes both kinds: tiles downloaded before the station kept
appearance stay `GSB1` until that area is downloaded again. With no bundle on
the station (or outside its high-detail regions) the reply is
`{"available": false, "reason", …}` or has no tiles, and nothing is drawn.
`GET /api/terrain/status` adds `buildings: {available, buildings,
appearance_tiles, …}`. The station also serves one raw tile at
`GET /buildings/15/{x}/{y}.bin` (`?encoding=gs26-bldg-v2` for `GSB2`; 204
when none).

`station_ui/rendering/three/buildings.js` (served at
`/assets/three/buildings.js`; the 3D flight replay and the standalone replay
file use the same module):

- **Walls** get a facade from one texture array generated in the page (16
  layers of 128 px; nothing is downloaded or shipped as an image): brick,
  concrete, glass, metal, wood, plaster and stone with windows, and plain,
  shed and barn walls without. The wall material picks it; without one the
  type does (houses: wood, plaster or brick; offices: glass, concrete or
  brick; industrial: shed, metal or concrete; and so on), and without a type
  the size (towers of 25 m and more: glass or concrete; large low buildings:
  sheds; small ones: houses), chosen steadily per building so neighbours
  differ. The colour tag tints it (else the facade's own colour, ±8 % per
  building); window glass and frames are never tinted. The texture repeats
  once per storey up (the level count, else about 3.2 m) and once per window
  bay across (3–4 m, a whole number per wall), so windows keep their size.
- **Roofs** show the satellite imagery the ground is draped with: each roof
  point is projected by its position into the terrain's own near or far
  imagery texture (no second copy). Where that texture has no tile (or there
  is no imagery) the roof shows its material texture tinted with its colour
  (untagged: asphalt shingles on pitched roofs, a light membrane on flat
  ones). `roof:shape` gabled, gambrel, saltbox and round are built as gabled,
  hipped, half-hipped and mansard as hipped (four-cornered convex
  footprints), pyramidal, dome, onion and cone as pyramidal (convex, up to 12
  corners); untagged four-cornered houses, farm buildings and churches under
  600 m² are gabled. The roof is `roof:levels` × 3 m high, else a ~30° pitch,
  leaving at least 2 m of wall; other shapes stay flat.
- Lit by the scene's sky and sun (`TERRAIN_LIGHT`, the ground's light) and
  fogged like the ground; one material and one draw call per z15 tile; the
  base on the lowest terrain under the footprint and rebuilt when the terrain
  loads. Tiles within 4.5 km of the view centre (3.5 km on phones, less when
  zoomed in) are drawn, built lazily nearest first, six per frame; tiles
  beyond twice that are freed; the layer hides when the camera is farther
  than 16 km (12 km on phones) and when the switch is off.

No attribution is drawn on the map; the About page lists the station's
credits (`GET /api/credits`). The 3D flight replay, which may be a file
opened with no station, adds the buildings' attribution ("Buildings: ©
OpenStreetMap contributors") to its note under the scene.

### `GET /api/credits`

```json
{"version": 1, "credits": [{"id": "buildings", "kind": "map_data", "name": "…", "text": "Buildings: © OpenStreetMap contributors",
  "url": "https://www.openstreetmap.org/copyright", "license": "Open Database License (ODbL) 1.0"}]}
```

No permission. `kind` is `map_data` or `software`; `url` (http(s) only is
linked) and `license` are optional. The About page lists map data first, then
the station's software, in the station's order; entries without a name or
text are skipped. When no station answers, the section is not shown. The
phone relays the same list, in the same order, to the watch apps with the
map tiles (`docs/watch-companion.md` "Map background"), which show it in
their settings instead of a credit on the compass map.

### Flight phases

Phases are the station's (CONTRACT vocabulary `pad`, `boost`, `coast`,
`drogue`, `main`, `landed`; `apogee` is an event), from its flight states and
the FC's detailed phase. Segments are `[start_ms, end_ms)` (a boundary point
belongs to the phase that starts there; the last segment also holds its end,
and `end_ms: null` means it is still going). Events are `liftoff`, `burnout`,
`apogee`, `drogue`, `main`, `landing` with `t_ms` and, when the track covers
that time, `latitude`, `longitude`, `altitude_m`.

- `GET /api/recordings/{id}/replay/trajectory` adds `phases`, `events` and a
  `phase` on each point (absent before the first known state).
- Optional fields in live and saved trajectory documents: an event's
  `label` (its name on the timeline; else the kind in words) and `detail` (the
  station's message), events of other kinds than the six above (drawn as marks, an
  abort in red). GroundStation26 sends `abort` ("Abort"), `igniter_attempt`
  ("Igniter fire sent"), `igniter_current` ("Igniter current seen"),
  `igniter_no_current` ("Igniter: no current" / "Igniter: current not checked") and
  `fallback` ("Thrust fallback: predicted curve"), each with a `label` (fixture
  `flight-phases/live-events`); a local replay of a bundle derives the same from its
  states and messages.
  a point's `velocity_ned` (GPS velocity north/east/down m/s; the speed readout) and
  the document's `t0_ms` (T-0; else the `liftoff` event). The page names nothing
  itself.
- `GET /api/flight_phases` (live): `{"source": "live", "window_start_ms",
  "current_phase", "phases", "events", "source_sender_id", "points":
  [{timestamp_ms, latitude, longitude, altitude_m, phase}], "sampled"}`, the
  current flight's rocket track (RF fixes, else FC; at most 2,000 points). The
  UI polls it every 2 s while the map is shown and draws it on the 2D map
  (`window.setGroundMapFlightTrack`) and the 3D view (`gs26-flight-track`
  event). An offline replay bundle serves the same document from its
  `derived/trajectory.json` up to the replay position.

Palette (the live 2D and 3D views and their legend): pad `#94a3b8`, boost
`#f97316`, coast `#facc15`, apogee marker `#ffffff` with a dark outline,
drogue `#38bdf8`, main `#22c55e`, landed `#a78bfa`, unknown `#64748b`.
Predicted plan tracks use the same colours dashed at 55 %; loss-of-signal
predictions are pink `#f472b6`; search swaths green `#22c55e` at 30 %, the
uncovered landing area red `#ef4444` at 25 % (flight-predict CONTRACT.md).
The 3D view reads `window.__gs26_map_overlays` and the `gs26-map-overlays`
event (MapOverlay arrays) and the station markers (`gs26-map-stations`).

### Terrain module (`terrain.js`)

`loadTerrain(T, origin, opts)` → `{group, heightAt(x, z), source, attribution,
ready, imagery, dispose()}`; `source` is `dem`, `flat-imagery` or `generic`, and it
never throws. `imagery` is the imagery textures for the buildings' roofs (near
first: `{plan, xf, texture, attached}`, `xf` mapping local x/z to the texture's
uv; texels with no tile drawn are half transparent). `opts`: `extent_m`,
`fetchJson(path)`, `fetchImage(path)` or `fetchTile(z, x, y)`, `bundle:
{heightmap, nearHeightmap, tiles: {"z/x/y": Blob|bytes|image}, offline}`
(`nearHeightmap`: a finer heightmap of a quarter-side block, used when its
centre and extent match: the centre block, or with a clipmap any block on the
grid), `clipmap` (an `ImageryClipmap`: the ground's materials draw its levels,
the near texture is left out and `result.setNear(doc)` /
`result.nearCentreFor(x, z)` move the finer DEM), `maxTriangles` (default 60,000), `maxTextureSize` (default 2,048),
`maxTiles` (36 per texture), `maxImageryZoom` (17), `fetchTileBytes(z, x, y)`
(the encoded tile, null when the station has none: tiles then go through
`tileCache`, keyed with `cacheVersion`), `previousImagery`. Also exported:
`TileCache` / `tileCache` / `TILE_CACHE_BYTES`, `ImageryClipmap` / `CLIPMAP` /
`clipmapLayout` (where its levels go for a camera; `upload(renderer)` copies
waiting tiles into its textures, called each frame before drawing), `patchGround`
/ `outerBlend` / `OUTER_BAND` (the ground shader's levels, outer blend and tone),
`TONE` / `toneGridOf` / `toneOf` / `toneFit` (the tone match), `FAR_FIELD`, `farRings`,
`drawImagerySource`,
`groundOffset(positions, heightAt)` (the vertical shift that puts a track's
lowest point on the ground, at most 300 m), `decodeHeightmap`,
`terrariumHeight`. Bounds: a 129 × 129 grid (32,768 triangles), with the near
grid 30,720 more (its 129 × 129 replace the inner 32 × 32 cells), plus a
4,608-triangle far field to 300 km following the Earth's curvature (`FAR_FIELD`:
a middle ring and a horizon ring, each with its own coarse imagery texture of
at most 36 and 16 tiles and 1,024 px); on the grid the whole square's texture
(at most 36 tiles and 2,048 px) and either the clipmap's four 1,024 px levels
(the 3D map, and the replay with a live tile source) or, without one, the inner
quarter's texture at a finer zoom (at most 64 tiles, 2,048 px); the textures load
coarsest first and each one's tiles nearest-first, four at a time, after the
mesh is shown. `opts.previousImagery` (`result.imagerySources()` of the ground
shown before) is drawn into the new textures first, and `result.ready`
resolves the tiles drawn per texture (near, far, middle ring, horizon ring). The view
renders only when something changes, at a pixel ratio of at most 1.5. The
ground is lit by a sky light and a low sun from the south-west, 35° up
(`TERRAIN_LIGHT` in `terrain.js`, used by `map-3d.js` and the 3D flight
replay once its terrain is up): flat ground shows its imagery at the same
brightness as before, and a slope turned 10° towards or away from the sun is
about 13 % brighter or darker, so hills read across the map, not only on the
horizon. Heights are never exaggerated: ground with little relief (a 6 km
square at UB North spans 14 m in the station's z11 DEM) looks flat, as it is.
The station's own replies for UB North (`tests/fixtures/terrain-live/`: the
12 km square at z11, 172.2–216.0 m, and its inner 3 km at z13, 173.3–186.5 m)
are drawn with exactly that relief: 43.8 m in the 12 km mesh and 13.2 m in the
near mesh, each sampled DEM value within 0.1 m of the drawn ground
(`tests/map-3d-view-browser.mjs`, section 3c). At true scale 13 m over 3 km is a
slope of about a quarter of a degree, which neither the eye nor the sun's
shading picks out; the relief is there, not lost.
Checked in the mountains as well (December 2026, Yosemite Valley and Mount
Washington, the station's own heightmaps from the public DEM, rendered by this
view in headless Chromium at phone and desktop size): the scene is metres on
every axis (1,000 m up is 1,000.000 units; 1,000 m east or north of the pad is
1,000.06–1,000.19 units, the grid frame's sea-level radius against the pad's
altitude), there is no vertical exaggeration and no datum offset (the drawn
ground's mean difference from the source is under 0.1 m), and named points
match their documented heights to within the grid's resolution: Half Dome
2,686.0 m drawn (documented 2,694.1 m) and Mount Washington 1,915.3 m
(1,916.6 m) from the 23 m inner grid, valley floors within 1–4 m; the 94 m
outer grid rounds summits off by 10–50 m until the inner grid is over them.
`heightAt` (markers, the camera's floor, the track's ground offset) follows the
drawn mesh to within a millimetre: the grid's vertices are where their lat/lon
are on the sphere, not a regular grid in local metres (up to 5 m apart near the
square's corners, 12.6 m of height on Yosemite's cliffs when it assumed a
regular grid). Two known limits: the finer block's edge is put on the coarse
surface, so on a cliff the ground changes from the 94 m to the 23 m surface
within one fine cell (up to about 100 m of height on Half Dome, 14 m on Mount
Washington; no gap, no offset), and past the 12 km square the far field is the
square's mean edge height following the Earth's curvature, not terrain: in the
mountains the square stands above or sits below it at its edge.
The app's log line for each heightmap gives its zoom, relief, coverage and
`exact` (the station's `exact_fraction`: the share of samples from tiles at
that zoom; the rest came from coarser cached tiles and are smoother).

Tests: `tests/terrain.test.mjs` (true scale: a 2,000 m synthetic cone at
60° N is drawn 2,000 m tall with a vertex exactly at its summit and slopes,
where the station's grid frame puts it; the near grid and its seam, the imagery
slots, the clipmap's layout, whole-tile moves and fetches, wrapped slots and
uploads a few a frame, clears first, the tone match, tile requests that never
answer given up and asked again, the finer DEM block
moved and stitched), `tests/map-3d-lod-browser.mjs` (an iPhone-sized low tilt:
the zoom at the bottom of the screen is at least the centre's, which is at least
the far ground's, in the view's state and in the pixels; without the clipmap
the order fails; small moves fetch nothing; only the station's zooms are asked
for; the finer DEM follows the camera without a crack; with Esri's two tones the
ground changes colour gradually from the bottom of the screen to the horizon,
no step where the square meets the middle ring, and the far ground has the near
ground's colour, which it does not without the tone match), `tests/buildings.test.mjs` (v1 and v2 decode, appearance choice, the
facade texture, walls, gables and pitched roofs, the roof imagery transform),
`tests/map-3d.test.mjs`, `tests/map-3d-browser.mjs` (synthetic buildings on
the terrain, the switch, far-out hiding, no on-map attribution, a track update
that deletes no shader program),
`tests/buildings-textured-browser.mjs` (the textured path in the 3D map and
the 3D flight replay: the shader compiles, roofs show the imagery and fall
back to their material, the near grid, the replay's light),
`tests/standalone-terrain-browser.mjs` (a standalone replay file with
buildings), `map_3d.rs`, `replay_terrain.rs`, `version_page.rs` and
`local_station/tests.rs`.

---

## Appendix: route index

Every backend route the frontend code uses, as `METHOD path`, grouped as in
section 5. WebSocket upgrades are listed as `GET`.

5.1 Session, discovery and connection

- `GET /api/auth/session`
- `POST /api/auth/challenge`
- `POST /api/auth/login`
- `POST /api/auth/logout`
- `GET /api/station/discovery`
- `GET /api/gps`
- `GET /tiles`

5.2 Live telemetry, history, alerts and notifications

- `GET /ws`
- `GET /api/recent`
- `GET /api/system/time`
- `POST /api/system/time`
- `GET /api/alerts`
- `POST /api/alerts/ack`
- `GET /api/alerts/reviews`
- `POST /api/alerts/reviews`
- `POST /api/alerts/history/clear`
- `GET /api/notifications`
- `POST /api/notifications/{id}/dismiss`
- `GET /api/messages`
- `GET /api/boards`
- `GET /api/network_topology`
- `GET /api/network_time`
- `POST /api/network_time`
- `GET /api/recording_status`
- `GET /api/i18n/catalog`
- `POST /api/i18n/translate`
- `GET /api/stream/raw/catalog`
- `GET /api/stream/raw`
- `GET /api/stream/raw/ws`
- `GET /api/admin/stream-tokens`
- `POST /api/admin/stream-tokens`
- `POST /api/admin/stream-tokens/{id}/revoke`

5.3 Layout, configuration, map and positions

- `GET /api/layout`
- `GET /api/diagrams`
- `GET /api/definitions/version`
- `GET /api/vehicle_visualization`
- `GET /api/map_config`
- `GET /tiles/{z}/{x}/{y}.jpg`
- `GET /terrain/{z}/{x}/{y}.png`
- `GET /api/terrain/heightmap`
- `GET /api/terrain/status`
- `GET /buildings/15/{x}/{y}.bin`
- `GET /api/buildings`
- `GET /api/credits`
- `GET /api/flight_phases`
- `GET /api/station_positions`
- `POST /api/station_positions`
- `GET /api/antenna/status`
- `GET /api/fc/launch-site`
- `PUT /api/fc/launch-site`
- `GET /api/station/settings/access`

5.4 Flight state, launch clock, sequences and GSE

- `GET /flightstate`
- `GET /api/launch_clock`
- `GET /api/fill_targets`
- `POST /api/fill_targets`
- `GET /api/auto_zero`
- `POST /api/auto_zero`
- `POST /api/auto_zero/launch/cancel`
- `GET /api/gse/status`
- `POST /api/gse/fill-mass-limit/ignore` (from `fill_mass_limit.switch.path`)
- `POST /api/gse/fill-mass-limit/reopen` (from `fill_mass_limit.reopen.path`)
- `GET /api/gse/config`
- `POST /api/gse/config`
- `POST /api/gse/abort/clear`
- `POST /api/gse/self-test-confirmation`
- `POST /api/gse/cold-flow/start`
- `POST /api/gse/cold-flow/release`
- `POST /api/gse/cold-flow/override`
- `POST /api/gse/qualification/reset`
- `POST /api/gse/overpressure/acknowledge`
- `POST /api/gse/sequences/pause`
- `POST /api/gse/sequences/resume`
- `POST /api/gse/sequences/cancel`
- `POST /api/gse/sequences/dump`
- `GET /api/gse/sequences/results/{backend_instance}/{reset_epoch}/{run_id}`
- `GET /api/safety/about`
- `GET /api/igt`
- `POST /api/igt/prepare`
- `POST /api/igt/confirm`
- `PUT /api/igt/settings`
- `GET /api/checklists`
- `POST /api/checklists`
- `POST /api/checklists/check`
- `POST /api/checklists/sign`
- `POST /api/checklists/resolve`
- `GET /api/checklists/sync`
- `GET /api/checklists/export`
- `GET /api/checklists/export.csv`

The app displays optional file details in **Ground Station → Motor** from `GET /api/station/motor-prediction` with ViewData permission. Its `setup` object can contain `grain`, `grain_source` (`record`, `setting`, `motor_file_default`) and `motor` with `name` and optional `sha256`. A 64-digit hexadecimal SHA-256 identifies the file. The panel displays its first 12 characters and offers the full digest for copying or disclosure. Empty fields are omitted. A nonempty `setup.refusal` appears above any supplied fields, even when a grain or file is present. The panel follows the settings even on refusal. **View file details** in Checklists opens and focuses this panel. Readers can also inspect these details.

The Motor model row uses the settings response’s `provider.label` and `program_version`, with `setup.provider_label` as a fallback for the name. The optional `program_release` and abbreviated `program_commit` identify the provider build separately from the file digest. The app can complete these from the same station and session’s cached `GET /api/station/simulator` response under `motor_provider` (older stations use `model`). Provider identifiers and any versions shared by the two responses must agree. The simulator sidebar name never supplies a build identity.

A selected checklist marked `required_before_launch` shows a short summary. **View file details** opens the Motor section directly when the details are available. Editing the checklist hides the summary. Reading these details leaves checklist progress and sign-off unchanged.

**Deleting saved data**

Only a current `editable` entry for `flight` / `delete_saved_data` in the
station's settings access list enables these controls. The station requires
an administrator. Each request carries 1–200 distinct `{kind,id}` items and
the `protected` and `accepted_fire` confirmations. A saved recording, event
capture or attachment uses `recording`. The other supported kinds are
`sim_run` and `fire_archive`. The station refuses `flightforge_run` because
FlightForge owns those files.

The first preview sets both flags to false. Plans include the record label,
bytes, files with relative paths and sizes, linked items marked `deleted` or
`kept`, any refusal and the reasons for extra confirmations. The preview's
totals cover only `would_delete` rows. Missing, overlapping and refused
selections must be corrected before proceeding. After confirmation the
app previews again with the approved flags. It stops if the effects have
changed. The station replans once more on execution. There is no atomic
preview token. Check `results` by kind and ID, including partial failures.
A lost response must never trigger an automatic repeat.

5.5 Commands, action policy and RRLS

- `POST /api/command`
- `GET /api/action_policy`
- `GET /api/rrls/control`
- `GET /api/rrls/status`
- `GET /api/board_abort`
- `POST /api/board_abort/refresh`
- `GET /api/watch/actions`

5.6 Boards, network health, recovery, SD and bench tools

- `GET /api/board-recovery/status`
- `POST /api/board-recovery/prepare`
- `POST /api/board-recovery/confirm`
- `POST /api/board-recovery/query`
- `POST /api/board-recovery/finish-without-absent`
- `POST /api/board-recovery/recover-station`
- `GET /api/board-config/status`
- `POST /api/board-config/resolve`
- `GET /api/actuator/plumbing/status`
- `POST /api/actuator/plumbing/query`
- `POST /api/actuator/plumbing/settings`
- `POST /api/actuator/plumbing/retraction-history/inspect`
- `POST /api/actuator/plumbing/retraction-history/reset`
- `POST /api/network-health/daq/sd/retry`
- `GET /api/radio/modem`
- `POST /api/radio/modem/check`
- `GET /api/radio/link_stats`
- `POST /api/radio/link_stats/read`
- `GET /api/radio/reject-test`
- `POST /api/radio/reject-test/start`
- `POST /api/radio/reject-test/stop`
- `GET /api/sd_download`
- `POST /api/sd_download/{board}/list`
- `POST /api/sd_download/{board}/start`
- `POST /api/sd_download/jobs/{id}/cancel`
- `POST /api/sd_download/fc/resume`
- `POST /api/sd_download/fc/stop`
- `GET /api/daq/dac`
- `POST /api/daq/dac/config`
- `POST /api/daq/dac/disable`
- `POST /api/daq/dac/preview`
- `GET /api/daq/dac/validation`
- `POST /api/daq/dac/validation`
- `GET /api/daq/dac/sweep`
- `POST /api/daq/dac/sweep`
- `POST /api/daq/dac/sweep/cancel`
- `GET /api/firmware-sim`
- `POST /api/firmware-sim/control`

5.7 Calibration

- `GET /api/calibration_config`
- `GET /api/calibration`
- `POST /api/calibration`
- `GET /api/calibration/kg50_input`
- `POST /api/calibration/kg50_input`
- `POST /api/calibration/mcp_vref`
- `GET /api/calibration/thermal_settling`
- `POST /api/calibration/capture_thermal_zero`
- `GET /api/calibration/long_zero`
- `POST /api/calibration/long_zero`
- `POST /api/calibration/long_zero/stop`
- `POST /api/calibration/long_zero/apply`

5.8 Recordings, replay, exports, reports and flight review

- `GET /api/recordings`
- `GET /api/recordings/csv`
- `GET /api/recordings/{id}/csv`
- `GET /api/recordings/{id}/file`
- `POST /api/data/delete/preview`
- `POST /api/data/delete`
- `GET /api/recordings/{id}/board_sd/{board}/{file}`
- `GET /api/recordings/store`
- `POST /api/recordings/snapshot`
- `POST /api/recordings/settings`
- `GET /api/recordings/report`
- `GET /api/recordings/{id}/replay`
- `GET /api/recordings/{id}/replay/window`
- `GET /api/recordings/flights`
- `GET /api/recordings/{id}/replay/flight`
- `GET /api/recordings/{id}/replay/context`
- `GET /api/recordings/{id}/replay/video`
- `GET /api/media-assets/recordings/{stream}/{file}`
- `GET /api/recordings/{id}/replay/overlays`
- `GET /api/recordings/{id}/replay/alerts`
- `GET /api/recordings/{id}/replay/layout`
- `GET /api/recordings/{id}/replay/trajectory`
- `GET /api/recordings/{id}/replay/export`
- `GET /api/recordings/{id}/bundle`
- `POST /api/recordings/import`
- `GET /api/vehicle/geometry`
- `GET /api/recordings/{id}/sd/sources`
- `GET /api/recordings/{id}/sd/sources/{sha256}`
- `POST /api/recordings/{id}/sd/imports`
- `PUT /api/recordings/{id}/sd/imports/{token}`
- `DELETE /api/recordings/{id}/sd/imports/{token}`
- `POST /api/recordings/{id}/sd/imports/{token}/download`
- `POST /api/board_sd/uploads`
- `GET /api/board_sd/uploads`
- `GET /api/board_sd/uploads/{upload_id}`
- `POST /api/board_sd/uploads/{upload_id}/attach`
- `DELETE /api/board_sd/uploads/{upload_id}`
- `GET /api/admin/upload-tokens`
- `POST /api/admin/upload-tokens`
- `POST /api/admin/upload-tokens/{id}/revoke`
- `GET /api/ingest/live/{board}` (`HTFP`: the stream status card)
- `GET /api/recovery`
- `POST /api/recovery/reached`
- `GET /api/recovery/export.{kind}`
- `GET /api/recovery/export.csv`
- `GET /api/recovery/export.json`
- `GET /api/flight_review/live`
- `GET /api/flight_review/recording/{id}`
- `GET /api/flight_review/recording/{id}/{kind}`
- `GET /api/burn_reports`
- `GET /api/burn_reports/{id}`
- `GET /api/fire_archive`
- `PATCH /api/fire_archive/{id}`
- `GET /api/fire_archive/{id}/thrust`
- `GET /api/launch_weather`
- `PUT /api/launch_weather`
- `GET /api/apogee_planner`
- `PUT /api/apogee_planner/settings`
- `POST /api/apogee_planner/compute`
- `POST /api/apogee_planner/apply`
- `POST /api/apogee_planner/weather/fetch`
- `POST /api/apogee_planner/sim_environment/apply`
- `POST /api/apogee_planner/calibrate_flight`
- `POST /api/apogee_planner/ork`
- `DELETE /api/apogee_planner/ork`
- `GET /api/flight_plans`
- `POST /api/flight_plans/run`
- `GET /api/flight_plans/{id}`
- `DELETE /api/flight_plans/{id}`
- `GET /api/flight_plans/{id}/csv`
- `GET /api/flight_plans/{id}/json`
- `GET /api/flight_plans/{id}/bundle`
- `GET /api/sim/catalog`
- `GET /api/sim/runs`
- `POST /api/sim/runs`
- `GET /api/sim/runs/{id}`
- `PATCH /api/sim/runs/{id}`
- `POST /api/sim/runs/{id}/stop`
- Saved runs use the shared saved data preview and deletion routes.
- `POST /api/sim/runs/import`
- `GET /api/sim/runs/{id}/json`
- `GET /api/sim/runs/{id}/csv`
- `GET /api/sim/runs/{id}/bundle`
- `GET /api/sim/settings`
- `PUT /api/sim/settings`
- `POST /api/sim/presets`
- `GET /api/sim/progress`
- `POST /api/sim/progress/{id}/cancel`
- `GET /api/sim/targets`
- `PUT /api/sim/targets`
- `DELETE /api/sim/targets`
- `GET /api/sim/flight_setup`
- `POST /api/sim/flight_setup`
- `GET /api/sim/compare`
- `GET /api/flightforge/worker`
- `GET /api/flightforge/refines`
- `POST /api/flightforge/refines`
- `GET /api/flightforge/refines/{id}`
- `DELETE /api/flightforge/refines/{id}`
- `POST /api/flightforge/refines/{id}/manual`
- `GET /api/flightforge/refined`
- `PUT /api/flightforge/refined`
- `DELETE /api/flightforge/refined`
- `GET /api/flightforge/flights`
- `POST /api/flightforge/flights`
- `GET /api/flightforge/flights/{id}`
- `GET /api/flightforge/flight_form`
- `GET /api/flightforge/motor_refines`
- `POST /api/flightforge/motor_refines`
- `GET /api/los_prediction`
- `PUT /api/los_prediction/settings`
- `POST /api/los_prediction/simulate` (legacy service, unused by Replay)

5.9 Station settings, modes, system and administration

- `GET /api/station_mode`
- `GET /api/station-modes`
- `POST /api/station-modes/prepare`
- `POST /api/station-modes/confirm`
- `GET /api/mission-settings`
- `GET /api/mission-settings/conflicts`
- `POST /api/mission-settings/resolve`
- `GET /api/account/client-settings/watch`
- `POST /api/account/client-settings/watch`
- `GET /api/system/power`
- `POST /api/system/power`
- `GET /api/admin/users`
- `POST /api/admin/users`
- `POST /api/admin/users/create`
- `POST /api/admin/users/delete`
- `GET /api/admin/physical-panel`
- `POST /api/admin/physical-panel`
- `GET /api/admin/physical-panel/press-test`
- `GET /api/admin/sequence-access`
- `POST /api/admin/sequence-access`
- `GET /api/station/pairing`
- `POST /api/station/pairing/start`
- `POST /api/station/pairing/confirm`
- `POST /api/station/pairing/cancel`
- `POST /api/station/pairing/unpair`
- `GET /api/pairing/device-kinds`
- `POST /api/pairing/device-codes`
- `GET /api/pairing/device-codes/{id}`
- `POST /api/pairing/device-codes/{id}/cancel`

5.10 Proximity lock

- `GET /api/proximity`
- `POST /api/proximity/report`
- `PUT /api/proximity/settings`
- `POST /api/proximity/override`
- `POST /api/proximity/override/end`
- `POST /api/proximity/dismiss`
- `POST /api/proximity/ignore`
- `POST /api/proximity/ignore/end`
- `GET /api/recovery_search`
- `POST /api/recovery_search/start`
- `POST /api/recovery_search/stop`
- `PUT /api/recovery_search/settings`
- `POST /api/recovery_search/opt_in`
- `POST /api/recovery_search/track`
- `DELETE /api/recovery_search/tracks[?user=<id>]`

5.11 Firmware update

- `GET /api/firmware/targets`
- `GET /api/recordings/{id}/firmware`
- `POST /api/firmware/flash/{board}`
- `GET /api/firmware/updates/{id}`
- `POST /api/firmware/updates/{id}/cancel`

5.12 Media, streams, programme and voice

- `GET /api/live_streams`
- `POST /api/live_streams/control`
- `POST /api/video/streams/{id}/start`
- `POST /api/video/streams/{id}/stop`
- `GET /api/studio`
- `POST /api/studio/layouts`
- `GET /api/studio/main-stream`
- `POST /api/studio/main-stream`
- `GET /api/studio/main-stream/history`
- `POST /api/studio/scenes`
- `POST /api/studio/take`
- `GET /api/dashboard_status`
- `GET /api/stream-roles`
- `POST /api/stream-roles`
- `GET /api/video/transcode/hosts`
- `POST /api/video/transcode/hosts`
- `GET /api/media-assets/recorded-vehicle/state`
- `POST /api/media-assets/recorded-vehicle/control`
- `GET /api/voice/ws`
- `GET /media`
- `GET /radio`
- `GET /api/media-assets/program`
- `GET /api/media-assets/recorded-vehicle`
- `GET /api/media-assets/streams/{id}`
- `GET /assets/models/gse-site.glb`
- `GET /assets/model-viewer.min.js`

5.13 Watch companion and watch direct link

- `POST /api/auth/watch-token`
- `POST /api/auth/watch-token/revoke`
- `GET /api/watch/status`
- `POST /api/command`
- `GET /tiles/{z}/{x}/{y}.jpg`

## Configured station preferences

Settings uses the established authenticated `GET /api/station/parameters` and `PUT /api/station/parameters` routes for the station-defined `site.` namespace. The server selects the category and supplies stable IDs, display labels, units, bounds and choices. The access entry is `parameter:<id>` in `GET /api/station/settings/access`. A read-only account can open a listed preference without gaining access to the other controls in its category.

On this catalog, `revision` identifies the saved values and `schema_revision` is an opaque string for the definition. The editor preserves both revisions from the start of a draft. A definition can use `type: "number"` or `"integer"`, with optional `choices: [{"value":5,"label":"Compact"},{"value":10,"label":"Expanded"}]`. The two-state form uses `control:"boolean"`, integer 0 and 1, and labels supplied with its two choices; it is the same on/off switch as an ordinary row, showing the current choice's label, and flipping it only stages the value for Save. Numeric values identify options even if their labels match or their order changes. The app shows an optional `saved_value_error` alongside the station's current value if an older stored override no longer applies. A missing revision, malformed description, explicit `schema_error` or unknown control makes the new form read-only. Existing built-in rows remain available through their original contract.

A user-initiated write looks like `{"expected_revision":4,"expected_schema_revision":"bench-a","values":{"site.display_rows":10}}`. Only changed preferences are included. A value of `null` restores the default. The station checks permission, allowed values and both revisions atomically. The app retains the complete HTTP refusal and reloads the authenticated catalog after a successful write. A background read started earlier cannot replace this confirmed response. A failed refresh preserves the last values with editing disabled. Only a matching read-back confirms the change. A hidden Settings page sends no new preference requests.

The existing source picker under Loadcells uses optional display metadata on its `fill_source` access entry from `GET /api/station/settings/access`. The entry's `label` names the field, `help` is optional plain text, and each `choices` item carries a string `value` and a display `label`. A unique matching value can rename an option that the app already supports. Extra options, duplicate matches and blank names leave the supported list and its fallback labels intact. The view never uses these descriptions to select a value or grant access.

### Condition display and board-outage review

The optional `active_display_occurrence_ids` in `GET /api/alerts/conditions` and the corresponding WebSocket snapshot identifies the current active rows the station selects for display. Known secondary warnings stay in the condition journal. Every active error, unknown condition and independent warning stays visible. An older, disconnected or inconsistent snapshot leaves all active conditions visible. A separate source awaiting evidence does not invalidate a current selection for an evaluated row. A record listed as awaiting its own evidence remains visible, with no outage association. The Warnings page and header use the same newest visible event for Clear warnings.

The app refuses a condition snapshot with more than 26 `evaluated` or `awaiting_evidence` keys or more than 1,026 records (the station's `MAX_KEYS` and `2 * 500 + MAX_KEYS`, from the station's `alerts/condition-limits` contract fixture; a test fails when they differ) and then shows every alert view as unconfirmed. The keys include `safety_types_not_urgent:<board>` warnings for GB, DAQ, AB, VB, PB, RF and FC, shown like any other condition.

Optional `outage_ack_targets` entries carry `condition_authority`, `condition_occurrence_id`, `outage_authority`, `outage_occurrence_id` and the outage’s `source`. The app joins both active, evaluated records and the current `GET /api/alerts/disconnections` row. The administrator’s explicit confirmation uses the board outage identity and records the existing review note. The related error retains its severity and text; once acknowledged its alert indication (blinking) stops on every device and it leaves the status card count. Only a note from the current station run (`acknowledgement`) quiets it; after a restart `earlier_acknowledgement` is shown as history and the restored row alerts until a fresh note. Device-only outage acknowledgements are keyed by the station run too. An older response without links can still offer review directly on an identified offline warning.

A row the station restored from before a restart keeps the identity it was raised with: its `authority`, and the `outage_authority` of its self-link, are the earlier session's, not the snapshot's. The app matches a target against the outage record's own authority, so a restored Valve Board error (`state: "unknown"`, `cause_id: "board_offline:VB"`) offers the administrator's Acknowledge. While the snapshot awaits evidence only for keys that already have a State unknown row (`complete: false`), those rows are the items: the gap does not add a separate warning, and the Errors page shows no "not confirmed" note. Once acknowledged (outage note or shared review) the error stays listed on the Errors page as acknowledged, but leaves the Errors count and no longer holds the Attention status. The station leaves out of its served view a restored row about a board not heard since its start, and the Valve Board tank pressure error while that board is not connected and nothing needs it (GroundStation26 `docs/backend-contract.md#boards-not-connected`); the board then reads Not connected (grey) on the board views.

### Shared alert reviews

Acknowledge (active or State unknown) and Dismiss (resolved) on a station condition row apply to every connected device. The app posts `POST /api/alerts/reviews` and the station stores who, when and which occurrence, then sends the WebSocket hint `AlertReviewsChanged`; every client rereads `GET /api/alerts/reviews` (also on each connection and each change of the listed occurrences) and shows "Acknowledged by NAME · time", stops that item's attention, or drops the dismissed resolved row. A recurrence is a new occurrence and alerts again. Only an account with the Actions permission (`send_commands`, read live from `GET /api/auth/session`, so the control appears or disappears without a reload when the permission changes) is offered Acknowledge or Dismiss, on condition rows, the Errors tab Acknowledge, Clear warnings, Dismiss resolved, a board Abort's Dismiss and a device-only board outage acknowledgement; a viewer with viewing data alone sees the rows, counts and attention without these controls, and the station refuses its review (403 `actions_required`) or shared acknowledgement (`POST /api/alerts/ack`, 403). The review is recorded on this device first; it is shared unless the client setting "Keep my own dismissals local" is on, the station has no route (404), or `can_review` is false, or the row is a board outage and `can_review_outages` is false. Board outages linked by `outage_ack_targets` keep their acknowledgement on `POST /api/alerts/disconnections`. "Remote Alert Acknowledgements" off makes this client ignore other viewers' reviews. Items about this client's own link to the station (Station connection notice, a warning) are never sent and stay dismissible on this device for every user. Acknowledging writes an audit row only: no command and no station state change. A review counts only in the station run it was made in (`run_authority` equal to the snapshot `authority`; the app also keys its own device reviews by that run), so after a restart a restored State unknown row blinks until it is acknowledged again. Attention is counted directly over the records: an active or unknown row blinks unless it is acknowledged, matched to a dismissed board Abort or a lower-priority duplicate. A review covers the occurrence only at the version it names: each record carries `change`, a counter the station moves on every `state` or `message` change (0 from an older station), and the app posts the `change` it displayed (`{"authority","occurrence_id","action","change"}`). The station refuses a version that is not current, or a request without one, with 409 `occurrence_changed`; the app then shows "This alert changed. Check it again before acknowledging." and rereads the reviews. A review covers a row only while `review.change == record.change`, for station and device reviews alike (a device review is keyed by the version, its time is display only); no clock is compared. After a change the row counts and blinks again and offers Acknowledge at the new version; each version keeps its own first reviewer. The status card counts only items without a station-shared acknowledgement (a shared review, which has a reviewer, or a station outage note); a review kept on this device stops the blinking but stays counted. A shared acknowledged warning or error leaves the Warnings or Errors count (each block hides at 0) and does not hold the Attention status, which returns to its normal label once only acknowledged items remain (`occurrence_reviews::card_counts`, `status::needs_attention`).

The [synthetic outage snapshot](../tests/fixtures/valve-board-outage.json) shows both records from the station status publisher. The error appears in `active_display_occurrence_ids`, and its acknowledgement target identifies the offline warning. Both occurrences remain in `records`.

### Recorded video in saved replay

See [Replay cameras](replay-cameras.md) for source selection and synchronization. The shared cursor controls playback, speed and seeking. Gaps use half-open clip intervals. An operator may check several archived sources together. Legacy stations without the index show the read refusal. A local bundle uses only its own video clips. Invalid assets, changed accounts or stations, unsupported clips and incomplete coverage leave the recorded data views usable.

### Recorded system diagrams

`GET /api/recordings/{id}/replay/context` may include a `diagram_catalog` with
`diagrams` in the existing System overview schema and an `origin` of `capture`,
`export`, or `mode_template`. For example, `{"diagram_catalog":{"origin":"capture","diagrams":[]}}`
declares an empty catalog. A legacy capture with a recognized explicit mode can use
the matching app template. An inferred or unsupported mode leaves the diagram unavailable.

The player uses the recording's paginated replay windows and frozen upper ID.
Each observation must belong to the requested recording and be dated at or before
the cursor. Fields with ambiguous senders, missing observations, or expired values
are reported as unavailable. Returning to an earlier time also rewinds the diagram.

The saved recording context may also include a `configuration_id` string, for
example `{"configuration_id":"Register revision B"}`. The viewer shows that label
from the selected recording. An absent or blank label is shown as “Not recorded”.

## Settings and the Actions interlock; settings confirmation

Settings are not behind Actions. A setting needs only the account's
permission to change it (the station's `requires` in
`/api/station/settings/access`); Actions Disabled (the header toggle) and the
station's software buttons lock only commands. The station still refuses a
setting for real safety reasons and the app shows that reason (inputs,
the DAQ reference and the calibration while a fill/launch sequence is active
or its state is unknown; automatic zero during fill or launch; a fill source
change during a fill or zero capture; a capture or recording in progress).
Kept behind Actions because they move hardware or change what a running
sequence does: the operating mode change and the ground-test toggles.
"Save fill targets", "Set as fill targets" and "Save GSE configuration" (GSE
sequences and limits) need only command permission (`send_commands`, the
station's `requires` for `fill_targets` and `gse_config`) in a quiet ground
phase: the station's `MissionPhase` is Startup, Idle or Landed, not aborted and
without `fill_activity` (`mission_phase::settings_gate`). Otherwise they keep
the Actions unlock (Actions Disabled off and, for the fill targets, the
station's software buttons when the layout's
`fill_targets_require_actions_enabled` asks for it), and the reason names why,
one each: "A sequence is running" (Fill, which covers GSE work and a loaded
vehicle), "The vehicle is aborted", "Launch or flight is under way", or "The
station's phase is not known yet", followed by ": unlock Actions (header
toggle) to save." The phase is forgotten (unknown) on a websocket disconnect, a
new websocket epoch and a station (base URL) change. Saving still asks first
(`fill_targets`, `gse_config` in the confirm dialog below; "Set as fill
targets" in the planner's own dialog); an open dialog closes when the gate
changes, and after it is confirmed the app checks the phase and the unlock
again before posting. It sends no command.

Both sides enforce it. The app posts `"actions_unlocked": true` only while the
unlock is on. Actions Disabled is a client-side toggle, so the station trusts
the flag for it; what it can see it checks itself. The station
(`gse::quiet_ground_refusal`) decides from its own flight state and GSE work,
not the published phase (a HITL fill counts as running although HITL
publishes `fill_activity: false`, and so does a misfire with the tank loaded,
qualification stage Fire), and refuses a target change or a GSE configuration
save outside a quiet phase without the flag; a fill-target change with the
flag also needs the station's software buttons on when the layout's
`fill_targets_require_actions_enabled` asks (409 "The station's software
buttons are off: …"). Refusals are 409 with the reason as text, shown by
the app as "Fill targets save failed: HTTP 409: …". "Set as fill targets" goes through the planner's own station gate
(`apply_refusal`). The station keeps its other refusals: a GSE configuration
save during an active GSE sequence or Cold Flow (409 "Stop the active sequence
before editing GSE configuration"), either save while board recovery closes
operator admission, and a fill source change during a fill or zero capture.

A setting that matters asks first. `settings/setting_confirm.rs` is the one
place: station settings declare `confirm` and `affects` in the access list,
app-local settings in its `LOCAL` table (per-device display preferences:
`none`, they apply at once). The dialog names the setting, the old and the
new value and what it affects. Cancel is the default (focused) button; the
confirm button answers only a pointer (`PointerConfirm`: not focusable, no
click handler), so Enter, Space or a keyboard shortcut never confirm. After
the station accepts the change the app posts
`/api/station/settings/confirmations`. Tests fail when a setting the app asks
about, or a served row, has no declared level.

## Main stream

Stream Manager reads `GET /api/studio/main-stream`. A supported station supplies the current `live` value, its process `instance_id`, the latest numeric `revision`, and the last recorded change with the operator and station time. The manager confirms Start or Stop before the app posts the intended state and both original stamps. Opening the manager or its audience link only reads the station.

The audience page stays at the same programme address. While stopped it displays “Stream coming soon” and the station’s optional programme logo. It stops its video, data-scene and audio presentation. A station refusing or losing the session shows an unavailable state. An older station can continue to supply its existing programme. The receiving application never starts an external broadcast on its own.

## Launch weather

The apogee planner's Launch weather card (Settings › Ground Station › Flight)
reads `GET /api/launch_weather` when it is shown and after each save; it has
no timer. GroundStation26 `docs/launch-weather.md` describes the station side.
Advisory only: the plan feeds predictions (the planner, Simulator runs), never
Launch, ABORT, valves or commands.

- `plan`: null or `{time, time_zone?, site, overrides}`. `time` is RFC 3339 with
  its offset; the app builds it from the date and time typed and the device's
  offset for that date (a loaded plan keeps its own offset until its date or
  time is changed) and sends the device's IANA zone name when it knows it.
  `site` is `{saved}` (one of `saved_sites`) or `{latitude, longitude,
  altitude_m}`. `overrides` `{temperature_c, pressure_psia, wind_m_s,
  wind_from_deg, relative_humidity_pct}`, each null or a typed value.
- `places` (`launch_site`, `pad`, `ground_station`, `rocket`, each null or
  `{label, latitude, longitude, altitude_m, …}`) fill the place select with
  the station's labels; a null place or one without `altitude_m` is a disabled
  option that says why ("not saved", "no position", "no altitude").
- `weather`: null without a plan, else `{plan, hour_utc, place, altitude_m,
  endpoint, service, model, valid_time, fetched_ms, status, note, conditions,
  wind_profile, wind_profile_note, …}`. The card shows `status` as a badge and
  `label` as sent, `note` as a warning while `status` is `offline`, `failed`,
  `disabled`, `out_of_range`, `stale_cache` or `pending`, each value of
  `conditions` with its `source` (`typed`, `weather_service`,
  `standard_atmosphere`, …) and the `wind_profile` rows (`height_agl_m`,
  `speed_m_s`, `from_deg`) with `wind_profile_note`.
- `limits` (`[min, max]` per typed value and `altitude_m`, metric) check the
  typed fields before saving; the station checks again.
- `rules` (`service`, `forecast_days_ahead`, `archive_after_days`, `sent`) and
  `advisory` are shown as sent (the rules behind the card's (i)).
- `can_edit` false: no inputs or buttons; the card says the change needs
  `edit_permission` (in words).
- `PUT /api/launch_weather` `{expected_revision, plan}` (`plan` null clears):
  the answer is the view. A refusal (400, 403, 409) shows the station's
  `error` and the card reads the view again.
- `GET /api/launch_weather/places` is not read by the app (the view carries
  the same `places`); FlightForge's station client reads it.

Contract fixtures: `launch-weather/view-empty`, `view-archive-typed`,
`view-out-of-range`, `places`.
