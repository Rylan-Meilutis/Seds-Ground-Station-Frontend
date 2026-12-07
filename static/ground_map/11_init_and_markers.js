/**
 * A drag or a long press on the map pans or zooms it; it never starts a text selection or drags
 * the canvas or a marker image (WKWebView selects and highlights the whole map otherwise). Only
 * inside the map (the map stage, the 2D map, the 3D view): text elsewhere stays selectable. The
 * CSS side is MAP_CHROME_CSS (user-select, touch callout, tap highlight).
 */
const MAP_NO_SELECT_SELECTOR = ".gs26-map-stage, #ground-map, #gs26-map-3d";
function mapNoSelectTarget(target) {
    const el = target && (target.nodeType === 1 ? target : target.parentElement);
    return !!(el && typeof el.closest === "function" && el.closest(MAP_NO_SELECT_SELECTOR));
}
function installMapNoSelectOnce() {
    if (window.__gs26MapNoSelect || typeof document === "undefined" || typeof document.addEventListener !== "function") return;
    window.__gs26MapNoSelect = true;
    for (const type of ["selectstart", "dragstart"]) {
        document.addEventListener(type, event => {
            if (mapNoSelectTarget(event.target)) event.preventDefault();
        }, true);
    }
}

function initGroundMap(tilesUrl, centerLat, centerLon, zoom, maxNativeZoom, assetTitle) {
    logMapRuntimeBoundary("initGroundMap:start", {
        tilesUrl, zoom, maxNativeZoom,
    });
    startMapMainThreadWatchdog("initGroundMap");
    mapInitTrace = [];
    pushMapTrace("initGroundMap:start");
    installMapRuntimeGuardsOnce();
    installMapNoSelectOnce();
    logMapRuntimeBoundary("initGroundMap:after-runtime-guards");
    pushMapTrace("initGroundMap:runtime-guards");
    ensureMarkerStylesOnce();
    logMapRuntimeBoundary("initGroundMap:after-marker-styles");
    pushMapTrace("initGroundMap:marker-styles");
    setTimeout(() => {
        requestPersistentTileStorage();
    }, 0);
    initCompassOnce();
    logMapRuntimeBoundary("initGroundMap:after-compass");
    pushMapTrace("initGroundMap:compass");
    if (window.__gs26_prefer_raster_map !== true && !shouldUseNativeTileTemplate(tilesUrl)) {
        ensureMapProtocolOnce();
        logMapRuntimeBoundary("initGroundMap:after-protocol-ready");
        pushMapTrace("initGroundMap:protocol-ready");
    }
    mapInitStartedAtMs = Date.now();
    if (Number.isFinite(Number(centerLat)) && Number.isFinite(Number(centerLon))) {
        configuredDefaultMapView = {lat: Number(centerLat), lon: Number(centerLon), zoom: Number(zoom)};
    }
    mapInitTimingLogged = false;
    firstTileTimingLogged = false;
    logMapInitTiming("init");
    pushMapTrace("initGroundMap:timing-reset");
    if (groundMap) {
        rememberMapView();
        persistMapState();
        logMapRuntimeBoundary("initGroundMap:after-persist-existing-map");
        pushMapTrace("initGroundMap:persist-existing-map");
    } else {
        loadPersistedMapState();
        logMapRuntimeBoundary("initGroundMap:after-load-persisted-state");
        pushMapTrace("initGroundMap:load-persisted-state");
    }

    const previousTilesUrl = currentTilesUrl;
    const nextConfiguredMaxNativeZoom = clampMaxNativeZoom(maxNativeZoom);
    const nextConfiguredMaxDisplayZoom = clampMaxDisplayZoom(Number(window.__gs26_max_display_zoom), nextConfiguredMaxNativeZoom);
    let nextMaxNativeZoom = effectiveMaxNativeZoomFor(nextConfiguredMaxNativeZoom, tilesUrl);
    let nextMaxZoom = Math.max(DEFAULT_SAFE_MIN_ZOOM, nextConfiguredMaxDisplayZoom, nextMaxNativeZoom + DEFAULT_MAX_OVERZOOM_DELTA);
    trackedAssetLabel = assetTitle || trackedAssetTitle();
    currentTilesUrl = tilesUrl;
    configuredMaxNativeZoom = nextConfiguredMaxNativeZoom;
    configuredMaxDisplayZoom = nextConfiguredMaxDisplayZoom;
    currentMaxNativeZoom = nextMaxNativeZoom;
    currentMaxZoom = nextMaxZoom;
    currentMinZoom = DEFAULT_SAFE_MIN_ZOOM;
    currentPrefetchKey = null;
    if (previousTilesUrl && previousTilesUrl !== tilesUrl) {
        invalidateTileCachesForUrlChange();
        pushMapTrace("initGroundMap:invalidate-url-caches");
    }

    const container = document.getElementById("ground-map");
    if (!container) {
        logMapRuntimeBoundary("initGroundMap:no-container");
        pushMapTrace("initGroundMap:no-container");
        return;
    }
    logMapRuntimeBoundary("initGroundMap:container-ready");
    pushMapTrace("initGroundMap:container-ready");

    const desiredZoom = Number.isFinite(pendingRestoreZoom) ? pendingRestoreZoom : (Number.isFinite(lastMapZoom) ? lastMapZoom : (lastMapView && Number.isFinite(lastMapView.zoom) ? lastMapView.zoom : zoom));
    usePersistedCachedZoomForStartup(tilesUrl, desiredZoom);
    promoteNativeZoomForDisplayZoom(desiredZoom, tilesUrl);
    if (Number.isFinite(desiredZoom) && desiredZoom > currentMaxZoom) {
        currentMaxZoom = Math.min(MAX_DISPLAY_ZOOM_LIMIT, desiredZoom);
    }
    const clampedZoom = Math.min(currentMaxZoom, Math.max(effectiveMinZoom(), desiredZoom));
    if (Number.isFinite(pendingRestoreZoom) && pendingRestoreZoom <= currentMaxZoom) {
        pendingRestoreZoom = null;
        lastMapZoom = clampedZoom;
    } else if (!Number.isFinite(pendingRestoreZoom)) {
        lastMapZoom = clampedZoom;
    }
    const startCenter = lastMapView ? [lastMapView.lon, lastMapView.lat] : [centerLon, centerLat];
    const startBearing = orientationMode === "north" ? 0 : mapBearingDeg;
    logMapRuntimeBoundary("initGroundMap:computed-start-state", {
        clampedZoom, useNativeTemplate: shouldUseNativeTileTemplate(currentTilesUrl),
    });
    pushMapTrace("initGroundMap:computed-start-state", {
        desiredZoom, clampedZoom, usingNativeTiles: shouldUseNativeTileTemplate(currentTilesUrl),
    });

    if (window.__gs26_prefer_raster_map === true) {
        if (groundMap) {
            try { groundMap.remove(); } catch (_) {}
            groundMap = null;
            window.__gs26_ground_map = null;
        }
        activateRasterFallback("Native ARM Linux 2D compatibility renderer", startCenter[1], startCenter[0], clampedZoom);
        finishMapFirstPaintGate("native-raster-renderer");
        return;
    }

    if (usingRasterFallback()) {
        activateRasterFallback(rasterFallbackReason, startCenter[1], startCenter[0], clampedZoom);
        finishMapFirstPaintGate("raster-fallback-active");
        return;
    }

    const needsFullRecreate = !!groundMap && (previousTilesUrl !== tilesUrl);
    persistMaxNativeZoom(tilesUrl, currentMaxNativeZoom);

    if (!needsFullRecreate && groundMap && groundMap.getContainer && groundMap.getContainer() === container) {
        logMapRuntimeBoundary("initGroundMap:maplibre-reuse:start");
        pushMapTrace("initGroundMap:reuse-maplibre");
        groundMap.resize();
        groundMap.setMaxZoom(currentMaxZoom);
        updateZoomControlAppearance();
        if (!mapCameraAlreadyAt(startCenter, clampedZoom, startBearing)) {
            markInternalCameraUpdate(250);
            groundMap.jumpTo({
                center: startCenter, zoom: clampedZoom, bearing: startBearing,
            });
        }
        rememberMapView();
        applyMapOrientation();
        applyPendingCenterIfPossible();
        applyFollowUserIfPossible();
        scheduleTileZoomDiscovery();
        logMapRuntimeBoundary("initGroundMap:maplibre-reuse:complete");
        pushMapTrace("initGroundMap:reuse-maplibre-complete");
        return;
    }

    if (groundMap) {
        logMapRuntimeBoundary("initGroundMap:remove-existing-map");
        pushMapTrace("initGroundMap:remove-existing-map");
        try {
            groundMap.remove();
        } catch (e) {
        }
        groundMap = null;
        window.__gs26_ground_map = null;
    }
    resetMapObjects({clearTileRuntimeCache: previousTilesUrl && previousTilesUrl !== currentTilesUrl});
    userAutoCenterDone = false;
    stationAutoCenterDone = false;
    mapMovedByViewer = false;
    scheduleCachedZoomDiscoveryAfterStartup(currentTilesUrl);
    if (!shouldUseNativeTileTemplate(currentTilesUrl)) {
        logMapRuntimeBoundary("initGroundMap:first-paint-gate:start");
        pushMapTrace("initGroundMap:first-paint-gate:start");
        startMapFirstPaintGate(clampedZoom);
        renderAfterStartupCacheWarm(warmInitialMapTilesFromCache(currentTilesUrl, startCenter, clampedZoom, container));
    } else {
        logMapRuntimeBoundary("initGroundMap:first-paint-gate:skip");
        pushMapTrace("initGroundMap:first-paint-gate:skip");
        finishMapFirstPaintGate("browser-direct-tiles");
    }

    let maplibre = null;
    try {
        logMapRuntimeBoundary("initGroundMap:maplibre-ctor:pre-get");
        pushMapTrace("initGroundMap:maplibre-ctor:start");
        maplibre = getMapLibre();
        logMapRuntimeBoundary("initGroundMap:maplibre-ctor:pre-new");
        groundMap = new maplibre.Map({
            container,
            style: makeMapStyle(currentTilesUrl, currentMaxNativeZoom),
            center: startCenter,
            zoom: clampedZoom,
            bearing: startBearing,
            minZoom: effectiveMinZoom(),
            maxZoom: currentMaxZoom,
            dragRotate: true,
            dragPan: true,
            scrollZoom: true,
            doubleClickZoom: true,
            boxZoom: false,
            // Gestures as in Google Maps / Apple Maps and the 3D view (map-3d.js): one finger pans
            // with a fling, a pinch zooms about the fingers and turns past a deliberate twist, two
            // fingers sliding up or down tilt, double tap zooms in, a two-finger tap zooms out and a
            // double tap held zooms while dragging; right- or Ctrl-drag turns and tilts.
            touchZoomRotate: true,
            touchPitch: true,
            pitchWithRotate: true,
            maxPitch: MAP_MAX_PITCH_DEG,
            attributionControl: false,
            cooperativeGestures: false,
            renderWorldCopies: false,
            fadeDuration: 0,
            refreshExpiredTiles: false,
        });
        logMapRuntimeBoundary("initGroundMap:maplibre-ctor:post-new");
        skipRedundantClippingMaskPass(groundMap);
        // Built under the 3D view or off screen: it draws once it shows.
        if (!mapRuntimeActive) setGroundMapPaintPaused(groundMap, true);
        pushMapTrace("initGroundMap:maplibre-ctor:done");
    } catch (error) {
        logMapRuntimeBoundary("initGroundMap:maplibre-ctor:error", {
            error: String(error && (error.message || error) || ""),
        });
        pushMapTrace("initGroundMap:maplibre-ctor:error", {
            error: String(error && (error.message || error) || ""),
        });
        reportMapRuntimeError("map construction failed", error);
        finishMapFirstPaintGate("map-construction-error");
        groundMap = null;
        window.__gs26_ground_map = null;
        activateRasterFallback(
            "MapLibre GL failed to initialize. Switched to raster fallback mode.",
            startCenter[1],
            startCenter[0],
            clampedZoom,
        );
        return;
    }
    groundMap.invalidateSize = () => {
        try {
            groundMap.resize();
        } catch (e) {
        }
    };
    logMapRuntimeBoundary("initGroundMap:after-maplibre-wrap");
    if (groundMap.dragPan && !groundMap.dragPan.isEnabled()) {
        groundMap.dragPan.enable();
    }
    if (groundMap.scrollZoom && !groundMap.scrollZoom.isEnabled()) {
        groundMap.scrollZoom.enable();
    }
    if (groundMap.touchZoomRotate && typeof groundMap.touchZoomRotate.enable === "function") {
        groundMap.touchZoomRotate.enable();
        if (typeof groundMap.touchZoomRotate.enableRotation === "function") {
            groundMap.touchZoomRotate.enableRotation();
        }
    }
    if (groundMap.touchPitch && typeof groundMap.touchPitch.enable === "function") {
        groundMap.touchPitch.enable();
    }
    addOverlayControls();
    logMapRuntimeBoundary("initGroundMap:after-addOverlayControls");
    pushMapTrace("initGroundMap:add-overlay-controls");
    updateZoomControlAppearance();
    installMapHooks();
    logMapRuntimeBoundary("initGroundMap:after-installMapHooks");
    pushMapTrace("initGroundMap:install-map-hooks");
    installCustomGestureHooks();
    logMapRuntimeBoundary("initGroundMap:after-installCustomGestureHooks");
    pushMapTrace("initGroundMap:install-gesture-hooks");
    rememberMapView();
    window.__gs26_ground_map = groundMap;
    syncRequestedMapControlState();

    if (Array.isArray(userMarkerDisplayedLatLng)) {
        userMarkerDisplayedLatLng = [userMarkerDisplayedLatLng[0], userMarkerDisplayedLatLng[1]];
    } else if (lastUserLatLng) {
        userMarkerDisplayedLatLng = [lastUserLatLng[0], lastUserLatLng[1]];
    }

    syncOverlaySourcesNow();

    applyPendingCenterIfPossible();
    applyFollowUserIfPossible();
    maybeAutoCenterOnUser();
    applyMapOrientation();
    updateCenterControlAppearance();
    logMapRuntimeBoundary("initGroundMap:complete");
    pushMapTrace("initGroundMap:complete");
}

function applyGroundMapMarkers(rLat, rLon, uLat, uLon) {
    if (markerSyncTimer != null) {
        clearTimeout(markerSyncTimer);
        markerSyncTimer = null;
    }
    markerSyncTimer = null;
    pendingMarkerSync = null;
    lastMarkerSyncAtMs = Date.now();

    const hasRocket = isUsableLatLng(rLat, rLon);
    const hasUser = isUsableLatLng(uLat, uLon);

    if (hasRocket) {
        lastRocketLatLng = [rLat, rLon];
        prefetchRocketLatLng = [rLat, rLon];
    } else {
        lastRocketLatLng = null;
        prefetchRocketLatLng = null;
        rocketGpsStability = null;
        try {
            delete window.__gs26_rocket_lat;
            delete window.__gs26_rocket_lon;
        } catch (e) {
            window.__gs26_rocket_lat = NaN;
            window.__gs26_rocket_lon = NaN;
        }
    }
    if (hasUser) {
        lastUserLatLng = [uLat, uLon];
        prefetchUserLatLng = [uLat, uLon];
        try {
            window.__gs26_user_lat = uLat;
            window.__gs26_user_lon = uLon;
        } catch (e) {
        }
    } else {
        prefetchUserLatLng = null;
    }
    publishTilePrefetchContextState();
    if (usingRasterFallback()) {
        renderRasterFallbackMap();
    }
    if (!groundMap) {
        if (hasRocket || hasUser) {
            scheduleTrackingTilePrefetch();
        }
        return;
    }

    if (hasUser) {
        let userMarkerCreated = false;
        if (!userMarkerHasLiveFix || !Array.isArray(userMarkerDisplayedLatLng)) {
            const seedUserLatLng = lastUserLatLng;
            resetUserMotionSmoothing(seedUserLatLng);
            userMarkerHasLiveFix = true;
            userMarkerCreated = true;
        } else {
            animateUserMarkerTo(lastUserLatLng);
        }
        syncRequestedMapControlState();
        if (userMarkerCreated && followUserEnabled) {
            applyFollowUserIfPossible();
        }
    }

    scheduleOverlaySourceSync();
    persistMapStateSoon();
    applyPendingCenterIfPossible();
    if (hasUser || hasRocket) {
        maybeAutoCenterOnUser();
    }
    applyMapOrientation();
    if (hasRocket || hasUser) {
        scheduleTileZoomDiscovery();
        scheduleTrackingTilePrefetch();
    }
}

function updateGroundMapMarkers(rLat, rLon, uLat, uLon) {
    const hasRocketInput = isUsableLatLng(rLat, rLon);
    const nextRocket = hasRocketInput ? stabilizeLatLng("rocket", rLat, rLon) : null;
    if (!hasRocketInput) {
        rocketGpsStability = null;
    }
    const nextUser = stabilizeLatLng("user", uLat, uLon);
    prefetchRocketLatLng = nextRocket ? [nextRocket[0], nextRocket[1]] : null;
    prefetchUserLatLng = nextUser ? [nextUser[0], nextUser[1]] : null;
    publishTilePrefetchContextState();
    refreshTilePrefetchEstimate();
    pendingMarkerSync = [nextRocket ? nextRocket[0] : NaN, nextRocket ? nextRocket[1] : NaN, nextUser ? nextUser[0] : NaN, nextUser ? nextUser[1] : NaN,];
    if (!hasRocketInput) {
        const args = pendingMarkerSync;
        applyGroundMapMarkers(args[0], args[1], args[2], args[3]);
        return;
    }
    const now = Date.now();
    const delayMs = Math.max(0, MARKER_SYNC_MIN_INTERVAL_MS - (now - lastMarkerSyncAtMs));
    if (delayMs <= 0) {
        const args = pendingMarkerSync;
        applyGroundMapMarkers(args[0], args[1], args[2], args[3]);
        return;
    }
    if (markerSyncTimer != null) return;
    markerSyncTimer = setTimeout(safeMapCallback("marker sync timer", () => {
        const args = pendingMarkerSync;
        if (!args) {
            markerSyncTimer = null;
            return;
        }
        applyGroundMapMarkers(args[0], args[1], args[2], args[3]);
    }), delayMs);
}

/// Lines every "nice" step so about GRATICULE_TARGET_LINES cross the view.
function graticuleFeatures(west, south, east, north) {
    const span = Math.max(east - west, north - south);
    if (!Number.isFinite(span) || span <= 0) return [];
    let step = GRATICULE_STEPS_DEG[GRATICULE_STEPS_DEG.length - 1];
    for (const candidate of GRATICULE_STEPS_DEG) {
        if (span / candidate >= GRATICULE_TARGET_LINES) {
            step = candidate;
            break;
        }
    }
    const features = [];
    const s = Math.max(-85, south - step), n = Math.min(85, north + step);
    const w = Math.max(-180, west - step), e = Math.min(180, east + step);
    for (let lon = Math.ceil(w / step) * step; lon <= e && features.length < 200; lon += step) {
        features.push({type: "Feature", properties: {}, geometry: {type: "LineString", coordinates: [[lon, s], [lon, n]]}});
    }
    for (let lat = Math.ceil(s / step) * step; lat <= n && features.length < 400; lat += step) {
        features.push({type: "Feature", properties: {}, geometry: {type: "LineString", coordinates: [[w, lat], [e, lat]]}});
    }
    return features;
}

function updateGraticule() {
    if (!groundMap || typeof groundMap.getSource !== "function") return;
    try {
        const source = groundMap.getSource(GRATICULE_SOURCE_ID);
        if (!source || typeof source.setData !== "function") return;
        const b = groundMap.getBounds();
        source.setData({type: "FeatureCollection", features: graticuleFeatures(b.getWest(), b.getSouth(), b.getEast(), b.getNorth())});
    } catch (e) {
    }
}

/// The pad, else the GroundStation, else the RRLS: where the map opens while
/// neither the rocket nor the viewer has a fix.
function stationAutoCenterLatLng() {
    for (const role of ["pad", "gs", "rrls"]) {
        const station = (Array.isArray(stationMarkers) ? stationMarkers : []).find(s => s && s.role === role);
        if (station && isUsableLatLng(station.latLng[0], station.latLng[1])) return station.latLng;
    }
    return null;
}

/// Centre once on what the map is for, unless follow mode is on or the viewer
/// moved the map since it opened: the tracked target's first fix (the rocket),
/// else the viewer's position. Without either it centres on the pad (or a
/// station) instead, once, and the viewer's first real fix still centres on
/// the viewer. A map left at the station's default view (map_config) while
/// the rocket is elsewhere showed none of the flight, and the 3D view, which
/// takes the 2D map's view, showed it nowhere either.
function maybeAutoCenterOnUser() {
    if (userAutoCenterDone || mapMovedByViewer || followUserEnabled) return;
    if (Array.isArray(lastRocketLatLng) && isUsableLatLng(lastRocketLatLng[0], lastRocketLatLng[1])) {
        if (!usingRasterFallback() && !groundMap) return;
        // The target's fix: the viewer's own fix no longer moves the map.
        userAutoCenterDone = true;
        centerGroundMapOn(lastRocketLatLng[0], lastRocketLatLng[1]);
        return;
    }
    const hasUser = Array.isArray(lastUserLatLng) && isUsableUserLatLng(lastUserLatLng[0], lastUserLatLng[1]);
    const station = hasUser || stationAutoCenterDone ? null : stationAutoCenterLatLng();
    if (!hasUser && !station) return;
    if (!hasUser) {
        if (!usingRasterFallback() && !groundMap) return;
        stationAutoCenterDone = true;
        centerGroundMapOn(station[0], station[1]);
        return;
    }
    const [lat, lon] = lastUserLatLng;
    if (usingRasterFallback()) {
        userAutoCenterDone = true;
        centerGroundMapOn(lat, lon);
        return;
    }
    if (!groundMap) return;
    userAutoCenterDone = true;
    try {
        const zoom = Number(groundMap.getZoom());
        const target = Math.min(Number.isFinite(currentMaxZoom) ? currentMaxZoom : USER_AUTO_CENTER_ZOOM, Math.max(Number.isFinite(zoom) ? zoom : effectiveMinZoom(), USER_AUTO_CENTER_ZOOM));
        markInternalCameraUpdate(250);
        groundMap.jumpTo({center: [lon, lat], zoom: target, bearing: mapBearingDeg});
        rememberMapView();
        persistMapStateSoon();
        updateGraticule();
        scheduleTileZoomDiscovery();
    } catch (e) {
    }
}

function centerGroundMapOn(lat, lon) {
    if (usingRasterFallback()) {
        rasterFallbackCenterLat = clampLat(Number(lat));
        rasterFallbackCenterLon = clampLon(Number(lon));
        renderRasterFallbackMap();
        return;
    }
    if (!groundMap) return;
    markInternalCameraUpdate(250);
    groundMap.jumpTo({
        center: [lon, lat], bearing: mapBearingDeg,
    });
    rememberMapView();
    scheduleTileZoomDiscovery();
}

function getLastUserLatLng() {
    if (!Array.isArray(lastUserLatLng) || !isUsableUserLatLng(lastUserLatLng[0], lastUserLatLng[1])) {
        return null;
    }
    return {lat: lastUserLatLng[0], lon: lastUserLatLng[1]};
}

function setGroundMapPrefetchContext(tilesUrl, maxNativeZoom, rocketLat, rocketLon, userLat, userLon) {
    const nextTilesUrl = String(tilesUrl || "").trim();
    if (nextTilesUrl) {
        currentTilesUrl = nextTilesUrl;
        window.__gs26_tiles_url = nextTilesUrl;
    }

    // The Dashboard passes null (no zoom of its own): Number(null) is 0, which
    // would reset the station's highest zoom to the minimum and persist that.
    const nextMaxNativeZoom = maxNativeZoom == null || maxNativeZoom === "" ? NaN : Number(maxNativeZoom);
    if (Number.isFinite(nextMaxNativeZoom)) {
        currentMaxNativeZoom = clampMaxNativeZoom(nextMaxNativeZoom);
        window.__gs26_max_native_zoom = currentMaxNativeZoom;
        persistMaxNativeZoom(effectivePrefetchTilesUrl(), currentMaxNativeZoom);
    }

    // This boundary receives numeric fixes or null from the Dashboard. Never
    // turn absent/non-number values into a fix through Number(null/"") === 0.
    // Numeric (0, 0) is no fix either (isUsableLatLng).
    const stableRocket = isUsableLatLng(rocketLat, rocketLon)
        ? stabilizeLatLng("rocket", rocketLat, rocketLon) : null;
    const stableUser = isUsableUserLatLng(userLat, userLon)
        ? stabilizeLatLng("user", userLat, userLon) : null;
    prefetchRocketLatLng = stableRocket ? [stableRocket[0], stableRocket[1]] : null;
    prefetchUserLatLng = stableUser ? [stableUser[0], stableUser[1]] : null;
    if (stableRocket) {
        lastRocketLatLng = [stableRocket[0], stableRocket[1]];
    }
    if (stableUser) {
        lastUserLatLng = [stableUser[0], stableUser[1]];
    }
    publishTilePrefetchContextState();
    refreshTilePrefetchEstimate();

    if (stableUser) {
        scheduleTrackingTilePrefetch();
    }
    if (stableRocket || stableUser) {
        // Cheap when nothing changed; a moved pad or operator plans again.
        scheduleHighResTilePrefetch();
    }
    if (usingRasterFallback()) {
        renderRasterFallbackMap();
    }
}

// ---------------------------------------------------------------------------
// Map overlays (CONTRACT: MapOverlay). Providers ("flight_plan", "los",
// "search", ...) each own a list of overlays; the merged list is published as
// window.__gs26_map_overlays with a "gs26-map-overlays" event so the 3D view
// can draw the same data. The 2D map draws them from its own GeoJSON source;
// labels are DOM markers because the style carries no glyphs.
// ---------------------------------------------------------------------------
const MAP_OVERLAYS_SOURCE_ID = "gs26-map-overlays-source";
const MAP_OVERLAYS_AREA_FILL_LAYER_ID = "gs26-map-overlays-area-fill";
const MAP_OVERLAYS_AREA_CASING_LAYER_ID = "gs26-map-overlays-area-casing";
const MAP_OVERLAYS_AREA_LINE_LAYER_ID = "gs26-map-overlays-area-line";
const MAP_OVERLAYS_AREA_DASH_LAYER_ID = "gs26-map-overlays-area-dash";
const MAP_OVERLAYS_TRACK_LAYER_ID = "gs26-map-overlays-track";
const MAP_OVERLAYS_TRACK_DASH_LAYER_ID = "gs26-map-overlays-track-dash";
const MAP_OVERLAYS_MARKER_LAYER_ID = "gs26-map-overlays-marker";
const MAP_OVERLAY_ROLE_AREA = "ov-area";
const MAP_OVERLAY_ROLE_TRACK = "ov-track";
const MAP_OVERLAY_ROLE_MARKER = "ov-marker";
const MAP_OVERLAY_MAX_OVERLAYS = 32;
const MAP_OVERLAY_MAX_TRACKS = 64;
const MAP_OVERLAY_MAX_POINTS = 5000;
const MAP_OVERLAY_MAX_MARKERS = 64;
const MAP_OVERLAY_MAX_AREAS = 32;
const MAP_OVERLAY_MAX_RING = 512;
const MAP_OVERLAY_PHASE_COLORS = {
    pad: "#94a3b8", boost: "#f97316", coast: "#facc15", apogee: "#ffffff",
    drogue: "#38bdf8", main: "#22c55e", landed: "#a78bfa", unknown: "#64748b",
};
const MAP_OVERLAY_LOS_COLOR = "#f472b6";
const MAP_OVERLAY_PLAN_AREA_COLOR = "#a78bfa";
// The landing area (the plan's and the live predictor's ellipse and landing point), shared with the
// 3D map (map-3d.js LANDING_*; tests/map-3d.test.mjs checks both and their contrast): a light
// lavender outline and point over a dark casing (one of the two stands out on any imagery, light
// or dark, and on the legends' light and dark panels), the area tinted in a deeper purple.
const MAP_OVERLAY_LANDING_COLOR = "#d8b4fe", MAP_OVERLAY_LANDING_FILL = "#a855f7", MAP_OVERLAY_LANDING_CASING = "#0f172a";
const MAP_OVERLAY_SEARCH_COVERED_COLOR = "#22c55e";
const MAP_OVERLAY_SEARCH_UNCOVERED_COLOR = "#ef4444";
const MAP_OVERLAY_SEARCHER_COLORS = ["#0ea5e9", "#eab308", "#ec4899", "#14b8a6", "#f97316", "#8b5cf6"];
const mapOverlayProviders = new Map();
let mapOverlayLabelMap = null;
let mapOverlaySyncedKey = "";

