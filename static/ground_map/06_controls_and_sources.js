function ensureMarkerStylesOnce() {
    if (document.getElementById("gs26-marker-styles")) return;

    const style = document.createElement("style");
    style.id = "gs26-marker-styles";
    style.textContent = `
    /* The map is not text: no selection, callout or tap highlight (installMapNoSelectOnce). */
    #ground-map, #ground-map * {
      user-select: none; -webkit-user-select: none;
      -webkit-touch-callout: none; -webkit-tap-highlight-color: transparent;
    }
    #ground-map .maplibregl-ctrl-group,
    #ground-map .gs26-map-zoom-controls {
      background: var(--gs26-panel-background, #142033);
      border: 1px solid var(--gs26-border, #46566e);
      border-radius: 10px;
      overflow: hidden;
      box-shadow: 0 3px 12px #0003;
    }
    #ground-map .maplibregl-ctrl-group button,
    #ground-map .gs26-map-zoom-controls button {
      display: grid; place-items: center; box-sizing: border-box;
      width: 44px; min-width: 44px; height: 44px; min-height: 44px;
      padding: 0; margin: 0; border: 0; border-radius: 0;
      background: var(--gs26-button-background, #1e293b);
      color: var(--gs26-button-text, #e2e8f0);
      font: 500 25px/1 system-ui, sans-serif;
      cursor: pointer; touch-action: manipulation;
    }
    #ground-map .maplibregl-ctrl-group button + button,
    #ground-map .gs26-map-zoom-controls button + button { border-top: 1px solid var(--gs26-border, #46566e); }
    #ground-map .maplibregl-ctrl-group button:hover:not(:disabled),
    #ground-map .gs26-map-zoom-controls button:hover:not(:disabled) { filter: brightness(1.15); }
    #ground-map .maplibregl-ctrl-group button:focus-visible,
    #ground-map .gs26-map-zoom-controls button:focus-visible { outline: 2px solid #60a5fa; outline-offset: -3px; }
    #ground-map .maplibregl-ctrl-group button:disabled,
    #ground-map .gs26-map-zoom-controls button:disabled { opacity: .4; cursor: default; }
    #ground-map .maplibregl-ctrl-zoom-in .maplibregl-ctrl-icon,
    #ground-map .maplibregl-ctrl-zoom-out .maplibregl-ctrl-icon { background-image: none; display: grid; place-items: center; }
    #ground-map .maplibregl-ctrl-zoom-in .maplibregl-ctrl-icon::before { content: "+"; }
    #ground-map .maplibregl-ctrl-zoom-out .maplibregl-ctrl-icon::before { content: "−"; }
    .gs26-map-center-control {
      position: relative;
    }

    .gs26-map-center-control-icon {
      display: grid;
      place-items: center;
      width: 22px;
      height: 22px;
      line-height: 0;
    }

    /* Following: white on solid blue with a light ring, distinct in light and dark themes. */
    #ground-map .maplibregl-ctrl-group button.gs26-map-center-control[data-mode="follow"],
    #ground-map .maplibregl-ctrl-group button.gs26-map-center-control[data-mode="user-up"],
    .gs26-map-center-control[data-mode="follow"],
    .gs26-map-center-control[data-mode="user-up"] {
      background: ${GS26_LOCATE_ACTIVE_BACKGROUND};
      color: ${GS26_LOCATE_ACTIVE_TEXT};
      box-shadow: inset 0 0 0 2px ${GS26_LOCATE_ACTIVE_RING};
    }

    .gs26-map-north-control {
      position: relative;
      display: flex !important;
      align-items: center;
      justify-content: center;
      padding: 0 !important;
      line-height: 0;
    }

    .gs26-map-north-control[hidden] {
      display: none !important;
    }

    .gs26-map-north-control-icon {
      position: relative;
      width: 18px;
      height: 18px;
      display: block;
      flex: 0 0 auto;
      margin: 0;
      transform-origin: 50% 50%;
      transition: transform 140ms ease;
    }

    .gs26-map-north-control-icon::before {
      content: "";
      position: absolute;
      left: 50%;
      top: 1px;
      transform: translateX(-50%);
      width: 0;
      height: 0;
      border-left: 6px solid transparent;
      border-right: 6px solid transparent;
      border-bottom: 10px solid #dc2626;
    }

    .gs26-map-north-control-icon::after {
      content: "N";
      position: absolute;
      left: 50%;
      bottom: -1px;
      transform: translateX(-50%);
      font-size: 8px;
      font-weight: 800;
      line-height: 1;
      color: currentColor;
      font-family: system-ui, -apple-system, BlinkMacSystemFont, sans-serif;
    }
  ` + PLAIN_BASE_CSS;
    document.head.appendChild(style);
}

function updateUserMarkerRotation() {
    scheduleOverlaySourceSync();
}

function updateUserMarkerRotationThrottled(force = false) {
    const now = typeof performance !== "undefined" && typeof performance.now === "function" ? performance.now() : Date.now();
    if (!force && now - lastHeadingVisualSyncAtMs < USER_HEADING_VISUAL_SYNC_MIN_MS) return;
    lastHeadingVisualSyncAtMs = now;
    updateUserMarkerRotation();
}

// The locate button's icons, colours and labels: the 3D map's too (station_ui/rendering/three/map-3d.js
// LOCATE_ICONS, locateLabel; tests/map-3d.test.mjs checks they stay identical).
const GS26_LOCATE_ICON_IDLE = '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false"><path d="M20.5 3.5L3.5 10.6L10.7 13.3L13.4 20.5Z" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/></svg>';
const GS26_LOCATE_ICON_FOLLOW = '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false"><path d="M20.5 3.5L3.5 10.6L10.7 13.3L13.4 20.5Z" fill="currentColor" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/></svg>';
const GS26_LOCATE_ICON_USER_UP = '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false"><path d="M12 2.5L19.5 20.5L12 16.6L4.5 20.5Z" fill="currentColor" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/></svg>';
const GS26_LOCATE_ACTIVE_BACKGROUND = "#1d4ed8", GS26_LOCATE_ACTIVE_TEXT = "#ffffff", GS26_LOCATE_ACTIVE_RING = "#93c5fd";

function locateIconFor(mode) {
    if (mode === "user-up") return GS26_LOCATE_ICON_USER_UP;
    return mode === "follow" ? GS26_LOCATE_ICON_FOLLOW : GS26_LOCATE_ICON_IDLE;
}

function locateLabel(mode, compass) {
    if (mode === "user-up") return "Following your location, heading up. Tap to stop following";
    if (mode === "follow") return compass ? "Following your location. Tap for heading up" : "Following your location. Tap to stop following";
    return "Not following your location. Tap to follow";
}

/** Shows a mode on a locate button (2D map and raster fallback): icon, label, pressed state. */
function applyLocateButtonMode(button, mode) {
    if (!button) return;
    const label = locateLabel(mode, compassPossible());
    if (button.getAttribute("data-mode") !== mode || !button.querySelector("svg")) {
        const icon = button.querySelector(".gs26-map-center-control-icon");
        if (icon) icon.innerHTML = locateIconFor(mode);
    }
    button.setAttribute("data-mode", mode);
    button.title = label;
    button.setAttribute("aria-label", label);
    button.setAttribute("aria-pressed", mode === "idle" ? "false" : "true");
}

function centerControlMode() {
    // Heading up is shown as soon as it is chosen; the map turns once the compass answers.
    if (followUserEnabled && orientationMode === "user") return "user-up";
    if (followUserEnabled) return "follow";
    return "idle";
}

function updateCenterControlAppearance() {
    updateRasterFallbackControls();
    if (!mapCenterControl || !mapCenterControl._button) return;
    applyLocateButtonMode(mapCenterControl._button, centerControlMode());
    updateNorthControlAppearance();
    updateZoomControlAppearance();
}

function findMapControlButton(className) {
    try {
        const container = groundMap && groundMap.getContainer ? groundMap.getContainer() : document;
        return container ? container.querySelector(`.${className}`) : null;
    } catch (e) {
        return null;
    }
}

function setZoomButtonState(button, enabled, label) {
    if (!button) return;
    button.disabled = !enabled;
    button.setAttribute("aria-disabled", enabled ? "false" : "true");
    button.title = enabled ? label : `${label} unavailable`;
}

function updateZoomControlAppearance() {
    if (!groundMap) return;
    const zoom = Number(groundMap.getZoom && groundMap.getZoom());
    const minZoom = effectiveMinZoom();
    const maxZoom = Number.isFinite(currentMaxZoom) ? currentMaxZoom : DEFAULT_MAX_NATIVE_ZOOM + DEFAULT_MAX_OVERZOOM_DELTA;
    const canZoomIn = Number.isFinite(zoom) && zoom < maxZoom - WHEEL_ZOOM_LIMIT_EPSILON;
    const canZoomOut = Number.isFinite(zoom) && zoom > minZoom + WHEEL_ZOOM_LIMIT_EPSILON;
    setZoomButtonState(findMapControlButton("maplibregl-ctrl-zoom-in"), canZoomIn, "Zoom In");
    setZoomButtonState(findMapControlButton("maplibregl-ctrl-zoom-out"), canZoomOut, "Zoom Out");
}

function applyZoomButtonCameraFrame(zoom) {
    const nextZoom = Number(zoom);
    if (!groundMap || !Number.isFinite(nextZoom)) return false;
    const followCenter = currentFollowUserZoomCenter();
    markInternalCameraUpdate(80);
    if (followCenter) {
        beginFollowZoomHold(120);
        return recenterFollowUserDuringZoom(nextZoom);
    }
    try {
        groundMap.jumpTo({
            zoom: nextZoom, bearing: mapBearingDeg,
        });
        return true;
    } catch (e) {
        return false;
    }
}

function finishZoomButtonAnimation() {
    zoomButtonAnimationFrame = null;
    zoomButtonAnimationLastAtMs = 0;
    zoomButtonTargetZoom = null;
    rememberMapView();
    persistMapStateSoon();
    scheduleTrackingTilePrefetch();
    updateZoomControlAppearance();
}

function cancelZoomButtonAnimation() {
    if (zoomButtonAnimationFrame != null) {
        try {
            cancelAnimationFrame(zoomButtonAnimationFrame);
        } catch (e) {
        }
        zoomButtonAnimationFrame = null;
    }
    zoomButtonAnimationLastAtMs = 0;
}

function startOrRetargetZoomButtonAnimation(targetZoom) {
    if (!groundMap || !Number.isFinite(Number(targetZoom))) return false;
    zoomButtonTargetZoom = Number(targetZoom);
    if (zoomButtonAnimationFrame != null) {
        return true;
    }
    zoomButtonAnimationLastAtMs = performance.now();
    const step = safeMapCallback("zoom button animation frame", () => {
        if (!groundMap || !Number.isFinite(zoomButtonTargetZoom)) {
            finishZoomButtonAnimation();
            return;
        }
        const now = performance.now();
        const elapsedSeconds = Math.max(0.001, Math.min(0.05, (now - zoomButtonAnimationLastAtMs) / 1000));
        zoomButtonAnimationLastAtMs = now;

        const currentZoom = Number(groundMap.getZoom && groundMap.getZoom());
        if (!Number.isFinite(currentZoom)) {
            finishZoomButtonAnimation();
            return;
        }
        const diff = zoomButtonTargetZoom - currentZoom;
        if (Math.abs(diff) <= ZOOM_BUTTON_SETTLE_EPSILON) {
            applyZoomButtonCameraFrame(zoomButtonTargetZoom);
            finishZoomButtonAnimation();
            return;
        }

        const distanceSpeedup = Math.min(ZOOM_BUTTON_MAX_DISTANCE_SPEEDUP, Math.max(1, Math.abs(diff)));
        const maxStep = ZOOM_BUTTON_UNITS_PER_SECOND * distanceSpeedup * elapsedSeconds;
        const nextZoom = currentZoom + Math.sign(diff) * Math.min(Math.abs(diff), maxStep);
        if (!applyZoomButtonCameraFrame(nextZoom)) {
            finishZoomButtonAnimation();
            return;
        }
        updateZoomControlAppearance();
        zoomButtonAnimationFrame = requestAnimationFrame(step);
    });
    zoomButtonAnimationFrame = requestAnimationFrame(step);
    return true;
}

function applyImmediateZoomStep(delta) {
    if (!groundMap) return;
    const currentZoom = Number(groundMap.getZoom && groundMap.getZoom());
    if (!Number.isFinite(currentZoom)) return;
    const maxZoom = Number.isFinite(currentMaxZoom) ? currentMaxZoom : DEFAULT_MAX_NATIVE_ZOOM + DEFAULT_MAX_OVERZOOM_DELTA;
    const baseZoom = Number.isFinite(zoomButtonTargetZoom) ? zoomButtonTargetZoom : currentZoom;
    const nextZoomTarget = delta > 0 ? Math.floor(baseZoom + WHEEL_ZOOM_LIMIT_EPSILON) + 1 : Math.ceil(baseZoom - WHEEL_ZOOM_LIMIT_EPSILON) - 1;
    const nextZoom = Math.max(effectiveMinZoom(), Math.min(maxZoom, nextZoomTarget));
    if (Math.abs(nextZoom - currentZoom) <= WHEEL_ZOOM_LIMIT_EPSILON && Math.abs(nextZoom - baseZoom) <= WHEEL_ZOOM_LIMIT_EPSILON) {
        updateZoomControlAppearance();
        return;
    }
    zoomButtonTargetZoom = nextZoom;
    try {
        if (typeof groundMap.stop === "function") {
            groundMap.stop();
        }
    } catch (e) {
    }
    startOrRetargetZoomButtonAnimation(nextZoom);
    scheduleTrackingTilePrefetch();
    updateZoomControlAppearance();
}

function installImmediateZoomButtonHandlers() {
    if (!groundMap) return;
    const zoomIn = findMapControlButton("maplibregl-ctrl-zoom-in");
    const zoomOut = findMapControlButton("maplibregl-ctrl-zoom-out");
    const install = (button, delta) => {
        if (!button || button.__gs26_immediate_zoom_installed) return;
        button.__gs26_immediate_zoom_installed = true;
        button.addEventListener("click", safeMapCallback("zoom control click", (event) => {
            event.preventDefault();
            event.stopPropagation();
            if (typeof event.stopImmediatePropagation === "function") {
                event.stopImmediatePropagation();
            }
            if (button.disabled || button.getAttribute("aria-disabled") === "true") return;
            applyImmediateZoomStep(delta);
        }), {capture: true});
    };
    install(zoomIn, 1);
    install(zoomOut, -1);
}

/** The north indicator shows whenever the map is turned (north-up, the grid's lines run north-south). */
function shouldShowNorthControl() {
    return Math.abs(shortestAngleDiff(mapBearingDeg, 0)) >= 1.0;
}

function updateNorthControlAppearance() {
    if (!mapNorthControl || !mapNorthControl._button || !mapNorthControl._icon) return;
    const show = shouldShowNorthControl();
    mapNorthControl._button.hidden = !show;
    mapNorthControl._button.title = "Reset North Up";
    mapNorthControl._button.setAttribute("aria-label", "Reset North Up");
    mapNorthControl._icon.style.transform = `rotate(${-mapBearingDeg}deg)`;
}

function syncRocketGuideLine(rocketLatLng, userLatLng) {
    void rocketLatLng;
    void userLatLng;
    scheduleOverlaySourceSync();
}

function syncPointSource(sourceId, latLng) {
    void sourceId;
    void latLng;
    scheduleOverlaySourceSync();
}

function syncUserHeadingIndicator() {
    scheduleOverlaySourceSync();
}

function syncOverlaySourcesNow() {
    if (!groundMap || !mapReady) return;
    syncGroundMapFlightTrack();
    const source = groundMap.getSource(OVERLAY_SOURCE_ID);
    if (!source) return;
    const userLatLng = currentUserAnchorLatLng();
    const displayHeadingDeg = Number.isFinite(userHeadingArrowDeg)
        ? userHeadingArrowDeg
        : (Number.isFinite(userHeadingIndicatorDeg)
            ? userHeadingIndicatorDeg
            : (Number.isFinite(userHeadingDisplayDeg) ? userHeadingDisplayDeg : userHeadingDeg));
    // Only what is shown (13_layers.js): a hidden layer's moves change no key, so they draw nothing.
    const show = shownOverlaySourceParts();
    // A replayed rocket is not where it is now: no guide line to it from the viewer.
    if (typeof replayCursor !== "undefined" && replayCursor) show.guide = false;
    const rocketLatLng = show.rocket || show.guide ? lastRocketLatLng : null;
    const drawnUserLatLng = show.me || show.guide ? userLatLng : null;
    // The rocket glyph points along the station's attitude heading, else its course on the track;
    // without either it stays upright on screen.
    const rocketCourse = show.rocket ? rocketDisplayHeadingDeg(typeof replayCursor !== "undefined" && replayCursor ? null : window.__gs26_rocket_attitude, flightTrackLatLngs()) : NaN;
    const track = show.simTrack ? simTrack : [];
    const overlaySyncKey = [
        pointDataKey(rocketLatLng),
        Number.isFinite(rocketCourse) ? Math.round(rocketCourse) : "-",
        pointDataKey(drawnUserLatLng),
        show.me ? headingDataKey(userLatLng, displayHeadingDeg) : "-",
        show.guide ? guideLineDataKey(lastRocketLatLng, userLatLng) : "-",
        stationMarkersDataKey(show.stations),
        simTrackDataKey(track),
        mapLayersKey(),
    ].join("|");
    if (overlaySyncKey === lastOverlaySyncKey) {
        return;
    }
    lastOverlaySyncKey = overlaySyncKey;
    source.setData(
        overlayFeatureCollection(
            rocketLatLng,
            drawnUserLatLng,
            hasUsableUserHeading() ? displayHeadingDeg : NaN,
            show.stations,
            track,
            rocketCourse,
            show,
        ),
    );
    // Overlay labels keep clear of the stations and the rocket.
    scheduleMapOverlayLabelLayout();
}

// ---------------------------------------------------------------------------------------------
// Flight track coloured by phase (2D), the 3D map's data hand-off and its imagery source.
// The station segments the track (GET /api/flight_phases, GET .../replay/trajectory); the path is
// the shared flight path module's (station_ui/rendering/three/trajectory-path.js PhasedTrack,
// docs/trajectory-paths.md): the same smooth curve as the 3D map's and Mission Live's, extended as
// the track grows. The palette is CONTRACT.md's and matches the module's PHASE_COLORS.
const GS26_PHASE_COLORS = Object.freeze({pad: "#94a3b8", boost: "#f97316", coast: "#facc15", apogee: "#ffffff", drogue: "#38bdf8", main: "#22c55e", landed: "#a78bfa", unknown: "#64748b"});
const FLIGHT_TRACK_SOURCE_ID = "gs26-flight-track";
const FLIGHT_TRACK_LAYER_ID = "gs26-flight-track-line";
const FLIGHT_TRACK_MARKER_LAYER_ID = "gs26-flight-track-markers";
let flightTrackDoc = null;
let flightTrackSyncKey = "";
// The module (an ES module: imported on first use from window.__gs26_trajectory_path_url, which the
// app sets with the track, map_3d.rs track_js) and this map's PhasedTrack.
let flightPathModule = null;
let flightPathLoading = false;
let flightTrackPaths = null;

/** This map's PhasedTrack once the shared module is loaded (null until then; loading starts here). */
function flightTrackPathState() {
    if (flightPathModule) return flightTrackPaths || (flightTrackPaths = new flightPathModule.PhasedTrack());
    const url = typeof window.__gs26_trajectory_path_url === "string" ? window.__gs26_trajectory_path_url : "";
    if (!url || flightPathLoading) return null;
    flightPathLoading = true;
    import(url).then(module => {
        flightPathModule = module;
        flightTrackSyncKey = "";
        if (mapRuntimeActive) syncGroundMapFlightTrack();
    }, error => {
        // Asked again with the next track.
        flightPathLoading = false;
        reportMapRuntimeError("flight path module failed to load", error);
    });
    return null;
}

/** The replay's cursor time (17_replay_cursor.js), else undefined: the whole track (the Map page). */
function replayTrackAtMs() {
    return typeof replayCursorAtMs === "function" ? replayCursorAtMs() : undefined;
}

/** GeoJSON of a phase-segmented track: one LineString per contiguous phase run (`paths`, a PhasedTrack
 * synced to `doc`), plus the apogee. */
function flightTrackFeatureCollection(doc, paths) {
    const lines = [];
    for (const run of paths && doc ? paths.geoRuns() : []) {
        if (run.coordinates.length < 2) continue;
        lines.push({type: "Feature", geometry: {type: "LineString", coordinates: run.coordinates}, properties: {phase: run.phase, color: GS26_PHASE_COLORS[run.phase] || GS26_PHASE_COLORS.unknown}});
    }
    const apogee = flightTrackApogee(doc);
    if (apogee) {
        lines.push({type: "Feature", geometry: {type: "Point", coordinates: [Number(apogee.longitude), Number(apogee.latitude)]}, properties: {phase: "apogee", color: GS26_PHASE_COLORS.apogee}});
    }
    return {type: "FeatureCollection", features: lines};
}

function flightTrackApogee(doc) {
    const at = replayTrackAtMs();
    return (Array.isArray(doc && doc.events) ? doc.events : []).find(e => e && e.kind === "apogee" && isUsableLatLng(Number(e.latitude), Number(e.longitude)) && (at === undefined || e.t_ms <= at)) || null;
}

function syncGroundMapFlightTrack() {
    if (!groundMap || !mapReady || usingRasterFallback()) return;
    try {
        let source = groundMap.getSource(FLIGHT_TRACK_SOURCE_ID);
        // Hidden: the track is kept (flightTrackDoc) and handed over when it shows again.
        if (source && !mapLayerShown("actual_path")) return;
        const paths = flightTrackPathState();
        // The replay draws the track up to its cursor (17_replay_cursor.js); the Map page all of it.
        if (paths) paths.sync(flightTrackDoc, replayTrackAtMs());
        const apogee = flightTrackApogee(flightTrackDoc);
        // Only a grown track (the path's version) or a new apogee is drawn again.
        const key = `${paths ? paths.version : "-"}:${apogee ? `${apogee.latitude},${apogee.longitude}` : ""}`;
        if (source && key === flightTrackSyncKey) return;
        const data = flightTrackFeatureCollection(flightTrackDoc, paths);
        flightTrackSyncKey = key;
        if (!source) {
            const before = ((groundMap.getStyle() || {}).layers || []).find(layer => layer.source === OVERLAY_SOURCE_ID);
            groundMap.addSource(FLIGHT_TRACK_SOURCE_ID, {type: "geojson", data});
            groundMap.addLayer({id: FLIGHT_TRACK_LAYER_ID, type: "line", source: FLIGHT_TRACK_SOURCE_ID, filter: ["==", ["geometry-type"], "LineString"],
                layout: {"line-cap": "round", "line-join": "round", visibility: mapLayerVisibility("actual_path")}, paint: {"line-color": ["get", "color"], "line-width": 3.5}}, before ? before.id : undefined);
            groundMap.addLayer({id: FLIGHT_TRACK_MARKER_LAYER_ID, type: "circle", source: FLIGHT_TRACK_SOURCE_ID, filter: ["==", ["geometry-type"], "Point"], layout: {visibility: mapLayerVisibility("actual_path")},
                paint: {"circle-radius": 6, "circle-color": ["get", "color"], "circle-stroke-color": "#0f172a", "circle-stroke-width": 2}}, before ? before.id : undefined);
            return;
        }
        source.setData(data);
    } catch (error) {
        reportMapRuntimeError("flight track sync failed", error);
    }
}

/** The current flight's track with the station's phase segmentation (null clears it). */
/** The track's recent fixes as [lat, lon] (the rocket glyph's course). */
function flightTrackLatLngs() {
    const at = replayTrackAtMs();
    const all = flightTrackDoc && Array.isArray(flightTrackDoc.points) ? flightTrackDoc.points : [];
    const points = (at === undefined ? all : all.filter(p => p && p.timestamp_ms <= at)).slice(-64);
    return points.filter(p => p && isUsableLatLng(p.latitude, p.longitude)).map(p => [p.latitude, p.longitude]);
}

function setGroundMapFlightTrack(doc) {
    flightTrackDoc = doc && typeof doc === "object" ? doc : null;
    window.__gs26_flight_track = flightTrackDoc;
    // A map that is off screen or under the 3D view is not redrawn for the track: it
    // takes it when it shows again (applyGroundMapRuntimeActive syncs the sources).
    if (mapRuntimeActive) syncGroundMapFlightTrack();
    scheduleOverlaySourceSync();
    try {
        window.dispatchEvent(new CustomEvent("gs26-flight-track"));
    } catch (e) {
    }
}

/**
 * One imagery tile for the 3D map through the 2D map's own source, caches and validation. The
 * app's store answers first (also in the startup window, when the 2D map asks the network first):
 * a tile kept is never asked for again.
 */
async function fetchGroundMapTileBitmap(z, x, y) {
    const tilesUrl = effectivePrefetchTilesUrl();
    const url = resolvePrefetchTileUrl(tilesUrl, z, x, y);
    if (!url || typeof createImageBitmap !== "function") return null;
    const cacheName = tileCacheName(tilesUrl);
    const data = (await readCachedTileArrayBuffer(cacheName, url, {allowPersistent: true})) || (await fetchAndCacheTileArrayBuffer(cacheName, url, {skipCacheLookup: true}));
    if (!data || !isRasterTileData(data)) return null;
    return await createImageBitmap(new Blob([data]));
}

/**
 * One imagery tile's bytes for the 3D map (which keeps them in its own memory cache, terrain.js
 * TileCache) through the 2D map's source, caches and validation: null when the station has no
 * tile there; a failed request throws (it is not remembered as missing).
 */
async function fetchGroundMapTileBytes(z, x, y) {
    const tilesUrl = effectivePrefetchTilesUrl();
    const url = resolvePrefetchTileUrl(tilesUrl, z, x, y);
    if (!url) return null;
    const cacheName = tileCacheName(tilesUrl);
    let data = null;
    try {
        data = (await readCachedTileArrayBuffer(cacheName, url, {allowPersistent: true})) || (await fetchAndCacheTileArrayBuffer(cacheName, url, {skipCacheLookup: true}));
    } catch (e) {
        if (isKnownMissingTile(cacheName, url)) return null;
        throw e;
    }
    return data && isRasterTileData(data) ? data : null;
}

window.GS26_PHASE_COLORS = GS26_PHASE_COLORS;
window.gs26FetchMapTileBytes = fetchGroundMapTileBytes;
window.gs26ImagerySourceScope = () => {
    const source = effectivePrefetchTilesUrl();
    return source ? hashTileSourceKey(source) : "";
};
window.setGroundMapFlightTrack = setGroundMapFlightTrack;
window.gs26FetchMapTileBitmap = fetchGroundMapTileBitmap;

function setGroundMapStations(list) {
    const next = normalizeStationMarkers(list);
    if (stationMarkersDataKey(next) === stationMarkersDataKey(stationMarkers)) return;
    stationMarkers = next;
    if (usingRasterFallback()) {
        renderRasterFallbackMap();
    }
    scheduleOverlaySourceSync();
    maybeAutoCenterOnUser();
    try {
        window.dispatchEvent(new CustomEvent("gs26-map-stations"));
    } catch (e) {
    }
}

function setGroundMapSimTrack(list) {
    const next = normalizeSimTrack(list);
    if (simTrackDataKey(next) === simTrackDataKey(simTrack)) return;
    simTrack = next;
    scheduleOverlaySourceSync();
}

function scheduleOverlaySourceSync() {
    if (!mapRuntimeActive || !groundMap || !mapReady) return;
    if (overlaySourceSyncFrame != null) return;
    overlaySourceSyncFrame = requestAnimationFrame(safeMapCallback("overlay source sync frame", () => {
        overlaySourceSyncFrame = null;
        const nowMs = performance.now();
        if (lastOverlaySyncAtMs > 0 && nowMs - lastOverlaySyncAtMs < OVERLAY_SYNC_MIN_INTERVAL_MS) {
            scheduleOverlaySourceSync();
            return;
        }
        lastOverlaySyncAtMs = nowMs;
        syncOverlaySourcesNow();
    }));
}

