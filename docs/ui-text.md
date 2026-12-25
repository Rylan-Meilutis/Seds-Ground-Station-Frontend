# Text on screen

Pages are read on a phone first. The rules below keep them short and uniform;
`tests/phone-text-audit-browser.mjs` checks them at 430x932 (iPhone Pro Max).

## One pattern for explanations

- A heading may have **at most one short visible line** under it
  (`.gs-lead`). Anything longer goes behind the heading's **(i)**:
  `InfoHeading { title, info, level }` or `InfoButton { title, body }`
  (`src/telemetry_dashboard/settings/info_modal.rs`). The (i) opens a dialog;
  paragraphs in `info`/`body` are separated by a blank line (`\n\n`).
- FlightForge passes `full_size: true` to `InfoButton` so the help button and
  its dialog’s Close button use the shared 44 px control.
- The station pages embedded in the app (Voice chat, Cameras & Recordings in
  `station_ui/pages`) use the same (i): a `button.gs26-info-button` with
  `data-info="<dialog id>"` that opens a `<dialog class="gs26-info-dialog">`.
- `details.gs-info` stays for disclosures that hold **controls** (for example
  "Save a protected capture now"), not for explanation text.

An information dialog contains explanation text and its Close control. Put
buttons that perform work, settings fields, downloads and acting links on the
page beside the content they affect. The Rust component accepts plain text.
An embedded HTML information dialog can use a form with `method="dialog"`
for Close. A named page control that opens an editor, such as Edit weather
inputs, can open its own editing dialog.

## Safety and state stay visible

A warning that changes what an operator may do stays on the page as one
short line (`.gs-notice--warn`, or the Actions status area); only its details
move behind (i). Examples: the Firmware Update warning ("delta .seds matching
the installed base only; flashing resets the board"), the HITL retraction
note from the station, "Disconnected from Ground Station" on Network Topology.
Why a control is disabled is a short `.gs-disabled-reason` beside it.

Alert highlights use the same 1.6-second pulse throughout the navigation and status card. A newly displayed warning or error joins the current phase of the station clock. Reduced motion gives it a steady highlight.

Each station condition row on the Warnings and Errors pages offers **Acknowledge** while it is active or State unknown, and **Dismiss** once it has resolved. With “Keep my own dismissals local” off (the default, Settings → Client → Telemetry → alerts) the review is sent to the station and every connected device shows “Acknowledged by NAME · time” and stops that item's blinking; a dismissed resolved row leaves every device's list. With it on, or for a viewer who is not signed in, or on a station without shared reviews, it stays on this device (“Acknowledged on this device · time”). An acknowledged active or unknown row, warning or error, stays listed on its page, shown as acknowledged (grey), until its cause clears. An acknowledgement made through the station (“Acknowledged by NAME”) also takes it out of the counts: the status card's “Errors: N” and “Warnings: N” count only items without one and each block disappears at 0, and once everything is acknowledged the header Status returns from “Attention” to its normal label (“Nominal”). An acknowledgement kept on this device only stops the blinking: the item stays counted and Status stays “Attention”. An acknowledgement covers the item as it was shown: if the same occurrence later changes (State unknown becomes active, or its reason changes), it counts and blinks again and offers Acknowledge again. Acknowledging an item that changed in the meantime is refused with “This alert changed. Check it again before acknowledging.” After a station restart a row restored as State unknown blinks again until someone acknowledges it again: acknowledgements from the earlier station run do not count. A recurrence is a new occurrence and alerts again everywhere. “Remote Alert Acknowledgements” off ignores other viewers' reviews on this device. Board outages keep their administrator acknowledgement (“Acknowledge board outage”). An outage note also counts only in the station run it was made in: after a restart the restored row blinks again and offers the administrator Acknowledge, and the earlier note is shown as history (“Acknowledged before the station restarted by NAME · time”).

The Connection page keeps “Not connected” visible after an administrator confirms seeing an outage. The row then shows “Not connected (acknowledged)” and the station reports who recorded the note and when. A confirmation opens within the page, with keyboard focus on Cancel.

## Floating notices

A problem that must stay in view but would otherwise push the page down
floats over it instead (`src/telemetry_dashboard/floating_notice.rs`): the
station link ("Station connection": connecting, disconnected with "Next
attempt in N s." and the last reason under "Connection details", or a saved
dashboard in use; Reconnect now / Reload, Change station on the native apps,
Dismiss for the saved dashboard) and a simulation in progress
("SIMULATION running": the run's name, stage and progress; its chip
"SIMULATION 40 %"; `role="status"`, on every page until the run ends).

- Station, simulation and toast notices share one stack fixed at the bottom of the screen (no layout height:
  the header, the page and the map keep their size), at most half the screen
  high, clear of the header and ABORT at the top and, on the map, of the map's
  control column. Over the full-screen map too.
- The station link notice is about this device's own connection, so losing the station (or still
  connecting) is a **warning** for this viewer in the warning colours, never an error, and it is never
  shared with other devices. A saved dashboard in place of the station's layout stays in the error colours.
- The **–** button minimizes a notice to a chip that stays visible: an amber
  "Disconnected · retry N s" (or "Connecting…"; a red "Saved dashboard"). A tap on the chip expands it.
- On the live Map, the top-left status group holds the altitude or no-fix chip and this device’s location status. Allow location asks this device for one foreground fix. The right-hand map controls remain accessible. The replay map does not offer live device permission.
- A minimize holds only for that problem: once the station reconnects, its next disconnect shows expanded.
- Data stays marked stale as before; nothing here changes what may be sent.

Tests: `floating_notice_tests.rs`, `tests/dashboard-connection-banner.mjs`
(production CSS, 320–1280 px, both notices, map controls),
`tests/station-disconnect-popup-browser.mjs` (the real app at 390x844 and
1280x800), `tests/test_floating_notices.py`.

## Live, last value and unverified states do not flicker

A reading, status or mode shows as live or current while the station keeps
answering, and as a last value, stale or unverified only once it really is.
Two rules keep a drawn frame from flipping between them:

- A periodic signal (the mode observer's `CLOCK`, a panel's timer) only
  schedules redraws. Freshness is judged with `judged_now_ms`, the monotonic
  clock read while drawing, never with the tick's stored time: a value stamped
  since the last tick would otherwise look received in the future and read as
  expired until the next tick.
- A time stamped by the station is compared with the station's clock as this
  client estimates it (`station_now_estimate_ms`, from `NetworkTime`), never
  with this device's own clock, which can be off the station's by any amount.
  The igniter current-sense panel uses it, and holds the last matched status
  and ADC sample for up to a second while a new status waits for its sample.

`tests/live-freshness-browser.mjs` runs 60 s of live data on a client 400 ms
off the station and fails on any last-value or unverified frame.

## Empty states

One empty state per section (`.gs-empty`), never one per card: the Dashboard
says "Waiting for telemetry" once under a section whose telemetry cards all
have no sample; the Data page shows the chart's empty state without a second
"Waiting for telemetry…" above it.

## Uniform layout

- Buttons in one row: `.gs-btn-row` (station pages: `.btn-row`) — one height,
  equal widths, wrapping in whole cells.
- Horizontal tab rows that can overflow fade at the trailing edge
  (`.gs-scroll-x`, or `var(--gs-scroll-fade)` as on the Checklists stage tabs).
- The Dashboard is one grid for every section and card kind: three columns,
  two on tablets and phones, one only below 340 px of width.
- Durations read as time ("1 min 26 s", "1.6 s"), never raw milliseconds.
- A zoomed graph shows one **Reset zoom** ghost button in its upper-right
  corner, normal width; it is hidden while the graph shows its default view
  (`graph_zoom.rs`). Its zoom and pan help is screen-reader text only, the
  graph's description: "Pinch, or Ctrl or Command and scroll, to zoom; drag
  to pan. Plus and minus zoom, arrows pan, 0 resets." It is a `hidden` element
  named by the graph's `aria-describedby` (`.gs26-zoom-help`), so it takes no
  space: it never wraps into a wall of text at phone widths or large text, and
  never makes anything scroll sideways. The full gestures are in the README
  ("Zoom and pan").

## Details and summaries

Use `review_details::metrics` for the main figures and
`review_details::section` for each named group of readings. Supply the label
and one value with its unit. Include measured zeros. Omit absent readings,
empty groups and placeholder dashes. Use the station's plain label for a
source or a decision. Keep notes below the readings and put instructions
in the heading's info dialog.

Client storage and Version use the same reading rows. In paired settings,
keep each saved version's rows with its origin and its own decision controls.
Display the complete saved label and omit missing readings. An explicit
station default or unset state can distinguish two versions.

Use the full available panel. A value gets its own line below the label
until the panel can fit both columns with at least 32 characters left for
the value. Keep words intact even with larger text. A numbered mark on a
plot refers to the time and full label below it. Several events can share a
time, so keep each caption even when all the numbers cannot fit on the plot.

When a report fills the width of a phone, keep a gutter for focus outlines
around the controls in the scroll area. Check both replay file choices with
the keyboard at 320 px, including when the choices wrap onto separate lines.

In the archive grid, size each column from the card’s text size. A larger
font should fit fewer cards per row. In saved diagrams, leave room above
labels and below values. A drawing with only one reading should keep its
natural width on a desktop. Check the top and bottom edges of the drawing
at 200% text with `tests/archive-run-picker-browser.mjs`.

A saved-data review uses the `--gs-space-3` gutter on each side.
A wider device safe area takes precedence. Check the left and right edges
of the full review at every text size, including the protected confirmation.

### Page gutter

Every workspace page has the same space between the pane edge and its content:
12 px on phones (up to 600 px wide), 16 px on wider screens. The value is
`--gs-page-gutter` in `src/design_system.css`. The page's root (the element
that scrolls) has the class `gs26-page` and sets no padding or margin of its
own. Cards and sections inside a page keep their own inner padding. The Map is
the one exception: the map fills the page and its controls float over it. The
broadcast program shown alone is also edge to edge. `tests/test_page_gutter.py`
checks the source and `tests/page-gutter-browser.mjs` checks every page at
390, 360 and 820 px.

### Simulator controls and narrow fields

The Simulator page and Run a simulation form have plain headings. Keep the
SIMULATION label with the actual data, including run rows, comparisons and
exports. The same label stays on simulated data outside the tab.

A group with up to three choices uses named buttons with a pressed state.
Longer lists keep a native select and a visible, wrapping copy of its selected
label. Only the select is exposed to assistive technology. Separate the field
label from the focus ring. The preset caption uses its name and the native
option uses its id. Station defaults restores the same local form as Reset.

FlightForge's New flight keeps its choice buttons, Fly and Close at the width
of their words, side by side, and each card's lines at its top. A choice the
worker cannot do is hidden, not shown disabled: an older worker offers no
Goal choice at all. Numbers on the FlightForge, live prediction, recovery and
Simulator cards go through `number_text::grouped` and `signed` ("10,007 ft",
"+1,200 m", a real minus sign); coordinates stay plain decimals. Altitudes
use the station's `display_unit`; distances and speeds use the user's
distance-unit setting (`sim_runs::Units`, "4.32 km", "2.68 mi"). Text on these
cards, the landing trace table included, is sized in rem so it follows 200 %
text, and the predicted apogee is its card's largest text. The Live FlightForge
flight and In flight cards share the `gs26-scaled-card` sizes: the "Newest
flight" headline 1.125rem, figures 1rem, body lines 0.875rem, and labels and
notes 0.75rem, so the notes stay the smallest text at any text size. The In
flight card's apogees and GPS/baro/fused altitudes use `display_unit` too,
and its update line is grouped ("#12,345 · 1,500 µs"). The Landing area card
uses the same sizes, its source line as the headline, and its radius and
drift in the user's distance unit. On the flight review, Landing miss uses the
user's distance unit, and the convergence and stage rows' times and
percentages use `signed` (a real minus, "−1.5 s", "−4.0 %").
On the Map tab the
Recovery card is one line with the rest in a closed disclosure, so the map
stays in view. `tests/ff-live-recovery-browser.mjs` checks the button widths,
the compact card, the trace's text size, the headline size, the scaled cards'
size order and the In flight card's unit.

The export preview places date and time in separate fields so the native
controls fit on a phone. Their combined timestamp and time zone are unchanged.
When a date field is narrower than the browser’s preferred width, check each
visible segment against the same value in an unconstrained native control.
The calendar icon must fit beside the complete date. The Recordings layout
test also scrolls to both checklist export buttons and checks each visible
line inside the button padding at normal size and at 200% text.

Use `tests/simulator-controls-browser.mjs` for the option counts and focus
clearance, and `tests/control-overflow-browser.mjs` for the page matrix. Check
both themes at normal size and 200% text. Short labels must fit even when a
control has no horizontal scrollbar.

The sidebar title can use its own line when text is enlarged, for a viewer
and for an operator whose toolbar shows ABORT; it is never cut off. Verify
Simulator, Notifications and a multiword station page name with
`tests/sidebar-heading-browser.mjs` (both toolbars). The test measures each
word against the toolbar and checks navigation and Tools against their baseline bounds when
`GS_UI_TITLE_REFERENCE` points to a prior receipt. The administrator Checklists
page uses `tests/checklist-title-browser.mjs` for its separate toolbar layout.

The Simulator fixture includes a station plan whose default is the second model and a
station that supplies no default. Check both cases when changing the picker.

## The audit

`tests/lib/text-audit.mjs` (`auditText`, run in the page) reports blocks of
running text taller than three lines and text that meets other text or a
control it is not part of. Text in dialogs, `pre`/`code`, closed `details`
and elements marked `data-text-audit="skip"` is ignored, and so is text (or a
control) under an overlay layer such as the open phone navigation drawer: the
element at its centre belongs to a positioned layer (fixed, absolute or
sticky, z-index 100 or more) that does not contain it, so it is not on screen.
An audit run with the drawer open therefore reports the drawer's own labels,
not the page behind them. A control merely overlapping text is not such a
layer and is still reported.

Use **Antenna aim** (only on a device with a working compass) and **Mic controls** in Tools. **Client → Tools** switches tools on or off and orders them; a choice that does not apply is left out, not shown disabled. Keep **Sign in** and **Sign out** on the account page (the sidebar's Account, or the Account row under Client), its only home. Use **Client → About** for version information. In installed apps, **Change station** under **Client → Station** opens the station chooser and **App icon** changes the icon on this device.

## Station choices

Use the option label the station provides. If it has no label, show its ID.
Show **Default** beside the station’s default choice. Put identifiers and
the full list of explanations in the info dialog. **No selection** means the
station has neither a saved choice nor a known default. **Saved choice
unavailable** means the stored choice no longer matches the offered list.
If the saved and proposed names look alike, identify each choice by its
position in the confirmation and the station’s audit. Read and save failures
show the station’s named reason or message. Other responses use a short
status notice so that upstream diagnostics stay out of the interface.

File versions use the first 12 characters in the summary. **Details** and
**Copy full hash** expose the complete value only when it is valid.
