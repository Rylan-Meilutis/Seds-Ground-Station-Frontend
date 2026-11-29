function installCustomGestureHooks() {
    if (!groundMap) return;
    const canvas = groundMap.getCanvasContainer ? groundMap.getCanvasContainer() : groundMap.getCanvas();
    if (!canvas || canvas.__gs26_custom_gestures_installed) return;

    const controller = new AbortController();
    const signal = controller.signal;
    const state = {
        shiftRotateActive: false,
        shiftRotateStartX: 0,
        shiftRotateStartBearing: 0,
        dragPanWasEnabled: false,
        touchGesture: null,
        touchRotateLatched: false,
        touchCarryId: null,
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

    canvas.addEventListener("mousedown", safeMapCallback("map mousedown", (event) => {
        if (!groundMap || event.button !== 0) return;
        cancelSmoothWheelRotation();
        if (!event.shiftKey) {
            unlockMapInteraction({force: true, dropFollow: true, dropOrientation: false});
            return;
        }
        event.preventDefault();
        unlockMapInteraction({force: true, dropFollow: true, dropOrientation: true});
        enterManualOrientationMode();
        state.shiftRotateActive = true;
        state.shiftRotateStartX = event.clientX;
        state.shiftRotateStartBearing = mapBearingDeg;
        state.dragPanWasEnabled = !!(groundMap.dragPan && groundMap.dragPan.isEnabled());
        if (state.dragPanWasEnabled) {
            groundMap.dragPan.disable();
        }
    }), {signal});

    window.addEventListener("mousemove", safeMapCallback("map mousemove", (event) => {
        if (!state.shiftRotateActive || !groundMap) return;
        const dx = event.clientX - state.shiftRotateStartX;
        mapBearingDeg = normalizeAngle(state.shiftRotateStartBearing + dx * 0.45);
        applyMapOrientation();
    }), {signal});

    window.addEventListener("mouseup", safeMapCallback("map mouseup", () => {
        stopShiftRotate();
    }), {signal});

    canvas.addEventListener("touchstart", safeMapCallback("map touchstart", (event) => {
        if (!groundMap) return;
        if (event.touches.length === 1) {
            unlockMapInteraction({force: true, dropFollow: true, dropOrientation: false});
            state.touchGesture = null;
            state.touchCarryId = event.touches[0] ? event.touches[0].identifier : null;
            return;
        }
        if (event.touches.length !== 2) {
            state.touchGesture = null;
            if (event.touches.length === 0) {
                state.touchRotateLatched = false;
                state.touchCarryId = null;
            }
            return;
        }
        event.preventDefault();
        const carryId = state.touchCarryId;
        const continueLatchedRotation = state.touchRotateLatched && carryId != null && Array.from(event.touches).some((touch) => touch.identifier === carryId);
        state.touchGesture = {
            startAngle: touchAngle(event.touches),
            startDistance: Math.max(1, touchDistance(event.touches)),
            startMidpoint: touchMidpoint(event.touches),
            startCenter: groundMap.getCenter(),
            startZoom: groundMap.getZoom(),
            startBearing: mapBearingDeg,
            rotationUnlocked: continueLatchedRotation,
        };
    }), {passive: false, signal});

    canvas.addEventListener("touchmove", safeMapCallback("map touchmove", (event) => {
        if (!groundMap || !state.touchGesture || event.touches.length !== 2) return;
        event.preventDefault();

        const currentMidpoint = touchMidpoint(event.touches);
        const midpointDx = currentMidpoint.x - state.touchGesture.startMidpoint.x;
        const midpointDy = currentMidpoint.y - state.touchGesture.startMidpoint.y;
        const startCenterPoint = groundMap.project(state.touchGesture.startCenter);
        let nextCenter = groundMap.unproject([startCenterPoint.x - midpointDx, startCenterPoint.y - midpointDy,]);

        const currentDistance = Math.max(1, touchDistance(event.touches));
        const distanceScale = Math.max(0.25, Math.min(4.0, currentDistance / state.touchGesture.startDistance));
        const nextZoom = Math.min(currentMaxZoom, Math.max(effectiveMinZoom(), state.touchGesture.startZoom + Math.log2(distanceScale)));

        const currentAngle = touchAngle(event.touches);
        const angleDelta = shortestAngleDiff(state.touchGesture.startAngle, currentAngle);
        let nextBearing = normalizeAngle(groundMap.getBearing());
        let bearingChanged = false;
        if (!state.touchGesture.rotationUnlocked && Math.abs(angleDelta) >= TWO_TOUCH_ROTATE_THRESHOLD_DEG) {
            state.touchGesture.rotationUnlocked = true;
            state.touchRotateLatched = true;
        }
        if (state.touchGesture.rotationUnlocked) {
            unlockMapInteraction({force: true, dropFollow: true, dropOrientation: true});
            enterManualOrientationMode();
            nextBearing = normalizeAngle(state.touchGesture.startBearing - angleDelta);
            bearingChanged = true;
        } else if (followUserEnabled) {
            const followCenter = currentFollowUserZoomCenter();
            if (followCenter) {
                nextCenter = {lng: followCenter[0], lat: followCenter[1]};
                cancelFollowCameraAnimation();
            }
        }

        if (bearingChanged) {
            mapBearingDeg = nextBearing;
        }
        markInternalCameraUpdate(16);
        groundMap.jumpTo({
            center: [nextCenter.lng, nextCenter.lat], zoom: nextZoom, bearing: nextBearing,
        });
        updateUserMarkerRotation();
        rememberMapView();
        updateCenterControlAppearance();
    }), {passive: false, signal});

    const clearTouchGesture = (event) => {
        state.touchGesture = null;
        const touches = event && event.touches ? event.touches : [];
        if (touches.length === 0) {
            state.touchRotateLatched = false;
            state.touchCarryId = null;
            return;
        }
        if (touches.length === 1) {
            state.touchCarryId = touches[0].identifier;
            return;
        }
        state.touchCarryId = null;
    };
    canvas.addEventListener("touchend", safeMapCallback("map touchend", clearTouchGesture), {signal});
    canvas.addEventListener("touchcancel", safeMapCallback("map touchcancel", clearTouchGesture), {signal});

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
        restorePendingZoomIfPossible();
        updateZoomControlAppearance();
        syncOverlaySourcesNow();
        mapOverlaySyncedKey = "";
        syncMapOverlaysNow();
        updateGraticule();
        maybeAutoCenterOnUser();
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
        if (event && event.originalEvent) mapMovedByViewer = true;
    });
    onMap("moveend", "map moveend", () => {
        updateGraticule();
        rememberMapView();
        persistMapStateSoon();
        scheduleTileZoomDiscovery();
        updateZoomControlAppearance();
    });
    onMap("move", "map move", () => {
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
        if (isFollowZoomHolding()) {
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

    onMap("dragstart", "map dragstart", () => {
        cancelSmoothWheelRotation();
        suppressHighResPrefetch(300);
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

