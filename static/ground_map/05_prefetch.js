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
        return;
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
    // Around the user while the map is on screen; off screen the pre-cache
    // covers the first view. The visibility check reads the map's size (a
    // style recalculation each GPS fix), so it comes after the cheap checks.
    if (!shouldRunBrowserMapPrefetch() || !tilesUrl || !mapPrefetchEnabled() || !tileFetchAllowedForUrl(tilesUrl)
        || !tilePrefetchSupported() || !isGroundMapVisibleForPrefetch()) {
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
            const keys = await caches.keys();
            await Promise.all(keys
                .filter((key) => isGroundMapTileCacheName(key) && key !== active)
                .map((key) => caches.delete(key)));
        } catch (e) {
            if (mapDebugLoggingEnabled()) console.warn("[GS26 map] cache sweep failed", e);
        }
    }), CACHE_SWEEP_DELAY_MS);
}

function scheduleHighResTilePrefetch(options = {}) {
    const force = options && options.force === true;
    if (!force) {
        // Automatic: the bounded pre-cache, not the whole radius.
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
        await runHighResTilePrefetch(runId, key);
        if (runId === tilePrefetchRunId) {
            autoHighResPrefetchCompleted = true;
        }
    }), delayMs);
}

function prefetchGroundMapTilesNow() {
    scheduleHighResTilePrefetch({force: true});
}

// ---------------------------------------------------------------------------
// Map tile pre-cache (docs/map-tile-precache.md)
//
// A short, bounded background job that caches the tiles the map shows when it
// is first opened, so it paints at once (and offline) when the operator looks
// at it: the station's default view and the saved view, and the area around
// the pad/rocket and the user, at the zoom the map opens at and one level
// either side. It runs only while the page is visible and the map is not,
// a few tiles per batch with real delays between batches, stops at a tile,
// byte and time cap, and remembers that it finished for this station and map
// view so later page loads do nothing. Once the map is on screen, MapLibre's
// own tile loading (cached through the same protocol) takes over.
// "Prefetch Map Tiles" in Settings still caches the whole configured radius
// (runHighResTilePrefetch), paced the same way.
// ---------------------------------------------------------------------------
const PRECACHE_MAX_TILES = 240;
const PRECACHE_MAX_BYTES = 24 * 1024 * 1024;
const PRECACHE_MAX_ACTIVE_MS = 60 * 1000;
const PRECACHE_CONCURRENCY = 2;
const PRECACHE_BATCH_GAP_MS = 250;
const PRECACHE_IDLE_TIMEOUT_MS = 1000;
const PRECACHE_REMEMBER_MS = 7 * 24 * 60 * 60 * 1000;
const PRECACHE_STORAGE_PREFIX = "gs26_map_precache_v1:";
const PRECACHE_LOW_BATTERY_LEVEL = 0.2;

let configuredDefaultMapView = null;
let precacheRun = null;
let precacheStartTimer = null;
let precacheBattery = null;
let precacheBatteryRequested = false;
// Settled for this page load: the map was opened (it loads its own tiles), or
// the plan with this key was skipped (saver) and is tried again next load.
let precacheMapOpened = false;
// The last known rocket/pad and user fixes. Telemetry going stale clears the
// live fixes, but the first view still shows those places.
let precacheLastRocketLatLng = null;
let precacheLastUserLatLng = null;
let precacheSkippedKey = "";

function precacheOpeningView() {
    const fromView = (view) => view && Number.isFinite(Number(view.lat)) && Number.isFinite(Number(view.lon))
        ? {lat: Number(view.lat), lon: Number(view.lon), zoom: Number(view.zoom)} : null;
    return fromView(lastMapView) || fromView(configuredDefaultMapView);
}

function buildPrecachePlan() {
    const empty = {key: "", coords: [], breakdown: {userTiles: 0, rocketTiles: 0, combinedTiles: 0}};
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) return empty;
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
    if (Array.isArray(prefetchRocketLatLng) && isUsableLatLng(prefetchRocketLatLng[0], prefetchRocketLatLng[1])) {
        precacheLastRocketLatLng = [prefetchRocketLatLng[0], prefetchRocketLatLng[1]];
    }
    if (Array.isArray(prefetchUserLatLng) && isUsableUserLatLng(prefetchUserLatLng[0], prefetchUserLatLng[1])) {
        precacheLastUserLatLng = [prefetchUserLatLng[0], prefetchUserLatLng[1]];
    }
    if (precacheLastRocketLatLng) addAnchor("rocket", precacheLastRocketLatLng[0], precacheLastRocketLatLng[1], openingZoom);
    if (precacheLastUserLatLng) addAnchor("user", precacheLastUserLatLng[0], precacheLastUserLatLng[1], openingZoom);
    if (!anchors.length) return empty;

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
    const key = ["precache", tilesUrl, String(maxNativeZoom), ...anchors.map((anchor) => `${anchor.kind}:${anchor.id}`)].join("|");
    return {key, coords, breakdown: {userTiles, rocketTiles, combinedTiles: coords.length}};
}

function precacheStorageKey(tilesUrl) {
    return PRECACHE_STORAGE_PREFIX + hashTileSourceKey(tilesUrl);
}

function precacheRememberedDone(plan) {
    try {
        const raw = window.localStorage ? window.localStorage.getItem(precacheStorageKey(effectivePrefetchTilesUrl())) : null;
        if (!raw) return false;
        const stored = JSON.parse(raw);
        return !!stored && stored.key === plan.key && Number.isFinite(stored.at) && Date.now() - stored.at < PRECACHE_REMEMBER_MS;
    } catch (e) {
        return false;
    }
}

function rememberPrecacheDone(plan, tiles) {
    try {
        if (window.localStorage) {
            window.localStorage.setItem(precacheStorageKey(effectivePrefetchTilesUrl()), JSON.stringify({key: plan.key, at: Date.now(), tiles}));
        }
    } catch (e) {
    }
}

function forgetPrecacheDone() {
    try {
        if (!window.localStorage) return;
        for (let i = window.localStorage.length - 1; i >= 0; i--) {
            const key = window.localStorage.key(i);
            if (key && key.startsWith(PRECACHE_STORAGE_PREFIX)) window.localStorage.removeItem(key);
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

/** Why the pre-cache should not spend battery or data now, or "". */
function precacheSaverReason() {
    try {
        if (window.__gs26_power_saver === true) return "battery saver is on";
        const connection = typeof navigator !== "undefined" && navigator ? navigator.connection : null;
        if (connection) {
            if (connection.saveData === true) return "data saver is on";
            if (/^(slow-2g|2g)$/i.test(String(connection.effectiveType || ""))) return "the network is slow";
        }
        if (precacheBattery && precacheBattery.charging === false && Number(precacheBattery.level) <= PRECACHE_LOW_BATTERY_LEVEL) {
            return "the battery is low";
        }
    } catch (e) {
    }
    return "";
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

function cancelPrecache() {
    if (precacheStartTimer) cancelIdleDelay(precacheStartTimer);
    precacheStartTimer = null;
    const run = precacheRun;
    precacheRun = null;
    if (run) {
        if (run.timer) cancelIdleDelay(run.timer);
        run.timer = null;
        run.cancelled = true;
    }
}

function setPrecacheState(run, state, detail = "") {
    setTilePrefetchState({
        key: run.plan.key,
        state,
        detail,
        pending: Math.max(0, run.plan.coords.length - run.index),
        completed: run.completed,
        failed: run.failed,
        lastStartedAt: run.startedAt,
        lastCompletedAt: state === "ready" ? Date.now() : tilePrefetchState.lastCompletedAt,
    });
}

function finishPrecache(run, detail) {
    if (precacheRun === run) precacheRun = null;
    run.timer = null;
    // A station that answered most requests counts as done for this view;
    // one that did not is tried again on the next page load.
    if (run.completed > 0 && run.failed * 2 <= run.completed) {
        rememberPrecacheDone(run.plan, run.completed - run.failed);
        autoHighResPrefetchCompleted = true;
    }
    setPrecacheState(run, "ready", detail);
}

function queuePrecacheBatch(run) {
    if (run.cancelled || precacheRun !== run) return;
    // A real gap between batches, then an idle moment of the main thread.
    run.timer = timeoutDelay(() => {
        if (run.cancelled || precacheRun !== run) return;
        run.timer = idleDelay(safeMapCallback("map pre-cache batch", () => runPrecacheBatch(run)), PRECACHE_IDLE_TIMEOUT_MS);
    }, PRECACHE_BATCH_GAP_MS);
}

async function runPrecacheBatch(run) {
    run.timer = null;
    if (run.cancelled || precacheRun !== run) return;
    if (effectivePrefetchTilesUrl() !== run.tilesUrl) {
        cancelPrecache();
        return;
    }
    if (isGroundMapVisibleForPrefetch()) {
        // The operator is looking at the map: it loads its own tiles.
        precacheMapOpened = true;
        cancelPrecache();
        setPrecacheState(run, "idle", "the map is open");
        return;
    }
    if (pageHiddenForPrefetch()) {
        setPrecacheState(run, "paused", "the page is hidden");
        await waitForVisiblePage();
        queuePrecacheBatch(run);
        return;
    }
    const saver = precacheSaverReason();
    if (saver) {
        precacheSkippedKey = run.plan.key;
        cancelPrecache();
        setPrecacheState(run, "skipped", saver);
        return;
    }
    if (run.index >= run.plan.coords.length) {
        finishPrecache(run, "");
        return;
    }
    if (run.activeMs >= PRECACHE_MAX_ACTIVE_MS) {
        finishPrecache(run, "time limit reached");
        return;
    }
    const startedAt = Date.now();
    const batch = run.plan.coords.slice(run.index, run.index + PRECACHE_CONCURRENCY);
    run.index += batch.length;
    await Promise.allSettled(batch.map(async (coord) => {
        const url = resolvePrefetchTileUrl(run.tilesUrl, coord.z, coord.x, coord.y);
        try {
            if (url && !isKnownMissingTile(run.cacheName, url)) {
                await prefetchTileToPersistentCache(run.cacheName, url);
            }
        } catch (e) {
            run.failed += 1;
        } finally {
            run.completed += 1;
        }
    }));
    run.activeMs += Date.now() - startedAt;
    if (run.cancelled || precacheRun !== run) return;
    setPrecacheState(run, "warming");
    queuePrecacheBatch(run);
}

function startPrecache(plan) {
    if (!plan || !plan.key || !plan.coords.length) {
        // Nothing to cache yet (no view, no fix): wait for the next plan.
        setTilePrefetchState({key: "", state: "idle", detail: "", pending: 0, completed: 0, failed: 0});
        return;
    }
    const tilesUrl = effectivePrefetchTilesUrl();
    const run = {
        plan,
        tilesUrl,
        cacheName: tileCacheName(tilesUrl),
        index: 0,
        completed: 0,
        failed: 0,
        activeMs: 0,
        startedAt: Date.now(),
        timer: null,
        cancelled: false,
    };
    precacheRun = run;
    setPrecacheState(run, "warming");
    runPrecacheBatch(run);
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
    if (!tileCacheEnabled() || !tileFetchAllowedForUrl(tilesUrl) || !tilePrefetchSupported() || !tileCacheSupported()) {
        idle("idle");
        return;
    }
    if (precacheMapOpened || isGroundMapVisibleForPrefetch()) {
        precacheMapOpened = true;
        cancelPrecache();
        return;
    }
    const plan = buildPrecachePlan();
    if (!plan.key || !plan.coords.length) {
        if (!precacheRun) idle("idle");
        return;
    }
    if (plan.key === precacheSkippedKey) return;
    if (precacheRun && precacheRun.plan.key === plan.key) return;
    if (precacheStartTimer && precacheStartTimer.planKey === plan.key) return;
    if (precacheRememberedDone(plan)) {
        cancelPrecache();
        autoHighResPrefetchCompleted = true;
        setTilePrefetchState({key: plan.key, state: "ready", detail: "already cached", pending: 0, completed: 0, failed: 0});
        return;
    }
    requestPrecacheBatteryState();
    // A better plan (a fix arrived, the view changed) replaces the running
    // one; tiles it already cached are found in the cache and skipped cheaply.
    cancelPrecache();
    const now = Date.now();
    const sinceInitMs = mapInitStartedAtMs > 0 ? Math.max(0, now - mapInitStartedAtMs) : HIGH_RES_PREFETCH_STARTUP_DELAY_MS;
    const delayMs = Math.max(highResPrefetchIdleDelayMs(), HIGH_RES_PREFETCH_STARTUP_DELAY_MS - sinceInitMs, prefetchSuppressedUntilMs - now);
    setTilePrefetchState({key: plan.key, state: "queued", pending: plan.coords.length, completed: 0, failed: 0});
    const timer = timeoutDelay(safeMapCallback("map pre-cache start", () => {
        if (precacheStartTimer !== timer) return;
        precacheStartTimer = null;
        startPrecache(buildPrecachePlan().key === plan.key ? plan : buildPrecachePlan());
    }), delayMs);
    timer.planKey = plan.key;
    precacheStartTimer = timer;
}

