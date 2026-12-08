// ---- The app's own tile store
//
// The app keeps the tiles it has fetched itself, on every platform, whatever HTTP headers the
// station sends (it may send none, or no-store): a tile kept is never asked for again.
//   - Memory (tileMemoryCache, least recently used first out) everywhere, in front of the rest.
//   - The web build (a page served over http or https by the station or any host): IndexedDB
//     (TILE_STORE_DB), which a plain-http station page has too (the Cache API needs a secure
//     context). Least recently used first out, bounded by the "Maximum local storage" setting
//     (configuredCacheBudgetBytes, 500 MiB by default).
//   - The native apps: the Cache API where their WebView has one, and behind every tile request
//     the native tile handler's own disk cache (gs26://, native_storage::tile_cache_root()); an
//     iOS WebView has no Cache API and keeps only the memory and disk caches.
// tileStorage() is a small Cache-API-shaped object either way (open(name) -> {match, put, delete,
// keys}, keys(), delete(name)), so the rest of the runtime does not care which it is. The 3D map's
// heightmap and buildings replies (terrain_cache.rs on the web) are kept in it too, as
// TERRAIN_REPLY_STORE (window.gs26TerrainReplyCache). "Clear map tile cache" empties both.
const TILE_STORE_DB = "gs26-tile-store";
const TERRAIN_REPLY_STORE = "gs26-terrain-replies-v1";
// A read marks a stored tile used at most this often (a write per read would be a write per tile drawn).
const TILE_STORE_TOUCH_MS = 60 * 1000;
let tileStorageHandle;

/** A native app's page (a custom scheme, or the WebView's own dioxus.index.html origin), not a web page. */
function isNativeAppPage() {
    try {
        const loc = window.location || {};
        return !/^https?:$/i.test(String(loc.protocol || "")) || /^dioxus\.index\.html$/i.test(String(loc.hostname || ""));
    } catch (e) {
        return true;
    }
}

function idbRequest(request) {
    return new Promise((resolve, reject) => {
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
    });
}

function idbDone(tx) {
    return new Promise((resolve, reject) => {
        tx.oncomplete = () => resolve();
        tx.onerror = () => reject(tx.error);
        tx.onabort = () => reject(tx.error || new Error("tile store transaction aborted"));
    });
}

/**
 * The web build's store in IndexedDB: entries {id: name + "\n" + key, name, key, body, status,
 * headers, bytes, used}, a running byte total, and least recently used first out past the budget.
 */
function indexedDbTileStorage() {
    let dbPromise = null;
    const db = () => dbPromise ||= new Promise((resolve, reject) => {
        const open = indexedDB.open(TILE_STORE_DB, 1);
        open.onupgradeneeded = () => {
            const d = open.result;
            const entries = d.createObjectStore("entries", {keyPath: "id"});
            entries.createIndex("name", "name");
            entries.createIndex("used", "used");
            d.createObjectStore("meta");
        };
        open.onsuccess = () => resolve(open.result);
        open.onerror = () => {dbPromise = null;reject(open.error);};
    });
    const total = async () => Number(await idbRequest((await db()).transaction("meta").objectStore("meta").get("bytes"))) || 0;
    const addBytes = (tx, delta) => {
        const meta = tx.objectStore("meta"), get = meta.get("bytes");
        get.onsuccess = () => meta.put(Math.max(0, (Number(get.result) || 0) + delta), "bytes");
    };
    let evicting = null;
    /** Oldest-used entries out until the store is under 90% of the budget. */
    const evict = () => evicting ||= (async () => {
        try {
            const budget = configuredCacheBudgetBytes(), kept = await total();
            if (kept <= budget) return;
            // (No await between here and the cursor: a transaction left idle commits.)
            const over = kept - budget * 0.9, d = await db(), tx = d.transaction(["entries", "meta"], "readwrite");
            let freed = 0;
            await new Promise((resolve, reject) => {
                const cursor = tx.objectStore("entries").index("used").openCursor();
                cursor.onsuccess = () => {
                    const c = cursor.result;
                    if (!c || freed >= over) {resolve();return;}
                    freed += Number(c.value.bytes) || 0;c.delete();c.continue();
                };
                cursor.onerror = () => reject(cursor.error);
            });
            addBytes(tx, -freed);
            await idbDone(tx);
        } catch (e) {
            if (mapDebugLoggingEnabled()) console.warn("[GS26 map] tile store eviction failed", e);
        } finally {
            evicting = null;
        }
    })();
    const store = name => ({
        async match(key) {
            const d = await db(), entry = await idbRequest(d.transaction("entries").objectStore("entries").get(`${name}\n${key}`));
            if (!entry) return undefined;
            if (Date.now() - (entry.used || 0) > TILE_STORE_TOUCH_MS) {
                try {const tx = d.transaction("entries", "readwrite");tx.objectStore("entries").put({...entry, used: Date.now()});} catch (e) {}
            }
            return new Response(entry.body, {status: entry.status || 200, headers: entry.headers || {}});
        },
        async put(key, response) {
            const body = await response.arrayBuffer(), headers = {};
            try {response.headers.forEach((v, k) => {headers[k] = v;});} catch (e) {}
            const d = await db(), tx = d.transaction(["entries", "meta"], "readwrite"), entries = tx.objectStore("entries"), id = `${name}\n${key}`;
            const old = entries.get(id);
            old.onsuccess = () => {
                addBytes(tx, body.byteLength - (Number(old.result?.bytes) || 0));
                entries.put({id, name, key, body, status: response.status || 200, headers, bytes: body.byteLength, used: Date.now()});
            };
            await idbDone(tx);
            evict();
        },
        async delete(key) {
            const d = await db(), tx = d.transaction(["entries", "meta"], "readwrite"), entries = tx.objectStore("entries"), id = `${name}\n${key}`;
            const old = entries.get(id);
            old.onsuccess = () => {if (old.result) {addBytes(tx, -(Number(old.result.bytes) || 0));entries.delete(id);}};
            await idbDone(tx);
            return true;
        },
        async keys() {
            const d = await db(), list = await idbRequest(d.transaction("entries").objectStore("entries").index("name").getAllKeys(name));
            return list.map(id => ({url: String(id).slice(name.length + 1)}));
        },
    });
    return {
        kind: "indexeddb",
        async open(name) {return store(name);},
        async keys() {
            const d = await db(), names = new Set();
            await new Promise((resolve, reject) => {
                const cursor = d.transaction("entries").objectStore("entries").index("name").openKeyCursor(null, "nextunique");
                cursor.onsuccess = () => {const c = cursor.result;if (!c) {resolve();return;}names.add(c.key);c.continue();};
                cursor.onerror = () => reject(cursor.error);
            });
            return [...names];
        },
        async delete(name) {
            const d = await db(), tx = d.transaction(["entries", "meta"], "readwrite");
            let freed = 0;
            await new Promise((resolve, reject) => {
                const cursor = tx.objectStore("entries").index("name").openCursor(name);
                cursor.onsuccess = () => {const c = cursor.result;if (!c) {resolve();return;}freed += Number(c.value.bytes) || 0;c.delete();c.continue();};
                cursor.onerror = () => reject(cursor.error);
            });
            addBytes(tx, -freed);
            await idbDone(tx);
            return true;
        },
        /** Bytes kept (for tests and the storage page). */
        bytes: total,
        /** Least recently used out until within the budget (each put does it too). */
        trim: evict,
    };
}

/** The persistent tile store (see above), or null where the native tile handler's disk cache is the only one. */
function tileStorage() {
    if (tileStorageHandle !== undefined) return tileStorageHandle;
    tileStorageHandle = null;
    try {
        if (typeof window === "undefined" || typeof window.fetch !== "function") return tileStorageHandle;
        if (!isNativeAppPage() && typeof indexedDB !== "undefined" && indexedDB && window.__gs26_tile_store !== "cache-api") {
            tileStorageHandle = indexedDbTileStorage();
        } else if (typeof window.caches !== "undefined" && window.caches) {
            tileStorageHandle = {kind: "cache-api", open: name => caches.open(name), keys: () => caches.keys(), delete: name => caches.delete(name)};
        }
    } catch (e) {
        tileStorageHandle = null;
    }
    return tileStorageHandle;
}

function tileCacheSupported() {
    return !!tileStorage();
}

/**
 * The 3D map's heightmap and buildings replies on the web (terrain_cache.rs keeps them in memory;
 * here they outlive a reload): the reply's JSON text by its cache key (station, data version, path).
 */
if (typeof window !== "undefined") window.gs26TerrainReplyCache = {
    async get(key) {
        const storage = tileStorage();
        if (!storage || !tileCacheEnabled()) return null;
        try {
            const hit = await (await storage.open(TERRAIN_REPLY_STORE)).match(tileCacheRequestKey(`terrain:${key}`));
            return hit ? await hit.text() : null;
        } catch (e) {
            return null;
        }
    },
    async put(key, text) {
        const storage = tileStorage();
        if (!storage || !tileCacheEnabled() || typeof text !== "string") return false;
        try {
            await (await storage.open(TERRAIN_REPLY_STORE)).put(tileCacheRequestKey(`terrain:${key}`), new Response(text, {headers: {"content-type": "application/json"}}));
            return true;
        } catch (e) {
            return false;
        }
    },
};

function tilePrefetchSupported() {
    return typeof window !== "undefined" && typeof window.fetch === "function";
}

function shouldSerializeBrowserTileCacheOps() {
    return isBrowserHostedMapRuntime();
}

// Background tile work gives way to the visible map's frames. With the map
// off screen there is nothing to keep smooth: the cache and fetch calls are
// asynchronous already, and the pre-cache paces itself, so no timer (a
// zero-delay timer per cache call cost hundreds of wake-ups a second).
async function yieldBrowserTileWork() {
    // The map tab is not showing: no frames to keep smooth. (The map's size is
    // observed, not read: asking here forces no style recalculation.)
    if (!mapRuntimeRequested || !isGroundMapVisibleForPrefetch()) return;
    // Under the 3D view the 2D map draws nothing (setGroundMapCovered), and the 3D view draws
    // only on change: no frames to give way to, so the 3D ground's tiles add no timer each.
    if (mapCoveredBy3d) return;
    if (isBrowserHostedMapRuntime()) {
        await new Promise((resolve) => setTimeout(resolve, BROWSER_VISIBLE_PREFETCH_YIELD_MS));
        return;
    }
    if (isDesktopNativeMapRuntime()) {
        await new Promise((resolve) => setTimeout(resolve, NATIVE_DESKTOP_PREFETCH_YIELD_MS));
    }
}

function runBrowserTileCacheOp(task) {
    if (!shouldSerializeBrowserTileCacheOps()) {
        return Promise.resolve().then(task);
    }
    const wrapped = async () => {
        await yieldBrowserTileWork();
        try {
            return await task();
        } finally {
            await yieldBrowserTileWork();
        }
    };
    const next = browserTileCacheQueue.then(wrapped, wrapped);
    browserTileCacheQueue = next.catch(() => {
    });
    return next;
}

function tileCacheEnabled() {
    try {
        if (typeof window !== "undefined" && window.__gs26_tile_cache_disabled === true) {
            return false;
        }
        if (typeof window !== "undefined" && typeof window.__gs26_tile_cache_enabled === "boolean") {
            return window.__gs26_tile_cache_enabled;
        }
        if (typeof window !== "undefined" && window.localStorage) {
            const stored = window.localStorage.getItem("gs26_tile_cache_enabled");
            if (stored === "off") return false;
            if (stored === "on") return true;
        }
    } catch (e) {
    }
    return TILE_CACHE_ENABLED_BY_DEFAULT;
}

function persistentTileCacheEnabled() {
    if (!tileCacheEnabled()) return false;
    try {
        if (!isBrowserHostedMapRuntime()) return true;
        if (window.__gs26_enable_web_persistent_tile_cache === true) return true;
    } catch (e) {
    }
    return !isBrowserHostedMapRuntime();
}

function configuredCacheBudgetBytes() {
    try {
        const direct = Number(typeof window !== "undefined" ? window.__gs26_cache_budget_bytes : NaN);
        if (Number.isFinite(direct) && direct > 0) {
            return Math.max(1, direct);
        }
        if (typeof window !== "undefined" && window.localStorage) {
            const mb = Number(window.localStorage.getItem("gs_cache_budget_mb"));
            if (Number.isFinite(mb) && mb > 0) {
                return Math.max(1, mb * 1024 * 1024);
            }
        }
    } catch (e) {
    }
    return TILE_CACHE_DEFAULT_BUDGET_BYTES;
}

function rememberTileSizeSample(bytes) {
    const value = Number(bytes);
    if (!Number.isFinite(value) || value <= 0 || value > TILE_CACHE_MAX_TILE_BYTES) return;
    tilePrefetchEstimatedTileBytes = Math.max(1024, Math.round((tilePrefetchEstimatedTileBytes * 0.75) + (value * 0.25)));
}

function setTilePrefetchEstimate(plan, sampleTileSize = true) {
    const tiles = plan && Number.isFinite(Number(plan.totalTiles))
        ? Math.max(0, Number(plan.totalTiles))
        : (plan && Array.isArray(plan.coords) ? plan.coords.length : 0);
    const breakdown = plan && plan.breakdown ? plan.breakdown : {};
    const userTiles = Math.max(0, Number(breakdown.userTiles) || 0);
    const rocketTiles = Math.max(0, Number(breakdown.rocketTiles) || 0);
    const combinedTiles = Math.max(0, Number(breakdown.combinedTiles) || tiles);
    const budgetBytes = configuredCacheBudgetBytes();
    const estimatedTileBytes = Math.max(1024, tilePrefetchEstimatedTileBytes || TILE_PREFETCH_ESTIMATED_TILE_BYTES);
    const estimatedBytes = tiles * estimatedTileBytes;
    const context = publishTilePrefetchContextState();
    const nextEstimateState = {
        tiles,
        estimatedBytes,
        estimatedTileBytes,
        userTiles,
        userEstimatedBytes: userTiles * estimatedTileBytes,
        rocketTiles,
        rocketEstimatedBytes: rocketTiles * estimatedTileBytes,
        combinedTiles,
        combinedEstimatedBytes: combinedTiles * estimatedTileBytes,
        budgetBytes,
        tooLarge: estimatedBytes > budgetBytes,
        userAvailable: context.userAvailable,
        rocketAvailable: context.rocketAvailable,
        userStatus: context.userStatus,
        rocketStatus: context.rocketStatus,
        summaryStatus: context.summaryStatus,
        userMessage: context.userMessage,
        rocketMessage: context.rocketMessage,
        summaryMessage: context.summaryMessage,
        updatedAt: Date.now(),
    };
    const previousEstimateState = tilePrefetchEstimateState;
    const estimateChanged = !shallowPrefetchStateEqual(
        {...previousEstimateState, updatedAt: 0},
        {...nextEstimateState, updatedAt: 0},
    );
    tilePrefetchEstimateState = estimateChanged ? nextEstimateState : previousEstimateState;
    if (estimateChanged) {
        try {
            window.__gs26_ground_map_prefetch_estimate = {...tilePrefetchEstimateState};
        } catch (e) {
        }
    }
    if (sampleTileSize) {
        schedulePrefetchTileSizeSample(plan);
    }
    return tilePrefetchEstimateState;
}

function refreshTilePrefetchEstimate(options = {}) {
    const forceSample = options && options.sampleTileSize === true;
    const enabled = mapPrefetchEnabled();
    const context = publishTilePrefetchContextState();
    const hasRunnableContext = context.userAvailable || context.rocketAvailable;
    const canRunNow = enabled && hasRunnableContext && (shouldRunAutomaticHighResPrefetch() ? shouldRunHighResBrowserMapPrefetch() : shouldRunBrowserMapPrefetch());
    let plan = emptyTilePrefetchPlan();
    if (canRunNow) {
        plan = shouldRunAutomaticHighResPrefetch() ? buildHighResPrefetchPlan() : buildTrackingPrefetchPlan();
    }
    const estimate = setTilePrefetchEstimate(plan, forceSample);
    if (!enabled) {
        estimate.summaryStatus = "disabled";
        estimate.summaryMessage = "Map prefetch is disabled.";
        estimate.userMessage = context.userAvailable ? "Ready" : "Waiting for user location.";
        estimate.rocketMessage = context.rocketAvailable ? "Ready" : "Waiting for rocket telemetry.";
        estimate.tooLarge = false;
        try {
            window.__gs26_ground_map_prefetch_estimate = {...estimate};
        } catch (e) {
        }
    } else if (canRunNow && !shouldRunAutomaticHighResPrefetch()) {
        estimate.summaryStatus = "tracking";
        estimate.summaryMessage = context.userAvailable && !context.rocketAvailable
            ? "Map prefetch is active. Rocket tiles are deferred until telemetry appears."
            : "Map prefetch is active.";
        try {
            window.__gs26_ground_map_prefetch_estimate = {...estimate};
        } catch (e) {
        }
    } else if (canRunNow && context.userAvailable && !context.rocketAvailable && estimate.combinedTiles > 0) {
        estimate.summaryMessage = "Current estimate excludes rocket tiles. Cache need may increase when rocket telemetry appears.";
        try {
            window.__gs26_ground_map_prefetch_estimate = {...estimate};
        } catch (e) {
        }
    }
    return estimate;
}

function storedTileCacheUsageBytes() {
    try {
        const direct = Number(typeof window !== "undefined" ? window.__gs26_tile_cache_usage_bytes : NaN);
        if (Number.isFinite(direct) && direct >= 0) {
            return Math.max(0, Math.round(direct));
        }
        if (typeof window !== "undefined" && window.localStorage) {
            const stored = Number(window.localStorage.getItem(TILE_CACHE_USAGE_BYTES_STORAGE_KEY));
            if (Number.isFinite(stored) && stored >= 0) {
                return Math.max(0, Math.round(stored));
            }
        }
    } catch (e) {
    }
    return 0;
}

function setStoredTileCacheUsageBytes(bytes) {
    const next = Math.max(0, Math.round(Number(bytes) || 0));
    try {
        window.__gs26_tile_cache_usage_bytes = next;
        if (window.localStorage) {
            window.localStorage.setItem(TILE_CACHE_USAGE_BYTES_STORAGE_KEY, String(next));
        }
    } catch (e) {
    }
}

function bumpStoredTileCacheUsageBytes(deltaBytes) {
    const delta = Math.round(Number(deltaBytes) || 0);
    if (!Number.isFinite(delta) || delta === 0) return;
    setStoredTileCacheUsageBytes(storedTileCacheUsageBytes() + delta);
}

async function measurePersistentTileCacheUsageBytes() {
    return storedTileCacheUsageBytes();
}

function schedulePersistentTileCacheUsageMeasure(delayMs = 0) {
    void delayMs;
}

function schedulePrefetchTileSizeSample(plan) {
    if (!plan || !Array.isArray(plan.coords) || !plan.coords.length) return;
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl || !tileFetchAllowedForUrl(tilesUrl)) return;
    const coord = plan.coords.find((item) => item && Number.isFinite(item.z) && Number.isFinite(item.x) && Number.isFinite(item.y));
    if (!coord) return;
    const url = resolvePrefetchTileUrl(tilesUrl, coord.z, coord.x, coord.y);
    if (!url || isKnownMissingTile(tileCacheName(tilesUrl), url)) return;
    const token = `${plan.key || ""}|${url}`;
    if (tilePrefetchSizeSampleToken === token) return;
    tilePrefetchSizeSampleToken = token;

    Promise.resolve().then(async () => {
        let sampleBytes = NaN;
        try {
            const cached = await readCachedTileArrayBuffer(tileCacheName(tilesUrl), url);
            if (cached) {
                sampleBytes = cached.byteLength;
            }
        } catch (e) {
        }
        try {
            if (!Number.isFinite(sampleBytes) || sampleBytes <= 0) {
                const head = await fetch(url, {method: "HEAD"});
                if (head && head.ok && head.headers) {
                    sampleBytes = Number(head.headers.get("content-length"));
                }
            }
        } catch (e) {
        }
        if (!Number.isFinite(sampleBytes) || sampleBytes <= 0) {
            try {
                const response = await fetch(url);
                if (response && response.ok) {
                    const clone = tileIsApproximate(response) ? null : response.clone();
                    const data = await response.arrayBuffer();
                    sampleBytes = data.byteLength;
                    if (clone && tileCacheEnabled() && tileCacheSupported() && sampleBytes <= TILE_CACHE_MAX_TILE_BYTES) {
                        try {
                            const cache = await openTileCache(tileCacheName(tilesUrl));
                            if (cache) {
                                await cache.put(tileCacheRequestKey(url), clone);
                                bumpStoredTileCacheUsageBytes(sampleBytes);
                            }
                        } catch (e) {
                            schedulePersistentTileCacheUsageMeasure(0);
                        }
                    }
                }
            } catch (e) {
            }
        }
        if (tilePrefetchSizeSampleToken !== token) return;
        rememberTileSizeSample(sampleBytes);
        setTilePrefetchEstimate(plan, false);
    });
}

function tileFetchAllowedForUrl(url) {
    return /^https?:/i.test(String(url || "")) || /^gs26:\/\//i.test(String(url || ""));
}

function tileCacheRequestKey(url) {
    const raw = String(url || "");
    if (/^https?:/i.test(raw)) return raw;
    return `https://gs26.tile-cache.local/${encodeURIComponent(raw)}`;
}

function canonicalTileSourceKey(tilesUrl) {
    return String(tilesUrl || "").trim();
}

function hashTileSourceKey(tilesUrl) {
    const value = canonicalTileSourceKey(tilesUrl);
    let hash = 0x811c9dc5;
    for (let i = 0; i < value.length; i++) {
        hash ^= value.charCodeAt(i);
        hash = Math.imul(hash, 0x01000193) >>> 0;
    }
    return hash.toString(16).padStart(8, "0");
}

function isGroundMapTileCacheName(name) {
    return TILE_CACHE_PREFIXES.some((prefix) => String(name || "").startsWith(prefix));
}

function cloneTileArrayBuffer(data) {
    if (!data || typeof data.byteLength !== "number") return data;
    try {
        return data.slice(0);
    } catch (e) {
        return data;
    }
}

function tileMemoryKey(cacheName, url) {
    return `${cacheName}\n${tileCacheRequestKey(url)}`;
}

function isRasterTileData(data) {
    if (!data || data.byteLength < 3) return false;
    const b = new Uint8Array(data);
    return (b[0] === 255 && b[1] === 216 && b[2] === 255)
        || (b.length >= 8 && b[0] === 137 && b[1] === 80 && b[2] === 78 && b[3] === 71 && b[4] === 13 && b[5] === 10 && b[6] === 26 && b[7] === 10)
        || (b.length >= 12 && b[0] === 82 && b[1] === 73 && b[2] === 70 && b[3] === 70 && b[8] === 87 && b[9] === 69 && b[10] === 66 && b[11] === 80);
}

// A cached tile older than this is fetched again by the pre-cache (while the
// station is reachable); the map keeps showing the cached copy meanwhile.
const TILE_REFRESH_AFTER_MS = 7 * 24 * 60 * 60 * 1000;
const TILE_CACHED_AT_HEADER = "x-gs26-cached-at";

/** When a tile was fetched from the station: the app's stamp (the native tile
 *  handler sends its disk copy's age the same way), else the HTTP date. */
function tileFetchedAtMs(response) {
    try {
        const headers = response && response.headers;
        if (!headers) return NaN;
        const stamped = Number(headers.get(TILE_CACHED_AT_HEADER));
        if (Number.isFinite(stamped) && stamped > 0) return stamped;
        const date = Date.parse(String(headers.get("date") || ""));
        return Number.isFinite(date) ? date : NaN;
    } catch (e) {
        return NaN;
    }
}

function tileIsStale(response) {
    const at = tileFetchedAtMs(response);
    return Number.isFinite(at) && Date.now() - at > TILE_REFRESH_AFTER_MS;
}

/** Headers to cache a fetched tile with: stamped with its fetch time. */
function stampedTileHeaders(response) {
    const headers = new Headers(response.headers);
    if (!Number(headers.get(TILE_CACHED_AT_HEADER))) headers.set(TILE_CACHED_AT_HEADER, String(Date.now()));
    return headers;
}

const TILE_SOURCE_HEADER = "x-gs26-tile-source";

/**
 * Whether the station made this tile up from a coarser one it has (`x-gs26-tile-source:
 * fallback:<z>`): it has no tile there yet (a map download still running) or none at that zoom.
 * Such a tile is shown but never kept, in memory or on disk: kept, it stood in for the real tile
 * after the station had it (a blurry olive 3D ground with roofs the same colour, for days).
 */
function tileIsApproximate(response) {
    try {
        return /^fallback/i.test(String((response && response.headers && response.headers.get(TILE_SOURCE_HEADER)) || ""));
    } catch (e) {
        return false;
    }
}

/** The URL that makes the native tile handler skip its disk copy. */
function tileRefreshUrl(url) {
    if (!nativeTileProxyUrl(url)) return url;
    return `${url}${String(url).includes("?") ? "&" : "?"}refresh=1`;
}

// A tile request that never answers (a WKWebView scheme task the native side never completes,
// a stalled link) is given up after this long, so it holds no request slot, no 3D map loader and
// no in-flight entry that every later request for the same tile would wait on forever.
const TILE_FETCH_TIMEOUT_MS = 15000;
async function fetchRasterTile(cacheName, url, fetchUrl = url) {
    const controller = typeof AbortController === "function" ? new AbortController() : null;
    let timer = null;
    const timeout = new Promise((_, reject) => {
        timer = setTimeout(() => {
            controller?.abort();
            reject(new Error(`tile fetch timed out after ${TILE_FETCH_TIMEOUT_MS} ms`));
        }, TILE_FETCH_TIMEOUT_MS);
    });
    try {
        const response = await Promise.race([fetch(fetchUrl, controller ? {signal: controller.signal} : undefined), timeout]);
        if (response.status === 204 || !response.ok) {
            if ([204, 404, 410].includes(response.status)) rememberMissingTile(cacheName, url, response.status);
            throw new Error(`tile fetch failed: ${response.status}`);
        }
        // Validate before returning the response to any cache/prefetch branch.
        // An HTML fallback, SVG, or empty 200 response is not a raster tile.
        if (!isRasterTileData(await Promise.race([response.clone().arrayBuffer(), timeout]))) {
            rememberMissingTile(cacheName, url, response.status);
            throw new Error("tile fetch failed: response is not a PNG, JPEG or WebP image");
        }
        return response;
    } finally {
        clearTimeout(timer);
        timeout.catch(() => {});
    }
}

async function readValidatedCachedTile(cacheName, url, cached) {
    if (cached && cached.ok && cached.status !== 204) {
        const data = await cached.arrayBuffer();
        if (isRasterTileData(data)) return data;
    }
    if (cached) {
        await runBrowserTileCacheOp(async () => {
            const cache = await openTileCache(cacheName);
            if (cache) await cache.delete(tileCacheRequestKey(url));
        });
    }
    return null;
}

function transparentTileFallbackArrayBuffer() {
    return TRANSPARENT_TILE_BYTES.slice().buffer;
}

async function transparentTileArrayBuffer() {
    if (!transparentTileArrayBufferPromise) {
        transparentTileArrayBufferPromise = Promise.resolve(transparentTileFallbackArrayBuffer());
    }
    return cloneTileArrayBuffer(await transparentTileArrayBufferPromise);
}

function tileMissingKey(cacheName, url) {
    return tileMemoryKey(cacheName, url);
}

function rememberMissingTile(cacheName, url, status = 0) {
    if (!cacheName || !url) return;
    tileMissingCache.set(tileMissingKey(cacheName, url), {
        expiresAt: Date.now() + TILE_MISSING_CACHE_TTL_MS, status,
    });
}

function forgetMissingTile(cacheName, url) {
    if (!cacheName || !url) return;
    tileMissingCache.delete(tileMissingKey(cacheName, url));
}

function isKnownMissingTile(cacheName, url) {
    if (!cacheName || !url) return false;
    const key = tileMissingKey(cacheName, url);
    const entry = tileMissingCache.get(key);
    if (!entry) return false;
    if (Date.now() >= entry.expiresAt) {
        tileMissingCache.delete(key);
        return false;
    }
    return true;
}

function readTileMemoryCache(cacheName, url) {
    if (!tileCacheEnabled()) return null;
    const key = tileMemoryKey(cacheName, url);
    const entry = tileMemoryCache.get(key);
    if (!entry || !entry.data) return null;
    tileMemoryCache.delete(key);
    tileMemoryCache.set(key, entry);
    return cloneTileArrayBuffer(entry.data);
}

function hasTileMemoryCache(cacheName, url) {
    if (!tileCacheEnabled()) return false;
    const key = tileMemoryKey(cacheName, url);
    const entry = tileMemoryCache.get(key);
    if (!entry || !entry.data) return false;
    tileMemoryCache.delete(key);
    tileMemoryCache.set(key, entry);
    return true;
}

function writeTileMemoryCache(cacheName, url, data) {
    if (!tileCacheEnabled()) return;
    if (!isRasterTileData(data)) return;
    if (data.byteLength > TILE_CACHE_MAX_TILE_BYTES) return;
    if (TILE_MEMORY_CACHE_MAX_BYTES <= 0) return;
    const key = tileMemoryKey(cacheName, url);
    const existing = tileMemoryCache.get(key);
    if (existing && Number.isFinite(existing.bytes)) {
        tileMemoryCacheBytes = Math.max(0, tileMemoryCacheBytes - existing.bytes);
        tileMemoryCache.delete(key);
    }
    const bytes = data.byteLength;
    tileMemoryCache.set(key, {data: cloneTileArrayBuffer(data), bytes});
    tileMemoryCacheBytes += bytes;
    while (tileMemoryCacheBytes > TILE_MEMORY_CACHE_MAX_BYTES && tileMemoryCache.size > 0) {
        const firstKey = tileMemoryCache.keys().next().value;
        const removed = tileMemoryCache.get(firstKey);
        tileMemoryCache.delete(firstKey);
        if (removed && Number.isFinite(removed.bytes)) {
            tileMemoryCacheBytes = Math.max(0, tileMemoryCacheBytes - removed.bytes);
        }
    }
}

async function openTileCache(cacheName) {
    if (!tileCacheSupported() || !tileCacheEnabled()) return null;
    if (tilePersistentClearPromise) {
        try {
            await tilePersistentClearPromise;
        } catch (e) {
        }
    }
    if (!tileCacheHandles.has(cacheName)) {
        tileCacheHandles.set(cacheName, tileStorage().open(cacheName).catch((e) => {
            tileCacheHandles.delete(cacheName);
            throw e;
        }));
    }
    return await tileCacheHandles.get(cacheName);
}

function inflightTileFetchKey(cacheName, url) {
    return `${cacheName}\n${tileCacheRequestKey(url)}`;
}

function runInflightTileFetch(cacheName, url, factory) {
    const key = inflightTileFetchKey(cacheName, url);
    const existing = tileFetchInflight.get(key);
    if (existing) return existing;
    const created = Promise.resolve()
        .then(factory)
        .finally(() => {
            if (tileFetchInflight.get(key) === created) {
                tileFetchInflight.delete(key);
            }
        });
    tileFetchInflight.set(key, created);
    return created;
}

function requestPersistentTileStorage() {
    try {
        if (!tileCacheEnabled()) return;
        if (!navigator.storage || typeof navigator.storage.persist !== "function") return;
        if (window.__gs26_tile_storage_persist_requested) return;
        window.__gs26_tile_storage_persist_requested = true;
        navigator.storage.persist().catch(() => {
        });
    } catch (e) {
    }
}

function clearTileRuntimeCaches(options = {}) {
    tileMemoryCache.clear();
    tileMemoryCacheBytes = 0;
    tileMissingCache.clear();
    tileCacheHandles.clear();
    tileFetchInflight.clear();
    if (tileCacheSweepTimer) {
        clearTimeout(tileCacheSweepTimer);
        tileCacheSweepTimer = null;
    }
    suppressHighResPrefetch(500);
    stopTrackingTilePrefetch();
    cancelPrecache();
    precacheSkippedKeys.clear();
    currentPrefetchKey = null;
    autoHighResPrefetchCompleted = false;
    setTilePrefetchState({
        key: "", state: "idle", pending: 0, completed: 0, failed: 0, lastStartedAt: 0, lastCompletedAt: 0,
    });
    if (options.clearZoomMetadata === true) {
        try {
            window.__gs26_ground_map_max_zoom_json = "";
            if (window.localStorage) {
                window.localStorage.removeItem(MAP_MAX_ZOOM_STORAGE_KEY);
            }
        } catch (e) {
        }
    }
}

async function clearPersistentTileCaches(options = {}) {
    const storage = tileStorage();
    if (!storage) return;
    const keepName = options.keepName || "";
    const keys = await storage.keys();
    await Promise.all(keys
        .filter((key) => (isGroundMapTileCacheName(key) && key !== keepName) || (!keepName && key === TERRAIN_REPLY_STORE))
        .map((key) => storage.delete(key)));
    if (!keepName) {
        setStoredTileCacheUsageBytes(0);
        forgetPrecacheDone();
    } else {
        schedulePersistentTileCacheUsageMeasure(0);
    }
}

async function clearAllGroundMapTileCaches() {
    clearTileRuntimeCaches({clearZoomMetadata: true});
    // Also when only the native disk cache holds tiles (no Cache API).
    forgetPrecacheDone();
    tilePersistentClearPromise = clearPersistentTileCaches()
        .finally(() => {
            tilePersistentClearPromise = null;
        });
    await tilePersistentClearPromise;
}

function invalidateTileCachesForUrlChange() {
    clearTileRuntimeCaches({clearZoomMetadata: true});
    tilePersistentClearPromise = Promise.resolve().then(async () => {
        try {
            await clearPersistentTileCaches();
        } catch (e) {
            if (mapDebugLoggingEnabled()) console.warn("[GS26 map] url cache invalidation failed", e);
        }
    }).finally(() => {
        tilePersistentClearPromise = null;
    });
}

function shouldRunAutomaticHighResPrefetch() {
    return !autoHighResPrefetchCompleted;
}

function idleDelay(callback, timeoutMs) {
    if (typeof window !== "undefined" && typeof window.requestIdleCallback === "function") {
        return {kind: "idle", handle: window.requestIdleCallback(callback, {timeout: timeoutMs})};
    }
    return {kind: "timeout", handle: setTimeout(callback, timeoutMs)};
}

function timeoutDelay(callback, timeoutMs) {
    return {kind: "timeout", handle: setTimeout(callback, timeoutMs)};
}

function cancelIdleDelay(timer) {
    if (!timer) return;
    if (timer.kind === "idle" && typeof window !== "undefined" && typeof window.cancelIdleCallback === "function") {
        try {
            window.cancelIdleCallback(timer.handle);
            return;
        } catch (e) {
        }
    }
    clearTimeout(timer.handle);
}

function suppressHighResPrefetch(ms) {
    prefetchSuppressedUntilMs = Math.max(prefetchSuppressedUntilMs, Date.now() + Math.max(0, Number(ms) || 0));
    if (tilePrefetchTimer) {
        cancelIdleDelay(tilePrefetchTimer);
        tilePrefetchTimer = null;
    }
    tilePrefetchRunId += 1;
}

function stopTrackingTilePrefetch() {
    if (tileTrackingPrefetchTimer) {
        cancelIdleDelay(tileTrackingPrefetchTimer);
        tileTrackingPrefetchTimer = null;
    }
    if (tileTrackingPrefetchInterval) {
        clearInterval(tileTrackingPrefetchInterval);
        tileTrackingPrefetchInterval = null;
    }
    currentTrackingPrefetchKey = null;
    tileTrackingPrefetchRunId += 1;
    tileTrackingPrefetchActive = false;
}

function tileCacheName(tilesUrl) {
    const label = canonicalTileSourceKey(tilesUrl)
        .replace(/[^a-z0-9]+/gi, "_")
        .replace(/^_+|_+$/g, "")
        .toLowerCase()
        .slice(0, 48) || "default";
    return `${TILE_CACHE_PREFIX}${hashTileSourceKey(tilesUrl)}:${label}`;
}

function resolveTileUrl(z, x, y) {
    if (!currentTilesUrl) return "";
    const coord = normalizeTileCoord(z, x, y);
    if (!coord) return "";
    return String(currentTilesUrl)
        .replace("{z}", String(coord.z))
        .replace("{x}", String(coord.x))
        .replace("{y}", String(coord.y));
}

function effectivePrefetchTilesUrl() {
    return String(currentTilesUrl || window.__gs26_tiles_url || "").trim();
}

function effectivePrefetchMaxNativeZoom(tilesUrl) {
    const candidates = [currentMaxNativeZoom, window.__gs26_max_native_zoom, loadPersistedMaxNativeZoom(tilesUrl), DEFAULT_MAX_NATIVE_ZOOM,];
    let best = null;
    for (const raw of candidates) {
        if (raw == null || raw === "") continue;
        const value = Number(raw);
        if (Number.isFinite(value)) {
            const zoom = clampMaxNativeZoom(value);
            best = best == null ? zoom : Math.max(best, zoom);
        }
    }
    return best == null ? DEFAULT_MAX_NATIVE_ZOOM : best;
}

function resolvePrefetchTileUrl(tilesUrl, z, x, y) {
    const coord = normalizeTileCoord(z, x, y);
    if (!coord) return "";
    return String(tilesUrl || "")
        .replace("{z}", String(coord.z))
        .replace("{x}", String(coord.x))
        .replace("{y}", String(coord.y));
}

function tileProtocolTemplate() {
    return `${TILE_PROTOCOL}://tiles/{z}/{x}/{y}.jpg`;
}

function isBrowserHostedMapRuntime() {
    try {
        const protocol = String(window.location && window.location.protocol || "");
        return /^https?:$/i.test(protocol);
    } catch (e) {
        return false;
    }
}

function shouldUseNativeTileTemplate(tilesUrl) {
    const url = String(tilesUrl || "");
    if (isAndroidPlatform() && /^https:\/\/gs26\.local\/tiles\//i.test(url)) {
        return true;
    }
    // Browser HTTP tiles must use the validating protocol too: proxies and
    // missing static assets can return an HTML/SVG body with HTTP 200.
    return /^gs26:\/\//i.test(url) && !isIosPlatform() && !tileCacheEnabled();
}

function tilesUseNativeProxy() {
    return shouldUseNativeTileTemplate(currentTilesUrl);
}

function effectiveMinZoom() {
    const runtimeMin = Number.isFinite(currentMinZoom) ? Math.max(DEFAULT_SAFE_MIN_ZOOM, currentMinZoom) : DEFAULT_SAFE_MIN_ZOOM;
    return Math.max(MIN_ZOOM, runtimeMin);
}

function raiseRuntimeMinZoom(minZoom) {
    const nextMin = Math.max(DEFAULT_SAFE_MIN_ZOOM, Math.floor(Number(minZoom)));
    if (!Number.isFinite(nextMin)) return;
    if (Number.isFinite(currentMinZoom) && currentMinZoom >= nextMin) return;
    currentMinZoom = nextMin;
    try {
        if (groundMap && typeof groundMap.setMinZoom === "function") {
            groundMap.setMinZoom(effectiveMinZoom());
        }
        if (groundMap && typeof groundMap.getZoom === "function" && groundMap.getZoom() < effectiveMinZoom()) {
            markInternalCameraUpdate(160);
            groundMap.jumpTo({
                zoom: effectiveMinZoom(), bearing: mapBearingDeg,
            });
            rememberMapView();
        }
    } catch (e) {
    }
    persistTileZoomRange(effectivePrefetchTilesUrl(), currentMinZoom, Number.isFinite(currentMaxNativeZoom) ? currentMaxNativeZoom : DEFAULT_MAX_NATIVE_ZOOM);
    updateZoomControlAppearance();
}

// An absent tile says nothing about the minimum usable zoom. Keep navigation
// enabled while an offline map download is incomplete, and retry visible gaps.
function refreshMissingMapTiles() {
    tileMissingCache.clear();
    if (rasterFallbackActive) {
        const container = document.getElementById("ground-map");
        const layers = container && container.__gs26RasterLayers;
        if (layers) for (const [url, img] of layers.tiles) {
            if (img.complete && img.naturalWidth === 0) { img.remove(); layers.tiles.delete(url); }
        }
        if (container) renderRasterFallbackMap();
    } else if (groundMap) {
        const source = groundMap.getSource(TILE_SOURCE_ID);
        if (source && typeof source.setTiles === "function") {
            source.setTiles([shouldUseNativeTileTemplate(currentTilesUrl) ? currentTilesUrl : tileProtocolTemplate()]);
        }
    }
}

function scheduleMissingTileRefresh() {
    if (missingTileRefreshTimer != null) return;
    missingTileRefreshTimer = setTimeout(safeMapCallback("missing map tile refresh", () => {
        missingTileRefreshTimer = null;
        const container = document.getElementById("ground-map");
        if (!container || container.clientWidth === 0) return;
        if (document.hidden) { scheduleMissingTileRefresh(); return; }
        refreshMissingMapTiles();
    }), 15000);
}

