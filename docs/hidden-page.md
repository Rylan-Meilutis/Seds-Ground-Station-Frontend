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
- the shared header clock and data-age labels (5 s instead of 4 Hz);
- the 2D and 3D maps, map station markers, LOS prediction, IGT view, raw
  streams and network topology redraws;
- the map tile pre-cache ([map-tile-precache.md](map-tile-precache.md));
- network metrics and translation polling (slower, not stopped).

## What keeps running

- The WebSocket and telemetry ingest. While hidden, live telemetry is
  ingested once a second (`HIDDEN_TELEMETRY_INGEST_INTERVAL_MS`) instead of
  per frame, so the latest readings, flight state, clock and notifications
  stay current without any drawing.
- Watch updates, the Live Activity / ongoing notification, proximity
  reporting, voice and search track: these run from native services and the
  data model, not from page rendering.
- Reconnects (1.5 s back-off while hidden instead of 250 ms).

When the page shows again the dashboard redraws at once, and when it was
hidden for one of the dashboard's 2 s checks or longer it also reseeds recent
history from the station (the connection may have dropped meanwhile).

## Tests

- `src/app_visibility.rs`: reasons, the events that set them, and what each
  change publishes.
- `tests/native-page-visibility.test.cjs`: the page bridge (reporting the
  webview's state, overriding `visibilityState`, firing `visibilitychange`
  only on real changes).
