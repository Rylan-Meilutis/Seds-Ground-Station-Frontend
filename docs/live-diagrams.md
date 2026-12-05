# System overview and raw streams

## System overview tab

**System overview** draws **one combined view per station mode**, opened
automatically. It was called Live diagrams; its id stays `live-diagrams`, so
saved page layouts, links and a station's `branding.tab_labels` entry for it
keep working (a station label still replaces the name). The module is still
`live_diagrams`.

| Station mode | View | Shows |
| --- | --- | --- |
| Normal, HITL, testing | **Flight: fill system and vehicle on the pad** (`flight`) | The fill plumbing with the KG50 under the motor (fill mass), and the vehicle's AV bay: boards, buses, the radio to the GS and RRLS, the data the flight computer uses (its own IMU and barometer, GPS from the RF board; no magnetometer), the estimator, pyro channels, outputs and SD logging. The station's link health to the fill system, the AV bay and the RRLS. No KG1000, no chamber PT. |
| Test fire | **Test fire: fill system and motor on the stand** (`test_fire`) | The fill plumbing and the motor on the stand with the KG50, the KG1000 (thrust) and the chamber PT, and the fill system's link health. No AV bay. |
| Integrated ground test | **Integrated ground test: stand and rocket** (`ground_test`) | The test-fire view, plus the flight view's vehicle side (the same elements and bindings, taken with `include`): the rocket's AV bay (FC, IMU, barometer, GPS from the RF board, estimator, pyro channels, outputs, SD logging, PB and RF on the AV CAN bus) and the station side with the link health of the fill system, AV bay and RRLS. The rocket on the ground is drawn beside them with its FC phase and, while the test runs, the simulated altitude. Shown in and out of a ground test; while one runs (the station's IGT flag) the rocket and AV bay frames read SIMULATED: the FC flies a replayed flight, while the fill, the stand and the raw sensor rows stay real. |
| Any (picked by hand) | **System overview** (`network`) | The network topology with live board health and the fill system, AV bay and RRLS link health. |

In every view each valve shows whether it is open, closed, pending or stale,
each line shows which fluid is flowing, and pressures and masses sit where they
are measured.

The title row holds the view's title, an **(i)** button, the **station mode
view** tag (on the mode's view), the provenance badge (**Live**, or what is
simulated) and **Full screen**. The (i) button opens the topology's
`description` (what the view shows and when flow is drawn); the legend below
the diagram explains the symbols. Broadcast size shows no (i) button.

### Link health

What the diagram shows about the station's links comes from the station, not
from the client: `GET /api/network_topology` and the `NetworkTopology` frame
carry `link_health[]` ([backend-contract.md](backend-contract.md),
GroundStation `docs/live-diagrams.md#link-health`), and a topology binds an
entry with `{"status": "link:<id>"}`. The client knows no link ids, boards or
limits; it only:

- shows a reading as the state and the station's summary ("Fresh · 4/4
  boards", "Stale · 0/3 boards · 5 s ago", "Lost · not heard · 20 s ago"; idle
  and unknown links show the summary alone). Lost is drawn in the critical
  colour, stale greyed out;
- draws a node or link bound to it up while fresh, down while stale or lost,
  and neither (grey) while idle or unknown;
- ages each entry between messages (`age_ms` plus the time since it arrived,
  against the station's `stale_after_ms` and `lost_after_ms`), so a link turns
  stale and then lost even when no message arrives. The binding's `stale_ms`
  does not apply.

A fresh link shows no age, so it changes nothing per second; a stale or lost
one changes one text per second while the page is visible. The offline preview
(demo, replays) has no station links: the readings show their `missing_text`.
An older station without `link_health` is the same.

The `spi` edge kind (the FC's IMU and barometer, the RF board's GPS) is a data
link like `uart`.

The view comes from the station's layout (`live_diagram`, which GroundStation
resolves per mode). A layout without it (an older station or replay bundle)
falls back to the mode flags: `test_fire_mode`, the IGT status, else flight
(`live_diagrams::mode_view`). The operator can pick any other view from the
toolbar; the mode's view is marked **mode** and comes first. A change of
station mode returns to the new mode's view. A bundle from the old per-system
set still opens: its `fill`, `av_bay` and `stand` views are listed after the
others.

### Size on screen

- **Cropped to the view.** The SVG draws only the part of the view box the
  current view uses: its visible frames, elements and placed text, with a
  small margin (`place::Layout::content_box`). The integrated ground test's
  rocket column, shown only during a test, takes no room otherwise.
- **Fitted to the panel, never below a readable scale.** The diagram fills the
  panel's width and, where it can, its height. When fitting the height would
  draw it below 0.85 of its view-box size (`render::READABLE_SCALE`: node
  labels about 12 px, values about 14 px), it keeps that scale and the panel
  scrolls instead (the tab scrolls as a page; Mission Live scrolls the
  diagram inside the programme's video area, with the legend kept below).
  Full screen and broadcast size still fit the whole diagram
  ([full screen](#full-screen)).
- **Phones (640 px wide or less): a summary above the diagram.** It lists the
  station's link health (every reading bound to `link:<id>`, with its state
  and summary) and the view's key values: the readings the topology gives a
  `priority`, lowest first, at most 12 (a topology without priorities lists
  its readings with a warning limit, then its text states). The client names
  no readings of its own. The values carry the reading's state (stale,
  warning, lost) and update with the diagram; the diagram follows below, and
  pinch zoom and Full screen still work. Full screen shows the diagram alone.
  The summary is not mounted on a wider page, so it costs a desktop nothing.
- Tests: `tests/overview-scale-browser.mjs` (node labels and values at 11 px
  or more at 1280×800 and 1440×900 in the tab and Mission Live; the summary
  with link health and values at 390×844 and 375×667) and `summary.rs`.

### Labels and layout

The topology fixes where shapes, pipes, links and readings are; the client
places every other piece of text so that **no text sits on a line, a shape or
another text** at any width (`place.rs`). The placement runs once per
topology, IGT flag and text size (dashboard or broadcast), when the SVG is
built, never per value update.

- **Text inside a node** (names and sublabels of tanks, bottles, boards…) is
  fitted inside the outline, clear of the pipes and links that end on it:
  wrapped onto a second line, then drawn smaller (down to three quarters),
  then shortened with "…" and the full text in the node's tooltip. A load
  cell's dashed line runs between its name and its sublabel.
- **Readings** stay where the topology puts them. The label is shortened (full
  text in the tooltip) if it would reach a shape or line; the value gets the
  free width beside it, up to what its longest text needs.
- **Changing text** (a value, a valve state, a node's "no report" or "not
  heard for …") has a slot reserved for its longest text, where there is
  room. A longer text is wrapped (status lines), then drawn smaller, then
  shortened, with the whole text in the tooltip; it never leaves its slot.
  The slot is fixed, so a change is still a text edit.
- **Placed text** goes to the nearest free spot. A node's status line goes
  below the node, else above it, else beside it. A valve's name and state go
  below it, else above or beside it, with its actuator letter (S, M, QD, H)
  above the body or beside its name. A link's label goes beside its longest
  free stretch.
- **Links keep clear of status lines**: where a link leaving a node would
  cross that node's status line, its end slides along the node's side.
- Text sizes and widths come from a table of the widest common UI face (Noto
  Sans) with 9 % to spare (glyphs drawn tiny on a phone round up), so
  narrower faces (San Francisco, Segoe UI, Roboto) only leave more room.
  Text boxes span the ink: 0.76 em above the baseline,
  0.24 em below.
- **Overlap check.** `Layout::model` exports text boxes, shapes (outlines and
  pipe arrow heads) and lines (pipes, links, frame borders) in view-box units.
  `tests/lib/diagram-overlap.mjs` fails on any text/text, text/shape or
  text/line intersection, or text leaving the shape it is drawn in, and names
  the pair (`text node:gw:status "(status)" overlaps line edge:gs_fill`).
  - `place/tests.rs`: every bundled view, with and without its IGT elements,
    at both text sizes; the exported model
    (`tests/fixtures/live-diagrams/layout-model.json`) must match
    (`GS26_UPDATE_LAYOUT_MODEL=1 cargo test place::tests` rewrites it).
  - `tests/live-diagram-layout.test.mjs` (`node --test`): that model at
    desktop, mid and phone widths, with its own geometry.
  - `tests/overview-overlap-browser.mjs`: the rendered SVG (real text extents,
    stroke widths) in every view at 1440, 1024 and 390 px, at broadcast size
    and in an integrated ground test, while the demo's values move; and every
    changing text within its slot.
  - The audience programme places its text with a port of `place.rs` and
    its submodules (`place` in `station_ui/scripts/program-diagram.js`, same width table,
    same order of decisions, f32 rounding where a text sits on the edge of
    its room). `tests/station-program-diagram-place.test.mjs` (`node --test`)
    requires it to reproduce the exported model of every view, at both text
    sizes, so a change to `place.rs` fails there until the port follows; it
    also checks that model at 1920 and 1280 px.
    `tests/program-diagram-overlap-browser.mjs` checks the programme page's
    rendered SVG at 1920×1080 and 1280×720 in every view (and the ground test
    with its rocket) with fresh, stale and missing values.
- A station topology is placed the same way. Where its geometry leaves no
  free spot (a reading on a line, two readings on each other), the text keeps
  its position and the overlap check of the bundled copies reports it; fix
  the topology.

### Full screen

Every view has a **Full screen** button in its title row (live, demo, replay
and broadcast size alike).

- Browsers, WebView2, WebKitGTK and Android: the Fullscreen API on the diagram panel (prefixed on Safari).
- iPhone, or a webview that refuses the API: the panel covers the whole viewport (`data-full`, fixed, above everything, inside the safe areas).
- **Esc**, the platform's own exit and **Exit full screen** leave.
- The SVG fills the screen at its aspect ratio, so it stays crisp, and keeps updating (sampled at 10 Hz).
  It is scaled to the area between the title row and the legend (view box,
  `xMidYMid meet`, the SVG sized to that area by CSS), fitted to whichever
  of width or height limits it, with no fixed maximum width. A view
  squarer than the screen (flight on a 16:9 screen) is limited by the
  height and leaves room at the sides: the legend then moves into a column
  beside the diagram when that leaves the diagram larger (`data-legend`,
  decided by a `ResizeObserver` on the panel once per size change, so an
  iPad turned or a window resized re-fits it; nothing runs per frame).
- **Readable floor.** Full screen never draws the diagram below 0.55 of its
  view-box size (`render::FIT_MIN_SCALE`: the 11-unit text at about 6 px,
  node labels about 8 px). On a screen too small for that (a phone) it keeps
  that scale and pans inside the screen; the page itself never scrolls.
- `tests/diagram-fill-browser.mjs` checks every view at 1920×1080, 1440×900,
  1180×820, 820×1180 and 430×932: at least 95 % of the limiting dimension,
  the aspect ratio kept, clear of the title row and the legend, no text
  overlaps, no page scroll, the floor and its panning, and an iPad turned.

The AV-bay and IGT views draw the station's vehicle true to scale from
`GET /api/vehicle/geometry` (a frame's `vehicle` box); see [vehicle geometry](vehicle-geometry.md).

The tab is available to every session with view-data permission. Split view
(**Tools → Split view**) can place it next to Actions. **Broadcast size** frames
the diagram at 16:9 with larger text, for a wall display or OBS window capture.

- Topologies, state rules and sources: GroundStation `docs/live-diagrams.md`.
- Code:
  - `src/telemetry_dashboard/live_diagrams/topology.rs`: schema and validation.
  - `derive.rs`: pure rules, unit-tested (link health: `Value::Health`, `health_text`).
  - `shown.rs`: what each element shows, and its signal.
  - `render.rs`: SVG, and the part of the view box it draws.
  - `place.rs`: where each text goes and the model the overlap check reads; `place/text.rs` (text widths, fitting changing text to its slot), `place/geom.rs` (outlines and the intersection tests), `place/candidates.rs` (where status lines, valve labels and link labels may go; link ends).
  - `summary.rs`: the phone summary (link health and key values).
  - `include.rs`: `include` (a view takes whole frames of another view, the ground test's AV bay and station side from `flight`), expanded by the station's rule (GroundStation `docs/live-diagrams.md`, "Include"). The station serves views expanded; this expands the bundled copies and drops a view whose include does not resolve (a station view then keeps the bundled copy).
  - `pace.rs`: page visibility and animation frames.
  - `mod.rs`: the tab, its live inputs and the update loop.
- Bundled fallback topologies: `live_diagrams/topologies/*.json`. Keep them identical to GroundStation `backend/layout/diagrams/` (`include` and all; `topology::bundled` expands them). The station's copies replace them at load. Tests that read the files directly expand them with `tests/lib/expand-include.cjs`.

### Changes on the station

The station's diagrams are read when the view opens and again whenever the
station reports a new diagrams version: the dashboard polls
`GET /api/definitions/version` every 10 s while the page shows
(`definitions_version.rs`), and the view re-reads `GET /api/diagrams` only when
the version differs from the one it read. An edited file or a Settings value
the diagrams draw (the regulator set pressures) shows within about 10 s
without a reload; the same content under a new version rebuilds nothing. A
station without the route is not polled again until the app reloads; a local
station (demo, replay file) is not polled. The same poll reads the layout
again when its version changes, as after a mode switch.

**A new app build** never shows what an older one cached or computed. The
build id (version, build number and a hash of the bundled topologies,
`definitions_version::app_build_id`) is part of a live view's mount key and of
the saved layout and vehicle geometry keys; the first read in a new build drops
every such cache an older build saved. The native apps serve their document and
bundled assets with `Cache-Control: no-store`, so a webview never keeps the old
build's JavaScript or WASM; in the browser the station serves the document as
`no-cache` and the content-hashed `/assets/*-dxh…` files as immutable, so the
next load after an update takes the new build.

**Tools → Reload** starts the app over and reads everything from the station
again, the same on every platform: the browser reloads the page, and the
desktop, iOS and Android apps reload their webview's document and mount a fresh
app on the same page (`app_reload.rs`; the path a web content process recovery
takes). Sign-in, settings and the open page are kept. A command being sent
(an Abort just pressed, a primary request pending) is never cut off: the
reload waits up to 5 s for it.

### Rendering

- **Built once, updated in place.** The SVG is built once per topology: a
  view is mounted under its id plus a hash of its content (`view_key`), so
  reading the same topology again keeps it, and a changed topology or another
  view mounts a new one. The inputs (the latest-row
  store, the action policy, board status) are sampled every 100 ms without
  subscribing, derived (`derive.rs`) and turned into what each element shows
  (`shown.rs`: class, text, colour; ages at the seconds the labels show). Each
  element reads its own signal, and only signals whose shown value changed are
  written, so only those elements re-render and the DOM gets a few text and
  attribute edits. A sample that changes nothing shown requests no frame.
- **One write per frame.** Changes are applied in the next animation frame.
  Labels keep their size and position; nothing is created or removed per
  update.
- **Hidden page.** Nothing runs while the page is hidden (no timer; a
  `visibilitychange` wakes it), the flow animations pause, and the stores keep
  receiving data, so the view is current as soon as it shows. The station's
  RSSI is not polled while hidden. In demo mode and replays the playback holds
  still while hidden ([offline-preview.md](offline-preview.md#demo-mode)).
- **Flow animation.** A CSS stroke-dash animation with no JavaScript per
  frame, in steps of one view-box unit, which looks the same as a smooth
  animation and repaints a fraction of the frames. It stops under
  `prefers-reduced-motion`.
- Tests: `render_tests.rs` (a value change is one text edit; an unchanged
  sample writes nothing; another view mounts whole; a hidden page pauses the
  animation) and `tests/live-diagrams-browser.mjs` (in-place updates, nothing
  updates and the demo holds still while hidden).
- **Theme.**
  - Colours come from the dashboard theme.
  - Fluid colours are the first three categorical slots of the validated palette, with light and dark steps chosen from the theme's background.
  - Gas and vapour lines are also dashed, and every state has a text label, so colour is never the only cue.
- **Platforms.** Plain inline SVG and CSS animations (no `:has`, no SMIL, no canvas). They work in WKWebView, WebView2, WebKitGTK and Android WebView. The layout scales with the view box down to phone widths, where the summary carries the text ([size on screen](#size-on-screen)).

### Programme (audience) scenes

The Stream Manager camera layout and the rundown scene lists offer:

- **System overview: this station mode** (`diagram-mode`)
- **System overview: flight (fill + vehicle)**
- **System overview: test fire stand**
- **System overview: integrated ground test**
- **System overview: network** (`diagram-network`)

A saved scene of the old set (`diagram-fill`, `-av_bay`, `-stand`) shows its
successor. The programme page has the same full-screen button, shown only while
the pointer moves (a captured programme never shows it); Esc leaves.
The diagram fills the scene the same way as the System overview's full
screen (fitted at its aspect ratio between the header and the legend, the
legend beside it when that leaves it larger, decided on resize only). A
broadcast always shows the whole diagram; only the page's own full screen
keeps the readable floor and pans below it.

The programme page draws them with `station_ui/scripts/program-diagram.js`,
from the delayed programme snapshot, so the diagram stays in step with the
delayed video. It draws what the System overview draws at broadcast size:
the same placement ([labels and layout](#labels-and-layout)), text sizes,
stroke widths, actuator letters, pipe arrow heads and the part of the view
box in use. Its header is the title and the provenance badge (no
explanation). The SVG and its placement are built once per topology and IGT
flag; a snapshot changes only classes and text, and a changing text is
fitted again only when it changes. These controls need stream-manager
permission, as before.
`tests/station-program-diagram.test.cjs` checks that the programme applies the
dashboard's rules (including OVR, the per-binding staleness and full screen).
`tests/live-diagrams-browser.mjs` drives the tab in demo mode and a test-fire
replay: each mode's view, full-screen enter and exit, and a phone width.

### Mission Live

While the delayed programme shows no camera, Mission Live covers the
programme's video area with the station mode's view (no view picker), sized
to that area, with its full-screen button; the programme bar stays below
([media-and-dashboard.md](media-and-dashboard.md)). A diagram taller than that
area at a readable scale scrolls inside it ([size on screen](#size-on-screen)).
It is the same live diagram as the tab (built once, updated in place, idle while hidden) and
mounts only while it shows. It needs a station that serves at least one valid
topology of its own (`GET /api/diagrams`); otherwise the programme keeps its
artwork and valve panel. Not shown in streamer mode or to stream viewers, who
see the delayed programme only. `tests/mission-live-overview-browser.mjs`
checks the fit at desktop and phone widths, in-place updates, a hidden page,
a camera taking the area back and a station without a diagram.

## Raw streams tab

**Raw streams** (`raw-streams`) lists every telemetry stream the station
decodes. Each row shows the latest values with their field names and units,
the rate, the age, the provenance (live, sim or replay) and a row count. The
list polls `/api/stream/raw/catalog` once a second. Streams older than 10 s
are dimmed.

It also gives copyable connection details for the external feed: the WebSocket
URL, the NDJSON URL and a curl line, with optional type/sender filters and a
per-stream rate cap.

Administrators issue, list and revoke **stream viewer tokens** here:

- A token is shown once.
- It is read-only and reaches only the raw feed.
- Revoking it closes open feeds within about a second.

Feed schema and examples (OBS browser source, curl, Python): GroundStation
`docs/backend/raw-stream-feed.md`.
