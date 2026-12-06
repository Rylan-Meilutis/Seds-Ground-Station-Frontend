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
