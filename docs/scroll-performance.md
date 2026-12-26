# Scrolling on phones

A scroll in a web view runs on the browser's compositor, beside the page's
main thread, unless a **blocking** touch or wheel listener covers the place
the finger lands. Then every scroll waits until the main thread has run that
listener. In the iOS and Android apps the main thread also renders live
telemetry, and a Dioxus event is a synchronous round trip to Rust, so a
blocked scroll starts late and stutters.

## What held scrolling (measured December 2026)

Measured on the offline demo (`/preview`, live synthetic data) at 390 × 844
with touch, Chrome DevTools' listener list (`DOMDebugger.getEventListeners`):

| Where | Before | After |
| --- | --- | --- |
| `#main` (the Dioxus root), every page | `touchstart` blocking | `touchstart` passive |
| `document`, once the layout editor had been opened | `touchmove` blocking, for the rest of the session | none (on the editor element only, while it is open) |

1. **Dioxus root listener.** Dioxus listens for each handled event type on
   its root element with no options. ABORT in the header, Actions buttons
   and toasts handle `touchstart`, so the root had a blocking `touchstart`
   listener on every page and every scroll start waited for the main
   thread. None of those handlers prevents the default, so
   `static/passive_root_touch.js` (in the document head, before the app
   adds listeners: `index.html` for the web, the custom head for the
   native shells) makes the root's `touchstart`, `touchmove` and `wheel`
   listeners passive. The handlers run exactly as before.
2. **Layout editor drag.** The drag's `touchmove` listener (which must block,
   to hold the page while a row is dragged) was on the document and stayed
   after the editor closed, so every later scroll anywhere waited for the
   main thread on every move. It is now on the editor element and goes with
   it. It is attached when that element is mounted, so an editor that
   appears late still holds the page during a drag.

Main-thread work during a scroll, same pages, 4 × CPU slowdown, 3 s idle vs
3 s of touch scrolling: frames stayed at 16.7 ms (p95 16.8 ms, none over
50 ms) on Dashboard, Data, System overview, Connection Status and Firmware;
script time per 3 s was 98–386 ms idle and 151–529 ms while scrolling (the
Data page's live charts are the largest share). With the two changes the
same run gave 81–355 ms idle and 120–466 ms scrolling, frames unchanged; the
listeners above are the real difference. Nothing re-lays out the page
on scroll: layout counts stay alike (about one per 100 ms either way). The
app has no `backdrop-filter` on scrolling surfaces (the version overlay's
blur sits behind an opaque background), no `background-attachment: fixed`
and no scroll listeners that write styles. Scrolling containers already set
`overscroll-behavior: contain` (Settings, overlays, workspace panes) and
`-webkit-overflow-scrolling: touch` (iOS 12 and older; later iOS always
scrolls with momentum).

Headless Chrome delivers DevTools touch input synchronously, so the delay a
blocking listener adds cannot be timed there; the listener state above is
what decides it. The feel on a phone needs a device.

## Rules

- No `ontouchstart`, `ontouchmove` or `onwheel` handler prevents the
  default; a control that must hold the page uses CSS `touch-action` or a
  listener on its own element.
- No blocking `touchstart`, `touchmove` or `wheel` listener on `document` or
  `window`.

`tests/test_passive_scrolling.py` checks both, and that the passive script
is in both heads.
