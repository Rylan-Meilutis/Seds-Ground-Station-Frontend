# Map tile pre-cache

The map's imagery comes from the station as tiles. So that the map paints at
once (and offline) the first time the operator opens it, the app caches the
tiles of that first view in the background beforehand. The job is short and
bounded; once the map is on screen, the map's own tile loading takes over.

The code is in `static/ground_map/05_prefetch.js` (`schedulePrecache` and the
functions after it); the Map Tile Prefetch switch in Settings turns it off.

## What it caches

The tiles the map shows when it opens, and one zoom level either side:

1. the view the map was left at (saved per device);
2. the station's default view (`/api/map_config` centre and zoom), once the
   map has been set up in this page load;
3. the last known pad/rocket position (kept when telemetry goes stale);
4. the operator's last known position.

With none of these yet (first launch, no fix) it waits for one.

Each is a viewport around the point (the map's size, or the window's while
the map is hidden, enlarged so a rotated map is covered). The opening zoom
comes first for every point, then one level in, then one level out.

## Limits

| Limit | Value |
| --- | --- |
| Tiles | 240, and no more than 24 MB at the running tile-size estimate |
| Time | 60 s of active caching, not counting pauses |
| Pace | 2 tiles at a time, then a 250 ms gap and an idle moment of the page (at most about 8 tiles a second) |
| Start | after the map's startup delay (2.5 s phones, 12 s web, 20 s desktop) |

There are no zero-delay timer loops: with the map off screen, cache calls do
not yield through timers, and between batches the job waits a real gap.

## When it runs and when it does not

- It runs only while the page is visible and the map is not. While the page is
  hidden (tab in the background, app in the background, window minimized; see
  [hidden-page.md](hidden-page.md)) it waits without timers and resumes when
  the page shows.
- When the map comes on screen it stops: the map loads, and caches, what it
  shows.
- It does not start when the browser reports data saver or a 2G connection,
  when the battery is at 20 % or less and not charging, or when the app sets
  `window.__gs26_power_saver`. It tries again on the next page load.
- When it finishes (or reaches its time limit) it remembers that for this
  tile source and plan (station tiles URL, zoom range and the tile of each
  point at the opening zoom) for 7 days, in local storage
  (`gs26_map_precache_v1:<source>`). Later page loads with the same station
  and view do nothing, without re-checking the cache. A new station, a moved
  pad or a different saved view plans again. If most requests failed (station
  unreachable) it is not remembered. Clearing the map caches forgets it.
- A local station (demo, replay bundle) serves its own tiles; nothing is
  cached.

## Related tile work

- **Prefetch Map Tiles** (Settings) still caches the whole configured radius around
  the operator and the rocket at every zoom (User and Rocket Prefetch Radius). The
  operator starts it, and changing a radius starts it again; opening the
  dashboard or Settings no longer does. It is paced the same way and waits
  while the page is hidden.
- **Tracking prefetch** caches around the operator's position while the map is
  on screen (at most 800 tiles per plan). It does not run while the map is off
  screen.
- The watch companion's map tiles are separate (`docs/watch-companion.md`).

## Measuring

`scripts/run-perf-smoke.sh --scenarios dashboard-precache,data-charts-precache,layout-editor-precache`
measures the timer callbacks and main-thread time of a page with the
pre-cache on while the page is idle and while it is hidden.
