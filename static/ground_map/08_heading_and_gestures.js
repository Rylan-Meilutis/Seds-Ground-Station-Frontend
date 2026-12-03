function fusedHeadingTarget() {
    const hasNative = Number.isFinite(nativeHeadingDeg);
    const hasDevice = Number.isFinite(deviceHeadingDeg);
    if (hasNative) return normalizeAngle(nativeHeadingDeg);
    if (hasDevice) return normalizeAngle(deviceHeadingDeg);
    return null;
}

function hasUsableUserHeading() {
    return Number.isFinite(fusedHeadingTarget()) || Number.isFinite(userHeadingDeg);
}

function currentUserUpBearingTarget() {
    if (Number.isFinite(userHeadingDisplayDeg)) return normalizeAngle(userHeadingDisplayDeg);
    if (Number.isFinite(userHeadingDeg)) return normalizeAngle(userHeadingDeg);
    const fused = fusedHeadingTarget();
    return Number.isFinite(fused) ? normalizeAngle(fused) : null;
}

function applyKnownUserUpBearingNow() {
    const target = currentUserUpBearingTarget();
    if (!Number.isFinite(target)) return false;
    if (!Number.isFinite(userHeadingDeg)) {
        userHeadingDeg = target;
    }
    if (!Number.isFinite(userHeadingDisplayDeg)) {
        userHeadingDisplayDeg = target;
    }
    if (!Number.isFinite(userHeadingCameraDeg)) {
        userHeadingCameraDeg = target;
    }
    if (!Number.isFinite(userHeadingIndicatorDeg)) {
        userHeadingIndicatorDeg = target;
    }
    mapBearingDeg = target;
    pendingUserUpRealign = false;
    return true;
}

function scheduleHeadingAnimation() {
    if (!mapRuntimeActive) return;
    if (headingAnimationFrame != null) return;
    headingAnimationLastFrameAt = performance.now();
    const step = safeMapCallback("heading animation frame", () => {
        if (!mapRuntimeActive) {
            headingAnimationFrame = null;
            return;
        }
        headingAnimationFrame = null;
        const now = performance.now();
        const rawDtMs = Math.max(1.0, now - (headingAnimationLastFrameAt || now));
        if (rawDtMs < USER_HEADING_VISUAL_SYNC_MIN_MS) {
            headingAnimationFrame = requestAnimationFrame(step);
            return;
        }
        const dtMs = Math.max(1.0, Math.min(80.0, rawDtMs));
        headingAnimationLastFrameAt = now;
        let visualChanged = false;
        let mapChanged = false;

        const arrowTarget = Number.isFinite(userHeadingDegRaw) ? userHeadingDegRaw : fusedHeadingTarget();
        if (Number.isFinite(arrowTarget)) {
            if (!Number.isFinite(userHeadingArrowDeg)) {
                userHeadingArrowDeg = normalizeAngle(arrowTarget);
                visualChanged = true;
            } else {
                const arrowDiff = shortestAngleDiff(userHeadingArrowDeg, arrowTarget);
                if (Math.abs(arrowDiff) >= USER_ORIENTATION_ARROW_DEADZONE_DEG) {
                    const alpha = 1.0 - Math.exp(-dtMs / USER_ORIENTATION_ARROW_CATCHUP_MS);
                    const arrowStep = Math.max(-USER_ORIENTATION_MAX_STEP_DEG * 2.0, Math.min(USER_ORIENTATION_MAX_STEP_DEG * 2.0, arrowDiff * alpha));
                    userHeadingArrowDeg = normalizeAngle(userHeadingArrowDeg + arrowStep);
                    visualChanged = true;
                }
            }
        }

        if (Number.isFinite(arrowTarget)) {
            if (!Number.isFinite(userHeadingDeg)) {
                userHeadingDeg = normalizeAngle(arrowTarget);
            } else {
                const filterDiff = shortestAngleDiff(userHeadingDeg, arrowTarget);
                const absFilterDiff = Math.abs(filterDiff);
                if (absFilterDiff >= USER_ORIENTATION_ARROW_DEADZONE_DEG) {
                    const gain = absFilterDiff >= USER_ORIENTATION_INPUT_DEADZONE_DEG ? (Number.isFinite(nativeHeadingDeg) ? Math.min(0.42, Math.max(0.12, absFilterDiff / 105.0)) : Math.min(0.22, Math.max(0.06, absFilterDiff / 190.0))) : USER_ORIENTATION_SMALL_ERROR_GAIN;
                    const filterStep = Math.max(-USER_ORIENTATION_MAX_STEP_DEG, Math.min(USER_ORIENTATION_MAX_STEP_DEG, filterDiff * gain));
                    userHeadingDeg = normalizeAngle(userHeadingDeg + filterStep);
                }
            }
        }

        if (Number.isFinite(userHeadingDeg)) {
            if (!Number.isFinite(userHeadingDisplayDeg)) {
                userHeadingDisplayDeg = userHeadingDeg;
            } else {
                const displayDiff = shortestAngleDiff(userHeadingDisplayDeg, userHeadingDeg);
                if (Math.abs(displayDiff) >= USER_ORIENTATION_DISPLAY_DEADZONE_DEG) {
                    const alpha = 1.0 - Math.exp(-dtMs / USER_ORIENTATION_DISPLAY_CATCHUP_MS);
                    const displayStep = Math.max(-USER_ORIENTATION_MAX_STEP_DEG, Math.min(USER_ORIENTATION_MAX_STEP_DEG, displayDiff * alpha));
                    userHeadingDisplayDeg = normalizeAngle(userHeadingDisplayDeg + displayStep);
                }
            }
        }

        const indicatorTarget = Number.isFinite(userHeadingArrowDeg) ? userHeadingArrowDeg : (Number.isFinite(userHeadingDisplayDeg) ? userHeadingDisplayDeg : userHeadingDeg);
        if (Number.isFinite(indicatorTarget)) {
            if (followUserEnabled && orientationMode === "user") {
                if (!Number.isFinite(userHeadingIndicatorDeg) || Math.abs(shortestAngleDiff(userHeadingIndicatorDeg, indicatorTarget)) >= USER_ORIENTATION_ARROW_DEADZONE_DEG) {
                    userHeadingIndicatorDeg = indicatorTarget;
                    visualChanged = true;
                }
            } else if (!Number.isFinite(userHeadingIndicatorDeg)) {
                userHeadingIndicatorDeg = indicatorTarget;
                visualChanged = true;
            } else {
                const indicatorDiff = shortestAngleDiff(userHeadingIndicatorDeg, indicatorTarget);
                if (Math.abs(indicatorDiff) >= USER_ORIENTATION_INDICATOR_DEADZONE_DEG) {
                    const alpha = 1.0 - Math.exp(-dtMs / USER_ORIENTATION_INDICATOR_CATCHUP_MS);
                    const indicatorStep = Math.max(-USER_ORIENTATION_MAX_STEP_DEG, Math.min(USER_ORIENTATION_MAX_STEP_DEG, indicatorDiff * alpha));
                    userHeadingIndicatorDeg = normalizeAngle(userHeadingIndicatorDeg + indicatorStep);
                    visualChanged = true;
                }
            }
        }

        if (followUserEnabled && orientationMode === "user" && Number.isFinite(userHeadingDisplayDeg) && !isOrientationModeAnimationActive()) {
            const nextBearing = normalizeAngle(userHeadingDisplayDeg);
            if (!Number.isFinite(userHeadingCameraDeg)) {
                const currentBearing = groundMap ? normalizeAngle(groundMap.getBearing()) : (Number.isFinite(mapBearingDeg) ? normalizeAngle(mapBearingDeg) : nextBearing);
                userHeadingCameraDeg = currentBearing;
            }
            const cameraDiff = shortestAngleDiff(userHeadingCameraDeg, nextBearing);
            if (pendingUserUpRealign || Math.abs(cameraDiff) >= USER_ORIENTATION_CAMERA_SETTLE_DEG) {
                const alpha = 1.0 - Math.exp(-dtMs / USER_ORIENTATION_CAMERA_CATCHUP_MS);
                const cameraStep = Math.max(-USER_ORIENTATION_MAX_STEP_DEG, Math.min(USER_ORIENTATION_MAX_STEP_DEG, cameraDiff * alpha));
                userHeadingCameraDeg = normalizeAngle(userHeadingCameraDeg + cameraStep);
                mapBearingDeg = userHeadingCameraDeg;
                pendingUserUpRealign = false;
                mapChanged = true;
            }
        }

        if (mapChanged) {
            // Not while the viewer pinches or double-taps (a jumpTo would end it); endMapGesture catches up.
            if (!isOrientationModeAnimationActive() && !viewerGestureInProgress()) {
                applyMapOrientation();
            }
        } else if (visualChanged) {
            updateUserMarkerRotationThrottled();
        }

        const displaySettled = !Number.isFinite(userHeadingDeg) || !Number.isFinite(userHeadingDisplayDeg) || Math.abs(shortestAngleDiff(userHeadingDisplayDeg, userHeadingDeg)) < USER_ORIENTATION_DISPLAY_DEADZONE_DEG;
        const arrowSettled = !Number.isFinite(arrowTarget) || !Number.isFinite(userHeadingArrowDeg) || Math.abs(shortestAngleDiff(userHeadingArrowDeg, arrowTarget)) < USER_ORIENTATION_ARROW_DEADZONE_DEG;
        const filterSettled = !Number.isFinite(arrowTarget) || !Number.isFinite(userHeadingDeg) || Math.abs(shortestAngleDiff(userHeadingDeg, arrowTarget)) < USER_ORIENTATION_ARROW_DEADZONE_DEG;
        const indicatorSettled = !Number.isFinite(indicatorTarget) || !Number.isFinite(userHeadingIndicatorDeg) || Math.abs(shortestAngleDiff(userHeadingIndicatorDeg, indicatorTarget)) < USER_ORIENTATION_INDICATOR_DEADZONE_DEG;
        const bearingSettled = orientationMode !== "user" || !followUserEnabled || !Number.isFinite(userHeadingDisplayDeg) || (Number.isFinite(userHeadingCameraDeg) && Math.abs(shortestAngleDiff(userHeadingCameraDeg, userHeadingDisplayDeg)) < USER_ORIENTATION_CAMERA_SETTLE_DEG);

        if (!(arrowSettled && filterSettled && displaySettled && indicatorSettled && bearingSettled)) {
            headingAnimationFrame = requestAnimationFrame(step);
        }
    });
    headingAnimationFrame = requestAnimationFrame(step);
}

function applyMapOrientation(options = {}) {
    if (!groundMap) return;
    const animate = options && options.animate === true;
    const durationMs = Math.max(0, Number(options && options.durationMs) || ORIENTATION_MODE_ANIMATION_MS);
    const targetBearing = normalizeAngle(mapBearingDeg);
    const currentBearing = normalizeAngle(groundMap.getBearing());
    const cameraDiff = Math.abs(shortestAngleDiff(currentBearing, targetBearing));
    const minCameraDiff = orientationMode === "user" ? 0.005 : 0.05;
    if (cameraDiff > minCameraDiff) {
        markInternalCameraUpdate(animate ? durationMs + 80 : (orientationMode === "user" ? 32 : 250));
        if (animate && typeof groundMap.easeTo === "function") {
            const targetBeforeStop = targetBearing;
            orientationModeAnimationUntilMs = Date.now() + durationMs + 40;
            orientationModeSettleUntilMs = orientationModeAnimationUntilMs + 180;
            try {
                if (typeof groundMap.stop === "function") {
                    groundMap.stop();
                }
            } catch (e) {
            }
            mapBearingDeg = targetBeforeStop;
            groundMap.easeTo({
                bearing: targetBeforeStop, duration: durationMs, easing: (t) => 1 - Math.pow(1 - t, 3), essential: true,
            });
        } else {
            groundMap.jumpTo({bearing: targetBearing});
        }
    }
    updateUserMarkerRotation();
    if (animate) {
        syncWindowMapControlState();
        persistMapStateSoon();
    } else {
        rememberMapView();
    }
}

/** Hands the heading to the 3D map (whole-degree changes only). */
function publishUserHeading(target) {
    try {
        const previous = Number(window.__gs26_user_heading_deg);
        window.__gs26_user_heading_deg = target;
        if (Number.isFinite(previous) && Math.abs(shortestAngleDiff(previous, target)) < 1.0) return;
        window.dispatchEvent(new CustomEvent("gs26-user-heading"));
    } catch (e) {
    }
}

function applyFusedHeading() {
    const target = fusedHeadingTarget();
    if (!Number.isFinite(target)) return;

    userHeadingDegRaw = target;
    publishUserHeading(target);

    if (!Number.isFinite(userHeadingDeg)) {
        userHeadingDeg = target;
    } else {
        const diff = shortestAngleDiff(userHeadingDeg, target);
        const absDiff = Math.abs(diff);
        if (absDiff >= USER_ORIENTATION_ARROW_DEADZONE_DEG) {
            const gain = absDiff >= USER_ORIENTATION_INPUT_DEADZONE_DEG ? (Number.isFinite(nativeHeadingDeg) ? Math.min(0.42, Math.max(0.12, absDiff / 105.0)) : Math.min(0.22, Math.max(0.06, absDiff / 190.0))) : USER_ORIENTATION_SMALL_ERROR_GAIN;
            const step = Math.max(-USER_ORIENTATION_MAX_STEP_DEG, Math.min(USER_ORIENTATION_MAX_STEP_DEG, diff * gain));
            userHeadingDeg = normalizeAngle(userHeadingDeg + step);
        }
    }

    if (!Number.isFinite(userHeadingDisplayDeg)) {
        userHeadingDisplayDeg = userHeadingDeg;
    }

    if (followUserEnabled && orientationMode === "user") {
        userHeadingIndicatorDeg = userHeadingDisplayDeg;
    } else if (!Number.isFinite(userHeadingIndicatorDeg)) {
        userHeadingIndicatorDeg = userHeadingDisplayDeg;
    }

    scheduleHeadingAnimation();
}

function setGroundMapUserHeading(deg) {
    if (!Number.isFinite(deg)) return;
    nativeHeadingDeg = normalizeAngle(deg);
    applyFusedHeading();
}

function stopBrowserHeadingSyncLoop() {
    if (browserHeadingSyncTimer == null) return;
    try {
        clearTimeout(browserHeadingSyncTimer);
    } catch (e) {
    }
    browserHeadingSyncTimer = null;
}

function scheduleBrowserHeadingSyncLoop() {
    if (!mapRuntimeActive || !Number.isFinite(deviceHeadingDeg)) return;
    applyFusedHeading();
}

/**
 * The compass heading of the top of the screen from a device orientation event: iOS gives it
 * (webkitCompassHeading); elsewhere alpha turns counter-clockwise from north, so the heading is
 * 360 - alpha. The screen's own rotation (landscape) is added. Null without one.
 */
function compassHeadingFromOrientation(event, screenAngleDeg) {
    let heading = null;
    if (typeof event.webkitCompassHeading === "number" && Number.isFinite(event.webkitCompassHeading)) {
        heading = event.webkitCompassHeading;
    } else if (typeof event.alpha === "number" && Number.isFinite(event.alpha)) {
        heading = 360 - event.alpha;
    }
    if (heading == null) return null;
    return normalizeAngle(heading + (Number(screenAngleDeg) || 0));
}

function screenRotationDeg() {
    try {
        if (window.screen && window.screen.orientation && Number.isFinite(window.screen.orientation.angle)) return window.screen.orientation.angle;
        if (Number.isFinite(window.orientation)) return Number(window.orientation);
    } catch (e) {
    }
    return 0;
}

function handleOrientation(event) {
    const heading = compassHeadingFromOrientation(event, screenRotationDeg());
    if (heading == null) return;
    deviceHeadingDeg = heading;
    applyFusedHeading();
}

function initCompassOnce() {
    if (compassInitialized) return;
    if (window.__gs26_disable_compass === true) return;
    if (!window.DeviceOrientationEvent) return;

    const Dev = DeviceOrientationEvent;
    if (typeof Dev.requestPermission === "function") {
        const key = "gs26_compass_permission_v1";
        let saved = "";
        try {
            saved = window.localStorage ? (window.localStorage.getItem(key) || "") : "";
        } catch (e) {
        }

        if (saved === "granted") {
            compassInitialized = true;
            window.addEventListener("deviceorientation", safeMapCallback("device orientation", handleOrientation));
            return;
        }
        if (saved === "denied") return;
        if (window.__gs26_compass_permission_request_allowed !== true) return;

        compassInitialized = true;
        Dev.requestPermission()
            .then((value) => {
                try {
                    if (window.localStorage) window.localStorage.setItem(key, value || "denied");
                } catch (e) {
                }
                if (value === "granted") {
                    window.addEventListener("deviceorientation", safeMapCallback("device orientation", handleOrientation));
                }
            })
            .catch(() => {
                try {
                    if (window.localStorage) window.localStorage.setItem(key, "denied");
                } catch (e) {
                }
            });
    } else {
        compassInitialized = true;
        // Chrome on Android gives a compass heading only through the absolute event.
        const eventName = "ondeviceorientationabsolute" in window ? "deviceorientationabsolute" : "deviceorientation";
        window.addEventListener(eventName, safeMapCallback("device orientation", handleOrientation));
    }
}

/** Whether a compass can answer here (now, or after the permission prompt a tap can show). */
function compassPossible() {
    if (hasUsableUserHeading()) return true;
    if (window.__gs26_disable_compass === true || !window.DeviceOrientationEvent) return false;
    return typeof DeviceOrientationEvent.requestPermission === "function" || (navigator.maxTouchPoints || 0) > 0;
}

/** From a tap: lets iOS ask for the compass (it only asks inside a user gesture). */
function requestCompassFromGesture() {
    window.__gs26_compass_permission_request_allowed = true;
    initCompassOnce();
}

function applyPendingCenterIfPossible() {
    if (!groundMap) return;
    try {
        const lat = Number(window.__gs26_pending_center_lat);
        const lon = Number(window.__gs26_pending_center_lon);
        if (!Number.isFinite(lat) || !Number.isFinite(lon)) return;
        window.__gs26_pending_center_lat = NaN;
        window.__gs26_pending_center_lon = NaN;
        markInternalCameraUpdate(250);
        groundMap.jumpTo({center: [lon, lat], bearing: mapBearingDeg});
        rememberMapView();
    } catch (e) {
    }
}

function applyFollowUserIfPossible() {
    if (!groundMap || !followUserEnabled) return;
    if (Date.now() < suppressFollowCameraUntilMs) return;
    const visualTarget = currentUserAnchorLatLng();
    if (!Array.isArray(visualTarget)) return;
    scheduleFollowCameraUpdate(visualTarget);
}

function unlockMapInteraction(options) {
    const force = !!(options && options.force);
    const dropFollow = options && Object.prototype.hasOwnProperty.call(options, "dropFollow") ? !!options.dropFollow : true;
    const dropOrientation = !!(options && options.dropOrientation);
    let changed = false;
    if (dropFollow && followUserEnabled) {
        followUserEnabled = false;
        followEnableGuardUntilMs = 0;
        followCameraCenterLocked = false;
        changed = true;
    }
    if (dropOrientation && (force || orientationMode !== "manual")) {
        orientationMode = "manual";
        pendingUserUpRealign = false;
        changed = true;
    }
    if (!changed) return;

    suppressFollowDisableUntilMs = 0;
    syncWindowMapControlState();
    persistMapState();
    try {
        if (!followUserEnabled) {
            window.dispatchEvent(new CustomEvent("gs26-follow-user-changed", {
                detail: {enabled: false},
            }));
        }
    } catch (e) {
    }
    updateCenterControlAppearance();
}

function disableFollowUserFromMapInteraction() {
    unlockMapInteraction({force: false, dropFollow: true, dropOrientation: true});
}

function syncRequestedMapControlState() {
    try {
        const requested = window.__gs26_follow_user_enabled;
        if (requested != null) {
            const enabled = String(requested) === "true";
            const guard = Number(window.__gs26_follow_user_enable_guard_until || 0);
            followUserEnabled = enabled || (Number.isFinite(guard) && guard > Date.now());
        }

        const requestedMode = String(window.__gs26_map_orientation_mode || "");
        if (requestedMode === "user" || requestedMode === "north" || requestedMode === "manual") {
            orientationMode = requestedMode;
        }

        const requestedBearing = Number(window.__gs26_map_bearing_deg);
        if (Number.isFinite(requestedBearing)) {
            mapBearingDeg = normalizeAngle(requestedBearing);
        }
    } catch (e) {
    }
    updateCenterControlAppearance();
}

function setGroundMapOrientationMode(mode) {
    cancelSmoothWheelRotation();
    const previousMode = orientationMode;
    orientationMode = mode === "user" ? "user" : (mode === "manual" ? "manual" : "north");
    pendingUserUpRealign = orientationMode === "user";
    if (orientationMode === "north") {
        mapBearingDeg = 0;
        pendingUserUpRealign = false;
    } else if (orientationMode === "user" && followUserEnabled) {
        const headingTarget = fusedHeadingTarget();
        if (Number.isFinite(headingTarget)) {
            userHeadingDegRaw = headingTarget;
        }
        applyKnownUserUpBearingNow();
    }
    syncWindowMapControlState();
    persistMapState();
    applyMapOrientation({
        animate: previousMode !== orientationMode || orientationMode === "north",
        durationMs: ORIENTATION_MODE_ANIMATION_MS,
    });
    scheduleHeadingAnimation();
    updateCenterControlAppearance();
}

function enterManualOrientationMode() {
    if (orientationMode !== "manual") {
        orientationMode = "manual";
        pendingUserUpRealign = false;
        syncWindowMapControlState();
    }
    updateCenterControlAppearance();
}

function wheelDeltaPixels(event, value) {
    const delta = Number(value);
    if (!Number.isFinite(delta)) return 0;
    if (event && event.deltaMode === 1) return delta * 16;
    if (event && event.deltaMode === 2) return delta * 120;
    return delta;
}

function wheelRotationDeltaDeg(event) {
    if (!event) return 0;
    const deltaX = wheelDeltaPixels(event, event.deltaX);
    const deltaY = wheelDeltaPixels(event, event.deltaY);
    if (event.shiftKey && Math.abs(deltaY) >= 1) {
        return deltaY * WHEEL_ROTATE_DEG_PER_PIXEL;
    }
    if (horizontalWheelDominates(deltaX, deltaY)) {
        return deltaX * WHEEL_ROTATE_DEG_PER_PIXEL;
    }
    return 0;
}

function wheelGestureIntent(event) {
    if (!event) return null;
    const now = Date.now();
    if (wheelGestureMode && now - wheelGestureLastAtMs <= WHEEL_GESTURE_LOCK_MS) {
        wheelGestureLastAtMs = now;
        return wheelGestureMode;
    }

    const deltaX = wheelDeltaPixels(event, event.deltaX);
    const deltaY = wheelDeltaPixels(event, event.deltaY);
    let nextMode = null;
    if (event.shiftKey && Math.abs(deltaY) >= 1) {
        nextMode = "rotate";
    } else if (verticalWheelDominates(deltaX, deltaY) || wheelZoomWouldExceedLimit(deltaY)) {
        nextMode = "zoom";
    } else if (horizontalWheelDominates(deltaX, deltaY)) {
        nextMode = "rotate";
    }

    wheelGestureMode = nextMode;
    wheelGestureLastAtMs = nextMode ? now : 0;
    return nextMode;
}

function horizontalWheelDominates(deltaX, deltaY) {
    const absX = Math.abs(deltaX);
    const absY = Math.abs(deltaY);
    return absX >= 1 && absX >= Math.max(1, absY * WHEEL_ROTATE_AXIS_DOMINANCE);
}

function verticalWheelDominates(deltaX, deltaY) {
    const absX = Math.abs(deltaX);
    const absY = Math.abs(deltaY);
    return absY >= 1 && absY > absX;
}

function wheelZoomWouldExceedLimit(deltaY) {
    if (!groundMap || !Number.isFinite(deltaY) || Math.abs(deltaY) < 1) return false;
    const zoom = groundMap.getZoom();
    if (!Number.isFinite(zoom)) return false;
    if (deltaY < 0 && Number.isFinite(currentMaxZoom)) {
        return zoom >= currentMaxZoom - WHEEL_ZOOM_LIMIT_EPSILON;
    }
    if (deltaY > 0) {
        return zoom <= effectiveMinZoom() + WHEEL_ZOOM_LIMIT_EPSILON;
    }
    return false;
}

function cancelSmoothWheelRotation() {
    if (wheelRotateFrame != null) {
        cancelAnimationFrame(wheelRotateFrame);
        wheelRotateFrame = null;
    }
    wheelRotateTargetBearing = null;
}

function stepSmoothWheelRotation() {
    try {
        wheelRotateFrame = null;
        if (!groundMap || !Number.isFinite(wheelRotateTargetBearing)) {
            cancelSmoothWheelRotation();
            return;
        }

        const currentBearing = normalizeAngle(groundMap.getBearing());
        const diff = shortestAngleDiff(currentBearing, wheelRotateTargetBearing);
        const settled = Math.abs(diff) <= WHEEL_ROTATE_SETTLE_DEG;
        const nextBearing = settled ? normalizeAngle(wheelRotateTargetBearing) : normalizeAngle(currentBearing + diff * WHEEL_ROTATE_EASE);

        markInternalCameraUpdate(80);
        mapBearingDeg = nextBearing;
        try {
            groundMap.jumpTo({bearing: nextBearing});
        } catch (e) {
            cancelSmoothWheelRotation();
            return;
        }
        syncWindowMapControlState();
        updateUserMarkerRotation();
        rememberMapView();
        updateCenterControlAppearance();

        if (settled) {
            wheelRotateTargetBearing = null;
            persistMapStateSoon();
            return;
        }

        wheelRotateFrame = requestAnimationFrame(stepSmoothWheelRotation);
    } catch (error) {
        reportMapRuntimeError("wheel rotation frame", error);
        cancelSmoothWheelRotation();
    }
}

function rotateMapFromWheel(deltaDeg) {
    const delta = Number(deltaDeg);
    if (!groundMap || !Number.isFinite(delta)) return;
    const baseBearing = Number.isFinite(wheelRotateTargetBearing) ? wheelRotateTargetBearing : normalizeAngle(groundMap.getBearing());
    wheelRotateTargetBearing = normalizeAngle(baseBearing + delta);
    if (wheelRotateFrame == null) {
        wheelRotateFrame = requestAnimationFrame(stepSmoothWheelRotation);
    }
}

function adjustGroundMapBearing(deltaDeg) {
    const delta = Number(deltaDeg);
    if (!Number.isFinite(delta)) return;
    cancelSmoothWheelRotation();
    orientationMode = "manual";
    pendingUserUpRealign = false;
    mapBearingDeg = normalizeAngle(mapBearingDeg + delta);
    syncWindowMapControlState();
    persistMapState();
    applyMapOrientation();
}

function setGroundMapBearing(deg) {
    if (!Number.isFinite(deg)) return;
    cancelSmoothWheelRotation();
    orientationMode = "manual";
    pendingUserUpRealign = false;
    mapBearingDeg = normalizeAngle(deg);
    syncWindowMapControlState();
    persistMapState();
    applyMapOrientation();
}

function setGroundMapFollowUser(enabled) {
    followUserEnabled = enabled === true;
    if (!followUserEnabled) {
        pendingUserUpRealign = false;
        followCameraCenterLocked = false;
    }
    followEnableGuardUntilMs = followUserEnabled ? Date.now() + 5000 : 0;
    syncWindowMapControlState();
    try {
        window.dispatchEvent(new CustomEvent("gs26-follow-user-changed", {
            detail: {enabled: followUserEnabled},
        }));
    } catch (e) {
    }
    if (followUserEnabled && orientationMode === "user") {
        applyKnownUserUpBearingNow();
    }
    if (followUserEnabled) {
        applyFollowUserIfPossible();
    }
    persistMapState();
    applyMapOrientation();
    updateCenterControlAppearance();
}

function centerOnUserNow() {
    if (!groundMap) return false;
    const visualTarget = currentUserAnchorLatLng();
    if (!Array.isArray(visualTarget)) return false;
    snapFollowCameraTo(visualTarget);
    return true;
}

function activateLocateControl() {
    requestCompassFromGesture();
    if (!followUserEnabled) {
        setGroundMapFollowUser(true);
        centerOnUserNow();
        return;
    }

    if (orientationMode !== "user" && compassPossible()) {
        setGroundMapOrientationMode("user");
        centerOnUserNow();
        return;
    }

    setGroundMapFollowUser(false);
    enterManualOrientationMode();
    updateCenterControlAppearance();
}

function trackedAssetTitle() {
    return window.__gs26_tracked_asset_title || trackedAssetLabel || "Tracked Asset";
}

// The map container's size as a ResizeObserver last reported it. Tile work asks
// whether the map shows several times per tile; reading clientWidth there forced
// a style and layout pass each time the page had changed since the last frame
// (with the 3D view open, every frame does), so the size is observed instead.
let groundMapObservedContainer = null;
let groundMapContainerObserver = null;
let groundMapContainerSize = [0, 0];

function groundMapContainerHasSize(container) {
    if (typeof ResizeObserver !== "function") {
        return (container.clientWidth || 0) > 0 && (container.clientHeight || 0) > 0;
    }
    if (groundMapObservedContainer !== container) {
        if (groundMapContainerObserver) groundMapContainerObserver.disconnect();
        groundMapContainerObserver = new ResizeObserver((entries) => {
            const rect = entries[entries.length - 1]?.contentRect;
            if (rect) groundMapContainerSize = [rect.width, rect.height];
        });
        groundMapContainerObserver.observe(container);
        groundMapObservedContainer = container;
        // Until the first observation: one read.
        groundMapContainerSize = [container.clientWidth || 0, container.clientHeight || 0];
    }
    return groundMapContainerSize[0] > 0 && groundMapContainerSize[1] > 0;
}

function isGroundMapVisibleForPrefetch() {
    if (!groundMap || typeof document === "undefined") return false;
    if (document.visibilityState && document.visibilityState !== "visible") return false;
    try {
        const container = groundMap.getContainer ? groundMap.getContainer() : null;
        if (!container) return false;
        return groundMapContainerHasSize(container);
    } catch (e) {
        return false;
    }
}

// Set by the app while a local station (demo, replay bundle) is selected:
// tiles come from it ("z/x/y" -> bytes) and nothing is fetched or cached.
function localStationTiles() {
    return window.__gs26LocalTiles instanceof Map ? window.__gs26LocalTiles : null;
}

function shouldRunBrowserMapPrefetch() {
    return !localStationTiles();
}

function shouldRunHighResBrowserMapPrefetch() {
    return !localStationTiles();
}

function highResPrefetchConcurrencyLimit() {
    if (isBrowserHostedMapRuntime()) return HIGH_RES_PREFETCH_CONCURRENCY_WEB;
    if (isDesktopNativeMapRuntime()) return HIGH_RES_PREFETCH_CONCURRENCY_NATIVE_DESKTOP;
    return HIGH_RES_PREFETCH_CONCURRENCY;
}

function trackingPrefetchIntervalMs() {
    return isBrowserHostedMapRuntime() ? TRACKING_PREFETCH_INTERVAL_MS_WEB : TRACKING_PREFETCH_INTERVAL_MS;
}

function trackingPrefetchDelayMs() {
    return isBrowserHostedMapRuntime() ? TRACKING_PREFETCH_DELAY_MS_WEB : TRACKING_PREFETCH_DELAY_MS;
}

function trackingPrefetchConcurrencyLimit() {
    return (isBrowserHostedMapRuntime() || isDesktopNativeMapRuntime()) ? TRACKING_PREFETCH_CONCURRENCY_WEB : TRACKING_PREFETCH_CONCURRENCY;
}

function highResPrefetchIdleDelayMs() {
    if (isBrowserHostedMapRuntime()) return HIGH_RES_PREFETCH_IDLE_DELAY_MS_WEB;
    if (isDesktopNativeMapRuntime()) return HIGH_RES_PREFETCH_IDLE_DELAY_MS_NATIVE_DESKTOP;
    return HIGH_RES_PREFETCH_IDLE_DELAY_MS;
}

