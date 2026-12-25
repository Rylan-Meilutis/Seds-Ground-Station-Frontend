# App stopped notice

If the app's own code stops (a crash in the web build's Wasm, a dead event
loop, a native app whose Rust side no longer answers), the screen would keep
showing the last readings and buttons that do nothing. A notice says so
instead.

## What the operator sees

A red card in the middle of the screen, below the header:

- **The app has stopped**
- "Readings and buttons on this screen may be frozen, Abort included. Use
  another device or the station for Abort until the app is back."
- Web: "Reload the page to start it again." with a **Reload** button (reloads
  the page).
- Native apps: "Close the app completely and open it again." (no button: the
  page cannot restart the app's code).

The card goes away by itself if the app starts answering again.

## How it works

`src/app_stopped.rs`. `App` starts a small script in the page (plain
JavaScript, outside the app's Rust/Wasm) and sends it a beat every second.
The script shows the card when no beat has come for 8 s while the page is on
screen. A hidden page (background, minimized, another tab) is not judged, and
coming back on screen starts the 8 s again. A page whose own timer ran late
(the page was paused or busy) also starts again, because the app could not
beat during that time either. If the app's main thread hangs in a web
browser, no script on that page can run; the browser shows its own "page
unresponsive" prompt then.

## Panics in the native apps

The native panic hook (`init_panic_hook` in `src/main.rs`) calls
`app_stopped::note_panic` first. If the app's beat loop still runs (the panic
was on another thread), it tells the page at once and the card shows within
moments, hidden page or not, and **stays** until the app is reopened: later
beats do not take it away. If the panic took the beat loop with it, the
missing beat shows the card after 8 s as above. The hook cannot tell whether
the panic will be caught (a station-request handler catches its own), so
every panic shows the card. In the web build any panic ends the app's Wasm,
so there the missing beat shows it.

## What it never does

The notice only shows text. Neither it nor anything else sends Abort or any
other command on the app's behalf: a client going away (the app, a web page,
a viewer, a stream manager, the watch, a dropped WebSocket, an expired login)
never acts on the rocket. Lost boards still abort under the boards' own
link-loss rules. The operator's own Abort press is unchanged.

Tests: `node --test tests/app-stopped-notice.test.cjs` (the page script) and
the Rust unit tests in `src/app_stopped.rs`.
