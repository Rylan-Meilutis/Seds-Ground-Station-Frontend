# Map tile pre-cache

The map's imagery comes from the station as tiles. The app caches the
station's tiles on the device in the background after it starts, and the map
always takes a tile from that cache first, whether or not the station is
reachable: the map paints at once, the station serves each tile once instead
of on every view, and the map keeps working when the station can no longer be
reached. The background job runs once per station and area: later starts with
the same station, pad and radius do nothing.

The code is in `static/ground_map/05_prefetch.js` (`schedulePrecache` and the
functions after it); the Map Tile Prefetch switch in Settings turns it off.

## What it caches

The job has two phases.

**1. The opening view.** The tiles the map shows when it opens, and one zoom
level either side, around:

1. the view the map was left at (saved per device);
2. the station's default view (`/api/map_config` centre and zoom), once the
   map has been set up in this page load;
3. the last known pad/rocket position (kept when telemetry goes stale);
4. the operator's last known position.

Each is a viewport around the point (the map's size, or the window's while
the map is hidden, enlarged so a rotated map is covered). The opening zoom
comes first for every point, then one level in, then one level out. Once the
map has been on screen in this page load this phase is skipped: the map loads,
and caches, what it shows.

**2. The area.** Everything within the User Prefetch Radius of the operator
and the Rocket Prefetch Radius of the pad/rocket (last known positions), at
every zoom from the station's lowest to its highest, with the same 5-tile
margin as **Prefetch Map Tiles**. These are the tiles that button downloads.
Coarse zooms come first, so an interrupted run still leaves the whole area
usable at low zoom.

With no position yet (first launch, no fix, no telemetry) it waits for one.

## Limits

| Limit | Opening view | Area |
| --- | --- | --- |
| Tiles | 240, and no more than 24 MB at the running tile-size estimate | the whole radius; not started when its estimate exceeds the Cache Storage Limit (shown as "budget low" until the next start) |
| Time | 60 s of active caching, not counting pauses | none; it continues on the next start if interrupted |
| Pace | 2 tiles at a time, then a 250 ms gap and an idle moment of the page (at most about 8 tiles a second) | the same |
| Start | after the map's startup delay (2.5 s phones, 12 s web, 20 s desktop) | right after the opening view |

At the default radius (1 mile) and a station with zooms 5 to 12, the area is
about 1,150 tiles per position, a few minutes of background caching. Tiles
already in the cache (and less than 7 days old) are skipped without a request.

There are no zero-delay timer loops: with the map off screen, cache calls do
not yield through timers, and between batches the job waits a real gap.

## Cache first, refreshed in the background

- The map asks the cache before the station, always: also while the station
  is up and in the first seconds after the map starts. Only a tile that is not
  cached is fetched from the station, then shown and cached (stamped with its
  fetch time, `x-gs26-cached-at`).
- The native tile handler does the same with its disk copy, and tells the page
  how old that copy is (`x-gs26-cached-at`).
- A tile the station made up from a coarser one (`x-gs26-tile-source:
  fallback:<z>`: it has no tile there yet, for example while a map download
  runs) is shown but never kept, in memory, the browser store or the native
  disk cache, so the real tile is fetched once the station has it. Earlier
  builds kept them (a blurry, olive 3D ground whose roofs disappeared into it
  long after the download finished); their stores (`gs26-tiles-v1:`/`v2:` and
  the native cache's per-station folders straight under its root) are
  dropped once, and tiles are fetched again.
- Tiles are kept fresh by the pre-cache, not by the map waiting on the
  network: when it goes over the area (on the first start, a changed plan, or
  once its 7-day record expires) a cached tile older than 7 days is fetched
  again, paced like the rest, while the station is connected and the page is
  visible; newer ones are skipped without a request. A refresh asks the native
  handler to skip its disk copy (`?refresh=1`). The map keeps showing the old
  copy until the new one is cached. With the station away an old tile is kept.

## When it runs and when it does not

- It runs only while the page is visible. While the page is hidden (tab in the
  background, app in the background, window minimized; see
  [hidden-page.md](hidden-page.md)) it waits without timers and resumes when
  the page shows.
- It runs only while the station is connected. The app reports the station
  link (`setGroundMapStationLink`, from the dashboard's WebSocket state); while
  it is down the job waits without timers and resumes on reconnect. If every
  request of three batches in a row fails while the link still reports up, the
  job waits 30 s (or until a reconnect) before trying again; those tiles are
  retried, not counted.
- It does not start when the browser reports data saver or a 2G connection,
  or when the app sets `window.__gs26_power_saver`; it tries again on the next
  page load. With the battery at 20 % or less and not charging (where the
  browser reports the battery: Chrome, Android, Windows) it waits, without
  timers, until the battery starts charging or its level changes.
- While the map tab is open (2D or 3D) the area phase waits, without timers,
  and continues where it was when the operator leaves the map. The map loads
  and caches what it shows, and the tracking prefetch caches around the
  viewer, so the open map keeps its frames and the station's bandwidth: caching
  alongside it cost the 3D map about ten times its style recalculations. The
  job knows the tab is open from the tab itself (`setGroundMapRuntimeActive`),
  without reading the page's layout. So an area run finishes while the operator
  is on other pages; one who stays on the map has what it showed cached.
- When a phase finishes it is remembered for 7 days, per tile source, in local
  storage: `gs26_map_precache_v1:<source>` for the opening view and
  `gs26_map_area_v1:<source>` for the area (its last 4 finished plans). A plan
  is the station tiles URL and station address, the highest zoom, the radii
  and the tile of each position (for the area, 2 zoom levels below the
  highest, so GPS jitter and walking around the pad do not plan it again). A
  new station, a moved pad or operator, a changed radius or a different saved
  view plans again. If most requests failed (tiles the station does not have
  are not failures) it is not remembered and the area starts over next time.
- An interrupted area run (app closed, page hidden, station lost) saves where
  it was, at most every 15 s and whenever it pauses, and continues there on the
  next start.
- Clearing the map caches forgets all of this. A finished **Prefetch Map
  Tiles** download also counts as the area being cached.
- A local station (demo, replay bundle) serves its own tiles; nothing is
  cached.

## Where tiles are kept

| Platform | Cache | Survives a restart |
| --- | --- | --- |
| Web | the app's own store in IndexedDB (`gs26-tile-store`, one entry per tile under `gs26-tiles-v3:<source>`), least recently used first out within the **Maximum local storage** setting (500 MiB by default), persistent storage requested | yes, until the browser evicts it or site data is cleared. The page itself comes from the station, so the cache serves an open page that lost the station, not a reload while it is away. IndexedDB works on a station opened over plain HTTP too (the Cache API needs HTTPS), so the tile cache and the pre-cache work there. |
| Android | the app's tile handler (`https://gs26.local/tiles/...`) keeps tiles in the app's cache directory; the WebView's Cache API keeps a second copy | yes, until Android clears the app cache for space |
| iOS, macOS | the app's tile handler (`gs26://`) keeps tiles in `Library/Caches/gs26/tile-cache`; the WebView's Cache API, where it has one, keeps a copy | yes, until the OS clears caches for space |
| Windows | the tile handler's `%LOCALAPPDATA%\gs26\tile-cache`, and the WebView2 Cache API | yes |
| Linux (Pi) | the tile handler's `~/.cache/gs26/tile-cache` (`$XDG_CACHE_HOME`), and the WebKit Cache API where available | yes |

Earlier builds kept the native tiles in the temporary directory, which many
systems empty on reboot; clearing the map caches removes that folder too.
The native handler answers from its disk cache before contacting the station
(unless the pre-cache asks for a refresh), and keeps tiles per station address. Where the WebView has no Cache API the
job still requests each tile, so the native handler stores it.

When the station is unreachable the map takes tiles from the cache the same
way (cache first), and a tile request that fails still falls back to the
cache.

The app caches tiles itself and never relies on HTTP caching: whatever headers
the station sends (none, `no-store`, a short `max-age`), a tile the app has
kept is not asked for again, and every platform also keeps the tiles of this
session in memory first (least recently used out at 8 MiB), an iOS WebView
without a persistent store too. The station needs no cache headers.

## Related tile work

- **Prefetch Map Tiles** (Settings) starts the whole-radius download at once,
  faster (no gaps between tiles), and changing a radius starts it again.
  Opening the dashboard or Settings does not; the automatic area phase covers
  that. It waits while the page is hidden.
- **Tracking prefetch** caches around the operator's position while the map is
  on screen (at most 800 tiles per plan). It does not run while the map is off
  screen.
- The watch companion's map tiles are separate (`docs/watch-companion.md`).

## Measuring

`scripts/run-perf-smoke.sh --scenarios dashboard-precache,data-charts-precache,layout-editor-precache,map-3d-precache`
measures the timer callbacks and main-thread time of a page with the
pre-cache on while the page is idle and while it is hidden, and of the 3D map
opened while the area was being cached (it should cost what `map-3d` does).
`--cpu-throttle 4` slows the page roughly to a CI runner or a phone. Tile
work asks whether the map shows before each yield; the map's size comes from a
ResizeObserver, so asking never forces the page to recalculate its styles
(with the 3D view open that was a style pass per tile while its imagery loaded).

## Static pictures from the cache

The Simulator's landing-area map is a picture, not a map: it asks
`GS26.cachedTileDataUrls([[z, x, y], …])` (`static/ground_map/18_cached_tiles.js`)
for at most 36 tiles and gets each as a data URL from the memory or
persistent tile cache, or `null` when it is not cached. It never fetches a
tile. With none cached (a device that never showed the area, the tile cache
off, a native store the page cannot read) the picture draws the Map's
no-tiles base under its overlays: the themed grid and a scale bar.


## Switching map views

Both views request station imagery through the same source-scoped byte store. The 3D renderer also retains a small encoded-image LRU. DEM heightmaps use a separate versioned terrain cache with their own keys. A 2D/3D toggle keeps both rendering surfaces and the MapLibre style. Leaving the Map tab releases the graphics contexts and textures.

With tile prefetch enabled, a settled visible viewport can warm up to nine neighbouring imagery tiles at each of two levels. Two shared reads can run at once. A camera change replaces the queued area and the optional warmer yields when the page is hidden. The request sends the usual imagery tile address.
In heading-up mode, both the flat and 3D map follow the viewer’s device compass. Small changes leave the camera steady. Larger turns ease around north on the shorter arc; panning or leaving heading-up restores manual control.

The static preview and interactive map keep overlay captions inside the map when their anchor is visible. Floating view and zoom controls leave room for the caption. Long captions wrap. An anchor beyond the viewport retains its projected position. Label placement uses local screen dimensions.

In **Map → Layers**, Landing area controls the supplied polygon and Landing spot controls the supplied point. Either remains visible when the other or its path is hidden. The previews share the path, area and spot choices and have their own distance-label switch. Map keeps its regular captions. A signed-in user's choices are saved on this device, with existing device choices as the defaults. A previously hidden landing area starts with its spot hidden too.
