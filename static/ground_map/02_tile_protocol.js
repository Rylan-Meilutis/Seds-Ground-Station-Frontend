function normalizeTileCoord(z, x, y) {
    let zi = Math.floor(Number(z));
    if (!Number.isFinite(zi)) return null;
    const minZoom = effectiveMinZoom();
    if (zi < minZoom) {
        return null;
    }
    const scale = Math.pow(2, zi);
    if (!Number.isFinite(scale) || scale < 1) return null;
    let xi = Math.floor(Number(x));
    let yi = Math.floor(Number(y));
    if (!Number.isFinite(xi) || !Number.isFinite(yi)) return null;
    xi = Math.max(0, Math.min(scale - 1, xi));
    yi = Math.max(0, Math.min(scale - 1, yi));
    return {z: zi, x: xi, y: yi};
}

function mapPrefetchEnabled() {
    if (!tileCacheEnabled()) return false;
    try {
        if (typeof window !== "undefined" && typeof window.__gs26_prefetch_enabled === "boolean") {
            return window.__gs26_prefetch_enabled;
        }
        if (typeof window !== "undefined" && window.localStorage) {
            return (window.localStorage.getItem("gs_map_prefetch_enabled") || "on") !== "off";
        }
    } catch (e) {
    }
    return true;
}

function parseTileProtocolRequest(url) {
    const match = String(url || "").match(/^gs26map:\/\/tiles\/(-?\d+)\/(-?\d+)\/(-?\d+)\.jpg(?:\?.*)?$/i);
    if (!match) return null;
    return normalizeTileCoord(match[1], match[2], match[3]);
}

function mapFirstPaintNativeZoomFor(zoom) {
    const requested = Math.floor(Number(zoom));
    const nativeMax = Number.isFinite(currentMaxNativeZoom) ? currentMaxNativeZoom : DEFAULT_MAX_NATIVE_ZOOM;
    if (!Number.isFinite(requested)) return effectiveMinZoom();
    return Math.max(effectiveMinZoom(), Math.min(nativeMax, requested));
}

function setMapContainerFirstPaintHidden(hidden) {
    const container = document.getElementById("ground-map");
    if (!container) return;
    try {
        container.style.backgroundColor = plainBaseTheme().background;
    } catch (e) {
    }
    try {
        container.style.transition = hidden ? "none" : `opacity ${MAP_FIRST_PAINT_FADE_MS}ms ease-out`;
        container.style.opacity = "1";
    } catch (e) {
    }
}

function finishMapFirstPaintGate(reason) {
    if (!mapFirstPaintGateActive) return;
    mapFirstPaintGateActive = false;
    if (mapFirstPaintTimer != null) {
        clearTimeout(mapFirstPaintTimer);
        mapFirstPaintTimer = null;
    }
    mapFirstPaintTargetZoom = null;
    setMapContainerFirstPaintHidden(false);
    logMapInitTiming("first-paint", {reason});
}

function maybeFinishMapFirstPaintFromTile(coords) {
    if (!mapFirstPaintGateActive || !coords) return;
    const targetZoom = Number.isFinite(mapFirstPaintTargetZoom) ? mapFirstPaintTargetZoom : MIN_ZOOM;
    if (Number(coords.z) >= targetZoom) {
        requestAnimationFrame(safeMapCallback("map first paint frame", () => {
            requestAnimationFrame(safeMapCallback("map first paint frame", () => finishMapFirstPaintGate("target-tile")));
        }));
    }
}

function startMapFirstPaintGate(zoom) {
    if (mapFirstPaintTimer != null) {
        clearTimeout(mapFirstPaintTimer);
        mapFirstPaintTimer = null;
    }
    mapFirstPaintGateActive = true;
    mapFirstPaintTargetZoom = mapFirstPaintNativeZoomFor(zoom);
    setMapContainerFirstPaintHidden(true);
    mapFirstPaintTimer = setTimeout(safeMapCallback("map first paint timeout", () => {
        finishMapFirstPaintGate("timeout");
    }), MAP_FIRST_PAINT_GATE_TIMEOUT_MS);
}

function warmInitialMapTilesFromCache(tilesUrl, center, zoom, container = null) {
    try {
        if (typeof window !== "undefined" && window.location && /^https?:$/i.test(String(window.location.protocol || ""))) {
            return Promise.resolve(false);
        }
    } catch (e) {
    }
    if (!tileCacheSupported() || !tileFetchAllowedForUrl(tilesUrl) || !Array.isArray(center)) return Promise.resolve(false);
    const lon = Number(center[0]);
    const lat = Number(center[1]);
    if (!Number.isFinite(lat) || !Number.isFinite(lon)) return Promise.resolve(false);
    const nativeZoom = mapFirstPaintNativeZoomFor(zoom);
    let coords = [];
    if (container) {
        coords = tileCoordsForViewportAround(lat, lon, nativeZoom, 1);
    }
    if (!coords.length) {
        coords = tileCoordsAroundTileRadius(lat, lon, nativeZoom, 1);
    }
    coords = coords.slice(0, STARTUP_CACHE_WARM_MAX_TILES);
    if (!coords.length) return Promise.resolve(false);
    const cacheName = tileCacheName(tilesUrl);
    return Promise.resolve().then(async () => {
        let foundCachedTile = false;
        let nextIndex = 0;
        const workerCount = Math.max(1, Math.min(STARTUP_CACHE_WARM_CONCURRENCY, coords.length));
        const workers = Array.from({length: workerCount}, async () => {
            while (nextIndex < coords.length) {
                const coord = coords[nextIndex++];
                if (currentTilesUrl !== tilesUrl) return;
                const url = resolvePrefetchTileUrl(tilesUrl, coord.z, coord.x, coord.y);
                if (!url) continue;
                const cached = await readCachedTileArrayBuffer(cacheName, url);
                if (cached) {
                    foundCachedTile = true;
                    maybeFinishMapFirstPaintFromTile(coord);
                }
            }
        });
        await Promise.all(workers);
        if (foundCachedTile) {
            logMapInitTiming("first-tile", {source: "startup-cache-warm"});
            if (groundMap && typeof groundMap.triggerRepaint === "function") {
                groundMap.triggerRepaint();
            }
        }
        return foundCachedTile;
    }).catch(() => false);
}

function usePersistedCachedZoomForStartup(tilesUrl, desiredZoom) {
    const cachedNativeZoom = loadPersistedMaxNativeZoom(tilesUrl);
    const requestedNativeZoom = Math.floor(Number(desiredZoom));
    if (!Number.isFinite(cachedNativeZoom) || !Number.isFinite(requestedNativeZoom)) return;
    if (cachedNativeZoom < requestedNativeZoom || currentMaxNativeZoom >= requestedNativeZoom) return;
    currentMaxNativeZoom = Math.max(currentMaxNativeZoom, Math.min(cachedNativeZoom, requestedNativeZoom));
    currentMaxZoom = Math.max(Number.isFinite(currentMaxZoom) ? currentMaxZoom : DEFAULT_SAFE_MIN_ZOOM, Math.min(MAX_DISPLAY_ZOOM_LIMIT, currentMaxNativeZoom + DEFAULT_MAX_OVERZOOM_DELTA));
    try {
        window.__gs26_max_native_zoom = currentMaxNativeZoom;
    } catch (e) {
    }
}

function renderAfterStartupCacheWarm(warmPromise) {
    Promise.resolve(warmPromise).then((foundCachedTile) => {
        if (!foundCachedTile) return;
        if (groundMap && typeof groundMap.triggerRepaint === "function") {
            groundMap.triggerRepaint();
        }
    });
}

function ensureMapProtocolOnce() {
    if (maplibreProtocolInstalled) return;
    const maplibre = getMapLibre();
    if (typeof maplibre.addProtocol !== "function") return;

    maplibre.addProtocol(TILE_PROTOCOL, async (params) => {
        let coords = null;
        let url = "";
        let cacheName = "";
        try {
            coords = parseTileProtocolRequest(params && params.url);
            if (!coords) {
                return {data: await transparentTileArrayBuffer()};
            }
            const local = localStationTiles();
            if (local) {
                const bytes = local.get(`${coords.z}/${coords.x}/${coords.y}`);
                maybeFinishMapFirstPaintFromTile(coords);
                return {data: bytes ? bytes.slice().buffer : await transparentTileArrayBuffer()};
            }
            url = resolveTileUrl(coords.z, coords.x, coords.y);
            if (!url) {
                return {data: await transparentTileArrayBuffer()};
            }
            cacheName = tileCacheName(currentTilesUrl);
            if (isKnownMissingTile(cacheName, url)) {
                scheduleMissingTileRefresh();
                return {data: await transparentTileArrayBuffer()};
            }
            // Cache first, always (also in the first seconds after start-up and
            // while the station is reachable): a cached tile paints at once and
            // costs the station nothing. Only a miss goes to the station; the
            // pre-cache refreshes old tiles in the background.
            const cached = await readCachedTileArrayBuffer(cacheName, url, {allowPersistent: true});
            if (cached) {
                logMapInitTiming("first-tile", {source: "cache", url});
                maybeFinishMapFirstPaintFromTile(coords);
                return {data: cached};
            }
            const data = await fetchAndCacheTileArrayBuffer(cacheName, url, {skipCacheLookup: true});
            logMapInitTiming("first-tile", {source: "fetch", url});
            maybeFinishMapFirstPaintFromTile(coords);
            return {data};
        } catch (primaryError) {
            try {
                const cached = await readCachedTileArrayBuffer(cacheName, url, {allowPersistent: true});
                if (cached) {
                    logMapInitTiming("first-tile", {source: "cache-after-error", url});
                    maybeFinishMapFirstPaintFromTile(coords);
                    return {data: cached};
                }
                rememberMissingTile(cacheName, url, 0);
                scheduleMissingTileRefresh();
                maybeFinishMapFirstPaintFromTile(coords);
            } catch (fallbackError) {
                reportMapRuntimeError("tile protocol fallback failed", fallbackError);
            }
            if (!isExpectedTileFallbackError(primaryError)) {
                reportMapRuntimeError("tile protocol returned transparent tile", primaryError);
            }
            return {data: await transparentTileArrayBuffer()};
        }
    });
    maplibreProtocolInstalled = true;
}

function logMapInitTiming(label, extra = {}) {
    if (!mapDebugLoggingEnabled()) return;
    if (label === "first-tile") {
        if (firstTileTimingLogged) return;
        firstTileTimingLogged = true;
    }
    if (mapInitTimingLogged && label !== "first-tile" && label !== "first-paint") return;
    try {
        const elapsed = mapInitStartedAtMs > 0 ? Math.round(Date.now() - mapInitStartedAtMs) : null;
        console.info("[GS26 map timing]", label, {elapsedMs: elapsed, ...extra});
    } catch (e) {
    }
    if (label === "load") {
        mapInitTimingLogged = true;
    }
}

function shouldBypassPersistentTileCacheRead() {
    if (mapInitStartedAtMs <= 0) return false;
    return (Date.now() - mapInitStartedAtMs) < STARTUP_CACHE_BYPASS_MS;
}

async function readCachedTileArrayBuffer(cacheName, url, options = {}) {
    if (!tileCacheEnabled() || !url) return null;
    // Memory first, on every platform (an iOS WebView without a persistent store too).
    const hot = readTileMemoryCache(cacheName, url);
    if (hot) return hot;
    if (!tileCacheSupported()) return null;
    if (options.allowPersistent !== true && shouldBypassPersistentTileCacheRead()) {
        return null;
    }
    const originalPersistentPromise = readPersistentTileArrayBuffer(cacheName, url);
    let persistentPromise = originalPersistentPromise;
    const timeoutMs = Number(options.timeoutMs);
    if (Number.isFinite(timeoutMs) && timeoutMs > 0) {
        originalPersistentPromise.then((delayedPersistent) => {
            if (delayedPersistent) writeTileMemoryCache(cacheName, url, delayedPersistent);
        }).catch(() => {
        });
        persistentPromise = Promise.race([originalPersistentPromise, new Promise((resolve) => setTimeout(() => resolve(null), timeoutMs)),]);
    }
    const persistent = await persistentPromise;
    if (!persistent) return null;
    writeTileMemoryCache(cacheName, url, persistent);
    return cloneTileArrayBuffer(persistent);
}

async function readPersistentTileArrayBuffer(cacheName, url) {
    if (!tileCacheEnabled() || !tileCacheSupported() || !url) return null;
    try {
        const cached = await runBrowserTileCacheOp(async () => {
            const cache = await openTileCache(cacheName);
            return await cache.match(tileCacheRequestKey(url), {ignoreVary: true});
        });
        return await readValidatedCachedTile(cacheName, url, cached);
    } catch (e) {
        if (mapDebugLoggingEnabled()) console.warn("[GS26 map] cache read failed", url, e);
        return null;
    }
}

async function fetchAndCacheTileArrayBuffer(cacheName, url, options = {}) {
    if (!url) throw new Error("tile url missing");
    if (!tileFetchAllowedForUrl(url)) throw new Error(`unsupported tile url: ${url}`);
    if (isKnownMissingTile(cacheName, url)) {
        throw new Error("tile known missing");
    }

    if (!tileCacheEnabled() || !tileCacheSupported()) {
        // No persistent store here (an iOS WebView: the native tile handler keeps its disk copy):
        // the memory cache still answers a tile fetched before, and one request per tile at a time.
        const hot = tileCacheEnabled() ? readTileMemoryCache(cacheName, url) : null;
        if (hot) return hot;
        const data = await runInflightTileFetch(cacheName, url, async () => {
            // Another request may have just fetched it (its persistent copy still being written).
            const kept = tileCacheEnabled() ? readTileMemoryCache(cacheName, url) : null;
            if (kept) return kept;
            await yieldBrowserTileWork();
            const response = await fetchRasterTile(cacheName, url);
            if (!response.ok) {
                if (response.status === 404 || response.status === 410) {
                    rememberMissingTile(cacheName, url, response.status);
                }
                throw new Error(`tile fetch failed: ${response.status}`);
            }
            await yieldBrowserTileWork();
            const data = await response.arrayBuffer();
            if (!tileIsApproximate(response)) writeTileMemoryCache(cacheName, url, data);
            return cloneTileArrayBuffer(data);
        });
        return cloneTileArrayBuffer(data);
    }

    if (options.skipCacheLookup !== true) {
        const hot = await readCachedTileArrayBuffer(cacheName, url);
        if (hot) return hot;
    }

    if (options.skipCacheLookup === true) {
        const data = await runInflightTileFetch(cacheName, url, async () => {
            // Another request may have just fetched it (its persistent copy still being written).
            const kept = tileCacheEnabled() ? readTileMemoryCache(cacheName, url) : null;
            if (kept) return kept;
            await yieldBrowserTileWork();
            const response = await fetchRasterTile(cacheName, url);
            if (!response.ok) {
                if (response.status === 404 || response.status === 410) {
                    rememberMissingTile(cacheName, url, response.status);
                }
                throw new Error(`tile fetch failed: ${response.status}`);
            }
            await yieldBrowserTileWork();
            const data = await response.arrayBuffer();
            await yieldBrowserTileWork();
            forgetMissingTile(cacheName, url);
            if (tileIsApproximate(response)) return cloneTileArrayBuffer(data);
            writeTileMemoryCache(cacheName, url, data);
            if (data.byteLength <= TILE_CACHE_MAX_TILE_BYTES) {
                const headers = stampedTileHeaders(response);
                const cacheResponse = new Response(cloneTileArrayBuffer(data), {
                    status: response.status, statusText: response.statusText, headers,
                });
                Promise.resolve().then(async () => {
                    try {
                        await runBrowserTileCacheOp(async () => {
                            const cache = await openTileCache(cacheName);
                            if (cache) {
                                await cache.put(tileCacheRequestKey(url), cacheResponse);
                                bumpStoredTileCacheUsageBytes(data.byteLength);
                            }
                        });
                    } catch (e) {
                        if (mapDebugLoggingEnabled()) console.warn("[GS26 map] cache put failed", url, e);
                        schedulePersistentTileCacheUsageMeasure(0);
                    }
                });
            }
            return cloneTileArrayBuffer(data);
        });
        return cloneTileArrayBuffer(data);
    }

    const cache = await runBrowserTileCacheOp(async () => await openTileCache(cacheName));
    if (!cache) {
        await yieldBrowserTileWork();
        const response = await fetchRasterTile(cacheName, url);
        if (!response.ok) {
            if (response.status === 404 || response.status === 410) {
                rememberMissingTile(cacheName, url, response.status);
            }
            throw new Error(`tile fetch failed: ${response.status}`);
        }
        await yieldBrowserTileWork();
        return await response.arrayBuffer();
    }
    const cacheKey = tileCacheRequestKey(url);
    const cached = await runBrowserTileCacheOp(async () => await cache.match(cacheKey, {ignoreVary: true}));
    const cachedData = await readValidatedCachedTile(cacheName, url, cached);
    if (cachedData) {
        writeTileMemoryCache(cacheName, url, cachedData);
        forgetMissingTile(cacheName, url);
        return cloneTileArrayBuffer(cachedData);
    }

    if (options.cacheOnly === true) {
        throw new Error("tile cache miss");
    }

    const data = await runInflightTileFetch(cacheName, url, async () => {
        // Another request may have just fetched it (its persistent copy still being written).
        const kept = tileCacheEnabled() ? readTileMemoryCache(cacheName, url) : null;
        if (kept) return kept;
        await yieldBrowserTileWork();
        const response = await fetchRasterTile(cacheName, url);
        if (!response.ok) {
            if (response.status === 404 || response.status === 410) {
                rememberMissingTile(cacheName, url, response.status);
            }
            throw new Error(`tile fetch failed: ${response.status}`);
        }
        await yieldBrowserTileWork();
        const data = await response.arrayBuffer();
        await yieldBrowserTileWork();
        rememberTileSizeSample(data.byteLength);
        forgetMissingTile(cacheName, url);
        if (tileIsApproximate(response)) return cloneTileArrayBuffer(data);
        writeTileMemoryCache(cacheName, url, data);
        if (data.byteLength <= TILE_CACHE_MAX_TILE_BYTES) {
            const headers = stampedTileHeaders(response);
            const cacheResponse = new Response(cloneTileArrayBuffer(data), {
                status: response.status, statusText: response.statusText, headers,
            });
            Promise.resolve().then(async () => {
                try {
                    await runBrowserTileCacheOp(async () => {
                        await cache.put(cacheKey, cacheResponse);
                        bumpStoredTileCacheUsageBytes(data.byteLength);
                    });
                } catch (e) {
                    if (mapDebugLoggingEnabled()) console.warn("[GS26 map] cache put failed", url, e);
                    schedulePersistentTileCacheUsageMeasure(0);
                }
            });
        }
        return cloneTileArrayBuffer(data);
    });
    return cloneTileArrayBuffer(data);
}

async function prefetchTileToPersistentCache(cacheName, url) {
    if (!url) throw new Error("tile url missing");
    if (!tileFetchAllowedForUrl(url)) throw new Error(`unsupported tile url: ${url}`);
    if (!tileCacheEnabled()) return;
    if (isKnownMissingTile(cacheName, url)) return;
    if (!tileCacheSupported()) {
        // No Cache API in this WebView: the native app's tile handler keeps
        // what it fetches on disk, so fetching the tile caches it. Its disk
        // copy says how old it is; an old one is fetched again from the station.
        if (!nativeTileProxyUrl(url)) return;
        const response = await fetchRasterTile(cacheName, url);
        if (tileIsStale(response) && !stationLinkDown()) await fetchRasterTile(cacheName, url, tileRefreshUrl(url));
        return;
    }

    const cache = await runBrowserTileCacheOp(async () => await openTileCache(cacheName));
    if (!cache) return;
    const cacheKey = tileCacheRequestKey(url);
    const cached = await runBrowserTileCacheOp(async () => await cache.match(cacheKey, {ignoreVary: true}));
    const stale = !!cached && tileIsStale(cached);
    if (await readValidatedCachedTile(cacheName, url, cached)) {
        forgetMissingTile(cacheName, url);
        // Fresh, or old but the station is away: keep the cached copy.
        if (!stale || stationLinkDown()) return;
    }

    await runInflightTileFetch(cacheName, url, async () => {
        await yieldBrowserTileWork();
        // A refresh skips the native handler's disk copy too.
        const response = await fetchRasterTile(cacheName, url, stale ? tileRefreshUrl(url) : url);
        if (!response.ok) {
            if (response.status === 404 || response.status === 410) {
                rememberMissingTile(cacheName, url, response.status);
            }
            throw new Error(`tile fetch failed: ${response.status}`);
        }
        await yieldBrowserTileWork();
        const contentLengthRaw = response.headers ? response.headers.get("content-length") : null;
        const contentLength = contentLengthRaw == null ? NaN : Number(contentLengthRaw);
        rememberTileSizeSample(contentLength);
        if (Number.isFinite(contentLength) && contentLength > TILE_CACHE_MAX_TILE_BYTES) {
            return;
        }
        // A made-up tile (the station has none there yet) is not pre-cached.
        if (tileIsApproximate(response)) return;
        try {
            const data = await response.arrayBuffer();
            const stamped = new Response(data, {status: response.status, statusText: response.statusText, headers: stampedTileHeaders(response)});
            await runBrowserTileCacheOp(async () => {
                await cache.put(cacheKey, stamped);
            });
            // A refreshed tile replaces the copy the map holds in memory.
            if (stale) writeTileMemoryCache(cacheName, url, data);
            forgetMissingTile(cacheName, url);
            if (Number.isFinite(contentLength) && contentLength >= 0) {
                bumpStoredTileCacheUsageBytes(contentLength);
            } else {
                schedulePersistentTileCacheUsageMeasure(0);
            }
        } catch (e) {
            if (mapDebugLoggingEnabled()) console.warn("[GS26 map] cache put failed", url, e);
            schedulePersistentTileCacheUsageMeasure(0);
        }
    });
}

function warmTileInBackground(cacheName, url) {
    Promise.resolve().then(async () => {
        try {
            await prefetchTileToPersistentCache(cacheName, url);
        } catch (e) {
        }
    });
}

function setTilePrefetchState(next) {
    const context = publishTilePrefetchContextState();
    const nextState = {
        ...tilePrefetchState,
        detail: "",
        userAvailable: context.userAvailable,
        rocketAvailable: context.rocketAvailable,
        userStatus: context.userStatus,
        rocketStatus: context.rocketStatus,
        contextStatus: context.summaryStatus,
        userMessage: context.userMessage,
        rocketMessage: context.rocketMessage,
        contextMessage: context.summaryMessage, ...next,
    };
    const stateChanged = !shallowPrefetchStateEqual(tilePrefetchState, nextState);
    tilePrefetchState = stateChanged ? nextState : tilePrefetchState;
    if (stateChanged) {
        try {
            window.__gs26_ground_map_cache_state = {...tilePrefetchState};
            window.__gs26_ground_map_cache_ready = tilePrefetchState.state === "ready";
        } catch (e) {
        }
    }
}

function buildTilePrefetchContextState() {
    const hasUser = Array.isArray(prefetchUserLatLng) && isUsableUserLatLng(prefetchUserLatLng[0], prefetchUserLatLng[1]);
    const hasRocket = Array.isArray(prefetchRocketLatLng) && isUsableLatLng(prefetchRocketLatLng[0], prefetchRocketLatLng[1]);
    let summaryStatus = "ready";
    let summaryMessage = "User and rocket prefetch are ready.";
    if (!hasUser && !hasRocket) {
        summaryStatus = "waiting-user-and-rocket";
        summaryMessage = "Waiting for user location and rocket telemetry.";
    } else if (!hasUser) {
        summaryStatus = "waiting-user";
        summaryMessage = "User prefetch is deferred until location is available.";
    } else if (!hasRocket) {
        summaryStatus = "waiting-rocket";
        summaryMessage = "Rocket prefetch is deferred until telemetry is available.";
    }
    return {
        userAvailable: hasUser,
        rocketAvailable: hasRocket,
        userStatus: hasUser ? "ready" : "waiting",
        rocketStatus: hasRocket ? "ready" : "waiting",
        summaryStatus,
        userMessage: hasUser ? "Ready" : "Waiting for user location.",
        rocketMessage: hasRocket ? "Ready" : "Waiting for rocket telemetry.",
        summaryMessage,
        updatedAt: Date.now(),
    };
}

function publishTilePrefetchContextState() {
    const nextContextState = buildTilePrefetchContextState();
    const contextChanged = !shallowPrefetchStateEqual(
        {...tilePrefetchContextState, updatedAt: 0},
        {...nextContextState, updatedAt: 0},
    );
    tilePrefetchContextState = contextChanged ? nextContextState : tilePrefetchContextState;
    if (contextChanged) {
        try {
            window.__gs26_ground_map_prefetch_context = {...tilePrefetchContextState};
        } catch (e) {
        }
    }
    return tilePrefetchContextState;
}

