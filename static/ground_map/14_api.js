(function pinGroundStation26() {
    const api = (window.GS26 = window.GS26 || {});
    setStoredTileCacheUsageBytes(storedTileCacheUsageBytes());

    api.initGroundMap = safeMapCallback("api initGroundMap", initGroundMap);
    api.updateGroundMapMarkers = safeMapCallback("api updateGroundMapMarkers", updateGroundMapMarkers);
    api.pushGroundMapUserFix = safeMapCallback("api pushGroundMapUserFix", pushGroundMapUserFix);
    api.setGroundMapDistanceUnits = safeMapCallback("api setGroundMapDistanceUnits", setGroundMapDistanceUnits);
    api.setGroundMapStations = safeMapCallback("api setGroundMapStations", setGroundMapStations);
    api.setGroundMapSimTrack = safeMapCallback("api setGroundMapSimTrack", setGroundMapSimTrack);
    api.centerGroundMapOn = safeMapCallback("api centerGroundMapOn", centerGroundMapOn);
    api.getLastUserLatLng = safeMapCallback("api getLastUserLatLng", getLastUserLatLng);
    api.scheduleHighResTilePrefetch = safeMapCallback("api scheduleHighResTilePrefetch", scheduleHighResTilePrefetch);
    api.prefetchGroundMapTiles = safeMapCallback("api prefetchGroundMapTiles", prefetchGroundMapTilesNow);
    api.setGroundMapPrefetchContext = safeMapCallback("api setGroundMapPrefetchContext", setGroundMapPrefetchContext);
    api.setGroundMapStationLink = safeMapCallback("api setGroundMapStationLink", setGroundMapStationLink);
    api.setGroundMapFollowUser = safeMapCallback("api setGroundMapFollowUser", setGroundMapFollowUser);
    api.setGroundMapOrientationMode = safeMapCallback("api setGroundMapOrientationMode", setGroundMapOrientationMode);
    api.disableFollowUserFromMapInteraction = safeMapCallback("api disableFollowUserFromMapInteraction", disableFollowUserFromMapInteraction);
    api.adjustGroundMapBearing = safeMapCallback("api adjustGroundMapBearing", adjustGroundMapBearing);
    api.setGroundMapBearing = safeMapCallback("api setGroundMapBearing", setGroundMapBearing);
    api.syncRequestedMapControlState = safeMapCallback("api syncRequestedMapControlState", syncRequestedMapControlState);
    api.initCompassOnce = safeMapCallback("api initCompassOnce", initCompassOnce);
    api.handleOrientation = safeMapCallback("api handleOrientation", handleOrientation);
    api.getMapLibre = getMapLibre;
    api.normalizeAngle = normalizeAngle;
    api.shortestAngleDiff = shortestAngleDiff;
    api.setTileCacheEnabled = safeMapCallback("api setTileCacheEnabled", (enabled) => {
        const nextEnabled = enabled === true;
        window.__gs26_tile_cache_enabled = nextEnabled;
        window.__gs26_tile_cache_disabled = !nextEnabled;
        try {
            if (window.localStorage) {
                window.localStorage.setItem("gs26_tile_cache_enabled", nextEnabled ? "on" : "off");
            }
        } catch (e) {
        }
        if (!nextEnabled) {
            clearTileRuntimeCaches();
            stopTrackingTilePrefetch();
            suppressHighResPrefetch(60_000);
        }
    });
    api.setCacheBudgetBytes = safeMapCallback("api setCacheBudgetBytes", (bytes) => {
        const nextBytes = Number(bytes);
        if (!Number.isFinite(nextBytes) || nextBytes <= 0) return;
        window.__gs26_cache_budget_bytes = Math.max(1, nextBytes);
        try {
            if (window.localStorage) {
                window.localStorage.setItem("gs_cache_budget_mb", String(Math.round(window.__gs26_cache_budget_bytes / 1024 / 1024)));
            }
        } catch (e) {
        }
        refreshTilePrefetchEstimate({sampleTileSize: true});
    });
    api.clearGroundMapTileCaches = safeMapCallback("api clearGroundMapTileCaches", clearAllGroundMapTileCaches);
    api.ensureMarkerStylesOnce = ensureMarkerStylesOnce;
    api.rememberMapView = safeMapCallback("api rememberMapView", rememberMapView);
    api.updateUserMarkerRotation = safeMapCallback("api updateUserMarkerRotation", updateUserMarkerRotation);
    api.setGroundMapUserHeading = safeMapCallback("api setGroundMapUserHeading", setGroundMapUserHeading);
    api.setGroundMapRuntimeActive = safeMapCallback("api setGroundMapRuntimeActive", setGroundMapRuntimeActive);
    api.applyMapOrientation = safeMapCallback("api applyMapOrientation", applyMapOrientation);
    api.syncRocketGuideLine = safeMapCallback("api syncRocketGuideLine", syncRocketGuideLine);
    api.reloadPersistedMapState = safeMapCallback("api reloadPersistedMapState", loadPersistedMapState);
    window.__gs26_reload_persisted_map_state = api.reloadPersistedMapState;
    window.setGroundMapRuntimeActive = api.setGroundMapRuntimeActive;
    api.setGroundMapCovered = safeMapCallback("api setGroundMapCovered", setGroundMapCovered);
    window.setGroundMapCovered = api.setGroundMapCovered;
    api.releaseDetachedGroundMap = safeMapCallback("api releaseDetachedGroundMap", releaseDetachedGroundMap);
    window.releaseDetachedGroundMap = api.releaseDetachedGroundMap;
    api.getGroundMapViewState = safeMapCallback("api getGroundMapViewState", getGroundMapViewState);
    api.applyGroundMapViewState = safeMapCallback("api applyGroundMapViewState", applyGroundMapViewState);
    window.getGroundMapViewState = api.getGroundMapViewState;
    window.applyGroundMapViewState = api.applyGroundMapViewState;

    api.state = api.state || {};
    Object.assign(api.state, {
        NA_BOUNDS, MIN_ZOOM, DEFAULT_MAX_NATIVE_ZOOM, get groundMap() {
            return groundMap;
        }, get lastRocketLatLng() {
            return lastRocketLatLng;
        }, get lastUserLatLng() {
            return lastUserLatLng;
        }, get followUserEnabled() {
            return followUserEnabled;
        }, get orientationMode() {
            return orientationMode;
        }, get mapBearingDeg() {
            return mapBearingDeg;
        }, get mapRuntimeActive() {
            return mapRuntimeActive;
        }, get lastMapView() {
            return lastMapView;
        }, get userHeadingDegRaw() {
            return userHeadingDegRaw;
        }, get userHeadingDeg() {
            return userHeadingDeg;
        }, get compassInitialized() {
            return compassInitialized;
        }, get tilePrefetchState() {
            return tilePrefetchState;
        }, get tilePrefetchEstimateState() {
            return tilePrefetchEstimateState;
        }, get tilePrefetchContextState() {
            return tilePrefetchContextState;
        },
    });

    window.initGroundMap = api.initGroundMap;
    window.updateGroundMapMarkers = api.updateGroundMapMarkers;
    window.setGroundMapStations = api.setGroundMapStations;
    window.setGroundMapSimTrack = api.setGroundMapSimTrack;
    window.centerGroundMapOn = api.centerGroundMapOn;
    window.getLastUserLatLng = api.getLastUserLatLng;
    window.setGroundMapPrefetchContext = api.setGroundMapPrefetchContext;
    window.setGroundMapStationLink = api.setGroundMapStationLink;
    window.initCompassOnce = api.initCompassOnce;
    window.setGroundMapUserHeading = api.setGroundMapUserHeading;
    window.setGroundMapFollowUser = api.setGroundMapFollowUser;
    window.setGroundMapOrientationMode = api.setGroundMapOrientationMode;
    window.adjustGroundMapBearing = api.adjustGroundMapBearing;
    window.setGroundMapBearing = api.setGroundMapBearing;
    window.syncRequestedMapControlState = api.syncRequestedMapControlState;
    window.scheduleHighResTilePrefetch = api.scheduleHighResTilePrefetch;
    window.prefetchGroundMapTiles = api.prefetchGroundMapTiles;
    window.setGroundMapTileCacheEnabled = api.setTileCacheEnabled;
    window.setGroundMapCacheBudgetBytes = api.setCacheBudgetBytes;
    window.clearGroundMapTileCaches = api.clearGroundMapTileCaches;
    api.setGroundMapOverlays = setGroundMapOverlays;
    window.setGroundMapOverlays = setGroundMapOverlays;
    if (window.__gs26_pending_map_overlays && typeof window.__gs26_pending_map_overlays === "object") {
        for (const [provider, overlays] of Object.entries(window.__gs26_pending_map_overlays)) {
            setGroundMapOverlays(provider, overlays);
        }
    }

    if (Array.isArray(window.__gs26_pending_stations)) {
        api.setGroundMapStations(window.__gs26_pending_stations);
    }
    if (Array.isArray(window.__gs26_pending_sim_track)) {
        api.setGroundMapSimTrack(window.__gs26_pending_sim_track);
    }
    // The map tab mounted before this script loaded.
    if (window.__gs26_ground_map_runtime_active === true) setPrecacheMapTabShowing(true);
    window.__gs26_ground_station_loaded = true;
    try {
        window.dispatchEvent(new CustomEvent("gs26-ground-map-ready"));
    } catch (e) {
    }
    window.__gs26_ground_map_cache_state = {...tilePrefetchState};
    window.__gs26_ground_map_prefetch_estimate = {...tilePrefetchEstimateState};
    window.__gs26_ground_map_prefetch_context = {...publishTilePrefetchContextState()};
    window.__gs26_ground_map_cache_ready = false;
})();
