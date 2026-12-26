# Swipe from the edge to go back

In the iOS and Android apps, a swipe from the left edge of the screen goes
back, like the system Back (Android's back button or gesture, a browser's
Back): it closes Settings one level at a time, closes the account page, and
leaves the version and connection pages the way their Back button does. At
the first page of the dashboard there is nothing to go back to and the swipe
does nothing.

A swipe counts when it:

- starts within 20 px of the left edge,
- travels at least 60 px to the right,
- is mostly sideways (at least twice as far sideways as up or down), and
- takes under 0.9 s.

A vertical or leftward move cancels it at once, so scrolling is never held
up; the listeners are passive and never block a scroll. Touches on maps,
canvases (charts and 3D views), sliders, graphs that pan (every zoomable
graph), the layout editor's drag rows, anything else marked
`data-edge-swipe="off"`, and a sideways list that is scrolled away from its
start are left to those controls. While the finger
moves a small ‹ follows it in from the edge.

On Android the system back already goes back in the app (the shell's
`onKeyDown`: `canGoBack` → `goBack`); with gesture navigation the system's
own edge swipe takes the touch first and this one stands down
(`touchcancel`). Desktop apps and browsers have no edge swipe.

The gesture only navigates; it never sends a command. Code:
`assets/browser/edge_swipe.js` (installed once per document by `App` on iOS
and Android), tests: `tests/edge-swipe.test.cjs`.
