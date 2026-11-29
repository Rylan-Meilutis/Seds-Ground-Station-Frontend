function emptyTilePrefetchPlan() {
    return {
        key: "", coords: [], breakdown: {
            userTiles: 0, rocketTiles: 0, combinedTiles: 0,
        },
    };
}

function metersPerDegreeLat() {
    return 111_320.0;
}

function metersPerDegreeLon(lat) {
    const cosLat = Math.cos((lat * Math.PI) / 180.0);
    return Math.max(1.0, 111_320.0 * Math.max(0.01, Math.abs(cosLat)));
}

function distanceMetersBetween(a, b) {
    if (!Array.isArray(a) || !Array.isArray(b)) return Infinity;
    const lat1 = Number(a[0]);
    const lon1 = Number(a[1]);
    const lat2 = Number(b[0]);
    const lon2 = Number(b[1]);
    if (![lat1, lon1, lat2, lon2].every(Number.isFinite)) return Infinity;
    const r = 6371000.0;
    const p1 = lat1 * Math.PI / 180.0;
    const p2 = lat2 * Math.PI / 180.0;
    const dLat = (lat2 - lat1) * Math.PI / 180.0;
    const dLon = (lon2 - lon1) * Math.PI / 180.0;
    const h = Math.sin(dLat / 2.0) ** 2 + Math.cos(p1) * Math.cos(p2) * Math.sin(dLon / 2.0) ** 2;
    return 2.0 * r * Math.atan2(Math.sqrt(h), Math.sqrt(Math.max(0.0, 1.0 - h)));
}

function isUsableLatLng(lat, lon) {
    if (!Number.isFinite(lat) || !Number.isFinite(lon)) return false;
    if (Math.abs(lat) > 85.05112878 || Math.abs(lon) > 180.0) return false;
    return true;
}

function isUsableUserLatLng(lat, lon) {
    return isUsableLatLng(lat, lon);
}

function stabilizeLatLng(stateName, lat, lon) {
    const state = stateName === "rocket" ? rocketGpsStability : userGpsStability;
    const nextState = state || {
        candidate: null, count: 0, accepted: false, acceptedLatLng: null,
    };
    const isUsable = stateName === "user" ? isUsableUserLatLng(lat, lon) : isUsableLatLng(lat, lon);
    if (!isUsable) {
        nextState.candidate = null;
        nextState.count = 0;
        if (stateName === "rocket") rocketGpsStability = nextState; else userGpsStability = nextState;
        return nextState.accepted ? nextState.acceptedLatLng : null;
    }

    const next = [Number(lat), Number(lon)];
    if (nextState.accepted) {
        nextState.acceptedLatLng = next;
        nextState.candidate = next;
        nextState.count = GPS_STABLE_FIX_REQUIRED;
        if (stateName === "rocket") rocketGpsStability = nextState; else userGpsStability = nextState;
        return next;
    }

    const acceptedDistanceM = Array.isArray(nextState.acceptedLatLng) ? distanceMetersBetween(nextState.acceptedLatLng, next) : Infinity;
    if (nextState.accepted && Number.isFinite(acceptedDistanceM) && acceptedDistanceM <= GPS_STABLE_DISTANCE_M) {
        nextState.acceptedLatLng = next;
        nextState.candidate = next;
        nextState.count = GPS_STABLE_FIX_REQUIRED;
        if (stateName === "rocket") rocketGpsStability = nextState; else userGpsStability = nextState;
        return next;
    }

    const candidateDistanceM = Array.isArray(nextState.candidate) ? distanceMetersBetween(nextState.candidate, next) : Infinity;
    if (Number.isFinite(candidateDistanceM) && candidateDistanceM <= GPS_STABLE_DISTANCE_M) {
        nextState.count += 1;
        nextState.candidate = next;
    } else {
        nextState.candidate = next;
        nextState.count = 1;
    }

    if (nextState.count >= GPS_STABLE_FIX_REQUIRED) {
        nextState.accepted = true;
        nextState.acceptedLatLng = next;
        if (stateName === "rocket") rocketGpsStability = nextState; else userGpsStability = nextState;
        return next;
    }

    if (stateName === "rocket") rocketGpsStability = nextState; else userGpsStability = nextState;
    return nextState.accepted ? nextState.acceptedLatLng : null;
}

function latLngOffsetMeters(fromLatLng, toLatLng) {
    if (!Array.isArray(fromLatLng) || !Array.isArray(toLatLng)) return null;
    const fromLat = Number(fromLatLng[0]);
    const fromLon = Number(fromLatLng[1]);
    const toLat = Number(toLatLng[0]);
    const toLon = Number(toLatLng[1]);
    if (![fromLat, fromLon, toLat, toLon].every(Number.isFinite)) return null;
    let lonDiff = clampLon(toLon) - clampLon(fromLon);
    if (lonDiff > 180.0) lonDiff -= 360.0;
    if (lonDiff < -180.0) lonDiff += 360.0;
    const midLat = (fromLat + toLat) * 0.5;
    return {
        north: (toLat - fromLat) * metersPerDegreeLat(), east: lonDiff * metersPerDegreeLon(midLat),
    };
}

function latLngFromOffsetMeters(fromLatLng, northM, eastM) {
    if (!Array.isArray(fromLatLng)) return null;
    const lat = Number(fromLatLng[0]);
    const lon = Number(fromLatLng[1]);
    if (![lat, lon, northM, eastM].every(Number.isFinite)) return null;
    const nextLat = clampLat(lat + northM / metersPerDegreeLat());
    const nextLon = clampLon(lon + eastM / metersPerDegreeLon((lat + nextLat) * 0.5));
    return [nextLat, nextLon];
}

function emptyFeatureCollection() {
    return {
        type: "FeatureCollection", features: [],
    };
}

function pointFeatureCollection(latLng) {
    if (!Array.isArray(latLng)) return emptyFeatureCollection();
    return {
        type: "FeatureCollection", features: [{
            type: "Feature", geometry: {
                type: "Point", coordinates: [latLng[1], latLng[0]],
            }, properties: {},
        }],
    };
}

function headingFeatureCollection(latLng, headingDeg) {
    if (!Array.isArray(latLng)) return emptyFeatureCollection();
    const resolvedHeadingDeg = Number.isFinite(headingDeg) ? normalizeAngle(headingDeg) : 0;
    return {
        type: "FeatureCollection", features: [{
            type: "Feature", geometry: {
                type: "Point", coordinates: [latLng[1], latLng[0]],
            }, properties: {bearing: resolvedHeadingDeg},
        }],
    };
}

function stationIconImageId(role, live) {
    return `gs26-station-${role}-${live ? "live" : "saved"}`;
}

function normalizeStationMarkers(list) {
    if (!Array.isArray(list)) return [];
    const out = [];
    for (const entry of list) {
        if (!entry || !Object.prototype.hasOwnProperty.call(STATION_LABELS, entry.role)) continue;
        const lat = Number(entry.lat);
        const lon = Number(entry.lon);
        if (!isUsableLatLng(lat, lon) || out.some(existing => existing.role === entry.role)) continue;
        out.push({role: entry.role, latLng: [lat, lon], live: entry.live === true});
    }
    return out;
}

function stationMarkersDataKey(stations) {
    return stations.map(station => `${station.role}:${station.live ? 1 : 0}:${pointDataKey(station.latLng)}`).join(";") || SOURCE_EMPTY_KEY;
}

function normalizeSimTrack(list) {
    if (!Array.isArray(list)) return [];
    const out = [];
    for (const entry of list) {
        if (!Array.isArray(entry)) continue;
        const lat = Number(entry[0]);
        const lon = Number(entry[1]);
        if (isUsableLatLng(lat, lon)) out.push([lat, lon]);
    }
    return out;
}

function simTrackDataKey(track) {
    if (!Array.isArray(track) || track.length === 0) return SOURCE_EMPTY_KEY;
    return `${track.length}:${pointDataKey(track[0])}:${pointDataKey(track[track.length - 1])}`;
}

function overlayFeatureCollection(rocketLatLng, userLatLng, headingDeg, stations, simTrackPoints) {
    const features = [];
    const track = Array.isArray(simTrackPoints) ? simTrackPoints : [];
    if (track.length >= 2) {
        features.push({
            type: "Feature",
            geometry: {type: "LineString", coordinates: track.map(point => [point[1], point[0]])},
            properties: {role: OVERLAY_ROLE_SIM_TRACK},
        });
    }
    if (track.length >= 1) {
        const last = track[track.length - 1];
        features.push({
            type: "Feature",
            geometry: {type: "Point", coordinates: [last[1], last[0]]},
            properties: {role: OVERLAY_ROLE_SIM_TRACK},
        });
    }
    for (const station of Array.isArray(stations) ? stations : []) {
        features.push({
            type: "Feature",
            geometry: {
                type: "Point", coordinates: [station.latLng[1], station.latLng[0]],
            },
            properties: {role: OVERLAY_ROLE_STATION, station: station.role, icon: stationIconImageId(station.role, station.live)},
        });
    }
    if (Array.isArray(rocketLatLng)) {
        features.push({
            type: "Feature",
            geometry: {
                type: "Point", coordinates: [rocketLatLng[1], rocketLatLng[0]],
            },
            properties: {role: OVERLAY_ROLE_ROCKET},
        });
    }
    if (Array.isArray(userLatLng)) {
        features.push({
            type: "Feature",
            geometry: {
                type: "Point", coordinates: [userLatLng[1], userLatLng[0]],
            },
            properties: {role: OVERLAY_ROLE_USER},
        });
        if (Number.isFinite(headingDeg)) {
            features.push({
                type: "Feature",
                geometry: {
                    type: "Point", coordinates: [userLatLng[1], userLatLng[0]],
                },
                properties: {
                    role: OVERLAY_ROLE_USER_HEADING,
                    bearing: normalizeAngle(headingDeg),
                },
            });
        }
    }
    if (Array.isArray(rocketLatLng) && Array.isArray(userLatLng)) {
        features.push({
            type: "Feature",
            geometry: {
                type: "LineString",
                coordinates: [[userLatLng[1], userLatLng[0]], [rocketLatLng[1], rocketLatLng[0]]],
            },
            properties: {role: OVERLAY_ROLE_GUIDE},
        });
    }
    return {
        type: "FeatureCollection",
        features,
    };
}

function blendLatLngToward(fromLatLng, toLatLng, alpha) {
    if (!Array.isArray(fromLatLng) || !Array.isArray(toLatLng)) return Array.isArray(toLatLng) ? [toLatLng[0], toLatLng[1]] : null;
    const clampedAlpha = Math.max(0.0, Math.min(1.0, Number(alpha) || 0));
    const fromLon = clampLon(fromLatLng[1]);
    let lonDiff = clampLon(toLatLng[1]) - fromLon;
    if (lonDiff > 180.0) lonDiff -= 360.0;
    if (lonDiff < -180.0) lonDiff += 360.0;
    return [clampLat(fromLatLng[0] + (toLatLng[0] - fromLatLng[0]) * clampedAlpha), clampLon(fromLon + lonDiff * clampedAlpha),];
}

function speedLimitedLatLngToward(fromLatLng, toLatLng, maxDistanceM) {
    const distanceM = distanceMetersBetween(fromLatLng, toLatLng);
    if (!Number.isFinite(distanceM)) return Array.isArray(toLatLng) ? [toLatLng[0], toLatLng[1]] : null;
    if (distanceM <= 0.001) return [toLatLng[0], toLatLng[1]];
    const allowedM = Math.max(0.0, Number(maxDistanceM) || 0.0);
    if (allowedM >= distanceM) return [toLatLng[0], toLatLng[1]];
    return blendLatLngToward(fromLatLng, toLatLng, allowedM / distanceM);
}

function createMarkerCanvas(size, draw) {
    const canvas = document.createElement("canvas");
    canvas.width = size;
    canvas.height = size;
    const ctx = canvas.getContext("2d");
    draw(ctx, size);
    return ctx.getImageData(0, 0, size, size);
}

function createUserIconImage() {
    return createMarkerCanvas(48, (ctx, size) => {
        ctx.clearRect(0, 0, size, size);
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.font = "20px system-ui, -apple-system, BlinkMacSystemFont, sans-serif";
        ctx.strokeStyle = "#000000";
        ctx.lineWidth = 3;
        ctx.strokeText("🧍", size * 0.5, size * 0.53);
        ctx.fillText("🧍", size * 0.5, size * 0.53);
    });
}

function createRocketIconImage() {
    return createMarkerCanvas(48, (ctx, size) => {
        ctx.clearRect(0, 0, size, size);
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.font = "32px system-ui, -apple-system, BlinkMacSystemFont, sans-serif";
        ctx.strokeStyle = "#000000";
        ctx.lineWidth = 3;
        ctx.strokeText("🚀", size * 0.5, size * 0.52);
        ctx.fillText("🚀", size * 0.5, size * 0.52);
    });
}

function createHeadingArrowImage() {
    return createMarkerCanvas(64, (ctx, size) => {
        ctx.clearRect(0, 0, size, size);
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.font = "18px system-ui, -apple-system, BlinkMacSystemFont, sans-serif";
        ctx.fillStyle = "#f8fafc";
        ctx.strokeStyle = "#000000";
        ctx.lineWidth = 3;
        // Keep the arrow visually above the user anchor while leaving the symbol
        // itself centered on the shared animation/follow point.
        ctx.strokeText("▲", size * 0.5, size * 0.12);
        ctx.fillText("▲", size * 0.5, size * 0.12);
    });
}

// Live station GPS: solid badge. Saved fallback: dashed amber outline.
function createStationIconImage(label, live) {
    return createMarkerCanvas(64, (ctx, size) => {
        ctx.clearRect(0, 0, size, size);
        const x = 4, y = size * 0.5 - 13, w = size - 8, h = 26;
        ctx.fillStyle = live ? "#0f766e" : "rgba(15, 23, 42, 0.88)";
        ctx.strokeStyle = live ? "#f8fafc" : "#fbbf24";
        ctx.lineWidth = 2;
        if (!live && typeof ctx.setLineDash === "function") ctx.setLineDash([4, 3]);
        ctx.beginPath();
        ctx.rect(x, y, w, h);
        ctx.fill();
        ctx.stroke();
        if (typeof ctx.setLineDash === "function") ctx.setLineDash([]);
        ctx.fillStyle = "#f8fafc";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.font = "bold 14px system-ui, -apple-system, BlinkMacSystemFont, sans-serif";
        ctx.fillText(label, size * 0.5, size * 0.5 + 1);
    });
}

function ensureMapMarkerImages() {
    if (!groundMap || typeof groundMap.hasImage !== "function" || typeof groundMap.addImage !== "function") return;
    for (const role of Object.keys(STATION_LABELS)) {
        for (const live of [true, false]) {
            const id = stationIconImageId(role, live);
            if (!groundMap.hasImage(id)) {
                groundMap.addImage(id, createStationIconImage(STATION_LABELS[role], live), {pixelRatio: 1});
            }
        }
    }
    if (!groundMap.hasImage(USER_ICON_IMAGE_ID)) {
        groundMap.addImage(USER_ICON_IMAGE_ID, createUserIconImage(), {pixelRatio: 1});
    }
    if (!groundMap.hasImage(ROCKET_ICON_IMAGE_ID)) {
        groundMap.addImage(ROCKET_ICON_IMAGE_ID, createRocketIconImage(), {pixelRatio: 1});
    }
    if (!groundMap.hasImage(USER_HEADING_IMAGE_ID)) {
        groundMap.addImage(USER_HEADING_IMAGE_ID, createHeadingArrowImage(), {pixelRatio: 1});
    }
}

