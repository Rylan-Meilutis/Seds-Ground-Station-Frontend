/**
 * What a two-finger touch gesture is, from the fingers' first ~10 px, decided as the 3D view does
 * (map-3d.js classifyTwoFinger): "zoom" (a pinch), "rotate" (a twist), "tilt" (sliding up or down
 * together, side by side) or "pan" (sliding any other way); null until one passes the threshold.
 * start and now are [[x, y], [x, y]].
 */
function twoTouchIntent(start, now) {
    const pair = (f) => ({
        mid: [(f[0][0] + f[1][0]) / 2, (f[0][1] + f[1][1]) / 2],
        d: Math.hypot(f[1][0] - f[0][0], f[1][1] - f[0][1]),
        angle: Math.atan2(f[1][1] - f[0][1], f[1][0] - f[0][0]),
    });
    const p = pair(start);
    const q = pair(now);
    const turn = Math.atan2(Math.sin(q.angle - p.angle), Math.cos(q.angle - p.angle));
    const pan = Math.hypot(q.mid[0] - p.mid[0], q.mid[1] - p.mid[1]);
    const pinch = Math.abs(q.d - p.d) / 2;
    const rotate = Math.abs(turn) * Math.max(p.d, q.d) / 2 * TWO_TOUCH_ROTATE_WEIGHT;
    const best = Math.max(pan, pinch, rotate);
    if (!(best >= TWO_TOUCH_DECIDE_PX)) return null;
    if (best === pinch) return "zoom";
    if (best === pan) {
        const a = [now[0][0] - start[0][0], now[0][1] - start[0][1]];
        const b = [now[1][0] - start[1][0], now[1][1] - start[1][1]];
        const sideBySide = Math.abs(start[1][0] - start[0][0]) >= Math.abs(start[1][1] - start[0][1]);
        const vertical = (v) => Math.abs(v[1]) > Math.abs(v[0]);
        return sideBySide && vertical(a) && vertical(b) && (a[1] > 0) === (b[1] > 0) ? "tilt" : "pan";
    }
    return "rotate";
}

function touchPoints(touches) {
    return Array.from(touches).slice(0, 2).map((t) => [t.clientX, t.clientY]);
}

/**
 * While following, a gesture that only zooms (pinch, double tap, double tap held) keeps the
 * viewer in the middle: the centre is put back on the viewer as the gesture moves the map, without
 * stopping MapLibre's gesture (a jumpTo would end it).
 */
function holdFollowDuringGesture() {
    if (!groundMap || !followUserEnabled || !viewerGestureInProgress()) return false;
    const center = currentFollowUserZoomCenter();
    if (!center) return false;
    try {
        const transform = groundMap.transform;
        const next = getMapLibre().LngLat.convert(center);
        if (!transform || (Math.abs(transform.center.lng - next.lng) < 1e-9 && Math.abs(transform.center.lat - next.lat) < 1e-9)) return true;
        // MapLibre 5's transform has setCenter (its center is read-only).
        if (typeof transform.setCenter === "function") transform.setCenter(next);
        else transform.center = next;
        return true;
    } catch (e) {
        return false;
    }
}

/**
 * MapLibre 5 writes each tile's clipping mask twice per source switch: once with the tile's
 * border, once without, for the globe's subdivided meshes. Under the flat (Mercator) projection
 * the two meshes are the same quad, so the first pass is redrawn by the second and only costs
 * draw calls (twice the 4.x mask draws, most of a frame's calls here). It is skipped while the
 * projection is not subdivided; MapLibre 4 has no such pass and is left alone.
 */
function skipRedundantClippingMaskPass(map) {
    const painter = map && map.painter;
    if (!painter || typeof painter._renderTileMasks !== "function" || painter.__gs26MaskPassSkipped) return;
    const renderTileMasks = painter._renderTileMasks;
    painter._renderTileMasks = function (stencilRefs, tileIDs, renderToTexture, useBorders) {
        const projection = this.style && this.style.projection;
        if (useBorders === true && projection && projection.useSubdivision === false) return;
        return renderTileMasks.call(this, stencilRefs, tileIDs, renderToTexture, useBorders);
    };
    painter.__gs26MaskPassSkipped = true;
}

/** A finger or button left the map: following and heading-up catch up (after any zoom easing ends). */
function endMapGesture() {
    mapGestureActive = false;
    // A double tap's zoom or a fling goes on: following catches up at its end (zoomend, moveend).
    if (!groundMap || !followUserEnabled || viewerMoveActive) return;
    if (orientationMode === "user") applyMapOrientation();
    applyFollowUserIfPossible();
}

function installCustomGestureHooks() {
    if (!groundMap) return;
    const canvas = groundMap.getCanvasContainer ? groundMap.getCanvasContainer() : groundMap.getCanvas();
    if (!canvas || canvas.__gs26_custom_gestures_installed) return;

    const controller = new AbortController();
    const signal = controller.signal;
    const state = {
        shiftRotateActive: false,
        shiftRotateStartX: 0,
        shiftRotateStartY: 0,
        shiftRotateStartBearing: 0,
        shiftRotateStartPitch: 0,
        dragPanWasEnabled: false,
        mouseDown: false,
        twoTouch: null,
    };

    const stopShiftRotate = () => {
        if (!state.shiftRotateActive) return;
        state.shiftRotateActive = false;
        if (state.dragPanWasEnabled && groundMap && groundMap.dragPan && !groundMap.dragPan.isEnabled()) {
            groundMap.dragPan.enable();
        }
        state.dragPanWasEnabled = false;
    };

    canvas.__gs26_custom_gestures_installed = true;
    canvas.__gs26_custom_gestures_controller = controller;

    const rotateFromWheel = (event) => {
        if (!groundMap || event.__gs26WheelRotateHandled) return;
        const intent = wheelGestureIntent(event);
        if (intent === "zoom") {
            return;
        }
        if (intent !== "rotate") {
            return;
        }
        const deltaDeg = wheelRotationDeltaDeg(event);
        event.__gs26WheelRotateHandled = true;
        event.preventDefault();
        event.stopPropagation();
        if (typeof event.stopImmediatePropagation === "function") {
            event.stopImmediatePropagation();
        }
        if (!Number.isFinite(deltaDeg) || Math.abs(deltaDeg) < 0.01) return;
        suppressHighResPrefetch(1200);
        unlockMapInteraction({force: true, dropFollow: true, dropOrientation: true});
        enterManualOrientationMode();
        rotateMapFromWheel(deltaDeg);
        persistMapStateSoon();
        updateCenterControlAppearance();
    };

    const zoomFollowFromWheel = (event) => {
        if (!groundMap || event.__gs26WheelRotateHandled) return;
        const intent = wheelGestureIntent(event);
        if (intent !== "zoom" || !followUserEnabled) return;
        const deltaY = wheelDeltaPixels(event, event.deltaY);
        if (!applyFollowWheelZoom(deltaY)) return;
        event.preventDefault();
        event.stopPropagation();
        if (typeof event.stopImmediatePropagation === "function") {
            event.stopImmediatePropagation();
        }
    };

    canvas.addEventListener("wheel", safeMapCallback("map wheel rotate", rotateFromWheel), {
        capture: true, passive: false, signal
    });
    canvas.addEventListener("wheel", safeMapCallback("map wheel follow zoom", zoomFollowFromWheel), {
        capture: true, passive: false, signal
    });
    try {
        const mapCanvas = groundMap.getCanvas ? groundMap.getCanvas() : null;
        if (mapCanvas && mapCanvas !== canvas) {
            mapCanvas.addEventListener("wheel", safeMapCallback("map canvas wheel rotate", rotateFromWheel), {
                capture: true, passive: false, signal
            });
            mapCanvas.addEventListener("wheel", safeMapCallback("map canvas wheel follow zoom", zoomFollowFromWheel), {
                capture: true, passive: false, signal
            });
        }
    } catch (e) {
    }

    // A press alone keeps following (a double click zooms about the viewer); dragging ends it
    // (dragstart). Shift-drag turns and tilts, as MapLibre's right- and Ctrl-drag do.
    canvas.addEventListener("mousedown", safeMapCallback("map mousedown", (event) => {
        if (!groundMap || event.button !== 0) return;
        cancelSmoothWheelRotation();
        state.mouseDown = true;
        mapGestureActive = true;
        if (!event.shiftKey) return;
        event.preventDefault();
        unlockMapInteraction({force: true, dropFollow: true, dropOrientation: true});
        enterManualOrientationMode();
        state.shiftRotateActive = true;
        state.shiftRotateStartX = event.clientX;
        state.shiftRotateStartY = event.clientY;
        state.shiftRotateStartBearing = mapBearingDeg;
        state.shiftRotateStartPitch = Number(groundMap.getPitch && groundMap.getPitch()) || 0;
        state.dragPanWasEnabled = !!(groundMap.dragPan && groundMap.dragPan.isEnabled());
        if (state.dragPanWasEnabled) {
            groundMap.dragPan.disable();
        }
    }), {signal});

    window.addEventListener("mousemove", safeMapCallback("map mousemove", (event) => {
        if (!state.shiftRotateActive || !groundMap) return;
        const dx = event.clientX - state.shiftRotateStartX;
        const dy = event.clientY - state.shiftRotateStartY;
        mapBearingDeg = normalizeAngle(state.shiftRotateStartBearing + dx * MOUSE_ROTATE_DEG_PER_PIXEL);
        const pitch = Math.max(0, Math.min(MAP_MAX_PITCH_DEG, state.shiftRotateStartPitch - dy * MOUSE_PITCH_DEG_PER_PIXEL));
        markInternalCameraUpdate(32);
        groundMap.jumpTo({bearing: mapBearingDeg, pitch});
        updateUserMarkerRotation();
    }), {signal});

    window.addEventListener("mouseup", safeMapCallback("map mouseup", () => {
        stopShiftRotate();
        if (!state.mouseDown) return;
        state.mouseDown = false;
        endMapGesture();
    }), {signal});

    // Touch: MapLibre pans, pinches, turns, tilts and tap-zooms. A press alone keeps following;
    // while following, two fingers that slide (not up and down) end it, as dragging does, and a
    // pinch keeps the viewer in the middle (holdFollowDuringGesture); turning and tilting end it
    // (rotatestart, pitchstart).
    canvas.addEventListener("touchstart", safeMapCallback("map touchstart", (event) => {
        if (!groundMap) return;
        mapGestureActive = true;
        cancelSmoothWheelRotation();
        state.twoTouch = event.touches.length === 2 ? {start: touchPoints(event.touches), intent: null} : null;
    }), {passive: true, signal});

    canvas.addEventListener("touchmove", safeMapCallback("map touchmove", (event) => {
        const gesture = state.twoTouch;
        if (!groundMap || !gesture || gesture.intent || event.touches.length !== 2) return;
        gesture.intent = twoTouchIntent(gesture.start, touchPoints(event.touches));
        if (gesture.intent === "pan" && followUserEnabled) {
            unlockMapInteraction({force: true, dropFollow: true, dropOrientation: true});
        }
    }), {passive: true, signal});

    const touchDone = (event) => {
        const touches = event && event.touches ? event.touches.length : 0;
        if (touches < 2) state.twoTouch = null;
        if (touches === 0) endMapGesture();
    };
    canvas.addEventListener("touchend", safeMapCallback("map touchend", touchDone), {passive: true, signal});
    canvas.addEventListener("touchcancel", safeMapCallback("map touchcancel", touchDone), {passive: true, signal});
}

function installMapHooks() {
    if (!groundMap) return;
    const onMap = (eventName, label, fn) => {
        groundMap.on(eventName, safeMapCallback(label, fn));
    };

    onMap("error", "map error", (event) => {
        reportMapRuntimeError("maplibre error", event && (event.error || event.message || event));
    });

    onMap("load", "map load", () => {
        pushMapTrace("map:event:load");
        logMapInitTiming("load");
        ensureMapMarkerImages();
        mapReady = true;
        applyGroundMapLayerStyles();
        guideLineThemeKey = "";
        applyGuideLineTheme();
        restorePendingZoomIfPossible();
        updateZoomControlAppearance();
        syncOverlaySourcesNow();
        mapOverlaySyncedKey = "";
        syncMapOverlaysNow();
        updateGraticule();
        maybeAutoCenterOnUser();
        // The replay's cursor and its pending whole-flight fit (17_replay_cursor.js).
        if (typeof replayCursor !== "undefined" && replayCursor) setGroundMapReplayCursor(replayCursor);
        setTimeout(safeMapCallback("map load deferred prefetch", () => {
            scheduleTrackingTilePrefetch();
            scheduleHighResTilePrefetch();
            scheduleTileZoomDiscovery();
        }), STARTUP_CACHE_BYPASS_MS);
        stopMapMainThreadWatchdog("map-load");
    });

    onMap("movestart", "map movestart", (event) => {
        // Only a gesture carries the original DOM event; camera moves the
        // map makes itself do not.
        if (event && event.originalEvent) {
            mapMovedByViewer = true;
            viewerMoveActive = true;
        }
    });
    onMap("zoom", "map zoom scale", () => {
        const step = plainScaleControl ? plainGridStep(groundMap.getCenter().lat, groundMap.getZoom(), plainDistanceMetric()) : null;
        if (step) plainScaleControl.update(step);
    });
    onMap("moveend", "map moveend", () => {
        viewerMoveActive = false;
        updateGraticule();
        rememberMapView();
        persistMapStateSoon();
        scheduleTileZoomDiscovery();
        updateZoomControlAppearance();
    });
    onMap("move", "map move", () => {
        holdFollowDuringGesture();
        scheduleTrackingTilePrefetch();
    });
    onMap("zoomend", "map zoomend", () => {
        try {
            const zoom = groundMap && typeof groundMap.getZoom === "function" ? groundMap.getZoom() : NaN;
            if (!Number.isFinite(zoomButtonTargetZoom) || (Number.isFinite(zoom) && Math.abs(zoom - zoomButtonTargetZoom) <= WHEEL_ZOOM_LIMIT_EPSILON)) {
                zoomButtonTargetZoom = null;
            }
        } catch (e) {
            zoomButtonTargetZoom = null;
        }
        suppressFollowCameraUntilMs = 0;
        suppressHighResPrefetch(300);
        try {
            const zoom = groundMap && typeof groundMap.getZoom === "function" ? groundMap.getZoom() : NaN;
            if (promoteNativeZoomForDisplayZoom(zoom, currentTilesUrl) && groundMap && typeof groundMap.setMaxZoom === "function") {
                groundMap.setMaxZoom(currentMaxZoom);
            }
        } catch (e) {
        }
        rememberMapView();
        persistMapStateSoon();
        scheduleTrackingTilePrefetch();
        if (followUserEnabled) {
            applyFollowUserIfPossible();
        }
        updateZoomControlAppearance();
    });
    onMap("zoom", "map zoom", () => {
        // A viewer's gesture (pinch, double tap) is held on the viewer without stopping it.
        if (!holdFollowDuringGesture() && isFollowZoomHolding() && !viewerGestureInProgress()) {
            recenterFollowUserDuringZoom();
        }
        updateZoomControlAppearance();
    });
    onMap("rotateend", "map rotateend", () => {
        if (isInternalCameraUpdate() && orientationMode === "north") {
            mapBearingDeg = 0;
        } else if (isInternalCameraUpdate() && orientationMode === "user") {
            userHeadingCameraDeg = normalizeAngle(groundMap.getBearing());
            mapBearingDeg = userHeadingCameraDeg;
        } else {
            mapBearingDeg = normalizeAngle(groundMap.getBearing());
        }
        if (isInternalCameraUpdate()) {
            orientationModeAnimationUntilMs = 0;
            orientationModeSettleUntilMs = Math.max(orientationModeSettleUntilMs, Date.now() + 180);
        }
        if (!isInternalCameraUpdate() && Date.now() >= suppressManualOrientationDropUntilMs && orientationMode !== "manual") {
            orientationMode = "manual";
            pendingUserUpRealign = false;
        }
        syncWindowMapControlState();
        updateUserMarkerRotation();
        rememberMapView();
        persistMapStateSoon();
        updateCenterControlAppearance();
    });
    onMap("rotate", "map rotate", () => {
        if (!groundMap || isInternalCameraUpdate()) return;
        if (Date.now() >= suppressManualOrientationDropUntilMs && orientationMode !== "manual") {
            orientationMode = "manual";
            pendingUserUpRealign = false;
        }
        mapBearingDeg = normalizeAngle(groundMap.getBearing());
        syncWindowMapControlState();
        updateUserMarkerRotation();
        updateCenterControlAppearance();
    });

    onMap("drag", "map drag", () => {
        updateUserMarkerRotation();
    });

    onMap("dragstart", "map dragstart", (event) => {
        cancelSmoothWheelRotation();
        suppressHighResPrefetch(300);
        // Two fingers drift as they pinch: that keeps following (a two-finger slide ends it in
        // the touchmove hook). One finger or the mouse dragging ends it.
        const original = event && event.originalEvent;
        if (followUserEnabled && original && original.touches && original.touches.length >= 2) return;
        unlockMapInteraction({force: true, dropFollow: true, dropOrientation: true});
    });
    onMap("zoomstart", "map zoomstart", () => {
        cancelSmoothWheelRotation();
        suppressHighResPrefetch(300);
        if (followUserEnabled && currentFollowUserZoomCenter()) {
            beginFollowZoomHold(900);
        }
        suppressFollowCameraUntilMs = Date.now() + 1000;
        suppressManualOrientationDropUntilMs = Date.now() + 1500;
        unlockMapInteraction({force: true, dropFollow: false, dropOrientation: false});
    });
    onMap("rotatestart", "map rotatestart", () => {
        if (!isInternalCameraUpdate()) {
            cancelSmoothWheelRotation();
        }
        suppressHighResPrefetch(300);
        if (isInternalCameraUpdate()) return;
        suppressFollowCameraUntilMs = Date.now() + 1500;
        unlockMapInteraction({force: true, dropFollow: true, dropOrientation: true});
    });
    for (const eventName of ["pitchstart"]) {
        onMap(eventName, `map ${eventName}`, disableFollowUserFromMapInteraction);
    }

    try {
        const canvas = groundMap.getCanvas();
        if (canvas && !canvas.__gs26_follow_disable_hooks) {
            canvas.__gs26_follow_disable_hooks = true;
            canvas.addEventListener("wheel", safeMapCallback("map wheel unlock", () => {
                unlockMapInteraction({force: true, dropFollow: false, dropOrientation: false});
            }), {passive: true});
        }
    } catch (e) {
    }
}

function resetMapObjects(options = {}) {
    const clearTileRuntimeCache = !!(options && options.clearTileRuntimeCache);
    const preservedUserVisual = currentUserMarkerVisualLatLng();
    cancelSmoothWheelRotation();
    cancelZoomButtonAnimation();
    zoomButtonTargetZoom = null;
    cancelFollowZoomAnimation();
    followZoomHoldUntilMs = 0;
    cancelUserMarkerAnimation();
    if (groundMap) {
        try {
            const canvas = groundMap.getCanvasContainer ? groundMap.getCanvasContainer() : null;
            if (canvas && canvas.__gs26_custom_gestures_controller) {
                canvas.__gs26_custom_gestures_controller.abort();
                delete canvas.__gs26_custom_gestures_controller;
                delete canvas.__gs26_custom_gestures_installed;
            }
        } catch (e) {
        }
    }
    if (tileZoomDiscoveryTimer) {
        clearTimeout(tileZoomDiscoveryTimer);
        tileZoomDiscoveryTimer = null;
    }
    if (missingTileRefreshTimer != null) {
        clearTimeout(missingTileRefreshTimer);
        missingTileRefreshTimer = null;
    }
    if (mapFirstPaintTimer != null) {
        clearTimeout(mapFirstPaintTimer);
        mapFirstPaintTimer = null;
    }
    mapFirstPaintGateActive = false;
    mapFirstPaintTargetZoom = null;
    if (clearTileRuntimeCache) {
        clearTileRuntimeCaches();
    }
    if (markerSyncTimer) {
        clearTimeout(markerSyncTimer);
        markerSyncTimer = null;
    }
    pendingMarkerSync = null;
    mapReady = false;
    lastOverlaySyncKey = "";
    if (overlaySourceSyncFrame != null) {
        try {
            cancelAnimationFrame(overlaySourceSyncFrame);
        } catch (e) {
        }
        overlaySourceSyncFrame = null;
    }
    mapNavigationControl = null;
    mapCenterControl = null;
    mapNorthControl = null;
    if (Array.isArray(preservedUserVisual)) {
        userMarkerDisplayedLatLng = [preservedUserVisual[0], preservedUserVisual[1]];
    }
    userHeadingIndicatorDeg = Number.isFinite(userHeadingDeg) ? userHeadingDeg : userHeadingIndicatorDeg;
}

function mapCameraAlreadyAt(center, zoom, bearing) {
    if (!groundMap || !Array.isArray(center)) return false;
    try {
        const currentCenter = groundMap.getCenter && groundMap.getCenter();
        const currentZoom = groundMap.getZoom && Number(groundMap.getZoom());
        const currentBearing = groundMap.getBearing && Number(groundMap.getBearing());
        if (!currentCenter || !Number.isFinite(currentZoom) || !Number.isFinite(currentBearing)) return false;
        return Math.abs(Number(currentCenter.lng) - Number(center[0])) <= 0.000001 && Math.abs(Number(currentCenter.lat) - Number(center[1])) <= 0.000001 && Math.abs(currentZoom - Number(zoom)) <= 0.001 && Math.abs(shortestAngleDiff(currentBearing, Number(bearing))) <= 0.05;
    } catch (e) {
        return false;
    }
}

