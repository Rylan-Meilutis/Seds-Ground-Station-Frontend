function buildTrackingPrefetchPlan() {
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) {
        return {key: "", coords: [], breakdown: {userTiles: 0, rocketTiles: 0, combinedTiles: 0}};
    }

    const userLat = Array.isArray(prefetchUserLatLng) ? Number(prefetchUserLatLng[0]) : NaN;
    const userLon = Array.isArray(prefetchUserLatLng) ? Number(prefetchUserLatLng[1]) : NaN;
    const hasUser = isUsableUserLatLng(userLat, userLon);
    if (!hasUser) {
        return {key: "", coords: [], breakdown: {userTiles: 0, rocketTiles: 0, combinedTiles: 0}};
    }

    const maxNativeZoom = effectivePrefetchMaxNativeZoom(tilesUrl);
    const focusZoom = groundMap && typeof groundMap.getZoom === "function" ? groundMap.getZoom() : (lastMapView && Number.isFinite(lastMapView.zoom) ? lastMapView.zoom : maxNativeZoom);
    const zooms = trackingZoomLevels(maxNativeZoom, focusZoom);
    const focusZoomInt = Math.max(effectiveMinZoom(), Math.min(maxNativeZoom, Math.floor(focusZoom)));
    const userFocusTile = latLonToTileXY(userLat, userLon, focusZoomInt);
    const container = groundMap && typeof groundMap.getContainer === "function" ? groundMap.getContainer() : null;
    const key = ["tracking-user", tilesUrl, String(maxNativeZoom), Number.isFinite(focusZoom) ? Math.floor(focusZoom).toString() : "", userFocusTile.x, userFocusTile.y, container ? Math.round(container.clientWidth || 0) : "", container ? Math.round(container.clientHeight || 0) : "",].join("|");

    const coords = [];
    const seen = new Set();
    const maxTiles = TRACKING_PREFETCH_MAX_TILES;
    const viewportZooms = trackingZoomLevels(maxNativeZoom, focusZoom);
    for (const zoom of viewportZooms) {
        appendUniqueCoords(
            coords,
            seen,
            tileCoordsForViewportAround(
                userLat,
                userLon,
                zoom,
                TRACKING_PREFETCH_VIEWPORT_BUFFER_TILES,
            ),
            maxTiles,
        );
    }
    for (const zoom of zooms) {
        appendUniqueCoords(coords, seen, tileCoordsAroundTileRadius(userLat, userLon, zoom, TRACKING_PREFETCH_TILE_RADIUS), maxTiles);
    }

    return {
        key, coords, breakdown: {
            userTiles: coords.length, rocketTiles: 0, combinedTiles: coords.length,
        },
    };
}

function buildHighResPrefetchPlan() {
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) {
        return {key: "", coords: [], breakdown: {userTiles: 0, rocketTiles: 0, combinedTiles: 0}};
    }

    const nativeDesktop = isDesktopNativeMapRuntime();
    const maxNativeZoom = effectivePrefetchMaxNativeZoom(tilesUrl);
    const mapZoom = groundMap && typeof groundMap.getZoom === "function" ? groundMap.getZoom() : (lastMapView && Number.isFinite(lastMapView.zoom) ? lastMapView.zoom : NaN);
    const zooms = prefetchZoomLevels(maxNativeZoom, mapZoom);
    const coords = [];
    const seen = new Set();
    const userCoords = [];
    const userSeen = new Set();
    const rocketCoords = [];
    const rocketSeen = new Set();
    const userLat = Array.isArray(prefetchUserLatLng) ? prefetchUserLatLng[0] : NaN;
    const userLon = Array.isArray(prefetchUserLatLng) ? prefetchUserLatLng[1] : NaN;
    const rocketLat = Array.isArray(prefetchRocketLatLng) ? prefetchRocketLatLng[0] : NaN;
    const rocketLon = Array.isArray(prefetchRocketLatLng) ? prefetchRocketLatLng[1] : NaN;
    const hasUser = isUsableUserLatLng(userLat, userLon);
    const hasRocket = isUsableLatLng(rocketLat, rocketLon);
    const userRadiusM = configuredPrefetchRadiusM("user");
    const rocketRadiusM = configuredPrefetchRadiusM("rocket");
    if (!hasUser && !hasRocket) {
        return {key: "", coords: [], breakdown: {userTiles: 0, rocketTiles: 0, combinedTiles: 0}};
    }
    const userTile = hasUser ? latLonToTileXY(userLat, userLon, maxNativeZoom) : null;
    const rocketTile = hasRocket ? latLonToTileXY(rocketLat, rocketLon, maxNativeZoom) : null;
    const key = [tilesUrl, String(maxNativeZoom || ""), userTile ? `${userTile.x}:${userTile.y}` : "", rocketTile ? `${rocketTile.x}:${rocketTile.y}` : "", userRadiusM.toFixed(0), rocketRadiusM.toFixed(0),].join("|");

    if (nativeDesktop) {
        const segments = [];
        let userTiles = 0;
        let rocketTiles = 0;
        let combinedTiles = 0;
        const combinedSeen = new Set();
        const countCombinedRange = (range) => {
            if (!range) return 0;
            let added = 0;
            for (let x = range.xMin; x <= range.xMax; x++) {
                for (let y = range.yMin; y <= range.yMax; y++) {
                    const id = `${range.z}/${x}/${y}`;
                    if (combinedSeen.has(id)) continue;
                    combinedSeen.add(id);
                    added += 1;
                }
            }
            return added;
        };
        for (const zoom of zooms) {
            if (hasUser) {
                const range = tileRangeForRadius(userLat, userLon, zoom, userRadiusM);
                if (range) {
                    segments.push({kind: "user", range});
                    userTiles += tileCountForRange(range);
                    combinedTiles += countCombinedRange(range);
                }
            }
            if (hasRocket) {
                const range = tileRangeForRadius(rocketLat, rocketLon, zoom, rocketRadiusM);
                if (range) {
                    segments.push({kind: "rocket", range});
                    rocketTiles += tileCountForRange(range);
                    combinedTiles += countCombinedRange(range);
                }
            }
        }
        return {
            key,
            coords: [],
            totalTiles: combinedTiles,
            segments,
            breakdown: {userTiles, rocketTiles, combinedTiles},
        };
    }

    for (const zoom of zooms) {
        if (hasUser) {
            const aroundUser = tileCoordsAround(userLat, userLon, zoom, userRadiusM);
            appendUniqueCoords(userCoords, userSeen, aroundUser);
            appendUniqueCoords(coords, seen, aroundUser);
        }

        if (hasRocket) {
            const aroundRocket = tileCoordsAround(rocketLat, rocketLon, zoom, rocketRadiusM);
            appendUniqueCoords(rocketCoords, rocketSeen, aroundRocket);
            appendUniqueCoords(coords, seen, aroundRocket);
        }
    }

    return {
        key, coords, breakdown: {
            userTiles: userCoords.length, rocketTiles: rocketCoords.length, combinedTiles: coords.length,
        },
    };
}

async function runHighResTilePrefetch(runId, key) {
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) return;

    const plan = buildHighResPrefetchPlan();
    const estimate = setTilePrefetchEstimate(plan);
    if (estimate.tooLarge) {
        setTilePrefetchState({
            key,
            state: "budget-low",
            pending: 0,
            completed: 0,
            failed: 0,
            estimatedBytes: estimate.estimatedBytes,
            budgetBytes: estimate.budgetBytes,
        });
        return;
    }
    if (!plan.coords.length) {
        setTilePrefetchState({
            key, state: "ready", pending: 0, completed: 0, failed: 0, lastCompletedAt: Date.now(),
        });
        return;
    }

    const cacheName = tileCacheName(tilesUrl);
    let nextIndex = 0;
    let completed = 0;
    let failed = 0;
    const total = plan.coords.length;
    let lastStateUpdateAt = 0;

    setTilePrefetchState({
        key, state: "warming", pending: total, completed: 0, failed: 0, lastStartedAt: Date.now(),
    });

    const publishProgress = (force = false) => {
        if (runId !== tilePrefetchRunId) return;
        const now = Date.now();
        if (!force && completed < total && now - lastStateUpdateAt < HIGH_RES_PREFETCH_STATE_UPDATE_INTERVAL_MS) {
            return;
        }
        lastStateUpdateAt = now;
        setTilePrefetchState({
            key,
            state: completed >= total ? "ready" : "warming",
            pending: Math.max(0, total - completed),
            completed,
            failed,
            lastCompletedAt: completed >= total ? now : tilePrefetchState.lastCompletedAt,
        });
    };

    const processNativeDesktopSegments = async () => {
        const seen = new Set();
        for (const segment of Array.isArray(plan.segments) ? plan.segments : []) {
            const range = segment && segment.range;
            if (!range) continue;
            for (let x = range.xMin; x <= range.xMax; x++) {
                for (let y = range.yMin; y <= range.yMax; y++) {
                    await waitForVisiblePage();
                    if (runId !== tilePrefetchRunId || effectivePrefetchTilesUrl() !== tilesUrl) return;
                    const id = `${range.z}/${x}/${y}`;
                    if (seen.has(id)) continue;
                    seen.add(id);
                    const url = resolvePrefetchTileUrl(tilesUrl, range.z, x, y);
                    if (!url || isKnownMissingTile(cacheName, url)) {
                        completed += 1;
                        publishProgress();
                        continue;
                    }
                    try {
                        await prefetchTileToPersistentCache(cacheName, url);
                    } catch (e) {
                        failed += 1;
                    } finally {
                        completed += 1;
                        publishProgress();
                        await yieldBrowserTileWork();
                    }
                }
            }
        }
    };

    if (isDesktopNativeMapRuntime() && Array.isArray(plan.segments)) {
        await processNativeDesktopSegments();
        if (runId === tilePrefetchRunId) {
            publishProgress(true);
        }
        return {completed, failed, total};
    }

    const worker = async () => {
        while (true) {
            await waitForVisiblePage();
            if (runId !== tilePrefetchRunId || effectivePrefetchTilesUrl() !== tilesUrl) return;
            const index = nextIndex++;
            if (index >= total) return;
            const coord = plan.coords[index];
            const url = resolvePrefetchTileUrl(tilesUrl, coord.z, coord.x, coord.y);
            if (!url || isKnownMissingTile(cacheName, url)) {
                completed += 1;
                publishProgress();
                continue;
            }
            try {
                await prefetchTileToPersistentCache(cacheName, url);
            } catch (e) {
                failed += 1;
            } finally {
                completed += 1;
                publishProgress();
                await yieldBrowserTileWork();
            }
        }
    };

    const concurrency = Math.max(1, Math.min(highResPrefetchConcurrencyLimit(), total));
    await Promise.allSettled(Array.from({length: concurrency}, () => worker()));

    if (runId === tilePrefetchRunId) {
        publishProgress(true);
    }
    return {completed, failed, total};
}

async function runTrackingTilePrefetch(runId, plan) {
    if (tileTrackingPrefetchActive) return;
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl || !plan || !plan.coords.length) return;

    tileTrackingPrefetchActive = true;
    const cacheName = tileCacheName(tilesUrl);
    let nextIndex = 0;
    const total = plan.coords.length;

    const worker = async () => {
        while (true) {
            if (runId !== tileTrackingPrefetchRunId || effectivePrefetchTilesUrl() !== tilesUrl) return;
            if (!isGroundMapVisibleForPrefetch()) return;
            const index = nextIndex++;
            if (index >= total) return;
            const coord = plan.coords[index];
            const url = resolvePrefetchTileUrl(tilesUrl, coord.z, coord.x, coord.y);
            if (!url || isKnownMissingTile(cacheName, url)) continue;
            try {
                await prefetchTileToPersistentCache(cacheName, url);
            } catch (e) {
            }
            await yieldBrowserTileWork();
        }
    };

    try {
        const concurrency = Math.max(1, Math.min(trackingPrefetchConcurrencyLimit(), total));
        await Promise.allSettled(Array.from({length: concurrency}, () => worker()));
    } finally {
        tileTrackingPrefetchActive = false;
    }
}

function ensureTrackingTilePrefetchLoop() {
    return;
}

function scheduleTrackingTilePrefetch(options = {}) {
    const force = options.force === true;
    const tilesUrl = effectivePrefetchTilesUrl();
    // Around the user while the 2D map is on screen; off screen the pre-cache
    // covers the area. The visibility check reads the map's size (a style
    // recalculation on every marker update), so it comes after the cheap
    // checks, and never while the 2D map is not running (the 3D view covers
    // it, or the map tab is closed).
    if (!shouldRunBrowserMapPrefetch() || !tilesUrl || !mapPrefetchEnabled() || !tileFetchAllowedForUrl(tilesUrl)
        || !tilePrefetchSupported() || !mapRuntimeActive || !isGroundMapVisibleForPrefetch()) {
        stopTrackingTilePrefetch();
        refreshTilePrefetchEstimate();
        return;
    }
    const plan = buildTrackingPrefetchPlan();
    if (!plan.key || !plan.coords.length) {
        stopTrackingTilePrefetch();
        refreshTilePrefetchEstimate();
        return;
    }

    ensureTrackingTilePrefetchLoop();
    if (force && currentTrackingPrefetchKey === plan.key && (tileTrackingPrefetchActive || tileTrackingPrefetchTimer)) {
        return;
    }
    if (!force && currentTrackingPrefetchKey === plan.key) {
        return;
    }
    currentTrackingPrefetchKey = plan.key;

    if (tileTrackingPrefetchTimer) {
        cancelIdleDelay(tileTrackingPrefetchTimer);
    }
    const runId = ++tileTrackingPrefetchRunId;
    tileTrackingPrefetchTimer = idleDelay(safeMapCallback("tracking tile prefetch timer", async () => {
        tileTrackingPrefetchTimer = null;
        await runTrackingTilePrefetch(runId, plan);
    }), trackingPrefetchDelayMs());
}

function scheduleTileCacheSweep(tilesUrl) {
    if (!tileCacheEnabled() || !tileCacheSupported()) return;
    if (tileCacheSweepTimer) clearTimeout(tileCacheSweepTimer);
    tileCacheSweepTimer = setTimeout(safeMapCallback("tile cache sweep timer", async () => {
        try {
            const active = tileCacheName(tilesUrl);
            const storage = tileStorage();
            const keys = await storage.keys();
            await Promise.all(keys
                .filter((key) => isGroundMapTileCacheName(key) && key !== active)
                .map((key) => storage.delete(key)));
        } catch (e) {
            if (mapDebugLoggingEnabled()) console.warn("[GS26 map] cache sweep failed", e);
        }
    }), CACHE_SWEEP_DELAY_MS);
}

function scheduleHighResTilePrefetch(options = {}) {
    const force = options && options.force === true;
    if (!force) {
        // Automatic: the paced pre-cache (opening view, then the whole radius).
        schedulePrecache();
        return;
    }
    cancelPrecache();
    if (!shouldRunBrowserMapPrefetch()) {
        currentPrefetchKey = "";
        if (tilePrefetchTimer) cancelIdleDelay(tilePrefetchTimer);
        tilePrefetchTimer = null;
        stopTrackingTilePrefetch();
        refreshTilePrefetchEstimate();
        setTilePrefetchState({
            key: "",
            state: "idle",
            detail: "",
            pending: 0,
            completed: 0,
            failed: 0,
        });
        return;
    }
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) return;
    if (!force && !mapPrefetchEnabled()) {
        currentPrefetchKey = "";
        if (tilePrefetchTimer) cancelIdleDelay(tilePrefetchTimer);
        tilePrefetchTimer = null;
        stopTrackingTilePrefetch();
        refreshTilePrefetchEstimate();
        setTilePrefetchState({
            key: "", state: "disabled", detail: "Map prefetch is disabled.", pending: 0, completed: 0, failed: 0,
        });
        return;
    }
    if (!tileCacheEnabled() || !tileFetchAllowedForUrl(tilesUrl) || !tilePrefetchSupported()) {
        const context = publishTilePrefetchContextState();
        currentPrefetchKey = "";
        stopTrackingTilePrefetch();
        refreshTilePrefetchEstimate();
        setTilePrefetchState({
            key: "",
            state: context.summaryStatus === "ready" ? "idle" : context.summaryStatus,
            detail: context.summaryStatus === "ready" ? "" : context.summaryMessage,
            pending: 0,
            completed: 0,
            failed: 0,
        });
        return;
    }
    const plan = buildHighResPrefetchPlan();
    const estimate = setTilePrefetchEstimate(plan);
    if (estimate.tooLarge) {
        currentPrefetchKey = "";
        if (tilePrefetchTimer) cancelIdleDelay(tilePrefetchTimer);
        tilePrefetchTimer = null;
        setTilePrefetchState({
            key: plan.key || "",
            state: "budget-low",
            pending: 0,
            completed: 0,
            failed: 0,
            estimatedBytes: estimate.estimatedBytes,
            budgetBytes: estimate.budgetBytes,
        });
        return;
    }
    const key = plan.key;
    if (!key) {
        const context = publishTilePrefetchContextState();
        refreshTilePrefetchEstimate();
        currentPrefetchKey = "";
        if (tilePrefetchTimer) cancelIdleDelay(tilePrefetchTimer);
        tilePrefetchTimer = null;
        setTilePrefetchState({
            key: "",
            state: context.summaryStatus === "ready" ? "idle" : context.summaryStatus,
            detail: context.summaryMessage,
            pending: 0,
            completed: 0,
            failed: 0,
        });
        return;
    }
    if (!force && currentPrefetchKey === key) return;
    currentPrefetchKey = key;

    if (tilePrefetchTimer) cancelIdleDelay(tilePrefetchTimer);
    const runId = ++tilePrefetchRunId;
    const pendingTiles = Number.isFinite(plan.totalTiles) ? Math.max(0, Math.floor(plan.totalTiles)) : plan.coords.length;
    setTilePrefetchState({
        key, state: "queued", pending: pendingTiles, completed: 0, failed: 0,
    });
    const now = Date.now();
    const sinceInitMs = mapInitStartedAtMs > 0 ? Math.max(0, now - mapInitStartedAtMs) : HIGH_RES_PREFETCH_STARTUP_DELAY_MS;
    const startupDelayMs = Math.max(highResPrefetchIdleDelayMs(), HIGH_RES_PREFETCH_STARTUP_DELAY_MS - sinceInitMs);
    const suppressionDelayMs = Math.max(0, prefetchSuppressedUntilMs - now);
    const delayMs = force ? 0 : Math.max(startupDelayMs, suppressionDelayMs);
    const schedulePrefetchDelay = (force || isDesktopNativeMapRuntime()) ? timeoutDelay : idleDelay;
    tilePrefetchTimer = schedulePrefetchDelay(safeMapCallback("high-res tile prefetch timer", async () => {
        tilePrefetchTimer = null;
        if (!force && Date.now() < prefetchSuppressedUntilMs) {
            scheduleHighResTilePrefetch();
            return;
        }
        const result = await runHighResTilePrefetch(runId, key);
        if (runId === tilePrefetchRunId) {
            autoHighResPrefetchCompleted = true;
            // The whole radius is cached: the automatic pre-cache need not
            // download this area again.
            if (result && result.completed >= result.total && result.completed > 0 && result.failed * 2 <= result.completed) {
                const area = precacheAreaAnchors();
                if (area) rememberPrecacheAreaDone(area.key, result.completed - result.failed);
            }
        }
    }), delayMs);
}

function prefetchGroundMapTilesNow() {
    scheduleHighResTilePrefetch({force: true});
}


// ---------------------------------------------------------------------------
// Map tile pre-cache (docs/map-tile-precache.md)
//
// A background job that keeps the station's map tiles cached on this device,
// so the map works when the station can no longer be reached. It has two
// phases:
//
// 1. the opening view: the tiles the map shows when it is first opened (the
//    saved view, the station's default view, the pad/rocket and the user, at
//    the opening zoom and one level either side). Short and bounded; skipped
//    once the map is on screen, since the map then loads what it shows.
// 2. the area: the whole configured radius around the operator and the
//    pad/rocket at every zoom (User/Rocket Prefetch Radius), coarse zooms
//    first, as the Prefetch Map Tiles button downloads it.
//
// Both go a few tiles per batch with real delays between batches, wait while
// the page is hidden or the station is disconnected, and remember per tile
// source and plan that they finished, so later page loads do nothing. An
// interrupted area run resumes where it stopped on the next page load.
// ---------------------------------------------------------------------------
const PRECACHE_MAX_TILES = 240;
const PRECACHE_MAX_BYTES = 24 * 1024 * 1024;
const PRECACHE_MAX_ACTIVE_MS = 60 * 1000;
const PRECACHE_CONCURRENCY = 2;
const PRECACHE_BATCH_GAP_MS = 250;
const PRECACHE_IDLE_TIMEOUT_MS = 1000;
const PRECACHE_REMEMBER_MS = 7 * 24 * 60 * 60 * 1000;
const PRECACHE_STORAGE_PREFIX = "gs26_map_precache_v1:";
const PRECACHE_AREA_STORAGE_PREFIX = "gs26_map_area_v1:";
const PRECACHE_AREA_DONE_KEYS = 4;
// The area plan is keyed by each anchor's tile this many levels below the
// highest zoom: moving within it shifts the area by less than the 5-tile
// buffer every zoom has, so GPS jitter does not plan the area again.
const PRECACHE_AREA_ANCHOR_ZOOM_DELTA = 2;
const PRECACHE_PROGRESS_SAVE_MS = 15 * 1000;
// Batches in a row where every request failed before the station counts as
// unreachable (even while the link reports up), and the wait before trying
// again then.
const PRECACHE_UNREACHABLE_BATCHES = 3;
const PRECACHE_UNREACHABLE_RETRY_MS = 30 * 1000;
const PRECACHE_LOW_BATTERY_LEVEL = 0.2;

let configuredDefaultMapView = null;
let precacheRun = null;
let precacheStartTimer = null;
let precacheBattery = null;
let precacheBatteryRequested = false;
// The map was opened in this page load: it loads (and caches) what it shows,
// so the opening-view phase is not needed again.
let precacheMapOpened = false;
// The map tab is on screen (2D or 3D), from the tab's own mount and unmount
// (setGroundMapRuntimeActive), so no layout has to be read to know it.
let precacheMapTabShowing = false;
let precacheMapTabWaiters = [];
// The last known rocket/pad and user fixes. Telemetry going stale clears the
// live fixes, but the map still shows those places.
let precacheLastRocketLatLng = null;
let precacheLastUserLatLng = null;
// Plans skipped for this page load (data saver) and an area too large for the
// cache budget; both are tried again on the next page load.
let precacheSkippedKeys = new Set();
let precacheStationWaiters = [];

/** The station the app is connected to (tile URLs are the same for every
 *  station in the native apps, which proxy them). */
function precacheStationKey() {
    try {
        return String(window.__gs26_station_key || "").trim();
    } catch (e) {
        return "";
    }
}

/** True only while the app reports the station disconnected. */
function stationLinkDown() {
    try {
        return window.__gs26_station_connected === false;
    } catch (e) {
        return false;
    }
}

/** Resolves when the station is connected again; no timers while it waits. */
function waitForStationLink() {
    if (!stationLinkDown()) return Promise.resolve();
    return new Promise((resolve) => precacheStationWaiters.push(resolve));
}

/** Resolves when the station reconnects or after `ms`, whichever is first. */
function waitForStationLinkOrDelay(ms) {
    return new Promise((resolve) => {
        let done = false;
        const finish = () => {
            if (done) return;
            done = true;
            clearTimeout(timer);
            resolve();
        };
        const timer = setTimeout(finish, ms);
        precacheStationWaiters.push(finish);
    });
}

/** The app reports the station link (connected or not) and which station. */
function setGroundMapStationLink(connected, stationKey) {
    try {
        window.__gs26_station_connected = connected === true;
        if (typeof stationKey === "string") window.__gs26_station_key = stationKey;
    } catch (e) {
    }
    if (connected !== true) return;
    // Tiles that failed while the station was away are not missing.
    for (const [key, entry] of tileMissingCache) {
        if (entry && entry.status === 0) tileMissingCache.delete(key);
    }
    const waiters = precacheStationWaiters;
    precacheStationWaiters = [];
    for (const resolve of waiters) {
        try {
            resolve();
        } catch (e) {
        }
    }
    scheduleHighResTilePrefetch();
}

function precacheOpeningView() {
    const fromView = (view) => view && Number.isFinite(Number(view.lat)) && Number.isFinite(Number(view.lon))
        ? {lat: Number(view.lat), lon: Number(view.lon), zoom: Number(view.zoom)} : null;
    return fromView(lastMapView) || fromView(configuredDefaultMapView);
}

function rememberPrecacheAnchors() {
    if (Array.isArray(prefetchRocketLatLng) && isUsableLatLng(prefetchRocketLatLng[0], prefetchRocketLatLng[1])) {
        precacheLastRocketLatLng = [prefetchRocketLatLng[0], prefetchRocketLatLng[1]];
    }
    if (Array.isArray(prefetchUserLatLng) && isUsableUserLatLng(prefetchUserLatLng[0], prefetchUserLatLng[1])) {
        precacheLastUserLatLng = [prefetchUserLatLng[0], prefetchUserLatLng[1]];
    }
}

/** The opening-view anchors and plan key, without building the tile list. */
function precacheOpeningAnchors() {
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) return null;
    const maxNativeZoom = effectivePrefetchMaxNativeZoom(tilesUrl);
    const minZoom = effectiveMinZoom();
    const clampZoom = (zoom, fallback) => {
        const z = Number.isFinite(Number(zoom)) ? Math.floor(Number(zoom)) : fallback;
        return Math.max(minZoom, Math.min(maxNativeZoom, z));
    };
    const opening = precacheOpeningView();
    const openingZoom = clampZoom(opening ? opening.zoom : NaN, maxNativeZoom);
    const anchors = [];
    const addAnchor = (kind, lat, lon, zoom) => {
        if (!Number.isFinite(Number(lat)) || !Number.isFinite(Number(lon))) return;
        const z = clampZoom(zoom, openingZoom);
        const tile = latLonToTileXY(Number(lat), Number(lon), z);
        const id = `${z}/${tile.x}/${tile.y}`;
        if (anchors.some((anchor) => anchor.id === id)) return;
        anchors.push({kind, lat: Number(lat), lon: Number(lon), zoom: z, id});
    };
    if (configuredDefaultMapView) {
        addAnchor("default", configuredDefaultMapView.lat, configuredDefaultMapView.lon, configuredDefaultMapView.zoom);
    }
    if (opening) addAnchor("opening", opening.lat, opening.lon, openingZoom);
    rememberPrecacheAnchors();
    if (precacheLastRocketLatLng) addAnchor("rocket", precacheLastRocketLatLng[0], precacheLastRocketLatLng[1], openingZoom);
    if (precacheLastUserLatLng) addAnchor("user", precacheLastUserLatLng[0], precacheLastUserLatLng[1], openingZoom);
    if (!anchors.length) return null;
    const key = ["precache", tilesUrl, precacheStationKey(), String(maxNativeZoom), ...anchors.map((anchor) => `${anchor.kind}:${anchor.id}`)].join("|");
    return {key, tilesUrl, anchors, minZoom, maxNativeZoom};
}

function buildPrecachePlan() {
    const empty = {key: "", coords: [], breakdown: {userTiles: 0, rocketTiles: 0, combinedTiles: 0}};
    const opening = precacheOpeningAnchors();
    if (!opening) return empty;
    const {anchors, minZoom, maxNativeZoom} = opening;
    const estimatedTileBytes = Math.max(1024, tilePrefetchEstimatedTileBytes || TILE_PREFETCH_ESTIMATED_TILE_BYTES);
    const maxTiles = Math.max(1, Math.min(PRECACHE_MAX_TILES, Math.floor(PRECACHE_MAX_BYTES / estimatedTileBytes)));
    const coords = [];
    const seen = new Set();
    let userTiles = 0;
    let rocketTiles = 0;
    // The opening zoom for every anchor first, then one level in, then out.
    for (const delta of [0, 1, -1]) {
        for (const anchor of anchors) {
            const zoom = anchor.zoom + delta;
            if (zoom < minZoom || zoom > maxNativeZoom) continue;
            const before = coords.length;
            appendUniqueCoords(coords, seen, tileCoordsForViewportAround(anchor.lat, anchor.lon, zoom, 0), maxTiles);
            if (anchor.kind === "user") userTiles += coords.length - before;
            if (anchor.kind === "rocket") rocketTiles += coords.length - before;
            if (coords.length >= maxTiles) break;
        }
        if (coords.length >= maxTiles) break;
    }
    return {key: opening.key, coords, breakdown: {userTiles, rocketTiles, combinedTiles: coords.length}};
}

/** The area anchors (last known operator and pad/rocket) and plan key. */
function precacheAreaAnchors() {
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) return null;
    rememberPrecacheAnchors();
    const anchors = [];
    if (precacheLastUserLatLng) {
        anchors.push({kind: "user", lat: precacheLastUserLatLng[0], lon: precacheLastUserLatLng[1], radiusM: configuredPrefetchRadiusM("user")});
    }
    if (precacheLastRocketLatLng) {
        anchors.push({kind: "rocket", lat: precacheLastRocketLatLng[0], lon: precacheLastRocketLatLng[1], radiusM: configuredPrefetchRadiusM("rocket")});
    }
    if (!anchors.length) return null;
    const maxNativeZoom = effectivePrefetchMaxNativeZoom(tilesUrl);
    const minZoom = effectiveMinZoom();
    const keyZoom = Math.max(minZoom, maxNativeZoom - PRECACHE_AREA_ANCHOR_ZOOM_DELTA);
    const key = ["area", tilesUrl, precacheStationKey(), String(maxNativeZoom), ...anchors.map((anchor) => {
        const tile = latLonToTileXY(anchor.lat, anchor.lon, keyZoom);
        return `${anchor.kind}:${keyZoom}/${tile.x}/${tile.y}:${anchor.radiusM.toFixed(0)}`;
    })].join("|");
    return {key, tilesUrl, anchors, minZoom, maxNativeZoom};
}

/** The whole radius around each anchor at every zoom, coarse zooms first. */
function buildPrecacheAreaPlan() {
    const empty = {key: "", coords: [], breakdown: {userTiles: 0, rocketTiles: 0, combinedTiles: 0}};
    const area = precacheAreaAnchors();
    if (!area) return empty;
    const {anchors, minZoom, maxNativeZoom} = area;
    // Count first: a radius too large for the cache budget is never listed.
    let tiles = 0;
    for (let zoom = minZoom; zoom <= maxNativeZoom; zoom++) {
        for (const anchor of anchors) {
            const range = tileRangeForRadius(anchor.lat, anchor.lon, zoom, anchor.radiusM);
            if (range) tiles += tileCountForRange(range);
        }
    }
    const estimatedTileBytes = Math.max(1024, tilePrefetchEstimatedTileBytes || TILE_PREFETCH_ESTIMATED_TILE_BYTES);
    const budgetBytes = configuredCacheBudgetBytes();
    if (tiles * estimatedTileBytes > budgetBytes) {
        return {...empty, key: area.key, tooLarge: true, tiles, estimatedBytes: tiles * estimatedTileBytes, budgetBytes};
    }
    const coords = [];
    const seen = new Set();
    let userTiles = 0;
    let rocketTiles = 0;
    for (let zoom = minZoom; zoom <= maxNativeZoom; zoom++) {
        for (const anchor of anchors) {
            const before = coords.length;
            appendUniqueCoords(coords, seen, tileCoordsAround(anchor.lat, anchor.lon, zoom, anchor.radiusM));
            if (anchor.kind === "user") userTiles += coords.length - before;
            if (anchor.kind === "rocket") rocketTiles += coords.length - before;
        }
    }
    return {key: area.key, coords, breakdown: {userTiles, rocketTiles, combinedTiles: coords.length}};
}

function precacheStorageKey(tilesUrl) {
    return PRECACHE_STORAGE_PREFIX + hashTileSourceKey(tilesUrl);
}

function precacheAreaStorageKey(tilesUrl) {
    return PRECACHE_AREA_STORAGE_PREFIX + hashTileSourceKey(tilesUrl);
}

function readStoredJson(key) {
    try {
        const raw = window.localStorage ? window.localStorage.getItem(key) : null;
        return raw ? JSON.parse(raw) : null;
    } catch (e) {
        return null;
    }
}

function writeStoredJson(key, value) {
    try {
        if (window.localStorage) window.localStorage.setItem(key, JSON.stringify(value));
    } catch (e) {
    }
}

function precacheRememberedDone(plan) {
    const stored = readStoredJson(precacheStorageKey(effectivePrefetchTilesUrl()));
    return !!stored && stored.key === plan.key && Number.isFinite(stored.at) && Date.now() - stored.at < PRECACHE_REMEMBER_MS;
}

function rememberPrecacheDone(plan, tiles) {
    writeStoredJson(precacheStorageKey(effectivePrefetchTilesUrl()), {key: plan.key, at: Date.now(), tiles});
}

/** The area record of this tile source: finished plans and an unfinished run. */
function readPrecacheAreaRecord() {
    const stored = readStoredJson(precacheAreaStorageKey(effectivePrefetchTilesUrl()));
    const done = stored && Array.isArray(stored.done)
        ? stored.done.filter((entry) => entry && typeof entry.key === "string" && Number.isFinite(entry.at) && Date.now() - entry.at < PRECACHE_REMEMBER_MS)
        : [];
    const progress = stored && stored.progress && typeof stored.progress.key === "string" ? stored.progress : null;
    return {done, progress};
}

function writePrecacheAreaRecord(record) {
    writeStoredJson(precacheAreaStorageKey(effectivePrefetchTilesUrl()), record);
}

function precacheAreaDone(key) {
    return !!key && readPrecacheAreaRecord().done.some((entry) => entry.key === key);
}

function rememberPrecacheAreaDone(key, tiles) {
    if (!key) return;
    const record = readPrecacheAreaRecord();
    const done = [{key, at: Date.now(), tiles}, ...record.done.filter((entry) => entry.key !== key)].slice(0, PRECACHE_AREA_DONE_KEYS);
    writePrecacheAreaRecord({done, progress: null});
}

function savePrecacheAreaProgress(run) {
    if (!run || run.phase !== "area" || !run.plan || !run.plan.key) return;
    run.lastSavedAt = Date.now();
    const record = readPrecacheAreaRecord();
    writePrecacheAreaRecord({
        done: record.done,
        progress: {key: run.plan.key, index: run.index, attempted: run.attempted, failed: run.failed, at: Date.now()},
    });
}

function forgetPrecacheDone() {
    try {
        if (!window.localStorage) return;
        for (let i = window.localStorage.length - 1; i >= 0; i--) {
            const key = window.localStorage.key(i);
            if (key && (key.startsWith(PRECACHE_STORAGE_PREFIX) || key.startsWith(PRECACHE_AREA_STORAGE_PREFIX))) {
                window.localStorage.removeItem(key);
            }
        }
    } catch (e) {
    }
}

function requestPrecacheBatteryState() {
    if (precacheBatteryRequested) return;
    precacheBatteryRequested = true;
    try {
        if (typeof navigator !== "undefined" && navigator && typeof navigator.getBattery === "function") {
            navigator.getBattery().then((battery) => {
                precacheBattery = battery;
            }).catch(() => {
            });
        }
    } catch (e) {
    }
}

function precacheBatteryLow() {
    return !!precacheBattery && precacheBattery.charging === false && Number(precacheBattery.level) <= PRECACHE_LOW_BATTERY_LEVEL;
}

/** Why the pre-cache should not spend battery or data now, or "". */
function precacheSaverReason() {
    try {
        if (window.__gs26_power_saver === true) return "battery saver is on";
        const connection = typeof navigator !== "undefined" && navigator ? navigator.connection : null;
        if (connection) {
            if (connection.saveData === true) return "data saver is on";
            if (/^(slow-2g|2g)$/i.test(String(connection.effectiveType || ""))) return "the network is slow";
        }
        if (precacheBatteryLow()) return "the battery is low";
    } catch (e) {
    }
    return "";
}

/** Resolves when the battery starts charging or its level changes. */
function waitForBatteryChange() {
    const battery = precacheBattery;
    if (!battery || typeof battery.addEventListener !== "function") return Promise.resolve();
    return new Promise((resolve) => {
        const done = () => {
            battery.removeEventListener("chargingchange", done);
            battery.removeEventListener("levelchange", done);
            resolve();
        };
        battery.addEventListener("chargingchange", done);
        battery.addEventListener("levelchange", done);
    });
}

function pageHiddenForPrefetch() {
    return typeof document !== "undefined" && !!document && document.visibilityState === "hidden";
}

/** Resolves once the page is visible again; no timers while it waits. */
function waitForVisiblePage() {
    if (!pageHiddenForPrefetch()) return Promise.resolve();
    return new Promise((resolve) => {
        const check = () => {
            if (pageHiddenForPrefetch()) return;
            document.removeEventListener("visibilitychange", check);
            resolve();
        };
        document.addEventListener("visibilitychange", check);
    });
}

/** The map tab was shown (true) or left (false). */
function setPrecacheMapTabShowing(showing) {
    precacheMapTabShowing = showing === true;
    if (precacheMapTabShowing) return;
    const waiters = precacheMapTabWaiters;
    precacheMapTabWaiters = [];
    for (const resolve of waiters) {
        try {
            resolve();
        } catch (e) {
        }
    }
}

/** Resolves when the map tab is left; no timers while it waits. */
function waitForMapTabClosed() {
    if (!precacheMapTabShowing) return Promise.resolve();
    return new Promise((resolve) => precacheMapTabWaiters.push(resolve));
}

/** Tiles go through the native app, which keeps its own disk cache. */
function nativeTileProxyUrl(url) {
    return /^gs26:\/\//i.test(String(url || "")) || /^https?:\/\/gs26\.local(host)?\//i.test(String(url || ""));
}

/** Somewhere fetched tiles are kept: the Cache API, or the native app's disk cache. */
function precacheStorageAvailable(tilesUrl) {
    return tileCacheSupported() || nativeTileProxyUrl(tilesUrl);
}

function cancelPrecache() {
    if (precacheStartTimer) cancelIdleDelay(precacheStartTimer);
    precacheStartTimer = null;
    const run = precacheRun;
    precacheRun = null;
    if (run) {
        if (run.phase === "area") savePrecacheAreaProgress(run);
        if (run.timer) cancelIdleDelay(run.timer);
        run.timer = null;
        run.cancelled = true;
    }
}

function setPrecacheState(run, state, detail = "") {
    const coords = run.plan ? run.plan.coords : [];
    setTilePrefetchState({
        key: run.plan ? run.plan.key : "",
        state,
        detail,
        phase: run.phase,
        pending: Math.max(0, coords.length - run.index),
        completed: run.attempted,
        failed: run.failed,
        lastStartedAt: run.startedAt,
        lastCompletedAt: state === "ready" ? Date.now() : tilePrefetchState.lastCompletedAt,
    });
}

/** A station that answered most requests counts as done for the plan. */
function precacheRunSucceeded(run) {
    return run.attempted > 0 && run.failed * 2 <= run.attempted;
}

/** Moves the run to the area phase; false when there is no area to cache. */
function enterPrecacheArea(run) {
    const plan = buildPrecacheAreaPlan();
    if (!plan.key || precacheAreaDone(plan.key) || precacheSkippedKeys.has(plan.key)) return false;
    if (plan.tooLarge) {
        precacheSkippedKeys.add(plan.key);
        run.budgetLow = true;
        setTilePrefetchEstimate(plan, false);
        setTilePrefetchState({
            key: plan.key, state: "budget-low", detail: "", phase: "area", pending: 0, completed: 0, failed: 0,
            estimatedBytes: plan.estimatedBytes, budgetBytes: plan.budgetBytes,
        });
        return false;
    }
    const progress = readPrecacheAreaRecord().progress;
    const resume = progress && progress.key === plan.key && Number.isFinite(progress.index)
        && progress.index > 0 && progress.index < plan.coords.length;
    run.phase = "area";
    run.areaKey = plan.key;
    run.plan = plan;
    run.index = resume ? Math.floor(progress.index) : 0;
    run.attempted = resume ? Math.max(0, Math.floor(Number(progress.attempted) || 0)) : 0;
    run.failed = resume ? Math.max(0, Math.floor(Number(progress.failed) || 0)) : 0;
    run.failStreak = 0;
    run.retriedIndex = -1;
    run.lastSavedAt = Date.now();
    return true;
}

function finishPrecache(run, detail) {
    if (precacheRun === run) precacheRun = null;
    run.timer = null;
    // An area too large for the cache budget keeps showing "budget low".
    if (!run.budgetLow) setPrecacheState(run, "ready", detail);
}

/** The current phase ended: remember it and go on to the area, or finish. */
function advancePrecache(run, detail) {
    if (run.phase === "opening") {
        if (detail !== "the map is open" && precacheRunSucceeded(run)) {
            rememberPrecacheDone(run.plan, run.attempted - run.failed);
        }
        if (run.areaKey && enterPrecacheArea(run)) {
            setPrecacheState(run, "warming");
            queuePrecacheBatch(run);
            return;
        }
        finishPrecache(run, detail);
        return;
    }
    if (precacheRunSucceeded(run) || run.plan.coords.length === 0) {
        rememberPrecacheAreaDone(run.plan.key, run.attempted - run.failed);
        autoHighResPrefetchCompleted = true;
    } else {
        // Most requests failed: start this plan over on the next page load.
        const record = readPrecacheAreaRecord();
        writePrecacheAreaRecord({done: record.done, progress: null});
    }
    finishPrecache(run, detail);
}

function queuePrecacheBatch(run) {
    if (run.cancelled || precacheRun !== run) return;
    // A real gap between batches, then an idle moment of the main thread.
    run.timer = timeoutDelay(() => {
        if (run.cancelled || precacheRun !== run) return;
        run.timer = idleDelay(safeMapCallback("map pre-cache batch", () => runPrecacheBatch(run)), PRECACHE_IDLE_TIMEOUT_MS);
    }, PRECACHE_BATCH_GAP_MS);
}

/** Caches one tile; resolves "ok", "missing" (the station has none) or "failed". */
async function precacheTile(run, coord) {
    const url = resolvePrefetchTileUrl(run.tilesUrl, coord.z, coord.x, coord.y);
    if (!url || isKnownMissingTile(run.cacheName, url)) return "missing";
    try {
        await prefetchTileToPersistentCache(run.cacheName, url);
        return "ok";
    } catch (e) {
        return isKnownMissingTile(run.cacheName, url) ? "missing" : "failed";
    }
}

async function runPrecacheBatch(run) {
    run.timer = null;
    if (run.cancelled || precacheRun !== run) return;
    if (effectivePrefetchTilesUrl() !== run.tilesUrl) {
        cancelPrecache();
        return;
    }
    if (precacheMapTabShowing) {
        precacheMapOpened = true;
        if (run.phase === "opening") {
            // The operator is looking at the map: it loads its own view.
            advancePrecache(run, "the map is open");
            return;
        }
        // The area waits while the map is on screen: the map loads (and
        // caches) what it shows and the tracking prefetch what is around the
        // viewer, and the map keeps its frames and the station's bandwidth.
        // It continues when the operator leaves the map, without timers.
        savePrecacheAreaProgress(run);
        setPrecacheState(run, "paused", "the map is open");
        await waitForMapTabClosed();
        queuePrecacheBatch(run);
        return;
    }
    if (pageHiddenForPrefetch()) {
        savePrecacheAreaProgress(run);
        setPrecacheState(run, "paused", "the page is hidden");
        await waitForVisiblePage();
        queuePrecacheBatch(run);
        return;
    }
    if (stationLinkDown()) {
        savePrecacheAreaProgress(run);
        setPrecacheState(run, "paused", "waiting for the station");
        await waitForStationLink();
        queuePrecacheBatch(run);
        return;
    }
    const saver = precacheSaverReason();
    if (saver) {
        savePrecacheAreaProgress(run);
        if (precacheBatteryLow() && typeof precacheBattery.addEventListener === "function" && window.__gs26_power_saver !== true) {
            // Low battery: wait until it charges, without timers.
            setPrecacheState(run, "paused", saver);
            await waitForBatteryChange();
            queuePrecacheBatch(run);
            return;
        }
        precacheSkippedKeys.add(run.openingKey || "");
        precacheSkippedKeys.add(run.areaKey || "");
        precacheSkippedKeys.delete("");
        cancelPrecache();
        setPrecacheState(run, "skipped", saver);
        return;
    }
    if (run.index >= run.plan.coords.length) {
        advancePrecache(run, "");
        return;
    }
    if (run.phase === "opening" && run.activeMs >= PRECACHE_MAX_ACTIVE_MS) {
        advancePrecache(run, "time limit reached");
        return;
    }
    const startedAt = Date.now();
    const batchStart = run.index;
    const batch = run.plan.coords.slice(run.index, run.index + PRECACHE_CONCURRENCY);
    run.index += batch.length;
    const results = await Promise.all(batch.map((coord) => precacheTile(run, coord)));
    run.activeMs += Date.now() - startedAt;
    if (run.cancelled || precacheRun !== run) return;
    const failed = results.filter((result) => result === "failed").length;
    if (batch.length > 0 && failed === batch.length && run.retriedIndex !== batchStart) {
        // Nothing answered: the station is probably out of reach. Try the
        // same tiles again rather than counting them, and after a few
        // batches wait for the station before going on.
        run.index = batchStart;
        run.failStreak += 1;
        if (run.failStreak >= PRECACHE_UNREACHABLE_BATCHES) {
            run.failStreak = 0;
            run.retriedIndex = batchStart;
            savePrecacheAreaProgress(run);
            setPrecacheState(run, "paused", "the station is not answering");
            await waitForStationLinkOrDelay(PRECACHE_UNREACHABLE_RETRY_MS);
        }
        queuePrecacheBatch(run);
        return;
    }
    run.failStreak = 0;
    run.attempted += batch.length;
    run.failed += failed;
    if (run.phase === "area" && Date.now() - run.lastSavedAt >= PRECACHE_PROGRESS_SAVE_MS) {
        savePrecacheAreaProgress(run);
    }
    setPrecacheState(run, "warming");
    queuePrecacheBatch(run);
}

function startPrecache(openingPlan, areaKey) {
    const tilesUrl = effectivePrefetchTilesUrl();
    const run = {
        phase: "opening",
        openingKey: openingPlan ? openingPlan.key : "",
        areaKey,
        plan: openingPlan,
        tilesUrl,
        cacheName: tileCacheName(tilesUrl),
        index: 0,
        attempted: 0,
        failed: 0,
        activeMs: 0,
        failStreak: 0,
        retriedIndex: -1,
        lastSavedAt: Date.now(),
        startedAt: Date.now(),
        timer: null,
        cancelled: false,
    };
    if (!openingPlan || !openingPlan.coords.length) {
        if (!areaKey || !enterPrecacheArea(run)) {
            // Nothing to cache yet (no view, no fix): wait for the next plan.
            if (tilePrefetchState.state !== "budget-low") {
                setTilePrefetchState({key: "", state: "idle", detail: "", pending: 0, completed: 0, failed: 0});
            }
            return;
        }
    }
    precacheRun = run;
    setPrecacheState(run, "warming");
    runPrecacheBatch(run);
}

/** What the pre-cache still has to do now: {openingKey, areaKey}. */
function precacheNeeds() {
    let openingKey = "";
    if (!precacheMapOpened) {
        const opening = precacheOpeningAnchors();
        if (opening && !precacheSkippedKeys.has(opening.key) && !precacheRememberedDone({key: opening.key})) {
            openingKey = opening.key;
        }
    }
    const area = precacheAreaAnchors();
    const areaKey = area && !precacheSkippedKeys.has(area.key) && !precacheAreaDone(area.key) ? area.key : "";
    return {openingKey, areaKey, anyPlan: !!area};
}

/** (Re)plans the pre-cache; starts it after the usual startup delay when needed. */
function schedulePrecache() {
    const idle = (state, detail = "") => {
        cancelPrecache();
        setTilePrefetchState({key: "", state, detail, pending: 0, completed: 0, failed: 0});
    };
    if (!shouldRunBrowserMapPrefetch()) {
        idle("idle");
        return;
    }
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) return;
    if (!mapPrefetchEnabled()) {
        idle("disabled", "Map prefetch is disabled.");
        return;
    }
    if (!tileCacheEnabled() || !tileFetchAllowedForUrl(tilesUrl) || !tilePrefetchSupported() || !precacheStorageAvailable(tilesUrl)) {
        idle("idle");
        return;
    }
    if (precacheMapTabShowing) precacheMapOpened = true;
    const {openingKey, areaKey, anyPlan} = precacheNeeds();
    const run = precacheRun;
    if (run) {
        // A running job keeps going while it covers what is needed; the area
        // phase ignores later changes of the opening view.
        if (run.phase === "area" && run.areaKey === areaKey) return;
        if (run.phase === "opening" && run.openingKey === openingKey) {
            run.areaKey = areaKey;
            return;
        }
    }
    if (!openingKey && !areaKey) {
        if (run) cancelPrecache();
        if (precacheStartTimer) cancelPrecache();
        if (anyPlan && tilePrefetchState.state !== "budget-low" && tilePrefetchState.state !== "skipped") {
            const areaDone = precacheAreaAnchors();
            if (areaDone && precacheAreaDone(areaDone.key)) autoHighResPrefetchCompleted = true;
            setTilePrefetchState({key: areaDone ? areaDone.key : "", state: "ready", detail: "already cached", pending: 0, completed: 0, failed: 0});
        } else if (!anyPlan && tilePrefetchState.state !== "skipped") {
            setTilePrefetchState({key: "", state: "idle", detail: "", pending: 0, completed: 0, failed: 0});
        }
        return;
    }
    if (precacheStartTimer && precacheStartTimer.openingKey === openingKey && precacheStartTimer.areaKey === areaKey) return;
    requestPrecacheBatteryState();
    // A better plan (a fix arrived, the view changed, the pad moved) replaces
    // the running one; tiles it already cached are found and skipped cheaply.
    cancelPrecache();
    const now = Date.now();
    const sinceInitMs = mapInitStartedAtMs > 0 ? Math.max(0, now - mapInitStartedAtMs) : HIGH_RES_PREFETCH_STARTUP_DELAY_MS;
    const delayMs = Math.max(highResPrefetchIdleDelayMs(), HIGH_RES_PREFETCH_STARTUP_DELAY_MS - sinceInitMs, prefetchSuppressedUntilMs - now);
    setTilePrefetchState({key: openingKey || areaKey, state: "queued", detail: "", phase: openingKey ? "opening" : "area", pending: 0, completed: 0, failed: 0});
    const timer = timeoutDelay(safeMapCallback("map pre-cache start", () => {
        if (precacheStartTimer !== timer) return;
        precacheStartTimer = null;
        const needs = precacheNeeds();
        startPrecache(needs.openingKey ? buildPrecachePlan() : null, needs.areaKey);
    }), delayMs);
    timer.openingKey = openingKey;
    timer.areaKey = areaKey;
    precacheStartTimer = timer;
}

// The other renderer needs imagery at the same camera scale. Warm a small region around the
// visible centre. The shared store deduplicates any outstanding foreground fetch for a tile.
let viewedTilePlan = "", viewedTileQueue = [], viewedTileTimer = null, viewedTileReads = 0;
function stopViewportTileWarmup() {
    clearTimeout(viewedTileTimer);
    viewedTileTimer = null;
    viewedTilePlan = "";
    viewedTileQueue = [];
}
function drainViewportTileQueue() {
    if (document.hidden || !mapRuntimeRequested || !mapPrefetchEnabled() || !tileCacheEnabled()) {
        stopViewportTileWarmup();
        return;
    }
    while (viewedTileReads < 2 && viewedTileQueue.length > 0) {
        const [z, x, y] = viewedTileQueue.shift();
        viewedTileReads++;
        fetchGroundMapTileBytes(z, x, y).catch(() => {}).finally(() => {
            viewedTileReads--;
            if (viewedTileQueue.length) drainViewportTileQueue();
        });
    }
}
function warmViewportTiles(state, flatView = false) {
    if (!mapRuntimeRequested || document.hidden || !mapPrefetchEnabled() || !tileCacheEnabled() ||
        !state || ![state.lat, state.lon, state.zoom].every(Number.isFinite)) return;
    const source = effectivePrefetchTilesUrl();
    if (!source || Math.abs(state.lat) > 85.05113 || Math.abs(state.lon) > 180) return;
    // MapLibre and the raster fallback have a one-level difference at some scales. Warm both,
    // nearest tiles first. The 2D view already draws the finer level itself.
    const max = effectivePrefetchMaxNativeZoom(source);
    const z = Math.max(effectiveMinZoom(), Math.min(max, Math.round(state.zoom)));
    const levels = [...new Set(flatView ? [Math.max(effectiveMinZoom(), z - 1)] : [z, Math.max(effectiveMinZoom(), z - 1)])];
    const centres = levels.map(level => ({level, ...latLonToTileXY(state.lat, state.lon, level)}));
    const key = JSON.stringify([source, centres]);
    if (key === viewedTilePlan) return;
    stopViewportTileWarmup();
    viewedTilePlan = key;
    viewedTileTimer = setTimeout(() => {
        viewedTileTimer = null;
        for (const [dx, dy] of [[0,0],[-1,0],[1,0],[0,-1],[0,1],[-1,-1],[1,-1],[-1,1],[1,1]]) {
            for (const {level, x, y} of centres) {
                const n = 2 ** level;
                if (y + dy >= 0 && y + dy < n) viewedTileQueue.push([level, (x + dx + n) % n, y + dy]);
            }
        }
        drainViewportTileQueue();
    }, 160);
}
window.gs26WarmViewportTiles = warmViewportTiles;
