# Text on screen

Pages are read on a phone first. The rules below keep them short and uniform;
`tests/phone-text-audit-browser.mjs` checks them at 430x932 (iPhone Pro Max).

## One pattern for explanations

- A heading may have **at most one short visible line** under it
  (`.gs-lead`). Anything longer goes behind the heading's **(i)**:
  `InfoHeading { title, info, level }` or `InfoButton { title, body }`
  (`src/telemetry_dashboard/settings/info_modal.rs`). The (i) opens a dialog;
  paragraphs in `info`/`body` are separated by a blank line (`\n\n`).
- The station pages embedded in the app (Voice chat, Cameras & Recordings in
  `station_ui/pages`) use the same (i): a `button.gs26-info-button` with
  `data-info="<dialog id>"` that opens a `<dialog class="gs26-info-dialog">`.
- `details.gs-info` stays for disclosures that hold **controls** (for example
  "Save a protected capture now"), not for explanation text.

## Safety and state stay visible

A warning that changes what an operator may do stays on the page as one
short line (`.gs-notice--warn`, or the Actions status area); only its details
move behind (i). Examples: the Firmware Update warning ("delta .seds matching
the installed base only; flashing resets the board"), the HITL retraction
note from the station, "Disconnected from Ground Station" on Network Topology.
Why a control is disabled is a short `.gs-disabled-reason` beside it.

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
