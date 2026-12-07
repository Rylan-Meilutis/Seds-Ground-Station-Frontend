function latLonToTileXY(lat, lon, zoom) {
    const scale = Math.pow(2, zoom);
    const clampedLat = clampLat(lat);
    const clampedLon = clampLon(lon);
    const latRad = clampedLat * Math.PI / 180.0;
    const x = Math.floor(((clampedLon + 180.0) / 360.0) * scale);
    const y = Math.floor(((1.0 - Math.log(Math.tan(latRad) + 1.0 / Math.cos(latRad)) / Math.PI) / 2.0) * scale);
    return {
        x: Math.max(0, Math.min(scale - 1, x)), y: Math.max(0, Math.min(scale - 1, y)),
    };
}

function tileCoordsAround(lat, lon, zoom, radiusM) {
    const dLat = radiusM / metersPerDegreeLat();
    const dLon = radiusM / metersPerDegreeLon(lat);
    const north = lat + dLat;
    const south = lat - dLat;
    const east = lon + dLon;
    const west = lon - dLon;
    const nw = latLonToTileXY(north, west, zoom);
    const se = latLonToTileXY(south, east, zoom);
    return tileCoordsForRange(nw, se, zoom, HIGH_RES_PREFETCH_LOCATION_BUFFER_TILES);
}

function tileCoordsForRange(nw, se, zoom, bufferTiles = 0) {
    const coords = [];
    const z = Math.max(effectiveMinZoom(), Math.floor(Number(zoom)));
    if (!Number.isFinite(z)) return coords;
    const scale = Math.pow(2, z);
    if (!Number.isFinite(scale) || scale < 1) return coords;
    const buffer = Math.max(0, Math.floor(Number(bufferTiles) || 0));
    const xMin = Math.max(0, Math.min(nw.x, se.x) - buffer);
    const xMax = Math.min(scale - 1, Math.max(nw.x, se.x) + buffer);
    const yMin = Math.max(0, Math.min(nw.y, se.y) - buffer);
    const yMax = Math.min(scale - 1, Math.max(nw.y, se.y) + buffer);
    for (let x = xMin; x <= xMax; x++) {
        for (let y = yMin; y <= yMax; y++) {
            coords.push({x, y, z});
        }
    }
    return coords;
}

function tileRangeForBounds(bounds, zoom, bufferTiles = 0) {
    if (!bounds) return null;
    const north = bounds.getNorth();
    const south = bounds.getSouth();
    const east = bounds.getEast();
    const west = bounds.getWest();
    const nw = latLonToTileXY(north, west, zoom);
    const se = latLonToTileXY(south, east, zoom);
    return tileRangeForCorners(nw, se, zoom, bufferTiles);
}

function tileRangeForRadius(lat, lon, zoom, radiusM) {
    const dLat = radiusM / metersPerDegreeLat();
    const dLon = radiusM / metersPerDegreeLon(lat);
    const north = lat + dLat;
    const south = lat - dLat;
    const east = lon + dLon;
    const west = lon - dLon;
    const nw = latLonToTileXY(north, west, zoom);
    const se = latLonToTileXY(south, east, zoom);
    return tileRangeForCorners(nw, se, zoom, HIGH_RES_PREFETCH_LOCATION_BUFFER_TILES);
}

function tileRangeForCorners(nw, se, zoom, bufferTiles = 0) {
    const z = Math.max(effectiveMinZoom(), Math.floor(Number(zoom)));
    if (!Number.isFinite(z)) return null;
    const scale = Math.pow(2, z);
    if (!Number.isFinite(scale) || scale < 1) return null;
    const buffer = Math.max(0, Math.floor(Number(bufferTiles) || 0));
    const xMin = Math.max(0, Math.min(nw.x, se.x) - buffer);
    const xMax = Math.min(scale - 1, Math.max(nw.x, se.x) + buffer);
    const yMin = Math.max(0, Math.min(nw.y, se.y) - buffer);
    const yMax = Math.min(scale - 1, Math.max(nw.y, se.y) + buffer);
    return xMax >= xMin && yMax >= yMin ? {z, xMin, xMax, yMin, yMax} : null;
}

function tileCountForRange(range) {
    if (!range) return 0;
    return Math.max(0, (range.xMax - range.xMin + 1) * (range.yMax - range.yMin + 1));
}

function tileCoordsForBounds(bounds, zoom) {
    if (!bounds) return [];
    const north = bounds.getNorth();
    const south = bounds.getSouth();
    const east = bounds.getEast();
    const west = bounds.getWest();
    const nw = latLonToTileXY(north, west, zoom);
    const se = latLonToTileXY(south, east, zoom);
    return tileCoordsForRange(nw, se, zoom, HIGH_RES_PREFETCH_VIEWPORT_BUFFER_TILES);
}

function tileCoordsAroundTileRadius(lat, lon, zoom, radiusTiles) {
    const center = latLonToTileXY(lat, lon, zoom);
    return tileCoordsForRange(center, center, zoom, radiusTiles);
}

function tileCoordsForViewportAround(lat, lon, zoom, bufferTiles = 0) {
    const z = Math.max(effectiveMinZoom(), Math.floor(Number(zoom)));
    const centerLat = Number(lat);
    const centerLon = Number(lon);
    if (!Number.isFinite(z) || !Number.isFinite(centerLat) || !Number.isFinite(centerLon)) return [];
    const container = groundMap && typeof groundMap.getContainer === "function" ? groundMap.getContainer() : null;
    const width = Math.max(320, Number(container && container.clientWidth) || window.innerWidth || 800);
    const height = Math.max(320, Number(container && container.clientHeight) || window.innerHeight || 600);
    const centerPoint = latLonToWorldPointAtZoom(centerLat, centerLon, z);
    const coverPx = Math.ceil(Math.hypot(width, height) / 2) + Math.max(0, Math.floor(Number(bufferTiles) || 0)) * 256;
    const nw = {
        x: Math.floor((centerPoint.x - coverPx) / 256), y: Math.floor((centerPoint.y - coverPx) / 256),
    };
    const se = {
        x: Math.ceil((centerPoint.x + coverPx) / 256), y: Math.ceil((centerPoint.y + coverPx) / 256),
    };
    return tileCoordsForRange(nw, se, z, 0);
}

function prefetchZoomLevels(maxNativeZoom, focusZoom) {
    void focusZoom;
    const top = Math.max(MIN_ZOOM, Math.floor(Number(maxNativeZoom) || DEFAULT_MAX_NATIVE_ZOOM));
    const bottom = effectiveMinZoom();
    const zooms = [];
    for (let z = top; z >= bottom; z--) {
        zooms.push(z);
    }
    return zooms;
}

function trackingZoomLevels(maxNativeZoom, focusZoom) {
    const top = Math.max(MIN_ZOOM, Math.floor(Number(maxNativeZoom) || DEFAULT_MAX_NATIVE_ZOOM));
    const bottom = effectiveMinZoom();
    const center = Math.max(bottom, Math.min(top, Math.floor(Number.isFinite(focusZoom) ? focusZoom : top)));
    const zooms = [];
    const seen = new Set();
    const add = (value) => {
        const z = Math.max(bottom, Math.min(top, Math.floor(Number(value))));
        if (!Number.isFinite(z) || seen.has(z)) return;
        seen.add(z);
        zooms.push(z);
    };
    add(center);
    for (let delta = 1; delta <= TRACKING_PREFETCH_ZOOM_DELTA; delta++) {
        add(center + delta);
        add(center - delta);
    }
    return zooms;
}

function appendUniqueCoords(target, seen, coords, maxTiles) {
    const hasLimit = Number.isFinite(Number(maxTiles)) && Number(maxTiles) > 0;
    const limit = hasLimit ? Number(maxTiles) : Infinity;
    for (const coord of coords) {
        const id = `${coord.z}/${coord.x}/${coord.y}`;
        if (seen.has(id)) continue;
        seen.add(id);
        target.push(coord);
        if (target.length >= limit) break;
    }
}

function clampMaxNativeZoom(value) {
    if (!Number.isFinite(value)) return DEFAULT_MAX_NATIVE_ZOOM;
    return Math.max(DEFAULT_SAFE_MIN_ZOOM, Math.min(MAX_NATIVE_ZOOM_LIMIT, Math.floor(value)));
}

function clampMaxDisplayZoom(value, maxNativeZoom) {
    const nativeZoom = clampMaxNativeZoom(maxNativeZoom);
    const requested = Math.floor(Number(value));
    if (!Number.isFinite(requested)) {
        return Math.min(MAX_DISPLAY_ZOOM_LIMIT, nativeZoom + DEFAULT_MAX_OVERZOOM_DELTA);
    }
    return Math.max(nativeZoom + DEFAULT_MAX_OVERZOOM_DELTA, Math.min(MAX_DISPLAY_ZOOM_LIMIT, requested));
}

function promoteNativeZoomForDisplayZoom(displayZoom, tilesUrl = currentTilesUrl) {
    const value = Number(displayZoom);
    if (!Number.isFinite(value)) return false;
    const targetNativeZoom = clampMaxNativeZoom(Math.floor(value));
    if (Number.isFinite(currentMaxNativeZoom) && currentMaxNativeZoom >= targetNativeZoom) {
        return false;
    }
    currentMaxNativeZoom = targetNativeZoom;
    currentMaxZoom = Math.max(Number.isFinite(currentMaxZoom) ? currentMaxZoom : DEFAULT_SAFE_MIN_ZOOM, Math.min(MAX_DISPLAY_ZOOM_LIMIT, currentMaxNativeZoom + DEFAULT_MAX_OVERZOOM_DELTA));
    try {
        window.__gs26_max_native_zoom = currentMaxNativeZoom;
    } catch (e) {
    }
    persistMaxNativeZoom(tilesUrl, currentMaxNativeZoom);
    return true;
}

function tileZoomCacheKey(tilesUrl) {
    return canonicalTileSourceKey(tilesUrl);
}

function loadPersistedMaxNativeZoom(tilesUrl) {
    const key = tileZoomCacheKey(tilesUrl);
    if (!key) return null;
    try {
        const storage = window.localStorage || null;
        const raw = (storage ? storage.getItem(MAP_MAX_ZOOM_STORAGE_KEY) : null) || window.__gs26_ground_map_max_zoom_json;
        if (!raw) return null;
        const parsed = JSON.parse(raw);
        const value = Number(parsed && parsed[key] && parsed[key].maxNativeZoom);
        if (!Number.isFinite(value)) return null;
        return clampMaxNativeZoom(value);
    } catch (e) {
        return null;
    }
}

function loadPersistedMinNativeZoom(tilesUrl) {
    const key = tileZoomCacheKey(tilesUrl);
    if (!key) return null;
    try {
        const storage = window.localStorage || null;
        const raw = (storage ? storage.getItem(MAP_MAX_ZOOM_STORAGE_KEY) : null) || window.__gs26_ground_map_max_zoom_json;
        if (!raw) return null;
        const parsed = JSON.parse(raw);
        const value = Number(parsed && parsed[key] && parsed[key].minNativeZoom);
        if (!Number.isFinite(value)) return null;
        return Math.max(DEFAULT_SAFE_MIN_ZOOM, Math.floor(value));
    } catch (e) {
        return null;
    }
}

function persistTileZoomRange(tilesUrl, minNativeZoom, maxNativeZoom) {
    if (!tileCacheEnabled()) return;
    const key = tileZoomCacheKey(tilesUrl);
    const maxValue = clampMaxNativeZoom(Number(maxNativeZoom));
    const minValue = Math.max(DEFAULT_SAFE_MIN_ZOOM, Math.min(maxValue, Math.floor(Number(minNativeZoom))));
    if (!key || !Number.isFinite(maxValue) || !Number.isFinite(minValue)) return;
    try {
        const storage = window.localStorage || null;
        const raw = (storage ? storage.getItem(MAP_MAX_ZOOM_STORAGE_KEY) : null) || window.__gs26_ground_map_max_zoom_json;
        let parsed = {};
        if (raw) {
            parsed = JSON.parse(raw) || {};
        }
        parsed[key] = {
            minNativeZoom: minValue, maxNativeZoom: maxValue, updatedAt: Date.now(),
        };
        const nextRaw = JSON.stringify(parsed);
        window.__gs26_ground_map_max_zoom_json = nextRaw;
        if (storage) {
            storage.setItem(MAP_MAX_ZOOM_STORAGE_KEY, nextRaw);
        }
    } catch (e) {
    }
}

function persistMaxNativeZoom(tilesUrl, maxNativeZoom) {
    const minZoom = loadPersistedMinNativeZoom(tilesUrl);
    persistTileZoomRange(tilesUrl, Number.isFinite(minZoom) ? minZoom : MIN_ZOOM, maxNativeZoom);
}

function cachedRequestUrlToOriginal(rawUrl) {
    const value = String(rawUrl || "");
    const prefix = "https://gs26.tile-cache.local/";
    if (value.startsWith(prefix)) {
        try {
            return decodeURIComponent(value.slice(prefix.length));
        } catch (e) {
            return value;
        }
    }
    return value;
}

function tileUrlZoomRegex(tilesUrl) {
    const template = String(tilesUrl || "");
    if (!template.includes("{z}") || !template.includes("{x}") || !template.includes("{y}")) return null;
    const escaped = template
        .replace(/[.*+?^${}()|[\]\\]/g, "\\$&")
        .replace("\\{z\\}", "(\\d+)")
        .replace("\\{x\\}", "\\d+")
        .replace("\\{y\\}", "\\d+");
    return new RegExp(`^${escaped}$`);
}

async function discoverCachedNativeZoomRange(tilesUrl) {
    if (!tileCacheSupported()) return null;
    const key = tileZoomCacheKey(tilesUrl);
    if (!key) return null;
    const matcher = tileUrlZoomRegex(tilesUrl);
    if (!matcher) return null;
    try {
        const cache = await tileStorage().open(tileCacheName(tilesUrl));
        const requests = await cache.keys();
        let minZoom = null;
        let maxZoom = null;
        for (const request of requests) {
            const raw = request && request.url ? request.url : "";
            const original = cachedRequestUrlToOriginal(raw);
            const match = original.match(matcher);
            if (!match) continue;
            const zoom = Number(match[1]);
            if (Number.isFinite(zoom)) {
                minZoom = minZoom == null ? zoom : Math.min(minZoom, zoom);
                maxZoom = maxZoom == null ? zoom : Math.max(maxZoom, zoom);
            }
        }
        return Number.isFinite(maxZoom) ? {
            minNativeZoom: Math.max(MIN_ZOOM, Math.floor(minZoom)), maxNativeZoom: clampMaxNativeZoom(maxZoom),
        } : null;
    } catch (e) {
        return null;
    }
}

async function discoverCachedMaxNativeZoom(tilesUrl) {
    const range = await discoverCachedNativeZoomRange(tilesUrl);
    return range ? range.maxNativeZoom : null;
}

function applyDiscoveredCachedMaxNativeZoom(tilesUrl) {
    if (!tileCacheEnabled()) return;
    discoverCachedNativeZoomRange(tilesUrl).then((range) => {
        if (!range || effectivePrefetchTilesUrl() !== tilesUrl) return;
        const zoom = range.maxNativeZoom;
        if (Number.isFinite(currentMaxNativeZoom) && zoom <= currentMaxNativeZoom) {
            persistTileZoomRange(tilesUrl, Number.isFinite(currentMinZoom) ? currentMinZoom : MIN_ZOOM, currentMaxNativeZoom);
            restorePendingZoomIfPossible();
            return;
        }
        currentMaxNativeZoom = clampMaxNativeZoom(zoom);
        currentMaxZoom = Math.max(currentMaxZoom || 0, currentMaxNativeZoom + DEFAULT_MAX_OVERZOOM_DELTA);
        persistTileZoomRange(tilesUrl, Number.isFinite(currentMinZoom) ? currentMinZoom : MIN_ZOOM, currentMaxNativeZoom);
        try {
            if (groundMap) {
                groundMap.setMaxZoom(currentMaxZoom);
                updateZoomControlAppearance();
                restorePendingZoomIfPossible();
            }
        } catch (e) {
        }
    }).catch(() => {
    });
}

function scheduleCachedZoomDiscoveryAfterStartup(tilesUrl) {
    if (!tileCacheEnabled() || !tilesUrl) return;
    if (Number.isFinite(loadPersistedMaxNativeZoom(tilesUrl))) return;
    idleDelay(safeMapCallback("startup cached zoom discovery", () => {
        if (currentTilesUrl === tilesUrl) {
            applyDiscoveredCachedMaxNativeZoom(tilesUrl);
        }
    }), STARTUP_ZOOM_DISCOVERY_DELAY_MS + 2500);
}

function refreshRasterTileSourceForZoom() {
    if (!groundMap || !currentTilesUrl) return;
    try {
        if (groundMap.getLayer && groundMap.getLayer(TILE_LAYER_ID)) {
            groundMap.removeLayer(TILE_LAYER_ID);
        }
        if (groundMap.getSource && groundMap.getSource(TILE_SOURCE_ID)) {
            groundMap.removeSource(TILE_SOURCE_ID);
        }
        const rasterTemplate = shouldUseNativeTileTemplate(currentTilesUrl) ? String(currentTilesUrl || "") : tileProtocolTemplate();
        groundMap.addSource(TILE_SOURCE_ID, {
            type: "raster",
            tiles: [rasterTemplate],
            tileSize: 256,
            bounds: [NA_BOUNDS.lonMin, NA_BOUNDS.latMin, NA_BOUNDS.lonMax, NA_BOUNDS.latMax],
            minzoom: effectiveMinZoom(),
            maxzoom: Math.max(effectiveMinZoom(), MAX_NATIVE_ZOOM_LIMIT),
        });
        const beforeLayer = groundMap.getLayer && groundMap.getLayer(GUIDE_HALO_LAYER_ID) ? GUIDE_HALO_LAYER_ID
            : groundMap.getLayer && groundMap.getLayer(GUIDE_LAYER_ID) ? GUIDE_LAYER_ID : undefined;
        groundMap.addLayer({
            id: TILE_LAYER_ID, type: "raster", source: TILE_SOURCE_ID, paint: {
                "raster-opacity": 1,
            },
        }, beforeLayer);
    } catch (e) {
    }
}

function loadPersistedMapState() {
    try {
        const storage = window.localStorage || null;
        const raw = (storage ? storage.getItem(MAP_STATE_STORAGE_KEY) : null) || window.__gs26_ground_map_state_json;
        if (!raw) return;
        const parsed = JSON.parse(raw);
        if (Number.isFinite(parsed.zoom)) {
            lastMapZoom = parsed.zoom;
            pendingRestoreZoom = parsed.zoom;
        }
        if (Number.isFinite(parsed.lat) && Number.isFinite(parsed.lon)) {
            lastMapView = {
                lat: parsed.lat, lon: parsed.lon, zoom: Number.isFinite(parsed.zoom) ? parsed.zoom : null,
            };
        }
        if (parsed.orientationMode === "manual" || parsed.orientationMode === "user" || parsed.orientationMode === "north") {
            orientationMode = parsed.orientationMode;
        }
        if (typeof parsed.followUserEnabled === "boolean") {
            followUserEnabled = parsed.followUserEnabled;
        }
        if (Number.isFinite(parsed.bearingDeg)) {
            mapBearingDeg = normalizeAngle(parsed.bearingDeg);
        }
        if (isUsableUserLatLng(parsed.userLat, parsed.userLon)) {
            lastUserLatLng = [Number(parsed.userLat), Number(parsed.userLon)];
            userMarkerDisplayedLatLng = [lastUserLatLng[0], lastUserLatLng[1]];
            userMarkerHasLiveFix = true;
            userGpsStability = {
                candidate: lastUserLatLng,
                count: GPS_STABLE_FIX_REQUIRED,
                accepted: true,
                acceptedLatLng: lastUserLatLng,
            };
        } else {
            lastUserLatLng = null;
            userMarkerDisplayedLatLng = null;
            userMarkerHasLiveFix = false;
            userGpsStability = null;
            try {
                delete window.__gs26_user_lat;
                delete window.__gs26_user_lon;
            } catch (e) {
                window.__gs26_user_lat = NaN;
                window.__gs26_user_lon = NaN;
            }
        }
    } catch (e) {
    }
}

function restorePendingZoomIfPossible() {
    if (!groundMap || !Number.isFinite(pendingRestoreZoom) || !Number.isFinite(currentMaxZoom)) {
        return false;
    }
    const targetZoom = Math.max(effectiveMinZoom(), Math.min(currentMaxZoom, pendingRestoreZoom));
    if (targetZoom + WHEEL_ZOOM_LIMIT_EPSILON < pendingRestoreZoom) {
        return false;
    }
    const currentZoom = Number(groundMap.getZoom && groundMap.getZoom());
    pendingRestoreZoom = null;
    lastMapZoom = targetZoom;
    if (Number.isFinite(currentZoom) && Math.abs(currentZoom - targetZoom) <= WHEEL_ZOOM_LIMIT_EPSILON) {
        rememberMapView();
        persistMapStateSoon();
        updateZoomControlAppearance();
        return true;
    }
    try {
        if (typeof groundMap.stop === "function") {
            groundMap.stop();
        }
    } catch (e) {
    }
    markInternalCameraUpdate(120);
    groundMap.jumpTo({
        zoom: targetZoom, bearing: mapBearingDeg,
    });
    rememberMapView();
    persistMapStateSoon();
    updateZoomControlAppearance();
    return true;
}

function persistMapState() {
    try {
        const storage = window.localStorage || null;
        const payload = {
            lat: lastMapView && Number.isFinite(lastMapView.lat) ? lastMapView.lat : null,
            lon: lastMapView && Number.isFinite(lastMapView.lon) ? lastMapView.lon : null,
            zoom: Number.isFinite(lastMapZoom) ? lastMapZoom : (lastMapView && Number.isFinite(lastMapView.zoom) ? lastMapView.zoom : null),
            orientationMode,
            followUserEnabled,
            bearingDeg: mapBearingDeg,
            userLat: Array.isArray(lastUserLatLng) && isUsableUserLatLng(lastUserLatLng[0], lastUserLatLng[1]) ? lastUserLatLng[0] : null,
            userLon: Array.isArray(lastUserLatLng) && isUsableUserLatLng(lastUserLatLng[0], lastUserLatLng[1]) ? lastUserLatLng[1] : null,
        };
        const raw = JSON.stringify(payload);
        window.__gs26_ground_map_state_json = raw;
        if (storage) {
            storage.setItem(MAP_STATE_STORAGE_KEY, raw);
        }
    } catch (e) {
    }
}

function persistMapStateSoon() {
    const now = Date.now();
    if (now - lastPersistedMapStateAtMs < 1000) return;
    lastPersistedMapStateAtMs = now;
    persistMapState();
}

loadPersistedMapState();

function rememberMapView() {
    if (usingRasterFallback()) {
        rememberRasterFallbackView();
        return;
    }
    if (!groundMap) return;
    const center = groundMap.getCenter();
    const zoom = groundMap.getZoom();
    const preservePendingZoom = Number.isFinite(pendingRestoreZoom) && pendingRestoreZoom > zoom && Number.isFinite(currentMaxZoom) && zoom >= currentMaxZoom - 0.001;
    if (!preservePendingZoom) {
        lastMapZoom = zoom;
        pendingRestoreZoom = null;
    }
    lastMapView = {
        lat: center.lat, lon: center.lng, zoom: preservePendingZoom ? pendingRestoreZoom : zoom,
    };
    mapBearingDeg = normalizeAngle(groundMap.getBearing());
    syncWindowMapControlState();
}

function pointDataKey(latLng) {
    if (!Array.isArray(latLng)) return SOURCE_EMPTY_KEY;
    return `${Number(latLng[0]).toFixed(6)},${Number(latLng[1]).toFixed(6)}`;
}

function guideLineDataKey(rocketLatLng, userLatLng) {
    if (!Array.isArray(rocketLatLng) || !Array.isArray(userLatLng)) return SOURCE_EMPTY_KEY;
    return `${pointDataKey(userLatLng)}|${pointDataKey(rocketLatLng)}`;
}

function currentUserVisualOrLastLatLng() {
    return currentUserMarkerVisualLatLng() || userMarkerDisplayedLatLng || lastUserLatLng;
}

function currentUserAnchorLatLng() {
    const latLng = currentUserMarkerVisualLatLng() || userMarkerDisplayedLatLng || lastUserLatLng || null;
    return Array.isArray(latLng) && isUsableUserLatLng(latLng[0], latLng[1]) ? latLng : null;
}

function headingDataKey(latLng, bearingDeg) {
    if (!Array.isArray(latLng) || !Number.isFinite(bearingDeg)) return SOURCE_EMPTY_KEY;
    return `${pointDataKey(latLng)}|${normalizeAngle(bearingDeg).toFixed(0)}`;
}

function syncWindowMapControlState() {
    try {
        window.__gs26_follow_user_enabled = followUserEnabled ? "true" : "false";
        window.__gs26_follow_user_enable_guard_until = followEnableGuardUntilMs;
        window.__gs26_map_orientation_mode = orientationMode;
        window.__gs26_map_bearing_deg = mapBearingDeg;
    } catch (e) {
    }
}

function effectiveMaxNativeZoomFor(configMaxNativeZoom, tilesUrl) {
    const configured = clampMaxNativeZoom(configMaxNativeZoom);
    if (!tileCacheEnabled()) return configured;
    const cached = loadPersistedMaxNativeZoom(tilesUrl || currentTilesUrl);
    if (Number.isFinite(cached)) {
        return Math.max(configured, cached);
    }
    return configured;
}

function tileRangeKeyForBounds(bounds, zoom, bufferTiles = 0) {
    if (!bounds) return "";
    const z = Math.max(effectiveMinZoom(), Math.floor(Number(zoom) || effectiveMinZoom()));
    const nw = latLonToTileXY(bounds.getNorth(), bounds.getWest(), z);
    const se = latLonToTileXY(bounds.getSouth(), bounds.getEast(), z);
    const scale = Math.pow(2, z);
    const buffer = Math.max(0, Math.floor(Number(bufferTiles) || 0));
    const xMin = Math.max(0, Math.min(nw.x, se.x) - buffer);
    const xMax = Math.min(scale - 1, Math.max(nw.x, se.x) + buffer);
    const yMin = Math.max(0, Math.min(nw.y, se.y) - buffer);
    const yMax = Math.min(scale - 1, Math.max(nw.y, se.y) + buffer);
    return `${z}:${xMin}:${yMin}:${xMax}:${yMax}`;
}

function scheduleTileZoomDiscovery() {
    return;
}

