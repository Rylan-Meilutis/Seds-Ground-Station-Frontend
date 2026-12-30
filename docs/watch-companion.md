# Watch companion (Apple Watch and Wear OS)

Companion apps that show a dashboard, configurable data cards, an Actions
tab with every watch action the station offers, an auto-cycle page and a
recovery compass (over a station map background). Both watch apps arrange
them as a few horizontal tabs that each scroll or page vertically (see
"Watch tabs"; Wear OS differences in "Wear OS tabs").

```
Apple Watch ──WatchConnectivity──┐
                                 ├─ phone app ──HTTPS/WS (existing session)── GroundStation or RRLS
Wear OS watch ──Wear Data Layer──┘                                                  │
      │                                                                             │
      └──── direct link: HTTP polls + page actions with a scoped watch token ───────┘
            (watch Wi-Fi/LTE or the system Bluetooth proxy; only while the phone's data is not fresh)
```

* **Phone first.** The watch shows the phone's snapshots while they are
  fresh. The phone uses whichever station it is connected to (GroundStation
  or RRLS) and follows it when it switches, because the publisher lives
  inside the dashboard that is remounted on every connection change.
* **Direct link when the phone is away.** iOS suspends the phone app in the
  background, so WatchConnectivity snapshots stop. The phone provisions the
  watch with the station address and a scoped, revocable watch token; while
  the watch app is in front and the phone's data is not fresh, the watch
  polls `GET /api/watch/status` itself (see "Direct link" below).
* **Mode follows the phone.** `live` (real station), `demo` (the phone's
  offline data: Explore offline or a replay file; the watch shows it on its
  usual pages with a "No ground station · offline data" banner first on every
  page, "Connect the phone app to a ground station" under it on the Dashboard,
  no Actions tab, no buttons and no recovery-search section unless this watch
  is sharing its track right now, so it can be stopped) or `no_station` (phone app open on the
  Connect screen, checking the session, waiting for a sign-in or unable to
  reach the station; `station.link` and `station.address` say which).
* **One page until synced.** Before the watch is synced it shows a single
  page (no other tab, no page dots) that says what is missing, once (see
  "Before the watch is synced"). When neither the phone nor the station
  answers for longer than `link_timeout_s`, the watch is back on that page,
  with the last data's age and any alert rows of the last data.
* **No command path through the phone.** The watch may send the phone seven
  message types (`hello`, `activity`, `settings`, `tiles`,
  `direct_rejected`, and the recovery search's `search_share` and
  `search_track`). The phone ignores anything
  else. No watch message reaches a station request other than saving the
  user's own watch settings to their account, the watch's own recovery
  search opt-in and track (below), and a new watch token for this phone
  when the station refused the old one (`direct_rejected`, "Direct link"). A page action is
  sent by the watch itself to the station's ordinary `POST /api/command`
  with its watch token, so the station's authorization, action policy, mode
  gating and admission are exactly those of a phone press.

## Phone side

| Part | File |
| --- | --- |
| Registry of items/pages/targets | `src/telemetry_dashboard/watch_companion/registry.rs`; a telemetry item's channels can be rebound by the station's layout (`watch_items`, `registry::telemetry_channels`) |
| Settings model + validation | `.../watch_companion/settings.rs` |
| Wire format | `.../watch_companion/protocol.rs` |
| Geodesy (shared test vectors) | `.../watch_companion/geodesy.rs`, `watch/test-vectors.json` |
| Snapshot builder + publisher | `.../watch_companion/snapshot.rs`, `publisher.rs` |
| Phone connection phase before a dashboard | `.../watch_companion/phone_status.rs` |
| Account sync | `.../watch_companion/account_sync.rs` |
| Page actions (permitted filter, policy state) | `.../watch_companion/actions.rs` |
| Direct-link token and provisioning | `.../watch_companion/direct.rs` (runtime in `mod.rs`) |
| Map background: tile math (shared vectors) | `.../watch_companion/map_tiles.rs`, `watch/test-vectors.json` (`map_tiles`) |
| Map background: tile set, manifest, sending | `.../watch_companion/map_sync.rs`, `fetch_station_tile` in `src/main.rs` |
| Settings → Watch section | `.../watch_companion/settings_section.rs` |
| Settings → Layout → Watch (layout editor target) | `.../watch_companion/layout_target.rs`, generic editor `.../layout_editor.rs` |
| iOS bridge (WatchConnectivity) | `assets/WatchBridge.m` (compiled by `build.rs` for iOS) |
| Android bridge (Data Layer) | `platform/android/kotlin/com/ubseds/gs26/WatchBridge.kt` |
| Android foreground service while a Wear watch is connected | `platform/android/kotlin/com/ubseds/gs26/WatchLinkService.kt` |
| Station side | GroundStation26 `backend/src/watch.rs`, `docs/backend/watch-direct.md` |

Two publishers feed the watch. The app-wide status publisher
(`use_status_publisher`, mounted at the app root) activates the watch session
at launch, logs every change of the bridge bits (`[watch] link ...` in the
console and the frontend log) and, while no dashboard is mounted, sends
`no_station` snapshots carrying the phone's connection phase: Connect screen
(`offline`, no address), checking the session (`connecting`), login needed
(`sign_in`) or station unreachable (`offline` with the address). It answers
the watch's `hello`/`activity` at once. The dashboard publisher takes over
when the dashboard mounts (`connecting` until the first WebSocket
connection, then `connected`/`reconnecting`). Both share one sequence counter.

The dashboard publisher samples the dashboard's existing state (flight state, launch
clock, latest telemetry rows, board status, WebSocket state) and polls
`GET /api/antenna/status` (already used by antenna aiming) for the rocket,
GroundStation and RRLS fixes. That endpoint labels saved positions with
`manual: true` (`targets[].fallback`); the target keeps its plain name
("Ground station", never "Ground station (saved)") and the watches show the
name alone, with no wording for a saved position. No new telemetry
endpoint is needed.

### Rates (battery)

`settings.power` picks the cadence. While the watch app is foreground (it sends
`activity` every 15 s) the phone sends a snapshot every 1 s (`recovery`), 2 s
(`balanced`) or 5 s (`saver`) and polls antenna status at the same rate when a
compass page is enabled. When the watch is backgrounded or unreachable the
phone only refreshes the latest-state context every 10/30/60 s and does not
poll antenna status faster than 10 s. The watch ticks the T-clock and fix ages
locally between snapshots.

The Apple Watch counts as foreground (`activity` with `foreground: true`,
the 15 s activity heartbeat, direct polling) whenever its link is kept up:
on screen, also with the wrist down (scene phase `inactive`, Always On,
for the "Return to Clock" time of the app), and in the background while a
voice call or a shared search track keeps it running. Wear OS does the
same (`PhoneLink.start`/`stop` holders): the activity from onStart to
onStop, which with ambient support includes the wrist-down always-on
screen, plus the voice and search-track foreground services (both
Ongoing Activities on the watch face). Build 41 sent
`foreground: false` as soon as the wrist went down, so the phone fell back
to its 30 s background rate and the 15 s link timeout showed "Phone not
reachable" / "no update" every time. Coming back from the background the
watch shows "Updating · last data … ago" (with the old data) for up to
10 s instead of an alert while the first live snapshot or poll arrives.
watchOS also wakes the app for queued WatchConnectivity deliveries
(`.backgroundTask(.watchConnectivity)`), so a wrist raise starts from the
phone's latest context.

### When the watch wakes the phone app

On watchOS `WCSession.isReachable` is true whenever the iPhone is in range,
and `sendMessage` from the watch launches the iPhone app in the background
if it is not running, also after the user closed it. So the Apple Watch
(`PhoneLink.send`, policy WatchCore `phoneDelivery`, tests in
`PhoneWakeTests` and `tests/test_background_launch_policy.py`):

| Message | Phone app heard live in the last 10 s | Otherwise |
| --- | --- | --- |
| `hello` when the user opens the watch app, or keeps it on screen, without fresh data from the phone or the station | live | live (may launch the phone app), at most once a minute |
| `settings` edit, `search_share` change (the user's own action) | live | live (may launch the phone app); `transferUserInfo` when not reachable |
| `activity` heartbeat (15 s), `hello` from a background wake-up or a reachability change, `search_track` batches, voice relay | live | dropped (never launches the phone app) |
| `tiles` report, `direct_rejected` | live | `transferUserInfo` (delivered when the phone app next runs; never launches it) |

"Heard live" means a `sendMessage` from the phone, which only a running
phone app sends. The phone opens the live exchange itself: when the watch
app becomes reachable it publishes live at once (`publisher.rs`
`Rate::note_link`), the watch then hears it and sends its `hello`,
`activity` and tile report. On iOS the phone then stays live for as long
as the watch app is reachable and has not said it is in the background
(`activity` with `foreground: false`; `Rate::active`,
`LIVE_WHILE_REACHABLE`), not only for 30 s after each heartbeat. Before
2026-12-08 one phone stall longer than 10 s at a heartbeat could end the
exchange for good: the watch dropped its heartbeat (it had not heard the
phone live), the phone's 30 s hold ran out and it went quiet, so the watch
never heard it live again. The latest-state application context still came
every 30 s, except while iOS reports the watch app as not installed (often
after a development install, see `InstallHold`), when
`updateApplicationContext` fails and nothing arrives at all: the watch
then shows "Open GS on the phone · no update for …" next to a phone
showing live data (the Mac's check of 6ee92b6). As a second guard the watch, while on screen without fresh data
from the phone or the station, repeats its snapshot request every minute
(`requestSnapshotOnOpen`, from the 15 s activity timer). Wear OS keeps the
heartbeat hold (a reachable node there is only a watch in range, and its
data items need no live exchange). So with the phone app running nothing changes;
with it closed, only the user's own demand on the watch launches it, and
the 15 s heartbeat or the tile sync never do (before 2026-12 the watch's
`hello` on every background wake-up and the tile report after every
received tile launched the phone app again and again).

A launch by the watch only syncs. The phone starts no background location
in such a launch (proximity lock, recovery search track): `ProximityShim.m`
and `SearchTrackShim.m` hold a start until the user opens the app
(`UIApplicationDidBecomeActiveNotification`). Background location never
launches the app (docs/proximity-lock.md, "In the background").

Wear OS: the phone app declares no `WearableListenerService`, so the Wear
data layer cannot start it; the watch's messages reach it only while it
runs, and the watch falls back to its direct link otherwise.

### Who gets watch settings

Settings → Watch and applying watch-side edits are for **any user of the
native iOS or Android app whose watch has the companion app**, signed in or
not (`watch_companion::settings_eligible`):

* native phone build: iOS or Android (`COMPANION_PLATFORM`); never the
  web/wasm frontend or desktop builds;
* companion present: the bridge reports a paired watch with the GS app
  installed (iOS `WCSession.isPaired` and `isWatchAppInstalled`; Android a
  known node advertising `gs26_watch`, reachable or not).

What needs more than that:

| | Anonymous phone (connected, not signed in) | Named account |
| --- | --- | --- |
| Watch settings (pages, cycle, units, map, voice options) | kept on the phone, sent to the watch, watch edits applied | the same, and synced with the account |
| Actions page | shown, with every watch action of the station's Actions tab disabled: "Sign in on the phone" | every watch action: the ones the station offers this account (`send_commands` and the per-account command list) can be pressed, the rest are disabled: "Not permitted for your account" |
| Dashboard highlights and card buttons | none | the actions the station offers this account |
| Direct link (watch reaches the station itself) | never: no token is requested | provisioned when "Direct link" is on and the station issues a watch token for the account |

Signing in is in the phone app's **Settings → Account → Sign in** (also
the header's Sign in button, and a "Sign in…" link in Settings → Watch). The
watch's Settings names that place. Nothing about the station's own rules
changes: the watch token is issued by the station to a named account only
(`POST /api/auth/watch-token`), and the phone never asks for one without a
named session (`direct_want`).

Bridge state bits: 1 bridge present, 2 paired, 4 watch app installed,
8 reachable, 16 session activated (iOS `WCSession` activation complete;
Android first Data Layer answer). iOS only knows `isPaired` and
`isWatchAppInstalled` after activation, so until bit 16 arrives the tab stays
hidden; the session is activated at app launch and again from Settings, and
the tab is polled every 2 s, so it appears as soon as activation completes.
Settings → Maintenance shows a "Watch link" line with the raw bits, whether
the user is signed in and why the Watch tab is shown or hidden.

**The installed bit is not trusted on its own** (`bridge.rs` `InstallHold`).
After a failed or late companion install (appconduitd `ACXErrorDomain`)
iOS reports `isWatchAppInstalled = NO` while the watch app is installed and
running; real devices can see the same. While the watch stays paired and
was installed, or sent the phone anything, within the last 10 minutes, the
phone keeps treating the app as installed and sets bit 32 ("Watch link
lost, retrying" in the log and Settings, `…, install state unconfirmed
(retrying)` in the bits line): it keeps publishing (the iOS bridge offers
every snapshot and the provisioning whatever `isWatchAppInstalled` says,
keeping a failed delivery for the next try), keeps the watch's settings,
does not revoke the direct-link token, keeps the WCSession activated, and
resumes at once when the watch messages it (any message, queued user info
or voice). Only once that time passes without a word from the watch does
"Watch app not installed" stand. Unpairing is never masked.

Without the watch app (or on the web and desktop) there is no Watch tab.
The persisted local copy is kept but not sent or applied: snapshots carry the
default `WatchSettings`, settings messages from the watch are answered with
that default, and nothing is read from or pushed to the account. Signing in
triggers an immediate account sync (a pending edit made while signed out may
win if it is newer, as below). Map tiles never need a sign-in: the phone
sends them to any paired watch with the app while the effective settings
have the map on ("Map background" below), and the Maintenance "Watch link"
line ends with the map tile status for everyone.

### Settings sync

One local copy on the phone (`watch_settings_v1`) plus the account revision it
was last synced with. Edits come from Settings → Watch on the phone or from the
watch's settings screen and are stamped `updated_ms` (monotonic per document).

* Signed in with a named account: the account document is the source of truth. On sign-in and
  every 60 s the phone reads `GET /api/account/client-settings/watch`. If the
  local copy has an unsynced edit based on the current account revision it is
  pushed; otherwise the account copy is adopted. A push that loses a race
  (HTTP 409) re-reads and keeps whichever copy has the newer `updated_ms`.
* Station without the endpoint, or not signed in: local only
  (`account.sync = "local_only"`). No watch app: defaults only, as above.
* The watch's Settings shows the state in its first row, its text, icon and
  colour from one value (`AccountSyncState` in both watch cores): "Syncing
  with phone…" while a watch edit waits for the phone's echo, "Synced to
  account" (check mark, the only state with one), "Saving to account…",
  "Account sync error" (warning triangle, alert red) and "Saved on phone".
* Phone → watch: settings travel in every snapshot. Watch → phone: a
  `settings` message; the phone applies it if newer and echoes the result.

Backend: `GET`/`POST /api/account/client-settings/{namespace}` (namespace
`watch` only), signed-in accounts only, stores the caller's own opaque
document (≤ 8 KiB) with a revision. It touches no telemetry, command or radio
state.

## Page configuration

On the phone, Settings → Layout → **Arrange watch** (also linked from
Settings → Watch → Watch layout) opens the layout editor on the watch. It
has drag and drop (press and hold on a phone), + Add, ×, a watch-shaped
preview, and Save with a list of the changes. Its lists:

* **Watch dashboard data** and **Watch dashboard actions** (page
  `dashboard`, always on): the highlighted data (at most 8, from the
  catalog's items) and actions (at most 6, from the actions the station
  offers this account on the watch, `GET /api/watch/actions`); empty lists
  show the station's defaults, and a list left untouched is not written.
* **Data cards**: the enabled items pages, in order. Each card has its own
  **… card rows** list (at most 8, never empty; Save is refused while one
  is empty) and **… card buttons** list (at most two offered actions).
* **Tabs**: the other enabled pages (Actions, Cycle, Recovery, Voice), in
  order. Taking a card or tab off turns its page off. The auto-cycle page is
  off by default (opt-in, also from Settings → Watch → Auto-cycle and the
  watch's Settings → Auto-cycle); the Actions page is on by default and
  always listed (also before the station offers the account any action).

Cards and tabs move only within the positions their kind already holds in
`pages` (as on the watch). An action the station no longer offers (another
station, a changed account, a different mode) stays in the document,
listed as "not offered now", and is hidden on the watch.

The auto-cycle items, interval and autostart are in the Auto-cycle card,
shown only while the auto-cycling screen is on. The watch's
own settings screen can change rows and remove actions; adding actions is
phone-only, because only the phone knows what the station permits.

The configuration is part of the watch settings document (version 4):
`pages[].items` and `pages[].actions`, `direct_link` and `hidden_actions`. It syncs to the
account and is gated exactly like the rest of the document (signed-in user of
the native app with the watch app installed). A version 1 document migrates
to the layout it always had: every items page gets its registry rows, no
actions, direct link on. Defaults equal the previous fixed layout.

## Page actions

**Actions lock.** The watch's actions are locked on every launch
(WatchCore `ActionsLock.swift`, Wear core `ActionsLock.kt`). A lock glyph
shows the state at the start of each Actions screen's header, before
the section title (Apple Watch and Wear OS alike; never an overlay, never a
toolbar row of its own: the Apple Watch Actions tab has no navigation bar
and its header sits in the strip left of the time; on Wear OS the header
row is the first row under the time). Closed and orange: locked; open and green: unlocked.
While locked, every action button on the watch but Abort (Actions tab,
dashboard, cards) that could otherwise be pressed is dimmed with a lock badge in front
of its name ("Actions locked"); a button disabled for another reason keeps
that reason. Tapping a locked button, or the glyph, asks "Unlock actions?"
("Locks again after 60 s or when the app leaves the screen.", Unlock /
Cancel); after Unlock from a button its confirm step opens at once. A tap on
the glyph while unlocked locks at once. The watch locks again by itself 60 s
after the unlock (monotonic time: Apple `systemUptime`, Android
`elapsedRealtime`), when the app goes to the background (Apple: scene phase
`.background`; Wear OS: `onStop`), and on every launch. The lock is held in
memory only: never stored, never in the synced settings, so no restart,
phone push or settings sync can unlock it; the key of the earlier stored
on/off switch (`gs26_actions_enabled`) is deleted at start. It is never
changed by the crown or rotary input (they page the grid).
`DirectLink.send`, the only way a command leaves the watch (the phone
relays none), refuses every command but Abort while locked before anything
is sent (`commandGate(actionsUnlocked:abort:)`).

**Abort bypasses the lock.** A manual Abort is never delayed: the lock
never dims or badges Abort and never asks to unlock for it; a tap goes
straight to its confirm step, whose Confirm is live at once
(`confirmArmDelayMs(abort: true) == 0`), and `commandGate` lets it through
locked or not. Abort keeps its other rules: never disabled, in any state.
The phone sends it to the watch only for an account the station lets send
it; if a watch still has an Abort it cannot send from here (`unavailable`,
or the direct link is not set up) the button stays red and pressable, its
confirm step shows the reason, and Confirm shows "ABORT not sent: (reason)"
and sends nothing (`ActionButtonState.notSent`, `abortNotSent`).

**Actions screen layout.** Apple Watch: the header (the lock glyph and the
section title at a fixed 13 pt, 22 pt high) sits in the strip left of the
time, level with it, from inside the screen's rounded corner to 4 pt
before the time (`ActionsTabLayout.header`; about 53 pt of title on 40 mm,
63 pt on 41 mm, 86 pt on 46 mm; WatchCore `ActionHeaderText`: the title
shrinks to 0.7 on one line, else wraps at its spaces onto two lines at that
size, "Safety /" over "Abort" on 40 mm, and only a title that does not fit
even then is cut with an ellipsis, never into the time), so it takes no row; the buttons fill everything
from under the time (42 pt) down to just above the page dots, the full
width (9 pt in from each side), the same full-screen rule as the other
tabs. One page indicator: the system's vertical dots (watchOS cannot move
or hide them; they are drawn over the grid's right edge), no "n/m"
counter. Until the Series 11 46 mm check of a750ca3 the header was a row of
its own under the time with an "n/m" counter at its end, and the grid kept
21 pt free beside the dots, so the strip beside the time stayed empty and
the indicator was shown twice. Wear OS: a round face closes in at the top,
so there is no room beside TimeText (`ActionsTabLayout.headerBesideTime`
is false on every face); the header row (lock glyph, section title and
"n/m", the one page indicator of the Actions screens, which have no dots)
stays the first row under the time, and the buttons fill the rest
(`ActionGridLayout`). One grid per watch, the same on every screen of
every section (never a mix of one- and two-column screens): the first of
2 x 3 and 2 x 2 (`ActionGridShape.ladder` / `LADDER`) whose rows hold a
name on two lines (`ActionGridArea.shape`, `wrapLines`), chosen from the
watch's own screen size, never from the names. Apple Watch: 2 x 3 on 41
to 49 mm, 2 x 2 on 40 mm (41-44 mm were 2 x 2 while the header took a
row); Wear OS: 2 x 3 on 213 and 227 dp, 2 x 2
on 192 dp. So the flight computer's eleven actions take two screens on
46 mm, and "Reinit Barometer" is two lines at full size there. Names wrap
at spaces onto the lines the row holds (up to three); a name that still
does not fit (a single word wider than the button, such as "Supercharge",
or a name that needs a third line in a two-line row) shrinks slightly, to
the largest size at which it fits (`ActionTileText`, at most to 0.6 / 0.75
of its size), and the view sets that size itself, so a word shrinks rather
than breaking between letters. No name is cut short. A short last screen
keeps the two columns and has fewer, taller rows that still reach down to
the page dots (the buttons grow; no empty space under them). An odd last
button (3 or 5 on a screen) spans both columns: full width, the same row
height as the rest, so no cell is left empty (`ActionGridLayout.rowCells`;
its name gets the full width's room). A screen with
one button (Abort on the Safety screen) gets one full-width button as tall
as a row of a two-row grid, centred: large, not the whole screen. The
Apple Watch grid has the same width on every screen, one or several; all
text has fixed point sizes (Wear OS: sizes in dp), so no Dynamic Type or
font size setting moves anything. On the Apple Watch the tab ignores the
safe area and lays out from the screen's edges: the buttons start at
`AppleWatchChrome.screenTop` (42 pt, below the time) and end at
`AppleWatchChrome.screenBottom` (26 pt up, 4 pt above the page dots). Inside the root pager SwiftUI reports a far larger
safe area (about 53 pt top and 36 pt bottom on the 46 mm watchOS 26/27
simulator); sized from it, as 514c3e9 did, the button area was 118 pt
instead of 155 pt (now 180 pt), 2 x 3 rows held one line, and sections
fell back to 1 x 3. `ActionsTabLayout` models the screen (time, glyph,
title, buttons, both page indicators) and the tests fail on any overlap,
a header outside the strip left of the time or into the time, a counter,
a grid narrower than the full width or that stops short of the page dots
(a short screen too), a grid other than the watch's, an odd last button
that is not full width at its row's height, a lone Abort that is not
a two-row grid's row, or a cut name: Apple Watch 40, 41, 42, 44, 45, 46 and
49 mm, plus the 46 mm simulator's insets (`ActionsLockTests`,
`ActionLayoutTests`), Wear OS 192, 213 and 227 dp round faces, where the
header row is limited to the face's width at its height and the buttons end
just above the page dots or, where the face closes in first (all three
sizes today), where their corners still lie inside the face
(`ActionsLockTest`, `ActionLayoutTest`).

**Station labels fit the smallest watches.** The group titles and button
names come from the station (section labels: GroundStation26
`ControlSection::label`, served as `section_labels` / `section_label`;
button names: its layouts and catalog). `ActionLabelFitTests` (WatchCore)
and `ActionLabelFitTest` (Wear core) read every label a watch can show from
the contract fixture `watch/action-labels` (tests/fixtures/backend-contract)
and lay them all out at once, so the page counts in the titles are more
than any one mode has. They fail when a header title, with its "n/m" part
(and on Wear OS the " · i/count" indicator), would be cut on Apple Watch 40
to 49 mm (`ActionHeaderText`: one line down to 0.7, else two lines at 0.7)
or on one line of a 192, 200, 213 or 227 dp round face
(`ActionsTabLayout.titleScale`, 11 dp down to 0.75), or when a button name
needs more than two lines of its button's text width at the smallest size
it may shrink to (`ActionTileText`: 0.6 Apple Watch, 0.75 Wear OS). Width
model (conservative: a little wide for San Francisco and Roboto semibold),
per character in em: i I l j . , : ; ' | ! and space 0.28; f t r J ( ) - /
0.40; m w 0.86; M W 0.94; other capitals 0.68; digits 0.62; anything else
0.58 (`ActionTileMetrics.estimatedWidth`). Section labels: Safety / Abort,
Ground test, Fill system, Launch, FC, AV bay, Recovery, Testing, Other.

* The Actions tab is always there (on by default; only the user's own
  Tabs setting takes it away). It lists every watch action of the
  station's Actions tab (the served layout's `actions_tab.actions`, minus
  the commands the station never offers on a watch) that the user has not
  hidden (`hidden_actions`, "Hide actions" below), whatever the account
  may do (`actions::with_layout`):
  * the ones the GS lists for the account in `GET /api/watch/actions` can
    be pressed (still subject to the station's policy, as below). The GS
    lists every watch-eligible button of its served Actions tab that
    `POST /api/command` accepts in its mode (the GSE sequences Start fill,
    Valve self-test, ... included), so for an account that may send
    everything no button is marked not permitted;
  * the others are shown disabled, with a short reason (shown in the
    confirm step) sent as the page action's `unavailable`: "Sign in on the phone" (no named account),
    "Checking your permissions" (signed in, list not loaded yet) or "Not
    permitted for your account". Such a button never goes into the watch
    token. Abort is never one of them: it is never shown disabled. Signed
    out or not permitted, the phone does not send it to the watch at all;
    while a signed-in account's list is still loading, and the phone's own
    session status says the account may send Abort (not known yet or a
    viewer: hidden), it is sent with
    "Checking your permissions" as `unavailable`, so the watch keeps it red
    and pressable and Confirm says "ABORT not sent: Checking your
    permissions". A failed read of that list is retried after 2 s, 5 s,
    10 s, then every 30 s until it answers (the last list stays meanwhile),
    not only at the 60 s account refresh; a switch of account or station
    drops that retry and reads the new account's list at once. While the phone has no station connection every button says
    "Station not connected"; a command this station mode does not have says
    "Not available in this station mode." (the policy's reason).
  * Before the phone's first snapshot (or from a phone that sent no Actions
    page) the watch shows an empty Actions tab ("No actions · see
    Settings") that fills in when the list arrives.

  The tab shows only the buttons, no explainer paragraphs on either watch:
  a disabled button is shown by its dimmed style (and lock badge while
  locked), with its one-line reason only when tapped. The list is
  ordered like the phone's Actions tab: sections in
  `action_sections::arrange` order for the station's current mode (Safety
  first), the layout's order within a section (`ActionCatalog::arranged`).
  Each carries its section label (the station's: `section_label` on the
  action, else the mode profile's `section_labels`; `ActionSection::label`
  only for a station that serves none) and its confirmation text: the layout's
  `confirm`, else the phone's own copy for the commands it confirms itself
  (`command_confirmation::copy`). Its name is the station's label
  (GroundStation26 labels the commands its layout does not list, e.g.
  `ContinueFillSequence` is "Continue fill"); should a label ever be
  missing, or be just the command name, the phone (`display_label`, also
  for its own Settings → Watch list and layout editor) and both watches
  (`actionDisplayLabel`) show the command name made readable instead:
  words split at case changes, `_` and `-`, a trailing "Sequence" dropped
  (`ContinueFillSequence` → "Continue fill", `ReinitIMU` → "Reinit IMU";
  `watch/test-vectors.json` `action_label`), never a raw identifier.
* The dashboard highlights at most six; an items page carries at most two
  (enforced in the editor, in `sanitize` and on the watch). Both carry
  only actions the account may send.
* **Hide actions** (opt-out): the watch's Settings → Actions lists every
  action with a switch, and the phone's Settings → Watch → Watch actions a
  checkbox per action. Everything is shown by default and nothing needs
  adding: an action the station adds later appears by itself. Switching
  one off adds its command to `hidden_actions` (≤ 64 valid command names);
  a hidden command the station no longer offers stays listed ("Not offered
  now") so it can be shown again. Hiding only affects the Actions tab;
  dashboard highlights and card buttons are chosen in the layout editor.
* The phone publishes only actions the GS lists for the account
  (`actions::permitted`), and refuses Launch/pyro-class names
  (`actions::LAUNCH_AND_PYRO`) unless the GS entry is explicitly
  `watch_safe`. The GS itself never lists Launch, GroundStationLaunch,
  ResetLaunchLatch, TogglePhysicalLaunchMode, ToggleLaunchInterlock, Igniter,
  IgniterSequence, DeployParachute, ExpandParachute, RecoverStation or the
  HITL bench controls (`watch::WATCH_SAFE_OVERRIDES` is empty). The phone
  keeps the same set off the Actions tab when it has no list from the GS
  (signed out): `actions::never_on_watch` (`LAUNCH_AND_PYRO`,
  `FULL_APP_ONLY`, the Testing section) and the GS's `excluded` list.
* Each button shows the station's enable state and reason (from the phone's
  live action policy, or from the station's own status on the direct link)
  and is disabled while the station disables it or the shown data is stale.
  Abort is never disabled by the policy or stale data: the station admits
  a manual Abort under every policy. An Abort the watch cannot send from
  here (`unavailable`, or no direct link) stays pressable too; its press
  says "ABORT not sent: (reason)".
* Buttons carry only the action's name, whole at a fixed font size, in rows
  that never grow with their text, so text never overlaps the next button;
  no description text on the watch (explanations are in Settings →
  Actions). On the Actions tab the name wraps at spaces onto the lines its
  row holds (above); on the dashboard and cards it is one line. Apple
  Watch: 15 pt (lines of 18 pt), rows at least 34 pt; a name that does not
  fit shrinks to at most 0.6 of its size (WatchCore `ActionTileMetrics`,
  `ActionTileText`, `ActionGridArea`; `ActionLayoutTests` checks every name
  the station sends at 40-49 mm: none is cut, on 46 and 49 mm none is below
  0.8 of its size, and only a single word wider than the button or a name
  that needs a third line shrinks at all). Wear OS: 12 dp text, Actions-tab
  rows at least 25 dp, dashboard and card rows a fixed 44 dp; a name that
  does not fit shrinks to at most 0.75 of its size (Wear core
  `ActionTileMetrics`, `ActionTileText`, `ActionGridArea`;
  `ActionLayoutTest` checks the same names at 192, 213 and 227 dp). A
  locked button's lock badge goes in front of its name only where it costs
  the name no size (`ActionTileText.tile`); the dimming and the header's
  glyph say "locked" either way. A disabled button is dimmed and carries no
  reason; tapping it opens the confirm step, which shows the reason with
  Confirm disabled, and the step's send refuses a disabled action again.
* A press the station wants confirmed in its own dialog (the action
  policy's `confirm` on that control, e.g. a supply open during a seeded FC
  hold) cannot be confirmed from the watch: the phone sends the action
  disabled with "<station's title> Confirm in the app"
  (`actions::needs_app_confirmation`) until the station drops the
  confirmation. In the app the press shows the station's dialog. In direct
  mode the station refuses such a press with its reason.
* **Button colours.** The watch tiles use the phone's Actions-tab
  colours and states (Apple and Wear alike). Colour: each action's role
  (GroundStation26 `sequences::control_role`, served per action as `role`;
  the phone resolves it and sends it as the page action's `role`; a
  station that serves none, built before it did, gets the table's
  `command_roles` copy of that rule, then the section's role, so its valves
  still differ instead of all showing `neutral` grey) looked up in the one shared table
  `watch/action-roles.json`: `danger` (Abort), one role per valve by
  function (`valve_dump`, `valve_vent`, `valve_pilot`, `valve_nitrogen`,
  `valve_nitrous`, `fill_lines`), `fill_sequence`, `ignition`, `fc`,
  `av_bay`, `recovery`, `testing`, `neutral`. The phone and web app read
  that file (`actions/tile_style.rs`); WatchCore `ActionRoles.swift` and
  Wear core `ActionRoles.kt` hold a copy line for line, which the phone's
  `tile_style_tests.rs` checks (printing the lines to paste after a change)
  and `ActionRolesTests` / `ActionRolesTest` read the file again. State:
  an enabled tile has its role's full fill, border and text; a disabled one
  the same hue dimmed (darker fill, border and text, never opacity alone);
  the tile's brightness follows its output's state, never the border
  alone (the table's `states`; the phone's `tile_style::state_look`,
  WatchCore/Wear `actionTileLook`; state from `tile_style::tile_state`,
  sent as `active` and `output`):
  **open** (output confirmed on/open, sequence running, paused or done) is
  lit from behind in its role colour: the enabled fill mixed 20 % toward
  its border, a soft inner glow of the border colour (alpha 0.5 dark, 0.4
  light) and an outer bloom of it (0.6 dark, 0.45 light), shown on a
  disabled button too (the state shows whatever the permissions);
  **closed** (confirmed off/closed, sequence idle) the same colour clearly
  dimmer: the enabled fill mixed toward the page (black 35 % in dark
  themes and on the watches, white 50 % in light themes), no glow;
  **unknown** (a valve or network output nothing has confirmed) that dim
  fill greyed (mixed 60 % toward its grey, 0.299 R + 0.587 G + 0.114 B),
  a dashed border and the "Unconfirmed" badge, never the open look;
  **disabled** (and not open) dimmer still and desaturated: the role's
  disabled colours mixed 50 % toward their grey. A plain command (no
  output state) shows its role's enabled colours. The phone and web app
  draw it in CSS (`.gs26-action-card.is-on`: `inset 0 0 10px` glow,
  `0 0 16px 2px` bloom; `.is-off`; `.is-unknown` dashed); Apple a blurred
  inner stroke and a shadow in the border colour, Wear stepped 1 dp inner
  and outer glow rings fading out over 6 dp, both behind the name, and a
  dashed border for unknown. Abort keeps its colours in every state, a
  wider border and a red bloom (wider while lit). While the Actions lock holds a button it keeps its enabled
  colours at 0.8 opacity with the lock badge, so locked never looks like
  disabled (`actionTileLook`). The phone's state badge (`badge`) goes on
  its own line under the name, in the tile's text colour, only where the
  name stays whole at the same size on one line fewer
  (`ActionTileText.tile(…stateBadge:)`; `ActionLabelFitTests` /
  `ActionLabelFitTest` check every station label with every badge at
  40 mm and 192 dp): a badge never cuts or shrinks a name. Watches use the
  table's dark colours. Thresholds the tests enforce (on the shared table,
  so for the phone, web app and both watches): text on its tile ≥ 4.5:1
  enabled and disabled; enabled border ≥ 3:1 against every built-in theme
  surface of its kind; enabled vs disabled WCAG luminance ratio fill ≥
  1.35, border ≥ 2.0, text ≥ 2.3, disabled toward the page; CIE76 ΔE ≥ 8
  between roles shown side by side (and Abort against every role) under
  normal vision and simulated protanopia, deuteranopia and tritanopia
  (Machado 2009); Abort the widest border and the fill that stands off the
  page most; text ≥ 4.5:1 in every output state (open under the inner
  glow's edge); open vs closed fill luminance ratio ≥ 1.5 with closed
  nearer the page; disabled nearer the page than closed (≥ 1.1) and less
  saturated; unknown never open (no glow, fill ≥ 1.5 from open). Section
  headers are unchanged.
* Every press needs a confirmation on the watch. Tapping a button expands it
  into Cancel and Confirm and shows what will be sent: the name and "Sends
  <command>" (the exact GS command name); the Confirm button carries the
  station's button text. Only Confirm sends. Confirm is inert for 0.5 s after the button
  expands, so the second tap of an accidental double tap cannot send;
  Abort's Confirm is live at once (red, titled "ABORT" unless the layout
  says otherwise). The step closes after 6 s
  without a tap, when its tab or grid screen leaves the display, and 4 s
  after the result is shown. Haptics: a click on send, then success,
  failure or retry for accepted, refused or unknown. (The phone's header
  Abort is one tap without a dialog; the watch adds the one Confirm tap
  because a wrist or sleeve can press a watch by accident.) WatchCore
  `ConfirmText`, `confirmArmDelayMs`; shared by the Actions tab, the
  dashboard and the data cards (`ActionsGrid`).
* The watch sends the press itself (`POST /api/command` with the watch
  token; never retried) and shows the result: **accepted** (2xx, with the
  station's message), **refused** with the station's reason (4xx; 401 means
  the token was not accepted) or **outcome unknown** (timeout, network error,
  408/429/5xx: check the station).

## Direct link

* The phone (dashboard publisher, every 2 s) asks the GS for a watch token
  when an eligible user is signed in, "Direct link" is on (Settings → Watch,
  default on) and the phone is connected to a station:
  `POST /api/auth/watch-token {"device_id": <random id of this phone install>,
  "commands": <every permitted action on an enabled page>}`. The token can
  read `/api/watch/status` and send only those commands; its other
  properties (scope, digest-only storage, expiry with the phone session,
  revocation) are in GroundStation26 `docs/backend/watch-direct.md`. The
  user's password is never copied. A new token is requested when the
  station, account or action set changes or within 3 days of expiry.
* Provisioning message (phone → watch):
  `{"v":1,"type":"direct","seq":1765170000123,"enabled":true,"addresses":["https://gs.local:3000"],"token":"gsw1.…","expires_at_ms":…,"username":"ada","station":"GroundStation","skip_tls":true,"tls_sha256":"0c7ebd…9c47","commands":["Abort"]}`;
  `enabled:false` without a token makes the watch forget its token. iOS sends
  it with `transferUserInfo` (key `gs26_direct`), which is delivered even
  after the phone app is suspended and is never put in the application
  context, and, while the watch app is reachable, also at once with
  `sendMessage` (same key): a queued transfer can wait a long time and in
  the simulators may never arrive, which left the watch saying "Direct link
  not set up on the phone" while the phone held a token. The watch applies
  either copy the same way; Android puts it in the DataItem `/gs26/direct`. The Apple Watch
  keeps the token in its keychain (this device only); the Wear watch keeps it
  encrypted with an Android Keystore key. Neither stores it anywhere else.
* A watch that holds no token says so in its `hello` (`"direct":false`,
  e.g. a reinstalled watch app): the phone sends its provisioning again
  even though it did not change (`provision_needed`; the iOS bridge no
  longer drops a repeated provisioning).
* Order (`seq`): each provisioning the phone sends carries a `seq` (its
  wall clock in ms when sent, always above the last one, `direct::next_seq`).
  The same provisioning travels live and queued, so a queued copy of an
  older one can arrive after a newer live one; applying it brought back a
  token the station had already replaced (a new token replaces the
  device's previous one), and the watch polled with it for good: "Can't
  reach GS directly: watch token not accepted". The watch now ignores a
  provisioning older than the one it applied (WatchCore
  `DirectProvision.supersedes`, Wear core `DirectProvision.supersedes`,
  `provision_supersedes` vectors) unless the station refused the one it
  holds. A provisioning without `seq` (an older phone) always applies.
* Refused by the station (`direct_rejected`): when a direct poll gets HTTP
  401 (`reason: "token"`) or the station presents a certificate that is not
  the pinned one (`reason: "certificate"`), the watch tells the phone
  `{"v":1,"type":"direct_rejected","reason":"token","seq":<the provisioning
  it holds>}`, once per provisioning and reason and at most every 30 s
  (`directRejection` / `Direct.rejection`, `direct_rejection` vectors). It
  goes live to a running phone app, else queued for its next run (like the
  tile report, it never launches the phone app). The phone (`direct::on_rejected`): a watch
  holding an older provisioning gets the current one again; the current
  token refused means the phone drops it (no revoke: the station no longer
  knows it) and issues a new one at the next direct tick, at most once a
  minute; a certificate refusal makes the phone read the station's
  certificate again at once (`station_trust::read_again`) and resend. Before
  this nothing ever told the phone, which kept its token and the watch
  kept polling with a refused one until the phone app restarted.
* Revocation: signing out on the phone (GS logout revokes the tokens that
  session issued, and the phone tells the watch to forget it); turning off
  "Direct link" or "Revoke watch token" in Settings → Watch; an
  administrator disabling the account.
* Route (`chooseRoute` in WatchCore / `Direct.chooseRoute` in the Wear core,
  `link_route` vectors): the phone's data while it is fresh (at most
  max(6 s, 3 × the foreground snapshot interval) old and the phone is
  connected to a station or in demo); otherwise the station's own status
  while that is fresh; otherwise whichever is newer. Reachability plays no
  part: a phone that is in range but silent (suspended, closed, or lost its
  watch link) fails over to the direct link as soon as its data is older
  than that, and the watch goes back to the phone as soon as it publishes
  again (`phone_reachable_but_silent_fails_over_to_direct`,
  `phone_resumes_after_direct` vectors).
* Polling: only while the watch app is in front (Apple Watch: while its
  link is kept up, see "Rates"; every 5 s at most with the wrist down or in
  the background), provisioned, and the phone's data is not fresh; every
  3 s (saver 5 s, recovery 2 s), plain
  URLSession / HttpURLConnection requests, no sockets. The status asks for
  the user's units, the compass staleness and the page actions' state. The
  reply has the phone snapshot's data keys; the watch shows it with the
  pages, settings and catalog of the phone's last snapshot.
* The status line shows the path: "Via phone · updated 3s ago" or "Direct
  to GS · updated 2s ago"; with no fresh data a third line says "Contacting
  GS directly…" or "Can't reach GS directly: <error>".
* Plain-HTTP stations: the Apple Watch app allows arbitrary loads (ATS); the
  Wear app allows cleartext. With the phone's "skip TLS verification" for
  the station, the provisioning carries the SHA-256 of the station's leaf
  certificate that the phone read (`tls_sha256`, "Station trust"): the
  direct link (status polls, commands, tiles, voice) accepts exactly that
  certificate for the provisioned host and port, whatever names it carries,
  and refuses any other. A station's self-signed certificate names its IP
  addresses and `.local` names, not the name the phone uses (the jupiter
  test station's names `10.210.155.79`, `groundstation.local`, ... but not
  `jupiter`), so hostname verification must not apply: the watch compares
  the pin and answers `.useCredential` itself (Apple Watch `TrustDelegate`,
  never default handling for the pinned host, no `SecPolicyCreateSSL` or
  `SecTrustEvaluate`; Wear core `StationTls`: a per-connection
  X509TrustManager and a HostnameVerifier for that host only, tested with
  the jupiter station's real certificate in `StationTlsTest`: pin match on
  "jupiter" accepted, any other pin refused). Until the phone has read the
  certificate the provisioning carries only `skip_tls`, and the watch
  accepts that one host's certificate unverified, as before. The Apple
  Watch's Console shows "Trust evaluate failure: [leaf AnchorTrusted
  SSLHostname]" for every such request: the system evaluates the
  certificate before asking the delegate, and the line appears also when
  the delegate then accepts it, so it is not the error (the status line's
  "Can't reach GS directly: <error>" is). The station regenerates its
  certificate only when its names change or it nears expiry
  (GroundStation26 `web_server.rs`, `backend/data/tls/identity.json`); the
  phone reads it again every 10 min, and at once when the watch reports a
  `certificate` refusal, and a new fingerprint changes the provisioning.
* Wear OS: the phone app also runs a foreground service ("GS watch
  connected") while a watch with the GS app is reachable, so the phone keeps
  publishing in the background; Android may refuse to start it from the
  background, in which case the direct link covers it.

## Wire format v1

Transport:

| | Phone → watch | Watch → phone |
| --- | --- | --- |
| watchOS | `updateApplicationContext(["gs26": <snapshot json>])`; when reachable and the watch is foreground also `sendMessage(["gs26": json])` without reply handler | `sendMessage(["gs26_watch": json])` when reachable, else `transferUserInfo` (settings only) |
| Wear OS | DataItem `/gs26/snapshot`, DataMap keys `json` (String) and `seq` (Long); `setUrgent()` while the watch is foreground | `MessageClient` path `/gs26/watch` (UTF-8 json bytes) to nodes with capability `gs26_phone`; settings additionally as DataItem `/gs26/watch_settings` whose `json` key holds the same full message, so they sync after a disconnect |
| Map (watchOS) | manifest: `transferUserInfo(["gs26_map": json])`, replacing a queued one; tiles: `transferFile(url, metadata: ["gs26_tile": "z/x/y", "set": id])` | `tiles` report like `settings` (message when reachable, else queued `transferUserInfo`, replacing a queued report) |
| Map (Wear OS) | manifest: DataItem `/gs26/map` (`json`); tiles: DataItem `/gs26/tile/{z}/{x}/{y}` with Asset `tile` (JPEG) | `tiles` report as a `/gs26/watch` message |

Snapshot (phone → watch), abridged:

```json
{"v":1,"seq":42,"mode":"live",
 "station":{"name":"GroundStation","role":"primary","link":"connected","address":"gs.local:3000","base":"https://gs.local:3000","telemetry_age_ms":350},
 "account":{"signed_in":true,"sync":"synced"},
 "items":{"flight_state":{"label":"State","text":"In flight · Descent","unit":"","age_ms":0,"stale":false,"level":"normal"},
          "t_clock":{"label":"T-clock","text":"T+ 01:23","unit":"","age_ms":0,"stale":false,"level":"normal","clock":{"kind":"tplus","ms":83000}},
          "altitude":{"label":"Altitude","text":"1234","value":1234.0,"unit":"m","age_ms":200,"stale":false,"level":"normal"}},
 "pages":[{"id":"flight","kind":"items","title":"Flight","items":["flight_state","t_clock","altitude","velocity"],
           "actions":[{"cmd":"Abort","label":"Abort","abort":true,"role":"danger"}]},
          {"id":"cycle","kind":"cycle","title":"Cycle","items":[]},
          {"id":"compass","kind":"compass","title":"Recovery","items":[]}],
 "targets":[{"id":"rocket","label":"Rocket","lat":32.99,"lon":-106.97,"alt_m":1401.0,"age_ms":3000,"stale":false,"source":"Rocket GPS","fallback":false,"predicted":false},
            {"id":"ground_station","label":"Ground station","lat":32.98,"lon":-106.98,"alt_m":null,"age_ms":0,"stale":false,"source":"Saved GroundStation (manual)","fallback":true,"predicted":false}],
 "settings":{ "...": "WatchSettings, below" },
 "catalog":{"items":[{"id":"altitude","label":"Altitude","group":"Trajectory"}],"pages":[...all pages...],"targets":[{"id":"rocket","label":"Rocket"}]},
 "actions":{"Abort":{"enabled":true}},
 "link_timeout_s":15,
 "phone_fix":{"lat":32.9871,"lon":-106.9712,"age_ms":1500},
 "motor":{"required_impulse_ns":10400,"available_impulse_ns":11050,"margin_ns":650,"margin_pct":6.3,
          "liquid_burn_s":4.6,"vapour_burn_s":1.4,"label":"Prediction (model estimate)"}}
```

* `motor` is the station's motor prediction in numbers
  (GroundStation26 `motor_prediction.summary`, docs/live-prediction.md
  "Motor prediction"): the total impulse needed for the target apogee
  (`required_impulse_ns`), the impulse the current or planned fill gives
  (`available_impulse_ns`), the margin (`margin_ns`, `margin_pct`) and the
  predicted liquid and vapour burn times (s). Any value may be null (no
  target apogee, no physics motor). The phone sends it while it has the live
  predictor's status; the station's direct status sends the same object.
  Absent without a prediction. The watch apps show it as they choose (a
  prediction, never a measurement).

* A telemetry item older than its stale limit (10 s; 30 s for GPS and the
  AV battery) has `"text":"No data"`, no `value`, an empty `unit`,
  `stale: true` and its `age_ms`: the shared sensor rule
  (backend-contract.md "Sensor readouts"), never the old number. The
  station's direct status sends the same.

* `phone_fix` is the phone's own GPS position (never a manual position;
  absent without a fix in the last 2 min), for the watch's compass map
  while the watch has no fix of its own (see "Map background"). A direct
  status from the station never has it.

* `pages` are the enabled pages in order with the user's rows and the
  permitted actions (`cmd`, `label`, `abort`, `section` label, `role`,
  optional `confirm:{title, message, button}`); `actions` holds the station's enable
  state (and `reason` when disabled) of every action on them, with
  `active: true` while the button is lit, `output` (`open`, `closed` or
  `unknown`: the output's state, which sets the tile's brightness) and the
  Actions tab's `badge` ("Complete", "Unconfirmed", "Disabled", ...) when
  it shows one (all absent otherwise; see "Button colours"). An older watch
  ignores `role`, `active`, `output` and `badge`; a newer watch reading an
  older phone colours by `abort` alone (`danger` / `neutral`), lights
  `active` and shows the rest plain, without a badge. Both are
  absent/empty when no page has actions. The dashboard page carries its
  resolved highlights (the user's or the station's defaults); the Actions
  page carries every watch action that is not hidden, the ones the account
  cannot send with `unavailable:"<reason>"` (and a disabled state with the
  same reason in `actions`). The Actions page is sent also when it is empty.
* `catalog.pages` lists every page with its defaults: the dashboard with the
  station's default highlights, the Actions page with every watch action,
  hidden ones included (without `confirm`). The watch's layout editor and
  its Settings → Actions list choose from these.
* With very many actions (beyond about 40 with long confirmations) a full
  snapshot can exceed 32 KiB; the phone then sends `Snapshot::slimmed`:
  the catalog's copy of the Actions page is dropped, confirmation messages
  are cut to 100 characters and disabled reasons to 60. Since the action
  states carry output states, badges and reasons, that can still exceed
  it (64 actions with reasons: about 35 KB, `a_full_station_with_output_states_fits_one_message`);
  the phone then sends `Snapshot::slimmed_further` (confirmation messages
  dropped, the confirm step keeps title and button; reasons cut to 30
  characters). Before 2026-12-08 a snapshot that did not fit was dropped
  without a word and the watch said "no update"; now one that does not fit
  even then is logged ("[watch] snapshot of N KB ... not sent").
* `watch/phone-snapshot-sample.json` is a snapshot the phone builds with
  every field it can send; Rust checks it covers every key the phone emits
  (`phone_snapshot_sample_has_every_field_the_phone_sends`, regenerate with
  `GS26_WRITE_SNAPSHOT_SAMPLE=1`) and both watch cores decode it
  (WatchCore `ModelTests.testPhoneSnapshotSampleDecodes`, Wear core
  `ModelTest.phoneSnapshotSampleDecodes`), so a new field the watches
  cannot read fails a test instead of a watch dropping snapshots.
* A direct status from the station has the same data keys plus
  `"source":"direct"` and `seq` = server time; it has no `pages`,
  `settings`, `catalog` or `account`.

* `station.link` is `connected`, `connecting` (first connection, or the
  phone checking the session), `reconnecting`, `sign_in` (the station needs a
  login on the phone) or `offline`; `station.address` is the station's
  host[:port] or empty when none is chosen; `station.base` is
  `scheme://host[:port]` of the same station (no credentials, path, query
  or fragment; empty when none is chosen or the phone's address is not an
  http(s) URL), where a watch without a provisioned direct link fetches its
  map tiles ("Tile paths"). `station.tls_sha256` (lower-case hex SHA-256 of
  the station's HTTPS leaf certificate, DER) and `station.skip_tls` carry
  the phone's trust for that station to the watch ("Station trust"); both
  are empty / false for an http station or one the phone verifies
  normally. No credential travels in the `station` block. `seq` only grows,
  across both publishers.
* `items` holds every registry item; a missing value has `text:"--"`,
  `level:"unknown"`. `level` is `normal|warn|alert|unknown`.
* `clock.kind` is `idle|tminus|tplus`. The watch shows `T- MM:SS` counting
  down from `ms` (clamped at 0) or `T+ MM:SS` counting up, from the receive
  instant. From one hour the clock is `H:MM:SS` and from one day `D:HH:MM:SS`
  (`T+ 1:02:03:04`), the same text as the phone and station (`tclock_format`
  in `watch/test-vectors.json`). An `idle` clock's `ms` is the countdown
  length the next Launch runs (GroundStation26 sends it with its idle
  launch clock, `duration_ms`): the watch shows it standing still, `T- 00:10`,
  like the phone's header (`launch_clock_display`). Dashes, `T- --:--`, only
  when no launch clock has arrived (the item's text) or an idle clock has no
  length (`ms` 0). The same on both paths: the phone's snapshot
  (`publisher.rs` `clock_from`, `snapshot.rs` `clock_text`) and the
  station's direct status (GroundStation26 `watch.rs` `launch_clock`), and
  on the Wear OS status tile.
* Ages (`age_ms`) are at send time; the watch adds time since it received the
  snapshot. A target is stale when `stale` is true or its current age exceeds
  `settings.compass.stale_after_s`.
* `predicted` (always sent; a watch treats it as false when absent) marks a
  model estimate rather than a fix. See "Predicted rocket position" below.
* `heading_deg` (compass degrees, clockwise from true north) and
  `heading_source` appear on the live `rocket` target only: `attitude` (the
  station's vehicle attitude, backend-contract.md "Vehicle attitude", also at
  rest on the pad) or, only without any attitude, `gps_course` (GPS_NAV's
  ground velocity, at least 1 m/s, under 10 s old). Both watches draw the
  rocket as an arrow along it (turned with the map; WatchCore and the Wear core
  `Compass.markerArrowDeg`, `rocket_arrow` vectors); without it, its plain dot. The
  phone (`snapshot.rs` `rocket_heading`) and GroundStation26 `/api/watch/status`
  follow the same rule.
* `demo_offset:{north_m,east_m}` appears only in demo mode: the watch places
  that target at its own position plus the offset so the compass can be
  practised anywhere.
* Unknown page `kind`: show "Update the watch app". Unknown fields: ignore.

`WatchSettings`:

```json
{"version":4,"updated_ms":1730000000000,"updated_by":"phone",
 "pages":[{"id":"flight","enabled":true,"items":["flight_state","t_clock","altitude","velocity"],"actions":["Abort"]},
          {"id":"propulsion","enabled":true,"items":["tank_pressure","chamber_pressure","loadcell_mass","fill_percent"],"actions":[]},
          {"id":"trajectory","enabled":true,"items":["altitude","velocity","gps_altitude","gps_sats"],"actions":[]},
          {"id":"health","enabled":true,"items":["station_link","boards","av_battery","rocket_fix_age"],"actions":[]},
          {"id":"cycle","enabled":false,"items":[],"actions":[]},{"id":"compass","enabled":true,"items":[],"actions":[]}],
 "cycle":{"items":["flight_state","t_clock","altitude","velocity","tank_pressure"],"interval_s":5,"autostart":true},
 "compass":{"north":"true","stale_after_s":30,"targets":["rocket","ground_station","rrls"]},
 "units":"metric","power":"balanced","direct_link":true,
 "map":{"enabled":true,"cap_mb":3},
 "user_set":["page:actions"],"hidden_actions":["Vent"]}
```

Settings schema version 4 (`settings.rs` `migrate_to_v3` and `sanitize`,
WatchCore `Settings.swift`, Wear core `Settings.kt`; `settings_migration`
vectors in `watch/test-vectors.json`):

* Version 4 adds `hidden_actions` (commands taken off the Actions tab;
  opt-out). A version 3 document migrates with nothing hidden and every
  other choice kept: page switches, `user_set`, card rows and buttons,
  dashboard highlights, units and the rest. The version 3 page-default
  migration below runs only for documents older than version 3.
* An older watch build (version 3) drops `hidden_actions` when it sends
  an edit; the phone keeps its current list for an edit without the field
  (`WatchSettings::from_watch_value`), so the user's hidden actions
  survive. An older phone build ignores the field.

* New defaults: the auto-cycle page (`cycle`) off, the Actions page on.
* `user_set` lists the settings the user chose rather than took as defaults,
  as `page:<id>` (a page switched on or off). Every phone and watch edit
  that switches a page adds its key; keys are never dropped by a later edit
  (an edit from a watch that lost them cannot clear them).
* Upgrading a document from before version 3 (every page was on by
  default then, and nothing was flagged): a page still on takes the new
  default unless `user_set` lists it (so `cycle` goes off, `actions` stays
  on); a page switched off was the user's choice and stays off, flagged
  when that differs from the new default (`actions` off becomes
  `page:actions`). Version 1 and 2 documents both migrate this way, on the
  phone (every parse) and on the watches (decoding a snapshot).

Limits: `interval_s` 2–60, `stale_after_s` 5–600, `map.cap_mb` 1–5 (a
document without `map` gets `{"enabled":true,"cap_mb":3}`), ≤ 12 cycle items, ≤ 8 rows
per items page and on the dashboard (only those have rows), ≤ 2 actions per
page and ≤ 6 on the dashboard (command names; the Actions page keeps none),
document ≤ 8 KiB. A page the document predates is inserted after the
registry page before it (the dashboard first, the Actions page after the
data pages). Version 1 documents (no `items`, `actions`,
`direct_link`) migrate as described under "Page configuration". `updated_by` is `phone|watch|account`. The phone sanitizes every
document against its registry, so a watch may send any edit and the phone's
echo is authoritative.

Watch → phone:

```json
{"v":1,"type":"hello","app":{"platform":"watchos","version":"0.4.0","build":"43"},"direct":true}
{"v":1,"type":"activity","foreground":true,"page":"compass","app":{"platform":"wearos","version":"0.4.0","build":"1000000043"}}
{"v":1,"type":"settings","settings":{ ...WatchSettings with updated_by "watch"... }}
{"v":1,"type":"tiles","set":"9f2c4e1ab03d7c55","have":["11/449/824","13/1797/3297"]}
{"v":1,"type":"search_share","sharing":true}
{"v":1,"type":"search_track","session_id":"rs-…","points":[{"seq":12,"t_ms":1767225600000,"lat":31.76,"lon":-102.03,"acc_m":6.0}]}
{"v":1,"type":"direct_rejected","reason":"token","seq":1765170000123}
```

### Watch app version

`hello` and `activity` carry the watch app's `app` (`platform`
`watchos`/`wearos`, `version` = `CFBundleShortVersionString` /
`versionName`, `build` = `CFBundleVersion` / `versionCode`; absent from
older builds). The phone logs it (`[watch] Apple Watch app 0.4.0 (43) · …`
in the frontend log) when it changes and shows it in Settings → Watch next
to its own version and build (`watch_app.rs`): "same as the phone app", or
"versions differ; install the watch app that came with this phone build".
watchOS builds embedded by `build.py` carry the iOS app's version and build;
Wear OS release bundles the phone's version name. A difference is shown,
never refused: both sides still speak wire format v1.

### Reachability

iOS `isReachable` drops for a moment now and then while the watch app stays
open (most often in the simulators). The phone holds "reachable" for 5 s
after it was last seen (in `WatchBridge.m` and again in `bridge.rs`
`ReachabilityFilter`, which also covers Android), so the Settings status,
the link log and the publish rate no longer flap between "Watch connected"
and "Watch app installed, not open". A message from the watch counts as
seen. The Apple Watch greets the phone (`hello`) at most every 5 s when its
own reachability comes back.

## Watch layout

Both watches use the same pages and the same logic, checked against the
`connection_status`, `auto_cycle` and `alerts` vectors in
`watch/test-vectors.json` (`WatchCore/Status.swift`, `core/.../Status.kt`):

* Both watches: Status and Alerts are the Dashboard's first cards; see
  "Watch tabs" below. The link lines (path, station, direct link) are only
  in the Status card; the Alerts card holds only the items flagged `alert`
  or `warn` and is not shown while there are none.
* Path line: "Via phone · updated 3s ago" or "Direct to GS · updated 2s
  ago"; on the phone path with no data for longer
  than `link_timeout_s`, "Open GS on the phone · no update for 2m 05s"
  (the phone is in range but its app is suspended, closed or lost its
  watch link; it does not wake by itself) or "Phone
  not reachable · last update 2m 05s ago" (shown under the message on the
  setup page once the data is that old; see "Before the watch is synced").
* Station line: "Connecting to gs.local:3000…", "Connected to GroundStation",
  "Reconnecting to …", "Sign in on the phone (…)", "Can't reach …", "Phone
  not connected to a station", "No ground station · offline data".
* The cycle page (opt-in: off by default, turned on in the watch's
  Settings → Auto-cycle or the phone's Settings → Watch) is a vertical pager
  (watchOS `.verticalPage`, Wear `VerticalPager`) that advances every
  `interval_s`. The Digital Crown (Wear: rotary input) is the primary
  control, swipe works too; a manual move restarts the wait so the item
  stays for a full interval. Tap pauses or resumes. A small footer shows
  "2/5" or "2/5 · paused"; there is no countdown.

### Watch Settings screen

* The Digital Crown (Wear: rotary input) scrolls the settings list and
  never changes a value while scrolling. A value row ("Cycle every",
  "Stale after") takes the crown only after a tap selects it: it is
  outlined (Wear: highlighted) with − / + buttons and "turn the crown"; a
  second tap ("Done"), or scrolling the row out of view, releases it.
  Pickers open their own list.
* Layout: Dashboard, Edit cards (the Data tab's cards and their rows; the
  Data tab itself has no edit button, touch and hold still works) and Tabs.
* Actions: a switch per action (on: shown on the Actions tab), with an
  action's short reason under it when this account cannot send it; no
  explainer paragraphs. WatchCore `actionsSettingsRows` (Wear core
  `ActionLayout.kt`).
* Auto-cycle: a switch for the auto-cycling screen; its items, interval and
  autostart show only while it is on.
* Direct link: "Use direct link" is never shown on without credentials.
  Without a provisioned token and with the phone not signed in it is off
  and disabled, with "Not set up: turns on once you sign in (GS app on the
  phone → Settings → Account → Sign in)." The user's choice is kept, so the
  link turns on by itself once the phone is signed in. With the phone
  signed in but no token yet it shows the choice and "Setting up with the
  station…" (`direct_link_setting` vectors, `DirectLinkRow`).
* Layout: the lists use the whole screen and scroll behind the time and
  the page dots, dimmed there by the system's scroll edge effect; only the
  resting position is inset ("Scrolling lists"). Applies to Settings, the
  Dashboard, Data and Search tabs, the items pages and the layout editors.

### Scrolling lists

Every scrolling watch list uses the entire screen: its content scrolls up
behind the time and down behind the page dots, and the system's scroll
edge effect dims and softens what passes under them, so the time and the
dots stay readable. Only the resting position is inset (WatchCore
`ListInsets`, Wear core `ListInsets`, `list_insets` vectors), so the first
row rests below the time and the last above the page dots and nothing
tappable sits under them at rest. No clip, no mask, no opaque bar. Build
66926ea had clipped each list to a box between the time and the page dots
with a hand-made 12 pt bottom fade, which left the Flight card fading out
at about 60 % of the screen height (State, T-clock, then Altitude already
fading).

* Apple Watch: `fullScreenList()` (Dashboard, Data, Search, Settings) and
  `fullScreenList(pageDots: false)` (the layout editors and the settings
  sub-lists: Tabs, Cycle items, Targets) on the `ScrollView` / `List`. The
  scroll view keeps the safe area as its content insets (first row below
  the time) and adds `contentMargins(.bottom, 14, for: .scrollContent)`
  above the page dots of a root tab; on watchOS 26
  `scrollEdgeEffectStyle(.soft, for: [.top, .bottom])` gives the system edge
  effect (earlier releases keep their default edges). The items pages use
  `fullScreenList()` too. The Actions tab pages its grid and keeps its own
  sizing (no button under the time or the dots).
* Wear OS: every ScalingLazyColumn fills its page (`Modifier.fillMaxSize()`)
  with `contentPadding = fullScreenListPadding(pageDots)` (top 26 dp below
  the time text; bottom 16 dp above the page dots, 10 dp without), and its
  own edge scaling and fading dims the rows passing under the time and the
  dots; `TimeText` and the page dots draw over it.

## Before the watch is synced

Until it is synced the watch shows one page and nothing else: no other tab,
no page dots (Apple: `RootView` shows `SetupPage` instead of the
`TabView`; Wear OS: `WatchApp.kt` shows `SetupScreen` instead of the
pager). The page says what is missing, once, from WatchCore `WatchSetup` /
Wear core `WatchSetup` (vectors `watch_setup` in `watch/test-vectors.json`),
using only what the phone already sends (`mode`, `station.link`,
`station.address`):

| Watch state | Message | Line under it |
| --- | --- | --- |
| no data and the phone not reachable, or the shown data (phone or direct link) older than `link_timeout_s` | "Open the GS app on your phone" | the path line with the age ("Phone not reachable · last update 2m 05s ago"), once data has arrived |
| no data yet, phone reachable (Apple: `WCSession.isReachable`; Wear: a reachable node with `gs26_phone`) | "Waiting for the phone app" | "Phone in range · no data yet" |
| `no_station`, `station.link` `offline` (Connect screen, or the station could not be reached) | "Connect the phone app to a ground station" | "Can't reach gs.local:3000" when an address is known |
| `no_station`, `sign_in` | "Sign in on your phone" | the address |
| `no_station` or `live`, `connecting` (checking the session, first connection) | "Waiting for the ground station" | "Connecting to gs.local:3000…" |

Any direct-link line follows. Only when the data is genuinely old ("Open
the GS app on your phone") and came from a station (`live`), its
`alert`-level items follow (the safety-relevant ones; `warn` items and the
`station_link` item, which restates the connection, are left out), muted,
under "Last known alerts · 18s ago" with the live age, so old values never
look current (WatchCore `lastKnownAlerts`, Wear core the same). The
`no_station` items are the phone's current state, never shown as last
known. Synced means:
the shown data is at most `link_timeout_s` old (the rule that marks the link
lost), or the app is within the 10 s resume grace after coming back on
screen, and the mode is `live` past its first connection or `demo`. The tabs
appear as soon as that holds and always start on the Dashboard; when it stops
holding, whatever tab was open, the watch is back on the single page. A
Settings button at the bottom opens the watch settings (e.g. "Use direct
link"; Wear OS: touch and hold works too). A tab that disappears while the
tabs are shown (Actions on the phone's offline data, Search ending) falls
back to the Dashboard (WatchCore `keptSelection`).
The Wear tile shows the same message instead of the state and T-clock (from
the phone's last snapshot; the "data … old" line covers the age).

## Watch tabs

A few horizontal tabs (Apple: `RootView`, `.tabViewStyle(.page)`; Wear OS:
`WatchApp.kt` `HorizontalPager`), each scrolling (Wear: `ScalingLazyColumn`)
or paging vertically:

| Tab | Content |
| --- | --- |
| Dashboard (always first, the landing tab) | cards: flight state, T-clock and the link; alerts (only the flagged items, only when there are any); highlighted data; highlighted actions |
| Data | every enabled items page as a card (its rows and buttons) |
| Actions, Cycle, Recovery, Voice | the other enabled pages, in settings order (no Actions tab on the phone's offline data) |
| Search | while the recovery search runs |
| Settings | always last |

The Actions tab is a vertical pager (`.verticalPage`, Digital Crown or
swipe) of screens with at most six buttons (2 x 3; fewer, larger ones for a
section whose names do not all fit whole: see "Actions screen layout")
that fill the screen without scrolling; a new section starts a new screen,
titled with the section ("Fill system 2/3"). WatchCore
`actionGridPages(_:area:)` (Wear core `ActionLayout.kt`, unit-tested with
the same vectors as `ActionLayoutTests.swift`).

Tapping a button expands it into Cancel and Confirm with the exact command
("Sends Dump") and the station's button text on Confirm (no description
text). Confirm is inert for 0.5 s so a double tap cannot send, except
Abort's, which is live at once; Abort is never disabled, by the station's
policy, the watch's Actions lock or anything else (a press that cannot go
out from the watch says "ABORT not sent: (reason)"). Each
button is the action's whole name, the rows filling the screen; a disabled
one is dimmed, and tapping it opens the confirm step with its reason and
Confirm disabled. Haptics on send
and on the station's answer; the step closes by itself after 6 s (a shown
result after 4 s) and when its screen leaves.

### Wear OS tabs

Same tabs, layout format and editors as the Apple Watch, with these Wear
OS forms:

* The Actions tab is a `VerticalPager` (rotary input or swipe) of grids
  inset for a round screen (one two-column grid per face, 2 x 3 where its
  rows hold two lines, else 2 x 2, as on the Apple Watch); the Actions tab shows
  no banners. Each button is the action's whole name (wrapped onto the
  lines its row holds; one line in the fixed 44 dp rows of the dashboard
  and cards); a disabled one is dimmed and opens the confirm step with its
  reason and Confirm disabled.
* Touch and hold the Dashboard or Data tab (or "Edit dashboard" at the
  Dashboard's end, or Settings → Layout → Dashboard / Edit cards) to open
  its editor; Settings →
  Layout → Tabs edits the tabs. Rows are reordered by tapping a row and
  using its large ▲ / ▼ buttons (round-screen friendly, with a tick
  haptic); ✕ removes; "Add …" lists what can be added; Done asks "Save …?"
  (Save, Discard changes, Keep editing) and back/Cancel asks before
  discarding. No checkboxes or order numbers. Same core helpers
  (`setPageItems`, `setDashboardActions`, `arrangePages`, `moved`,
  `addableEntries`) and the same `WatchSettings.pages[]` sent through the
  phone link.
* Ambient (always-on, `AmbientLifecycleObserver`): a dimmed screen with the
  state, T-clock and data line; the activity stays started, so the link
  stays up with the wrist down.
* Status tile ("GS flight status"): the state and a T-clock that ticks on
  the tile itself (ProtoLayout dynamic time from its T-0), the data age,
  tap to open; updated when the state or clock kind changes, otherwise
  every minute. The watch's counterpart of the phone's Live Activity /
  Live Update.

### Format and storage

The layout is part of the watch settings document (`WatchSettings`, above);
no new storage. Per user, it syncs exactly like the rest of the document:
watch edits go to the phone as a `settings` message, the phone sanitizes
and echoes them, stores them locally (`watch_settings_v1`) and syncs them to
the account (`GET`/`POST /api/account/client-settings/watch`). The phone's
Settings → Layout → Arrange watch edits the same fields.

```json
{"pages":[{"id":"dashboard","enabled":true,"items":["altitude","tank_pressure"],"actions":["Abort","Dump"]},
          {"id":"flight","enabled":true,"items":["flight_state","t_clock","altitude","velocity"],"actions":[]},
          {"id":"propulsion","enabled":false,"items":["tank_pressure","chamber_pressure"],"actions":[]},
          {"id":"actions","enabled":true,"items":[],"actions":[]},
          {"id":"cycle","enabled":true,"items":[],"actions":[]},
          {"id":"compass","enabled":true,"items":[],"actions":[]},
          {"id":"voice","enabled":true,"items":[],"actions":[]}], "...": "rest of WatchSettings"}
```

* Dashboard: `pages[id=dashboard].items` (highlighted data, watch item ids
  from `catalog.items`, ≤ 8) and `.actions` (highlighted actions, GS command
  names, ≤ 6), in display order. An empty list means the station's default
  (`GET /api/watch/actions` `dashboard`); the dashboard is always enabled.
* Data tab: the enabled items pages in their `pages` order are the cards;
  each card's rows are its `items` (≤ 8, never empty).
* Tabs: the enabled non-items pages other than the dashboard, in `pages`
  order.
* Arranging the cards or the tabs moves those pages only within the slots
  they already hold (`WatchSettings.arrangePages(_:among:)`), so the two
  orders never disturb each other.

### Editing on the watch

Touch and hold the Dashboard or Data tab (or "Edit dashboard" at the
Dashboard's end, or Settings → Layout → Dashboard / Edit cards) to open
its editor; Settings →
Layout → Tabs edits the tabs. Rows move by touch-and-hold, then drag; the
red minus removes; "Add …" opens a list to add from (data from
`catalog.items`, actions from the catalog's Actions page, cards and tabs
from the pages that are off). Done asks "Save …?" (Save, Discard changes,
Keep editing); Cancel asks before throwing changes away. Only changed lists
are written, so an untouched dashboard list keeps following the station's
defaults. `LayoutEditor.swift`; WatchCore `setPageItems`,
`setDashboardActions`, `arrangePages`, `moved`, `addableEntries`.

## Compass

* Distance: haversine on R = 6 371 008.8 m. Bearing: initial great-circle
  bearing, true north. No bearing within 1 m or from a pole.
* Arrow rotation = bearing(true) − heading(true). The `north` setting only
  changes the printed bearing/heading numbers (magnetic = true − declination).
* watchOS: `CLLocationManager` heading; uses `trueHeading` when valid, else
  `magneticHeading` (declination = trueHeading − magneticHeading when both are
  valid). `headingAccuracy < 0` or > 25° shows a figure-8 calibration prompt.
* Wear OS: rotation-vector sensor azimuth (magnetic) plus
  `GeomagneticField` declination; sensor accuracy `UNRELIABLE`/`LOW` shows the
  calibration prompt.
* Expected accuracy: watch GPS ±5–15 m and compass ±5–15° after calibration.
  Within ~30 m of a target the arrow is not reliable; the watch says "Within
  N m — look around" instead of trusting the arrow.
* `watch/test-vectors.json` is checked by the Rust, Swift and Kotlin tests.

### Predicted rocket position

When the station loses the rocket's signal in flight, its loss-of-signal
prediction (GroundStation26 `GET /api/los_prediction`, state `predicting`)
estimates where the rocket is now. The watch gets that estimate as an extra
target:

```json
{"id":"rocket_predicted","label":"Predicted: no signal","lat":31.7591,"lon":-102.039,"alt_m":2190.0,
 "age_ms":12300,"stale":false,"source":"Prediction","fallback":false,"predicted":true}
```

* `age_ms` is the time since the last real rocket fix (the station's
  `since_fix_s`), not the age of the estimate. `stale` is false: a
  prediction is never stale by age, because its age is the reason it exists.
* The station puts it in `/api/watch/status` while predicting (direct link).
  The phone builds its targets from `/api/antenna/status`, so it also polls
  `GET /api/los_prediction` next to the antenna poll (same interval, and only
  while the compass shows the rocket) and relays it: right after `rocket`,
  only when `rocket` is a compass target, only while `state` is `predicting`
  with a valid `predicted_now`, label from the station (default
  "Predicted: no signal"). A prediction the phone received more than 30 s
  ago is dropped rather than shown frozen; a station without the route
  (404 three times in a row) is asked only every 30 s.
* Before a flight (and in flight while the signal holds), the station also
  lists the applied apogee plan's predicted landing as `landing_planned`
  (`"label":"Planned landing (prediction)"`, `"source":"Apogee plan"`,
  `"predicted":true`, `age_ms` since the plan was applied). It is gone after
  Landed and while `rocket_predicted` is shown. It is in `/api/watch/status`
  (direct link) only; the phone relay does not add it. A watch with a compass
  target selection shows it only when `landing_planned` is selected; with no
  selection it lists every target and draws this one as a prediction
  (`predicted: true`).
* `rocket_predicted` is never in `settings.compass.targets`: the compass
  lists it right after `rocket` whenever `rocket` is selected (and not
  otherwise). Tap cycles to it like any target. The rocket's own items
  (`rocket_fix_age`) keep using the real `rocket` target.
* Drawn distinctly in the LOS-prediction pink `#f472b6`: the label
  "Predicted: no signal" in pink, a hollow arrow, the age line
  "12s since last fix" (real targets read "fix 12s"), and on the map a
  hollow dashed pink ring with a dashed pink arrow from the watch dot when
  selected. The last real fix stays drawn as the normal rocket marker.
* `predicted_target` vectors cover parsing, the relayed target and the
  compass order, staleness and age line.

### No fix is no position

Both watch apps apply the app's one position rule (WatchCore `isValidLatLon`,
wear core `isValidLatLon`; the phone's is `src/geo_position.rs`): finite,
|lat| ≤ 90, |lon| ≤ 180 and not (0, 0), which is what a receiver without a fix
reports. An invalid or missing watch fix, `phone_fix` or target gives no
marker, distance, bearing or arrow; the compass shows `--`. The phone never
sends a `phone_fix` or a station/rocket target at (0, 0). Example targets
(`demo_offset`) are checked after the offset is applied to a valid watch fix.
Coordinate text reads "No fix" (`formatCoordinate`).

## Map background

The compass draws the station's map under it, so it reads like a map; with
the map, a direction cue on the watch dot takes the place of the large
arrow.

**Tile source.** The station's own tiles, `GET /tiles/{z}/{x}/{y}.jpg`:
the same source as the phone's map tab, served by the GS from its offline
bundle (Esri World Imagery, downloaded beforehand by GroundStation26
`map_downloader`), so it works in the field without internet. The phone
reads them through its existing tile cache (`fetch_station_tile`), so tiles
the phone map already showed cost nothing. No phone or watch ever requests
a public tile server; there is no OpenStreetMap or Esri traffic from this
feature. Credits: nothing is drawn on the map. The phone relays the
station's credits (`GET /api/credits`, the list its About page shows, map
data first) in the manifest, and the watch lists them under **Credits** at
the end of its settings (name, text, licence, link), as given. Without
station credits (an older station, or tiles fetched directly before any
manifest) it lists the manifest's `attribution` ("Imagery © Esri, Maxar,
Earthstar Geographics") under "Map imagery".

**Phone side** (`map_sync.rs`, dashboard publisher, every 15 s). Runs while
the dashboard is connected to a station for a paired watch with the app
installed and "Map background" on in the effective settings (the user's
when signed in, else the default: on). It used to need a signed-in user, so
a watch whose phone was not signed in drew the map (it has the default
settings) but never got a tile.

* Centres: the snapshot's targets in priority order: rocket (last fix),
  ground station, RRLS. Demo targets and the predicted rocket position are
  never centres (the rocket's last fix already is).
* Plan (`map_tiles::coverage`, `coverage` vectors): zooms 11–15 with radii
  10, 5, 2.5, 1.2 and 0.6 km (a watch face shows about 0.5–10 km across
  them), each clamped to the station's `max_native_zoom` from
  `/api/map_config`; low zoom first, centre by centre, nearest tiles first;
  at most 200 tiles.
* Budget: tiles are read in plan order and kept while the total stays under
  the size cap (Settings, 1–5 MB, default 3 MB); a tile the station does not
  have is skipped. Low zooms of every centre always fit before the detailed
  levels of the later centres.
* Rebuild (`replan` vectors) when a centre moves more than 500 m (the rocket
  landed far away), a centre appears or disappears, the cap or station
  changes, or the set is older than 7 days (then everything is resent, the
  station's tiles may have improved).
* Manifest (phone → watch): `{"v":1,"type":"map","set":"<16 hex>","tiles":["11/449/824",…],"attribution":"…","credits":[{"name":"…","text":"…","url":"https://…","license":"…"}],"cap_bytes":3145728,"max_zoom":15,"centres":[{"id":"rocket","lat":…,"lon":…}],"built_ms":…}`.
  `set` is a content hash of `tiles`. `credits` is the station's
  `GET /api/credits` list in the About page's order (fetched once per
  station, retried after a minute on failure; `url` and `license` optional,
  the watch shows only http(s) links); it is not part of `set`, and a change
  resends the manifest.
* Driven by the watch's own report: what is sent follows the watch's
  latest `tiles` message (its `set` and the tiles it holds), never what
  the phone sent earlier. The phone persists only the manifest; after it
  starts (also after an app update) and whenever the watch app's install
  or pairing state changes, it knows nothing about the watch's tiles and
  sends only the manifest, which makes the watch report 5 s after it
  arrives. Then `manifest_diff` gives the tiles to send, at once (a report
  or a change of the bridge bits starts a round immediately, not at the
  next 15 s tick).
  * A report naming no set or another set (the watch app was reinstalled,
    its cache cleared, the manifest not applied yet) gets the manifest
    again, and every tile it lacks is sent at once, also tiles sent
    shortly before.
  * A report with fewer tiles of the current set than before (the cache
    was trimmed or cleared) gets the lost tiles at once.
  * Otherwise a sent tile is not resent for 10 minutes unless a later
    report still misses it (the transfer may still be running).
  * No report within 30 s of the manifest while the watch app is open
    (reachable): the phone stops waiting and sends the whole set.
  Build 44 and earlier persisted the watch's last report on the phone, so
  after a watch reinstall the phone believed the empty watch held every
  tile and sent nothing; and iOS dropped an identical manifest as a
  duplicate, so a reinstalled watch never got it again.
  iOS cancels queued file transfers for tiles that left the set; Android
  deletes tile DataItems once reported or out of the set. Tile files wait
  in the app's temporary directory until sent. These pushes are
  `transferUserInfo` / `transferFile` (iOS) and DataItems (Android): they
  never launch the watch or the phone app, and the watch's report follows
  the rules of "When the watch wakes the phone app" (live only to a
  running phone app, else queued).
* Log lines (`[watch] map: …` in the phone's frontend log): "built set …",
  "sent the manifest of set …", "watch reports N tiles of set …", "sent N
  tiles of set …". On the Apple Watch, Console subsystem
  `com.ubseds.gs26.watch`, category `tiles`, logs each manifest, rejected
  tile file and report; Wear OS logs the report under `GsPhoneLink`.

**Watch side** (`TileStore.swift`, `TileCache.kt`).

* Status (`tile_status` vectors, `MapTiles.tileStatusText` / `tileHint`):
  the watch settings show it under the "Map background" switch: "No map
  tiles yet · the phone sends them while it is connected to the station",
  "Map tiles: 40 of 120 received · 10 km around ground station", "120 map
  tiles · 10 km around ground station, rocket", or "The station has no map
  tiles for …" (the phone sent an empty set). The area is the manifest's
  `centres` (target ids, `_` as spaces) and the plan's widest radius,
  10 km (`coverageRadiusM`).

* Tiles live in the app container (Application Support `map_tiles/`,
  excluded from backup; Wear `filesDir/map_tiles`), capped at the manifest's
  `cap_bytes` (the user's cap). Eviction (`evict` vectors): tiles outside the
  current set first, then least recently used.
* After receiving tiles or a manifest (debounced 5 s), at launch and when the phone
  becomes reachable the watch sends the `tiles` report.
* Rendering: the map fills the screen edge to edge (under the time, the
  banners and the page dots; Apple Watch ignores the safe area for the map
  only). The view point sits in the middle of the screen (Apple Watch: the
  middle of the safe area, between the text plates). Zoom fits the watch
  and the selected target (`auto_fit`: the target at 70 px from the centre
  on Wear OS, 36 pt (about 70 px) on Apple Watch, so it stays between the
  text plates; zoom 11–16). Switching target returns to the fitted zoom.
* Camera (`map_view` vectors, `MapCamera` in both cores), with the station
  map's follow and orientation semantics:
  * Follow location (default): the watch stays in the middle (the selected
    target before the first fix). As on the phone's maps (`docs/backend-contract.md`
    §12), panning and turning by hand stop following; heading-up then keeps
    the rotation it had, like the station map, until following again.
    Zooming (pinch, double tap) keeps following and zooms
    about the watch, which stays in the middle; a tap on the orientation
    button keeps it too.
  * Orientation: heading-up (default; the watch's own compass heading at the
    top), north-up, or free (turned by hand). Without a heading (no compass,
    as in the watchOS simulator and on some watches; an uncalibrated one:
    CoreLocation's invalid accuracy, Android's `SENSOR_STATUS_UNRELIABLE`;
    or no reading yet) the map is drawn north-up, also when panned away,
    and heading-up is not in effect (`heading_up`); it turns again when a
    heading arrives. The hint "No compass · map north up" then shows
    whatever the orientation button was set to ("No compass" while turned by
    hand; `heading_hint` vectors, `Compass.headingHint`); earlier it showed
    only while heading-up was chosen, so after a tap on the orientation
    button (which looks the same without a heading) it disappeared. Rotation follows the fingers: Wear OS turns with two fingers
    (and pinches to zoom); watchOS has no two-finger rotation, so on both
    platforms dragging the orientation button around the face turns the map
    with the finger. Turning by hand stops following (`rotate`: the centre
    stays where the view was), as on the phone, where turning ends follow;
    earlier the watches kept following while turned by hand. The button's
    tap, which switches north-up / heading-up rather than turning freely,
    keeps following.
  * Buttons (28 pt/dp, dark, where no text sits): both on the right,
    stacked about the watch dot one 34 pt/dp step apart (orientation above
    locate), clear of the time and the page dots on every watch size
    (`MapScreenLayoutTests`, `MapScreenLayoutTest`). Earlier the orientation
    button sat at 9 o'clock and locate at 3 o'clock. The orientation button
    shows north on screen (red tip), blue ring while heading-up; tap
    (`MapCamera.tapOrientation`, `orientation_tap` vectors): north-up →
    heading-up (only with a heading; follows again), heading-up or free →
    north-up; drag it around the face to turn the map. Without a heading
    (no compass, as in the simulators) it is dimmed and struck through
    ("No compass"), and a tap, which has nothing to switch to, says "No
    compass · drag to turn" on the map's status line for 2.5 s (with a
    haptic); a map turned by hand still resets to north-up, so the button
    always does something visible. Build 66926ea's tap returned early
    without a heading and changed nothing. The locate button, filled blue
    while following; tap: re-centre and follow, or while following back to
    the fitted zoom. There is no pan button on
    either watch (Wear OS had one, with a pan mode, until the map panned
    directly).
  * Zoom, within the cached tile levels (`zoom_range`: half a level below
    the lowest to two above the highest, 10–17 with nothing cached): the
    Digital Crown (below), a double tap one level in at the finger, in
    whole levels from the fitted zoom up to the deepest level
    (`MapCamera.crownOffset` / `crownRange`: no step that moves nothing);
    the locate button (while following) returns to the fitted zoom, as
    does switching target; Wear OS also pinches both ways.
  * Digital Crown (Wear OS: rotary input, crown or bezel): on the map
    (compass) page it zooms the map, whether or not tiles are cached
    (`MapCrown` in both cores, `crown_zoom` and `page_crown` vectors), so
    the watch dot, the targets and the arrow scale with or without a
    background (nothing cached: the 10–17 range). Apple Watch: one detent
    per zoom level (`digitalCrownRotation` over `crownRange`, by 1,
    sensitivity low, haptic detents), the crown kept in step with a double
    tap, locate and a new target. Wear OS: 240 rotary px per level
    (`MapCrown.rotaryOffset`), a tick at every whole level. The crown never
    changes page here: paging off the map page is the 20 pt/dp edge swipes
    and the page dots. The map page shows no scroll bar and no crown or
    position indicator (`MapCrown.showsScrollIndicator` false for the
    compass page only; Apple Watch `.digitalCrownAccessory(.hidden)` and
    `.scrollIndicators(.hidden)`, Wear OS draws no `PositionIndicator`).
    The compass page takes crown focus only while it is on screen, so the
    other pages keep their crown scrolling and the cycle page its crown.
    History: build 620055b made the crown page from the map (`CrownPager`)
    after the a750ca3 Mac retest could not leave the map page; with the
    edge swipes now paging during the drag, the crown zooms again
    (2026-12-07), also without tiles.
  * Gestures, both watches, as in a maps app (Google Maps, Apple Maps) and
    the phone's maps:

    | Gesture | Apple Watch | Wear OS |
    | --- | --- | --- |
    | One-finger drag starting inside the map | Pans (the map moves with the finger) and stops following | Same |
    | Swipe starting within 20 pt/dp of the left or right edge | Changes page once, as soon as it has gone 24 pt sideways (`MapDrag.route`; the page asks the root pager) | Changes page once (`MapDrag`; the map leaves the touch to the pager, which follows the finger) |
    | Digital Crown / rotary input (bezel) | Zooms, one detent per level, tiles cached or not (`MapCrown`); never pages | Zooms, 240 px per level, a tick at each whole level, tiles cached or not (`MapCrown`); never pages |
    | Double tap | Zooms in one level at the finger | Same |
    | Tap | Next target (after the double-tap time) | Same |
    | Pinch | — (watchOS has none) | Zooms about the fingers' midpoint; turns too only past 25 dp of arc |
    | Twist | — | Turns about the midpoint and stops following; zooms too only past a 7% spread |
    | Two fingers sliding together | — | Pans with the midpoint and stops following |
    | Drag the orientation button around the face | Turns the map, stops following | Same |
    | Tap the orientation button | North-up ↔ heading-up, free → north-up; keeps following | Same |
    | Tap locate | Re-centre and follow (following: back to the fitted zoom) | Same |
    | Touch and hold | — | Opens the watch settings |

    The zoom and turn about a point are `MapCamera.moveAbout` in both cores
    (`map_view` camera vectors, op `about`): the ground under the fingers'
    midpoint (or the tapped point) before the step is put back under the
    midpoint after it, at the zoom and rotation actually drawn, so it
    stays put and slides with the fingers; while still following only the
    zoom applies, about the watch. A twist or a two-finger slide stops
    following first. The double tap is `MapCamera.doubleTapLevels` /
    `DOUBLE_TAP_LEVELS` (one level, within the zoom range).
  * Two fingers, Wear OS (core `TwoFingers`, `MapGestureTest`), with the
    phone's thresholds (map-3d.js, MapLibre's): nothing moves until the
    gesture is decided from each finger's first 10 dp: a pinch, a twist
    (counted at 0.75) or a slide, whichever moved the fingers most; the
    motion so far is then applied. A pinch also turns once the twist reaches
    25 dp of arc on the smaller spacing, a twist also zooms once the spread
    reaches 0.1 of a level (about 7%). Earlier pinch and twist acted about
    the view centre and every bit of twist turned the map at once.
  * Paging: inside the map a one-finger drag pans (Apple Watch: the map's
    drag is a high-priority gesture, so it wins over the page `TabView`;
    Wear OS: the map consumes the move once past the touch slop, before the
    `HorizontalPager` sees it). A swipe that starts within 20 pt/dp of the
    left or right edge (`MapDrag.pageEdge` / `PAGE_EDGE`, `map_drag`
    vectors) changes page instead. Where a drag goes is one pure function
    of its start point and travel (`MapDrag.route` / `MapDrag.route` in
    both cores, `map_drag_route` vectors): `map` from the interior, `previous`
    right from the left edge, `next` left from the right edge (at least
    24 pt/dp, mostly sideways), else `none` (an edge drag never moves the
    map). On the Apple Watch the map's drag holds the touch, so the page
    makes the change itself through the root pager (`MapDrag.page`) as soon
    as the route says so, during the drag rather than at its end (a750ca3
    waited for the drag to end, and no page change was seen on the Mac
    retest), once per swipe and only while still on screen. On Wear OS the
    map leaves an edge drag alone and the pager takes it as on any page.
    Neither watch has a pan button or pan mode any more (Wear OS kept every
    swipe for the pager and panned only after a pan button turned pan mode
    on, as the Apple Watch did before it panned directly). Without the map the page
    behaves like any other (every swipe changes page; Wear OS: a vertical
    swipe also changes target). With VoiceOver the map's touch layer is
    hidden, and with TalkBack one finger never moves the map, so the screen
    readers' own page gestures work; "Next target" is an accessibility
    action of the target text (Apple Watch). The double tap delays the
    single tap (next target) by the platform's double-tap time
    (SwiftUI's `onTapGesture(count: 2)` before the single tap; Compose's
    `detectTapGestures` with `onDoubleTap`), as maps apps do; on Wear OS
    only while the map shows.
  * Position: the watch's own GPS and compass (CoreLocation with heading on
    watchOS; fused location and the rotation-vector sensor on Wear OS), run
    only while the compass page is on screen and the app is in front (also
    stopped wrist down), except while the watch shares a search track,
    which keeps its own background location. While the watch has no fix,
    the phone's `phone_fix` (at most 2 min old, `user_position`) stands in
    for the dot, the distance and the bearing: a grey dot and the hint
    "Phone GPS · no watch fix".
  Missing levels are cut from the nearest cached ancestor (`ancestor`
  vectors), so zooms between and beyond the sent levels still show
  imagery. Markers: rocket orange, ground station green, RRLS blue (dimmed
  when stale; the selected one larger with a white ring), the ground station
  and the RRLS as a disc with their icon in white, as on the phone map's
  badges (a laptop and a backpack: SF Symbols `laptopcomputer` and
  `backpack.fill` on watchOS, Material `Laptop` and `Backpack` on Wear OS,
  `stationSymbols` / `StationIconPaths`), the predicted
  rocket position as a hollow dashed pink ring, a landing target
  (`landing_planned`, any id starting with "landing": `Compass.isLandingTarget`
  in both cores) as a lavender `#d8b4fe` point with a dark `#0f172a` outline
  (the phone map's landing area colours; its arrow is lavender too), the
  watch as a blue dot.
* Direction cue (`map_cue` vectors, `Compass.mapCue` / `cueLengthPx` in
  both cores): on the watch dot, a blue wedge (±28°) for the way the watch
  faces at `heading + map rotation` (to the top while heading-up), only with
  a heading, and an arrow from the dot toward the selected target along the
  line between them on screen (`screen_bearing`; `bearing + map rotation`
  for a nearby target), so both stay right however the map is turned or
  panned, up to 10 px short
  of the marker and 10–20 % of the face long; white with a dark outline,
  dashed pink to a prediction, faded when stale. The map also points at a
  target inside the 30 m "look around" radius. Without a heading the map is
  north-up, there is no wedge and a struck-through compass icon on the
  status line says so (its spoken label: "No compass · map north up"); the
  bearing stays in the text. No north tick and no line to the
  target.
* Text: one line per row, each on a dark rounded plate (black at 72 %:
  white text keeps at least 7:1 on the brightest imagery), never over the
  map buttons (WatchCore `CompassLayout`, Wear core `CompassLayout.kt`,
  `compass_layout` vectors at 40, 41, 45 and 46 mm and on 192, 213 and
  227 dp round faces). On the map (`CompassLayout.mapLines`, both
  platforms): the target name (a › when there are more targets), the line
  under it (`CompassLine.subtitle`, `CompassLayout.subtitleText` /
  `fitted`): the distance, but only when the big distance line below found
  no room, so the distance is said once; otherwise nothing (no wording for
  a saved station position: the name alone; the snapshot carries no
  station name distinct from the title; the old saved-position line was
  dropped after the a750ca3 retest), and one link banner (the first of DEMO, the station, the phone link, the direct
  link; the other pages stack them all) above the buttons; below them the
  distance once it is known, and at most one short status line: when no
  tile covers the view, the tile hint ("No map tiles yet", "Map tiles: 3 of
  40 received", …: why the map is a plain grid comes first), else a hint that
  needs the user (phone GPS, waiting for GPS, look around, calibrate), else
  "Stale" / "Predicted" (with the small struck-through
  no-compass icon), else the bearing · fix-age line (`bearing_line`
  vectors): "152° SE true · fix 1s" ("mag" for magnetic north). While the
  watch has no fix there is no "--" distance and no bearing, only the hint.
  On the Apple Watch the text keeps clear of the system chrome
  (`AppleWatchChrome`): the safe area is read outside the full-screen map
  (inside `.ignoresSafeArea()` it reads zero), and the text starts at least
  42 pt down (the time reaches about 41 pt) and ends at least 26 pt above
  the bottom (the page dots, about 25 pt), at fixed point sizes;
  `ActionsLockTests.testMapTextClearsTheClockAndThePageDots` checks every
  watch size. The map itself fills the whole screen edge to edge on both
  watches (behind the time and the page dots; `CompassScreen.mapRect`);
  only the buttons, the title and the hint text are inset, each line on a
  dark plate so it reads over imagery. The band of
  the buttons and the watch dot stays clear of text. Each line is one line
  high and as wide as the screen allows at its height (it shrinks, then
  truncates); on a small screen the hint, then the status line go first,
  and a stale target's name turns orange when its status line had to go.
  Without the map (no buttons) the Apple Watch draws the large arrow
  between the same rows; Wear OS keeps its centred text with the arrow round
  the rim, with the same single banner and status line.
* When the map shows (`show_map` vectors, `MapCamera.showsMap`): the map
  background is on and there is a centre, whether or not any tile is cached
  and whether or not the watch has a compass. With no tiles the map is never
  empty: the watch dot, the targets and the arrow toward the selected one
  draw on the plain base (a dark slate background with a grid every round
  distance, `map_grid` vectors, WatchCore / Wear core `MapGrid`: cells at
  least 40 px, 10 m to 100 km, panning, zooming and turning with the map),
  with pan, the double-tap zoom and both buttons; the distance line and the
  orientation button's north needle say how far and which way. Only with
  the map off does the page show the plain compass (with no compass: "No
  compass on this watch").
* No cached tile under the view (`covers` vectors: the view centre's tile
  at the drawn level or an ancestor up to 6 levels up): the dot, the
  targets and the arrow still draw, on the plain grid, and the one status line says
  why (`tileHint`, unless a hint that needs the user takes the line): with
  nothing cached, which tile path is missing ("No map tiles: phone not
  reachable, station not set up", see "Tile paths"), "Map tiles: 40 of 120
  received", "No map tiles from the station", or, more than 10 km from every centre, "No
  map tiles here · tiles cover 10 km around ground station". Crown zoom,
  panning and the buttons still work, so the map stays usable around the
  target.
* Between samples (docs/user-motion.md, `user_motion` vectors): the watch
  dot glides onto each new fix and dead-reckons up to 2 s from the watch's
  own speed and course (never past its accuracy), the map follows the drawn
  dot, and the heading turns the short way round through a low-pass with no
  overshoot. Animation frames run only while either moves: none for a
  standing wearer with a steady compass.
* First frame: the map is drawn only once the page has its size (Apple
  Watch: the canvas draws nothing until its size matches the page's
  geometry; Wear OS: nothing at a zero size), so the watch dot and the
  target never flash at the left edge while the page lays out.
* Straight from the station (whenever a station is known, the map is on
  and the app is in front, whether or not the phone's data is fresh: the
  phone's set covers only the rocket, the ground station and the RRLS, and
  its transfers can lag or, in the simulators, may not arrive at all): the watch
  fetches missing tiles of its current view from
  `GET /tiles/{z}/{x}/{y}.jpg`, at most six at a time, a tile the station
  lacks not again for a minute. Where (`TileSource`, `tile_sources`
  `source` vectors): the provisioned direct link's base with its watch
  token (allowed read-only for watch tokens by the GS scope, GroundStation26
  `docs/backend/watch-direct.md`) and its TLS exception; without one, the
  station the phone's last snapshot names (`station.base`) with no token
  (the station serves tiles without a login, the same public imagery its
  web map loads) and the phone's trust for its certificate ("Station
  trust"). The view's tiles are asked for when
  the view changes and, while the map page is on screen, again every 10 s
  while some are missing, so a still view gets its tiles too: without a
  watch fix the map is centred on the selected target (the saved ground
  station), which never moves, and a fetch skipped while the page was off
  screen (the pager lays out its neighbours) or before the direct link was
  set up used to be the last one. A page that draws no map yet (nothing
  cached and a working compass) asks for the tiles a map centred there would
  need. Nothing about which tiles are fetched depends on a watch GPS fix. They go into the same cache as the
  phone's (least recently used first out).
* Tile paths (`TileSources`, WatchCore `TileSources.swift`, Wear core
  `TileSources.kt`, `tile_sources` vectors). With nothing cached and no set
  from the phone, the map's line and the watch settings name what is
  missing: "No map tiles: <phone>, <station>" (settings: "No map tiles yet
  · <phone>, <station>", with the failure reason). Phone: "phone not
  reachable" (WatchConnectivity / Data Layer not reachable and no fresh
  snapshot), "phone not connected to a station", "phone sent none yet".
  Station: "station not set up" (no provisioned direct link and no
  `station.base` from the phone), "loading from the station", "station has
  none here" (204/404), "station certificate not trusted" (the certificate
  is not the one the phone pinned, or not valid and the phone gave no
  exception), "station unreachable" ("(timed out)", "(not allowed)", "(HTTP
  500)", … in settings). The 4343920 simulator check had
  a 31 min old phone snapshot ("Updating · last data 31m 24s ago"), no
  provisioned direct link ("Voice not set up for this watch") and an old
  watch build that fetched only with the token, so no path was left and the
  map said only "No map tiles yet"; the snapshot already named the station,
  which now serves the tiles directly.
* Logs: the Apple Watch logs every step of the tile path to Console
  (subsystem `com.ubseds.gs26.watch`, category `tiles`): the
  WatchConnectivity activation ("WCSession activation 2, reachable …,
  companion installed …"), "map manifest from the phone", "phone tile z/x/y:
  stored", "direct-link provisioning from the phone (configured …)", "tile
  source: <base> with the watch token / without a token (phone snapshot),
  pinned certificate sha256 <first 12 hex>… / TLS verification skipped for
  this host (phone setting) / system TLS verification", "station certificate
  refused for <host>: not the one the phone trusts", "map manifest from the
  phone (live, …)", "phone tile z/x/y: N bytes (live)",
  "tile fetch skipped: <reason>" (once per reason), "direct tile z/x/y:
  requested" and its answer ("N bytes" or "none (missing)" / "none
  (failed(…))"), and the tile reports. Wear OS logs the same fetch lines
  under the tag `GsPhoneLink`.
* Station trust (`StationTrust`, WatchCore `TileSources.swift`, Wear core
  `TileSources.kt`, `tile_sources.trust` vectors; phone `station_trust.rs`).
  The Mac simulator check of 66926ea failed every watch tile with
  NSURLErrorDomain -1202 / -9813: the station's self-signed certificate,
  which the phone trusts, was verified normally on the watch. The phone
  trusts a station's self-signed certificate only through its own "skip TLS
  verification" setting for that station; then (and only then) it reads the
  leaf certificate the station presents (`native_media::fetch_station_certificate`,
  on a thread of its own, again every 10 min, after a failure every minute)
  and sends its SHA-256 as `station.tls_sha256`. The watch then accepts
  exactly that certificate for that host and port (`https://host` = port
  443) and refuses any other, even one the system would trust. Until the
  phone has read it (or if it cannot), `station.skip_tls: true` lets the
  watch accept that host's certificate unverified, mirroring the phone.
  Every other host, and a station the phone verifies normally, gets the
  system's verification; validation is never turned off globally, and the
  provisioned direct link uses the provisioning's own `tls_sha256` (else
  its `skip_tls`) for its host ("Direct link"). Apple
  Watch: the URLSession delegate (`TrustDelegate`) hashes the leaf
  (`SecTrustCopyCertificateChain`, CryptoKit SHA-256) and answers
  `.useCredential` / `.cancelAuthenticationChallenge` / default handling;
  Wear OS: a per-connection X509TrustManager on that `HttpsURLConnection`
  (`applyStationTrust`), the system manager for anything else. The
  certificate is regenerated when the station's names change or it nears
  expiry; the phone's next read picks it up. The pin is the phone's TOFU
  view of the station, never wider than the phone's own trust.
* iOS transfers: the manifest and the tiles go out with
  `transferUserInfo` / `transferFile` once the session is active and a watch
  is paired. While the watch app is reachable both also go out at once with
  `sendMessage` (the manifest under `gs26_map`, each tile up to 48 KB inline
  under `gs26_tile` / `set` / `gs26_tile_data`), falling back to the queued
  transfer on any error; queued transfers can wait a long time and in the
  simulators may never arrive, which left the watch at "phone sent none
  yet". A reachable watch app also counts as installed although
  `isWatchAppInstalled` reads NO (the simulators; `InstallHold`), and the
  phone's debug log says why no tiles go out ("[watch] map: not sending
  tiles: …", "no tile set yet: …"). They are not held back on `isWatchAppInstalled` (it reads NO
  in the simulators and after a late companion install while the app runs,
  which kept every manifest and tile on the phone and the watch map black);
  Rust decides when the app is really gone (`InstallHold`,
  `map_sync::link_idle_reason`). Anything from the watch (a message or
  queued user info) also delivers whatever waited: snapshot, provisioning,
  manifest, tiles.

**Settings.** Phone Settings → Watch → "Map background": on/off (default
on) and the size cap (1–5 MB), with a status line (`map_sync::status_line`):
"120 tiles (2.4 MB) cover 10 km around rocket, ground station; 118 of 120
confirmed on the watch", "Preparing map tiles from the station…", "The
station has no map tiles for …", "Station map tiles unavailable; retrying
every minute", or "Map tiles not sent: the watch app is not installed" (or
"the watch session is not active yet", "no paired watch", "map background
is off"). The link part comes from the bridge's current bits: build 44
showed the reason from the last 15 s round, so right after an install the
"Watch link" line said "not installed" next to bits that said installed
(the first round ran before WatchConnectivity had activated, when iOS
reads every watch as not installed), and the tiles followed only at the
next round. The same line ends the Settings → Maintenance
"Watch link" line, which shows without a signed-in user. The watch's own
settings screen has the on/off toggle and the watch-side status. Both edit
`settings.map` in the synced watch settings document.

## Voice

Push-to-talk voice chat on the wrist: the watch joins the same channel as
the station's Voice chat page (`/radio`) and the phone app's voice page, so
web, phone and watch users talk to each other.

```
watch ──WSS /api/voice/ws (Opus 16 kHz, 20 ms)──────────────┐
  │   (watch Wi-Fi/LTE or the system Bluetooth proxy)        ├─ GS voice relay ── browsers / phone (PCM16)
  └──phone relay: same protocol inside watch messages──phone ┘        │
                                                                      ├─ audience program buffer, RRLS radio bridge
```

### Transport and codec

* **Direct first.** The watch opens `wss://<station>/api/voice/ws` itself
  with its scoped watch token, like the direct telemetry link, so voice
  keeps working while the phone sleeps. Only when two direct attempts in a
  row fail and the phone is reachable does it relay through the phone
  (below); with no phone it keeps retrying direct (`voice.transport`
  vectors).
* **Opus, not WebRTC.** The station already runs a WebSocket voice relay
  (no WebRTC, no SFU); browsers send mono 16 kHz PCM16, 640 B per 20 ms
  (256 kbit/s). The watch says `"codec":"opus"` in its `auth` message and
  sends one Opus packet per 20 ms frame (16 kHz mono, about 24 kbit/s, 10×
  less radio time than PCM). The station decodes it to PCM16 for everything
  else (browsers, the audience program buffer, the RRLS radio bridge) and
  encodes PCM speakers once per frame for Opus listeners. A watch whose OS
  cannot encode Opus falls back to `"codec":"pcm16"`, which needs no
  station-side work.
* Frames: client → station one Opus packet (1–400 B) or one 640 B PCM16
  frame; station → client the four-byte little-endian speaker id, then the
  payload in the listener's codec (`voice.frames` vectors). Speaker
  `0xfffffffe` is the recovery radio.
* Control: `{"type":"auth","token":…,"codec":"opus"}` first (within 5 s),
  then `{"type":"transmitting","enabled":…}`, `{"type":"active","enabled":…}`
  (watch only, see "Phone and watch together"), `{"type":"radio","enabled":…}`
  and `{"type":"ping"}` every 10 s. The station sends `joined`
  (`id`, `codec`, `sample_rate`, `frame_samples`, `device`,
  `max_participants`, `max_talkers`), `roster` (`peers[]` with `id`,
  `name`, `transmitting` = on air, `waiting`, `device` = `web|watch`),
  `floor` (`state` = `on_air|waiting|idle`, `reason`, `talkers`,
  `max_talkers`), `handoff` (`held`, `by`), `error` (`message`),
  `radio_link`, `radio_state` and `broadcast_state`. Unknown types are
  ignored.
* Talk floor: the station forwards at most `max_talkers` (default 4) at
  once (GroundStation26 `docs/backend/crew-voice.md`, "Talk floor"). A
  push-to-talk press when the floor is full waits in line; the station
  sends `floor` `waiting`, drops the watch's audio until a slot frees and
  then sends `on_air`. The watch keeps talking through the wait and shows
  **Waiting** on the push-to-talk button instead of **Talking**
  (`voice.frames.server` vector `floor`). The phone relay passes `floor`
  through like every other station message.

### Access

The phone asks for voice chat in the watch token request
(`"voice": true`) while Settings → Watch → Voice is on, the Voice page is
enabled and Direct link is on. The station grants it only to an account
that has the voice transmit permission (administrators inherit it) and
rechecks it on every use; the provisioning message carries `"voice":true`
when granted. A watch token with voice reaches only `/api/voice/ws` and
`GET /api/voice/status` in addition to its other endpoints (GroundStation26
`docs/backend/watch-direct.md`); it never reaches the audience commentary
socket, the broadcast controls or any media page.

### Phone and watch together (echo avoidance)

The station groups a phone session with the watch whose token that session
issued. Within the group it never relays audio, so the watch never plays
the phone's microphone or the reverse. While the watch is *active* (it
joined; `active:false` yields), the phone is *held*: its microphone is
ignored, it receives no audio and it gets `{"type":"handoff","held":true}`;
the phone's voice page shows "Your watch has voice" and switches open mic
to listen-only. When the watch leaves or yields the phone gets
`held:false` and listens again; its microphone comes back only when the
user presses push-to-talk (never silently). A shared team login on other
people's phones is a different group and unaffected.

### Watch behaviour

* **Voice page** (page id `voice`, kind `voice`, enabled by default and
  ordered like any other tab in Settings → Layout → Arrange watch): channel name,
  connection state and path ("Direct to GS" / "Via phone"), a big
  push-to-talk button, who is talking (roster names with
  `transmitting`, the radio as "Recovery radio"), and Join / Leave.
  Push-to-talk is press-and-hold or tap-to-toggle (`voice.ptt` vectors);
  any talk stops after 60 s (`max_talk_ms`) so a stuck button cannot hold
  the channel. Haptics: start/stop/denied when `haptics` is on, a tap when
  someone else starts talking when `talker_haptics` is on (`voice.talkers`).
* **Volume**: the Digital Crown (Wear: rotary input) on the voice page,
  0–150 % in 5 % steps (`voice.volume`), saved to `voice.volume`. Never a
  bare number: on the Apple Watch a speaker glyph and the percentage beside
  the channel name once joined ("Volume 80 percent" to VoiceOver); on Wear
  OS "vol 80%" in the channel line, "Volume 80%" before joining.
* **Playback**: a per-speaker playout buffer that waits for two frames
  (40 ms), holds at most ten (200 ms, older audio dropped) and mixes all
  speakers with integer clipping (`voice.mix`).
* **Reconnect**: after a lost connection the watch retries with
  `floor(min(1 s × 2^(n−1), 30 s) × (0.75 + 0.5 × jitter))`; a refusal
  (permission, sign-in, no Opus) is not retried, a full channel is
  (`voice.backoff`). Reconnecting never turns the microphone back on.
* **Quick start**: a watchOS Smart Stack widget / complication and a Wear
  OS tile open the app straight on the voice page and join.
* **Microphone permission** is asked when the user first joins; a denial
  shows how to allow it in the watch's settings.
* **Background**: watchOS keeps voice running with the wrist down as a
  CallKit call ("GS voice chat"), which is what lets a watch app record,
  play and use a socket in the background; Wear OS runs a foreground
  service of type `microphone`, shown on the watch face as an Ongoing
  Activity (`androidx.wear.ongoing`). Leaving voice ends both. While the
  call runs both watches also keep their data link up (see "Rates").
* **Liveness**: the station sends the roster every second; 12 s without
  any station message (direct or relayed) counts as a lost connection and
  redials with the backoff above (Apple Watch also: a relay message the
  phone cannot take redials direct). A route change (AirPods or another
  headset, the call UI) or an ended interruption rebuilds the audio
  engine, which the OS otherwise leaves stopped (Wear OS: an
  `AudioDeviceCallback`, regained audio focus, or a failed microphone or
  speaker stream rebuilds the streams). Never two connections: Wear OS
  runs one session at a time and closes a socket opened by a superseded
  one.
* **Audio route** (`route`): `auto` (a connected Bluetooth headset, else
  the watch), `speaker` (always the watch) or `bluetooth` (prefer the
  headset).

### Settings

`voice` in the watch settings document:

```json
"voice":{"enabled":true,"channel":"crew","ptt":"hold","haptics":true,
         "talker_haptics":false,"route":"auto","volume":100}
```

`channel` is `crew` (the station's voice chat channel) or `crew_radio` (the same,
plus relaying push-to-talk over the recovery radio while the station offers
it); `ptt` `hold|toggle`; `route` `auto|speaker|bluetooth`; `volume`
0–150. Unknown values fall back to the defaults. A document without
`voice` gets the defaults and the Voice page appended.

### Phone relay (fallback)

When the watch cannot reach the station itself it sends the same protocol
through the phone, which opens `/api/voice/ws` with the watch's own token
(so the station still sees the watch, with its grant and group):

```json
{"v":1,"type":"voice","op":"open","codec":"opus"}
{"v":1,"type":"voice","op":"control","msg":{"type":"transmitting","enabled":true}}
{"v":1,"type":"voice","op":"audio","frames":["<base64 frame>", …]}
{"v":1,"type":"voice","op":"close"}
```

and the phone answers with batches (at most every 60 ms):

```json
{"v":1,"type":"voice","op":"server","text":["<station json>", …],"frames":["<base64 station frame>", …]}
{"v":1,"type":"voice","op":"closed","reason":"…"}
```

`control.msg` may only be `transmitting`, `active`, `radio` or `ping`
(the phone sends `auth` itself); at most 10 frames per message. The
messages travel on their own channel so the phone can drain them every
20 ms: iOS `sendMessage` with key `gs26_watch_voice` (watch → phone) and
`gs26_voice` (phone → watch), only while the phone app runs (heard live;
the relay never launches a closed phone app, "When the watch wakes the
phone app"); Android `MessageClient`
paths `/gs26/watch_voice` and `/gs26/voice`. The relay stops when the
phone app is suspended, which is why direct is preferred.

### Battery

Opus at 24 kbit/s keeps the radio mostly idle; nothing is sent while not
talking except a ping every 10 s. The microphone runs only while voice is
joined. Leave voice when not needed: a joined session keeps the audio
hardware and a socket alive (watchOS as a call, Wear OS as a foreground
service).

## Recovery search

During a recovery search (backend-contract.md, "Recovery search") the watch
can share its own track, relayed by the phone.

* **Opt-in on the watch.** The Status page shows a "Recovery search" section
  while the phone reports a running search. "Share watch track…" explains
  what is sent and asks for confirmation. The watch then sends
  `search_share` (`sharing: true`). The phone sends the opt-in to the
  station for the watch as its own searcher device (`<phone device id>-w`,
  "<user>'s watch", platform `watch`). The phone never opts the watch in by
  itself.
* **Snapshot.** Once the phone has seen a search status, every snapshot
  carries `"search": {"active", "session_id", "sharing", "acked_seq",
  "percent", "swath_m"}`. `sharing` is true only while the station's search
  runs and the station accepted the watch's opt-in for that session.
* **Recording.** The watch records only while its user wants to share and
  the snapshot says `active` and `sharing` for the same session. While it
  records it shows a red "● SHARING TRACK" and "Stop sharing". Fixes are
  thinned (5 m or 30 s, accuracy at most 100 m), numbered by the watch and
  kept in a persisted buffer of at most 5,000. Location runs only while the
  watch records, and then also with the wrist down or another app in front:
  * Apple Watch: background location updates (`UIBackgroundModes`
    `location`), started from the app in front when recording starts. Every
    fix goes to the recorder from the location callback (the 2 s tick does
    not run in the background) and the buffer goes to the phone at most every
    10 s; updates stop as soon as the watch no longer records (Stop sharing,
    or a snapshot that ends the search).
  * Wear OS: `SearchTrackService`, a foreground service of type `location`
    with an ongoing "Recovery search" notification and "Stop sharing",
    started from the open app while recording. It keeps the Data Layer
    listener (so it learns when the search ends), records through
    `PhoneLink.searchTick` and stops itself when the watch no longer records.
    It uses a plain ongoing notification; the Ongoing Activity API would need
    `androidx.wear:wear-ongoing`, which the build does not use yet.
  * Not a workout session (`HKWorkoutSession` / Health Services exercise):
    that needs HealthKit or Health Services permissions, records the walk as
    a workout in the user's health data and Activity rings, and App Review
    expects a fitness feature. Background location started from the app in
    front gives the same continuous GPS for a search. If device tests show
    watchOS suspending a long search anyway, a workout session is the
    fallback.
  If the phone is not reachable (or its app is suspended), fixes wait on the
  watch and go when the phone is back; the phone accepts them only for the
  watch's current opt-in and session.
* **Relay.** The watch sends `search_track` (at most 100 fixes, oldest first)
  to a reachable phone every 2 s. The phone takes custody in its own
  persisted outbox (`recovery_search_watch_outbox_v1`) and acknowledges the
  highest contiguous sequence number it holds in the snapshot's `acked_seq`.
  The watch drops what is acknowledged and resends the rest. The phone uploads
  with the watch's own sequence numbers, so the station's de-duplication
  covers a resend after a lost acknowledgement. The phone holds fixes only for
  the watch's current opt-in and session.
* **Stop.** "Stop sharing" on the watch sends `search_share`
  (`sharing: false`), and the phone forwards the opt-out at once. The watch
  discards its buffer. A new session, or the end of the late-upload window,
  ends the opt-in, and the watch drops its buffer when the session changes.
* An Apple Watch `search_share` is queued like `settings` when the phone is
  not reachable. A Wear watch repeats it every 10 s until the snapshot shows
  the station's answer.

Code: phone `watch_companion/search_relay.rs`; WatchCore `Search.swift`,
`GS26Watch/SearchPage.swift`; Wear core `Search.kt`, `PhoneLink.searchTick`
and the Status page's `SearchSection`. Tests: `search_relay` (gating,
out-of-order and repeated batches, the snapshot object), `SearchTests.swift`,
`SearchTest.kt`.

## Building

`build.py` targets `watchos`, `watchos_sim`, `watchos_sim_intel` (iOS app
with the watch app embedded; macOS) and `wearos`, `wearos_sim` (Wear OS APK);
see the README's "Watch companion targets". Manual builds: `watch/apple/README.md`
(macOS + Xcode) and `watch/wear/README.md` (Gradle). Phone-side Rust is covered
by the normal test commands.

### In TestFlight and App Store builds

The Apple Watch app ships inside the iPhone app's IPA, as one App Store app:
`GS26.app/Watch/GS26Watch.app`, with the push-to-talk widget in its
`PlugIns`. Installing GS26 from TestFlight or the App Store offers the watch
app on the paired watch (Watch app on the iPhone → Available Apps, or
automatically when "Automatic App Install" is on). There is no separate watch
listing and no separate watchOS release asset.

The release workflow's `testflight` job embeds it when two App Store
provisioning profiles exist as secrets, made with the same Apple Distribution
certificate as the iPhone app:

* `IOS_WATCH_DISTRIBUTION_MOBILEPROVISION_B64`: App ID
  `com.UBSEDS.GS26.watchkitapp`;
* `IOS_WATCH_WIDGETS_DISTRIBUTION_MOBILEPROVISION_B64`: App ID
  `com.UBSEDS.GS26.watchkitapp.widgets`.

Without the first, the IPA has the iPhone app only and the job summary says
"Apple Watch app: **not embedded**"; without the second, the watch app ships
without the complication. The embedded watch app and widget get the iPhone
app's version and build. The owner steps (making the two profiles in the
developer portal and adding the secrets from the Mac), the checks and the
verification of the IPA are in `docs/releasing.md` → "The Apple Watch app in
the IPA". The Wear OS app goes to the same Play listing's Wear OS track
(`docs/releasing.md`).

## Deploy to a watch for testing

**Refreshing profiles.** After adding a device or regenerating a profile in the
developer portal, open Xcode > Settings > Accounts, select the team and click
**Download Manual Profiles**. The build script looks in both Xcode profile
folders (`~/Library/Developer/Xcode/UserData/Provisioning Profiles` and
`~/Library/MobileDevice/Provisioning Profiles`) and uses an installed
development profile for the bundle id when it is newer than the local
`Groundstation_dev.mobileprovision` / `Groundstation_watch_dev.mobileprovision`,
so the local copies never need to be replaced by hand.

**Optional: the push-to-talk complication.** The watchOS "Push to talk"
widget/complication is a separate app extension with its own bundle id,
`com.UBSEDS.GS26.watchkitapp.widgets`. Without a profile for it,
`watchos_deploy` (and `with_ios`, and `--final` builds) sign and install the
watch app without the widget and print one line, `watch widget skipped: no
development profile for com.UBSEDS.GS26.watchkitapp.widgets; create that App
ID + profile to get the PTT complication`; nothing else changes. To get it:

1. In the developer portal, Certificates, Identifiers & Profiles →
   Identifiers → **+** → App IDs → App, bundle id (explicit)
   `com.UBSEDS.GS26.watchkitapp.widgets`, no extra capabilities.
2. Profiles → **+** → iOS App Development (watchOS uses iOS profiles), that
   App ID, your Apple Development certificate and the watch's device (the
   same devices as the watch profile).
3. Download it as `Groundstation_watch_widgets_dev.mobileprovision` into the
   frontend folder, or use Xcode → Settings → Accounts → **Download Manual
   Profiles**, or point `IOS_WATCH_WIDGETS_DEVELOPMENT_MOBILEPROVISION` at it.
   The newest of the local file and an installed profile wins, as for the
   other profiles. Distribution builds use
   `IOS_WATCH_WIDGETS_DISTRIBUTION_MOBILEPROVISION` (an App Store profile; a
   development profile there is skipped the same way). The TestFlight job
   sets it from a secret (see "In TestFlight and App Store builds").

A profile that does not list the watch is skipped the same way, with its
reason. `watchos_sim_deploy` always includes the widget (simulators need no
profiles).

`build.py` builds, signs and installs the companions for testing. Like the
phone actions they mirror, the device actions only install: `watchos_deploy`
behaves like `ios_deploy` (no launch) and the Wear actions like
`android_install`, so open GS26 from the watch's app list. `watchos_sim_deploy`
launches what it installs, like `ios_sim_deploy`. The Apple Watch actions install
only the watch app unless `with_ios` is given. `ios_sim_deploy` embeds the
simulator watch app under the phone app's `Watch/` (as the device and release
builds do) when `watchos_sim_deploy` has built one for this Mac in the same
Debug/Release configuration, so WatchConnectivity on the simulator finds its
companion instead of reporting `WCErrorCodeWatchAppNotInstalled`; it builds
no watch app itself and, without one, installs the phone app alone with a
note (`embed_sim_watch_app`, `tests/test_ios_sim_watch_embed.py`). Each action
builds first; add `existing` to reuse the last build and `debug` for a debug
build. A debug Apple Watch build opens a given tab and Actions screen at
launch from `GS26_DEBUG_TAB` / `GS26_DEBUG_SUB` (simulator audits; `watch/apple/README.md`
"Debug launch hook"); release builds have no such hook.

Each action (and each `--target watchos*|wearos*` build) first checks its
tools and stops before any build work if one is missing, printing the install
command: `xcodegen` (`brew install xcodegen`, not needed with `existing`),
Xcode's `xcrun`/`xcodebuild` (the full Xcode must be selected, not only the
Command Line Tools), `ios-deploy` for `watchos_deploy with_ios` only
(`brew install ios-deploy`); the Android SDK and `adb` for the Wear actions.

| Command | Installs on |
| --- | --- |
| `python3 build.py watchos_deploy` | the Apple Watch only (watch app, direct install) |
| `python3 build.py watchos_deploy with_ios` | connected iPhone (phone app); its companion install delivers the watch app |
| `python3 build.py watchos_sim_deploy` | the watch of an iPhone + Apple Watch simulator pair |
| `python3 build.py watchos_sim_deploy with_ios` | the phone simulator; its companion install delivers the watch app |
| `python3 build.py wearos_deploy` | a Wear OS watch connected over adb |
| `python3 build.py wearos_sim_deploy` | a running Wear OS emulator |

### Apple Watch

Prerequisites (macOS):

* Xcode 15 or newer with the watchOS platform installed, selected with
  `sudo xcode-select -s /Applications/Xcode.app`; `brew install xcodegen`
  (plus `ios-deploy` for `with_ios`).
* **Development** profiles with an `Apple Development:` certificate from the
  same team in the login keychain:
  * watch app `com.UBSEDS.GS26.watchkitapp` (always):
    `Groundstation_watch_dev.mobileprovision`,
    `IOS_WATCH_DEVELOPMENT_MOBILEPROVISION=...`, or an installed Xcode-managed
    profile, listing the watch's UDID;
  * iOS app `com.UBSEDS.GS26` (only with `with_ios`):
    `Groundstation_dev.mobileprovision` in the frontend directory,
    `IOS_DEVELOPMENT_MOBILEPROVISION=...`, or an installed Xcode-managed
    profile, listing the iPhone's UDID.

  Distribution profiles are refused.
* Developer Mode on the iPhone and on the watch (watch: Settings › Privacy &
  Security › Developer Mode; the switch appears after Xcode has seen the
  watch once in Window › Devices and Simulators).
* iPhone connected to the Mac (USB or the same Wi-Fi) and trusted; the watch
  paired with it, **unlocked and on its charger** next to it.

```sh
python3 build.py watchos_deploy                       # watch app only; one watch visible to Xcode
python3 build.py watchos_deploy watch="Rylan's Apple Watch"
python3 build.py watchos_deploy with_ios              # phone app; the iPhone installs the embedded watch app
python3 build.py watchos_deploy with_ios watch="Rylan's Apple Watch" phone=<iPhone UDID>
python3 build.py watchos_deploy with_ios watch=skip   # phone install only, no wait for the watch
```

Default steps (watch app only): list the watch with `xcrun devicectl list
devices` (fails early if none is visible or Developer Mode is off;
`watch=<name|UDID|identifier>` picks one of several), check the watch profile,
build the watch app (xcodegen + xcodebuild for watchOS), check the watch bundle
id (`com.UBSEDS.GS26.watchkitapp`, companion `com.UBSEDS.GS26`), dev-sign a
copy at `target/watch/watchos-signed/GS26Watch.app` with the watch profile and
install it with
`xcrun devicectl device install app --device <watch> target/watch/watchos-signed/GS26Watch.app`.
No `dx` build, no iOS signing, no `ios-deploy`: the phone app already on the
iPhone (from `ios_deploy` or an earlier `with_ios` run) is left as it is. The
watch app is a companion app (`WKRunsIndependentlyOfCompanionApp` is false), so
install the phone app once that way if the iPhone does not have it yet.
`watch=skip` and `phone=` need `with_ios`. Before the direct install it asks each
reachable iPhone (`xcrun devicectl device info apps`) for its GS26 version and
warns when it differs from the watch build: that phone app embeds another watch
version, which its companion install may push back over the direct one. Prefer
`with_ios` then.

If the direct install fails, the script stops and says what to check: watch
unlocked and on its charger next to the iPhone, Developer Mode on, the watch
visible (and not still preparing) in Xcode › Window › Devices and Simulators,
Mac, iPhone and watch on the same Wi-Fi. The phone fallback is
`watchos_deploy with_ios`, which installs through the iPhone.

`with_ios` steps: as above, plus check the iOS profile, build the iOS app with
`dx`, embed the watch app, sign the watch app and then the iOS app and install
**only the phone app** with `ios-deploy`. The iPhone's appconduitd then installs
the embedded `GS26.app/Watch/GS26Watch.app` on the watch (the companion
install). The script polls
`xcrun devicectl device info apps --device <watch> --bundle-id com.UBSEDS.GS26.watchkitapp`
every 5 s until the watch reports the embedded app's version and build
(`CFBundleShortVersionString`, `CFBundleVersion`), checks again 15 s later
(a failed companion install shows up as the app turning "not installed"), and
gives up after 900 s (`GS26_WATCH_COMPANION_TIMEOUT=<seconds>`). On timeout it
stops with where to look: Console.app with the iPhone selected, search
`process:appconduitd`, Errors and Faults. Nothing is launched.

It deliberately never installs the watch app directly as well. Doing both
races two installs of the same bundle: appconduitd enqueues its companion
install and marks the app installed, the direct install lands meanwhile, and
minutes later the companion install fails (`ACXErrorDomain Code=12 "Got error
12 in hello response from remote side"`), appconduitd marks the watch app not
installed and posts `ACXApplicationsUpdated`, WatchConnectivity reports
`isWatchAppInstalled == NO` and the phone stops sending to the watch.
Development builds keep one version/build across rebuilds, so on a device the
check cannot tell an older copy of the same build from the new one; the script
notes that when the watch already reports that build. If the companion install
does not start, Watch app on the iPhone › My Watch › Available Apps › Install
(or General › Automatic App Install) starts it.

`watchos_sim_deploy` builds `watchos_sim` on Apple silicon or
`watchos_sim_intel` on Intel, picks a pair from `xcrun simctl list pairs` (the
`(active, connected)` one, else another active one, else the one with booted
devices, activated with `simctl pair_activate`) or creates "GS26 iPhone" +
"GS26 Apple Watch" with the newest iOS and watchOS runtimes and pairs them, and
boots both (the watch simulator needs its paired iPhone running). Other
pairings of the same iPhone or watch simulator (simctl can keep a second,
disconnected pairing of the same two devices) are listed with the
`xcrun simctl unpair <pair id>` command to remove them; the script never
removes them itself.

By default it builds only the watch app, ad hoc signs it, installs it on the
watch simulator with `simctl install` and launches it; the iPhone simulator's
app is never installed or replaced. If the iPhone simulator already has GS26
with an embedded watch app of a different version/build, it stops first (with
`watchos_sim_deploy with_ios` and `xcrun simctl uninstall <phone> com.UBSEDS.GS26`
as the ways out): appconduitd would otherwise have a different embedded copy to
install over the direct one. A matching version/build gives it nothing to do,
so quick watch-only iterations between version bumps are unaffected.

`watchos_sim_deploy with_ios` also builds the simulator iOS app with the watch
app embedded and installs **only the phone app**; the iPhone simulator's
companion install delivers the watch app. The script polls
`xcrun simctl get_app_container <watch> com.UBSEDS.GS26.watchkitapp app` every
5 s until the installed bundle has the embedded app's version, build and main
executable (SHA-256, so a leftover copy of the same build number does not
count), checks again 15 s later, then confirms with
`xcrun simctl listapps <watch>` that the registered app has that build (the
app container's files alone are not proof the install landed), reports any
appconduitd errors logged during the deploy and launches both apps.

If the companion install has not landed after 300 s
(`GS26_WATCH_COMPANION_TIMEOUT=<seconds>`), or listapps does not confirm what
the app container shows, the deploy says so on stderr with appconduitd's error
lines from
`xcrun simctl spawn <phone> log show --predicate 'process == "appconduitd"' --last 15m --style compact`
(the last `ACXErrorDomain` error first, as `appconduitd error: ...`), then falls
back to a direct install, printed as

```
Falling back to a direct install of the watch app (the companion install did not land):
  xcrun simctl install <watch> <GS26.app/Watch/GS26Watch.app>
```

It waits 15 s (appconduitd may still replace the copy) and checks listapps
again. Success reads `Direct install done (fallback; the companion install did
not land): ...`, then both apps are launched. A failed fallback install, or a
watch that still reports another version, build or executable, stops the deploy
with exit status 1, the expected and reported build, the appconduitd error and
the commands to inspect; nothing is launched. A timeout is never reported as
success. (On a device, `watchos_deploy with_ios` still stops on timeout without
a direct install: there the race described above breaks the phone-watch link.)

Map tiles in the simulator: tiles reach the simulated watch from the
station directly (the simulators share the Mac's network): with the direct
link provisioned, or else at the station the phone's last snapshot names,
so one snapshot from the phone app connected to a station is enough even
if the phone simulator is closed afterwards. WatchConnectivity file
transfers from the paired iPhone simulator (`with_ios`, dashboard open)
deliver the phone's set as on a real watch, when the simulators deliver
them. The map's "No map tiles: …" line and Console (category `tiles`) say
which path is missing. The station must serve tiles around a target (the
rocket's last fix, the ground station or the RRLS). The set covers 10 km
around those targets: set the simulated location (Simulator › Features ›
Location › Custom Location, or
`xcrun simctl location <watch UDID> set <lat>,<lon>`) within that area.
Phone Settings → Maintenance → "Watch link" and the watch's settings show
how far the transfer got.

### Wear OS

Prerequisites: Android SDK platform-tools (`adb`) found through
`ANDROID_HOME`/`ANDROID_SDK_ROOT` (or `~/Library/Android/sdk`,
`~/Android/Sdk`), JDK 17/21. The device is picked from `adb devices` by
`ro.build.characteristics` containing `watch`; `serial=<serial>` chooses one
of several. The APK is installed with the same fallbacks as `android_install`
(streamed, no-streaming, push + `pm install`); it is not launched.

Physical watch over Wi-Fi debugging:

1. Watch: Settings › System › About › Versions, tap Build number 7 times.
2. Settings › Developer options: ADB debugging and Wireless debugging on (watch
   and computer on the same Wi-Fi).
3. Wireless debugging › Pair new device: `adb pair <ip>:<pairing-port>` and
   enter the code.
4. `adb connect <ip>:<port>` (the address on the Wireless debugging screen).
5. `python3 build.py wearos_deploy debug` (add `serial=<ip>:<port>` if several
   devices are connected).

Emulator: start a Wear OS AVD (Android Studio › Device Manager, or
`emulator -avd <name>`), then `python3 build.py wearos_sim_deploy debug`. If no
Wear emulator is running the script lists the Wear AVDs it found. To see live
data, pair the emulator with a phone (emulator or device) running the phone app
with Android Studio's Wear OS pairing assistant.

The Data Layer only connects apps signed with the same key: deploy the phone app
and the watch app both as debug or both as release. A release Wear APK needs
the phone's `ANDROID_KEYSTORE_PATH`/`ANDROID_KEY_ALIAS`/`ANDROID_KEYSTORE_PASSWORD`;
without them the deploy stops and asks for `debug`.

### Foreground location permission

The watch asks for foreground location when its location view first opens.
On Wear OS, **Allow location** opens the system permission chooser. If the
system no longer offers a prompt, **Location settings** opens the app’s
permission settings. Returning to the watch rechecks the current permission.
If the system settings screen does not open, the watch shows the path
**Settings › Apps › GS26 › Permissions**. Scroll the directions if needed,
then open **Location** there.
The watch still requires its existing precise permission for its own position.
An approximate-only grant does not enable that feature.

On Apple Watch, a denied permission directs the wearer to Settings. A
restricted permission is identified separately. Both watches clear their
own cached position when authorization is removed. A separately labeled
phone position can still be present when the phone supplies one.
