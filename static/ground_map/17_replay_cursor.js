// The replay cursor (the 3D replay page, src/telemetry_dashboard/replay/replay_map.js): the
// track is drawn up to the cursor's time and the rocket stands at the cursor's position, on
// this map and (through the 'gs26-replay-cursor' event) the 3D view. Without a cursor (null,
// the Map page) both draw the live flight as before.
//
//   window.setGroundMapReplayCursor({at_ms, lat, lon, alt, follow})   once per drawn frame
//   window.setGroundMapReplayCursor(null)                             leaving the replay
//   window.setGroundMapReplayCamera('follow' | 'free' | 'fit')        the replay's camera choice

// `var`: the earlier parts read these, and run before this part when the script starts.
var replayCursor = null;
var replayFollow = false;
var replayDragHooked = new WeakSet();
// A whole-flight fit asked for before the map or the track was there: done on the next cursor.
var replayFitPending = false;

/** The replay cursor's time, or undefined (the whole track: the Map page). */
function replayCursorAtMs() {
    return replayCursor && Number.isFinite(replayCursor.at_ms) ? replayCursor.at_ms : undefined;
}

/** The rocket at the cursor as [lat, lon], or null (no cursor, or no fix at its time). */
function replayRocketLatLng() {
    return replayCursor && isUsableLatLng(replayCursor.lat, replayCursor.lon) ? [replayCursor.lat, replayCursor.lon] : null;
}

/** A drag on the map ends following the rocket (the replay's camera chip shows it). */
function hookReplayDrag() {
    if (!groundMap || replayDragHooked.has(groundMap)) return;
    replayDragHooked.add(groundMap);
    groundMap.on("dragstart", (e) => {
        if (!replayFollow || !e || !e.originalEvent) return;
        replayFollow = false;
        try {
            window.dispatchEvent(new CustomEvent("gs26-replay-follow", {detail: {follow: false}}));
        } catch (err) {
        }
    });
}

function setGroundMapReplayCursor(cursor) {
    const next = cursor && typeof cursor === "object" && Number.isFinite(cursor.at_ms) ? cursor : null;
    const wasActive = replayCursor !== null;
    replayCursor = next;
    window.__gs26_flight_track_at_ms = replayCursorAtMs();
    window.__gs26_replay_cursor = next;
    if (next || wasActive) {
        // The rocket: the cursor's fix (none: no rocket), never the live one while replaying.
        const rocket = replayRocketLatLng();
        lastRocketLatLng = rocket;
        if (!next) lastRocketLatLng = null;
        if (mapRuntimeActive && groundMap && mapReady) {
            syncGroundMapFlightTrack();
            syncGroundMapReplayTail();
            scheduleOverlaySourceSync();
            hookReplayDrag();
            if (next && replayFitPending) fitGroundMapToReplayTrack();
            if (next && next.follow && rocket) centerGroundMapOn(rocket[0], rocket[1]);
        }
    }
    try {
        window.dispatchEvent(new CustomEvent("gs26-replay-cursor"));
    } catch (e) {
    }
}

const REPLAY_TAIL_SOURCE_ID = "gs26-replay-tail";
const REPLAY_TAIL_LAYER_ID = "gs26-replay-tail-line";

/**
 * The track between its last fix before the cursor and the rocket (the drawn path ends at a
 * recorded fix; the rocket is between two): a short line in the phase colour, so the path
 * reaches the rocket.
 */
function syncGroundMapReplayTail() {
    if (!groundMap || !mapReady || usingRasterFallback()) return;
    try {
        const at = replayCursorAtMs(), rocket = replayRocketLatLng();
        const points = flightTrackDoc && Array.isArray(flightTrackDoc.points) ? flightTrackDoc.points : [];
        let last = null;
        if (rocket && at !== undefined) {
            for (const p of points) {
                if (!p || !(p.timestamp_ms <= at)) break;
                last = p;
            }
        }
        const features = [];
        if (last && isUsableLatLng(last.latitude, last.longitude) && mapLayerShown("actual_path")) {
            const color = GS26_PHASE_COLORS[last.phase] || GS26_PHASE_COLORS.unknown;
            features.push({type: "Feature", geometry: {type: "LineString", coordinates: [[last.longitude, last.latitude], [rocket[1], rocket[0]]]}, properties: {color}});
        }
        const data = {type: "FeatureCollection", features};
        const source = groundMap.getSource(REPLAY_TAIL_SOURCE_ID);
        if (source) {
            source.setData(data);
            return;
        }
        if (!features.length) return;
        const before = ((groundMap.getStyle() || {}).layers || []).find(layer => layer.source === OVERLAY_SOURCE_ID);
        groundMap.addSource(REPLAY_TAIL_SOURCE_ID, {type: "geojson", data});
        groundMap.addLayer({id: REPLAY_TAIL_LAYER_ID, type: "line", source: REPLAY_TAIL_SOURCE_ID,
            layout: {"line-cap": "round", "line-join": "round"}, paint: {"line-color": ["get", "color"], "line-width": 3.5}}, before ? before.id : undefined);
    } catch (error) {
        reportMapRuntimeError("replay tail sync failed", error);
    }
}

/** The whole track (to the cursor's end) in view, on this map and the 3D view. */
function fitGroundMapToReplayTrack() {
    const view = window.__gs26Map3dView;
    if (view && !view.disposed && typeof view.fitCamera === "function" && view.origin) {
        view.fitCamera();
        view.invalidate();
    }
    const points = (flightTrackDoc && Array.isArray(flightTrackDoc.points) ? flightTrackDoc.points : []).filter(p => p && isUsableLatLng(p.latitude, p.longitude));
    replayFitPending = !points.length || !groundMap || !mapReady || typeof groundMap.fitBounds !== "function";
    if (replayFitPending) return;
    let w = 180, e = -180, s = 90, n = -90;
    for (const p of points) {
        w = Math.min(w, p.longitude);
        e = Math.max(e, p.longitude);
        s = Math.min(s, p.latitude);
        n = Math.max(n, p.latitude);
    }
    const pad = 0.002;
    try {
        markInternalCameraUpdate(400);
        groundMap.fitBounds([[w - pad, s - pad], [e + pad, n + pad]], {padding: 48, duration: 0, maxZoom: 16, bearing: mapBearingDeg});
        rememberMapView();
    } catch (error) {
        reportMapRuntimeError("replay fit failed", error);
    }
}

function setGroundMapReplayCamera(mode) {
    if (mode === "fit") {
        replayFollow = false;
        fitGroundMapToReplayTrack();
    } else {
        replayFollow = mode === "follow";
        // Following the rocket replaces following the viewer.
        if (replayFollow && followUserEnabled) setGroundMapFollowUser(false);
    }
    const view = window.__gs26Map3dView;
    if (view && !view.disposed && typeof view.setReplayFollow === "function") view.setReplayFollow(replayFollow);
    if (replayFollow) {
        const rocket = replayRocketLatLng();
        if (rocket && groundMap && mapReady) centerGroundMapOn(rocket[0], rocket[1]);
    }
}

window.setGroundMapReplayCursor = setGroundMapReplayCursor;
window.setGroundMapReplayCamera = setGroundMapReplayCamera;
// The track arriving after the fit was asked for (a recording opening): fit it now.
window.addEventListener("gs26-flight-track", () => {
    if (replayCursor && replayFitPending) fitGroundMapToReplayTrack();
});
