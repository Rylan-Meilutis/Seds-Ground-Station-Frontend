function snapFollowCameraTo(latLng) {
    if (!groundMap || !Array.isArray(latLng)) return;
    pendingFollowCameraLatLng = null;
    followCameraVisualPoint = null;
    followCameraVelocityXPps = 0;
    followCameraVelocityYPps = 0;
    if (followCameraFrame != null) {
        try {
            cancelAnimationFrame(followCameraFrame);
        } catch (e) {
        }
        followCameraFrame = null;
    }
    // A jumpTo would end the viewer's gesture; following catches up when it ends (endMapGesture).
    if (!followUserEnabled || Date.now() < suppressFollowCameraUntilMs || viewerGestureInProgress()) return;
    followCameraCenterLocked = true;
    markInternalCameraUpdate(120);
    try {
        groundMap.jumpTo({
            center: [latLng[1], latLng[0]], bearing: mapBearingDeg,
        });
        rememberMapView();
        persistMapStateSoon();
        syncWindowMapControlState();
    } catch (e) {
    }
}

function currentFollowUserZoomCenter() {
    if (!followUserEnabled) return null;
    const visual = currentUserAnchorLatLng();
    if (!Array.isArray(visual)) return null;
    const lat = Number(visual[0]);
    const lon = Number(visual[1]);
    if (!Number.isFinite(lat) || !Number.isFinite(lon)) return null;
    return [lon, lat];
}

function cancelFollowCameraAnimation() {
    pendingFollowCameraLatLng = null;
    followCameraVisualPoint = null;
    followCameraVelocityXPps = 0;
    followCameraVelocityYPps = 0;
    followCameraCenterLocked = false;
    if (followCameraFrame != null) {
        try {
            cancelAnimationFrame(followCameraFrame);
        } catch (e) {
        }
        followCameraFrame = null;
    }
}

function cancelFollowZoomAnimation() {
    if (followZoomAnimationFrame != null) {
        try {
            cancelAnimationFrame(followZoomAnimationFrame);
        } catch (e) {
        }
        followZoomAnimationFrame = null;
    }
}

function beginFollowZoomHold(durationMs) {
    const until = Date.now() + Math.max(120, Number(durationMs) || 0) + 140;
    followZoomHoldUntilMs = Math.max(followZoomHoldUntilMs, until);
    suppressFollowCameraUntilMs = Math.max(suppressFollowCameraUntilMs, until);
    cancelFollowCameraAnimation();
}

function isFollowZoomHolding() {
    return followUserEnabled && Date.now() < followZoomHoldUntilMs;
}

function recenterFollowUserDuringZoom(zoom) {
    const center = currentFollowUserZoomCenter();
    if (!groundMap || !center) return false;
    const nextZoom = Number(zoom);
    markInternalCameraUpdate(80);
    try {
        const options = {
            center, bearing: mapBearingDeg,
        };
        if (Number.isFinite(nextZoom)) {
            options.zoom = nextZoom;
        }
        groundMap.jumpTo(options);
        return true;
    } catch (e) {
        return false;
    }
}

function animateFollowZoomTo(targetZoom, durationMs) {
    if (!groundMap) return false;
    const startZoom = Number(groundMap.getZoom && groundMap.getZoom());
    const endZoom = Number(targetZoom);
    if (!Number.isFinite(startZoom) || !Number.isFinite(endZoom)) return false;
    cancelFollowZoomAnimation();
    beginFollowZoomHold(durationMs);
    const startedAt = performance.now();
    const duration = Math.max(1, Number(durationMs) || ZOOM_BUTTON_ANIMATION_MS);
    const ease = (t) => t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
    const step = safeMapCallback("follow zoom animation frame", () => {
        if (!groundMap || !followUserEnabled) {
            followZoomAnimationFrame = null;
            return;
        }
        const elapsed = performance.now() - startedAt;
        const t = Math.max(0, Math.min(1, elapsed / duration));
        const zoom = startZoom + (endZoom - startZoom) * ease(t);
        if (!recenterFollowUserDuringZoom(zoom)) {
            followZoomAnimationFrame = null;
            return;
        }
        updateZoomControlAppearance();
        if (t >= 1) {
            followZoomAnimationFrame = null;
            followZoomHoldUntilMs = Math.max(followZoomHoldUntilMs, Date.now() + 180);
            return;
        }
        followZoomAnimationFrame = requestAnimationFrame(step);
    });
    followZoomAnimationFrame = requestAnimationFrame(step);
    return true;
}

function holdFollowUserAtScreenCenterForZoom(options = {}) {
    if (!groundMap) return null;
    const center = currentFollowUserZoomCenter();
    if (!center) return null;
    beginFollowZoomHold(options && Number.isFinite(Number(options.durationMs)) ? Number(options.durationMs) : 120);
    const zoom = Number(options.zoom);
    markInternalCameraUpdate(120);
    try {
        const jumpOptions = {
            center, bearing: mapBearingDeg,
        };
        if (Number.isFinite(zoom)) {
            jumpOptions.zoom = zoom;
        }
        groundMap.jumpTo(jumpOptions);
    } catch (e) {
    }
    return center;
}

function applyFollowWheelZoom(deltaY) {
    if (!groundMap || !followUserEnabled) return false;
    const center = currentFollowUserZoomCenter();
    if (!center) return false;
    const currentZoom = Number(groundMap.getZoom && groundMap.getZoom());
    if (!Number.isFinite(currentZoom)) return false;
    const dy = Number(deltaY);
    if (!Number.isFinite(dy) || Math.abs(dy) < 0.01) return false;
    const maxZoom = Number.isFinite(currentMaxZoom) ? currentMaxZoom : DEFAULT_MAX_NATIVE_ZOOM + DEFAULT_MAX_OVERZOOM_DELTA;
    const nextZoom = Math.max(effectiveMinZoom(), Math.min(maxZoom, currentZoom - dy * 0.004));
    if (Math.abs(nextZoom - currentZoom) <= WHEEL_ZOOM_LIMIT_EPSILON) {
        holdFollowUserAtScreenCenterForZoom({zoom: currentZoom});
        updateZoomControlAppearance();
        return true;
    }
    zoomButtonTargetZoom = null;
    suppressHighResPrefetch(300);
    holdFollowUserAtScreenCenterForZoom({zoom: nextZoom});
    rememberMapView();
    persistMapStateSoon();
    scheduleTrackingTilePrefetch();
    updateZoomControlAppearance();
    return true;
}

function followCameraDistancePx(latLng) {
    if (!groundMap || !Array.isArray(latLng)) return Infinity;
    try {
        const center = groundMap.getCenter();
        const centerPoint = groundMap.project(center);
        const targetPoint = groundMap.project({lat: latLng[0], lng: latLng[1]});
        return Math.hypot(targetPoint.x - centerPoint.x, targetPoint.y - centerPoint.y);
    } catch (e) {
        return Infinity;
    }
}

function scheduleFollowCameraUpdate(latLng) {
    if (!mapRuntimeActive || !groundMap || !Array.isArray(latLng)) return;
    if (Date.now() < suppressFollowCameraUntilMs || viewerGestureInProgress()) return;
    if (followCameraDistancePx(latLng) <= FOLLOW_CAMERA_LOCK_DISTANCE_PX) {
        snapFollowCameraTo(latLng);
        return;
    }
    followCameraCenterLocked = false;
    pendingFollowCameraLatLng = [latLng[0], latLng[1]];
    if (followCameraFrame != null) return;
    followCameraLastFrameAt = performance.now();
    const step = safeMapCallback("follow camera frame", () => {
        const target = pendingFollowCameraLatLng;
        if (!mapRuntimeActive || !groundMap || !followUserEnabled || !Array.isArray(target) || Date.now() < suppressFollowCameraUntilMs || viewerGestureInProgress()) {
            followCameraFrame = null;
            return;
        }
        if (isOrientationModeSettling()) {
            followCameraFrame = requestAnimationFrame(step);
            return;
        }
        const now = performance.now();
        const rawDtMs = Math.max(1.0, now - (followCameraLastFrameAt || now));
        if (rawDtMs < FOLLOW_CAMERA_FRAME_MIN_INTERVAL_MS) {
            followCameraFrame = requestAnimationFrame(step);
            return;
        }
        const dtMs = Math.max(1.0, Math.min(50.0, rawDtMs));
        followCameraLastFrameAt = now;
        let center;
        let centerPoint;
        let targetPoint;
        try {
            center = groundMap.getCenter();
            centerPoint = groundMap.project(center);
            targetPoint = groundMap.project({lat: target[0], lng: target[1]});
        } catch (e) {
            followCameraFrame = null;
            return;
        }
        const errorX = targetPoint.x - centerPoint.x;
        const errorY = targetPoint.y - centerPoint.y;
        const distancePx = Math.hypot(errorX, errorY);
        if (rawDtMs >= FOLLOW_CAMERA_FRAME_STALL_SNAP_MS) {
            snapFollowCameraTo(target);
            followCameraVisualPoint = targetPoint;
            followCameraVelocityXPps = 0;
            followCameraVelocityYPps = 0;
            pendingFollowCameraLatLng = null;
            followCameraFrame = null;
            return;
        }
        if (distancePx <= FOLLOW_CAMERA_LOCK_DISTANCE_PX) {
            snapFollowCameraTo(target);
            followCameraVisualPoint = targetPoint;
            followCameraVelocityXPps = 0;
            followCameraVelocityYPps = 0;
            pendingFollowCameraLatLng = null;
            followCameraFrame = null;
            return;
        }
        const alpha = Math.min(1.0, 1.0 - Math.exp(-dtMs / FOLLOW_CAMERA_CATCHUP_MS));
        let stepX = errorX * alpha;
        let stepY = errorY * alpha;
        let stepLen = Math.hypot(stepX, stepY);
        if (stepLen >= distancePx - FOLLOW_CAMERA_SETTLE_EPSILON_PX) {
            stepX = errorX;
            stepY = errorY;
            stepLen = distancePx;
        }
        const adaptiveMaxStepPx = Math.max(FOLLOW_CAMERA_MIN_STEP_PX, Math.min(FOLLOW_CAMERA_MAX_STEP_PX, distancePx * FOLLOW_CAMERA_STEP_DISTANCE_RATIO));
        if (stepLen > adaptiveMaxStepPx) {
            const scale = adaptiveMaxStepPx / stepLen;
            stepX *= scale;
            stepY *= scale;
        }
        followCameraVelocityXPps = 0;
        followCameraVelocityYPps = 0;
        followCameraVisualPoint = {
            x: centerPoint.x + stepX, y: centerPoint.y + stepY,
        };
        let nextCenter;
        try {
            nextCenter = groundMap.unproject(followCameraVisualPoint);
        } catch (e) {
            followCameraFrame = null;
            return;
        }
        markInternalCameraUpdate(80);
        try {
            groundMap.jumpTo({
                center: [nextCenter.lng, nextCenter.lat], bearing: mapBearingDeg,
            });
        } catch (e) {
            followCameraFrame = null;
            return;
        }
        syncWindowMapControlState();
        persistMapStateSoon();
        followCameraFrame = requestAnimationFrame(step);
    });
    followCameraFrame = requestAnimationFrame(step);
}

function setUserMarkerVisualLatLng(latLng, options = {}) {
    if (!Array.isArray(latLng)) return;
    userMarkerDisplayedLatLng = [latLng[0], latLng[1]];
    const followTarget = options && Array.isArray(options.followTarget) ? options.followTarget : userMarkerDisplayedLatLng;
    if (mapRuntimeActive && followUserEnabled && groundMap && options.skipFollow !== true) {
        if (isFollowZoomHolding()) {
            recenterFollowUserDuringZoom();
        } else if (followCameraCenterLocked) {
            snapFollowCameraTo(followTarget);
        } else if (followCameraDistancePx(followTarget) <= FOLLOW_CAMERA_LOCK_DISTANCE_PX) {
            snapFollowCameraTo(followTarget);
        } else {
            scheduleFollowCameraUpdate(followTarget);
        }
    }
    scheduleOverlaySourceSync();
}

function currentUserMarkerVisualLatLng() {
    const displayed = Array.isArray(userMarkerDisplayedLatLng) ? userMarkerDisplayedLatLng : null;
    const anim = userMarkerAnimation;
    if (!anim) return displayed;
    return displayed || (Array.isArray(anim.target) ? [anim.target[0], anim.target[1]] : null);
}

function cancelUserMarkerAnimation() {
    if (followCameraFrame != null) {
        try {
            cancelAnimationFrame(followCameraFrame);
        } catch (e) {
        }
    }
    followCameraFrame = null;
    pendingFollowCameraLatLng = null;
    followCameraLastFrameAt = 0;
    followCameraVisualPoint = null;
    followCameraVelocityXPps = 0;
    followCameraVelocityYPps = 0;
    if (userMarkerAnimationFrame != null) {
        try {
            cancelAnimationFrame(userMarkerAnimationFrame);
        } catch (e) {
        }
    }
    userMarkerAnimationFrame = null;
    userMarkerAnimation = null;
}

function cancelHeadingAnimation() {
    if (headingAnimationFrame != null) {
        try {
            cancelAnimationFrame(headingAnimationFrame);
        } catch (e) {
        }
    }
    headingAnimationFrame = null;
}

function setGroundMapRuntimeActive(active) {
    mapRuntimeRequested = active !== false;
    applyGroundMapRuntimeActive();
    setPrecacheMapTabShowing(mapRuntimeRequested);
}

// A map that is off screen or under the 3D view draws nothing at all. MapLibre
// asks for every frame through triggerRepaint (tiles arriving, fades, the style
// loading, a source changing), and MapLibre 5 also draws at once through redraw
// when its container is resized; so while paused both only note that a frame is
// due. On resume the map is resized to its container and drawn once with
// everything that arrived meanwhile.
function setGroundMapPaintPaused(map, paused) {
    if (!map || typeof map.triggerRepaint !== "function") return;
    const isPaused = Object.prototype.hasOwnProperty.call(map, "triggerRepaint");
    if (paused) {
        if (isPaused) return;
        map.__gs26RepaintDue = false;
        map.triggerRepaint = function () {
            this.__gs26RepaintDue = true;
            return this;
        };
        if (typeof map.redraw === "function") map.redraw = map.triggerRepaint;
        return;
    }
    if (!isPaused) return;
    delete map.triggerRepaint;
    if (Object.prototype.hasOwnProperty.call(map, "redraw")) delete map.redraw;
    map.__gs26RepaintDue = false;
    try {
        map.resize();
    } catch (e) {
    }
    map.triggerRepaint();
}

// Leaving the map tab removes the MapLibre map once its container has left the
// page: its WebGL context, its tile requests and decoding, its window listeners
// and gesture hooks all go with it (docs/hidden-page.md, "Leaving the map"). The view is
// saved first and the next map tab builds a new map from it and the tile
// caches. A container still in the page (a remount in place) keeps its map.
function releaseDetachedGroundMap() {
    if (!groundMap) return false;
    let container = null;
    try {
        container = groundMap.getContainer ? groundMap.getContainer() : null;
    } catch (e) {
    }
    if (container && container.isConnected) return false;
    try {
        rememberMapView();
        persistMapState();
    } catch (e) {
    }
    resetMapObjects();
    stopTrackingTilePrefetch();
    try {
        groundMap.remove();
    } catch (e) {
    }
    groundMap = null;
    window.__gs26_ground_map = null;
    return true;
}

function setGroundMapCovered(covered) {
    mapCoveredBy3d = covered === true;
    applyGroundMapRuntimeActive();
}

function applyGroundMapRuntimeActive() {
    const next = mapRuntimeRequested && !mapCoveredBy3d;
    if (mapRuntimeActive === next) return;
    mapRuntimeActive = next;
    try {
        window.__gs26_ground_map_runtime_active = next;
    } catch (e) {
    }

    setGroundMapPaintPaused(groundMap, !next);
    if (!next) {
        cancelUserMarkerAnimation();
        cancelFollowZoomAnimation();
        cancelHeadingAnimation();
        stopTrackingTilePrefetch();
        if (overlaySourceSyncFrame != null) {
            try {
                cancelAnimationFrame(overlaySourceSyncFrame);
            } catch (e) {
            }
        }
        overlaySourceSyncFrame = null;
        if (markerSyncTimer != null) {
            try {
                clearTimeout(markerSyncTimer);
            } catch (e) {
            }
        }
        markerSyncTimer = null;
        return;
    }

    if (!groundMap) return;
    // The track and overlays that changed while the map was not drawn.
    scheduleOverlaySourceSync();
    syncMapOverlaysNow();
    if (hasUsableUserHeading()) {
        scheduleHeadingAnimation();
    }
    const anchor = currentUserAnchorLatLng();
    if (followUserEnabled && Array.isArray(anchor)) {
        scheduleFollowCameraUpdate(anchor);
    }
}

function resetUserMotionSmoothing(latLng) {
    if (!Array.isArray(latLng)) return;
    cancelUserMarkerAnimation();
    userMarkerDisplayedLatLng = [latLng[0], latLng[1]];
    if (followUserEnabled && groundMap) {
        snapFollowCameraTo(userMarkerDisplayedLatLng);
    }
    scheduleOverlaySourceSync();
}

function shouldSnapUserGpsJump(from, target, previousTarget, previousFixAtMs) {
    if (!Array.isArray(from) || !Array.isArray(target)) return false;
    const visualDistanceM = distanceMetersBetween(from, target);
    if (!Number.isFinite(visualDistanceM) || visualDistanceM < USER_GPS_SNAP_DISTANCE_M) {
        return false;
    }
    if (!Array.isArray(previousTarget) || !Number.isFinite(previousFixAtMs)) {
        return true;
    }
    const dtSec = Math.max(0.001, (Date.now() - previousFixAtMs) / 1000.0);
    const fixDistanceM = distanceMetersBetween(previousTarget, target);
    const speedMps = Number.isFinite(fixDistanceM) ? fixDistanceM / dtSec : Infinity;
    return speedMps >= USER_GPS_SNAP_SPEED_MPS;
}

function animateUserMarkerTo(targetLatLng) {
    if (!Array.isArray(targetLatLng)) return;
    const target = [targetLatLng[0], targetLatLng[1]];
    if (!userMarkerHasLiveFix) {
        userMarkerHasLiveFix = true;
        resetUserMotionSmoothing(target);
        return;
    }
    const from = currentUserMarkerVisualLatLng() || target;
    const distanceM = distanceMetersBetween(from, target);
    const previousTarget = userMarkerAnimation && Array.isArray(userMarkerAnimation.target) ? userMarkerAnimation.target : null;
    const previousFixAtMs = userMarkerAnimation && Number.isFinite(userMarkerAnimation.targetFixAtMs) ? userMarkerAnimation.targetFixAtMs : NaN;

    if (shouldSnapUserGpsJump(from, target, previousTarget, previousFixAtMs)) {
        resetUserMotionSmoothing(target);
        snapFollowCameraTo(target);
        return;
    }

    if (!Number.isFinite(distanceM) || distanceM <= USER_MARKER_SMOOTH_SKIP_M) {
        cancelUserMarkerAnimation();
        setUserMarkerVisualLatLng(target);
        return;
    }

    const nowMs = Date.now();
    let velocityLatPerMs = 0.0;
    let velocityLonPerMs = 0.0;
    let fixSpeedMps = 0.0;
    let smoothedIntervalMs = userMarkerAnimation && Number.isFinite(userMarkerAnimation.smoothedIntervalMs) ? userMarkerAnimation.smoothedIntervalMs : USER_MARKER_SMOOTH_MAX_MS;
    if (Array.isArray(previousTarget) && Number.isFinite(previousFixAtMs)) {
        const dtMs = Math.max(1.0, nowMs - previousFixAtMs);
        if (dtMs <= 10_000) {
            const fixDistanceM = distanceMetersBetween(previousTarget, target);
            fixSpeedMps = Number.isFinite(fixDistanceM) ? fixDistanceM / (dtMs / 1000.0) : 0.0;
            velocityLatPerMs = (target[0] - previousTarget[0]) / dtMs;
            let lonDiff = target[1] - previousTarget[1];
            if (lonDiff > 180.0) lonDiff -= 360.0;
            if (lonDiff < -180.0) lonDiff += 360.0;
            velocityLonPerMs = lonDiff / dtMs;
            smoothedIntervalMs = Math.max(USER_MARKER_SMOOTH_MIN_MS, Math.min(USER_MARKER_SMOOTH_MAX_MS, smoothedIntervalMs * 0.7 + dtMs * 0.3));
        }
    }
    userMarkerAnimation = {
        target,
        targetFixAtMs: nowMs,
        velocityLatPerMs,
        velocityLonPerMs,
        fixSpeedMps,
        smoothedIntervalMs,
        lastFrameAt: performance.now(),
    };

    if (userMarkerAnimationFrame != null) return;

    const step = safeMapCallback("user marker animation frame", () => {
        const anim = userMarkerAnimation;
        if (!mapRuntimeActive || !anim) {
            userMarkerAnimationFrame = null;
            return;
        }
        const now = performance.now();
        const rawDtMs = Math.max(1.0, now - (anim.lastFrameAt || now));
        if (rawDtMs < USER_MARKER_FRAME_MIN_INTERVAL_MS) {
            userMarkerAnimationFrame = requestAnimationFrame(step);
            return;
        }
        const dtMs = Math.max(1.0, Math.min(80.0, rawDtMs));
        anim.lastFrameAt = now;
        const current = currentUserMarkerVisualLatLng() || anim.target;
        const fixAgeMs = Math.max(0.0, Date.now() - (anim.targetFixAtMs || Date.now()));
        const staleAtMs = Math.max(USER_MARKER_SMOOTH_MIN_MS, anim.smoothedIntervalMs * USER_MARKER_PREDICTION_STALE_RATIO);
        if (rawDtMs >= USER_MARKER_FRAME_STALL_SNAP_MS) {
            setUserMarkerVisualLatLng(anim.target, {
                followTarget: anim.target, holdCenter: followUserEnabled,
            });
            userMarkerAnimation = null;
            userMarkerAnimationFrame = null;
            return;
        }
        const predictiveLeadMs = fixAgeMs <= staleAtMs && (Number(anim.fixSpeedMps) || 0.0) >= 0.05
            ? Math.max(
                USER_MARKER_PREDICTION_MIN_MS,
                Math.min(
                    USER_MARKER_PREDICTION_MAX_MS,
                    Math.max(fixAgeMs, anim.smoothedIntervalMs * USER_MARKER_PREDICTION_RATIO),
                ),
            )
            : 0.0;
        const predictedTarget = [clampLat(anim.target[0] + anim.velocityLatPerMs * predictiveLeadMs), clampLon(anim.target[1] + anim.velocityLonPerMs * predictiveLeadMs),];
        const durationMs = Math.max(
            USER_MARKER_RATE_MIN_CATCHUP_MS,
            Math.min(
                USER_MARKER_RATE_MAX_CATCHUP_MS,
                Math.max(anim.smoothedIntervalMs * USER_MARKER_RATE_INTERVAL_RATIO, USER_MARKER_VISUAL_CATCHUP_MS),
            ),
        );
        const alpha = 1.0 - Math.exp(-dtMs / durationMs);
        const remainingToPredictionM = distanceMetersBetween(current, predictedTarget);
        const dynamicSpeedMps = Math.max(
            USER_MARKER_VISUAL_MIN_SPEED_MPS,
            Math.min(
                USER_MARKER_VISUAL_MAX_SPEED_MPS,
                Math.max(
                    (Number(anim.fixSpeedMps) || 0.0) * USER_MARKER_VISUAL_SPEED_GAIN,
                    Number.isFinite(remainingToPredictionM) ? remainingToPredictionM / (durationMs / 1000.0) : 0.0,
                ),
            ),
        );
        const maxStepM = dynamicSpeedMps * (dtMs / 1000.0);
        const easedTarget = blendLatLngToward(current, predictedTarget, alpha);
        const next = speedLimitedLatLngToward(current, easedTarget, maxStepM);
        const remainingDistanceM = distanceMetersBetween(next, anim.target);
        if (!Array.isArray(next) || !Number.isFinite(remainingDistanceM)) {
            setUserMarkerVisualLatLng(anim.target);
            userMarkerAnimation = null;
            userMarkerAnimationFrame = null;
            return;
        }
        if (fixAgeMs > staleAtMs && remainingDistanceM <= USER_MARKER_TARGET_SETTLE_DISTANCE_M) {
            setUserMarkerVisualLatLng(anim.target);
            userMarkerAnimation = null;
            userMarkerAnimationFrame = null;
            return;
        }
        setUserMarkerVisualLatLng(next, {
            followTarget: next, holdCenter: followUserEnabled,
        });
        userMarkerAnimationFrame = requestAnimationFrame(step);
    });
    userMarkerAnimationFrame = requestAnimationFrame(step);
}


// ---- the view across the 2D/3D switch (station_ui/rendering/three/map-3d.js viewState/setViewState)
/** The 2D view: {lat, lon, zoom, bearing, pitch (degrees, 0 flat), follow: idle | follow | user-up}; null before the map has one. */
function getGroundMapViewState() {
    let lat = null, lon = null, zoom = null, bearing = mapBearingDeg, pitch = 0;
    if (usingRasterFallback()) {
        lat = rasterFallbackCenterLat;
        lon = rasterFallbackCenterLon;
        zoom = rasterFallbackZoom;
    } else if (groundMap) {
        try {
            const center = groundMap.getCenter();
            lat = center.lat;
            lon = center.lng;
            zoom = groundMap.getZoom();
            bearing = groundMap.getBearing();
            pitch = Number(groundMap.getPitch && groundMap.getPitch()) || 0;
        } catch (e) {
            return null;
        }
    } else if (lastMapView) {
        lat = lastMapView.lat;
        lon = lastMapView.lon;
        zoom = lastMapView.zoom;
    }
    if (![lat, lon, zoom].every(Number.isFinite)) return null;
    return {lat, lon, zoom, bearing: normalizeAngle(Number(bearing) || 0), pitch, follow: centerControlMode()};
}

/** Takes a view (the 3D map's) as it is: centre, zoom, bearing and follow mode; no re-centring. */
function applyGroundMapViewState(state) {
    if (!state || typeof state !== "object") return false;
    const lat = Number(state.lat), lon = Number(state.lon), zoom = Number(state.zoom);
    const bearing = normalizeAngle(Number(state.bearing) || 0);
    if (![lat, lon, zoom].every(Number.isFinite) || Math.abs(lat) > 90 || Math.abs(lon) > 180) return false;
    const follow = state.follow === "follow" || state.follow === "user-up" ? state.follow : "idle";
    followUserEnabled = follow !== "idle";
    followEnableGuardUntilMs = 0;
    if (!followUserEnabled) followCameraCenterLocked = false;
    orientationMode = follow === "user-up" ? "user" : (Math.abs(shortestAngleDiff(0, bearing)) < 0.5 ? "north" : "manual");
    pendingUserUpRealign = false;
    mapBearingDeg = orientationMode === "north" ? 0 : bearing;
    if (usingRasterFallback()) {
        rasterFallbackCenterLat = lat;
        rasterFallbackCenterLon = lon;
        rasterFallbackZoom = zoom;
        rememberRasterFallbackView();
        renderRasterFallbackMap();
    } else if (groundMap) {
        markInternalCameraUpdate(300);
        groundMap.jumpTo({center: [lon, lat], zoom, bearing: mapBearingDeg});
        rememberMapView();
    } else {
        lastMapView = {lat, lon, zoom};
        lastMapZoom = zoom;
    }
    syncWindowMapControlState();
    persistMapState();
    try {
        window.dispatchEvent(new CustomEvent("gs26-follow-user-changed", {detail: {enabled: followUserEnabled}}));
    } catch (e) {
    }
    if (followUserEnabled) applyFollowUserIfPossible();
    updateCenterControlAppearance();
    return true;
}
