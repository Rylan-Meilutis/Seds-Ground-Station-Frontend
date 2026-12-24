# Hidden page: what pauses when the app is not on screen

When nobody can see the page, the app stops drawing it. Data keeps flowing.

## When the page counts as hidden

| Platform | Hidden while |
| --- | --- |
| Web | the browser tab is hidden (`document.visibilityState`) |
| Android | the activity is paused (`onPause`, through tao `Suspended`) until `onResume`, or the WebView reports its page hidden |
| iOS | the app resigned active (`willResignActive`, tao `Suspended`) until it becomes active again, or WKWebView reports its page hidden |
| macOS | the window is minimized or fully covered (WKWebView follows window occlusion and reports it) |
| Windows | the window is minimized (a 0x0 resize or `IsIconic`); the WebView2 controller is also made invisible so it throttles itself |
| Linux | the window is iconified (GTK window state), or WebKitGTK reports its page hidden |

The native signal lives in `src/app_visibility.rs`. Each source is a separate
reason (app in background, window minimized, webview hidden) and the page is
visible only when none holds. An unfocused window that is still on screen is
visible.

## What it drives

Rust reads it with `telemetry_dashboard::dashboard_page_visible()`, as the web
build always has. The page's scripts see it through `document.visibilityState`
and `document.hidden`: in the native apps a bridge script makes them report
"hidden" while the app or window is hidden and fires `visibilitychange` when
that changes. So the same code pauses everywhere:

- the dashboard's render flushes, trend cards and data charts (redrawn once
  when the page shows, with everything that arrived meanwhile);
- the shared header clock, which drives the cards' values and data-age labels,
  the network time and T-clock badges and the board recovery panel: it stops
  ticking (no timer at all on the web) and ticks once the moment the page
  shows;
- the network metrics shown under Detailed (read again when the page shows);
- the 2D and 3D maps, map station markers, LOS prediction, IGT view, raw
  streams and network topology redraws;
- the network topology's link flow and packet pulse CSS animations (paused,
  so the hidden graph is not restyled every frame);
- the map tile pre-cache ([map-tile-precache.md](map-tile-precache.md));
- translation polling (slower, not stopped).

So a hidden dashboard leaves the DOM alone: the perf smoke's hidden ceilings
allow about one DOM mutation and one style recalculation per second
(`scripts/perf/baseline.json`, the same in the CI runner's
`baseline-ci.json`). What still reaches the page while
hidden is state that arrives as its own message (flight state, aborts, warnings
and errors, notifications, the action policy, the T-clock): it is applied at
once, so the views showing it update too.

## What keeps running

- The WebSocket and telemetry ingest. While hidden, live telemetry is
  ingested once a second (`HIDDEN_TELEMETRY_INGEST_INTERVAL_MS`) instead of
  per frame, so the latest readings, flight state, clock and notifications
  stay current without any drawing.
- Watch updates, the Live Activity / ongoing notification, proximity
  reporting, voice and search track: these run from native services and the
  data model, not from page rendering.
- Reconnects (exponential back-off with jitter: from 250 ms up to 10 s while
  visible, at least 1.5 s and up to 30 s while hidden; an OS network change
  reconnects at once).

When the page shows again the dashboard redraws at once (in the browser the
header clock wakes on `visibilitychange`; in the native apps the visibility
change itself ticks it and wakes what waits for the page, with a 5 s check
behind it), and when it was
hidden for one of the dashboard's 2 s checks or longer it also reseeds recent
history from the station (the connection may have dropped meanwhile).

## Leaving the map

Map and Replay pause when they are off screen. While visible, their 3D views
draw on demand.

**While shown.** The 3D map, the flight replay scene and the saved-recording
viewer draw on demand (no continuous loop): a frame when something changed or
moves, at most 30 a second on phones (a display frame that comes too early is
skipped, so 30 fps is every other frame at 60 Hz), with tile uploads bounded per
frame (the camera's imagery levels take a few tiles a frame; on phones the
3D map's ground textures are uploaded at most once a second while their tiles
arrive). A ground texture's colour match (its tone) is gathered from its tiles
as they arrive, into a 48 px CPU canvas, so the whole texture is never read
back: with software WebGL each read stalled the page for 0.8 to 1.6 s, three
times per ground. The shared pacing is `framePacer` in
`station_ui/rendering/three/replay-scene.js`. Mission Live's trajectory view
(`trajectory-view.js`, [media-and-dashboard.md](media-and-dashboard.md#trajectory))
uses the same pacer at 30 fps on every device, gates its ground tiles with
`whenVisible` and ends them with the view.

**Hidden** (tab or app in the background): no frame is drawn and no new imagery
tile is asked for; a frame asked for meanwhile, and one more, are
drawn when the page shows, and the loads continue where they were. A data
update while hidden (a flight track that grows) only extends or replaces its objects.

**Left** (another page opened): the 3D view is disposed: its frames, its ground
and camera-detail tile loads (stopped, including a ground still loading; tile
bytes already fetched stay in the app's tile cache for the next view), buildings,
WebGL context (`forceContextLoss`), observers and listeners. The 2D map's
MapLibre instance is removed (`releaseDetachedGroundMap` in
`static/ground_map/07_follow_camera.js`, once its container has left the page):
its WebGL context, tile requests and decoding, gesture hooks and window
listeners go with it, after the view is saved. Replay uses the same
map. Leaving it also disposes its player (its frame pacer, listeners and the bar's
observer) and clears the replay cursor. Going back to the Map builds both maps again from the
saved view and the tile caches (no tile is asked for again).

What keeps running by design: the map tile pre-cache's area phase continues
when the map is left, paced at about 8 tiles a second
([map-tile-precache.md](map-tile-precache.md)); and a few listeners installed
once per page (the map runtime's error guard and no-select guard, the map tab's
size guard, the compass, the standalone replay loader's object-URL cleanup),
which do nothing without a map and do not pile up per visit.

`node tests/map-teardown-browser.mjs` (after building the web bundle) checks
this at 430x932 against a synthetic station (slow imagery tiles, heightmaps,
buildings, the nominal 10k flight): it opens the Map in 3D and leaves while the
ground is still loading, opens it again fully loaded, hides and shows the page,
opens a saved recording in Replay and closes its recorded map pane, then
returns to the Map. After each visit a 5 s window on Actions must show no
animation frame, timer or observer from map or 3D code, no WebGL call, no tile
(other than the pre-cache's, within its pace), terrain or buildings request, no
worker message, no image decode, no listener left by the visit and page
evaluate round trips under 50 ms; while hidden the map draws and uploads
nothing; no texture canvas is read back while the views load; and the 3D view
comes back. `MAP_TEARDOWN_BROWSER=webkit` runs it in Playwright's WebKit
(`WEBKIT_BINARY` for its executable); `MAP_TEARDOWN_REPORT=1` prints every
failed check and goes on (a before/after measurement). `tests/drawer-navigation-browser.mjs` (same station, Chromium and Playwright's
WebKit, with touch) leaves the Map in 2D, in 3D and after Mission Live's Back
through the phone navigation drawer, as the iPhone audit does: the open drawer
is the top layer over its whole panel (no page text, map or control drawn over
it), the tap lands on the page's link, the new page is shown with the drawer
closed and no map left within 1 s, and the page then answers evaluate round
trips within 250 ms. `tests/frame-pacer.test.mjs`
covers the pacing and `tests/terrain.test.mjs` the tile-based tones and the
loads that wait while hidden and stop when the view goes away.

## Tests

- `src/app_visibility.rs`: reasons, the events that set them, and what each
  change publishes.
- `src/telemetry_dashboard/clock.rs`: the header clock does not tick while
  hidden; only bulk telemetry waits for the slow hidden ingest.
- `tests/dashboard-live-graphs.mjs`: while hidden and streaming, cards, age
  labels and the clock make no DOM change, a warning still arrives, and
  showing the page draws the latest value at once.
- `tests/native-page-visibility.test.cjs`: the page bridge (reporting the
  webview's state, overriding `visibilityState`, firing `visibilitychange`
  only on real changes).
- `tests/map-teardown-browser.mjs`, `tests/frame-pacer.test.mjs`: the maps and
  Replay while hidden and after leaving (see "Leaving the map").
